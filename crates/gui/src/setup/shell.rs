//! Starting another program and waiting for it, with an administrator's rights
//! when it needs them.

use std::path::Path;

/// The person said No where Windows asked for an administrator.
pub const REFUSED: u32 = 1223;

/// Runs `file` and gives its exit code. `switches` goes to it as it is, since the
/// installer reads its command line in its own way.
#[cfg(windows)]
pub fn run(file: &Path, switches: &str, admin: bool) -> Result<u32, u32> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let file: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let switches: Vec<u16> = switches.encode_utf16().chain([0]).collect();
    let verb: Vec<u16> = if admin { "runas" } else { "open" }
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: plain numbers and pointers, for which zero is valid. The three
    // strings outlive the call, and the handle is closed once.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = switches.as_ptr();
        info.nShow = SW_HIDE as i32;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess == 0 {
            return Err(GetLastError());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

#[cfg(not(windows))]
pub fn run(_: &Path, _: &str, _: bool) -> Result<u32, u32> {
    Err(1)
}

/// Whether this process already has an administrator's rights.
#[cfg(windows)]
pub fn is_admin() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the sizes are those of the locals, and the token is closed once.
    unsafe {
        let mut token = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut _,
            size,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}
