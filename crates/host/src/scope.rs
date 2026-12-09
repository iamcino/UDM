//! Installer scope, independent of the user's data-directory choice.
use crate::reg::{Hive, InstallScope, SCOPE_VALUE_NAME, UNINSTALL_KEY};
use std::path::Path;

pub const SCOPE_FILE: &str = "UDM.install-scope";

/// Match the executable directory, never a global machine marker belonging
/// to another copy. Portable always wins over an installed copy elsewhere.
pub fn recorded_scope(portable: bool, exe_dir: Option<&Path>) -> InstallScope {
    if portable {
        return InstallScope::Portable;
    }
    let Some(dir) = exe_dir else {
        return InstallScope::User;
    };
    if let Ok(record) = std::fs::read_to_string(dir.join(SCOPE_FILE)) {
        match record.trim() {
            "machine" => return InstallScope::Machine,
            "user" => return InstallScope::User,
            _ => {}
        }
    }
    // Upgrade compatibility with shipped 0.6.0, whose durable record was
    // the ARP key only. Both location and scope must describe THIS copy.
    if matches_install(dir, Hive::LocalMachine, "machine") {
        InstallScope::Machine
    } else {
        InstallScope::User
    }
}

pub fn discover(paths: &usagi::Paths) -> InstallScope {
    recorded_scope(paths.portable, paths.exe_dir.as_deref())
}

pub fn matches_install(dir: &Path, hive: Hive, scope: &str) -> bool {
    #[cfg(windows)]
    for view in crate::reg::platform::VIEW_FLAGS {
        let read = |name| {
            crate::reg::platform::read_named_value(UNINSTALL_KEY, name, view, hive)
                .ok()
                .flatten()
        };
        if read(SCOPE_VALUE_NAME).as_deref() == Some(scope) {
            if let Some(location) = read("InstallLocation") {
                if same_directory(dir, Path::new(&location)) {
                    return true;
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (dir, hive, scope, SCOPE_VALUE_NAME, UNINSTALL_KEY);
    false
}

#[cfg(windows)]
fn same_directory(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorded_scope_is_per_copy_and_portable_takes_precedence() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(SCOPE_FILE), "machine\r\n").unwrap();
        assert_eq!(
            recorded_scope(false, Some(dir.path())),
            InstallScope::Machine
        );
        assert_eq!(
            recorded_scope(true, Some(dir.path())),
            InstallScope::Portable
        );
        std::fs::write(dir.path().join(SCOPE_FILE), "user\r\n").unwrap();
        assert_eq!(recorded_scope(false, Some(dir.path())), InstallScope::User);
        assert_eq!(recorded_scope(false, None), InstallScope::User);
    }
}
