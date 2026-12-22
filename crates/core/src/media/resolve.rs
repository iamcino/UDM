//! Turn a playlist URL and a wish ("720p", "sound only") into the list of
//! pieces to fetch.

use std::cmp::Reverse;
use std::future::Future;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::dash::DashSegment;
use super::{
    ensure_url_current, parse_dash, parse_hls, redacted_url, subtitle_extension, unix_now,
    DashManifest, DashRendition, DashType, HlsMasterPlaylist, HlsMediaPlaylist, HlsPlaylist,
    HlsRendition, HlsRenditionKind, HlsVariant, MediaError, MediaResult, MediaRole,
};
use crate::config::TransportPref;
use crate::net::stack::{NetStack, RequestSpec};
use crate::store::records::TransportKind;

/// What to take out of a stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaChoice {
    #[default]
    Best,
    /// At most this many lines, or the smallest picture there is.
    Height(u32),
    /// Sound only.
    Audio,
    /// The [`MediaSubtitle::id`] of one subtitle track.
    Subtitle(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaQuality {
    pub height: Option<u32>,
    pub bits_per_sec: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSubtitle {
    pub id: String,
    pub name: String,
    pub language: Option<String>,
}

/// What a stream offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaInfo {
    pub duration_secs: Option<f64>,
    /// Best first, one per height. Empty for sound alone.
    pub qualities: Vec<MediaQuality>,
    pub subtitles: Vec<MediaSubtitle>,
}

impl MediaInfo {
    /// Rough size of one quality.
    pub fn bytes(&self, quality: &MediaQuality) -> Option<u64> {
        Some((quality.bits_per_sec? as f64 / 8.0 * self.duration_secs?) as u64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub url: String,
    /// First and last byte.
    pub range: Option<(u64, u64)>,
    pub secs: f64,
    /// Initialization piece for the parts after it.
    pub init: bool,
    /// The clock starts over here.
    pub restart: bool,
    /// Continues the file of the part before.
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Source {
    pub role: MediaRole,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug)]
pub(crate) struct Resolved {
    pub info: MediaInfo,
    pub sources: Vec<Source>,
    /// Keep only the sound of `sources`.
    pub sound_only: bool,
    /// Rough size, until the parts tell better.
    pub bytes: Option<u64>,
}

impl Resolved {
    pub(crate) fn subtitle(&self) -> bool {
        self.sources[0].role == MediaRole::Subtitle
    }
}

/// A playlist is text; anything longer is something else.
const MAX_PLAYLIST_BYTES: usize = 32 * 1024 * 1024;
const PLAYLIST_WAIT: Duration = Duration::from_secs(30);

pub(crate) struct Text {
    /// After redirects.
    pub url: String,
    pub body: String,
    pub transport: TransportKind,
}

/// Fetch a playlist. `None` as soon as the answer cannot be one.
pub(crate) async fn read_text(
    net: &NetStack,
    spec: &RequestSpec,
    pref: TransportPref,
) -> crate::Result<Option<Text>> {
    let mut opened = net.open(spec, pref, false).await?;
    if !opened.is_success() {
        return Err(crate::Error::HttpStatus {
            status: opened.status,
            url: redacted_url(&spec.url),
            retry_after: crate::util::retry_after_for(opened.status, &opened.headers),
        });
    }
    let mut body: Vec<u8> = Vec::new();
    loop {
        let chunk = tokio::time::timeout(PLAYLIST_WAIT, opened.body.chunk())
            .await
            .map_err(|_| crate::Error::Stall {
                secs: PLAYLIST_WAIT.as_secs(),
            })??;
        let Some(chunk) = chunk else {
            break;
        };
        body.extend_from_slice(&chunk);
        let start = body.trim_ascii_start();
        let start = start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start);
        let other = !start.is_empty() && !matches!(start[0], b'#' | b'<');
        if other || body.len() > MAX_PLAYLIST_BYTES {
            opened.body.end_network();
            return Ok(None);
        }
    }
    Ok(Some(Text {
        url: opened.final_url.clone(),
        body: String::from_utf8_lossy(&body).into_owned(),
        transport: opened.transport,
    }))
}

/// Ask what a stream offers. `None` when `url` holds no playlist, an error
/// when the stream cannot be downloaded.
pub async fn inspect(
    net: &NetStack,
    url: &str,
    pref: TransportPref,
    headers: &[(String, String)],
) -> crate::Result<Option<MediaInfo>> {
    let load = |url: String| async move {
        let mut spec = RequestSpec::get(&url);
        spec.extra_headers = headers.to_vec();
        let text = read_text(net, &spec, pref).await?;
        let text = text.ok_or(MediaError::Malformed("a playlist is missing".into()))?;
        Ok((text.url, text.body))
    };
    let mut spec = RequestSpec::get(url);
    spec.extra_headers = headers.to_vec();
    let Some(text) = read_text(net, &spec, pref).await? else {
        return Ok(None);
    };
    let stream = resolve(load, &text.url, &text.body, &MediaChoice::Best).await?;
    Ok(stream.map(|stream| stream.info))
}

/// `None` when `url` does not answer with a playlist. `fetch` returns the
/// final URL and the text.
pub(crate) async fn resolve<F, Fut>(
    fetch: F,
    url: &str,
    body: &str,
    choice: &MediaChoice,
) -> crate::Result<Option<Resolved>>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = crate::Result<(String, String)>>,
{
    let text = body.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with("#EXTM3U") {
        // `.m3u8` is also the name of a plain list of songs.
        if !text.contains("#EXT-X-") {
            return Ok(None);
        }
        return match parse_hls(url, text)? {
            HlsPlaylist::Media(playlist) => {
                if matches!(choice, MediaChoice::Subtitle(_)) {
                    return Err(MediaError::SelectionNotFound.into());
                }
                let mut info = MediaInfo {
                    duration_secs: Some(playlist_secs(&playlist)),
                    ..MediaInfo::default()
                };
                info.qualities.push(MediaQuality {
                    height: None,
                    bits_per_sec: None,
                });
                Ok(Some(Resolved {
                    info,
                    sources: vec![hls_source(MediaRole::Video, &playlist)?],
                    sound_only: *choice == MediaChoice::Audio,
                    bytes: None,
                }))
            }
            HlsPlaylist::Master(master) => master_streams(fetch, &master, choice).await.map(Some),
        };
    }
    if text.starts_with('<') && text.contains("<MPD") {
        return Ok(Some(dash_streams(&parse_dash(url, text)?, choice)?));
    }
    Ok(None)
}

impl From<MediaError> for crate::Error {
    fn from(error: MediaError) -> Self {
        crate::Error::Unsupported(error.to_string())
    }
}

/// Order of preference: the tallest picture, then H.264 because everything
/// plays it, then the most data.
fn rank(height: Option<u32>, codecs: &[String], bits: Option<u64>) -> (u32, bool, u64) {
    let plain = codecs.iter().any(|c| c.starts_with("avc"));
    (height.unwrap_or(0), plain, bits.unwrap_or(0))
}

fn pick<'a, T>(
    items: impl Iterator<Item = &'a T> + Clone,
    choice: &MediaChoice,
    rank: impl Fn(&T) -> (u32, bool, u64),
) -> Option<&'a T> {
    match choice {
        MediaChoice::Height(limit) => items
            .clone()
            .filter(|item| rank(item).0 <= *limit)
            .max_by_key(|item| rank(item))
            .or_else(|| items.min_by_key(|item| rank(item))),
        // The picture is thrown away again: take the smallest.
        MediaChoice::Audio => items.min_by_key(|item| rank(item)),
        _ => items.max_by_key(|item| rank(item)),
    }
}

fn qualities(all: impl Iterator<Item = (Option<u32>, Option<u64>)>) -> Vec<MediaQuality> {
    let mut list: Vec<MediaQuality> = all
        .map(|(height, bits_per_sec)| MediaQuality {
            height,
            bits_per_sec,
        })
        .collect();
    list.sort_by_key(|quality| Reverse((quality.height, quality.bits_per_sec)));
    list.dedup_by_key(|quality| quality.height);
    list
}

fn sound_only(codecs: &[String]) -> bool {
    const SOUND: [&str; 6] = ["mp4a", "ac-3", "ec-3", "opus", "flac", "mp3"];
    !codecs.is_empty()
        && codecs.iter().all(|codec| {
            SOUND
                .iter()
                .any(|s| codec.to_ascii_lowercase().starts_with(s))
        })
}

async fn master_streams<F, Fut>(
    fetch: F,
    master: &HlsMasterPlaylist,
    choice: &MediaChoice,
) -> crate::Result<Resolved>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = crate::Result<(String, String)>>,
{
    let load = |url: String| async {
        let (url, body) = fetch(url).await?;
        match parse_hls(&url, body.trim_start_matches('\u{feff}').trim_start())? {
            HlsPlaylist::Media(playlist) => Ok::<_, crate::Error>(playlist),
            HlsPlaylist::Master(_) => {
                Err(MediaError::Malformed("a playlist points at another master".into()).into())
            }
        }
    };
    let height = |v: &HlsVariant| v.resolution.map(|r| r.height);
    let bits = |v: &HlsVariant| v.average_bandwidth.or(v.bandwidth);
    let is_sound = |v: &HlsVariant| v.resolution.is_none() && sound_only(&v.codecs);
    let pictures = master.variants.iter().filter(|v| !is_sound(v));
    let info = MediaInfo {
        duration_secs: None,
        qualities: qualities(pictures.clone().map(|v| (height(v), bits(v)))),
        subtitles: master
            .subtitle_tracks()
            .into_iter()
            .map(|track| MediaSubtitle {
                id: track.id(),
                name: track.name.clone(),
                language: track.language.clone(),
            })
            .collect(),
    };

    if let MediaChoice::Subtitle(id) = choice {
        let track = master
            .subtitle_tracks()
            .into_iter()
            .find(|track| track.id() == *id)
            .and_then(|track| track.uri.clone())
            .ok_or(MediaError::SelectionNotFound)?;
        let playlist = load(track).await?;
        return Ok(Resolved {
            info,
            sources: vec![hls_source(MediaRole::Subtitle, &playlist)?],
            sound_only: false,
            bytes: None,
        });
    }

    let by_rank = |v: &HlsVariant| rank(height(v), &v.codecs, bits(v));
    let sound = master.variants.iter().filter(|v| is_sound(v));
    let variant = if *choice == MediaChoice::Audio {
        // Sound has no height: the largest variant is the best one.
        pick(sound, &MediaChoice::Best, by_rank).or_else(|| pick(pictures, choice, by_rank))
    } else {
        pick(pictures, choice, by_rank).or_else(|| pick(sound, &MediaChoice::Best, by_rank))
    }
    .ok_or(MediaError::SelectionNotFound)?;

    // Without a URI the sound is inside the variant itself.
    let track = variant.audio_group.as_ref().and_then(|group| {
        let tracks = master
            .renditions
            .iter()
            .filter(|r| r.kind == HlsRenditionKind::Audio && r.group_id == *group);
        let order = |r: &&HlsRendition| (r.default, r.autoselect);
        // Reversed, because the last of equals wins and the first is wanted.
        let chosen = tracks
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .max_by_key(order)?;
        chosen.uri.clone().filter(|uri| *uri != variant.uri)
    });

    let mut sources = Vec::new();
    let mut duration: f64 = 0.0;
    if !(track.is_some() && *choice == MediaChoice::Audio) {
        let playlist = load(variant.uri.clone()).await?;
        duration = playlist_secs(&playlist);
        let role = if is_sound(variant) {
            MediaRole::Audio
        } else {
            MediaRole::Video
        };
        sources.push(hls_source(role, &playlist)?);
    }
    let size = bits(variant).filter(|_| *choice != MediaChoice::Audio);
    if let Some(track) = track {
        let playlist = load(track).await?;
        duration = duration.max(playlist_secs(&playlist));
        sources.push(hls_source(MediaRole::Audio, &playlist)?);
    }
    Ok(Resolved {
        info: MediaInfo {
            duration_secs: Some(duration),
            ..info
        },
        sources,
        sound_only: *choice == MediaChoice::Audio,
        bytes: size.map(|bits| (bits as f64 / 8.0 * duration) as u64),
    })
}

fn playlist_secs(playlist: &HlsMediaPlaylist) -> f64 {
    playlist.segments.iter().map(|s| s.duration_secs).sum()
}

fn hls_source(role: MediaRole, playlist: &HlsMediaPlaylist) -> MediaResult<Source> {
    if let Some(drm) = playlist.drm_summary() {
        return Err(MediaError::DrmProtected(drm));
    }
    if let Some(encrypted) = playlist.encryption_summary() {
        return Err(MediaError::EncryptedMedia(encrypted));
    }
    if !playlist.end_list {
        return Err(MediaError::Live);
    }
    let now = unix_now();
    let last = |(start, length): (u64, u64)| (start, (start + length).saturating_sub(1));
    let mut parts = Vec::new();
    let mut init = &None;
    for segment in &playlist.segments {
        ensure_url_current(&segment.uri, now)?;
        if segment.init != *init {
            init = &segment.init;
            if let Some((url, range)) = init {
                parts.push(Part {
                    url: url.clone(),
                    range: range.map(last),
                    secs: 0.0,
                    init: true,
                    restart: false,
                    joined: false,
                });
            }
        }
        parts.push(Part {
            url: segment.uri.clone(),
            range: segment.byte_range.map(last),
            secs: segment.duration_secs,
            init: false,
            restart: segment.discontinuity,
            joined: false,
        });
    }
    Ok(Source { role, parts })
}

fn dash_streams(manifest: &DashManifest, choice: &MediaChoice) -> MediaResult<Resolved> {
    if manifest.kind != DashType::Static {
        return Err(MediaError::Live);
    }
    let all = &manifest.renditions;
    let periods = all
        .iter()
        .map(|r| r.period)
        .chain(manifest.subtitles.iter().map(|s| s.period))
        .max()
        .unwrap_or(0);
    let of = |role: MediaRole, period: usize| {
        all.iter()
            .filter(move |r| r.role == role && r.period == period)
    };
    let mut subtitles: Vec<MediaSubtitle> = Vec::new();
    for track in &manifest.subtitles {
        if !subtitles.iter().any(|known| known.id == track.id) {
            subtitles.push(MediaSubtitle {
                id: track.id.clone(),
                name: track
                    .label
                    .clone()
                    .or_else(|| track.language.clone())
                    .unwrap_or_else(|| track.id.clone()),
                language: track.language.clone(),
            });
        }
    }
    let secs =
        |segments: &[DashSegment]| -> f64 { segments.iter().filter_map(|s| s.duration_secs).sum() };
    let info = MediaInfo {
        duration_secs: manifest
            .media_duration_secs
            .or_else(|| all.first().map(|r| secs(&r.segments)).filter(|s| *s > 0.0)),
        qualities: qualities(of(MediaRole::Video, 0).map(|r| (r.height, r.bandwidth))),
        subtitles,
    };

    let mut sources = Vec::new();
    if let MediaChoice::Subtitle(id) = choice {
        let mut parts = Vec::new();
        for track in manifest.subtitles.iter().filter(|track| track.id == *id) {
            if let Some(protection) = &track.protection {
                return Err(MediaError::DrmProtected(protection.summary()));
            }
            if track.initialization_url.is_some() {
                return Err(MediaError::Unsupported("subtitles packed as video".into()));
            }
            dash_parts(
                None,
                &track.segments,
                track.segmentation_complete,
                &mut parts,
            )?;
        }
        if parts.is_empty() {
            return Err(MediaError::SelectionNotFound);
        }
        sources.push(Source {
            role: MediaRole::Subtitle,
            parts,
        });
        return Ok(Resolved {
            info,
            sources,
            sound_only: false,
            bytes: None,
        });
    }

    let mut bits = 0;
    for role in [MediaRole::Video, MediaRole::Audio] {
        let sound = role == MediaRole::Audio;
        if !sound && *choice == MediaChoice::Audio && of(MediaRole::Audio, 0).next().is_some() {
            continue;
        }
        let mut parts = Vec::new();
        for period in 0..=periods {
            // WebM pieces cannot be joined with others, so MP4 goes first.
            let webm = |r: &&DashRendition| {
                r.mime_type
                    .as_deref()
                    .is_some_and(|mime| mime.ends_with("webm"))
            };
            let some_mp4 = of(role, period).any(|r| !webm(&r));
            let items = of(role, period).filter(move |r| !some_mp4 || !webm(r));
            let by_rank = |r: &DashRendition| rank(r.height, &r.codecs, r.bandwidth);
            // The first language listed is the original one.
            let language = items.clone().next().and_then(|r| r.language.clone());
            let chosen = if sound {
                let items = items.filter(move |r| r.language == language);
                pick(items, &MediaChoice::Best, by_rank)
            } else {
                pick(items, choice, by_rank)
            };
            let Some(chosen) = chosen else {
                if parts.is_empty() && period < periods {
                    continue;
                }
                break;
            };
            if let Some(protection) = &chosen.protection {
                return Err(MediaError::DrmProtected(protection.summary()));
            }
            let init = chosen
                .initialization_url
                .as_ref()
                .map(|url| (url, chosen.initialization_range));
            dash_parts(
                init,
                &chosen.segments,
                chosen.segmentation_complete,
                &mut parts,
            )?;
            if period == 0 {
                bits += chosen.bandwidth.unwrap_or(0);
            }
        }
        if !parts.is_empty() {
            sources.push(Source { role, parts });
        }
    }
    if sources.is_empty() {
        return Err(MediaError::SelectionNotFound);
    }
    Ok(Resolved {
        bytes: info
            .duration_secs
            .filter(|_| bits > 0)
            .map(|secs| (bits as f64 / 8.0 * secs) as u64),
        info,
        sources,
        sound_only: *choice == MediaChoice::Audio,
    })
}

fn dash_parts(
    init: Option<(&String, Option<(u64, u64)>)>,
    segments: &[DashSegment],
    complete: bool,
    parts: &mut Vec<Part>,
) -> MediaResult<()> {
    if !complete || segments.is_empty() {
        return Err(MediaError::NoCompleteSegments);
    }
    let now = unix_now();
    let restart = !parts.is_empty();
    if let Some((url, range)) = init {
        parts.push(Part {
            url: url.clone(),
            range,
            secs: 0.0,
            init: true,
            restart: false,
            joined: false,
        });
    }
    for (index, segment) in segments.iter().enumerate() {
        ensure_url_current(&segment.url, now)?;
        parts.push(Part {
            url: segment.url.clone(),
            range: segment.byte_range,
            secs: segment.duration_secs.unwrap_or(1.0),
            init: false,
            restart: restart && index == 0,
            joined: false,
        });
    }
    Ok(())
}

const GENERIC: [&str; 14] = [
    "chunklist",
    "dash",
    "hls",
    "index",
    "main",
    "manifest",
    "master",
    "media",
    "mono",
    "out",
    "playlist",
    "prog_index",
    "stream",
    "video",
];
const SUFFIXES: [&str; 13] = [
    "m3u8", "mpd", "mp4", "m4a", "m4v", "ts", "aac", "webm", "mov", "mkv", "vtt", "smil", "ism",
];

/// `name` without the endings a stream or its parts carry.
pub(crate) fn stem(name: &str) -> &str {
    let mut name = name.trim();
    while let Some((head, tail)) = name.rsplit_once('.') {
        if head.is_empty() || !SUFFIXES.iter().any(|s| tail.eq_ignore_ascii_case(s)) {
            break;
        }
        name = head;
    }
    name
}

/// A name for a stream: the last telling part of its address.
pub(crate) fn title_from_url(url: &str) -> String {
    let Ok(url) = url::Url::parse(url) else {
        return "video".into();
    };
    let segments: Vec<String> = url
        .path_segments()
        .into_iter()
        .flatten()
        .map(|s| {
            let text = percent_encoding::percent_decode_str(s).decode_utf8_lossy();
            crate::util::sanitize_filename(stem(&text))
        })
        .collect();
    segments
        .iter()
        .rev()
        .find(|name| {
            let lower = name.to_ascii_lowercase();
            let word = lower.split(['_', '-']).next().unwrap_or_default();
            // `1080p`, `v3` and ids of digits say nothing either.
            let letters = lower.chars().filter(|c| c.is_alphabetic()).count();
            letters > 1 && !GENERIC.contains(&word) && !GENERIC.contains(&lower.as_str())
        })
        .cloned()
        .or_else(|| url.host_str().map(str::to_string))
        .unwrap_or_else(|| "video".into())
}

/// The name a stream will most likely get: `title`, or one read from the
/// address. The engine corrects the ending once it has seen the stream.
pub fn suggested_name(url: &str, title: Option<&str>, choice: &MediaChoice) -> String {
    let title = title
        .map(|title| crate::util::sanitize_filename(stem(title)))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| title_from_url(url));
    let ending = match choice {
        MediaChoice::Best | MediaChoice::Height(_) => "mp4",
        MediaChoice::Audio => "m4a",
        MediaChoice::Subtitle(_) => "vtt",
    };
    format!("{title}.{ending}")
}

/// The ending of a subtitle file.
pub(crate) fn subtitle_suffix(url: &str) -> &'static str {
    subtitle_extension(url).unwrap_or("vtt")
}

/// Join WebVTT pieces: one header, and cues repeated in the next piece once.
pub(crate) fn join_subtitles(pieces: &[String]) -> String {
    let mut out = String::new();
    let mut seen = std::collections::HashSet::new();
    for piece in pieces {
        let piece = piece.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        for (index, block) in piece.split("\n\n").enumerate() {
            let block = block.trim_matches('\n');
            if block.is_empty() || (index == 0 && block.starts_with("WEBVTT") && !out.is_empty()) {
                continue;
            }
            if index == 0 && block.starts_with("WEBVTT") {
                // `X-TIMESTAMP-MAP` ties a piece to its video piece only.
                out.push_str("WEBVTT\n\n");
            } else if seen.insert(block.to_string()) {
                out.push_str(block);
                out.push_str("\n\n");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str, choice: MediaChoice) -> crate::Result<Option<Resolved>> {
        let fetch = |url: String| async move {
            let name = url.rsplit('/').next().unwrap().to_string();
            let body = format!(
                "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\n{name}-0.ts\n#EXTINF:2,\n{name}-1.ts\n#EXT-X-ENDLIST\n"
            );
            Ok((url, body))
        };
        futures_block(resolve(
            fetch,
            "https://a.example/v/master.m3u8",
            body,
            &choice,
        ))
    }

    fn futures_block<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn urls(resolved: &Resolved) -> Vec<&str> {
        resolved
            .sources
            .iter()
            .map(|s| s.parts[0].url.rsplit('/').next().unwrap())
            .collect()
    }

    const MASTER: &str = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="English",URI="en",AUTOSELECT=YES
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="Vietnamese",URI="vi",DEFAULT=YES
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",NAME="Viet",LANGUAGE="vi",URI="sub"
#EXT-X-STREAM-INF:BANDWIDTH=900,RESOLUTION=640x360,CODECS="avc1.4d,mp4a.40.2",AUDIO="a"
low
#EXT-X-STREAM-INF:BANDWIDTH=5000,RESOLUTION=1920x1080,CODECS="hvc1.1,mp4a.40.2",AUDIO="a"
hevc
#EXT-X-STREAM-INF:BANDWIDTH=4000,RESOLUTION=1920x1080,CODECS="avc1.64,mp4a.40.2",AUDIO="a"
full
"#;

    #[test]
    fn a_choice_selects_its_streams() {
        let best = run(MASTER, MediaChoice::Best).unwrap().unwrap();
        assert_eq!(urls(&best), ["full-0.ts", "vi-0.ts"]);
        assert_eq!(best.info.duration_secs, Some(6.0));
        assert_eq!(best.bytes, Some(3000));
        let heights: Vec<_> = best.info.qualities.iter().map(|q| q.height).collect();
        assert_eq!(heights, [Some(1080), Some(360)]);

        let half = run(MASTER, MediaChoice::Height(720)).unwrap().unwrap();
        assert_eq!(urls(&half), ["low-0.ts", "vi-0.ts"]);
        let tiny = run(MASTER, MediaChoice::Height(144)).unwrap().unwrap();
        assert_eq!(urls(&tiny), ["low-0.ts", "vi-0.ts"]);
        let sound = run(MASTER, MediaChoice::Audio).unwrap().unwrap();
        assert_eq!(urls(&sound), ["vi-0.ts"]);
        let id = best.info.subtitles[0].id.clone();
        let text = run(MASTER, MediaChoice::Subtitle(id)).unwrap().unwrap();
        assert!(text.subtitle());
        assert_eq!(urls(&text), ["sub-0.ts"]);
    }

    #[test]
    fn live_locked_and_plain_lists() {
        let live = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\na.ts\n";
        let error = run(live, MediaChoice::Best).unwrap_err().to_string();
        assert!(error.contains("live stream"), "{error}");
        let locked = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST\n";
        let error = run(locked, MediaChoice::Best).unwrap_err().to_string();
        assert!(error.contains("DRM"), "{error}");
        assert!(run("#EXTM3U\n#EXTINF:3,Song\na.mp3\n", MediaChoice::Best)
            .unwrap()
            .is_none());
        assert!(run("<html></html>", MediaChoice::Best).unwrap().is_none());
    }

    #[test]
    fn a_new_map_or_clock_marks_its_part() {
        let body = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"i.mp4\",BYTERANGE=\"100@20\"\n#EXTINF:4,\na\n#EXTINF:4,\nb\n#EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"j.mp4\"\n#EXTINF:4,\nc\n#EXT-X-ENDLIST\n";
        let resolved = run(body, MediaChoice::Best).unwrap().unwrap();
        let parts = &resolved.sources[0].parts;
        let flags: Vec<_> = parts.iter().map(|p| (p.init, p.restart)).collect();
        assert_eq!(
            flags,
            [
                (true, false),
                (false, false),
                (false, false),
                (true, false),
                (false, true)
            ]
        );
        assert_eq!(parts[0].range, Some((20, 119)));
    }

    #[test]
    fn dash_periods_follow_each_other() {
        let period = |n: u32, secs: u32| {
            format!(
                r#"<Period duration="PT{secs}S">
<AdaptationSet mimeType="video/mp4"><SegmentTemplate timescale="1" initialization="{n}-$RepresentationID$-i" media="{n}-$RepresentationID$-$Time$"><SegmentTimeline><S t="0" d="4" r="-1"/></SegmentTimeline></SegmentTemplate>
<Representation id="s" height="360" bandwidth="800" codecs="avc1"/><Representation id="l" height="720" bandwidth="1600" codecs="avc1"/></AdaptationSet>
<AdaptationSet mimeType="audio/webm"><BaseURL>{n}.webm</BaseURL><Representation id="w" bandwidth="900"/></AdaptationSet>
<AdaptationSet mimeType="audio/mp4" lang="vi"><BaseURL>{n}.m4a</BaseURL><Representation id="a" bandwidth="100"/></AdaptationSet></Period>"#
            )
        };
        let mpd = format!("<MPD>{}{}</MPD>", period(1, 8), period(2, 3));
        let resolved = run(&mpd, MediaChoice::Best).unwrap().unwrap();
        assert_eq!(urls(&resolved), ["1-l-i", "1.m4a"]);
        let names: Vec<_> = resolved.sources[0]
            .parts
            .iter()
            .map(|p| (p.url.rsplit('/').next().unwrap(), p.restart))
            .collect();
        assert_eq!(
            names,
            [
                ("1-l-i", false),
                ("1-l-0", false),
                ("1-l-4", false),
                ("2-l-i", false),
                ("2-l-0", true)
            ]
        );
        assert!(resolved.sources[1].parts[1].restart);
        let live = mpd.replace("<MPD>", "<MPD type=\"dynamic\">");
        assert!(run(&live, MediaChoice::Best).is_err());
    }

    #[test]
    fn names_come_from_the_telling_part() {
        let name = |url: &str| title_from_url(url);
        assert_eq!(
            name("https://a.example/My%20Film.mp4/playlist.m3u8"),
            "My Film"
        );
        assert_eq!(
            name("https://a.example/talk/1080p/index-v1-a1.m3u8?t=1"),
            "talk"
        );
        assert_eq!(name("https://a.example/123/master.m3u8"), "a.example");
        assert_eq!(stem("Tap.1.m3u8"), "Tap.1");
    }

    #[test]
    fn subtitle_pieces_become_one_file() {
        let joined = join_subtitles(&[
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:0\n\n00:01.000 --> 00:02.000\nA\n\n".into(),
            "WEBVTT\r\n\r\n00:01.000 --> 00:02.000\r\nA\r\n\r\n00:03.000 --> 00:04.000\r\nB\r\n"
                .into(),
        ]);
        assert_eq!(
            joined,
            "WEBVTT\n\n00:01.000 --> 00:02.000\nA\n\n00:03.000 --> 00:04.000\nB\n\n"
        );
    }
}
