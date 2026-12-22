//! Native adaptive-media manifest parsing and original-format download planning.
//!
//! This module is deliberately standards-based. It parses HLS playlists and
//! DASH MPDs, lists renditions and subtitle tracks, plans the selected clear
//! media resources as ordinary Usagi downloads, and refuses encrypted media
//! instead of attempting key acquisition or circumvention.

mod dash;
mod hls;
pub(crate) mod join;
mod mp4;
pub(crate) mod resolve;
mod ts;

use crate::{AddRequest, Engine};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub use dash::{
    parse_dash, plan_dash_download, DashManifest, DashProtection, DashRendition, DashSubtitleTrack,
    DashType,
};
pub use hls::{
    parse_hls, plan_hls_download, HlsKey, HlsMasterPlaylist, HlsMediaPlaylist, HlsPlaylist,
    HlsPlaylistSelection, HlsRendition, HlsRenditionKind, HlsSegment, HlsVariant, Resolution,
};

pub use resolve::{inspect, suggested_name, MediaChoice, MediaInfo, MediaQuality, MediaSubtitle};

/// Largest segment list the resolver expands from one manifest. This is a
/// malformed-input guard, not a product limit users are expected to reach.
pub const MAX_MEDIA_SEGMENTS: usize = 20_000;

/// Resolver errors are explicit so capture UI can present a plain refusal
/// rather than a generic parse failure.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum MediaError {
    #[error("malformed media manifest: {0}")]
    Malformed(String),
    #[error("unsupported media manifest feature: {0}")]
    Unsupported(String),
    /// The detail is for logs; people get the plain reason.
    #[error("this media is protected (DRM), UDM does not download it")]
    DrmProtected(String),
    #[error("this media is encrypted, UDM does not download it")]
    EncryptedMedia(String),
    #[error("a media URL expired at Unix time {expiry}: {url}")]
    ExpiredUrl { url: String, expiry: u64 },
    #[error("this is a live stream, try again once a recording is available")]
    Live,
    #[error("no complete media segments are available for the selected rendition")]
    NoCompleteSegments,
    #[error("the requested rendition or subtitle track was not found")]
    SelectionNotFound,
    #[error("no downloadable media or subtitle item was selected")]
    EmptySelection,
}

pub type MediaResult<T> = std::result::Result<T, MediaError>;

/// Role of one original-format resource in a download plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaRole {
    Video,
    Audio,
    Subtitle,
    Init,
}

impl MediaRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaRole::Video => "video",
            MediaRole::Audio => "audio",
            MediaRole::Subtitle => "subtitle",
            MediaRole::Init => "init",
        }
    }
}

/// One original-format object to transfer. No transcoding, remuxing or key
/// processing is implied; UDM stores exactly the bytes the URL serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub role: MediaRole,
    pub url: String,
    pub filename: String,
    pub label: String,
    pub language: Option<String>,
    pub sequence: Option<u64>,
    /// Byte range inside `url` when the manifest uses ranged media. The
    /// current enqueue path refuses these items rather than corrupting output.
    pub byte_range: Option<(u64, u64)>,
}

/// A validated original-format transfer set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaDownloadPlan {
    pub items: Vec<DownloadItem>,
}

impl MediaDownloadPlan {
    pub fn validate(&self) -> MediaResult<()> {
        if self.items.is_empty() {
            return Err(MediaError::EmptySelection);
        }
        let now = unix_now();
        for item in &self.items {
            ensure_url_current(&item.url, now)?;
            if item.byte_range.is_some() {
                return Err(MediaError::Unsupported(format!(
                    "ranged media segment {} cannot yet be transferred as an independent Usagi object",
                    item.filename
                )));
            }
            crate::net::stack::validate(&item.url)
                .map_err(|e| MediaError::Malformed(format!("invalid segment URL: {e}")))?;
        }
        Ok(())
    }
}

/// Enqueue every item in an already-validated plan through the real Usagi
/// engine. One engine task owns one original object; later capture/mux units
/// can group presentation without weakening checksum, resume or transport
/// behavior here.
pub fn enqueue_download_plan(
    engine: &Engine,
    plan: &MediaDownloadPlan,
    dest_dir: &Path,
    start_paused: bool,
) -> crate::Result<Vec<u64>> {
    plan.validate()
        .map_err(|e| crate::Error::Unsupported(e.to_string()))?;
    let mut ids = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        let mut request = AddRequest::new(item.url.clone());
        request.dest_dir = Some(dest_dir.to_path_buf());
        request.filename = Some(item.filename.clone());
        request.segments = Some(1);
        request.start_paused = start_paused;
        let label = item.label.split_whitespace().collect::<Vec<_>>().join(" ");
        request.note = format!("media {} {}", item.role.as_str(), label);
        ids.push(engine.add(request)?);
    }
    Ok(ids)
}

/// True when a URL names a playlist by its ending.
pub fn is_playlist_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        let path = url.path().to_ascii_lowercase();
        path.ends_with(".m3u8") || path.ends_with(".mpd")
    })
}

/// True when a URL path is a direct subtitle sidecar format UDM recognizes.
pub fn is_sidecar_subtitle_url(url: &str) -> bool {
    subtitle_extension(url).is_some()
}

pub(crate) fn subtitle_extension(url: &str) -> Option<&'static str> {
    let parsed = url::Url::parse(url).ok()?;
    let path = parsed.path().to_ascii_lowercase();
    for (suffix, name) in [
        (".vtt", "vtt"),
        (".srt", "srt"),
        (".ass", "ass"),
        (".ssa", "ssa"),
        (".ttml", "ttml"),
        (".dfxp", "dfxp"),
    ] {
        if path.ends_with(suffix) {
            return Some(name);
        }
    }
    None
}

/// Extract the final path extension, defaulting to `.bin` when the URL has no
/// usable extension. Query and fragment never participate.
pub(crate) fn extension_from_url(url: &str) -> String {
    let Ok(parsed) = url::Url::parse(url) else {
        return "bin".into();
    };
    let Some(name) = parsed.path_segments().and_then(|mut s| s.next_back()) else {
        return "bin".into();
    };
    let Some((_, ext)) = name.rsplit_once('.') else {
        return "bin".into();
    };
    let ext = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>();
    if ext.is_empty() {
        "bin".into()
    } else {
        ext
    }
}

pub(crate) fn media_filename(
    role: MediaRole,
    track: &str,
    sequence: Option<u64>,
    url: &str,
) -> String {
    let compact = track.split_whitespace().collect::<Vec<_>>().join("-");
    let track = crate::util::sanitize_filename(&compact);
    let track = if track.is_empty() {
        "track".into()
    } else {
        track
    };
    let stem = match sequence {
        Some(sequence) => format!("{}-{}-{sequence:06}", role.as_str(), track),
        None => format!("{}-{}", role.as_str(), track),
    };
    format!("{}.{}", stem, extension_from_url(url))
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Refuse URLs whose common signed-url expiry is already in the past. This is
/// deliberately conservative: unknown or malformed expiry metadata is left to
/// the HTTP layer, while recognized numeric epochs are handled locally before
/// tasks are created.
pub fn ensure_url_current(url: &str, now_unix: u64) -> MediaResult<()> {
    if let Some(expiry) = signed_url_expiry(url) {
        if expiry <= now_unix {
            return Err(MediaError::ExpiredUrl {
                url: redacted_url(url),
                expiry,
            });
        }
    }
    Ok(())
}

/// Best-effort extraction of common signed-url expiry forms. Recognized forms:
/// numeric `exp`, `expire`, `expires`, `expiration`, `validto`/`valid_until`,
/// and AWS-style `X-Amz-Date` plus `X-Amz-Expires`.
pub fn signed_url_expiry(url: &str) -> Option<u64> {
    let parsed = url::Url::parse(url).ok()?;
    let mut amz_date = None;
    let mut amz_expires = None;
    for (key, value) in parsed.query_pairs() {
        let key = key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "exp" | "expire" | "expires" | "expiration" | "validto" | "valid_until"
        ) {
            if let Ok(epoch) = value.parse::<u64>() {
                // Treat normal UNIX timestamps as expiry metadata. Small values
                // are durations or unrelated numeric parameters in several CDN
                // schemes and are deliberately not interpreted.
                if epoch >= 1_000_000_000 {
                    return Some(epoch);
                }
            }
        } else if key == "x-amz-date" {
            amz_date = parse_amz_date(&value);
        } else if key == "x-amz-expires" {
            amz_expires = value.parse::<u64>().ok();
        }
    }
    match (amz_date, amz_expires) {
        (Some(start), Some(seconds)) => start.checked_add(seconds),
        _ => None,
    }
}

fn parse_amz_date(value: &str) -> Option<u64> {
    // 20260101T120000Z
    if value.len() != 16 || !value.ends_with('Z') || value.as_bytes()[8] != b'T' {
        return None;
    }
    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(4..6)?.parse::<u32>().ok()?;
    let day = value.get(6..8)?.parse::<u32>().ok()?;
    let hour = value.get(9..11)?.parse::<u64>().ok()?;
    let minute = value.get(11..13)?.parse::<u64>().ok()?;
    let second = value.get(13..15)?.parse::<u64>().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    Some(days as u64 * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Howard Hinnant's civil-date conversion, used to avoid a date dependency.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Query strings in signed media URLs often carry credentials. Errors must be
/// safe to surface in UI/logs, so the URL used in a user-visible refusal never
/// carries query or fragment text.
pub fn redacted_url(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => "<invalid-url>".into(),
    }
}

pub(crate) fn resolve_url(base: &str, reference: &str) -> MediaResult<String> {
    let base = url::Url::parse(base)
        .map_err(|e| MediaError::Malformed(format!("invalid manifest URL: {e}")))?;
    let joined = base.join(reference).map_err(|e| {
        MediaError::Malformed(format!("invalid relative media URL `{reference}`: {e}"))
    })?;
    if !matches!(joined.scheme(), "http" | "https") {
        return Err(MediaError::Malformed(format!(
            "media URL `{}` is not http(s)",
            joined.scheme()
        )));
    }
    Ok(joined.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_epoch_expiry_is_detected() {
        let url = "https://cdn.example/v/1.ts?expires=1700000000&token=secret";
        assert_eq!(signed_url_expiry(url), Some(1_700_000_000));
        let err = ensure_url_current(url, 1_700_000_001).unwrap_err();
        assert!(matches!(err, MediaError::ExpiredUrl { .. }));
        assert!(!err.to_string().contains("token=secret"));
        assert!(ensure_url_current(url, 1_600_000_000).is_ok());
    }

    #[test]
    fn amz_expiry_is_detected() {
        let url = "https://cdn.example/v/1.ts?X-Amz-Date=20240101T000000Z&X-Amz-Expires=60";
        assert_eq!(signed_url_expiry(url), Some(1_704_067_260));
    }

    #[test]
    fn sidecar_extensions_are_recognized() {
        assert!(is_sidecar_subtitle_url(
            "https://x.example/subs/en.vtt?sig=1"
        ));
        assert!(is_sidecar_subtitle_url("https://x.example/subs/en.srt"));
        assert!(!is_sidecar_subtitle_url("https://x.example/video/1.ts"));
    }
}
