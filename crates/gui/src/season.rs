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

/// Year, month and day of a day counted from 1970-01-01.
const fn date(day: u64) -> (i32, u32, u32) {
    // Years that begin in March, so the leap day comes last.
    let day = day + 719_468;
    let of_era = day % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let march = (of_year * 5 + 2) / 153;
    let month = (march + 2) as u32 % 12 + 1;
    let year = year + day / 146_097 * 400 + (month <= 2) as u64;
    (
        year as i32,
        month,
        (of_year - (march * 153 + 2) / 5) as u32 + 1,
    )
}

/// Today in UTC: nobody minds a few hours at either end of a season.
pub fn today() -> (i32, u32, u32) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    date(now.as_secs() / 86_400)
}

/// December.
pub fn christmas() -> bool {
    today().1 == 12
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn a_day_has_its_date() {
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
            assert_eq!(date(day).1, want, "day {day}");
        }
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(19_782), (2024, 2, 29));
        assert_eq!(date(20_818), (2026, 12, 31));
        assert_eq!(date(20_819), (2027, 1, 1));
    }
}
