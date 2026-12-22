//! What a stream offers, as a row of chips: one per picture height, then
//! sound alone, then each subtitle track.

use slint::{ModelRc, SharedString, VecModel};
use usagi::media::{MediaChoice, MediaInfo, MediaQuality};
use usagi::util;

#[derive(Clone, Debug)]
pub struct MediaPick {
    info: MediaInfo,
    pub selected: usize,
}

impl MediaPick {
    pub fn new(info: MediaInfo) -> Self {
        MediaPick { info, selected: 0 }
    }

    /// Position of the first chip that is not a picture.
    fn sound_at(&self) -> usize {
        self.info.qualities.len()
    }

    pub fn choice(&self) -> MediaChoice {
        let after = self.selected.checked_sub(self.sound_at());
        match after {
            // The first is the best, whatever its height.
            None if self.selected == 0 => MediaChoice::Best,
            None => self.info.qualities[self.selected]
                .height
                .map_or(MediaChoice::Best, MediaChoice::Height),
            Some(0) => MediaChoice::Audio,
            Some(n) => match self.info.subtitles.get(n - 1) {
                Some(track) => MediaChoice::Subtitle(track.id.clone()),
                None => MediaChoice::Best,
            },
        }
    }

    fn quality(&self) -> Option<&MediaQuality> {
        self.info.qualities.get(self.selected)
    }

    /// Rough size and length of the selection, such as `~120 MB · 12:30`.
    pub fn summary(&self) -> String {
        let size = self
            .quality()
            .and_then(|quality| self.info.bytes(quality))
            .map(|bytes| format!("~{}", util::human_bytes(bytes as f64)));
        let length = self
            .info
            .duration_secs
            .filter(|secs| *secs >= 1.0)
            .map(|secs| clock(secs as u64));
        [size, length]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }

    pub fn labels(&self, tr: impl Fn(&str) -> String) -> Vec<String> {
        let pictures = self.info.qualities.iter().map(|quality| {
            quality
                .height
                .map_or_else(|| tr("Video"), |height| format!("{height}p"))
        });
        let subtitles = self
            .info
            .subtitles
            .iter()
            .map(|track| format!("{}: {}", tr("Subtitles"), track.name));
        pictures
            .chain([tr("Audio only")])
            .chain(subtitles)
            .collect()
    }
}

pub fn model(pick: Option<&MediaPick>, tr: impl Fn(&str) -> String) -> ModelRc<SharedString> {
    let labels = pick.map(|pick| pick.labels(tr)).unwrap_or_default();
    ModelRc::new(VecModel::from(
        labels
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

fn clock(secs: u64) -> String {
    let (hours, minutes, secs) = (secs / 3600, secs / 60 % 60, secs % 60);
    match hours {
        0 => format!("{minutes}:{secs:02}"),
        _ => format!("{hours}:{minutes:02}:{secs:02}"),
    }
}

/// Ask what the stream at `url` offers. An error says why it cannot be
/// downloaded.
pub async fn read(
    net: &usagi::net::NetStack,
    url: &str,
    pref: usagi::config::TransportPref,
    headers: &[(String, String)],
) -> Result<Option<MediaPick>, String> {
    match usagi::media::inspect(net, url, pref, headers).await {
        Ok(info) => Ok(info.map(MediaPick::new)),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usagi::media::MediaSubtitle;

    #[test]
    fn chips_map_to_choices() {
        let quality = |height, bits_per_sec| MediaQuality {
            height,
            bits_per_sec,
        };
        let mut pick = MediaPick::new(MediaInfo {
            duration_secs: Some(3725.4),
            qualities: vec![
                quality(Some(1080), Some(8_000_000)),
                quality(Some(360), None),
            ],
            subtitles: vec![MediaSubtitle {
                id: "s:vi".into(),
                name: "Tiếng Việt".into(),
                language: None,
            }],
        });
        let labels = pick.labels(|key| crate::i18n::vi(key).to_string());
        assert_eq!(
            labels,
            ["1080p", "360p", "Chỉ âm thanh", "Phụ đề: Tiếng Việt"]
        );
        let expected = [
            MediaChoice::Best,
            MediaChoice::Height(360),
            MediaChoice::Audio,
            MediaChoice::Subtitle("s:vi".into()),
        ];
        assert!(pick.summary().starts_with('~') && pick.summary().ends_with("1:02:05"));
        for (index, choice) in expected.into_iter().enumerate() {
            pick.selected = index;
            assert_eq!(pick.choice(), choice);
        }
        assert_eq!(pick.summary(), "1:02:05");
    }
}
