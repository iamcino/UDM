use super::{
    ensure_url_current, media_filename, resolve_url, unix_now, DownloadItem, MediaError,
    MediaResult, MediaRole, MAX_MEDIA_SEGMENTS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsVariant {
    pub id: String,
    pub uri: String,
    pub bandwidth: Option<u64>,
    pub average_bandwidth: Option<u64>,
    pub resolution: Option<Resolution>,
    pub codecs: Vec<String>,
    pub frame_rate: Option<f64>,
    pub audio_group: Option<String>,
    pub video_group: Option<String>,
    pub subtitles_group: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HlsRenditionKind {
    Audio,
    Video,
    Subtitles,
    ClosedCaptions,
}

impl HlsRenditionKind {
    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_uppercase().as_str() {
            "AUDIO" => Some(Self::Audio),
            "VIDEO" => Some(Self::Video),
            "SUBTITLES" => Some(Self::Subtitles),
            "CLOSED-CAPTIONS" => Some(Self::ClosedCaptions),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsRendition {
    pub kind: HlsRenditionKind,
    pub group_id: String,
    pub name: String,
    pub language: Option<String>,
    pub uri: Option<String>,
    pub default: bool,
    pub autoselect: bool,
    pub forced: bool,
}

impl HlsRendition {
    pub fn id(&self) -> String {
        format!("{}:{}", self.group_id, self.name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsMasterPlaylist {
    pub variants: Vec<HlsVariant>,
    pub renditions: Vec<HlsRendition>,
    pub session_keys: Vec<HlsKey>,
}

impl HlsMasterPlaylist {
    pub fn subtitle_tracks(&self) -> Vec<&HlsRendition> {
        self.renditions
            .iter()
            .filter(|r| {
                matches!(
                    r.kind,
                    HlsRenditionKind::Subtitles | HlsRenditionKind::ClosedCaptions
                ) && r.uri.is_some()
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsKey {
    pub method: String,
    pub key_format: Option<String>,
    pub uri: Option<String>,
    pub iv: Option<String>,
}

impl HlsKey {
    pub fn encrypted(&self) -> bool {
        !self.method.eq_ignore_ascii_case("NONE")
    }

    pub fn summary(&self) -> String {
        match &self.key_format {
            Some(format) => format!("{}, key format {}", self.method, format),
            None => self.method.clone(),
        }
    }

    pub fn is_drm_scheme(&self) -> bool {
        let text = format!(
            "{} {}",
            self.key_format.as_deref().unwrap_or_default(),
            self.method
        )
        .to_ascii_lowercase();
        text.contains("widevine")
            || text.contains("playready")
            || text.contains("fairplay")
            || text.contains("com.apple")
            || text.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed")
            || text.contains("9a04f079-9840-4286-ab92-e65be0885f95")
            || text.contains("drm")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsSegment {
    pub sequence: u64,
    pub uri: String,
    pub duration_secs: f64,
    pub title: Option<String>,
    /// `(offset, length)` inside `uri`.
    pub byte_range: Option<(u64, u64)>,
    pub encryption: Option<HlsKey>,
    /// Initialization piece in force here, with its `(offset, length)`.
    pub init: Option<(String, Option<(u64, u64)>)>,
    /// The clock or the format starts over at this segment.
    pub discontinuity: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsMediaPlaylist {
    pub target_duration_secs: Option<f64>,
    pub media_sequence: u64,
    pub end_list: bool,
    pub init_uri: Option<String>,
    pub keys: Vec<HlsKey>,
    pub segments: Vec<HlsSegment>,
}

impl HlsMediaPlaylist {
    pub fn encryption_summary(&self) -> Option<String> {
        self.keys
            .iter()
            .filter(|key| key.encrypted())
            .map(HlsKey::summary)
            .next()
    }

    pub fn drm_summary(&self) -> Option<String> {
        self.keys
            .iter()
            .filter(|key| key.encrypted() && key.is_drm_scheme())
            .map(HlsKey::summary)
            .next()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HlsPlaylist {
    Master(HlsMasterPlaylist),
    Media(HlsMediaPlaylist),
}

/// Parse one HLS playlist body. Master playlists list variants/renditions;
/// media playlists enumerate segments. The caller fetches child playlists, so
/// this function does not perform network I/O.
pub fn parse_hls(base_url: &str, body: &str) -> MediaResult<HlsPlaylist> {
    let mut lines = body.lines();
    if lines.next().map(str::trim) != Some("#EXTM3U") {
        return Err(MediaError::Malformed(
            "HLS playlist does not start with #EXTM3U".into(),
        ));
    }

    let has_stream = body
        .lines()
        .any(|line| line.starts_with("#EXT-X-STREAM-INF"));
    if has_stream {
        parse_master(base_url, body).map(HlsPlaylist::Master)
    } else {
        parse_media_playlist(base_url, body).map(HlsPlaylist::Media)
    }
}

fn parse_master(base_url: &str, body: &str) -> MediaResult<HlsMasterPlaylist> {
    let mut variants = Vec::new();
    let mut renditions = Vec::new();
    let mut session_keys = Vec::new();
    let mut pending_variant: Option<std::collections::HashMap<String, String>> = None;

    for raw in body.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(attrs) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_attribute_list(attrs)?;
            let kind = HlsRenditionKind::parse(required(&attrs, "TYPE")?).ok_or_else(|| {
                MediaError::Malformed(format!(
                    "unsupported EXT-X-MEDIA TYPE `{}`",
                    required(&attrs, "TYPE").unwrap_or("<missing>")
                ))
            })?;
            let group_id = required(&attrs, "GROUP-ID")?.to_string();
            let name = required(&attrs, "NAME")?.to_string();
            let uri = match attrs.get("URI") {
                Some(uri) => Some(resolve_url(base_url, uri)?),
                None => None,
            };
            renditions.push(HlsRendition {
                kind,
                group_id,
                name,
                language: attrs.get("LANGUAGE").cloned(),
                uri,
                default: yes(&attrs, "DEFAULT"),
                autoselect: yes(&attrs, "AUTOSELECT"),
                forced: yes(&attrs, "FORCED"),
            });
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-SESSION-KEY:") {
            session_keys.push(parse_key(&parse_attribute_list(attrs)?)?);
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            if pending_variant.is_some() {
                return Err(MediaError::Malformed(
                    "EXT-X-STREAM-INF is missing its URI line".into(),
                ));
            }
            pending_variant = Some(parse_attribute_list(attrs)?);
        } else if !line.starts_with('#') {
            let Some(attrs) = pending_variant.take() else {
                return Err(MediaError::Malformed(
                    "master playlist URI has no EXT-X-STREAM-INF".into(),
                ));
            };
            let uri = resolve_url(base_url, line)?;
            variants.push(HlsVariant {
                id: format!("hls-variant-{}", variants.len()),
                uri,
                bandwidth: parse_u64_attr(&attrs, "BANDWIDTH"),
                average_bandwidth: parse_u64_attr(&attrs, "AVERAGE-BANDWIDTH"),
                resolution: attrs.get("RESOLUTION").and_then(|v| parse_resolution(v)),
                codecs: attrs
                    .get("CODECS")
                    .map(|v| {
                        v.split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                frame_rate: attrs.get("FRAME-RATE").and_then(|v| v.parse().ok()),
                audio_group: attrs.get("AUDIO").cloned(),
                video_group: attrs.get("VIDEO").cloned(),
                subtitles_group: attrs.get("SUBTITLES").cloned(),
            });
        }
    }

    if pending_variant.is_some() {
        return Err(MediaError::Malformed(
            "final EXT-X-STREAM-INF is missing its URI line".into(),
        ));
    }
    if variants.is_empty() {
        return Err(MediaError::Malformed(
            "master playlist contains no variants".into(),
        ));
    }
    Ok(HlsMasterPlaylist {
        variants,
        renditions,
        session_keys,
    })
}

fn parse_media_playlist(base_url: &str, body: &str) -> MediaResult<HlsMediaPlaylist> {
    let mut target_duration_secs = None;
    let mut media_sequence = 0_u64;
    let mut end_list = false;
    let mut init_uri = None;
    let mut init = None;
    let mut discontinuity = false;
    let mut keys = Vec::new();
    let mut active_key: Option<HlsKey> = None;
    let mut segments = Vec::new();
    let mut pending_inf: Option<(f64, Option<String>)> = None;
    let mut pending_range: Option<(u64, Option<u64>)> = None;
    let mut next_range_offset = 0_u64;
    let mut last_range_uri: Option<String> = None;

    for raw in body.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(value) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            target_duration_secs = Some(
                value
                    .parse()
                    .map_err(|_| MediaError::Malformed("invalid EXT-X-TARGETDURATION".into()))?,
            );
        } else if let Some(value) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            media_sequence = value
                .parse()
                .map_err(|_| MediaError::Malformed("invalid EXT-X-MEDIA-SEQUENCE".into()))?;
        } else if line == "#EXT-X-ENDLIST" {
            end_list = true;
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attribute_list(attrs)?;
            let uri = required(&attrs, "URI")?;
            let uri = resolve_url(base_url, uri)?;
            let range =
                attrs
                    .get("BYTERANGE")
                    .map(|value| {
                        let (length, offset) = value.split_once('@').unwrap_or((value, "0"));
                        offset.parse().ok().zip(length.parse().ok()).ok_or_else(|| {
                            MediaError::Malformed("invalid EXT-X-MAP BYTERANGE".into())
                        })
                    })
                    .transpose()?;
            init_uri = Some(uri.clone());
            init = Some((uri, range));
        } else if line == "#EXT-X-DISCONTINUITY" {
            discontinuity = true;
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-KEY:") {
            let key = parse_key(&parse_attribute_list(attrs)?)?;
            active_key = if key.encrypted() {
                Some(key.clone())
            } else {
                None
            };
            keys.push(key);
        } else if let Some(value) = line.strip_prefix("#EXTINF:") {
            let (duration, title) = match value.split_once(',') {
                Some((duration, title)) => (
                    duration,
                    Some(title.trim().to_string()).filter(|s| !s.is_empty()),
                ),
                None => (value, None),
            };
            let duration = duration
                .trim()
                .parse::<f64>()
                .map_err(|_| MediaError::Malformed("invalid EXTINF duration".into()))?;
            if !duration.is_finite() || duration < 0.0 {
                return Err(MediaError::Malformed("invalid EXTINF duration".into()));
            }
            pending_inf = Some((duration, title));
        } else if let Some(value) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            let (length, offset) = match value.split_once('@') {
                Some((length, offset)) => (length, Some(offset)),
                None => (value, None),
            };
            let length = length
                .parse::<u64>()
                .map_err(|_| MediaError::Malformed("invalid EXT-X-BYTERANGE length".into()))?;
            let offset = offset
                .map(str::parse::<u64>)
                .transpose()
                .map_err(|_| MediaError::Malformed("invalid EXT-X-BYTERANGE offset".into()))?;
            pending_range = Some((length, offset));
        } else if !line.starts_with('#') {
            let Some((duration, title)) = pending_inf.take() else {
                return Err(MediaError::Malformed(
                    "media segment URI has no preceding EXTINF".into(),
                ));
            };
            let uri = resolve_url(base_url, line)?;
            let byte_range = pending_range.take().map(|(length, explicit)| {
                let continuing_same_resource = last_range_uri.as_deref() == Some(uri.as_str());
                let start = explicit.unwrap_or(if continuing_same_resource {
                    next_range_offset
                } else {
                    0
                });
                next_range_offset = start.saturating_add(length);
                last_range_uri = Some(uri.clone());
                (start, length)
            });
            if segments.len() >= MAX_MEDIA_SEGMENTS {
                return Err(MediaError::Malformed(
                    "HLS playlist expands beyond the segment safety cap".into(),
                ));
            }
            let sequence = media_sequence
                .checked_add(segments.len() as u64)
                .ok_or_else(|| {
                    MediaError::Malformed(
                        "HLS EXT-X-MEDIA-SEQUENCE overflows the segment number range".into(),
                    )
                })?;
            segments.push(HlsSegment {
                sequence,
                uri,
                duration_secs: duration,
                title,
                byte_range,
                encryption: active_key.clone(),
                init: init.clone(),
                discontinuity: std::mem::take(&mut discontinuity),
            });
        }
    }

    if pending_inf.is_some() {
        return Err(MediaError::Malformed(
            "final EXTINF is missing its segment URI".into(),
        ));
    }
    if target_duration_secs.is_none() || segments.is_empty() {
        return Err(MediaError::Malformed(
            "HLS media playlist has no target duration or no segments".into(),
        ));
    }
    Ok(HlsMediaPlaylist {
        target_duration_secs,
        media_sequence,
        end_list,
        init_uri,
        keys,
        segments,
    })
}

fn parse_key(attrs: &std::collections::HashMap<String, String>) -> MediaResult<HlsKey> {
    let method = required(attrs, "METHOD")?.to_string();
    // Key URIs intentionally remain opaque text. The resolver records the
    // encryption declaration, but never resolves, fetches or otherwise uses a
    // key - including non-HTTP key schemes such as skd: or data:.
    let uri = attrs.get("URI").cloned();
    Ok(HlsKey {
        method,
        key_format: attrs.get("KEYFORMAT").cloned(),
        uri,
        iv: attrs.get("IV").cloned(),
    })
}

/// One already-fetched media playlist selected for download. HLS masters only
/// carry playlist URIs; capture/network layers provide the fetched playlist to
/// this core planner.
#[derive(Debug, Clone, Copy)]
pub struct HlsPlaylistSelection<'a> {
    pub role: MediaRole,
    pub label: &'a str,
    pub language: Option<&'a str>,
    pub playlist: &'a HlsMediaPlaylist,
}

/// Build an original-format transfer plan for one selected HLS rendition plus
/// zero or more selected subtitle playlists. Passing `None` for media is the
/// explicit subtitle-only path used when the media itself is protected but the
/// selected subtitle tracks are clear.
pub fn plan_hls_download(
    media: Option<HlsPlaylistSelection<'_>>,
    subtitles: &[HlsPlaylistSelection<'_>],
) -> MediaResult<super::MediaDownloadPlan> {
    let mut items = Vec::new();
    if let Some(selection) = media {
        if !matches!(selection.role, MediaRole::Video | MediaRole::Audio) {
            return Err(MediaError::Malformed(
                "HLS media selection must be audio or video".into(),
            ));
        }
        push_hls_playlist(selection, &mut items)?;
    }
    for selection in subtitles {
        if selection.role != MediaRole::Subtitle {
            return Err(MediaError::Malformed(
                "HLS subtitle selection has a non-subtitle role".into(),
            ));
        }
        push_hls_playlist(*selection, &mut items)?;
    }
    let plan = super::MediaDownloadPlan { items };
    plan.validate()?;
    Ok(plan)
}

fn push_hls_playlist(
    selection: HlsPlaylistSelection<'_>,
    items: &mut Vec<DownloadItem>,
) -> MediaResult<()> {
    if let Some(drm) = selection.playlist.drm_summary() {
        return Err(MediaError::DrmProtected(drm));
    }
    if let Some(encrypted) = selection.playlist.encryption_summary() {
        return Err(MediaError::EncryptedMedia(encrypted));
    }
    if selection.playlist.segments.is_empty() {
        return Err(MediaError::NoCompleteSegments);
    }
    let now = unix_now();
    let track = match selection.language {
        Some(language) if !language.is_empty() => format!("{}-{}", selection.label, language),
        _ => selection.label.to_string(),
    };
    if let Some(init) = &selection.playlist.init_uri {
        ensure_url_current(init, now)?;
        items.push(DownloadItem {
            role: MediaRole::Init,
            url: init.clone(),
            filename: media_filename(MediaRole::Init, &track, None, init),
            label: selection.label.into(),
            language: selection.language.map(str::to_string),
            sequence: None,
            byte_range: None,
        });
    }
    for segment in &selection.playlist.segments {
        ensure_url_current(&segment.uri, now)?;
        if let Some(key) = &segment.encryption {
            if key.encrypted() {
                if key.is_drm_scheme() {
                    return Err(MediaError::DrmProtected(key.summary()));
                }
                return Err(MediaError::EncryptedMedia(key.summary()));
            }
        }
        items.push(DownloadItem {
            role: selection.role,
            url: segment.uri.clone(),
            filename: media_filename(selection.role, &track, Some(segment.sequence), &segment.uri),
            label: selection.label.into(),
            language: selection.language.map(str::to_string),
            sequence: Some(segment.sequence),
            byte_range: segment
                .byte_range
                .map(|(start, length)| (start, start.saturating_add(length.saturating_sub(1)))),
        });
    }
    Ok(())
}

fn parse_attribute_list(input: &str) -> MediaResult<std::collections::HashMap<String, String>> {
    let mut out = std::collections::HashMap::new();
    let bytes = input.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && (bytes[pos] == b',' || bytes[pos].is_ascii_whitespace()) {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let key_start = pos;
        while pos < bytes.len() && bytes[pos] != b'=' && bytes[pos] != b',' {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            return Err(MediaError::Malformed(format!(
                "invalid HLS attribute list near `{input}`"
            )));
        }
        let key = input[key_start..pos].trim().to_ascii_uppercase();
        if key.is_empty() {
            return Err(MediaError::Malformed("empty HLS attribute name".into()));
        }
        pos += 1;
        let value = if pos < bytes.len() && bytes[pos] == b'"' {
            pos += 1;
            let start = pos;
            while pos < bytes.len() && bytes[pos] != b'"' {
                pos += 1;
            }
            if pos >= bytes.len() {
                return Err(MediaError::Malformed(
                    "unterminated quoted HLS attribute".into(),
                ));
            }
            let value = input[start..pos].to_string();
            pos += 1;
            value
        } else {
            let start = pos;
            while pos < bytes.len() && bytes[pos] != b',' {
                pos += 1;
            }
            input[start..pos].trim().to_string()
        };
        out.insert(key, value);
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b',' {
            pos += 1;
        } else if pos < bytes.len() {
            return Err(MediaError::Malformed(
                "missing comma in HLS attribute list".into(),
            ));
        }
    }
    Ok(out)
}

fn required<'a>(
    attrs: &'a std::collections::HashMap<String, String>,
    key: &str,
) -> MediaResult<&'a str> {
    attrs
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| MediaError::Malformed(format!("missing HLS attribute {key}")))
}

fn yes(attrs: &std::collections::HashMap<String, String>, key: &str) -> bool {
    attrs
        .get(key)
        .is_some_and(|v| v.eq_ignore_ascii_case("YES"))
}

fn parse_u64_attr(attrs: &std::collections::HashMap<String, String>, key: &str) -> Option<u64> {
    attrs.get(key)?.parse().ok()
}

fn parse_resolution(value: &str) -> Option<Resolution> {
    let (width, height) = value.split_once('x')?;
    Some(Resolution {
        width: width.parse().ok()?,
        height: height.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_list_handles_quoted_commas() {
        let attrs = parse_attribute_list("CODECS=\"avc1.42,mp4a.40\",BANDWIDTH=10").unwrap();
        assert_eq!(attrs["CODECS"], "avc1.42,mp4a.40");
        assert_eq!(attrs["BANDWIDTH"], "10");
    }

    #[test]
    fn quoted_attribute_preserves_unicode() {
        let attrs = parse_attribute_list("NAME=\"Tiếng Việt\",LANGUAGE=\"vi\"").unwrap();
        assert_eq!(attrs["NAME"], "Tiếng Việt");
    }
}
