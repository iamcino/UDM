//! The season UDM's own icon is dressed for.
//!
//! The rabbit on the taskbar, in the tray and in notices is folded from
//! paper. In December it wears a jumper. The logo inside the windows follows
//! the theme instead (`logo.rs`).
//!
//! The icon in the file itself (Explorer, shortcuts, setup) can't change by
//! date, so a release built in December carries the jumper there
//! (`build.rs`, `installer.nsi`) and the next one takes it off.

use std::time::{SystemTime, UNIX_EPOCH};

/// The month, 1 to 12, of a day counted from 1970-01-01.
const fn month(day: u64) -> u32 {
    // Years that begin in March, so the leap day comes last.
    let of_era = (day + 719_468) % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    ((of_year * 5 + 2) / 153 + 2) as u32 % 12 + 1
}

/// December, in UTC: nobody minds a few hours at either end.
pub fn christmas() -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    month(now.as_secs() / 86_400) == 12
}

#[cfg(test)]
mod tests {
    use super::month;

    #[test]
    fn a_day_has_its_month() {
        for (day, want) in [
            (0, 1),
            (58, 2),
            (59, 3),
            (364, 12),
            (365, 1),
            // 2024-02-29 and the day after.
            (19_782, 2),
            (19_783, 3),
            // 2026-11-30, 2026-12-01, 2026-12-31, 2027-01-01.
            (20_787, 11),
            (20_788, 12),
            (20_818, 12),
            (20_819, 1),
        ] {
            assert_eq!(month(day), want, "day {day}");
        }
    }
}
