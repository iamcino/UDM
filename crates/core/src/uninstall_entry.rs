//! Keeps the Windows uninstall entry ("Apps" / "Programs and Features")
//! in step with the binaries.
//!
//! Setup writes `DisplayName` ("UDM x.y.z") and `DisplayVersion` under
//! `Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM`, in HKLM for
//! an all-users install and HKCU for a per-user one. The in-app updater
//! swaps binaries without running setup, so before this module the entry
//! kept showing the version first installed. [`refresh`] rewrites the two
//! values for the entry whose `InstallLocation` is this install. It runs
//! after a successful swap (with the new version) and on every start (with
//! the running version, which heals entries left behind by older builds).
//! Writing the HKLM entry needs the same rights as writing Program Files:
//! when the process lacks them the entry is left alone and the call says
//! so; nothing else depends on it.

use std::path::Path;

/// The uninstall key setup writes (both hives, both registry views).
pub const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM";

/// What [`refresh`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    /// No entry points at this install (portable, or not Windows).
    NoEntry,
    /// The entry already shows this version.
    Current,
    /// The entry now shows this version.
    Updated,
    /// The entry is this install's but could not be written.
    Failed(String),
}

/// The `DisplayName` setup writes for `version`.
pub fn display_name(version: &str) -> String {
    format!("UDM {version}")
}

/// True when `location` (an `InstallLocation` value) names `base`.
/// Compared without case and trailing separators, as Windows paths are.
pub fn same_location(base: &Path, location: &str) -> bool {
    fn norm(s: &str) -> String {
        s.trim()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    }
    !location.trim().is_empty() && norm(&base.to_string_lossy()) == norm(location)
}

/// Point the uninstall entry of the install at `base` to `version`.
pub fn refresh(base: &Path, version: &str) -> Refresh {
    #[cfg(windows)]
    {
        platform::refresh(base, version)
    }
    #[cfg(not(windows))]
    {
        let _ = (base, version);
        Refresh::NoEntry
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use super::{display_name, same_location, Refresh, KEY};
    use std::path::Path;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn open(root: HKEY, view: u32, access: u32) -> Result<Key, u32> {
        let path = wide(KEY);
        let mut key: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, access | view, &mut key) };
        if rc == ERROR_SUCCESS {
            Ok(Key(key))
        } else {
            Err(rc)
        }
    }

    fn read(key: &Key, name: &str) -> Option<String> {
        let name = wide(name);
        let mut kind = 0u32;
        let mut len = 0u32;
        unsafe {
            if RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut len,
            ) != ERROR_SUCCESS
                || kind != REG_SZ
            {
                return None;
            }
            let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
            if RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut len,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        }
    }

    fn write(key: &Key, name: &str, value: &str) -> u32 {
        let name = wide(name);
        let data = wide(value);
        unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        }
    }

    pub(super) fn refresh(base: &Path, version: &str) -> Refresh {
        let name = display_name(version);
        let mut outcome = Refresh::NoEntry;
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
                let Ok(key) = open(root, view, KEY_QUERY_VALUE) else {
                    continue;
                };
                let ours =
                    read(&key, "InstallLocation").is_some_and(|loc| same_location(base, &loc));
                if !ours {
                    continue;
                }
                if read(&key, "DisplayVersion").as_deref() == Some(version)
                    && read(&key, "DisplayName").as_deref() == Some(name.as_str())
                {
                    if outcome == Refresh::NoEntry {
                        outcome = Refresh::Current;
                    }
                    continue;
                }
                drop(key);
                let key = match open(root, view, KEY_QUERY_VALUE | KEY_SET_VALUE) {
                    Ok(key) => key,
                    Err(rc) => {
                        outcome = Refresh::Failed(format!("open for write: error {rc}"));
                        continue;
                    }
                };
                let rc = write(&key, "DisplayVersion", version);
                let rc2 = write(&key, "DisplayName", &name);
                if rc == ERROR_SUCCESS && rc2 == ERROR_SUCCESS {
                    if !matches!(outcome, Refresh::Failed(_)) {
                        outcome = Refresh::Updated;
                    }
                } else {
                    outcome = Refresh::Failed(format!("write: error {rc}/{rc2}"));
                }
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn display_name_matches_setup() {
        // installer.nsi WriteArp: "DisplayName" "${APPNAME} ${VERSION}".
        assert_eq!(display_name("0.11.1"), "UDM 0.11.1");
    }

    #[test]
    fn location_compare_ignores_case_and_trailing_separator() {
        let base = Path::new(r"C:\Program Files\UDM");
        assert!(same_location(base, r"C:\Program Files\UDM"));
        assert!(same_location(base, r"c:\program files\udm\"));
        assert!(same_location(base, "C:/Program Files/UDM/"));
        assert!(!same_location(base, r"C:\Program Files\UDM2"));
        assert!(!same_location(base, ""));
        assert!(!same_location(base, "  "));
    }

    #[cfg(not(windows))]
    #[test]
    fn no_entry_off_windows() {
        assert_eq!(refresh(Path::new("/opt/udm"), "1.0.0"), Refresh::NoEntry);
    }
}
