//! Windows-only extras (feature `windows`).

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{SM_CXICON, SM_CXSMICON};

/// Frameless-window chrome, and (when `icon_resource` is the id of an icon
/// embedded with a .rc file, usually 1) the title-bar/taskbar icons at the
/// sizes Windows wants at this DPI, so they are never scaled. Call after
/// `show()`, and again after showing it from the tray.
///
/// The Slint shell owns the 14px curve. `DWMWCP_ROUND` stays as the corner
/// preference: DWM draws no rounding on a frameless transparent window, and
/// the preference keeps taskbar thumbnails sane. The backdrop type is
/// `DWMSBT_NONE`. Mica would paint the corner triangles outside the Slint
/// arc (the crescent defect).
pub fn apply_chrome(window: &slint::Window, icon_resource: Option<u16>) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, WM_SETICON,
    };
    // Delta A-2. A windows-sys bump that renumbers these attributes fails here.
    const _: () = assert!(DWMWA_SYSTEMBACKDROP_TYPE == 38);
    const _: () = assert!(DWMWA_WINDOW_CORNER_PREFERENCE == 33);
    const DWMSBT_NONE: i32 = 1;

    let Some(hwnd) = crate::window::win32_handle(window) else { return };
    let hwnd = hwnd as HWND;
    // SAFETY: `hwnd` is the live window of this process; every pointer passed
    // points at a local of the size given.
    unsafe {
        if let Some(id) = icon_resource {
            let dpi = GetDpiForWindow(hwnd);
            let module = GetModuleHandleW(std::ptr::null());
            for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let size = GetSystemMetricsForDpi(metric, dpi);
                let icon = LoadImageW(module, id as usize as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
                if !icon.is_null() {
                    SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
                }
            }
        }
        // DWM draws no rounding on this frameless transparent window.
        // Slint owns the curve. The preference is harmless and keeps
        // taskbar thumbnails sane.
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const _,
            std::mem::size_of_val(&round) as u32,
        );
        // No system backdrop. Mica paints the corner triangles outside
        // the Slint arc (the crescent defect). DWMSBT_NONE leaves those
        // triangles showing the desktop.
        let backdrop = DWMSBT_NONE;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &backdrop as *const _ as *const _,
            std::mem::size_of_val(&backdrop) as u32,
        );
    }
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
