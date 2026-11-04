//! Per-task execution: probe -> plan -> transfer -> verify -> rename.
//!
//! One [`run`] call owns a task from `Queued` to `Completed`/`Failed`. Inside
//! it, one Tokio task per segment writes to its own file offset, so a stall on
//! one connection never blocks the others.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::config::{ConflictPolicy, Settings, TransportPref};
use crate::engine::{stop_reason, Event, LogLevel, SharedState, TaskCell};
use crate::error::{Error, Result};
use crate::hash;
use crate::net::stack::{ProbeInfo, RequestSpec};
use crate::store::records::{SegmentState, TaskState, OPEN_ENDED};
use crate::util;

/// What the task runner is allowed to touch.
pub(super) struct RunCtx {
    pub state: Arc<SharedState>,
    pub settings: Settings,
}

/// Everything a segment worker needs, computed once per attempt.
#[derive(Clone, Debug)]
struct Plan {
    request_url: String,
    part_path: PathBuf,
    final_path: PathBuf,
    total: Option<u64>,
    /// `If-Range` validator (ETag or Last-Modified).
    validator: Option<String>,
    pref: TransportPref,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Finished,
    Stopped,
}

/// What we remembered before probing, used to detect a changed remote file.
#[derive(Clone, Debug, Default)]
struct Previous {
    etag: Option<String>,
    last_modified: Option<String>,
    size: Option<u64>,
    had_segments: bool,
    part_exists: bool,
}

/// Runs a task until it completes, is stopped, or gives up.
pub(super) async fn run(ctx: Arc<RunCtx>, id: u64, token: CancellationToken) {
    let _guard = RunningGuard(ctx.state.clone(), id);
    let Some(cell) = ctx.state.cell(id) else {
        return;
    };
    let mut attempt = cell.record.read().attempts;
    let mut fallback_attempts: u32 = 0;
    if attempt == 0 {
        cell.record.write().started_at = Some(util::now_millis());
    }

    loop {
        if token.is_cancelled() {
            stopped(&ctx, &cell);
            return;
        }
        match execute(&ctx, &cell, &token).await {
            Ok(Outcome::Finished) => return,
            Ok(Outcome::Stopped) => {
                stopped(&ctx, &cell);
                return;
            }
            Err(e) => {
                if token.is_cancelled() {
                    stopped(&ctx, &cell);
                    return;
                }
                attempt = attempt.saturating_add(1);
                cell.record.write().attempts = attempt;

                // A changed file or a server that ignores Range is not a
                // network hiccup: throw away what we have and restart with a
                // single connection.
                let was_fallback = matches!(e, Error::RemoteChanged | Error::RangeIgnored);
                let allow_fallback = was_fallback && fallback_attempts == 0;
                if was_fallback {
                    fallback_attempts += 1;
                    reset_progress(&ctx, &cell).await;
                    let mut record = cell.record.write();
                    record.accept_ranges = false;
                    record.segments_planned = 1;
                    record.etag = None;
                    record.last_modified = None;
                    drop(record);
                    ctx.state.log(
                        LogLevel::Warn,
                        format!(
                            "#{} {}: {} - restarting with a single connection",
                            id,
                            filename_of(&cell),
                            e.short()
                        ),
                    );
                }

                // If this error triggered a single-connection restart, allow 1 recovery attempt
                // even when max_retries is 0.
                let fatal = if allow_fallback {
                    false
                } else {
                    e.is_fatal()
                };

                if fatal || (!allow_fallback && attempt > ctx.settings.max_retries) {
                    fail(&ctx, &cell, &e);
                    return;
                }
                let delay = util::backoff(
                    attempt,
                    Duration::from_millis(700),
                    Duration::from_secs(30),
                );
                ctx.state.log(
                    LogLevel::Warn,
                    format!(
                        "#{} {}: {} (retry {}/{} in {})",
                        id,
                        filename_of(&cell),
                        e.short(),
                        attempt,
                        ctx.settings.max_retries,
                        util::human_duration_ms(delay.as_millis() as i64)
                    ),
                );
                cell.dirty.store(true, Ordering::Relaxed);
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    _ = token.cancelled() => { stopped(&ctx, &cell); return }
                }
            }
        }
    }
}

/// Clears `running` even if a worker panics.
struct RunningGuard(Arc<SharedState>, u64);

impl Drop for RunningGuard {
    fn drop(&mut self) {
        if let Some(cell) = self.0.cell(self.1) {
            cell.running.store(false, Ordering::Relaxed);
        }
    }
}

// ---------------------------------------------------------------------------
// main attempt
// ---------------------------------------------------------------------------

async fn execute(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    token: &CancellationToken,
) -> Result<Outcome> {
    set_state(ctx, cell, TaskState::Probing);

    let (request_url, pref, previous) = {
        let record = cell.record.read();
        let url = if record.final_url.trim().is_empty() {
            record.url.clone()
        } else {
            record.final_url.clone()
        };
        let previous = Previous {
            etag: record.etag.clone(),
            last_modified: record.last_modified.clone(),
            size: record.total_size,
            had_segments: !cell.segments.read().is_empty(),
            part_exists: record.part_path().exists(),
        };
        (url, record.transport_pref, previous)
    };

    let probe = ctx.state.net.probe(&request_url, pref).await?;
    if !(200..300).contains(&probe.status) {
        return Err(Error::HttpStatus {
            status: probe.status,
            url: probe.final_url.clone(),
        });
    }

    // Did the server swap the file under us?
    if previous.had_segments && previous.part_exists && remote_changed(&previous, &probe) {
        ctx.state.log(
            LogLevel::Warn,
            format!(
                "#{} {}: the remote file changed; discarding {} of partial data",
                cell.id,
                filename_of(cell),
                util::human_bytes(cell.received.load(Ordering::Relaxed) as f64)
            ),
        );
        reset_progress(ctx, cell).await;
    }

    apply_probe(ctx, cell, &probe)?;
    let plan = build_plan(ctx, cell, &probe).await?;

    // Nothing to do: an empty remote file.
    if plan.total == Some(0) {
        tokio::fs::write(&plan.part_path, []).await.map_err(|e| {
            Error::io(plan.part_path.clone(), e)
        })?;
        return finish(ctx, cell, &plan, token).await;
    }

    set_state(ctx, cell, TaskState::Downloading);
    ctx.state.log(
        LogLevel::Info,
        format!(
            "#{} {} - {} over {}, {} segment(s){}",
            cell.id,
            filename_of(cell),
            util::human_bytes_opt(plan.total),
            probe.transport.as_str(),
            cell.segments.read().len(),
            match cell.received.load(Ordering::Relaxed) {
                0 => String::new(),
                done => format!(", resuming at {}", util::human_bytes(done as f64)),
            }
        ),
    );

    let outcome = transfer(ctx, cell, &plan, token).await?;
    if outcome == Outcome::Stopped {
        return Ok(Outcome::Stopped);
    }
    finish(ctx, cell, &plan, token).await
}

fn remote_changed(previous: &Previous, probe: &ProbeInfo) -> bool {
    if previous.size.is_some() && probe.size.is_some() && previous.size != probe.size {
        return true;
    }
    match (&previous.etag, &probe.etag) {
        (Some(old), Some(new)) => return !etag_equal(old, new),
        _ => {}
    }
    match (&previous.last_modified, &probe.last_modified) {
        (Some(old), Some(new)) => return old != new,
        _ => {}
    }
    false
}

/// `"abc"` and `W/"abc"` are the same entity for our purposes only if both are
/// weak or both strong; to stay conservative we compare verbatim.
fn etag_equal(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

/// Copy probe results into the record (and pick a filename if we do not have
/// one yet).
fn apply_probe(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, probe: &ProbeInfo) -> Result<()> {
    let id = cell.id;
    let mut filename_resolved = false;
    {
        let mut record = cell.record.write();
        record.final_url = probe.final_url.clone();
        record.transport = Some(probe.transport);
        record.accept_ranges = probe.accept_ranges;
        record.etag = probe.etag.clone();
        record.last_modified = probe.last_modified.clone();
        record.content_type = probe.content_type.clone();
        if probe.size.is_some() {
            record.total_size = probe.size;
        }
        if record.filename.trim().is_empty() {
            record.filename = choose_filename(probe, &probe.final_url, id);
            filename_resolved = true;
        }
        record.error = None;
    }

    // A brand new task must not clobber an existing file.
    if filename_resolved || !cell.record.read().part_path().exists() {
        let (dest_dir, filename) = {
            let record = cell.record.read();
            (record.dest_dir(), record.filename.clone())
        };
        if filename.trim().is_empty() {
            let name = choose_filename(probe, &probe.final_url, id);
            cell.record.write().filename = name;
        }
        let candidate = dest_dir.join(&cell.record.read().filename);
        if candidate.exists() {
            match ctx.settings.conflict_policy {
                ConflictPolicy::UniqueSuffix => {
                    let unique = util::unique_path(&dest_dir, &cell.record.read().filename);
                    let new_name = unique
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| cell.record.read().filename.clone());
                    cell.record.write().filename = new_name;
                }
                ConflictPolicy::Overwrite => {}
                ConflictPolicy::Fail => return Err(Error::Conflict(candidate)),
            }
        }
    }
    cell.dirty.store(true, Ordering::Relaxed);
    Ok(())
}

fn choose_filename(probe: &ProbeInfo, final_url: &str, id: u64) -> String {
    if let Some(hint) = &probe.filename_hint {
        if !hint.trim().is_empty() {
            return hint.clone();
        }
    }
    if let Ok(url) = Url::parse(final_url) {
        if let Some(name) = util::filename_from_url(&url) {
            return name;
        }
    }
    format!("download-{id}")
}

/// Build (or reuse) the segment layout, create the `.part` file and
/// pre-allocate it.
async fn build_plan(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, probe: &ProbeInfo) -> Result<Plan> {
    let total = probe.size;
    let (part_path, final_path, dest_dir) = {
        let record = cell.record.read();
        (record.part_path(), record.final_path(), record.dest_dir())
    };
    tokio::fs::create_dir_all(&dest_dir)
        .await
        .map_err(|e| Error::io(dest_dir.clone(), e))?;

    let existing = cell.segments.read().clone();
    let reusable = !existing.is_empty()
        && match total {
            Some(total) => {
                existing.first().map(|s| s.start) == Some(0)
                    && existing.last().map(|s| s.end) == Some(total.saturating_sub(1))
            }
            None => existing.len() == 1 && existing[0].end == OPEN_ENDED,
        };

    let mut segments = if reusable {
        existing
    } else {
        let count = cell.record.read().segments_planned.max(1);
        match total {
            Some(total) if probe.accept_ranges && total > 0 => util::plan_segments(
                total,
                count,
                ctx.settings.min_segment_bytes,
            )
            .into_iter()
            .enumerate()
            .map(|(i, (start, end))| SegmentState::new(i as u32, start, end))
            .collect(),
            Some(total) => vec![SegmentState::new(0, 0, total.saturating_sub(1))],
            None => vec![SegmentState::new(0, 0, OPEN_ENDED)],
        }
    };

    // Check if the partial file already exists and inspect its actual size
    // BEFORE creating or expanding it. If the file is missing but segments
    // claim progress, the partial file was deleted and progress must reset.
    let part_exists = part_path.is_file();
    let initial_disk_len = if part_exists {
        tokio::fs::metadata(&part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0)
    } else {
        0
    };

    // If the partial file is missing or empty while we thought we had data,
    // reset all segments to unstarted so we never resume past non-existent bytes.
    if !part_exists || initial_disk_len == 0 {
        for segment in segments.iter_mut() {
            segment.done = 0;
            segment.finished = false;
        }
    }

    // Create / pre-allocate the partial file.
    let file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .open(&part_path)
        .await
        .map_err(|e| Error::io(part_path.clone(), e))?;
    if let Some(total) = total {
        file.set_len(total)
            .await
            .map_err(|e| Error::io(part_path.clone(), e))?;
    }

    // Validate done counts against the initial on-disk length.
    for segment in segments.iter_mut() {
        if segment.end == OPEN_ENDED {
            segment.done = segment.done.min(initial_disk_len.saturating_sub(segment.start));
            segment.finished = false;
        } else {
            segment.done = segment
                .done
                .min(initial_disk_len.saturating_sub(segment.start))
                .min(segment.len().unwrap_or(0));
            segment.finished = segment.finished && segment.done >= segment.len().unwrap_or(0);
        }
    }

    *cell.segments.write() = segments;
    let received: u64 = cell
        .segments
        .read()
        .iter()
        .map(|s| s.done)
        .sum();
    cell.received.store(received, Ordering::Relaxed);
    cell.record.write().segments_planned = cell.segments.read().len() as u32;
    cell.dirty.store(true, Ordering::Relaxed);
    ctx.state.persist(cell, true)?;

    Ok(Plan {
        request_url: probe.final_url.clone(),
        part_path,
        final_path,
        total,
        validator: probe.validator(),
        pref: cell.record.read().transport_pref,
    })
}

// ---------------------------------------------------------------------------
// transfer
// ---------------------------------------------------------------------------

async fn transfer(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    plan: &Plan,
    token: &CancellationToken,
) -> Result<Outcome> {
    let count = cell.segments.read().len();
    let mut set: JoinSet<Result<()>> = JoinSet::new();
    for index in 0..count {
        set.spawn(run_segment(
            ctx.clone(),
            cell.clone(),
            plan.clone(),
            token.clone(),
            index,
        ));
    }

    let mut errors: Vec<Error> = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(e)) => errors.push(e),
            Err(join_error) => errors.push(Error::Other(format!(
                "segment task panicked: {join_error}"
            ))),
        }
    }

    if token.is_cancelled() {
        return Ok(Outcome::Stopped);
    }

    let all_done = cell.segments.read().iter().all(|s| s.is_done());
    if all_done {
        return Ok(Outcome::Finished);
    }

    // Prefer the most informative error: a fatal one if any segment hit it,
    // otherwise the first error seen, otherwise a generic complaint.
    let err = errors
        .iter()
        .position(|e| e.is_fatal())
        .map(|i| errors.swap_remove(i))
        .or_else(|| errors.pop())
        .unwrap_or_else(|| {
            Error::Other("transfer stopped before the file was complete".to_string())
        });
    Err(err)
}

async fn run_segment(
    ctx: Arc<RunCtx>,
    cell: Arc<TaskCell>,
    plan: Plan,
    token: CancellationToken,
    index: usize,
) -> Result<()> {
    let (start, end, done) = {
        let segments = cell.segments.read();
        let seg = segments
            .get(index)
            .ok_or_else(|| Error::Other(format!("segment {index} disappeared")))?;
        (seg.start, seg.end, seg.done)
    };
    let length = if end == OPEN_ENDED {
        None
    } else {
        Some(end.saturating_sub(start) + 1)
    };
    if length == Some(0) || (length.is_some() && done >= length.unwrap()) {
        mark_finished(&cell, index);
        return Ok(());
    }

    let file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&plan.part_path)
        .await
        .map_err(|e| Error::io(plan.part_path.clone(), e))?;
    let mut file = tokio::io::BufWriter::with_capacity(ctx.settings.write_buffer_bytes, file);

    let offset = start + done;
    file.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|e| Error::io(plan.part_path.clone(), e))?;

    let spec = RequestSpec::get(&plan.request_url)
        .with_range(offset, if end == OPEN_ENDED { None } else { Some(end) })
        .with_if_range(plan.validator.clone());

    let mut opened = ctx.state.net.open(&spec, plan.pref).await?;

    if opened.is_range_not_satisfiable() {
        // The server says the range does not exist: either the file is already
        // complete, or it shrank. Treat a fully-written segment as done.
        if done >= length.unwrap_or(0) {
            mark_finished(&cell, index);
            return Ok(());
        }
        return Err(Error::RangeNotSatisfiable);
    }
    if !opened.is_success() {
        return Err(Error::HttpStatus {
            status: opened.status,
            url: plan.request_url.clone(),
        });
    }
    if !opened.is_partial() {
        if offset > 0 {
            // The server ignored `Range` and restarted from byte 0: writing that
            // at our offset would corrupt the file.
            return Err(Error::RangeIgnored);
        }
        // On a 200 OK full representation, verify content-length against planned total if known.
        if let Some(cl) = opened.content_length() {
            if plan.total.is_some() && Some(cl) != plan.total {
                return Err(Error::RemoteChanged);
            }
        }
    }
    if opened.is_partial() {
        if let Some((first, last, total)) = opened.content_range() {
            if first != offset {
                return Err(Error::RangeIgnored);
            }
            if let Some(total) = total {
                if Some(total) != plan.total && plan.total.is_some() {
                    return Err(Error::RemoteChanged);
                }
            }
            if end != OPEN_ENDED && last > end {
                return Err(Error::Other(format!(
                    "server returned range ending at {last}, which exceeds segment end {end}"
                )));
            }
            if let Some(cl) = opened.content_length() {
                let expected_cl = last.saturating_sub(first) + 1;
                if cl != expected_cl {
                    return Err(Error::Other(format!(
                        "Content-Length ({cl}) does not match Content-Range length ({expected_cl})"
                    )));
                }
            }
        }
    }

    // Record which transport is actually delivering this task's bytes.
    {
        let mut record = cell.record.write();
        record.transport = Some(opened.transport);
    }

    let stall = Duration::from_secs(ctx.settings.stall_timeout_secs);
    // `synced` represents the byte offset strictly written and flushed to disk
    // for this segment, matching the safe resume point stored in redb.
    let mut synced: u64 = done;
    let mut buffered_bytes: usize = 0;
    const MAX_UNFLUSHED_BYTES: usize = 1024 * 1024; // 1 MB sync milestone

    loop {
        if token.is_cancelled() {
            break;
        }
        let chunk = tokio::time::timeout(stall, opened.body.chunk())
            .await
            .map_err(|_| Error::Stall {
                secs: stall.as_secs(),
            })??;
        let Some(chunk) = chunk else { break };
        if chunk.is_empty() {
            continue;
        }

        // Validate chunk against expected length if known.
        let to_write = if let Some(len) = length {
            let max_allowed = len.saturating_sub(synced + buffered_bytes as u64);
            if max_allowed == 0 {
                if !opened.is_partial() {
                    return Err(Error::RemoteChanged);
                } else {
                    return Err(Error::Other(
                        "server returned body exceeding planned segment length".to_string(),
                    ));
                }
            }
            if (chunk.len() as u64) > max_allowed {
                if !opened.is_partial() {
                    return Err(Error::RemoteChanged);
                } else {
                    return Err(Error::Other(
                        "server returned chunk exceeding planned segment length".to_string(),
                    ));
                }
            }
            &chunk[..]
        } else {
            &chunk[..]
        };

        if to_write.is_empty() {
            break;
        }

        file.write_all(to_write)
            .await
            .map_err(|e| Error::io(plan.part_path.clone(), e))?;

        buffered_bytes += to_write.len();
        // Update live UI counter immediately so user sees real-time reception speed.
        cell.received
            .fetch_add(to_write.len() as u64, Ordering::Relaxed);

        // Periodically flush buffer down to disk so resume milestones advance safely
        // without incurring disk flush overhead on every chunk.
        if buffered_bytes >= MAX_UNFLUSHED_BYTES {
            file.flush()
                .await
                .map_err(|e| Error::io(plan.part_path.clone(), e))?;
            synced += buffered_bytes as u64;
            buffered_bytes = 0;
            {
                let mut segments = cell.segments.write();
                if let Some(seg) = segments.get_mut(index) {
                    seg.done = synced;
                }
            }
            cell.dirty.store(true, Ordering::Relaxed);
        }
    }

    // Flush any remaining buffered data before exiting the transfer loop.
    if buffered_bytes > 0 {
        file.flush()
            .await
            .map_err(|e| Error::io(plan.part_path.clone(), e))?;
        synced += buffered_bytes as u64;
        {
            let mut segments = cell.segments.write();
            if let Some(seg) = segments.get_mut(index) {
                seg.done = synced;
            }
        }
        cell.dirty.store(true, Ordering::Relaxed);
    }

    drop(file);
    opened.body.abort();

    if token.is_cancelled() {
        return Ok(());
    }

    match length {
        Some(len) if synced == len => {
            mark_finished(&cell, index);
            Ok(())
        }
        Some(len) if synced < len => Err(Error::Other(format!(
            "segment {index} ended early ({synced} of {len} bytes)",
        ))),
        Some(len) => Err(Error::Other(format!(
            "segment {index} exceeded planned length ({synced} of {len} bytes)",
        ))),
        None => {
            // Open-ended: the server closed the stream, so this is the whole file.
            mark_finished(&cell, index);
            Ok(())
        }
    }
}

fn mark_finished(cell: &Arc<TaskCell>, index: usize) {
    let mut segments = cell.segments.write();
    if let Some(seg) = segments.get_mut(index) {
        seg.finished = true;
    }
    cell.dirty.store(true, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// completion
// ---------------------------------------------------------------------------

async fn finish(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    plan: &Plan,
    token: &CancellationToken,
) -> Result<Outcome> {
    // Optional integrity check before the file becomes visible under its final
    // name.
    let expected = cell.record.read().expected_hash.clone();
    if let Some(expected) = expected.filter(|_| ctx.settings.verify_checksums) {
        set_state(ctx, cell, TaskState::Verifying);
        cell.verify_progress.store(0, Ordering::Relaxed);
        ctx.state.log(
            LogLevel::Info,
            format!(
                "#{} verifying {} ({})",
                cell.id,
                expected.algo.as_str(),
                filename_of(cell)
            ),
        );
        let progress = Arc::new(AtomicU64::new(0));
        let watcher = {
            let cell = cell.clone();
            let progress = progress.clone();
            let token = token.clone();
            tokio::spawn(async move {
                while !token.is_cancelled() {
                    let v = progress.load(Ordering::Relaxed);
                    cell.verify_progress.store(v, Ordering::Relaxed);
                    if v == 0 {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            })
        };
        let result = hash::hash_file(
            &plan.part_path,
            expected.algo,
            Some(progress.clone()),
            Some(token.clone()),
        )
        .await;
        watcher.abort();
        let actual = result?;
        cell.record.write().computed_hash = Some(actual.clone());
        if !expected.matches(&actual) {
            cell.verify_progress.store(0, Ordering::Relaxed);
            return Err(Error::ChecksumMismatch {
                algo: expected.algo.as_str().to_string(),
                expected: expected.hex.clone(),
                actual,
            });
        }
        cell.verify_progress.store(0, Ordering::Relaxed);
        ctx.state.log(
            LogLevel::Info,
            format!("#{} checksum verified ({})", cell.id, expected.display()),
        );
    }

    // Rename into place.
    let mut final_path = plan.final_path.clone();
    if tokio::fs::try_exists(&final_path).await.unwrap_or(false) {
        match ctx.settings.conflict_policy {
            ConflictPolicy::Overwrite => {
                tokio::fs::remove_file(&final_path)
                    .await
                    .map_err(|e| Error::io(final_path.clone(), e))?;
            }
            ConflictPolicy::UniqueSuffix => {
                let unique = util::unique_path(final_path.parent().unwrap_or(&plan.final_path), &final_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                final_path = unique;
            }
            ConflictPolicy::Fail => return Err(Error::Conflict(final_path)),
        }
    }
    tokio::fs::rename(&plan.part_path, &final_path)
        .await
        .map_err(|e| Error::io(plan.part_path.clone(), e))?;

    let now = util::now_millis();
    {
        let mut record = cell.record.write();
        record.state = TaskState::Completed;
        record.finished_at = Some(now);
        record.error = None;
        record.attempts = 0;
        if let Some(total) = plan.total {
            record.total_size = Some(total);
        }
        if final_path != plan.final_path {
            if let Some(name) = final_path.file_name() {
                record.filename = name.to_string_lossy().to_string();
            }
        }
    }
    *cell.segments.write() = Vec::new();
    if let Some(total) = plan.total {
        cell.received.store(total, Ordering::Relaxed);
    }
    ctx.state.persist(cell, true)?;
    ctx.state.emit(Event::TaskStateChanged {
        id: cell.id,
        state: TaskState::Completed,
    });
    ctx.state.emit(Event::TaskCompleted {
        id: cell.id,
        path: util::display_path(&final_path),
    });
    ctx.state.emit(Event::QueueChanged);
    ctx.state.log(
        LogLevel::Info,
        format!(
            "#{} completed: {}",
            cell.id,
            util::display_path(&final_path)
        ),
    );
    Ok(Outcome::Finished)
}

// ---------------------------------------------------------------------------
// terminal helpers
// ---------------------------------------------------------------------------

fn set_state(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, state: TaskState) {
    let previous = {
        let mut record = cell.record.write();
        let previous = record.state;
        record.state = state;
        if state == TaskState::Downloading && record.started_at.is_none() {
            record.started_at = Some(util::now_millis());
        }
        previous
    };
    if previous != state {
        cell.dirty.store(true, Ordering::Relaxed);
        ctx.state.emit(Event::TaskStateChanged { id: cell.id, state });
        let durable = state.is_terminal() || state == TaskState::Downloading;
        if let Err(e) = ctx.state.persist(cell, durable) {
            ctx.state
                .log(LogLevel::Error, format!("#{} cannot persist state: {e}", cell.id));
        }
    }
}

fn stopped(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>) {
    let reason = cell.stop_reason.load(Ordering::SeqCst);
    let state = match reason {
        stop_reason::CANCEL | stop_reason::REMOVE => TaskState::Canceled,
        _ => TaskState::Paused,
    };
    let mut record = cell.record.write();
    // A `Canceled`/`Completed` state set by the supervisor wins.
    if !record.state.is_terminal() || record.state == TaskState::Failed {
        record.state = state;
    }
    let final_state = record.state;
    drop(record);
    cell.speed.write().reset();
    cell.dirty.store(true, Ordering::Relaxed);
    if let Err(e) = ctx.state.persist(cell, true) {
        ctx.state
            .log(LogLevel::Error, format!("#{} cannot persist state: {e}", cell.id));
    }
    ctx.state.emit(Event::TaskStateChanged {
        id: cell.id,
        state: final_state,
    });
    ctx.state.emit(Event::QueueChanged);
    let resumed_from = util::human_bytes(cell.received.load(Ordering::Relaxed) as f64);
    ctx.state.log(
        LogLevel::Info,
        format!(
            "#{} {} ({resumed_from} kept for resume)",
            cell.id,
            final_state.label()
        ),
    );
}

fn fail(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, error: &Error) {
    let mut record = cell.record.write();
    record.state = TaskState::Failed;
    record.error = Some(error.short());
    record.finished_at = Some(util::now_millis());
    drop(record);
    cell.speed.write().reset();
    cell.dirty.store(true, Ordering::Relaxed);
    if let Err(e) = ctx.state.persist(cell, true) {
        ctx.state
            .log(LogLevel::Error, format!("#{} cannot persist failure: {e}", cell.id));
    }
    ctx.state.emit(Event::TaskStateChanged {
        id: cell.id,
        state: TaskState::Failed,
    });
    ctx.state.emit(Event::TaskFailed {
        id: cell.id,
        error: error.short(),
    });
    ctx.state.emit(Event::QueueChanged);
    ctx.state.log(
        LogLevel::Error,
        format!("#{} {}: {}", cell.id, filename_of(cell), error.short()),
    );
}

/// Throw away all partial progress for a task (used when the remote file
/// changed or the server refuses to honour ranges).
async fn reset_progress(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>) {
    let part = cell.record.read().part_path();
    *cell.segments.write() = Vec::new();
    cell.received.store(0, Ordering::Relaxed);
    cell.speed.write().reset();
    cell.dirty.store(true, Ordering::Relaxed);
    if let Err(e) = tokio::fs::remove_file(&part).await {
        if e.kind() != std::io::ErrorKind::NotFound {
            ctx.state.log(
                LogLevel::Warn,
                format!("#{} cannot delete {}: {e}", cell.id, util::display_path(&part)),
            );
        }
    }
    {
        let mut record = cell.record.write();
        record.total_size = None;
    }
    let _ = ctx.state.persist(cell, true);
}

fn filename_of(cell: &Arc<TaskCell>) -> String {
    let record = cell.record.read();
    if record.filename.trim().is_empty() {
        record.url.clone()
    } else {
        record.filename.clone()
    }
}
