//! Settings > Downloads > "Speed limit": the choices the drop-down offers and
//! the value each one stands for.
//!
//! The limit itself is the engine's app-wide speed cap
//! ([`usagi::Engine::set_speed_limit`]); it is not a `Settings` field. A cap
//! that is not one of the presets (set from the command line, say) is shown
//! as its own last choice, so opening Settings never rewrites it.

/// Presets in KiB/s, after "Off".
pub const PRESETS_KIB: [u64; 8] = [256, 512, 1024, 2048, 5120, 10240, 20480, 51200];

/// What a drop-down index stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Off,
    BytesPerSec(u64),
    /// The custom value already stored: leave it alone.
    Keep,
}

/// Labels and the selected index for the current cap.
pub fn options(current: Option<u64>, vi: bool) -> (Vec<String>, i32) {
    let mut labels = vec![if vi { "Không".to_string() } else { "Off".to_string() }];
    labels.extend(PRESETS_KIB.iter().map(|kib| label(kib * 1024, vi)));
    let index = match current {
        None => 0,
        Some(rate) => match PRESETS_KIB.iter().position(|kib| kib * 1024 == rate) {
            Some(i) => i as i32 + 1,
            None => {
                labels.push(label(rate, vi));
                labels.len() as i32 - 1
            }
        },
    };
    (labels, index)
}

/// The value behind a drop-down index, given the cap the options were built
/// from.
pub fn choice(index: i32, current: Option<u64>) -> Choice {
    if index <= 0 {
        return Choice::Off;
    }
    match PRESETS_KIB.get(index as usize - 1) {
        Some(kib) => Choice::BytesPerSec(kib * 1024),
        None if current.is_some() => Choice::Keep,
        None => Choice::Off,
    }
}

/// "512 KiB/s", "1 MiB/s", "1,5 MiB/s" (Vietnamese decimal comma).
pub fn label(bytes_per_sec: u64, vi: bool) -> String {
    let kib = bytes_per_sec as f64 / 1024.0;
    let (value, unit) = if kib >= 1024.0 {
        (kib / 1024.0, "MiB/s")
    } else {
        (kib, "KiB/s")
    };
    let mut text = if (value - value.round()).abs() < 0.05 {
        format!("{}", value.round() as u64)
    } else {
        format!("{value:.1}")
    };
    if vi {
        text = text.replace('.', ",");
    }
    format!("{text} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_and_presets_round_trip() {
        let (labels, index) = options(None, true);
        assert_eq!(labels[0], "Không");
        assert_eq!(labels[1], "256 KiB/s");
        assert_eq!(labels[3], "1 MiB/s");
        assert_eq!(labels.last().unwrap(), "50 MiB/s");
        assert_eq!(labels.len(), 9);
        assert_eq!(index, 0);
        assert_eq!(choice(0, None), Choice::Off);
        for (i, kib) in PRESETS_KIB.iter().enumerate() {
            let rate = kib * 1024;
            assert_eq!(choice(i as i32 + 1, None), Choice::BytesPerSec(rate));
            assert_eq!(options(Some(rate), false).1, i as i32 + 1);
        }
        assert_eq!(options(None, false).0[0], "Off");
    }

    #[test]
    fn a_custom_cap_is_shown_and_kept() {
        let rate = 1536 * 1024;
        let (labels, index) = options(Some(rate), true);
        assert_eq!(labels.len(), 10);
        assert_eq!(labels[9], "1,5 MiB/s");
        assert_eq!(index, 9);
        assert_eq!(choice(index, Some(rate)), Choice::Keep);
        assert_eq!(options(Some(rate), false).0[9], "1.5 MiB/s");
    }
}
