#[cfg(not(windows))]
pub fn file(_: &std::path::Path) -> Result<(), String> {
    Err("Windows Recycle Bin unavailable".into())
}

#[cfg(windows)]
pub fn file(path: &std::path::Path) -> Result<(), String> {
    use windows::{
        core::HSTRING,
        Win32::{
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{
                FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
                FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOERRORUI,
            },
        },
    };
    if !path.is_absolute()
        || !path
            .symlink_metadata()
            .map_err(|e| e.to_string())?
            .is_file()
    {
        return Err("Expected an absolute path to a regular file".into());
    }
    let name = HSTRING::from(path.as_os_str());
    // Balance even S_FALSE. Drop both shell interfaces before leaving the STA.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = (|| -> windows::core::Result<bool> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(
                FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOERRORUI | FOFX_EARLYFAILURE,
            )?;
            let item: IShellItem = SHCreateItemFromParsingName(&name, None)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            Ok(op.GetAnyOperationsAborted()?.as_bool())
        })();
        CoUninitialize();
        if result.map_err(|e| e.to_string())? || path.try_exists().map_err(|e| e.to_string())? {
            return Err("File was skipped or recycling was cancelled".into());
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn rejects_missing_files_and_directories() {
    let dir = std::env::temp_dir();
    assert!(file(dir.as_path()).is_err());
    assert!(file(
        &dir.as_path()
            .join(format!("udm-missing-{}", std::process::id()))
    )
    .is_err());
    assert!(dir.as_path().is_dir());
}

#[cfg(windows)]
pub fn confirm(owner: isize, path: &str, vi: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO,
    };
    let question = if vi {
        "Chuyển tệp này vào Thùng rác?"
    } else {
        "Move this file to the Recycle Bin?"
    };
    let message: Vec<u16> = format!("{question}\n\n{path}\0").encode_utf16().collect();
    let title: Vec<u16> = "UDM\0".encode_utf16().collect();
    unsafe {
        MessageBoxW(
            owner,
            message.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "moves one disposable test file into the desktop Recycle Bin"]
fn recycle_disposable_file() {
    let path = std::env::temp_dir().join(format!(
        "udm-recycle-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    drop(std::fs::File::create_new(&path).unwrap());
    file(&path).unwrap();
    assert!(!path.try_exists().unwrap());
}
