//! Windows-only extras (feature `windows`).

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{SM_CXICON, SM_CXSMICON};

/// Why chrome was not applied. The window is already up. Callers log this
/// and continue. Nothing here aborts the process.
#[derive(Debug)]
#[must_use = "chrome errors are fail-open: log them, do not abort"]
pub enum ChromeError {
    /// No live HWND yet (not shown, or not a Win32 window).
    NoWindow,
    /// `DwmSetWindowAttribute` rejected the corner preference.
    Corner(i32),
    /// `DwmSetWindowAttribute` rejected the backdrop type.
    Backdrop(i32),
}

impl std::fmt::Display for ChromeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChromeError::NoWindow => write!(f, "no win32 window"),
            ChromeError::Corner(code) => write!(f, "dwm corner HRESULT {code}"),
            ChromeError::Backdrop(code) => write!(f, "dwm backdrop HRESULT {code}"),
        }
    }
}

/// Frameless-window chrome, and (when `icon_resource` is the id of an icon
/// embedded with a .rc file, usually 1) the title-bar/taskbar icons at the
/// sizes Windows wants at this DPI, so they are never scaled. Call after
/// `show()`, and again after showing it from the tray.
///
/// Fail-open: a missing HWND or a DWM rejection returns `Err` and logs.
/// The window stays up. The Slint shell owns the 14px curve. `DWMWCP_ROUND`
/// stays as the corner preference: DWM draws no rounding on a frameless
/// transparent window, and the preference keeps taskbar thumbnails sane.
/// The backdrop type is `DWMSBT_NONE`. Mica would paint the corner triangles
/// outside the Slint arc (the crescent defect).
pub fn apply_chrome(window: &slint::Window, icon_resource: Option<u16>) -> Result<(), ChromeError> {
    let Some(hwnd) = crate::window::win32_handle(window) else {
        return fail(ChromeError::NoWindow);
    };
    apply_window_chrome_with(hwnd, icon_resource)
}

/// Corner preference and backdrop on an HWND the caller already holds.
/// `0` is not a window: returns `Err` and does not call DWM.
pub fn apply_window_chrome(hwnd: isize) -> Result<(), ChromeError> {
    apply_window_chrome_with(hwnd, None)
}

/// `apply_window_chrome` plus the optional title-bar icon resource.
/// A missing icon is logged and skipped. A DWM rejection returns `Err`
/// after the attempt. The process is not aborted.
pub fn apply_window_chrome_with(hwnd: isize, icon_resource: Option<u16>) -> Result<(), ChromeError> {
    if hwnd == 0 {
        return fail(ChromeError::NoWindow);
    }
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, WM_SETICON,
    };
    // Compile-time only. A windows-sys bump that renumbers these attributes
    // fails the build here. These are not a runtime DWM failure path.
    const _: () = assert!(DWMWA_SYSTEMBACKDROP_TYPE == 38);
    const _: () = assert!(DWMWA_WINDOW_CORNER_PREFERENCE == 33);
    const DWMSBT_NONE: i32 = 1;

    let hwnd = hwnd as HWND;
    // SAFETY: `hwnd` is either the live window of this process or an explicit
    // probe value. Every pointer passed points at a local of the size given.
    // A rejected call returns HRESULT and does not unwind.
    unsafe {
        if let Some(id) = icon_resource {
            let dpi = GetDpiForWindow(hwnd);
            let module = GetModuleHandleW(std::ptr::null());
            for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let size = GetSystemMetricsForDpi(metric, dpi);
                let icon = LoadImageW(module, id as usize as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
                if icon.is_null() {
                    eprintln!("window chrome fail-open: icon {id} kind {kind} not loaded");
                } else {
                    SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
                }
            }
        }
        // DWM draws no rounding on this frameless transparent window.
        // Slint owns the curve. The preference is harmless and keeps
        // taskbar thumbnails sane.
        let round = DWMWCP_ROUND;
        let corner = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const _,
            std::mem::size_of_val(&round) as u32,
        );
        // No system backdrop. Mica paints the corner triangles outside
        // the Slint arc (the crescent defect). DWMSBT_NONE leaves those
        // triangles showing the desktop.
        let backdrop_value = DWMSBT_NONE;
        let backdrop = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &backdrop_value as *const _ as *const _,
            std::mem::size_of_val(&backdrop_value) as u32,
        );
        if corner != 0 {
            return fail(ChromeError::Corner(corner));
        }
        if backdrop != 0 {
            return fail(ChromeError::Backdrop(backdrop));
        }
    }
    Ok(())
}

fn fail(err: ChromeError) -> Result<(), ChromeError> {
    eprintln!("window chrome fail-open: {err}");
    Err(err)
}

/// The tray (small icon) size in px for the system DPI; pass it to
/// `TrayArt::pick`.
pub fn tray_icon_size() -> usize {
    // SAFETY: plain metric queries.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16) as usize
}

/// Makes Windows draw the tray / context menus dark or light to match the app,
/// as EasyKey does: two undocumented uxtheme exports (by ordinal), there since
/// Windows 10 1903. Call at start and whenever Theme.dark changes.
pub fn set_menu_theme(dark: bool) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    let name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
    // SAFETY: uxtheme stays loaded for the life of the process; the ordinals
    // have had these signatures since they were added and are checked first.
    unsafe {
        let uxtheme = LoadLibraryW(name.as_ptr());
        if uxtheme.is_null() {
            return;
        }
        let set = GetProcAddress(uxtheme, SET_PREFERRED_APP_MODE as *const u8);
        let flush = GetProcAddress(uxtheme, FLUSH_MENU_THEMES as *const u8);
        if let (Some(set), Some(flush)) = (set, flush) {
            let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            set(if dark { FORCE_DARK } else { FORCE_LIGHT });
            flush();
        }
    }
}

/// Whether Windows apps are set to dark (`AppsUseLightTheme` = 0). For an
/// optional "Follow Windows" choice; re-check on WM_SETTINGCHANGE
/// ("ImmersiveColorSet") or every few seconds in an existing timer.
pub fn windows_prefers_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut value: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: NUL-terminated strings and a u32 out buffer of `size` bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut _ as *mut _,
            &mut size,
        )
    };
    rc == 0 && value == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_hwnd_returns_err() {
        let err = apply_window_chrome(0).expect_err("hwnd 0 is not a window");
        assert!(matches!(err, ChromeError::NoWindow));
        // The process is still here. A DWM rejection is also Err, not a panic.
        let dwm = apply_window_chrome(1);
        assert!(dwm.is_err(), "bogus hwnd must fail open, got {dwm:?}");
        eprintln!("forced-error probe hwnd 0: {err}");
        eprintln!("forced-error probe hwnd 1: {dwm:?}");
    }
}
