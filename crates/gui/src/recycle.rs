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
    assert!(file(&dir.as_path().join(format!("udm-missing-{}", std::process::id()))).is_err());
    assert!(dir.as_path().is_dir());
}
