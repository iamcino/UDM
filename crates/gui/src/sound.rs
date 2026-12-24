//! The sounds of the theme: the kit makes those of its materials, `ember_sound`
//! those of the charcoal.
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

/// Says that something happened. False when that is left to Windows.
pub fn notice(cue: Cue) -> bool {
    if CHOICE.load(Ordering::Relaxed) == 0 || !in_front() {
        return false;
    }
    match THEME.load(Ordering::Relaxed) {
        0 => play_ember(cue),
        theme => cino_ui::sound::play(cino_ui::material::Kind::from_index(theme - 1), cue),
    }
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

/// Plays at once and returns; a new sound replaces the one before.
#[cfg(windows)]
pub fn play_ember(cue: Cue) -> bool {
    use std::collections::HashMap;
    use std::sync::{atomic::AtomicU32, Mutex};
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM,
    };
    static TURN: AtomicU32 = AtomicU32::new(0);
    static MADE: Mutex<Option<HashMap<(Cue, u32), &'static [u8]>>> = Mutex::new(None);
    // No two cracks are the same.
    let variant = match cue {
        Cue::Press => TURN.fetch_add(1, Ordering::Relaxed) % 4,
        _ => 0,
    };
    let Ok(mut made) = MADE.lock() else {
        return false;
    };
    // Windows reads the memory while it plays, so a sound is never freed.
    // There are 22 of them at most.
    let file: &'static [u8] = made
        .get_or_insert_with(HashMap::new)
        .entry((cue, variant))
        .or_insert_with(|| Box::leak(crate::ember_sound::wav(cue, variant).into_boxed_slice()));
    let flags = SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM;
    // SAFETY: `file` is a whole WAV file that lives as long as the process.
    unsafe { PlaySoundW(file.as_ptr().cast(), 0, flags) != 0 }
}

#[cfg(not(windows))]
pub fn play_ember(cue: Cue) -> bool {
    let _ = crate::ember_sound::wav(cue, 0);
    false
}
