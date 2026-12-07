//! Unit 1 (UI fix cluster): Windows frameless + theme helpers.
//!
//! Two halves of the Unit 1 contract that live on the Rust side:
//!
//! - [`apply_frameless_surface_dwm`] - the DWM half of binding change
//!   D2: on a frameless surface's HWND, set the system backdrop type
//!   to DWMSBT_NONE and the corner preference to DWMWCP_DONOTROUND.
//!   DWMSBT_NONE alone does not govern corners (finding F-1.2), so
//!   both attributes are always set together. No SetWindowRgn: corner
//!   shaping is DWM + per-pixel alpha only (Unit 0 spike verdict).
//!
//! - [`apps_use_light_theme`] + [`install_theme_refresh`] - the
//!   win32_theme contract (D8): the OS app theme is read from the
//!   registry value `AppsUseLightTheme` under the Personalize key,
//!   and re-read on show/restore/focus-in plus the winit ThemeChanged
//!   event. There is deliberately NO RegNotifyChangeKeyValue thread
//!   (finding F-8.3 refuted it: event-driven re-reads cover the
//!   tray-hidden case at zero thread cost).
//!
//! All Win32 access is confined to the `imp` module; other platforms
//! get inert stubs so call sites stay platform-neutral.

/// Backdrop/corner treatment for one frameless surface window.
/// `hwnd` is the native window handle as an integer (HWND on
/// Windows). Safe to call on any platform; a no-op off Windows.
pub fn apply_frameless_surface_dwm(hwnd: isize) {
    imp::apply_frameless_surface_dwm(hwnd);
}

/// The OS app theme: `Some(true)` when Windows apps are in light
/// mode, `Some(false)` in dark mode, `None` when the value cannot be
/// read (non-Windows, or the registry value is absent/mistyped).
/// Callers treat `None` as "keep the current theme".
pub fn apps_use_light_theme() -> Option<bool> {
    imp::apps_use_light_theme()
}

/// The native handle (HWND on Windows) of a Slint window, or 0
/// when the winit window does not exist yet or is not Win32. The
/// handle exists once the window has been shown.
pub fn hwnd_of(window: &slint::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::WinitWindowAccessor;
    let mut hwnd = 0isize;
    let _ = window.with_winit_window(|w| {
        if let Ok(handle) = w.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                hwnd = win32.hwnd.get();
            }
        }
    });
    hwnd
}

/// Apply the frameless DWM treatment (Unit 1) to a Slint window.
/// Call after `show()`, when the native handle exists.
pub fn apply_to_window(window: &slint::Window) {
    apply_frameless_surface_dwm(hwnd_of(window));
}

/// Re-read the OS theme and report it through `on_change` whenever
/// the window is shown, restored, gains focus, or the OS broadcasts a
/// theme change (winit `WindowEvent::ThemeChanged`). The callback
/// receives `true` for dark mode. This is the ThemeChanged hook of
/// the win32_theme contract; Unit 5 (settings) consumes the signal
/// shape `Fn(bool)` - dark as a plain bool, no enum - and Mel's unit
/// depends on that shape staying stable.
pub fn install_theme_refresh(
    window: &slint::Window,
    on_change: impl Fn(bool) + 'static,
) {
    use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
    window.on_winit_window_event(move |_, event| {
        use winit::event::WindowEvent;
        let reread = matches!(
            event,
            WindowEvent::ThemeChanged(_)
                | WindowEvent::Focused(true)
                | WindowEvent::Occluded(false)
        );
        if reread {
            if let Some(light) = apps_use_light_theme() {
                on_change(!light);
            }
        }
        EventResult::Propagate
    });
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_DWORD,
    };

    // DWM attribute ids and values (dwmapi.h). windows-sys 0.52 does
    // not surface the two preference enums as typed constants for
    // these attributes, so the documented numeric values are used.
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMSBT_NONE: u32 = 1;
    const DWMWCP_DONOTROUND: u32 = 1;

    const PERSONALIZE_KEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    const APPS_USE_LIGHT_THEME: &str = "AppsUseLightTheme";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn apply_frameless_surface_dwm(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let hwnd: HWND = hwnd;
        unsafe {
            let backdrop = DWMSBT_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let corner = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn apps_use_light_theme() -> Option<bool> {
        unsafe {
            let mut key: HKEY = 0;
            let path = wide(PERSONALIZE_KEY);
            if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key)
                != ERROR_SUCCESS
            {
                return None;
            }
            let name = wide(APPS_USE_LIGHT_THEME);
            let mut value: u32 = 0;
            let mut value_type: u32 = 0;
            let mut size: u32 = std::mem::size_of::<u32>() as u32;
            let status = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                &mut value as *mut u32 as *mut u8,
                &mut size,
            );
            let _ = RegCloseKey(key);
            if status != ERROR_SUCCESS || value_type != REG_DWORD {
                return None;
            }
            Some(value != 0)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn apply_frameless_surface_dwm(_hwnd: isize) {}

    pub fn apps_use_light_theme() -> Option<bool> {
        None
    }
}

/// DPI scale of a window (1.0 at 96 DPI), for converting the chrome
/// strip metrics (defined at 96 DPI) to physical pixels. 1.0 off
/// Windows or when the query fails.
pub fn dpi_scale(hwnd: isize) -> f32 {
    #[cfg(windows)]
    {
        if hwnd != 0 {
            let dpi = unsafe {
                windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd as _)
            };
            if dpi > 0 {
                return dpi as f32 / 96.0;
            }
        }
        1.0
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        1.0
    }
}

/// Whether the window is currently maximized (IsZoomed). False off
/// Windows. Used to keep the Slint surface radius in sync with
/// OS-driven maximize changes (Win+Up, caption double-click, snap).
pub fn is_zoomed(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        hwnd != 0
            && unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::IsZoomed(hwnd as _)
            } != 0
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// Client-area width of a window in physical pixels (0 when the
/// handle is invalid or off Windows). Used to size the chrome
/// menu-exclusion rect, which ends at the client right edge.
pub fn client_width(hwnd: isize) -> i32 {
    #[cfg(windows)]
    {
        if hwnd != 0 {
            let mut rect = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let ok = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(
                    hwnd as _,
                    &mut rect,
                )
            };
            if ok != 0 {
                return rect.right - rect.left;
            }
        }
        0
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        0
    }
}
