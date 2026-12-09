//! The only runtime path to machine Native Messaging registry writes.
use crate::reg::{Hive, InstallScope};
use std::io;

/// Refuse before any write-capable registry open. Shared by every low-level
/// set/delete, including maintenance entry points invoked directly.
pub(crate) fn authorize_write(hive: Hive) -> io::Result<()> {
    if hive == Hive::CurrentUser {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("host directory missing"))?;
    let paths = usagi::Paths::discover().map_err(|e| io::Error::other(e.to_string()))?;
    authorize_machine(
        is_elevated(),
        crate::scope::discover(&paths) == InstallScope::Machine
            && crate::scope::matches_install(dir, Hive::LocalMachine, "machine"),
    )
}

fn authorize_machine(elevated: bool, installed: bool) -> io::Result<()> {
    if !elevated || !installed {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied,
            "machine host operation refused before registry write: elevated installed host required"));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn is_elevated() -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut token = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut value: TOKEN_ELEVATION = std::mem::zeroed();
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut value as *mut _ as *mut _,
            std::mem::size_of_val(&value) as u32,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && value.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub(crate) fn is_elevated() -> bool {
    false
}

/// Invoked only by an explicit user toggle, never startup repair. The child
/// receives family/ID only; no caller-controlled path or registry key crosses
/// the privilege boundary. User metadata is written by the original process.
#[cfg(windows)]
pub(crate) fn request(args: &str, scope: InstallScope) -> io::Result<()> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        UI::Shell::{
            ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        },
    };
    if scope != InstallScope::Machine {
        return Err(io::Error::other(
            "elevation is restricted to machine installs",
        ));
    }
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("host directory missing"))?;
    if !crate::scope::matches_install(dir, Hive::LocalMachine, "machine") {
        return Err(io::Error::other(
            "machine registration requires the installed UDM-host",
        ));
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(args);
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.hProcess == 0 {
            return Err(io::Error::other("elevation returned no process handle"));
        }
        let waited = WaitForSingleObject(info.hProcess, 120_000);
        let mut code = 1;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if waited != WAIT_OBJECT_0 || got == 0 || code != 0 {
            return Err(io::Error::other(format!(
                "machine registration did not complete (exit {code}); retry the toggle"
            )));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn request(_args: &str, _scope: InstallScope) -> io::Result<()> {
    Err(io::Error::other("elevation exists only on Windows"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn machine_write_refused_before_any_registry_call_without_both_proofs() {
        assert!(authorize_machine(false, true).is_err());
        assert!(authorize_machine(true, false).is_err());
        assert!(authorize_machine(false, false).is_err());
        assert!(authorize_machine(true, true).is_ok());
        assert!(authorize_write(Hive::CurrentUser).is_ok());
    }
}
