//! Unit 2 (UI fix cluster): WindowChrome - the retained-style
//! window subclass contract (binding change D4, finding F-6.1).
//!
//! The window KEEPS its WS_OVERLAPPEDWINDOW style (that is what
//! "retained-style" means): Aero Snap, Win+arrows, the DWM shadow,
//! Alt+Space and native double-click maximize all keep working
//! because the OS still owns the frame semantics. The subclass only
//! reclaims the non-client area visually:
//!
//! - WM_NCCALCSIZE returns 0, so the client area covers the whole
//!   window; when maximized, the proposed rect is inset by the
//!   frame metrics so the window does not spill past the work area.
//! - WM_NCHITTEST carves the client area back into frame zones:
//!   8 px resize edges, 16 px resize corners, the caption strip as
//!   HTCAPTION, and the caption buttons as HTMINBUTTON /
//!   HTMAXBUTTON / HTCLOSE - HTMAXBUTTON is what restores the Snap
//!   Layouts flyout on hover. Rects the app registers as menu rects
//!   are excluded from HTCAPTION and answer HTCLIENT.
//! - WM_GETMINMAXINFO clamps the maximized size and the track size
//!   to the monitor work area, so a maximized window respects the
//!   taskbar on any monitor.
//! - WM_SYSCOMMAND is where the caption commands land: the OS turns
//!   clicks on the HT*BUTTON zones into SC_MINIMIZE / SC_MAXIMIZE /
//!   SC_RESTORE / SC_CLOSE. Min/max/restore pass through to the
//!   default subclass proc (the OS performs them); SC_CLOSE is
//!   routed to the app's close callback when one is registered, so
//!   Alt+F4, the system menu and the HTCLOSE zone all share the
//!   app's close path (close-to-tray semantics live with the caller,
//!   Unit 4 wires them to the tray settings).
//!
//! The contract is OPT-IN per window: a window that never calls
//! [`WindowChrome::install`] keeps plain behavior. Yeager's
//! fixed-size window can keep simple frameless - nothing here forces
//! the subclass on it (spec boundary).
//!
//! Geometry is physical pixels. The Slint side (the WindowChrome
//! component in frameless.slint) owns logical sizes; the adopter
//! converts with the window scale factor when installing/updating.
//! All Win32 access is confined to the `imp` module; other platforms
//! get an inert stub so call sites stay platform-neutral.

/// A rectangle in physical client pixels, used for the menu-rect
/// exclusions from the caption drag zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromeRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ChromeRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// Static chrome layout for one window. Button rects are DERIVED
/// from these values plus the live client width (buttons hug the
/// right edge in the order close, maximize, minimize), so a resize
/// never needs a layout update - only a menu-rect change does.
#[derive(Clone, Debug)]
pub struct ChromeConfig {
    /// Caption strip height (physical px). Points above this are
    /// frame; below it is client, except inside button rects.
    pub strip_height: i32,
    /// Caption button width (physical px); height is the strip.
    pub button_width: i32,
    /// Whether the maximize slot exists. Optional per spec: dialogs
    /// and fixed windows set this false and the slot disappears from
    /// both the hit-test map and the derived rects.
    pub has_maximize: bool,
    /// Whether the window resizes by its edges. A fixed-size window
    /// that still wants the caption contract sets this false and the
    /// hit test answers no resize zones.
    pub resizable: bool,
    /// Rects excluded from HTCAPTION (menus living in the strip).
    pub menu_rects: Vec<ChromeRect>,
}

impl Default for ChromeConfig {
    fn default() -> Self {
        Self {
            strip_height: 44,
            button_width: 46,
            has_maximize: true,
            resizable: true,
            menu_rects: Vec::new(),
        }
    }
}

/// The installed chrome for one window. Dropping it does NOT
/// uninstall the subclass (the subclass lives with the HWND); call
/// [`WindowChrome::uninstall`] when tearing a window down early.
/// Holding it is how the caller updates the layout.
pub struct WindowChrome {
    hwnd: isize,
    state: std::sync::Arc<std::sync::Mutex<ChromeState>>,
}

struct ChromeState {
    config: ChromeConfig,
    on_close: Option<Box<dyn Fn() + Send + 'static>>,
}

impl WindowChrome {
    /// Install the subclass on `hwnd` (native handle as an integer).
    /// Returns None off Windows or when the subclass call fails.
    /// `on_close`, when given, receives SC_CLOSE instead of the
    /// default destroy path.
    pub fn install(
        hwnd: isize,
        config: ChromeConfig,
        on_close: Option<Box<dyn Fn() + Send + 'static>>,
    ) -> Option<Self> {
        let state = std::sync::Arc::new(std::sync::Mutex::new(ChromeState { config, on_close }));
        if imp::install(hwnd, state.clone()) {
            Some(Self { hwnd, state })
        } else {
            None
        }
    }

    /// Replace the layout (e.g. menu rects changed, maximize slot
    /// toggled). Button rects re-derive from the live width.
    pub fn update_layout(&self, config: ChromeConfig) {
        if let Ok(mut state) = self.state.lock() {
            state.config = config;
        }
    }

    /// Remove the subclass. The window keeps its style and default
    /// frame behavior afterwards.
    pub fn uninstall(&self) {
        imp::uninstall(self.hwnd);
    }

    /// The native handle this chrome was installed on.
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }
}

/// Hit-test zones the subclass can answer, in client physical px.
/// Exposed (and unit-tested below) so the A6 evidence has a pure
/// function to point at: the wndproc is a thin translation over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitZone {
    Client,
    Caption,
    MinButton,
    MaxButton,
    CloseButton,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// The pure hit-test map (F-6.1): corners first (16 px), then edges
/// (8 px), then caption buttons, then menu exclusions, then the
/// caption strip. A maximized window has no resize zones; a
/// non-resizable window has none either.
/// The hit-test map with only the width known (bottom zones are
/// undecidable and answer as their top/client counterparts). The
/// wndproc uses [`hit_test_with_height`]; this wrapper is for
/// callers that genuinely lack the height.
pub fn hit_test(config: &ChromeConfig, client_width: i32, x: i32, y: i32, maximized: bool) -> HitZone {
    hit_test_with_height(config, client_width, 0, x, y, maximized, false)
}

/// Full hit-test with the client height known. `has_height` guards
/// the bottom zones for callers that only know the width.
pub fn hit_test_with_height(
    config: &ChromeConfig,
    client_width: i32,
    client_height: i32,
    x: i32,
    y: i32,
    maximized: bool,
    has_height: bool,
) -> HitZone {
    const EDGE: i32 = 8;
    const CORNER: i32 = 16;
    if config.resizable && !maximized {
        let near_left = x < CORNER;
        let near_right = x >= client_width - CORNER;
        let near_top = y < CORNER;
        let near_bottom = has_height && y >= client_height - CORNER;
        if near_top && near_left {
            return HitZone::TopLeft;
        }
        if near_top && near_right {
            return HitZone::TopRight;
        }
        if near_bottom && near_left {
            return HitZone::BottomLeft;
        }
        if near_bottom && near_right {
            return HitZone::BottomRight;
        }
        if y < EDGE {
            return HitZone::Top;
        }
        if x < EDGE {
            return HitZone::Left;
        }
        if x >= client_width - EDGE {
            return HitZone::Right;
        }
        if has_height && y >= client_height - EDGE {
            return HitZone::Bottom;
        }
    }
    if y < config.strip_height {
        // Caption buttons hug the right edge: close, maximize, min.
        let bw = config.button_width;
        if x >= client_width - bw {
            return HitZone::CloseButton;
        }
        if config.has_maximize && x >= client_width - 2 * bw {
            return HitZone::MaxButton;
        }
        let min_left = client_width - if config.has_maximize { 3 } else { 2 } * bw;
        if x >= min_left {
            return HitZone::MinButton;
        }
        // Menu rects are excluded from the drag zone.
        if config.menu_rects.iter().any(|r| r.contains(x, y)) {
            return HitZone::Client;
        }
        return HitZone::Caption;
    }
    HitZone::Client
}

#[cfg(windows)]
mod imp {
    use super::{hit_test_with_height, ChromeState, HitZone};
    use std::sync::{Arc, Mutex};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetSystemMetrics, IsZoomed, MINMAXINFO, NCCALCSIZE_PARAMS,
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME,
    };

    const SUBCLASS_ID: usize = 0x5544_4D43; // "UDMC"

    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_GETMINMAXINFO: u32 = 0x0024;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const WM_NCDESTROY: u32 = 0x0082;

    const SC_CLOSE: usize = 0xF060;
    const SC_MAXIMIZE: usize = 0xF030;
    const SC_MINIMIZE: usize = 0xF020;
    const SC_RESTORE: usize = 0xF120;

    const HTCLIENT: LRESULT = 1;
    const HTCAPTION: LRESULT = 2;
    const HTMINBUTTON: LRESULT = 8;
    const HTMAXBUTTON: LRESULT = 9;
    const HTCLOSE: LRESULT = 20;
    const HTLEFT: LRESULT = 10;
    const HTRIGHT: LRESULT = 11;
    const HTTOP: LRESULT = 12;
    const HTTOPLEFT: LRESULT = 13;
    const HTTOPRIGHT: LRESULT = 14;
    const HTBOTTOM: LRESULT = 15;
    const HTBOTTOMLEFT: LRESULT = 16;
    const HTBOTTOMRIGHT: LRESULT = 17;

    pub fn install(hwnd: isize, state: Arc<Mutex<ChromeState>>) -> bool {
        if hwnd == 0 {
            return false;
        }
        let raw = Arc::into_raw(state) as usize;
        let ok = unsafe {
            SetWindowSubclass(hwnd as HWND, Some(chrome_proc), SUBCLASS_ID, raw)
        };
        if ok == 0 {
            // Reclaim the Arc if the subclass refused.
            unsafe { drop(Arc::from_raw(raw as *const Mutex<ChromeState>)) };
            return false;
        }
        true
    }

    pub fn uninstall(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            RemoveWindowSubclass(hwnd as HWND, Some(chrome_proc), SUBCLASS_ID);
        }
    }

    fn state_from(data: usize) -> Option<Arc<Mutex<ChromeState>>> {
        if data == 0 {
            return None;
        }
        let arc = unsafe { Arc::from_raw(data as *const Mutex<ChromeState>) };
        let clone = arc.clone();
        std::mem::forget(arc);
        Some(clone)
    }

    unsafe extern "system" fn chrome_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        ref_data: usize,
    ) -> LRESULT {
        match msg {
            WM_NCCALCSIZE => {
                if wparam != 0 {
                    // The whole window is the client area. When
                    // maximized, inset by the frame metrics so the
                    // visible surface stays inside the work area.
                    if IsZoomed(hwnd) != 0 {
                        let params = lparam as *mut NCCALCSIZE_PARAMS;
                        let rect = &mut (*params).rgrc[0];
                        let frame_x = GetSystemMetrics(SM_CXSIZEFRAME)
                            + GetSystemMetrics(SM_CXPADDEDBORDER);
                        let frame_y = GetSystemMetrics(SM_CYSIZEFRAME)
                            + GetSystemMetrics(SM_CXPADDEDBORDER);
                        rect.left += frame_x;
                        rect.top += frame_y;
                        rect.right -= frame_x;
                        rect.bottom -= frame_y;
                    }
                }
                0
            }
            WM_NCHITTEST => {
                let Some(state) = state_from(ref_data) else {
                    return DefSubclassProc(hwnd, msg, wparam, lparam);
                };
                let mut point = POINT {
                    x: (lparam & 0xFFFF) as i16 as i32,
                    y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut point);
                let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetClientRect(hwnd, &mut client);
                let maximized = IsZoomed(hwnd) != 0;
                let zone = {
                    let Ok(state) = state.lock() else {
                        return DefSubclassProc(hwnd, msg, wparam, lparam);
                    };
                    hit_test_with_height(
                        &state.config,
                        client.right - client.left,
                        client.bottom - client.top,
                        point.x,
                        point.y,
                        maximized,
                        true,
                    )
                };
                match zone {
                    HitZone::Client => HTCLIENT,
                    HitZone::Caption => HTCAPTION,
                    HitZone::MinButton => HTMINBUTTON,
                    HitZone::MaxButton => HTMAXBUTTON,
                    HitZone::CloseButton => HTCLOSE,
                    HitZone::Left => HTLEFT,
                    HitZone::Right => HTRIGHT,
                    HitZone::Top => HTTOP,
                    HitZone::Bottom => HTBOTTOM,
                    HitZone::TopLeft => HTTOPLEFT,
                    HitZone::TopRight => HTTOPRIGHT,
                    HitZone::BottomLeft => HTBOTTOMLEFT,
                    HitZone::BottomRight => HTBOTTOMRIGHT,
                }
            }
            WM_GETMINMAXINFO => {
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if monitor != 0 {
                    let mut info = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                        dwFlags: 0,
                    };
                    if GetMonitorInfoW(monitor, &mut info) != 0 {
                        let mmi = lparam as *mut MINMAXINFO;
                        (*mmi).ptMaxPosition.x = info.rcWork.left - info.rcMonitor.left;
                        (*mmi).ptMaxPosition.y = info.rcWork.top - info.rcMonitor.top;
                        (*mmi).ptMaxSize.x = info.rcWork.right - info.rcWork.left;
                        (*mmi).ptMaxSize.y = info.rcWork.bottom - info.rcWork.top;
                        (*mmi).ptMaxTrackSize.x = (*mmi).ptMaxSize.x;
                        (*mmi).ptMaxTrackSize.y = (*mmi).ptMaxSize.y;
                    }
                }
                0
            }
            WM_SYSCOMMAND => {
                let command = wparam & 0xFFF0;
                match command {
                    SC_CLOSE => {
                        // Route to the app's close path when one is
                        // registered; the app owns close semantics
                        // (close-to-tray is Unit 4's wiring).
                        if let Some(state) = state_from(ref_data) {
                            if let Ok(state) = state.lock() {
                                if let Some(on_close) = &state.on_close {
                                    on_close();
                                    return 0;
                                }
                            }
                        }
                        DefSubclassProc(hwnd, msg, wparam, lparam)
                    }
                    SC_MINIMIZE | SC_MAXIMIZE | SC_RESTORE => {
                        // The OS performs these; the retained style
                        // keeps native behavior (Snap, animations).
                        DefSubclassProc(hwnd, msg, wparam, lparam)
                    }
                    _ => DefSubclassProc(hwnd, msg, wparam, lparam),
                }
            }
            WM_NCDESTROY => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                RemoveWindowSubclass(hwnd, Some(chrome_proc), SUBCLASS_ID);
                if ref_data != 0 {
                    drop(Arc::from_raw(ref_data as *const Mutex<ChromeState>));
                }
                result
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }

}

#[cfg(not(windows))]
mod imp {
    use super::ChromeState;
    use std::sync::{Arc, Mutex};

    pub fn install(_hwnd: isize, _state: Arc<Mutex<ChromeState>>) -> bool {
        false
    }

    pub fn uninstall(_hwnd: isize) {}
}

#[cfg(test)]
mod tests {
    use super::{hit_test_with_height, ChromeConfig, ChromeRect, HitZone};

    fn config() -> ChromeConfig {
        ChromeConfig {
            strip_height: 44,
            button_width: 46,
            has_maximize: true,
            resizable: true,
            menu_rects: vec![ChromeRect::new(80, 0, 200, 44)],
        }
    }

    #[test]
    fn corners_and_edges_win_over_the_strip() {
        let c = config();
        assert_eq!(hit_test_with_height(&c, 900, 600, 2, 2, false, true), HitZone::TopLeft);
        assert_eq!(hit_test_with_height(&c, 900, 600, 897, 3, false, true), HitZone::TopRight);
        assert_eq!(hit_test_with_height(&c, 900, 600, 4, 300, false, true), HitZone::Left);
        assert_eq!(hit_test_with_height(&c, 900, 600, 450, 597, false, true), HitZone::Bottom);
    }

    #[test]
    fn buttons_hug_the_right_edge_in_order() {
        let c = config();
        // Close is the rightmost slot, then maximize, then minimize.
        assert_eq!(hit_test_with_height(&c, 900, 600, 880, 20, false, true), HitZone::CloseButton);
        assert_eq!(hit_test_with_height(&c, 900, 600, 830, 20, false, true), HitZone::MaxButton);
        assert_eq!(hit_test_with_height(&c, 900, 600, 780, 20, false, true), HitZone::MinButton);
    }

    #[test]
    fn menu_rect_is_not_a_drag_zone() {
        let c = config();
        assert_eq!(hit_test_with_height(&c, 900, 600, 120, 20, false, true), HitZone::Client);
        assert_eq!(hit_test_with_height(&c, 900, 600, 300, 20, false, true), HitZone::Caption);
        assert_eq!(hit_test_with_height(&c, 900, 600, 300, 100, false, true), HitZone::Client);
    }

    #[test]
    fn maximized_and_fixed_windows_have_no_resize_zones() {
        let c = config();
        assert_eq!(hit_test_with_height(&c, 900, 600, 2, 2, true, true), HitZone::Caption);
        let mut fixed = config();
        fixed.resizable = false;
        assert_eq!(hit_test_with_height(&fixed, 900, 600, 2, 2, false, true), HitZone::Caption);
    }

    #[test]
    fn strip_height_boundary_is_caption_above_client_below() {
        let c = config();
        // y = strip_height - 1 is the last caption row and
        // y = strip_height the first client row: the boundary is
        // the y < strip_height comparison in hit_test_with_height.
        assert_eq!(hit_test_with_height(&c, 900, 600, 300, 43, false, true), HitZone::Caption);
        assert_eq!(hit_test_with_height(&c, 900, 600, 300, 44, false, true), HitZone::Client);
    }

    #[test]
    fn no_maximize_slot_shifts_minimize_left() {
        let mut c = config();
        c.has_maximize = false;
        // With no maximize slot, the second slot from the right is min.
        assert_eq!(hit_test_with_height(&c, 900, 600, 830, 20, false, true), HitZone::MinButton);
        assert_eq!(hit_test_with_height(&c, 900, 600, 880, 20, false, true), HitZone::CloseButton);
    }
}
