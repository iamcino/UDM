use super::{
    ensure_url_current, media_filename, resolve_url, unix_now, DownloadItem, MediaError,
    MediaResult, MediaRole, MAX_MEDIA_SEGMENTS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashType {
    Static,
    Dynamic,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashProtection {
    pub scheme: String,
    pub default_kid: bool,
}

impl DashProtection {
    pub fn summary(&self) -> String {
        if self.scheme.is_empty() {
            "DASH ContentProtection".into()
        } else {
            self.scheme.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashSegment {
    pub url: String,
    pub sequence: u64,
    pub duration_secs: Option<f64>,
    /// Inclusive byte range inside `url` as declared by the MPD.
    pub byte_range: Option<(u64, u64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashRendition {
    /// Position of the period this belongs to.
    pub period: usize,
    pub id: String,
    pub role: MediaRole,
    pub bandwidth: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Vec<String>,
    pub mime_type: Option<String>,
    pub language: Option<String>,
    pub label: Option<String>,
    pub protection: Option<DashProtection>,
    pub initialization_url: Option<String>,
    /// Inclusive byte range inside `initialization_url`.
    pub initialization_range: Option<(u64, u64)>,
    pub segments: Vec<DashSegment>,
    pub segmentation_complete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashSubtitleTrack {
    pub period: usize,
    pub id: String,
    pub language: Option<String>,
    pub label: Option<String>,
    pub format: Option<String>,
    pub protection: Option<DashProtection>,
    pub initialization_url: Option<String>,
    /// Inclusive byte range inside `initialization_url`.
    pub initialization_range: Option<(u64, u64)>,
    pub segments: Vec<DashSegment>,
    pub segmentation_complete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashManifest {
    pub kind: DashType,
    pub media_duration_secs: Option<f64>,
    pub renditions: Vec<DashRendition>,
    pub subtitles: Vec<DashSubtitleTrack>,
}

/// Parse a DASH MPD. Common VOD addressing is supported: BaseURL whole-file
/// representations, SegmentTemplate with SegmentTimeline or duration plus MPD
/// duration, and SegmentList. Network retrieval of the MPD is intentionally
/// outside this parser.
pub fn parse_dash(base_url: &str, body: &str) -> MediaResult<DashManifest> {
    let doc = roxmltree::Document::parse(body)
        .map_err(|e| MediaError::Malformed(format!("invalid MPD XML: {e}")))?;
    let mpd = doc.root_element();
    if !mpd.is_element() || mpd.tag_name().name() != "MPD" {
        return Err(MediaError::Malformed("XML root is not an MPD".into()));
    }
    let kind = match mpd
        .attribute("type")
        .unwrap_or("static")
        .to_ascii_lowercase()
        .as_str()
    {
        "static" => DashType::Static,
        "dynamic" => DashType::Dynamic,
        _ => DashType::Other,
    };
    let media_duration_secs = mpd
        .attribute("mediaPresentationDuration")
        .and_then(parse_iso8601_duration);
    let mpd_base = effective_base(base_url, mpd)?;
    let mut renditions = Vec::new();
    let mut subtitles = Vec::new();

    let periods = children(mpd, "Period");
    for (period_index, period) in periods.iter().copied().enumerate() {
        let start = |period: roxmltree::Node<'_, '_>| {
            period.attribute("start").and_then(parse_iso8601_duration)
        };
        let from = start(period).unwrap_or(0.0);
        let period_secs = period
            .attribute("duration")
            .and_then(parse_iso8601_duration)
            .or_else(|| Some(start(*periods.get(period_index + 1)?)? - from))
            .or_else(|| {
                media_duration_secs
                    .filter(|_| period_index + 1 == periods.len())
                    .map(|total| total - from)
            })
            .filter(|secs| *secs > 0.0);
        let period_base = effective_base(&mpd_base, period)?;
        for adaptation in children(period, "AdaptationSet") {
            let adaptation_base = effective_base(&period_base, adaptation)?;
            for (rep_index, representation) in children(adaptation, "Representation")
                .into_iter()
                .enumerate()
            {
                let rep_base = effective_base(&adaptation_base, representation)?;
                let id = representation
                    .attribute("id")
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("p{period_index}-r{rep_index}"));
                let codecs = split_codecs(
                    representation
                        .attribute("codecs")
                        .or_else(|| adaptation.attribute("codecs"))
                        .unwrap_or_default(),
                );
                let mime_type = representation
                    .attribute("mimeType")
                    .or_else(|| adaptation.attribute("mimeType"))
                    .map(str::to_string);
                let language = representation
                    .attribute("lang")
                    .or_else(|| representation.attribute("xml:lang"))
                    .or_else(|| adaptation.attribute("lang"))
                    .or_else(|| adaptation.attribute("xml:lang"))
                    .map(str::to_string);
                let label = adaptation
                    .attribute("label")
                    .or_else(|| adaptation.attribute("name"))
                    .map(str::to_string);
                let protection = protection_for(adaptation, representation);
                let media_kind =
                    classify(adaptation, representation, mime_type.as_deref(), &codecs);
                let Some(role) = media_kind else {
                    continue;
                };
                let layout = parse_layout(
                    &rep_base,
                    adaptation,
                    representation,
                    &id,
                    representation
                        .attribute("bandwidth")
                        .and_then(|v| v.parse().ok()),
                    period_secs.filter(|_| kind == DashType::Static),
                )?;

                if role == MediaRole::Subtitle {
                    subtitles.push(DashSubtitleTrack {
                        period: period_index,
                        id,
                        language,
                        label,
                        format: mime_type.or_else(|| codecs.first().cloned()),
                        protection,
                        initialization_url: layout.initialization_url,
                        initialization_range: layout.initialization_range,
                        segments: layout.segments,
                        segmentation_complete: layout.complete,
                    });
                } else {
                    renditions.push(DashRendition {
                        period: period_index,
                        id,
                        role,
                        bandwidth: representation
                            .attribute("bandwidth")
                            .and_then(|v| v.parse().ok()),
                        width: representation
                            .attribute("width")
                            .or_else(|| adaptation.attribute("width"))
                            .and_then(|v| v.parse().ok()),
                        height: representation
                            .attribute("height")
                            .or_else(|| adaptation.attribute("height"))
                            .and_then(|v| v.parse().ok()),
                        codecs,
                        mime_type,
                        language,
                        label,
                        protection,
                        initialization_url: layout.initialization_url,
                        initialization_range: layout.initialization_range,
                        segments: layout.segments,
                        segmentation_complete: layout.complete,
                    });
                }
            }
        }
    }

    if renditions.is_empty() && subtitles.is_empty() {
        return Err(MediaError::Malformed(
            "MPD contains no usable audio, video or subtitle representation".into(),
        ));
    }
    Ok(DashManifest {
        kind,
        media_duration_secs,
        renditions,
        subtitles,
    })
}

struct Layout {
    initialization_url: Option<String>,
    initialization_range: Option<(u64, u64)>,
    segments: Vec<DashSegment>,
    complete: bool,
}

fn parse_layout(
    base: &str,
    adaptation: roxmltree::Node<'_, '_>,
    representation: roxmltree::Node<'_, '_>,
    representation_id: &str,
    bandwidth: Option<u64>,
    period_secs: Option<f64>,
) -> MediaResult<Layout> {
    if let Some(template) = first_child(representation, "SegmentTemplate")
        .or_else(|| first_child(adaptation, "SegmentTemplate"))
    {
        return parse_segment_template(base, template, representation_id, bandwidth, period_secs);
    }
    if let Some(list) = first_child(representation, "SegmentList")
        .or_else(|| first_child(adaptation, "SegmentList"))
    {
        return parse_segment_list(base, list);
    }
    // SegmentBase or no explicit segmentation both address the representation
    // object itself. This is common for text sidecars and progressive fMP4.
    let url = resolve_url(base, "")?;
    Ok(Layout {
        initialization_url: None,
        initialization_range: None,
        segments: vec![DashSegment {
            url,
            sequence: 1,
            duration_secs: period_secs,
            byte_range: None,
        }],
        complete: true,
    })
}

fn parse_segment_template(
    base: &str,
    template: roxmltree::Node<'_, '_>,
    representation_id: &str,
    bandwidth: Option<u64>,
    period_secs: Option<f64>,
) -> MediaResult<Layout> {
    let timescale = template
        .attribute("timescale")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1)
        .max(1);
    let start_number = template
        .attribute("startNumber")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1);
    let media_template = template
        .attribute("media")
        .ok_or_else(|| MediaError::Malformed("SegmentTemplate has no media attribute".into()))?;
    let initialization_url = template
        .attribute("initialization")
        .map(|value| {
            let expanded = expand_template(value, representation_id, bandwidth, start_number, 0)?;
            resolve_url(base, &expanded)
        })
        .transpose()?;

    let mut segments = Vec::new();
    let mut incomplete = false;
    if let Some(timeline) = first_child(template, "SegmentTimeline") {
        let mut next_time = 0_u64;
        'timeline: for s in children(timeline, "S") {
            let duration = s
                .attribute("d")
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|duration| *duration > 0)
                .ok_or_else(|| {
                    MediaError::Malformed("SegmentTimeline S has no valid duration".into())
                })?;
            let mut time = s
                .attribute("t")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(next_time);
            let mut repeat = s
                .attribute("r")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if repeat < 0 {
                // "Until the period ends", when that is known.
                let offset = template
                    .attribute("presentationTimeOffset")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                if let Some(secs) = period_secs.filter(|_| s.next_sibling_element().is_none()) {
                    let left = secs * timescale as f64 - time.saturating_sub(offset) as f64;
                    repeat = (left / duration as f64 - 0.01).ceil().max(1.0) as i64 - 1;
                }
            }
            if repeat < 0 {
                // A live/open-ended repeat cannot produce a finite VOD transfer
                // set. Keep any already-addressed prefix as metadata, but mark
                // the representation incomplete rather than rejecting the whole
                // MPD and hiding clear subtitle tracks.
                incomplete = true;
                break 'timeline;
            }
            for _ in 0..=repeat {
                if segments.len() >= MAX_MEDIA_SEGMENTS {
                    return Err(MediaError::Malformed(
                        "DASH timeline expands beyond the segment safety cap".into(),
                    ));
                }
                let number = start_number
                    .checked_add(segments.len() as u64)
                    .ok_or_else(|| {
                        MediaError::Malformed(
                            "DASH startNumber overflows the segment number range".into(),
                        )
                    })?;
                let expanded =
                    expand_template(media_template, representation_id, bandwidth, number, time)?;
                segments.push(DashSegment {
                    url: resolve_url(base, &expanded)?,
                    sequence: number,
                    duration_secs: Some(duration as f64 / timescale as f64),
                    byte_range: None,
                });
                time = time.saturating_add(duration);
                next_time = time;
            }
        }
    } else {
        let Some(duration) = template
            .attribute("duration")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|duration| *duration > 0)
        else {
            return Ok(Layout {
                initialization_url,
                initialization_range: None,
                segments,
                complete: false,
            });
        };
        let Some(period_secs) = period_secs else {
            return Ok(Layout {
                initialization_url,
                initialization_range: None,
                segments,
                complete: false,
            });
        };
        let count = ((period_secs * timescale as f64) / duration as f64).ceil() as u64;
        if count as usize > MAX_MEDIA_SEGMENTS {
            return Err(MediaError::Malformed(
                "DASH duration expands beyond the segment safety cap".into(),
            ));
        }
        for index in 0..count {
            let number = start_number.checked_add(index).ok_or_else(|| {
                MediaError::Malformed("DASH startNumber overflows the segment number range".into())
            })?;
            let time = index.saturating_mul(duration);
            let expanded =
                expand_template(media_template, representation_id, bandwidth, number, time)?;
            segments.push(DashSegment {
                url: resolve_url(base, &expanded)?,
                sequence: number,
                duration_secs: Some(duration as f64 / timescale as f64),
                byte_range: None,
            });
        }
    }

    let complete = !segments.is_empty() && !incomplete;
    Ok(Layout {
        initialization_url,
        initialization_range: None,
        segments,
        complete,
    })
}

fn parse_segment_list(base: &str, list: roxmltree::Node<'_, '_>) -> MediaResult<Layout> {
    // Without a URL of its own, a piece lies inside the representation file.
    let initialization = first_child(list, "Initialization");
    let initialization_url = initialization
        .map(|node| resolve_url(base, node.attribute("sourceURL").unwrap_or_default()))
        .transpose()?;
    let initialization_range = initialization
        .and_then(|node| node.attribute("range"))
        .and_then(parse_range);
    let start_number = list
        .attribute("startNumber")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1);
    let mut segments = Vec::new();
    for segment in children(list, "SegmentURL") {
        let media = segment.attribute("media").unwrap_or_default();
        let byte_range = segment.attribute("mediaRange").and_then(parse_range);
        if media.is_empty() && byte_range.is_none() {
            continue;
        }
        if segments.len() >= MAX_MEDIA_SEGMENTS {
            return Err(MediaError::Malformed(
                "DASH SegmentList expands beyond the segment safety cap".into(),
            ));
        }
        let sequence = start_number
            .checked_add(segments.len() as u64)
            .ok_or_else(|| {
                MediaError::Malformed("DASH startNumber overflows the segment number range".into())
            })?;
        segments.push(DashSegment {
            url: resolve_url(base, media)?,
            sequence,
            duration_secs: None,
            byte_range,
        });
    }
    let complete = !segments.is_empty();
    Ok(Layout {
        initialization_url,
        initialization_range,
        segments,
        complete,
    })
}

fn format_template_integer(value: u64, width: Option<usize>) -> MediaResult<String> {
    match width {
        Some(width) if width > 20 => Err(MediaError::Malformed(format!(
            "DASH template identifier width {width} exceeds 20"
        ))),
        Some(width) if width > 0 => Ok(format!("{value:0width$}")),
        _ => Ok(value.to_string()),
    }
}

fn expand_template(
    template: &str,
    representation_id: &str,
    bandwidth: Option<u64>,
    number: u64,
    time: u64,
) -> MediaResult<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(pos) = rest.find('$') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        if after.starts_with('$') {
            out.push('$');
            rest = &after[1..];
            continue;
        }
        let Some(end) = after.find('$') else {
            return Err(MediaError::Malformed(
                "unterminated DASH template identifier".into(),
            ));
        };
        let token = &after[..end];
        let (name, width) = match token.split_once('%') {
            Some((name, format)) => {
                let width = format
                    .strip_suffix('d')
                    .and_then(|v| v.parse::<usize>().ok());
                (name, width)
            }
            None => (token, None),
        };
        match name {
            "RepresentationID" => out.push_str(representation_id),
            "Bandwidth" => out.push_str(&bandwidth.unwrap_or(0).to_string()),
            "Number" => out.push_str(&format_template_integer(number, width)?),
            "Time" => out.push_str(&format_template_integer(time, width)?),
            _ => {
                return Err(MediaError::Unsupported(format!(
                    "unsupported DASH template identifier `{name}`"
                )))
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn effective_base(parent: &str, node: roxmltree::Node<'_, '_>) -> MediaResult<String> {
    match first_child(node, "BaseURL")
        .and_then(|node| node.text())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(value) => resolve_url(parent, value),
        None => Ok(parent.to_string()),
    }
}

fn protection_for(
    adaptation: roxmltree::Node<'_, '_>,
    representation: roxmltree::Node<'_, '_>,
) -> Option<DashProtection> {
    let node = first_child(representation, "ContentProtection")
        .or_else(|| first_child(adaptation, "ContentProtection"))?;
    Some(DashProtection {
        scheme: node
            .attribute("schemeIdUri")
            .unwrap_or_default()
            .to_string(),
        default_kid: node.attributes().any(|attr| {
            attr.name().eq_ignore_ascii_case("default_kid") || attr.name() == "cenc:default_KID"
        }),
    })
}

fn classify(
    adaptation: roxmltree::Node<'_, '_>,
    representation: roxmltree::Node<'_, '_>,
    mime: Option<&str>,
    codecs: &[String],
) -> Option<MediaRole> {
    let content_type = adaptation
        .attribute("contentType")
        .or_else(|| representation.attribute("contentType"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = mime.unwrap_or_default().to_ascii_lowercase();
    let codec_text = codecs.join(" ").to_ascii_lowercase();
    if content_type == "video" || mime.starts_with("video/") {
        Some(MediaRole::Video)
    } else if content_type == "audio" || mime.starts_with("audio/") {
        Some(MediaRole::Audio)
    } else if matches!(content_type.as_str(), "text" | "subtitle" | "subtitles")
        || mime.starts_with("text/")
        || mime.contains("ttml")
        || codec_text.contains("stpp")
        || codec_text.contains("wvtt")
    {
        Some(MediaRole::Subtitle)
    } else {
        None
    }
}

/// Build an original-format plan for one selected DASH rendition plus zero or
/// more clear subtitle tracks. `None` for `rendition_id` is explicit
/// subtitle-only capture, including the lawful case where video is protected
/// and the selected subtitle track is not.
pub fn plan_dash_download(
    manifest: &DashManifest,
    rendition_id: Option<&str>,
    subtitle_ids: &[&str],
) -> MediaResult<super::MediaDownloadPlan> {
    let mut items = Vec::new();
    if let Some(id) = rendition_id {
        let rendition = manifest
            .renditions
            .iter()
            .find(|r| r.id == id)
            .ok_or(MediaError::SelectionNotFound)?;
        push_dash_media(rendition, &mut items)?;
    }
    for id in subtitle_ids {
        let subtitle = manifest
            .subtitles
            .iter()
            .find(|s| s.id == *id)
            .ok_or(MediaError::SelectionNotFound)?;
        push_dash_subtitle(subtitle, &mut items)?;
    }
    let plan = super::MediaDownloadPlan { items };
    plan.validate()?;
    Ok(plan)
}

fn push_dash_media(rendition: &DashRendition, items: &mut Vec<DownloadItem>) -> MediaResult<()> {
    if let Some(protection) = &rendition.protection {
        return Err(MediaError::DrmProtected(protection.summary()));
    }
    if !rendition.segmentation_complete || rendition.segments.is_empty() {
        return Err(MediaError::NoCompleteSegments);
    }
    let now = unix_now();
    let label = rendition
        .label
        .clone()
        .unwrap_or_else(|| rendition.id.clone());
    if let Some(init) = &rendition.initialization_url {
        ensure_url_current(init, now)?;
        items.push(DownloadItem {
            role: MediaRole::Init,
            url: init.clone(),
            filename: media_filename(MediaRole::Init, &label, None, init),
            label: label.clone(),
            language: rendition.language.clone(),
            sequence: None,
            byte_range: None,
        });
    }
    for segment in &rendition.segments {
        ensure_url_current(&segment.url, now)?;
        items.push(DownloadItem {
            role: rendition.role,
            url: segment.url.clone(),
            filename: media_filename(rendition.role, &label, Some(segment.sequence), &segment.url),
            label: label.clone(),
            language: rendition.language.clone(),
            sequence: Some(segment.sequence),
            byte_range: segment.byte_range,
        });
    }
    Ok(())
}

fn push_dash_subtitle(
    subtitle: &DashSubtitleTrack,
    items: &mut Vec<DownloadItem>,
) -> MediaResult<()> {
    if let Some(protection) = &subtitle.protection {
        return Err(MediaError::DrmProtected(protection.summary()));
    }
    if !subtitle.segmentation_complete || subtitle.segments.is_empty() {
        return Err(MediaError::NoCompleteSegments);
    }
    let now = unix_now();
    let label = subtitle
        .label
        .clone()
        .or_else(|| subtitle.language.clone())
        .unwrap_or_else(|| subtitle.id.clone());
    if let Some(init) = &subtitle.initialization_url {
        ensure_url_current(init, now)?;
        items.push(DownloadItem {
            role: MediaRole::Init,
            url: init.clone(),
            filename: media_filename(MediaRole::Init, &label, None, init),
            label: label.clone(),
            language: subtitle.language.clone(),
            sequence: None,
            byte_range: None,
        });
    }
    for segment in &subtitle.segments {
        ensure_url_current(&segment.url, now)?;
        items.push(DownloadItem {
            role: MediaRole::Subtitle,
            url: segment.url.clone(),
            filename: media_filename(
                MediaRole::Subtitle,
                &label,
                Some(segment.sequence),
                &segment.url,
            ),
            label: label.clone(),
            language: subtitle.language.clone(),
            sequence: Some(segment.sequence),
            byte_range: segment.byte_range,
        });
    }
    Ok(())
}

fn parse_range(value: &str) -> Option<(u64, u64)> {
    let (start, end) = value.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

fn children<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Vec<roxmltree::Node<'a, 'input>> {
    node.children()
        .filter(|child| child.is_element() && child.tag_name().name() == name)
        .collect()
}

fn first_child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn split_codecs(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

/// Parse the common `PTnHnMnS` subset of ISO 8601 durations used by MPDs.
fn parse_iso8601_duration(value: &str) -> Option<f64> {
    let rest = value.strip_prefix('P')?;
    let rest = rest.strip_prefix('T').unwrap_or(rest);
    let mut total = 0.0;
    let mut number = String::new();
    for c in rest.chars() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
            continue;
        }
        let amount = number.parse::<f64>().ok()?;
        number.clear();
        total += match c {
            'D' => amount * 86_400.0,
            'H' => amount * 3_600.0,
            'M' => amount * 60.0,
            'S' => amount,
            _ => return None,
        };
    }
    if total > 0.0 {
        Some(total)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_expansion_supports_widths() {
        assert_eq!(
            expand_template(
                "chunk-$Number%05d$-$Time$-$RepresentationID$.m4s",
                "v1",
                Some(7),
                12,
                9000
            )
            .unwrap(),
            "chunk-00012-9000-v1.m4s"
        );
    }

    #[test]
    fn duration_parser_handles_common_mpd_values() {
        assert_eq!(parse_iso8601_duration("PT1M30S"), Some(90.0));
        assert_eq!(parse_iso8601_duration("PT2H"), Some(7200.0));
    }
}
