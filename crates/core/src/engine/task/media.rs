//! Run a task whose address is a playlist: fetch its pieces, then join them.
//!
//! Pieces live in a folder beside the partial file. `job` in that folder names
//! the stream and lists every finished piece, so a pause, a crash or an
//! expired link costs at most the pieces that were on their way.

use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;

use tokio::io::AsyncSeekExt;

use super::*;
use crate::media::join::{self, Kind, Piece};
use crate::media::resolve::{self, Part, Resolved};
use crate::media::{MediaChoice, MediaRole};

/// Servers count connections per visitor; more than this gains nothing.
const MAX_WORKERS: u32 = 8;
/// A single long file is fetched in ranges of this size.
const RANGE_BYTES: u64 = 8 * 1024 * 1024;

/// Where the pieces of the task with this partial file are kept.
pub(in crate::engine) fn work_dir(part: &Path) -> PathBuf {
    let mut name = part.as_os_str().to_owned();
    name.push(".d");
    name.into()
}

struct Slot {
    part: Part,
    path: PathBuf,
    /// Where the part begins in `path`.
    at: u64,
}

struct Job {
    dir: PathBuf,
    sources: Vec<(MediaRole, Vec<Slot>)>,
    sound_only: bool,
    /// Size by the playlist's own word.
    bytes: Option<u64>,
    journal: parking_lot::Mutex<std::fs::File>,
    /// Length of each finished part.
    done: parking_lot::Mutex<Vec<Vec<Option<u64>>>>,
}

impl Job {
    fn received(&self) -> u64 {
        self.done.lock().iter().flatten().flatten().sum()
    }

    /// Size of all parts, going by the finished ones.
    fn estimate(&self) -> Option<u64> {
        let done = self.done.lock();
        let mut total = 0;
        for ((_, slots), done) in self.sources.iter().zip(done.iter()) {
            let known: Option<u64> = slots
                .iter()
                .map(|slot| slot.part.range.map(|(from, to)| to - from + 1))
                .sum();
            if let Some(known) = known {
                total += known;
                continue;
            }
            let (mut bytes, mut secs, mut all) = (0, 0.0, 0.0);
            for (slot, done) in slots.iter().zip(done) {
                all += slot.part.secs;
                if let Some(length) = done {
                    bytes += length;
                    secs += slot.part.secs;
                }
            }
            if secs <= 0.0 {
                return self.bytes;
            }
            total += (bytes as f64 * all / secs) as u64;
        }
        Some(total)
    }
}

/// `None` when the address holds no playlist after all: the caller downloads
/// it like any other file.
pub(super) async fn run(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    url: &str,
    choice: &MediaChoice,
    token: &CancellationToken,
) -> Result<Option<Outcome>> {
    let job = loop {
        let job = tokio::select! {
            biased;
            _ = token.cancelled() => return Ok(Some(Outcome::Stopped)),
            job = prepare(ctx, cell, url, choice) => job?,
        };
        let Some(job) = job else {
            return Ok(None);
        };
        let job = Arc::new(job);
        let received = job.received();
        set_state(ctx, cell, TaskState::Downloading);
        let result = fetch(ctx, cell, &job, token).await;
        cell.received.store(job.received(), Ordering::Relaxed);
        match result {
            Ok(Outcome::Finished) => break job,
            Ok(Outcome::Stopped) => return Ok(Some(Outcome::Stopped)),
            // Part addresses are often signed for minutes. The playlist
            // hands out new ones. If those bring nothing, it is not expiry.
            Err(e) if e.is_expired_link() && job.received() > received => {}
            Err(e) => return Err(e),
        }
    };

    set_state(ctx, cell, TaskState::Verifying);
    let (part_path, final_path) = {
        let record = cell.record.read();
        (record.part_path(), record.final_path())
    };
    let length = {
        let (job, token, part_path) = (job.clone(), token.clone(), part_path.clone());
        tokio::task::spawn_blocking(move || join_parts(&job, &part_path, &token))
            .await
            .map_err(|e| Error::Other(format!("joining the stream stopped: {e}")))?
    };
    let length = match length {
        Ok(length) => length,
        Err(_) if token.is_cancelled() => return Ok(Some(Outcome::Stopped)),
        Err(e) => {
            return Err(match e.kind() {
                std::io::ErrorKind::PermissionDenied if e.raw_os_error().is_none() => {
                    crate::media::MediaError::DrmProtected("encrypted samples".into()).into()
                }
                std::io::ErrorKind::InvalidData | std::io::ErrorKind::Other
                    if e.raw_os_error().is_none() =>
                {
                    // The pieces are no use for another try either.
                    let _ = std::fs::remove_dir_all(&job.dir);
                    Error::Unsupported(e.to_string())
                }
                _ => Error::io(part_path, e),
            });
        }
    };
    {
        let mut record = cell.record.write();
        let _segments = cell.segments.write();
        cell.fence(ctx.generation)?;
        record.total_size = Some(length);
        cell.received.store(length, Ordering::Relaxed);
        cell.bump_persist_epoch();
    }
    ctx.state.persist_owned(cell, true, Some(ctx.generation))?;
    let plan = Plan {
        family_paths: None,
        route: None,
        allocation_epoch: 0,
        request_url: url.to_string(),
        part_path,
        final_path,
        total: Some(length),
        if_range: None,
        pref: TransportPref::Auto,
        bound: None,
        method_get: true,
    };
    finish(ctx, cell, &plan, token).await.map(Some)
}

/// A request for something the playlist names. Another host gets what a
/// browser would send it: the page's origin, and no cookies.
fn piece_spec(ctx: &RunCtx, cell: &TaskCell, url: &str) -> Result<RequestSpec> {
    let mut spec = spec_with_task_headers(ctx, RequestSpec::get(url), cell)?;
    let origin = |url: &str| Url::parse(url).ok().map(|url| url.origin());
    let (own, page) = {
        let record = cell.record.read();
        (origin(&record.url), record.referer.clone())
    };
    if own.is_some() && own == origin(url) {
        return Ok(spec);
    }
    let page = page.or_else(|| {
        capture_context(ctx, cell)
            .ok()??
            .headers
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("referer"))
            .map(|(_, value)| value)
    });
    spec.extra_headers
        .retain(|(name, _)| name.eq_ignore_ascii_case("user-agent"));
    if let Some(page) = page.as_deref().and_then(origin).filter(|o| o.is_tuple()) {
        let page = page.ascii_serialization();
        spec = spec
            .with_header("Referer", &format!("{page}/"))
            .with_header("Origin", &page);
    }
    Ok(spec)
}

async fn prepare(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    url: &str,
    choice: &MediaChoice,
) -> Result<Option<Job>> {
    let pref = cell.record.read().transport_pref;
    let net = &ctx.state.net;
    let spec = spec_with_task_headers(ctx, RequestSpec::get(url), cell)?;
    let Some(text) = resolve::read_text(net, &spec, pref).await? else {
        return Ok(None);
    };
    let load = |url: String| async move {
        let spec = piece_spec(ctx, cell, &url)?;
        let text = resolve::read_text(net, &spec, pref).await?;
        let text = text.ok_or_else(|| Error::Unsupported("a playlist is missing".into()))?;
        Ok((text.url, text.body))
    };
    let Some(mut stream) = resolve::resolve(load, &text.url, &text.body, choice).await? else {
        return Ok(None);
    };
    for source in &mut stream.sources {
        split_whole(ctx, cell, &mut source.parts, pref).await?;
    }

    let named = {
        let record = cell.record.read();
        !record.route_unlocked() && ctx.state.owns_partial(cell.id, &record.part_path())
    };
    if !named {
        let ending = match stream.subtitle() {
            true => resolve::subtitle_suffix(&stream.sources[0].parts[0].url),
            false => {
                let mut kinds: Vec<Kind> = Vec::new();
                for source in &stream.sources {
                    kinds.push(look(ctx, cell, &source.parts[0], pref).await?);
                }
                join::ending(&kinds, stream.sound_only)?
            }
        };
        let current = cell.record.read().filename.clone();
        let from_url = Url::parse(url)
            .ok()
            .and_then(|url| util::filename_from_url(&url));
        let title = match current.trim() {
            "" => resolve::title_from_url(url),
            name if Some(name) == from_url.as_deref() => resolve::title_from_url(url),
            name => resolve::stem(name).to_string(),
        };
        let name = format!("{title}.{ending}");
        cell.record.write().filename = name.clone();
        let probe = ProbeInfo {
            url: url.to_string(),
            final_url: text.url.clone(),
            status: 200,
            size: None,
            accept_ranges: true,
            etag: None,
            last_modified: None,
            filename_hint: Some(name),
            content_type: None,
            transport: text.transport,
            learned_alt_svc: None,
            headers: Default::default(),
        };
        if cell.record.read().route_unlocked() {
            lock_route(ctx, cell, &probe).await?;
        } else {
            apply_probe_hints(ctx, cell, &probe)?;
        }
    }
    prepare_destination(cell).await?;
    let part_path = cell.record.read().part_path();
    ctx.state.open_partial(
        cell.id,
        ctx.generation,
        &part_path,
        ctx.settings.conflict_policy == ConflictPolicy::Overwrite,
    )?;

    let job = open_job(work_dir(&part_path), stream).map_err(|e| Error::io(part_path, e))?;
    {
        let mut record = cell.record.write();
        let mut segments = cell.segments.write();
        cell.fence(ctx.generation)?;
        segments.clear();
        record.error = None;
        record.link_refresh = LinkRefresh::None;
        record.accept_ranges = true;
        record.total_size = job.estimate();
        if let Some(media) = &mut record.media {
            media.claimed = true;
            media.received = job.received();
        }
        cell.received.store(job.received(), Ordering::Relaxed);
        cell.bump_persist_epoch();
    }
    ctx.state.persist_owned(cell, true, Some(ctx.generation))?;
    ctx.state.log(
        LogLevel::Info,
        format!(
            "#{} {} - stream of {} part(s)",
            cell.id,
            filename_of(cell),
            job.sources
                .iter()
                .map(|(_, slots)| slots.len())
                .sum::<usize>()
        ),
    );
    Ok(Some(job))
}

/// Cut a stream that is one long file into ranges, if its server agrees.
async fn split_whole(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    parts: &mut Vec<Part>,
    pref: TransportPref,
) -> Result<()> {
    let [whole] = &parts[..] else {
        return Ok(());
    };
    if whole.range.is_some() {
        return Ok(());
    }
    let spec = piece_spec(ctx, cell, &whole.url)?;
    let mut headers = spec.extra_headers;
    if let Some(agent) = spec.user_agent_override {
        headers.push(("User-Agent".into(), agent));
    }
    let probe = ctx
        .state
        .net
        .probe_with_headers(&whole.url, pref, &headers)
        .await?;
    let Some(size) = probe.size.filter(|size| *size > RANGE_BYTES) else {
        return Ok(());
    };
    if !probe.accept_ranges || !(200..300).contains(&probe.status) {
        return Ok(());
    }
    let whole = whole.clone();
    *parts = (0..size.div_ceil(RANGE_BYTES))
        .map(|index| {
            let from = index * RANGE_BYTES;
            let to = (from + RANGE_BYTES).min(size) - 1;
            Part {
                range: Some((from, to)),
                secs: whole.secs * (to - from + 1) as f64 / size as f64,
                joined: index > 0,
                ..whole.clone()
            }
        })
        .collect();
    Ok(())
}

/// Read just enough of a stream to know its format.
async fn look(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    part: &Part,
    pref: TransportPref,
) -> Result<Kind> {
    let mut spec = piece_spec(ctx, cell, &part.url)?;
    if let Some((from, to)) = part.range {
        spec = spec.with_range(from, Some(to));
    }
    let mut opened = ctx.state.net.open(&spec, pref, false).await?;
    check(&opened, &part.url)?;
    let skip = match part.range {
        Some((from, _)) if !opened.is_partial() => from as usize,
        _ => 0,
    };
    let mut head = Vec::new();
    let stall = Duration::from_secs(ctx.settings.stall_timeout_secs);
    while head.len() < skip + join::HEAD_BYTES {
        let chunk = tokio::time::timeout(stall, opened.body.chunk())
            .await
            .map_err(|_| Error::Stall {
                secs: stall.as_secs(),
            })??;
        let Some(chunk) = chunk else {
            break;
        };
        head.extend_from_slice(&chunk);
    }
    opened.body.end_network();
    Ok(join::recognize(head.get(skip..).unwrap_or_default())?)
}

fn check(opened: &Opened, url: &str) -> Result<()> {
    if !opened.is_success() {
        return Err(Error::HttpStatus {
            status: opened.status,
            url: crate::media::redacted_url(url),
            retry_after: util::retry_after_for(opened.status, &opened.headers),
        });
    }
    if !crate::net::content_coding_is_identity(
        crate::net::content_encoding(&opened.headers).as_deref(),
    ) {
        return Err(Error::UnsupportedCoding);
    }
    if opened
        .header(&http::header::CONTENT_TYPE)
        .is_some_and(|kind| kind.to_ascii_lowercase().starts_with("text/html"))
    {
        return Err(Error::Unsupported(
            "the site answered with a web page instead of the stream".into(),
        ));
    }
    Ok(())
}

/// Lay out the files and take over what an earlier run left behind.
fn open_job(dir: PathBuf, stream: Resolved) -> std::io::Result<Job> {
    let mut print = blake3::Hasher::new();
    let mut sources = Vec::new();
    for (index, source) in stream.sources.into_iter().enumerate() {
        print.update(source.role.as_str().as_bytes());
        let mut slots: Vec<Slot> = Vec::new();
        for (number, part) in source.parts.into_iter().enumerate() {
            // Signatures and hosts change between visits; the last word of
            // the address and the range do not.
            let name = Url::parse(&part.url)
                .ok()
                .and_then(|url| Some(url.path_segments()?.next_back()?.to_string()));
            print.update(format!("{name:?} {:?}\n", part.range).as_bytes());
            let (path, at) = match slots.last() {
                Some(last) if part.joined => {
                    let length = last.part.range.map_or(0, |(from, to)| to - from + 1);
                    (last.path.clone(), last.at + length)
                }
                _ => (dir.join(format!("{index}-{number}")), 0),
            };
            slots.push(Slot { part, path, at });
        }
        sources.push((source.role, slots));
    }
    let print = format!("{} {}", print.finalize().to_hex(), stream.sound_only);

    let mut done: Vec<Vec<Option<u64>>> = sources
        .iter()
        .map(|(_, slots)| vec![None; slots.len()])
        .collect();
    let journal = dir.join("job");
    let old = std::fs::read_to_string(&journal).unwrap_or_default();
    let mut lines = old.lines();
    if lines.next() == Some(print.as_str()) {
        for line in lines {
            let numbers: Vec<u64> = line.split(' ').filter_map(|n| n.parse().ok()).collect();
            let [source, part, length] = numbers[..] else {
                continue;
            };
            let slot = sources
                .get(source as usize)
                .and_then(|(_, slots)| slots.get(part as usize));
            let Some(slot) = slot else {
                continue;
            };
            let on_disk = std::fs::metadata(&slot.path).map_or(0, |file| file.len());
            if on_disk >= slot.at + length {
                done[source as usize][part as usize] = Some(length);
            }
        }
    } else {
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&journal, format!("{print}\n"))?;
    }
    let mut journal = std::fs::OpenOptions::new().append(true).open(&journal)?;
    if !old.is_empty() && !old.ends_with('\n') {
        // A crash cut the last line short.
        writeln!(journal)?;
    }
    Ok(Job {
        dir,
        sources,
        sound_only: stream.sound_only,
        bytes: stream.bytes,
        journal: parking_lot::Mutex::new(journal),
        done: parking_lot::Mutex::new(done),
    })
}

async fn fetch(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    job: &Arc<Job>,
    token: &CancellationToken,
) -> Result<Outcome> {
    let mut queue: Vec<(usize, usize)> = Vec::new();
    for (source, done) in job.done.lock().iter().enumerate() {
        let missing = done.iter().enumerate().filter(|(_, done)| done.is_none());
        queue.extend(missing.map(|(part, _)| (source, part)));
    }
    // Sound and picture advance together, which also keeps the estimate fair.
    queue.sort_by(|a, b| {
        let place =
            |(source, part): (usize, usize)| part as f64 / job.sources[source].1.len() as f64;
        place(*a).total_cmp(&place(*b))
    });
    let queue = Arc::new(parking_lot::Mutex::new(VecDeque::from(queue)));
    let stop = token.child_token();
    let workers = ctx.settings.segments_per_task.clamp(1, MAX_WORKERS) as usize;
    let mut set = tokio::task::JoinSet::new();
    for lane in 0..workers.min(queue.lock().len()) {
        let (ctx, cell, job) = (ctx.clone(), cell.clone(), job.clone());
        let (queue, stop) = (queue.clone(), stop.clone());
        set.spawn(async move {
            loop {
                let next = queue.lock().pop_front();
                let Some((source, part)) = next else {
                    return Ok(());
                };
                let slot = &job.sources[source].1[part];
                let Some(length) = fetch_part(&ctx, &cell, slot, lane, &stop).await? else {
                    return Ok(());
                };
                cell.fence(ctx.generation)?;
                writeln!(job.journal.lock(), "{source} {part} {length}")
                    .map_err(|e| Error::io(job.dir.join("job"), e))?;
                job.done.lock()[source][part] = Some(length);
                let received = cell.received.load(Ordering::Relaxed);
                let mut record = cell.record.write();
                record.total_size = job.estimate().map(|total| total.max(received));
                if let Some(media) = &mut record.media {
                    media.received = job.received();
                }
                drop(record);
                cell.dirty.store(true, Ordering::Relaxed);
            }
        });
    }
    let mut result = Ok(());
    while let Some(joined) = set.join_next().await {
        let ended = joined.unwrap_or_else(|e| Err(Error::Other(format!("a part failed: {e}"))));
        if let Err(e) = ended {
            // Let the others put their file away, then report the first.
            stop.cancel();
            if result.is_ok() {
                result = Err(e);
            }
        }
    }
    if token.is_cancelled() {
        return Ok(Outcome::Stopped);
    }
    result.map(|()| Outcome::Finished)
}

/// Fetch one part into its place. `None` when told to stop.
async fn fetch_part(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    slot: &Slot,
    lane: usize,
    stop: &CancellationToken,
) -> Result<Option<u64>> {
    let mut attempt = 0;
    loop {
        let counted = AtomicU64::new(0);
        let result = tokio::select! {
            biased;
            _ = stop.cancelled() => Ok(None),
            result = fetch_once(ctx, cell, slot, lane, stop, &counted) => result,
        };
        if matches!(result, Ok(Some(_))) {
            return result;
        }
        // These bytes will be sent again.
        cell.received
            .fetch_sub(counted.load(Ordering::Relaxed), Ordering::Relaxed);
        let error = match result {
            Ok(_) => return Ok(None),
            Err(Error::BudgetClientReopen) => continue,
            Err(e) => e,
        };
        attempt += 1;
        if error.is_fatal() || error.is_rate_limited() || attempt > ctx.settings.max_retries {
            return Err(error);
        }
        let wait = error.retry_delay(attempt).unwrap_or_else(|| {
            util::backoff(attempt, Duration::from_millis(500), Duration::from_secs(15))
        });
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = stop.cancelled() => return Ok(None),
        }
    }
}

async fn fetch_once(
    ctx: &Arc<RunCtx>,
    cell: &Arc<TaskCell>,
    slot: &Slot,
    lane: usize,
    stop: &CancellationToken,
    counted: &AtomicU64,
) -> Result<Option<u64>> {
    let part = &slot.part;
    let mut spec = piece_spec(ctx, cell, &part.url)?;
    if let Some((from, to)) = part.range {
        spec = spec.with_range(from, Some(to));
    }
    let pref = cell.record.read().transport_pref;
    let mut opened = ctx
        .state
        .net
        .open_observed(
            &spec,
            pref,
            &cell.lanes,
            cell.id,
            ctx.generation,
            lane,
            applicable_budget(ctx, cell).is_some(),
        )
        .await?;
    let _active = ActiveRequest::new(cell);
    check(&opened, &part.url)?;
    {
        let mut record = cell.record.write();
        record.transport_summary.observe(opened.transport);
        record.transport = record.transport_summary.legacy();
    }
    let wanted = part.range.map(|(from, to)| to - from + 1);
    // A server without ranges sends the whole file: take the part out of it.
    let mut skip = 0;
    if let Some((from, _)) = part.range {
        if !opened.is_partial() {
            skip = from;
        } else if opened
            .content_range()
            .is_some_and(|(start, ..)| start != from)
        {
            return Err(Error::InvalidResponse(
                "the server sent another range than asked for".into(),
            ));
        }
    }
    let expected = wanted.or_else(|| opened.content_length());

    let disk = |e| Error::io(slot.path.clone(), e);
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    let mut file = options.open(&slot.path).await.map_err(disk)?;
    if !part.joined && part.range.is_none() {
        file.set_len(0).await.map_err(disk)?;
    }
    file.seek(std::io::SeekFrom::Start(slot.at))
        .await
        .map_err(disk)?;
    let mut file = tokio::io::BufWriter::with_capacity(ctx.settings.write_buffer_bytes, file);

    let stall = Duration::from_secs(ctx.settings.stall_timeout_secs);
    let mut budgeted: Option<BudgetedPayload> = None;
    let mut length = 0;
    while wanted.is_none_or(|wanted| length < wanted) {
        if budgeted.is_none() {
            if let Some(budget) = applicable_budget(ctx, cell) {
                if opened.h12_read_timeout {
                    opened.body.end_network();
                    return Err(Error::BudgetClientReopen);
                }
                budgeted = Some(BudgetedPayload::new(budget));
            }
        }
        let chunk = match &mut budgeted {
            Some(payload) => {
                let chunk = payload.next(&mut opened.body, stop, stall).await?;
                if payload.revoked {
                    return Ok(None);
                }
                chunk
            }
            None => tokio::time::timeout(stall, opened.body.chunk())
                .await
                .map_err(|_| Error::Stall {
                    secs: stall.as_secs(),
                })??,
        };
        let Some(mut chunk) = chunk else {
            break;
        };
        let skipped = skip.min(chunk.len() as u64);
        skip -= skipped;
        chunk = chunk.slice(skipped as usize..);
        if let Some(wanted) = wanted {
            chunk.truncate(usize::try_from(wanted - length).unwrap_or(usize::MAX));
        }
        file.write_all(&chunk).await.map_err(disk)?;
        length += chunk.len() as u64;
        counted.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        cell.received
            .fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    opened.body.end_network();
    if expected.is_some_and(|expected| expected != length) {
        return Err(Error::Other(format!(
            "a part of the stream ended early ({length} bytes)"
        )));
    }
    file.flush().await.map_err(disk)?;
    // The journal must never promise bytes the disk does not have.
    file.get_ref().sync_data().await.map_err(disk)?;
    Ok(Some(length))
}

fn join_parts(job: &Job, out: &Path, token: &CancellationToken) -> std::io::Result<u64> {
    let sources: Vec<(MediaRole, Vec<Piece>)> = job
        .sources
        .iter()
        .map(|(role, slots)| {
            let files = slots.iter().filter(|slot| !slot.part.joined);
            let pieces = files.map(|slot| Piece {
                path: slot.path.clone(),
                init: slot.part.init,
                restart: slot.part.restart,
            });
            (*role, pieces.collect())
        })
        .collect();
    let mut out = std::fs::OpenOptions::new().write(true).open(out)?;
    join::join(&sources, job.sound_only, &job.dir, &mut out, &|| {
        token.is_cancelled()
    })
}
