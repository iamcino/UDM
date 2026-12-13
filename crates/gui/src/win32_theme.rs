//! Windows theme + native-handle helpers.
//!
//! W4 retired the DWM half of the old Unit 1 contract: corner shaping,
//! backdrop and shadow are the kit frame's job now (kit_frame.rs,
//! cino-ui bind_frame/apply_chrome, no DWM shadow per O-1). What stays:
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
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_DWORD,
    };

    const PERSONALIZE_KEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    const APPS_USE_LIGHT_THEME: &str = "AppsUseLightTheme";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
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
/// Whether the native window carries WS_VISIBLE. A kit-frame style
/// rewrite (SetWindowLongPtrW + SWP_FRAMECHANGED) racing winit show
/// can leave the HWND created but not visible while Slint believes
/// the window is shown (Jayce W4 CP1, bbb36ec).
pub fn is_window_visible(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        hwnd != 0
            && unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd as _)
            } != 0
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        true
    }
}

/// Whether the native window is minimized (iconic).
pub fn is_iconic(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        hwnd != 0
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(hwnd as _) } != 0
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// True when a window rect is the iconic sentinel (-32000,-32000)
/// Windows parks a minimized window at. Pure so the L4 shape is
/// unit-testable off Windows.
pub fn is_iconic_rect(left: i32, top: i32) -> bool {
    left <= -30000 && top <= -30000
}

/// Whether tray Show must restore placement rather than rely on
/// SW_RESTORE: after minimise-to-tray hides the HWND, IsIconic is
/// already false at show time, so SW_RESTORE and winit
/// set_minimized(false) are both no-ops and the window surfaces at
/// the iconic rect (Sona rig L4 FAIL 0/3 twice, 2026-12-13).
pub fn needs_placement_restore(iconic: bool, left: i32, top: i32) -> bool {
    iconic || is_iconic_rect(left, top)
}

/// Restore a tray-hidden HWND to its pre-minimize rect and show it.
/// GetWindowPlacement keeps rcNormalPosition across the minimize,
/// so SetWindowPlacement with SW_SHOWNORMAL returns the window
/// on-screen even when the HWND is no longer iconic (the L4 root
/// cause). A normal on-screen window is left untouched.
pub fn restore_window(hwnd: isize) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowPlacement, GetWindowRect, IsIconic, SetWindowPlacement, ShowWindow,
            SW_RESTORE, SW_SHOWNORMAL, WINDOWPLACEMENT,
        };
        if hwnd == 0 {
            return;
        }
        let mut rect = RECT::default();
        let have_rect = GetWindowRect(hwnd as _, &mut rect) != 0;
        let iconic = IsIconic(hwnd as _) != 0;
        if have_rect && !needs_placement_restore(iconic, rect.left, rect.top) {
            return;
        }
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd as _, &mut placement) != 0
            && !is_iconic_rect(placement.rcNormalPosition.left, placement.rcNormalPosition.top)
        {
            placement.showCmd = SW_SHOWNORMAL as u32;
            let _ = SetWindowPlacement(hwnd as _, &placement);
        } else {
            let _ = ShowWindow(hwnd as _, SW_RESTORE);
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

/// Whether the HWND currently sits at the iconic sentinel rect.
pub fn at_iconic_rect(hwnd: isize) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        if hwnd == 0 {
            return false;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd as _, &mut rect) != 0 && is_iconic_rect(rect.left, rect.top)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

#[cfg(test)]
mod l4_tests {
    use super::{is_iconic_rect, needs_placement_restore};

    #[test]
    fn l4_not_iconic_at_iconic_rect_needs_placement_restore() {
        // Sona L4 shape: IsIconic false after tray hide, rect
        // (-32000,-32000) 160x28 after Show.
        assert!(needs_placement_restore(false, -32000, -32000));
        assert!(needs_placement_restore(true, 100, 100));
        assert!(!needs_placement_restore(false, 100, 100));
        assert!(!is_iconic_rect(-100, 100));
    }
}

/// Force WS_VISIBLE on an existing HWND without activating it.
pub fn show_window_no_activate(hwnd: isize) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNA};
        if hwnd != 0 {
            let _ = ShowWindow(hwnd as _, SW_SHOWNA);
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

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
