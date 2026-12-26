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
#[allow(dead_code)]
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
#[allow(dead_code)]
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

/// Style bits a fixed-size dialog must not carry: WS_THICKFRAME
/// (resize borders) and WS_MAXIMIZEBOX (maximize affordance, sysmenu
/// Maximize, Win+Up). Pure so the mask is unit-testable off Windows.
pub fn fixed_dialog_style(style: isize) -> isize {
    const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    const WS_THICKFRAME: isize = 0x0004_0000;
    style & !(WS_MAXIMIZEBOX | WS_THICKFRAME)
}

/// Strip WS_THICKFRAME/WS_MAXIMIZEBOX from a fixed dialog HWND.
/// Kit bind_frame install ORs WS_OVERLAPPEDWINDOW into every caption
/// window regardless of its resizable/maximize flags, so this runs
/// after install (polled by the fixed-dialog chrome wiring until the
/// bits are gone, then it is a no-op read). Returns true when the
/// style is already fixed or was rewritten. SWP_FRAMECHANGED makes
/// the new style take effect (win32_slint_surface_craft WS-01).
pub fn enforce_fixed_dialog_style(hwnd: isize) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        };
        if hwnd == 0 {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd as _, GWL_STYLE);
        let fixed = fixed_dialog_style(style);
        if fixed == style {
            return true;
        }
        SetWindowLongPtrW(hwnd as _, GWL_STYLE, fixed);
        SetWindowPos(
            hwnd as _,
            0,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        ) != 0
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
#[allow(dead_code)]
pub fn needs_placement_restore(iconic: bool, left: i32, top: i32) -> bool {
    iconic || is_iconic_rect(left, top)
}

/// Snapshot the normal (pre-minimize) rect while it is still true:
/// rcNormalPosition from placement, else the current rect when the
/// window is visible, on-screen and not maximized. Call BEFORE any
/// hide: showing a hidden-while-iconic window clobbers
/// rcNormalPosition to the sentinel, after which the true rect is
/// unrecoverable from placement (Sona L4 r2, 2026-12-13).
pub fn snapshot_normal_rect(hwnd: isize) -> Option<WindowRect> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowPlacement, WINDOWPLACEMENT,
        };
        if hwnd == 0 {
            return None;
        }
        let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd as _, &mut placement) != 0 {
            let r = placement.rcNormalPosition;
            let rect = WindowRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            };
            if rect.is_valid_normal() {
                return Some(rect);
            }
        }
        current_normal_rect(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

/// The current rect when it is a trustworthy normal position:
/// visible, not iconic, not maximized, not at the sentinel. Used to
/// refresh the stored snapshot on poll ticks.
pub fn current_normal_rect(hwnd: isize) -> Option<WindowRect> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
        };
        if hwnd == 0
            || IsWindowVisible(hwnd as _) == 0
            || IsIconic(hwnd as _) != 0
            || IsZoomed(hwnd as _) != 0
        {
            return None;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd as _, &mut rect) == 0 {
            return None;
        }
        let rect = WindowRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        rect.is_valid_normal().then_some(rect)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

/// Restore a tray-hidden HWND to `stored` (the pre-hide snapshot) and
/// show it, via SetWindowPos + SWP_SHOWWINDOW. MUST run before any
/// Slint/winit show: SW_SHOW on a hidden-while-iconic window surfaces
/// it at (-32000,-32000) non-iconic and clobbers rcNormalPosition,
/// which made every later placement restore a no-op (Sona L4 FAIL
/// 0/3 on two heads; rescue fired ~150 ms for 6 s, zero movement).
/// P2: the tray-restore discriminator line is WARN only when the
/// restore failed (SetWindowPos error, or the window is still
/// parked at the iconic sentinel rect afterwards).
pub fn restore_log_is_warn(set_window_pos_ok: bool, after_iconic: bool) -> bool {
    !set_window_pos_ok || after_iconic
}

/// A window already visible on-screen is left untouched. Logs the
/// discriminator line (stored / rcNormal / target / API result /
/// rect after) once per call so a rig rerun proves which branch ran.
pub fn restore_window_to(hwnd: isize, stored: Option<WindowRect>) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, RECT};
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowPlacement, GetWindowRect, IsIconic, IsWindowVisible, SetWindowPlacement,
            SetWindowPos, HWND_TOP, SWP_SHOWWINDOW, SW_SHOWNORMAL, WINDOWPLACEMENT,
        };
        if hwnd == 0 {
            return;
        }
        let mut rect: RECT = std::mem::zeroed();
        let have_rect = GetWindowRect(hwnd as _, &mut rect) != 0;
        let iconic = IsIconic(hwnd as _) != 0;
        let visible = IsWindowVisible(hwnd as _) != 0;
        if visible && !iconic && have_rect && !is_iconic_rect(rect.left, rect.top) {
            return;
        }
        let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        let rc_normal = if GetWindowPlacement(hwnd as _, &mut placement) != 0 {
            let r = placement.rcNormalPosition;
            Some(WindowRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            })
        } else {
            None
        };
        let mut work = WindowRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let monitor = MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTOPRIMARY);
        if monitor != 0 {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                work = WindowRect {
                    left: info.rcWork.left,
                    top: info.rcWork.top,
                    right: info.rcWork.right,
                    bottom: info.rcWork.bottom,
                };
            }
        }
        let target = choose_restore_rect(stored, rc_normal, work);
        let ok = SetWindowPos(
            hwnd as _,
            HWND_TOP,
            target.left,
            target.top,
            target.width(),
            target.height(),
            SWP_SHOWWINDOW,
        );
        let err = if ok == 0 { GetLastError() } else { 0 };
        let mut after: RECT = std::mem::zeroed();
        let have_after = GetWindowRect(hwnd as _, &mut after) != 0;
        // P2: WARN only when the restore actually failed; a
        // successful restore is the normal tray-show path and
        // logs at info (rig discriminator line kept).
        let after_iconic = have_after && is_iconic_rect(after.left, after.top);
        if restore_log_is_warn(ok != 0, after_iconic) {
            tracing::warn!(
                hwnd,
                ?stored,
                ?rc_normal,
                ?target,
                set_window_pos_ok = ok != 0,
                err,
                after_left = if have_after { after.left } else { i32::MIN },
                after_top = if have_after { after.top } else { i32::MIN },
                "tray restore SetWindowPos before show (L4)"
            );
        } else {
            tracing::info!(
                hwnd,
                ?stored,
                ?rc_normal,
                ?target,
                set_window_pos_ok = ok != 0,
                err,
                after_left = if have_after { after.left } else { i32::MIN },
                after_top = if have_after { after.top } else { i32::MIN },
                "tray restore SetWindowPos before show (L4)"
            );
        }
        if ok == 0 {
            // Placement fallback with rcNormalPosition overwritten
            // from the chosen target (never the clobbered sentinel).
            placement.rcNormalPosition = RECT {
                left: target.left,
                top: target.top,
                right: target.right,
                bottom: target.bottom,
            };
            placement.showCmd = SW_SHOWNORMAL as u32;
            let placed = SetWindowPlacement(hwnd as _, &placement);
            tracing::warn!(
                hwnd,
                placed_ok = placed != 0,
                "tray restore SetWindowPlacement fallback (L4)"
            );
        }
    }
    #[cfg(not(windows))]
    let _ = (hwnd, stored);
}

/// Put a window that was just made where the one before it was: `stored` is its
/// place when not maximized.
pub fn place_window(hwnd: isize, stored: Option<WindowRect>, maximized: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowPlacement, SetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
            WINDOWPLACEMENT,
        };
        let Some(to) = stored else { return };
        let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if hwnd == 0 || GetWindowPlacement(hwnd as _, &mut placement) == 0 {
            return;
        }
        placement.rcNormalPosition = RECT {
            left: to.left,
            top: to.top,
            right: to.right,
            bottom: to.bottom,
        };
        let show = if maximized { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL };
        placement.showCmd = show as u32;
        SetWindowPlacement(hwnd as _, &placement);
    }
    #[cfg(not(windows))]
    let _ = (hwnd, stored, maximized);
}

/// Restore without a stored snapshot (rcNormal / centered fallback).
#[allow(dead_code)]
pub fn restore_window(hwnd: isize) {
    restore_window_to(hwnd, None);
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
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(hwnd as _, &mut rect) != 0 && is_iconic_rect(rect.left, rect.top)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// A window rect in physical pixels (left, top, right, bottom).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub const MIN_NORMAL_WIDTH: i32 = 320;
pub const MIN_NORMAL_HEIGHT: i32 = 200;

impl WindowRect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    /// A rect that can be a real normal position: at least the minimum
    /// non-minimized window dimensions and not the iconic sentinel.
    pub fn is_valid_normal(&self) -> bool {
        self.width() >= MIN_NORMAL_WIDTH
            && self.height() >= MIN_NORMAL_HEIGHT
            && !is_iconic_rect(self.left, self.top)
    }
}

/// Pick the rect a tray Show restores to. The stored snapshot (taken
/// before the hide destroyed placement state) wins; then a still
/// valid rcNormalPosition; otherwise a centered default-size rect in
/// the work area. Pure so the L4 shape is unit-testable off Windows.
pub fn choose_restore_rect(
    stored: Option<WindowRect>,
    rc_normal: Option<WindowRect>,
    work_area: WindowRect,
) -> WindowRect {
    if let Some(r) = stored.filter(|r| r.is_valid_normal()) {
        return r;
    }
    if let Some(r) = rc_normal.filter(|r| r.is_valid_normal()) {
        return r;
    }
    centered_default(work_area)
}

fn centered_default(work_area: WindowRect) -> WindowRect {
    let w = 960.min(work_area.width().max(0));
    let h = 640.min(work_area.height().max(0));
    let left = work_area.left + (work_area.width() - w) / 2;
    let top = work_area.top + (work_area.height() - h) / 2;
    WindowRect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

#[cfg(test)]
mod l4_tests {
    use super::{
        choose_restore_rect, fixed_dialog_style, is_iconic_rect, needs_placement_restore,
        restore_log_is_warn, WindowRect,
    };

    const WORK: WindowRect = WindowRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    const SENTINEL: WindowRect = WindowRect {
        left: -32000,
        top: -32000,
        right: -31840,
        bottom: -31972,
    };
    const NORMAL: WindowRect = WindowRect {
        left: 100,
        top: 80,
        right: 1200,
        bottom: 780,
    };

    #[test]
    fn fixed_dialog_style_strips_resize_and_maximize_only() {
        // WS_OVERLAPPEDWINDOW = WS_CAPTION | WS_SYSMENU | WS_THICKFRAME
        // | WS_MINIMIZEBOX | WS_MAXIMIZEBOX.
        let overlapped: isize = 0x00C0_0000 | 0x0008_0000 | 0x0004_0000 | 0x0002_0000 | 0x0001_0000;
        let fixed = fixed_dialog_style(overlapped);
        assert_eq!(fixed & 0x0004_0000, 0, "WS_THICKFRAME must be stripped");
        assert_eq!(fixed & 0x0001_0000, 0, "WS_MAXIMIZEBOX must be stripped");
        assert_eq!(fixed & 0x00C0_0000, 0x00C0_0000, "WS_CAPTION stays");
        assert_eq!(fixed & 0x0008_0000, 0x0008_0000, "WS_SYSMENU stays");
        assert_eq!(fixed & 0x0002_0000, 0x0002_0000, "WS_MINIMIZEBOX stays");
        assert_eq!(fixed_dialog_style(fixed), fixed, "idempotent");
    }

    #[test]
    fn l4_stored_snapshot_wins_over_clobbered_rc_normal() {
        // Sona r2 shape: rcNormalPosition clobbered to the sentinel
        // by showing first; the pre-hide snapshot is the only truth.
        assert_eq!(
            choose_restore_rect(Some(NORMAL), Some(SENTINEL), WORK),
            NORMAL
        );
    }

    #[test]
    fn l4_valid_rc_normal_used_without_snapshot() {
        assert_eq!(choose_restore_rect(None, Some(NORMAL), WORK), NORMAL);
        assert_eq!(
            choose_restore_rect(Some(SENTINEL), Some(NORMAL), WORK),
            NORMAL
        );
    }

    #[test]
    fn l4_both_invalid_falls_back_to_centered_work_area() {
        let r = choose_restore_rect(None, Some(SENTINEL), WORK);
        assert!(r.is_valid_normal());
        assert_eq!(
            r,
            WindowRect {
                left: 480,
                top: 200,
                right: 1440,
                bottom: 840
            }
        );
        assert_eq!(choose_restore_rect(None, None, WORK), r);
    }

    #[test]
    fn l4_not_iconic_at_iconic_rect_needs_placement_restore() {
        // Sona L4 shape: IsIconic false after tray hide, rect
        // (-32000,-32000) 160x28 after Show.
        assert!(needs_placement_restore(false, -32000, -32000));
        assert!(needs_placement_restore(true, 100, 100));
        assert!(!needs_placement_restore(false, 100, 100));
        assert!(!is_iconic_rect(-100, 100));
    }

    #[test]
    fn p2_restore_warn_only_on_failure() {
        assert!(!restore_log_is_warn(true, false));
        assert!(restore_log_is_warn(false, false));
        assert!(restore_log_is_warn(true, true));
        assert!(restore_log_is_warn(false, true));
    }

    #[test]
    fn shrunk_or_minimized_size_rect_rejected_by_restore() {
        // Minimized/footer-strip rect (160x28) even at non-sentinel coords
        // must never be accepted as a normal restore target.
        let shrunk = WindowRect {
            left: 100,
            top: 80,
            right: 260,
            bottom: 108,
        };
        assert!(!shrunk.is_valid_normal());
        assert_eq!(choose_restore_rect(Some(shrunk), Some(NORMAL), WORK), NORMAL);
        assert_eq!(
            choose_restore_rect(Some(shrunk), Some(SENTINEL), WORK),
            choose_restore_rect(None, None, WORK)
        );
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
#[allow(dead_code)]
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
