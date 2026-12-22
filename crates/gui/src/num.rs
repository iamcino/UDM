//! Sizes and speeds as the interface writes them: `6.20 GiB` in English,
//! `6,20 GiB` in Vietnamese. The engine and the command line always write a
//! point (`usagi::util`).

use std::cell::Cell;

use usagi::util;

thread_local! {
    // All interface text is built on the UI thread.
    static COMMA: Cell<bool> = const { Cell::new(false) };
}

/// Called with the interface language before text is built.
pub fn set_vietnamese(vietnamese: bool) {
    COMMA.with(|comma| comma.set(vietnamese));
}

fn local(text: String) -> String {
    if COMMA.with(Cell::get) {
        text.replace('.', ",")
    } else {
        text
    }
}

pub fn human_bytes(bytes: f64) -> String {
    local(util::human_bytes(bytes))
}

pub fn human_bytes_opt(bytes: Option<u64>) -> String {
    local(util::human_bytes_opt(bytes))
}

pub fn human_speed(bps: f64) -> String {
    local(util::human_speed(bps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_mark_follows_the_language() {
        let size = 6.2 * 1024.0 * 1024.0 * 1024.0;
        set_vietnamese(true);
        assert_eq!(human_bytes(size), "6,20 GiB");
        assert_eq!(human_bytes_opt(Some(1536)), "1,50 KiB");
        assert_eq!(human_speed(size), "6,20 GiB/s");
        assert_eq!(human_speed(0.0), "-- B/s");
        set_vietnamese(false);
        assert_eq!(human_bytes(size), "6.20 GiB");
    }
}
