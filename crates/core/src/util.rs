//! Small helpers: filenames, sizes, durations, HTTP header parsing.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use percent_encoding::percent_decode_str;
use url::Url;

/// Unix epoch milliseconds (0 if the clock is before the epoch).
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Monotonic "now" for speed sampling.
pub fn now_mono() -> std::time::Instant {
    std::time::Instant::now()
}

const UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

/// `1536.0 -> "1.50 MiB"`.
pub fn human_bytes(bytes: f64) -> String {
    if !bytes.is_finite() || bytes < 0.0 {
        return "-".to_string();
    }
    let mut v = bytes;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{v:.0} {}", UNITS[i])
    } else if v < 10.0 {
        format!("{v:.2} {}", UNITS[i])
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// `None -> "unknown"`.
pub fn human_bytes_opt(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) => human_bytes(b as f64),
        None => "unknown".to_string(),
    }
}

/// Bytes per second rendered as a speed.
pub fn human_speed(bps: f64) -> String {
    if !bps.is_finite() || bps < 1.0 {
        "-- B/s".to_string()
    } else {
        format!("{}/s", human_bytes(bps))
    }
}

/// Seconds rendered as `1h 04m`, `3m 12s`, `42s` or `--`.
pub fn human_eta(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 || seconds > 86400.0 * 30.0 {
        return "--".to_string();
    }
    let s = seconds.round() as u64;
    if s == 0 {
        return "soon".to_string();
    }
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {sec:02}s")
    } else {
        format!("{sec}s")
    }
}

/// Milliseconds rendered compactly (`2.4s`, `13m 05s`).
pub fn human_duration_ms(ms: i64) -> String {
    if ms < 0 {
        return "--".to_string();
    }
    if ms < 1000 {
        return format!("{ms}ms");
    }
    human_eta(ms as f64 / 1000.0)
}

/// `\\?\C:\foo` -> `C:\foo` (display form, no `\\?\` prefix).
pub fn display_path(path: &Path) -> String {
    dunce::simplified(path).display().to_string()
}

/// Unix millis -> `YYYY-MM-DD HH:MM` in local time (no chrono dependency: we
/// do the civil-date arithmetic ourselves, which is enough for a list view).
pub fn format_timestamp(millis: i64) -> String {
    if millis <= 0 {
        return "-".to_string();
    }
    let utc = millis / 1000;
    format_civil(utc + local_time::offset_secs(utc))
}

/// Seconds to add to `utc` (unix seconds) for the computer's local time.
pub fn local_offset_secs(utc: i64) -> i64 {
    local_time::offset_secs(utc)
}

/// Seconds since 1970-01-01 on the wall clock being shown -> text.
fn format_civil(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// Offset of the Windows time zone from UTC. Other systems show UTC.
#[allow(unsafe_code)]
mod local_time {
    /// Seconds to add to `utc` (unix seconds). Uses the daylight-saving rule
    /// in force at that moment, not today's. 0 when Windows cannot say.
    #[cfg(windows)]
    pub fn offset_secs(utc: i64) -> i64 {
        use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows_sys::Win32::System::Time::{
            FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
        };
        const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
        const TICKS_PER_SEC: i64 = 10_000_000;
        let Some(ticks) = utc
            .checked_mul(TICKS_PER_SEC)
            .and_then(|t| t.checked_add(UNIX_EPOCH_TICKS))
        else {
            return 0;
        };
        let input = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        // SAFETY: plain integer structs, for which all zeroes is valid.
        let (mut system, mut local, mut output): (SYSTEMTIME, SYSTEMTIME, FILETIME) =
            unsafe { std::mem::zeroed() };
        // SAFETY: every pointer is to a live local; a null zone means the
        // current one.
        let ok = unsafe {
            FileTimeToSystemTime(&input, &mut system) != 0
                && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &system, &mut local) != 0
                && SystemTimeToFileTime(&local, &mut output) != 0
        };
        if !ok {
            return 0;
        }
        let shown = (i64::from(output.dwHighDateTime) << 32) | i64::from(output.dwLowDateTime);
        (shown - ticks) / TICKS_PER_SEC
    }

    #[cfg(not(windows))]
    pub fn offset_secs(_utc: i64) -> i64 {
        0
    }
}

/// Howard Hinnant's `civil_from_days` (days since 1970-01-01 -> y/m/d).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Make an arbitrary string safe to use as a Windows/UNIX filename.
pub fn sanitize_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(160));
    for c in name.chars() {
        let cp = c as u32;
        match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push('_'),
            _ if cp < 0x20 || cp == 0x7f => out.push('_'),
            _ => out.push(c),
        }
    }
    let mut out = out.trim_matches(|c| c == ' ' || c == '.').to_string();
    if out.is_empty() {
        out = "download".to_string();
    }
    // Reserved DOS device names.
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        out = format!("_{out}");
    }
    // Keep the total name under the 255-byte filesystem limit while preserving
    // the extension.
    if out.len() > 150 {
        match out.rsplit_once('.') {
            Some((stem, ext)) if ext.len() <= 16 && !stem.is_empty() => {
                let keep = stem.len().min(150 - ext.len() - 1);
                let cut = floor_char_boundary(stem, keep);
                out = format!("{}.{}", &stem[..cut], ext);
            }
            _ => {
                let cut = floor_char_boundary(&out, 150);
                out = out[..cut].to_string();
            }
        }
    }
    out
}

/// Largest `<= idx` that is a UTF-8 char boundary.
fn floor_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Best-effort filename from a URL path (percent-decoded, sanitised).
pub fn filename_from_url(url: &Url) -> Option<String> {
    let seg = url.path_segments()?.last()?;
    let decoded = percent_decode_str(seg).decode_utf8_lossy().into_owned();
    let clean = sanitize_filename(&decoded);
    if clean.is_empty() || clean == "download" {
        None
    } else {
        Some(clean)
    }
}

/// What a segment `Content-Range` total means for a plan that segmented
/// without a strong ETag. A mismatch is never spliced into the partial:
/// the segment fails and the task replans as one stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeTotalGuard {
    Accept,
    ReplanSingle,
}

/// `observed` is the total from `Content-Range`. It must equal the total
/// the probe planned against.
pub fn guard_content_range_total(probed: u64, observed: u64) -> RangeTotalGuard {
    if observed == probed {
        RangeTotalGuard::Accept
    } else {
        RangeTotalGuard::ReplanSingle
    }
}

/// True when `name` carries an extension: a dot with a non-empty suffix
/// after the last dot, not a leading-dot-only name.
fn has_extension(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, suffix)) => !stem.is_empty() && !suffix.is_empty(),
        None => false,
    }
}

/// The filename a probe suggests for `original_url` after redirects: the
/// Content-Disposition hint when present, otherwise the post-redirect
/// basename when it names the file better than the original basename
/// (it differs and carries an extension the original lacks, or the
/// original yields no name at all). `None` when the probe has nothing
/// better than the original URL's own basename.
pub fn probe_filename_suggestion(
    original_url: &str,
    final_url: &str,
    hint: Option<&str>,
) -> Option<String> {
    if let Some(hint) = hint.map(str::trim).filter(|hint| !hint.is_empty()) {
        return Some(hint.to_string());
    }
    let original_base = Url::parse(original_url)
        .ok()
        .and_then(|parsed| filename_from_url(&parsed));
    let final_base = Url::parse(final_url)
        .ok()
        .and_then(|parsed| filename_from_url(&parsed))?;
    let better = match &original_base {
        None => true,
        Some(original) => {
            final_base != *original && has_extension(&final_base) && !has_extension(original)
        }
    };
    better.then_some(final_base)
}

/// Filename after a probe. An empty name, or a name that is only a URL
/// basename (the original URL's or the post-redirect one - dialogs seed
/// the field from the original URL, so a redirect must not strand that
/// seed), takes the probe suggestion: the Content-Disposition hint, else
/// the better post-redirect basename. A name the user typed that is
/// neither basename stays, even when a suggestion is present. With no
/// suggestion, `current` is returned unchanged (including empty).
pub fn resolved_filename(
    current: &str,
    original_url: &str,
    final_url: &str,
    hint: Option<&str>,
) -> String {
    let current = current.trim();
    let original_base = Url::parse(original_url)
        .ok()
        .and_then(|parsed| filename_from_url(&parsed));
    let final_base = Url::parse(final_url)
        .ok()
        .and_then(|parsed| filename_from_url(&parsed));
    let replace = current.is_empty()
        || original_base.as_deref() == Some(current)
        || final_base.as_deref() == Some(current);
    if replace {
        if let Some(suggestion) = probe_filename_suggestion(original_url, final_url, hint) {
            return suggestion;
        }
    }
    current.to_string()
}

/// Parse `Content-Disposition` (`filename=` and RFC 5987 `filename*=`).
pub fn parse_content_disposition(value: &str) -> Option<String> {
    let mut plain: Option<String> = None;
    let mut extended: Option<String> = None;
    for part in value.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename*=") {
            // charset'lang'percent-encoded
            let rest = rest.trim_matches('"');
            let payload = rest.splitn(3, '\'').last().unwrap_or(rest);
            let decoded = percent_decode_str(payload).decode_utf8_lossy().into_owned();
            if !decoded.is_empty() {
                extended = Some(decoded);
            }
        } else if let Some(rest) = part.strip_prefix("filename=") {
            let rest = rest.trim().trim_matches('"');
            if !rest.is_empty() {
                plain = Some(rest.to_string());
            }
        }
    }
    (extended.or(plain))
        .map(|s| sanitize_filename(&s))
        .filter(|s| !s.is_empty())
}

/// `bytes 100-199/1234` -> `(100, 199, Some(1234))`; `bytes */1234` -> `(0,0,Some(1234))`.
pub fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let value = value.trim();
    let (unit, value) = value.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = value.split_once('/')?;
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse::<u64>().ok()?),
    };
    let range = range.trim();
    if range == "*" {
        return Some((0, 0, Some(total?)));
    }
    let (start, end) = range.split_once('-')?;
    let start = start.trim().parse::<u64>().ok()?;
    let end = end.trim().parse::<u64>().ok()?;
    if start > end || total.is_some_and(|size| end >= size) {
        return None;
    }
    Some((start, end, total))
}

/// Parse `Alt-Svc` and return the QUIC endpoint it advertises.
///
/// Grammar (RFC 7838 / RFC 9110): a comma separated list of
/// `protocol="authority"; param=value` pairs, e.g.
/// `h3=":443"; ma=86400, h3-29=":443"; ma=86400`.
///
/// A plain `h3` wins over draft variants (`h3-29`), which are used as a
/// fallback. Returns `(port, max_age_seconds)`.
pub fn parse_alt_svc_h3(value: &str, default_port: u16) -> Option<(u16, u64)> {
    parse_alt_svc_h3_for_host(value, "", default_port)
}

/// The minimum supports same-host alternatives only. Never erase an advertised
/// host and accidentally authenticate a different endpoint on the origin host.
pub fn parse_alt_svc_h3_for_host(
    value: &str,
    host: &str,
    _default_port: u16,
) -> Option<(u16, u64)> {
    let mut draft: Option<(u16, u64)> = None;
    for candidate in value.split(',') {
        let mut parts = candidate.trim().split(';');
        let first = match parts.next() {
            Some(f) => f.trim(),
            None => continue,
        };
        let (proto, authority) = match first.split_once('=') {
            Some((p, a)) => (p.trim(), Some(a.trim())),
            None => (first, None),
        };
        let lower = proto.to_ascii_lowercase();
        let is_h3 = lower == "h3";
        if !is_h3 && !lower.starts_with("h3-") {
            continue;
        }
        let mut max_age = 86400u64;
        for param in parts {
            if let Some((k, v)) = param.trim().split_once('=') {
                if k.trim().eq_ignore_ascii_case("ma") {
                    max_age = v.trim().trim_matches('"').parse().unwrap_or(86400);
                }
            }
        }
        let Some(authority) = authority else {
            continue;
        };
        let authority = authority.trim().trim_matches('"');
        let Some((alt_host, port)) = authority.rsplit_once(':') else {
            continue;
        };
        if !alt_host.is_empty() && !alt_host.eq_ignore_ascii_case(host) {
            continue;
        }
        let Ok(port) = port.parse::<u16>() else {
            continue;
        };
        if port == 0 {
            continue;
        }
        if is_h3 {
            return Some((port, max_age));
        }
        draft.get_or_insert((port, max_age));
    }
    draft
}

/// Partial-file name for `movie.mkv` -> `movie.mkv.udm.part`.
pub fn part_filename(filename: &str) -> String {
    format!("{filename}.udm.part")
}

/// Pick a path in `dir` that does not exist yet: `name (1).ext`, `name (2).ext`...
pub fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    unique_path_with(dir, filename, |candidate| candidate.exists())
}

/// Pick a path using the same suffix shape as [`unique_path`], with the
/// caller deciding whether each candidate is occupied.
pub fn unique_path_with(
    dir: &Path,
    filename: &str,
    mut occupied: impl FnMut(&Path) -> bool,
) -> PathBuf {
    let candidate = dir.join(filename);
    if !occupied(&candidate) {
        return candidate;
    }
    let (stem, ext) = split_stem_ext(filename);
    for n in 1..10_000u32 {
        let name = match ext {
            Some(ext) => format!("{stem} ({n}).{ext}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = dir.join(name);
        if !occupied(&candidate) {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.{}", now_millis(), ext.unwrap_or("bin")))
}

/// Split `archive.tar.gz` into (`archive.tar`, `gz`) - only the last dot counts.
pub fn split_stem_ext(filename: &str) -> (&str, Option<&str>) {
    match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 16 => (stem, Some(ext)),
        _ => (filename, None),
    }
}

/// Exponential backoff with a small, dependency-free jitter.
pub fn backoff(attempt: u32, base: Duration, cap: Duration) -> Duration {
    let exp = attempt.min(16);
    let ms = base
        .as_millis()
        .saturating_mul(1u128 << exp)
        .min(cap.as_millis());
    let jitter = (nanos_now() % 250) as u64; // 0..250ms, from the clock
    Duration::from_millis(ms as u64 + jitter)
}

/// Longest Retry-After wait taken at face value; a larger server ask
/// is clamped to this so a hostile or broken header cannot park a
/// task for hours.
pub const RETRY_AFTER_CAP: Duration = Duration::from_secs(300);

/// Free and total bytes of the volume that holds the folder `path`. Free means
/// free to this user.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn volume_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `wide` ends with a zero, and both results outlive the call.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some((free, total))
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub fn volume_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeroes are a valid `statvfs`, and `path` ends with a zero.
    let (ok, st) = unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut st), st)
    };
    (ok == 0).then(|| {
        let block = st.f_frsize as u64;
        (st.f_bavail as u64 * block, st.f_blocks as u64 * block)
    })
}

#[cfg(not(any(windows, unix)))]
pub fn volume_space(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// Parse a `Retry-After` header value (RFC 9110): delta-seconds or an
/// HTTP-date (IMF-fixdate). `now_unix` is the current Unix time in
/// seconds, passed in so the parse is testable. The result is floored
/// at zero and capped at RETRY_AFTER_CAP; None when the value matches
/// neither form.
pub fn parse_retry_after(value: &str, now_unix: u64) -> Option<Duration> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<u64>() {
        return Some(Duration::from_secs(secs).min(RETRY_AFTER_CAP));
    }
    let then = parse_imf_fixdate(value)?;
    let wait = then.saturating_sub(now_unix);
    Some(Duration::from_secs(wait).min(RETRY_AFTER_CAP))
}

/// Unix epoch seconds for an IMF-fixdate (`Sun, 06 Nov 1994 08:49:37
/// GMT`). The weekday name is not checked against the date; the
/// numeric fields carry the instant.
pub(crate) fn parse_imf_fixdate(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let _weekday = parts.next()?;
    let day: u64 = parts.next()?.parse().ok()?;
    let month: u32 = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    let mut time = parts.next()?.split(':');
    let hh: u64 = time.next()?.parse().ok()?;
    let mm: u64 = time.next()?.parse().ok()?;
    let ss: u64 = time.next()?.parse().ok()?;
    if parts.next()? != "GMT" || day == 0 || day > 31 || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day as u32);
    let secs = days.checked_mul(86_400)? + (hh * 3600 + mm * 60 + ss) as i64;
    u64::try_from(secs).ok()
}

/// Days since the Unix epoch for a civil date (Howard Hinnant's
/// algorithm; the inverse of `civil_from_days` below).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The Retry-After a 429/503 response carries, if it carries a
/// parseable one. Other statuses never carry one into the error.
pub fn retry_after_for(status: u16, headers: &http::HeaderMap) -> Option<Duration> {
    if !matches!(status, 429 | 503) {
        return None;
    }
    let value = headers.get(http::header::RETRY_AFTER)?.to_str().ok()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    parse_retry_after(value, now)
}

/// The no-header 429 ladder: minimum waits between the retries of a
/// rate-limited task. Floors grow 5s, 15s, 30s, 60s, 120s and then
/// hold at 120s - by the fifth retry the task asks at most once per
/// two minutes, polite to a per-IP limiter shared with the browser.
pub fn rate_limit_floor(retry: u32) -> Duration {
    match retry {
        0 | 1 => Duration::from_secs(5),
        2 => Duration::from_secs(15),
        3 => Duration::from_secs(30),
        4 => Duration::from_secs(60),
        _ => Duration::from_secs(120),
    }
}

fn nanos_now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u128)
        .unwrap_or(0)
}

/// Deterministic segment layout: split `total` into `count` contiguous ranges.
///
/// The last segment absorbs the remainder. Segments smaller than `min_size`
/// are merged away, which is why the returned vector can be shorter than
/// `count`.
pub fn plan_segments(total: u64, count: u32, min_size: u64) -> Vec<(u64, u64)> {
    if total == 0 {
        return vec![(0, 0)];
    }
    let count = count.clamp(1, 64) as u64;
    let count = (total / min_size.max(1)).clamp(1, count);
    let size = total / count;
    let mut out = Vec::with_capacity(count as usize);
    let mut start = 0u64;
    for index in 0..count {
        // Keep the remainder in the last planned range rather than creating
        // an extra worker (e.g. 65 bytes / 8 previously produced 9 segments).
        let end = if index + 1 == count {
            total - 1
        } else {
            start + size - 1
        };
        out.push((start, end));
        start = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn remainder_does_not_create_an_extra_segment() {
        for (total, requested, minimum, expected) in
            [(65, 8, 1, 8), (u64::MAX, 64, 1, 64), (500, 8, 128, 3)]
        {
            let ranges = super::plan_segments(total, requested, minimum);
            assert_eq!(ranges.len(), expected);
            assert_eq!(ranges.first().unwrap().0, 0);
            assert_eq!(ranges.last().unwrap().1, total - 1);
            for pair in ranges.windows(2) {
                assert_eq!(pair[0].1 + 1, pair[1].0);
            }
        }
    }
    use super::*;

    #[test]
    fn sanitises_windows_hostile_names() {
        assert_eq!(sanitize_filename("a<b>c:d.txt"), "a_b_c_d.txt");
        assert_eq!(sanitize_filename("  ..  "), "download");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("nul"), "_nul");
        assert_eq!(sanitize_filename("tail."), "tail");
    }

    #[test]
    fn sanitize_filename_truncates_long_ascii_stem_preserving_extension() {
        let input = format!("{}.zip", "a".repeat(200));
        let expected = format!("{}.zip", "a".repeat(146));
        assert_eq!(sanitize_filename(&input), expected);
    }

    #[test]
    fn sanitize_filename_truncates_at_utf8_char_boundary() {
        let input = format!("{}.txt", "ế".repeat(60));
        let expected = format!("{}.txt", "ế".repeat(48));
        assert_eq!(sanitize_filename(&input), expected);
    }

    #[test]
    fn sanitize_filename_replaces_control_characters() {
        assert_eq!(sanitize_filename("a\u{0001}b\u{007f}c.txt"), "a_b_c.txt");
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_bytes(0.0), "0 B");
        assert_eq!(human_bytes(1023.0), "1023 B");
        assert_eq!(human_bytes(1536.0), "1.50 KiB");
        assert_eq!(human_bytes(5.0 * 1024.0 * 1024.0 * 1024.0), "5.00 GiB");
        assert_eq!(human_speed(1_048_576.0), "1.00 MiB/s");
        assert_eq!(human_eta(72.0), "1m 12s");
        assert_eq!(human_eta(f64::INFINITY), "--");
    }

    #[test]
    fn parses_content_range() {
        assert_eq!(
            parse_content_range("bytes 100-199/1234"),
            Some((100, 199, Some(1234)))
        );
        assert_eq!(
            parse_content_range("bytes */1234"),
            Some((0, 0, Some(1234)))
        );
        assert_eq!(parse_content_range("bytes 0-0/*"), Some((0, 0, None)));
        assert_eq!(parse_content_range("nonsense"), None);
    }

    #[test]
    fn parses_alt_svc() {
        assert_eq!(
            parse_alt_svc_h3("h3=\":443\"; ma=3600, h3-29=\":443\"; ma=3600", 443),
            Some((443, 3600))
        );
        assert_eq!(
            parse_alt_svc_h3("h3-29=\":8443\"", 443),
            Some((8443, 86400))
        );
        assert_eq!(parse_alt_svc_h3("h2=\":443\"", 443), None);
    }

    #[test]
    fn parses_content_disposition() {
        assert_eq!(
            parse_content_disposition("attachment; filename=\"report.pdf\""),
            Some("report.pdf".to_string())
        );
        assert_eq!(
            parse_content_disposition("attachment; filename*=UTF-8''na%C3%AFve.txt"),
            Some("naïve.txt".to_string())
        );
        assert_eq!(parse_content_disposition("inline"), None);
        // Pixeldrain HEAD: unquoted filename, an apostrophe, no filename*.
        assert_eq!(
            parse_content_disposition(
                "attachment; filename=Don't.Click.2012.x265.1080p.NF.WEB-DL-Dramaday.me.mkv"
            ),
            Some("Don't.Click.2012.x265.1080p.NF.WEB-DL-Dramaday.me.mkv".to_string())
        );
    }

    #[test]
    fn resolved_filename_replaces_only_the_url_basename() {
        let url = "https://pixeldrain.com/api/file/gDHSHcqJ?download";
        let hint = "Don't.Click.2012.x265.1080p.NF.WEB-DL-Dramaday.me.mkv";
        assert_eq!(resolved_filename("", url, url, Some(hint)), hint);
        assert_eq!(resolved_filename("gDHSHcqJ", url, url, Some(hint)), hint);
        assert_eq!(
            resolved_filename("my-copy.mkv", url, url, Some(hint)),
            "my-copy.mkv"
        );
        assert_eq!(resolved_filename("gDHSHcqJ", url, url, None), "gDHSHcqJ");
        assert_eq!(
            resolved_filename("my-copy.mkv", url, url, None),
            "my-copy.mkv"
        );
    }

    #[test]
    fn resolved_filename_follows_the_redirect_basename() {
        // buzzheavier shape (field report 2026-12-05): the dialog seeds the
        // original URL's token basename, the download redirects to a path
        // carrying the real name, and no Content-Disposition is served.
        let original = "https://ts.buzzheavier.com/d/qq0wouv0npp1?v=token";
        let final_url = "https://cdn.example.net/files/The.Perfect.Lie.S01E01.mkv";
        assert_eq!(
            resolved_filename("qq0wouv0npp1", original, final_url, None),
            "The.Perfect.Lie.S01E01.mkv"
        );
        // A Content-Disposition hint still wins over the redirect basename.
        assert_eq!(
            resolved_filename("qq0wouv0npp1", original, final_url, Some("served.mkv")),
            "served.mkv"
        );
        // A user-typed name stays.
        assert_eq!(
            resolved_filename("my-copy.mkv", original, final_url, None),
            "my-copy.mkv"
        );
        // A redirect to a tokenized path must not replace a named original.
        let named = "https://example.com/files/movie.mkv";
        let tokenized = "https://cdn.example.net/x9f2token";
        assert_eq!(
            resolved_filename("movie.mkv", named, tokenized, None),
            "movie.mkv"
        );
        // The dialog suggestion mirrors the same rule.
        assert_eq!(
            probe_filename_suggestion(original, final_url, None).as_deref(),
            Some("The.Perfect.Lie.S01E01.mkv")
        );
        assert_eq!(probe_filename_suggestion(named, tokenized, None), None);
        assert_eq!(
            probe_filename_suggestion(named, named, Some("served.mkv")).as_deref(),
            Some("served.mkv")
        );
    }

    #[test]
    fn content_range_total_mismatch_replans_single_stream() {
        let probed = 1_685_352_960u64;
        assert_eq!(
            guard_content_range_total(probed, probed),
            RangeTotalGuard::Accept
        );
        assert_eq!(
            guard_content_range_total(probed, 99),
            RangeTotalGuard::ReplanSingle
        );
    }

    #[test]
    fn segment_layout_is_contiguous_and_complete() {
        for total in [1u64, 999, 1 << 20, 10_000_000_007] {
            for count in [1u32, 2, 3, 8, 16] {
                let segs = plan_segments(total, count, 64);
                assert!(!segs.is_empty(), "total={total} count={count}");
                assert_eq!(segs[0].0, 0);
                assert_eq!(segs.last().unwrap().1, total - 1);
                for w in segs.windows(2) {
                    assert_eq!(w[0].1 + 1, w[1].0, "gap in layout");
                }
            }
        }
    }

    #[test]
    fn timestamp_formatting() {
        // 2021-01-01T00:00:00Z
        assert_eq!(format_civil(1_609_459_200), "2021-01-01 00:00");
        // Seven hours ahead crosses into the next day.
        assert_eq!(format_civil(1_609_437_600 + 7 * 3600), "2021-01-01 01:00");
        let utc = 1_609_459_200;
        assert_eq!(
            format_timestamp(utc * 1000),
            format_civil(utc + local_time::offset_secs(utc))
        );
        assert_eq!(format_timestamp(0), "-");
    }
}
