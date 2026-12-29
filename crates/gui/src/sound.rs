//! The sounds of the theme, which the kit makes.
//!
//! UDM makes a sound of its own only while one of its windows is in front.
//! Otherwise Windows plays its own with the notification, so Do not disturb,
//! full-screen programs and the volume of notifications stay respected.

use std::sync::atomic::{AtomicI32, AtomicU8, Ordering};

pub use cino_ui::sound::Cue;

static CHOICE: AtomicU8 = AtomicU8::new(0);
static THEME: AtomicI32 = AtomicI32::new(0);

/// In the order of `SOUND_CHOICES` in `usagi::config`: off, notices, and
/// touches as well.
pub fn choose(choice: &str, theme: i32) {
    let at = usagi::config::SOUND_CHOICES
        .iter()
        .position(|name| *name == choice);
    CHOICE.store(at.unwrap_or(0) as u8, Ordering::Relaxed);
    THEME.store(theme, Ordering::Relaxed);
}

pub fn touches() -> bool {
    CHOICE.load(Ordering::Relaxed) == 2
}

/// The number of a theme in the kit's `Material.kind`, as in `UdmState.wear`.
fn kind_of(theme: i32) -> i32 {
    match theme {
        0 => 6,
        // Classic is no material; porcelain has the plainest click.
        crate::classic::FAMILY => 0,
        _ => (theme - 1).clamp(0, 5),
    }
}

/// Says that something happened. False when that is left to Windows.
pub fn notice(cue: Cue) -> bool {
    if CHOICE.load(Ordering::Relaxed) == 0 || !in_front() {
        return false;
    }
    let kind = kind_of(THEME.load(Ordering::Relaxed));
    cino_ui::sound::play(cino_ui::material::Kind::from_index(kind), cue)
}

#[cfg(windows)]
fn in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut owner = 0;
    // SAFETY: a window that is gone by now only leaves `owner` at 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
    owner == std::process::id()
}

#[cfg(not(windows))]
fn in_front() -> bool {
    false
}
