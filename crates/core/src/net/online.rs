//! Whether Windows says this computer can reach the internet.
//!
//! A hint, never a gate: a download that waits for the network is woken when
//! the answer turns to yes, but it is also tried from time to time while the
//! answer is no, because Windows can be wrong behind some firewalls.

/// `Some(false)` when Windows sees no network or only the local one,
/// `Some(true)` when it sees the internet, `None` when it cannot tell
/// (before Windows 10 2004, and on other systems).
pub fn online() -> Option<bool> {
    level().and_then(from_level)
}

/// `NL_NETWORK_CONNECTIVITY_LEVEL_HINT`.
fn from_level(level: i32) -> Option<bool> {
    match level {
        1 | 2 => Some(false),
        3 | 4 => Some(true),
        _ => None,
    }
}

#[cfg(not(windows))]
fn level() -> Option<i32> {
    None
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn level() -> Option<i32> {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    /// `NL_NETWORK_CONNECTIVITY_HINT`.
    #[repr(C)]
    #[derive(Default)]
    struct Hint {
        level: i32,
        cost: i32,
        approaching_data_limit: u8,
        over_data_limit: u8,
        roaming: u8,
    }
    type Ask = unsafe extern "system" fn(*mut Hint) -> u32;

    // Looked up by name: Windows before 10 2004 does not have it, and a
    // missing import would keep UDM from starting there.
    static ASK: OnceLock<Option<Ask>> = OnceLock::new();
    let ask = (*ASK.get_or_init(|| {
        let name: Vec<u16> = "iphlpapi.dll\0".encode_utf16().collect();
        // SAFETY: both names end in a zero, the library stays loaded, and
        // the type is the documented signature of the function.
        unsafe {
            let library = LoadLibraryExW(name.as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library == 0 {
                return None;
            }
            GetProcAddress(library, c"GetNetworkConnectivityHint".as_ptr().cast()).map(|found| {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(found)
            })
        }
    }))?;
    let mut hint = Hint::default();
    // SAFETY: `hint` has the documented layout and outlives the call.
    (unsafe { ask(&mut hint) } == 0).then_some(hint.level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_counts() {
        assert_eq!(from_level(0), None);
        assert_eq!(from_level(1), Some(false));
        assert_eq!(from_level(2), Some(false));
        assert_eq!(from_level(3), Some(true));
        assert_eq!(from_level(4), Some(true));
        assert_eq!(from_level(5), None);
    }

    /// The real call answers without a fault, whatever it says.
    #[test]
    fn asking_is_safe() {
        let _ = online();
    }
}
