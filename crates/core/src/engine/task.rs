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
use crate::net::stack::{Opened, ProbeInfo, RequestSpec};
use crate::store::records::{RouteState, SegmentState, TaskState, OPEN_ENDED};
use crate::util;

/// What the task runner is allowed to touch.
pub(super) struct RunCtx {
    pub state: Arc<SharedState>,
    pub settings: Settings,
    /// The run generation granted by `spawn_task` (Usagi PR 3).
    pub generation: u64,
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

/// Count response lifetimes, including error/cancel exits, rather than derive
/// live activity from persisted completion milestones.
struct ActiveRequest(Arc<TaskCell>);

impl ActiveRequest {
    fn new(cell: &Arc<TaskCell>) -> Self {
        cell.active_requests.fetch_add(1, Ordering::Relaxed);
        Self(cell.clone())
    }
}

impl Drop for ActiveRequest {
    fn drop(&mut self) {
        self.0.active_requests.fetch_sub(1, Ordering::Relaxed);
    }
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
        let result = execute(&ctx, &cell, &token).await;
        // A superseded run publishes nothing: no state, error or retry. Its
        // coverage and finalize writes were already refused by the fences.
        if let Err(stale) = cell.fence(ctx.generation) {
            tracing::warn!("#{id}: {stale}; exiting without publishing");
            return;
        }
        match result {
            Ok(Outcome::Finished) => return,
            Ok(Outcome::Stopped) => {
                stopped(&ctx, &cell);
                return;
            }
            Err(e) => {
                // A changed file or a server that ignores Range is not a
                // network hiccup: throw away what we have and restart with a
                // single connection. A run that no longer owns the task must
                // not open that restart.
                let was_fallback = matches!(e, Error::RemoteChanged | Error::RangeIgnored);
                let allow_fallback = was_fallback
                    && fallback_attempts == 0
                    && !attempt_relinquished(&ctx, &cell, &token);
                if allow_fallback {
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
                    // Recovery is a bounded protocol restart, not a failed network
                    // retry. Keep the configured network budget intact, including
                    // across a pause/restart where `attempts` is persisted.
                    cell.dirty.store(true, Ordering::Relaxed);
                    continue;
                }

                let next_attempt = attempt.saturating_add(1);
                // Fatal errors, and a retryable error whose budget is spent,
                // are definitive. Pause or shutdown must not drop them:
                // publication step 5 wins over step 6. Cancel still wins
                // inside `publish_exit`.
                let definitive = e.is_fatal() || next_attempt > ctx.settings.max_retries;
                if definitive {
                    attempt = next_attempt;
                    cell.record.write().attempts = attempt;
                    fail(&ctx, &cell, &e);
                    return;
                }
                // A retry that will sleep is not a publication. Read the
                // token, the generation, and the record before sleeping, and
                // again after the sleep returns, before `execute` opens
                // another request. A lost task returns without `fail()`.
                if attempt_relinquished(&ctx, &cell, &token) {
                    publish_exit(&ctx, &cell, ExitKind::Discarded(&e));
                    return;
                }
                attempt = next_attempt;
                cell.record.write().attempts = attempt;
                let delay =
                    util::backoff(attempt, Duration::from_millis(700), Duration::from_secs(30));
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
                    _ = token.cancelled() => {}
                }
                if attempt_relinquished(&ctx, &cell, &token) {
                    publish_exit(&ctx, &cell, ExitKind::Discarded(&e));
                    return;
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
            cell.running.store(false, Ordering::Release);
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
    if cell.record.read().finalization.is_some() {
        let part = cell.record.read().part_path();
        let final_path = ctx.state.recover_finalization(cell, ctx.generation)?;
        return completed(ctx, cell, &part, &final_path);
    }
    set_state(ctx, cell, TaskState::Probing);

    let (request_url, pref, previous) = {
        let record = cell.record.read();
        let url = if record.final_url.trim().is_empty() {
            record.url.clone()
        } else {
            record.final_url.clone()
        };
        // A task whose route is not durably locked owns no partial, so its
        // provisional path is never even stat'ed here (Zed G2 review, P2):
        // `part_exists` stays false and the remote-changed reset below can
        // never act on it.
        let part_exists = !record.route_unlocked() && record.part_path().exists();
        let previous = Previous {
            etag: record.etag.clone(),
            last_modified: record.last_modified.clone(),
            size: record.total_size,
            had_segments: !cell.segments.read().is_empty(),
            part_exists,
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

    // G2: a task whose route is not durably locked owns no partial, so a
    // changed remote has nothing to discard — and `reset_progress` must
    // never act on a provisional path. The route locks below, before any
    // partial exists. `Unpersisted` (a previous attempt's lock write failed)
    // takes the same path: the lock is re-run from the snapshot.
    let route_pending = cell.record.read().route_unlocked();

    // Did the server swap the file under us?
    if !route_pending && previous.had_segments && previous.part_exists && remote_changed(&previous, &probe) {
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

    if route_pending {
        lock_route(ctx, cell, &probe).await?;
    } else {
        apply_probe(ctx, cell, &probe)?;
    }
    let plan = build_plan(ctx, cell, &probe).await?;

    // Nothing to do: an empty remote file.
    if plan.total == Some(0) {
        tokio::fs::write(&plan.part_path, [])
            .await
            .map_err(|e| Error::io(plan.part_path.clone(), e))?;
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

/// G2 route lock. Runs after a successful probe and before `build_plan`
/// takes any path or opens/preallocates a partial (contract sections 1, 3,
/// 6). Resolves the final filename (the record's user-supplied name wins,
/// then the probe's Content-Disposition hint, then the post-redirect URL),
/// classifies the ORIGINAL resolved name with the enqueue-time snapshot
/// rules, verifies/creates the category folder, applies the existing
/// collision policy, and durably publishes filename + destination + locked
/// route. Only a successful durable write lets the task continue: there is
/// no RAM-only route. Any failure is a clear, fatal task error — never a
/// silent fall back to the root or to `Other`.
async fn lock_route(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, probe: &ProbeInfo) -> Result<()> {
    // Copy the probe metadata into the record (apply_probe's first half);
    // filename selection below replaces its provisional logic entirely.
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
        record.error = None;
    }

    let (root, rules) = match &cell.record.read().route {
        RouteState::Pending { root, rules } | RouteState::Unpersisted { root, rules } => {
            (PathBuf::from(root), rules.clone())
        }
        _ => return Ok(()), // route already locked durably; nothing to do
    };

    // The filename the route is classified from: the user's own name when
    // present, otherwise the probe-derived one. Classification happens on
    // THIS name, before any collision suffix exists (Zed G2 re-review,
    // P1): a collision-adjusted `archive.tar (1).gz` must still classify
    // as `.tar.gz`, never re-classify as `.gz` on a later attempt.
    let original_filename = {
        let record = cell.record.read();
        if record.filename.trim().is_empty() {
            choose_filename(probe, &probe.final_url, cell.id)
        } else {
            record.filename.clone()
        }
    };

    let rule = crate::category::classify(&original_filename, &rules).ok_or_else(|| {
        Error::Route("no category rule matched and no `other` category exists".into())
    })?;
    let (category_id, folder) = (rule.id.clone(), rule.folder.clone());

    let dest = crate::category::prepare_category_dir(&root, &folder, &original_filename)?;

    // Collision handling at lock time, per the existing engine policy and
    // inside the locked folder only. A name conflict is a terminal routing
    // outcome, not a retryable failure (Zed G2 re-review, P2).
    let mut filename = original_filename.clone();
    let candidate = dest.join(&filename);
    if candidate.exists() {
        match ctx.settings.conflict_policy {
            ConflictPolicy::UniqueSuffix => {
                let unique = util::unique_path(&dest, &filename);
                filename = unique
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or(filename);
            }
            ConflictPolicy::Overwrite => {}
            ConflictPolicy::Fail => {
                return Err(Error::Route(format!(
                    "destination already exists: {}",
                    crate::paths::display(&candidate)
                )))
            }
        }
    }

    // Publish the lock ATOMICALLY (Zed G2 re-review, P1): the candidate is
    // staged on a clone and saved under the persistence mutex, and only a
    // successful save copies the staged fields into the live record — so
    // no concurrent flush can durably write a speculative `Locked`, and a
    // failed save leaves the live route, destination and filename exactly
    // as they were (the ORIGINAL name included: a retry re-derives the
    // route from it, never from a collision-adjusted or probe-frozen name).
    let root_display = util::display_path(&root);
    let dest_display = util::display_path(&dest);
    ctx.state
        .persist_staged(
            cell,
            |staged| {
                staged.filename = filename.clone();
                staged.dest_dir = dest_display.clone();
                staged.route = RouteState::Locked {
                    category_id: category_id.clone(),
                    root: root_display.clone(),
                };
                Some(())
            },
            |live, staged| {
                live.filename = staged.filename.clone();
                live.dest_dir = staged.dest_dir.clone();
                live.route = staged.route.clone();
            },
        )
        .map_err(|e| {
            Error::Route(format!(
                "could not persist the locked category route: {e}"
            ))
        })?;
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
    // G2: a locked category route re-verifies its destination before the
    // partial is opened — a folder swapped for a junction after the lock
    // must fail here, not be written through. Legacy/explicit destinations
    // keep the historical behaviour untouched.
    let locked_root = match &cell.record.read().route {
        RouteState::Locked { root, .. } => Some(PathBuf::from(root)),
        _ => None,
    };
    if let Some(root) = locked_root {
        let (folder, filename) = {
            let record = cell.record.read();
            (
                record
                    .dest_dir()
                    .strip_prefix(&root)
                    .ok()
                    .and_then(|rel| rel.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                record.filename.clone(),
            )
        };
        crate::category::prepare_category_dir(&root, &folder, &filename)?;
    } else {
        tokio::fs::create_dir_all(&dest_dir)
            .await
            .map_err(|e| Error::io(dest_dir.clone(), e))?;
    }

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
            Some(total) if probe.accept_ranges && total > 0 => {
                util::plan_segments(total, count, ctx.settings.min_segment_bytes)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (start, end))| SegmentState::new(i as u32, start, end))
                    .collect()
            }
            Some(total) => vec![SegmentState::new(0, 0, total.saturating_sub(1))],
            None => vec![SegmentState::new(0, 0, OPEN_ENDED)],
        }
    };

    // Check if the partial file already exists and inspect its actual size
    // BEFORE creating or expanding it. If the file is missing but segments
    // claim progress, the partial file was deleted and progress must reset.
    let (file, initial_disk_len) = ctx.state.open_partial(cell.id, ctx.generation, &part_path)?;
    let file = tokio::fs::File::from_std(file);

    // If the partial file is missing or empty while we thought we had data,
    // reset all segments to unstarted so we never resume past non-existent bytes.
    if initial_disk_len == 0 {
        for segment in segments.iter_mut() {
            segment.done = 0;
            segment.finished = false;
        }
    }

    // Create / pre-allocate the partial file.
    if let Some(total) = total {
        file.set_len(total)
            .await
            .map_err(|e| Error::io(part_path.clone(), e))?;
    }

    // Validate done counts against the initial on-disk length.
    for segment in segments.iter_mut() {
        if segment.end == OPEN_ENDED {
            segment.done = segment
                .done
                .min(initial_disk_len.saturating_sub(segment.start));
            segment.finished = false;
        } else {
            segment.done = segment
                .done
                .min(initial_disk_len.saturating_sub(segment.start))
                .min(segment.len().unwrap_or(0));
            segment.finished = segment.finished && segment.done >= segment.len().unwrap_or(0);
            // Receiving the last byte is not proof that the response ended
            // correctly. Old interrupted checkpoints must revalidate its tail.
            if !segment.finished && segment.done == segment.len().unwrap_or(0) {
                segment.done = segment.done.saturating_sub(1);
            }
        }
    }

    {
        let mut coverage = cell.segments.write();
        cell.fence(ctx.generation)?;
        *coverage = segments;
    }
    let received: u64 = cell.segments.read().iter().map(|s| s.done).sum();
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
            Err(join_error) => {
                errors.push(Error::Other(format!("segment task panicked: {join_error}")))
            }
        }
    }

    if token.is_cancelled() {
        return Ok(Outcome::Stopped);
    }

    let all_done = cell.segments.read().iter().all(|s| s.is_done());
    if errors.is_empty() && all_done {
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
        return mark_finished(&ctx, &cell, index);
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

    // Revocation (pause/cancel/remove/shutdown) must not wait for connect or
    // response headers. Dropping an unopened request touches no file.
    let mut opened = tokio::select! {
        biased;
        _ = token.cancelled() => return Ok(()),
        opened = ctx.state.net.open(&spec, plan.pref) => opened?,
    };
    let active_request = ActiveRequest::new(&cell);

    if opened.is_range_not_satisfiable() {
        // The server says the range does not exist: either the file is already
        // complete, or it shrank. Treat a fully-written segment as done.
        if length.is_some_and(|len| done >= len) {
            return mark_finished(&ctx, &cell, index);
        }
        return Err(Error::RangeNotSatisfiable);
    }
    if !opened.is_success() {
        return Err(Error::HttpStatus {
            status: opened.status,
            url: plan.request_url.clone(),
        });
    }
    let response_length = validate_response(&opened, &plan, offset, end)?;

    // Record which transport is actually delivering this task's bytes.
    {
        let mut record = cell.record.write();
        record.transport = Some(opened.transport);
    }

    let stall = Duration::from_secs(ctx.settings.stall_timeout_secs);
    // Flushed means the OS has accepted the write, not power-loss durability.
    let mut flushed: u64 = done;
    let mut buffered_bytes: usize = 0;
    // EOF is the network terminal. Cancel is too, but it must not be mistaken
    // for a body the caller still has to flush before dropping in-use.
    let mut network_eof = false;
    const MAX_UNFLUSHED_BYTES: usize = 1024 * 1024;

    loop {
        if token.is_cancelled() {
            break;
        }
        // Only the network read races revocation (F1). File writes below are
        // never raced or dropped mid-flight: a write that was submitted is
        // awaited to completion, so draining a revoked run leaves no unknown
        // write behind it.
        let chunk = tokio::select! {
            biased;
            _ = token.cancelled() => break,
            chunk = tokio::time::timeout(stall, opened.body.chunk()) => chunk
                .map_err(|_| Error::Stall {
                    secs: stall.as_secs(),
                })??,
        };
        let Some(chunk) = chunk else {
            network_eof = true;
            break;
        };
        if chunk.is_empty() {
            continue;
        }

        // Validate chunk against expected length if known.
        let received = flushed - done + buffered_bytes as u64;
        if response_length.is_some_and(|len| chunk.len() as u64 > len.saturating_sub(received)) {
            return Err(Error::InvalidResponse(
                "body exceeds the declared response range".into(),
            ));
        }
        let to_write = &chunk[..];

        if to_write.is_empty() {
            break;
        }

        // Narrow defense: a superseded run writes no further bytes. Overlap is
        // already excluded by drain-before-regrant (`running`).
        cell.fence(ctx.generation)?;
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
            flushed += buffered_bytes as u64;
            buffered_bytes = 0;
            {
                let mut segments = cell.segments.write();
                cell.fence(ctx.generation)?;
                if let Some(seg) = segments.get_mut(index) {
                    // Withhold the final byte from resume checkpoints until EOF
                    // is validated, even when the last buffer was already flushed.
                    seg.done = length.map_or(flushed, |len| flushed.min(len.saturating_sub(1)));
                }
            }
            cell.dirty.store(true, Ordering::Relaxed);
        }
    }

    // Network terminal is this drop, not the tail flush below and not the
    // `ActiveRequest` guard, which stays alive across that flush. Cancel
    // takes the same drop, so in-use does not wait out `stall` or the write.
    opened.body.end_network();
    if network_eof && !token.is_cancelled() {
        if let Some(gate) = ctx.state.net.tail_flush_gate() {
            tokio::select! {
                biased;
                _ = token.cancelled() => {}
                _ = gate.wait_for_release() => {}
            }
        }
    }

    // Flush any remaining buffered data before exiting the transfer loop.
    if buffered_bytes > 0 {
        file.flush()
            .await
            .map_err(|e| Error::io(plan.part_path.clone(), e))?;
        flushed += buffered_bytes as u64;
        {
            let mut segments = cell.segments.write();
            cell.fence(ctx.generation)?;
            if let Some(seg) = segments.get_mut(index) {
                seg.done = length.map_or(flushed, |len| flushed.min(len.saturating_sub(1)));
            }
        }
        cell.dirty.store(true, Ordering::Relaxed);
    }

    drop(file);
    // Already ended on EOF and on cancel. A path that left the body open
    // still ends it before `ActiveRequest` drops.
    opened.body.end_network();
    drop(active_request);

    if token.is_cancelled() {
        return Ok(());
    }

    if response_length.is_some_and(|len| flushed - done != len) {
        return Err(Error::Other(format!(
            "segment {index} response ended early"
        )));
    }

    match length {
        Some(len) if flushed == len => mark_finished(&ctx, &cell, index),
        Some(len) if flushed < len => Err(Error::Other(format!(
            "segment {index} ended early ({flushed} of {len} bytes)",
        ))),
        Some(len) => Err(Error::Other(format!(
            "segment {index} exceeded planned length ({flushed} of {len} bytes)",
        ))),
        None => {
            // Open-ended: the server closed the stream, so this is the whole file.
            mark_finished(&ctx, &cell, index)
        }
    }
}

/// Validate the supported single-range response before any bytes reach the file.
/// The returned length bounds the *response*, including open-ended segments.
fn validate_response(opened: &Opened, plan: &Plan, offset: u64, end: u64) -> Result<Option<u64>> {
    let invalid = |message: &str| Error::InvalidResponse(message.to_string());
    let content_length = opened.content_length();
    if opened.headers.contains_key(http::header::CONTENT_LENGTH) && content_length.is_none() {
        return Err(invalid("invalid Content-Length"));
    }
    match opened.status {
        200 => {
            if offset > 0
                || (end != OPEN_ENDED
                    && plan
                        .total
                        .is_some_and(|total| end.checked_add(1) != Some(total)))
            {
                return Err(Error::RangeIgnored);
            }
            if let (Some(expected), Some(actual)) = (plan.total, content_length) {
                if expected != actual {
                    return Err(Error::RemoteChanged);
                }
            }
            Ok(plan.total.or(content_length))
        }
        206 => {
            let header = opened
                .header(&http::header::CONTENT_RANGE)
                .ok_or_else(|| invalid("206 requires Content-Range"))?;
            if header
                .split_whitespace()
                .nth(1)
                .is_some_and(|range| range.starts_with('*'))
            {
                return Err(invalid("206 requires a satisfied byte range"));
            }
            let (first, last, total) = opened
                .content_range()
                .ok_or_else(|| invalid("malformed Content-Range"))?;
            if first != offset {
                return Err(invalid("Content-Range starts at the wrong offset"));
            }
            if let Some(expected) = plan.total {
                match total {
                    Some(actual) if actual != expected => return Err(Error::RemoteChanged),
                    None => return Err(invalid("Content-Range omits the expected total")),
                    _ => {}
                }
            }
            let expected_end = if end == OPEN_ENDED {
                total.and_then(|size| size.checked_sub(1))
            } else {
                Some(end)
            };
            if expected_end.is_some_and(|expected| last != expected) {
                // A shorter range can be legal HTTP, but this worker only supports
                // the exact requested range. Fail explicitly rather than misplace it.
                return Err(invalid("Content-Range does not cover the requested range"));
            }
            let length = last
                .checked_sub(first)
                .and_then(|n| n.checked_add(1))
                .ok_or_else(|| invalid("Content-Range length overflows"))?;
            if content_length.is_some_and(|actual| actual != length) {
                return Err(invalid("Content-Length disagrees with Content-Range"));
            }
            Ok(Some(length))
        }
        _ => Err(invalid("expected HTTP 200 or 206 with a download body")),
    }
}

fn mark_finished(ctx: &RunCtx, cell: &Arc<TaskCell>, index: usize) -> Result<()> {
    let mut segments = cell.segments.write();
    cell.fence(ctx.generation)?;
    if let Some(seg) = segments.get_mut(index) {
        if let Some(len) = seg.len() {
            seg.done = len;
        }
        seg.finished = true;
    }
    cell.dirty.store(true, Ordering::Relaxed);
    Ok(())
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
    // Completion has an empty segment layout. Sync the full backing before
    // rename so its final tail is not exempt from the progress ordering rule.
    let file = tokio::fs::OpenOptions::new().write(true).open(&plan.part_path)
        .await.map_err(|e| Error::io(plan.part_path.clone(), e))?;
    file.sync_all().await.map_err(|e| Error::io(plan.part_path.clone(), e))?;
    drop(file);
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

    // G2: re-verify a locked category destination before the rename, and
    // hold partial ownership until the rename and its persist complete
    // (the persist below already precedes release_partial).
    if let RouteState::Locked { root, .. } = &cell.record.read().route {
        let root = PathBuf::from(root);
        let (folder, filename) = {
            let record = cell.record.read();
            (
                record
                    .dest_dir()
                    .strip_prefix(&root)
                    .ok()
                    .and_then(|rel| rel.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                record.filename.clone(),
            )
        };
        crate::category::prepare_category_dir(&root, &folder, &filename)?;
    }

    // A locally recorded content digest lets recovery verify a rename whose
    // completion commit was interrupted, even when user checksums are optional.
    let verified = if ctx.settings.verify_checksums {
        cell.record.read().expected_hash.clone()
    } else {
        None
    };
    let content = match verified {
        Some(expected) => expected,
        None => {
            set_state(ctx, cell, TaskState::Verifying);
            let digest = hash::hash_file(
                &plan.part_path, crate::hash::HashAlgo::Blake3,
                Some(cell.verify_progress.clone()), Some(token.clone()),
            ).await;
            cell.verify_progress.store(0, Ordering::Relaxed);
            crate::hash::ExpectedHash::new(crate::hash::HashAlgo::Blake3, digest?)?
        }
    };
    if token.is_cancelled() {
        return Ok(Outcome::Stopped);
    }
    let final_path = ctx.state.finalize_file(
        cell, ctx.generation, &plan.part_path, &plan.final_path, content, ctx.settings.conflict_policy,
    )?;
    completed(ctx, cell, &plan.part_path, &final_path)
}

fn completed(
    ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, part: &std::path::Path,
    final_path: &std::path::Path,
) -> Result<Outcome> {
    if let Some(total) = cell.record.read().total_size {
        cell.received.store(total, Ordering::Relaxed);
    }
    ctx.state.release_partial(cell.id, part);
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
        ctx.state
            .emit(Event::TaskStateChanged { id: cell.id, state });
        let durable = state.is_terminal() || state == TaskState::Downloading;
        if let Err(e) = ctx.state.persist(cell, durable) {
            ctx.state.log(
                LogLevel::Error,
                format!("#{} cannot persist state: {e}", cell.id),
            );
        }
    }
}

/// What a draining run is trying to publish. A retry that will sleep is not
/// one of these: that path returns without calling [`publish_exit`].
#[derive(Debug)]
pub(super) enum ExitKind<'a> {
    /// Pause, shutdown, or a clean stop. No error is stored.
    Clean,
    /// Representation budget, unsupported coding, a non-restart 416, any
    /// error already classified fatal, or a retryable error whose attempt
    /// budget is exhausted. Slice 4a has the last two; the first three arrive
    /// with slice 4b and publish through this same arm.
    Definitive(&'a Error),
    /// A retryable error dropped because this run lost the task before the
    /// next attempt. Not stored as `Failed`.
    Discarded(&'a Error),
}

/// A draining run may open another request only while it still owns the task.
///
/// Callers read in this order: the cancel token, `TaskCell::fence`, then the
/// record. The booleans are the results of those reads.
pub(super) fn owns_attempt(token_cancelled: bool, generation_ok: bool, state: TaskState) -> bool {
    if token_cancelled {
        return false;
    }
    if !generation_ok {
        return false;
    }
    matches!(
        state,
        TaskState::Probing | TaskState::Downloading | TaskState::Verifying
    )
}

fn attempt_relinquished(ctx: &RunCtx, cell: &TaskCell, token: &CancellationToken) -> bool {
    let token_cancelled = token.is_cancelled();
    let generation_ok = cell.fence(ctx.generation).is_ok();
    let state = cell.record.read().state;
    !owns_attempt(token_cancelled, generation_ok, state)
}

fn stopped(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>) {
    publish_exit(ctx, cell, ExitKind::Clean);
}

fn fail(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, error: &Error) {
    publish_exit(ctx, cell, ExitKind::Definitive(error));
}

/// Publish the outcome of a current-generation run, under the record lock.
///
/// Order (amended PR 4 spec, section 5; Cino: `Failed` is sticky):
/// 1. A stale generation publishes nothing.
/// 2. `Queued`, `Completed`, and `Canceled` stay as they are.
/// 3. `Failed` stays as it is.
/// 4. `CANCEL` or `REMOVE` publishes `Canceled`.
/// 5. A definitive error publishes `Failed` and keeps `record.error`.
/// 6. `PAUSE`, `SHUTDOWN`, or a clean stop publishes `Paused`.
///
/// Success does not come through here. `completed()` publishes it, and
/// `finalize_file` already refuses a stale generation.
pub(super) fn publish_exit(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, kind: ExitKind<'_>) {
    let reason = cell.stop_reason.load(Ordering::SeqCst);
    let definitive = match &kind {
        ExitKind::Definitive(error) => Some(error.short()),
        ExitKind::Clean | ExitKind::Discarded(_) => None,
    };
    let discarded = match &kind {
        ExitKind::Definitive(error) | ExitKind::Discarded(error) => Some(error.short()),
        ExitKind::Clean => None,
    };
    let mut record = cell.record.write();
    // 1.
    if cell.generation.load(Ordering::Acquire) != ctx.generation {
        let current = cell.generation.load(Ordering::Acquire);
        drop(record);
        tracing::warn!(
            "#{}: superseded task run (generation {}, current {current}); exiting without publishing",
            cell.id,
            ctx.generation
        );
        return;
    }
    let prior = record.state;
    // 2 and 3. The draining run does not own these.
    if matches!(
        prior,
        TaskState::Queued | TaskState::Completed | TaskState::Canceled | TaskState::Failed
    ) {
        drop(record);
        if prior == TaskState::Queued {
            if let Some(text) = discarded {
                ctx.state.log(
                    LogLevel::Warn,
                    format!("#{} discarded error while state is queued: {text}", cell.id),
                );
            }
        }
        announce_exit(ctx, cell, prior, None);
        return;
    }
    // 4, then 5, then 6.
    // G2: cancelling a task must NOT clear its routing metadata (Zed G2
    // review, P2). `Canceled` is resumable in this engine, and clearing
    // the snapshot here would silently turn a resumed task into a legacy
    // task routed by whatever the record's provisional fields happen to
    // hold. The route metadata — pending snapshot or durable lock — is
    // part of the task and survives cancel exactly like its destination.
    // Paused likewise keeps it (it resumes into the lock, per the
    // contract's paused-enqueue case).
    let failed = if reason == stop_reason::CANCEL || reason == stop_reason::REMOVE {
        record.state = TaskState::Canceled;
        None
    } else if let Some(text) = definitive {
        record.state = TaskState::Failed;
        record.error = Some(text.clone());
        record.finished_at = Some(util::now_millis());
        Some(text)
    } else {
        record.state = TaskState::Paused;
        None
    };
    let final_state = record.state;
    drop(record);
    announce_exit(ctx, cell, final_state, failed);
}

fn announce_exit(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, state: TaskState, failed: Option<String>) {
    cell.speed.write().reset();
    cell.dirty.store(true, Ordering::Relaxed);
    if let Err(e) = ctx.state.persist(cell, true) {
        let what = if failed.is_some() { "failure" } else { "state" };
        ctx.state.log(
            LogLevel::Error,
            format!("#{} cannot persist {what}: {e}", cell.id),
        );
    }
    ctx.state.emit(Event::TaskStateChanged { id: cell.id, state });
    if let Some(error) = failed {
        ctx.state.emit(Event::TaskFailed {
            id: cell.id,
            error: error.clone(),
        });
        ctx.state.log(
            LogLevel::Error,
            format!("#{} {}: {error}", cell.id, filename_of(cell)),
        );
    } else {
        let resumed_from = util::human_bytes(cell.received.load(Ordering::Relaxed) as f64);
        ctx.state.log(
            LogLevel::Info,
            format!("#{} {} ({resumed_from} kept for resume)", cell.id, state.label()),
        );
    }
    ctx.state.emit(Event::QueueChanged);
}

/// Throw away all partial progress for a task (used when the remote file
/// changed or the server refuses to honour ranges).
async fn reset_progress(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>) {
    // G2: a task whose route is not durably locked owns no partial; never
    // touch its provisional path (Zed G2 review, P2). In-memory progress
    // still resets so a fallback restart begins clean.
    {
        // A superseded run must not reset, or delete, the current run's data.
        let coverage = cell.segments.read();
        if let Err(stale) = cell.fence(ctx.generation) {
            tracing::warn!("#{}: {stale}; progress reset refused", cell.id);
            return;
        }
        drop(coverage);
    }
    if cell.record.read().route_unlocked() {
        *cell.segments.write() = Vec::new();
        cell.received.store(0, Ordering::Relaxed);
        cell.speed.write().reset();
        cell.dirty.store(true, Ordering::Relaxed);
        let mut record = cell.record.write();
        record.total_size = None;
        drop(record);
        let _ = ctx.state.persist(cell, true);
        return;
    }
    let part = cell.record.read().part_path();
    *cell.segments.write() = Vec::new();
    cell.received.store(0, Ordering::Relaxed);
    cell.speed.write().reset();
    cell.dirty.store(true, Ordering::Relaxed);
    if ctx.state.owns_partial(cell.id, &part) {
        if let Err(e) = tokio::fs::remove_file(&part).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                ctx.state.log(
                    LogLevel::Warn,
                    format!(
                        "#{} cannot delete {}: {e}",
                        cell.id,
                        util::display_path(&part)
                    ),
                );
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{AddRequest, EngineBuilder};
    use crate::paths::Paths;

    /// Usagi PR 3: segment coverage from a superseded run is refused, and a
    /// stale run cannot reset (or delete) the current run's progress.
    #[tokio::test(flavor = "multi_thread")]
    async fn superseded_generation_cannot_cover_or_reset() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = EngineBuilder::new()
            .paths(Paths {
                root: root.into(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs/test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.into()),
            })
            .idle(true)
            .build()
            .unwrap();
        let id = engine
            .add(AddRequest::new("http://127.0.0.1:9/fenced.bin").start_paused(true))
            .unwrap();
        let cell = engine.state.cell(id).unwrap();
        *cell.segments.write() = vec![SegmentState::new(0, 0, 9), SegmentState::new(1, 10, 19)];
        cell.segments.write()[1].done = 4;
        cell.generation.store(3, Ordering::Release);
        let stale = RunCtx { state: engine.state.clone(), settings: engine.settings(), generation: 2 };
        let current = RunCtx { state: engine.state.clone(), settings: engine.settings(), generation: 3 };

        assert!(matches!(
            mark_finished(&stale, &cell, 0),
            Err(Error::StaleGeneration { stale: 2, current: 3 })
        ));
        assert!(!cell.segments.read()[0].finished, "stale run published coverage");
        let stale = Arc::new(stale);
        reset_progress(&stale, &cell).await;
        assert_eq!(cell.segments.read().len(), 2, "stale run reset current progress");
        assert_eq!(cell.segments.read()[1].done, 4);

        mark_finished(&current, &cell, 0).unwrap();
        assert!(cell.segments.read()[0].finished);
        engine.shutdown();
    }

    /// A resume that lands while the revoked run is still draining must
    /// survive that run's own stop publication (garen-pc 2/20 race).
    #[tokio::test(flavor = "multi_thread")]
    async fn resume_during_drain_is_not_overwritten_by_stop() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = EngineBuilder::new()
            .paths(Paths {
                root: root.into(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs/test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.into()),
            })
            .idle(true)
            .build()
            .unwrap();
        let id = engine
            .add(AddRequest::new("http://127.0.0.1:9/drain.bin").start_paused(true))
            .unwrap();
        let cell = engine.state.cell(id).unwrap();
        let ctx = Arc::new(RunCtx { state: engine.state.clone(), settings: engine.settings(), generation: 0 });
        // The revoked run is still draining, so no new run may be admitted.
        cell.running.store(true, Ordering::SeqCst);
        for reason in [stop_reason::PAUSE, stop_reason::CANCEL] {
            // Pause/cancel revoked the run; resume_task then queued the task
            // and reset the reason, all before the run drained.
            cell.stop_reason.store(reason, Ordering::SeqCst);
            cell.record.write().state = TaskState::Queued;
            cell.stop_reason.store(stop_reason::NONE, Ordering::SeqCst);
            stopped(&ctx, &cell);
            assert_eq!(cell.state(), TaskState::Queued, "resume lost (reason {reason})");
        }
        // Without a resume, the stop is still published.
        cell.record.write().state = TaskState::Downloading;
        cell.stop_reason.store(stop_reason::PAUSE, Ordering::SeqCst);
        stopped(&ctx, &cell);
        assert_eq!(cell.state(), TaskState::Paused);
        // Cino: Failed is sticky. A pause publication must not hide it, and
        // fail() must not take a task that a resume already re-queued.
        {
            let mut record = cell.record.write();
            record.state = TaskState::Failed;
            record.error = Some("kept".into());
        }
        cell.stop_reason.store(stop_reason::PAUSE, Ordering::SeqCst);
        stopped(&ctx, &cell);
        assert_eq!(cell.state(), TaskState::Failed);
        assert_eq!(cell.record.read().error.as_deref(), Some("kept"));
        cell.record.write().state = TaskState::Queued;
        cell.record.write().error = None;
        fail(&ctx, &cell, &Error::Other("dropped".into()));
        assert_eq!(cell.state(), TaskState::Queued);
        assert!(cell.record.read().error.is_none());
        cell.running.store(false, Ordering::SeqCst);
        engine.shutdown();
    }
}
