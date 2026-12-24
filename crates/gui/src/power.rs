//! Windows power calls: keep the computer awake while something downloads,
//! and put it to sleep or shut it down when everything is done
//! ([`crate::after_done`] decides when).

/// What to do with the computer once every download is done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Nothing,
    Sleep,
    ShutDown,
}

impl Action {
    /// The order of the choices on screen.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Action::Sleep,
            2 => Action::ShutDown,
            _ => Action::Nothing,
        }
    }
}

/// Keep the computer from going to sleep by itself, or allow it again. The
/// display may still turn off. Windows ties the request to the calling
/// thread and drops it when UDM ends, so always call this from the UI thread.
#[cfg(all(windows, not(test)))]
pub fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    let state = if on {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: plain flags, no pointers.
    if unsafe { SetThreadExecutionState(state) } == 0 {
        tracing::warn!(on, "Windows refused the keep-awake request");
    } else {
        tracing::debug!(on, "keep-awake request changed");
    }
}

/// Sleep or shut down now. Programs with unsaved work can still stop a
/// shutdown: nothing is forced.
#[cfg(all(windows, not(test)))]
pub fn perform(action: Action) -> Result<(), String> {
    use windows_sys::Win32::System::Power::SetSuspendState;
    use windows_sys::Win32::System::Shutdown::{
        ExitWindowsEx, EWX_HYBRID_SHUTDOWN, EWX_POWEROFF, SHTDN_REASON_FLAG_PLANNED,
    };
    let ok = match action {
        Action::Nothing => return Ok(()),
        // SAFETY: plain flags, no pointers.
        Action::Sleep => unsafe { SetSuspendState(0, 0, 0) != 0 },
        Action::ShutDown => {
            allow_shutdown()?;
            // SAFETY: plain flags, no pointers.
            unsafe {
                ExitWindowsEx(
                    EWX_POWEROFF | EWX_HYBRID_SHUTDOWN,
                    SHTDN_REASON_FLAG_PLANNED,
                ) != 0
            }
        }
    };
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

/// Turn on the shutdown privilege this process already holds.
#[cfg(all(windows, not(test)))]
fn allow_shutdown() -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LUID};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let last = || std::io::Error::last_os_error().to_string();
    let name: Vec<u16> = "SeShutdownPrivilege\0".encode_utf16().collect();
    let mut token: HANDLE = 0;
    // SAFETY: `token` is a writable handle, closed below on every path that
    // opened it; `name` is NUL-terminated; `wanted` outlives the call.
    unsafe {
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(last());
        }
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        let result = if LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) == 0 {
            Err(last())
        } else {
            let wanted = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let changed = AdjustTokenPrivileges(
                token,
                0,
                &wanted,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            // Success with ERROR_NOT_ALL_ASSIGNED means it was not granted.
            if changed == 0 || GetLastError() != 0 {
                Err(last())
            } else {
                Ok(())
            }
        };
        CloseHandle(token);
        result
    }
}

#[cfg(not(all(windows, not(test))))]
pub fn keep_awake(_on: bool) {}

#[cfg(not(all(windows, not(test))))]
pub fn perform(action: Action) -> Result<(), String> {
    match action {
        Action::Nothing => Ok(()),
        // Tests must never put the machine that runs them to sleep.
        _ => Err("only available on Windows".into()),
    }
}
