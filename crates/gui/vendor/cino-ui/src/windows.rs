//! Windows-only extras (feature `windows`).
//!
//! Window corners are rounded by a round-rect window region
//! (`CreateRoundRectRgn` + `SetWindowRgn`), radius 8 DIP scaled by the window
//! DPI. DWM rounding is still requested at HWND creation, but the region is
//! what rounds the corners on hosts where DWM rounds nothing (no hardware
//! GPU: VMs, basic display adapters).

use std::cell::Cell;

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

/// Selects the winit backend with the Windows 11 round corner preference set
/// at HWND creation, so DWM reads `DWMWCP_ROUND` from the first frame on
/// hosts where DWM rounds windows at all. The window region applied by
/// `apply_chrome` is what makes the corners round everywhere, including
/// hosts where DWM rounds nothing (no hardware GPU). `SLINT_BACKEND` still
/// picks the renderer. Must run before the first Slint component is created;
/// on failure Slint falls back to its default.
pub fn select_backend() {
    use slint::winit_030::winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
    let _ = slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|attrs| attrs.with_corner_preference(CornerPreference::Round))
        .select();
}

/// Applies the window chrome as soon as the winit window exists. Slint
/// creates the HWND lazily once the event loop runs, so at the first
/// `show()` there may be no HWND yet and a direct `apply_chrome` call is a
/// no-op. This calls it immediately, then again once the winit window
/// resolves, plus two bounded timer retries: on a slow first frame even the
/// deferred call can land before the HWND exists, and without a retry the
/// window would keep square corners (and backend clip bleed) with no region
/// for the rest of its life. Call after `show()`, and again after showing
/// it from the tray.
pub fn apply_chrome_when_ready(ui: &(impl slint::ComponentHandle + 'static)) {
    use slint::winit_030::WinitWindowAccessor;
    let _ = apply_chrome(ui.window(), None);
    let weak = ui.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(ui) = weak.upgrade() else { return };
        if ui.window().winit_window().await.is_ok() {
            let _ = apply_chrome(ui.window(), None);
        }
    });
    retry_chrome(ui.as_weak(), 2);
}

/// Bounded re-application for a slow first frame. Stops at the first success
/// (or when the component is gone); never polls forever.
fn retry_chrome<C>(weak: slint::Weak<C>, attempts: u8)
where
    C: slint::ComponentHandle + 'static,
{
    if attempts == 0 {
        return;
    }
    slint::Timer::single_shot(std::time::Duration::from_millis(200), move || {
        let done = weak
            .upgrade()
            .map(|ui| apply_chrome(ui.window(), None).is_ok())
            .unwrap_or(true);
        if !done {
            retry_chrome(weak, attempts - 1);
        }
    });
}

/// Frameless-window chrome, and (when `icon_resource` is the id of an icon
/// embedded with a .rc file, usually 1) the title-bar/taskbar icons at the
/// sizes Windows wants at this DPI, so they are never scaled. Call after
/// `show()`, and again after showing it from the tray. Prefer
/// `apply_chrome_when_ready` (plus `select_backend` before component
/// creation) so the chrome lands even when the HWND does not exist yet.
///
/// Fail-open: a missing HWND or a DWM rejection returns `Err` and logs.
/// The window stays up. The corners are cut by an 8px window region that
/// follows the arc of the 1px shell border Slint draws (`Theme.r-window`).
/// `DWMWCP_ROUND` stays as the corner preference and keeps taskbar
/// thumbnails sane. The backdrop type is `DWMSBT_NONE`. Mica would paint
/// behind the corner cut. The window background stays opaque
/// (`Theme.window-bg`); do not rely on a transparent window background
/// for the corners.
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
        DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, WM_SETICON,
    };
    // Compile-time only. A windows-sys bump that renumbers these attributes
    // fails the build here. These are not a runtime DWM failure path.
    const _: () = assert!(DWMWA_SYSTEMBACKDROP_TYPE == 38);
    const _: () = assert!(DWMWA_WINDOW_CORNER_PREFERENCE == 33);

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
        // The subclass keeps the region in step with every size and DPI
        // change. The same id updates in place when chrome is applied again
        // (tray show); DefSubclassProc keeps winit's proc in the chain.
        let _ = SetWindowSubclass(hwnd, Some(corners_subclass_proc), CORNERS_SUBCLASS_ID, 0);

        // Slint creates the winit window with `transparent: true`, and winit
        // then enables blur-behind with an empty region, which makes DWM
        // compose the window with its alpha. The background is opaque, so
        // turn that off and let DWM treat it as a normal opaque window.
        disable_blur_behind(hwnd);

        // The round corner preference, read from the first frame on hosts
        // where DWM rounds windows. The region below is what rounds the
        // corners everywhere else. The preference also keeps taskbar
        // thumbnails sane.
        let round = DWMWCP_ROUND;
        let corner = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const _,
            std::mem::size_of_val(&round) as u32,
        );
        // No visible border line.
        let border_color = DWMWA_COLOR_NONE;
        let border = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_color as *const _ as *const _,
            std::mem::size_of_val(&border_color) as u32,
        );
        // No system backdrop: a backdrop material (Mica) would paint behind
        // the corner cut. DWMSBT_NONE leaves the desktop showing there.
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
        if border != 0 {
            return fail(ChromeError::Corner(border));
        }
        if backdrop != 0 {
            return fail(ChromeError::Backdrop(backdrop));
        }

        update_corner_region(hwnd, true);
    }
    Ok(())
}

/// `DWM_BLURBEHIND` flags. `DWM_BB_ENABLE` alone, with `fEnable` false, clears
/// the blur-behind state winit installed for a transparent window.
const DWM_BB_ENABLE: u32 = 1;

#[repr(C, packed(1))]
struct BlurBehind {
    dw_flags: u32,
    f_enable: i32,
    h_rgn_blur: isize,
    f_transition_on_maximized: i32,
}

fn blur_behind_off() -> (u32, i32) {
    (DWM_BB_ENABLE, 0)
}

fn disable_blur_behind(hwnd: HWND) {
    // Edition 2024 requires the extern block itself to be unsafe.
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmEnableBlurBehindWindow(hwnd: HWND, blur: *const BlurBehind) -> i32;
    }
    let (flags, enable) = blur_behind_off();
    let blur = BlurBehind {
        dw_flags: flags,
        f_enable: enable,
        h_rgn_blur: 0,
        f_transition_on_maximized: 0,
    };
    unsafe {
        let _ = DwmEnableBlurBehindWindow(hwnd, &blur);
    }
}

const CORNERS_SUBCLASS_ID: usize = 0x5947_1234;

/// `DWM_SYSTEMBACKDROP_TYPE::DWMSBT_NONE`. Mica stays off.
const DWMSBT_NONE: i32 = 1;

/// Corner radius in device-independent pixels. Matches the Windows 11 window
/// radius (`DWMWCP_ROUND`) and `Theme.r-window`, so the region cut follows the
/// arc of the 1px shell border Slint draws.
const CORNER_RADIUS_DIP: i32 = 8;

/// What the current window region was built for, to rebuild it only when the
/// window size, DPI or maximized state actually changed. `SetWindowRgn` itself
/// sends `WM_WINDOWPOSCHANGED`, so this also stops the update re-entering.
/// `ox`/`oy` is where the visible window starts inside the window rect and
/// `width`/`height` is the visible size: on hosts where DWM pads
/// `GetWindowRect` with invisible borders, the arcs must center on the
/// visible corners, not the padded rect. Where both agree (VMs, basic
/// display) the offsets are zero and the size is the rect size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct RegionKey {
    ox: i32,
    oy: i32,
    width: i32,
    height: i32,
    dpi: u32,
    zoomed: bool,
}

thread_local! {
    static REGION_KEY: Cell<Option<RegionKey>> = const { Cell::new(None) };
}

/// The `CreateRoundRectRgn` arguments for a window of this size, or `None`
/// when the window gets no region (maximized: square against the screen edge,
/// like every Windows 11 window; or not a real size yet). The right/bottom
/// bounds are exclusive in GDI regions, hence `+ 1`; the last two arguments
/// are the corner ellipse diameter. The rect starts at the visible origin
/// (`ox`/`oy`), so the arcs center on the visible corners.
fn corner_region_args(key: RegionKey) -> Option<(i32, i32, i32, i32, i32, i32)> {
    if key.zoomed || key.width <= 0 || key.height <= 0 {
        return None;
    }
    let dpi = if key.dpi == 0 { 96 } else { key.dpi };
    let radius = (CORNER_RADIUS_DIP * dpi as i32 + 48) / 96;
    let diameter = (radius * 2).min(key.width).min(key.height);
    Some((
        key.ox,
        key.oy,
        key.ox + key.width + 1,
        key.oy + key.height + 1,
        diameter,
        diameter,
    ))
}

/// Where the visible window sits inside the window rect. Reads
/// `DWMWA_EXTENDED_FRAME_BOUNDS` (screen coordinates) and converts to a
/// window-relative origin plus visible size. On any failure the window rect
/// itself is the visible rect (offsets zero), which is exactly the old
/// behavior. Pure: unit-tested below.
fn visible_box(
    rect_left: i32,
    rect_top: i32,
    rect_w: i32,
    rect_h: i32,
    bounds_left: i32,
    bounds_top: i32,
    bounds_w: i32,
    bounds_h: i32,
) -> (i32, i32, i32, i32) {
    if bounds_w <= 0 || bounds_h <= 0 {
        return (0, 0, rect_w, rect_h);
    }
    let ox = (bounds_left - rect_left).max(0);
    let oy = (bounds_top - rect_top).max(0);
    if ox >= rect_w || oy >= rect_h {
        // Bounds escaped the rect entirely: not a usable visible box, keep
        // the full rect rather than collapsing the window to a nub.
        return (0, 0, rect_w, rect_h);
    }
    let width = bounds_w.min(rect_w - ox).max(1);
    let height = bounds_h.min(rect_h - oy).max(1);
    (ox, oy, width, height)
}

/// The visible window origin and size in window coordinates. Prefers
/// `DWMWA_EXTENDED_FRAME_BOUNDS` (what DWM actually shows) over the window
/// rect: with caption bits set, `GetWindowRect` can include invisible DWM
/// padding on GPU hosts, and a region built from the padded rect centers
/// its arcs off the visible corners. Falls back to the rect itself when DWM
/// has no bounds for the window (plain VMs), which reproduces the old
/// geometry exactly.
fn visible_box_for(
    hwnd: HWND,
    rect: &windows_sys::Win32::Foundation::RECT,
) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    const _: () = assert!(DWMWA_EXTENDED_FRAME_BOUNDS == 9);
    let rect_w = rect.right - rect.left;
    let rect_h = rect.bottom - rect.top;
    // SAFETY: plain attribute read into a stack RECT of the size given.
    let bounds = unsafe {
        let mut bounds: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut bounds as *mut _ as *mut _,
            std::mem::size_of_val(&bounds) as u32,
        );
        if hr != 0 {
            return (0, 0, rect_w, rect_h);
        }
        bounds
    };
    visible_box(
        rect.left,
        rect.top,
        rect_w,
        rect_h,
        bounds.left,
        bounds.top,
        bounds.right - bounds.left,
        bounds.bottom - bounds.top,
    )
}

/// Clips the window to a round rect matching its current size and DPI.
/// The region is in window coordinates; the window has no non-client area
/// (winit returns 0 from `WM_NCCALCSIZE`), so it equals the client area.
/// Minimized windows keep their region untouched. `force` rebuilds even when
/// nothing changed (chrome re-applied after a show).
unsafe fn update_corner_region(hwnd: HWND, force: bool) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};

    unsafe {
        if IsIconic(hwnd) != 0 {
            return;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let (ox, oy, vw, vh) = visible_box_for(hwnd, &rect);
        let key = RegionKey {
            ox,
            oy,
            width: vw,
            height: vh,
            dpi: GetDpiForWindow(hwnd),
            zoomed: IsZoomed(hwnd) != 0,
        };
        if !force && REGION_KEY.with(|k| k.get()) == Some(key) {
            return;
        }
        // Record first: SetWindowRgn below re-enters through WM_WINDOWPOSCHANGED.
        REGION_KEY.with(|k| k.set(Some(key)));
        match corner_region_args(key) {
            Some((l, t, r, b, w, h)) => {
                let rgn = CreateRoundRectRgn(l, t, r, b, w, h);
                if rgn.is_null() {
                    REGION_KEY.with(|k| k.set(None));
                    return;
                }
                // On success the system owns the region and frees it when
                // it is replaced or the window is destroyed; it must not be
                // deleted here. Only a failed call leaves it ours to free.
                if SetWindowRgn(hwnd, rgn, 1) == 0 {
                    DeleteObject(rgn);
                    REGION_KEY.with(|k| k.set(None));
                }
            }
            None => {
                SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            }
        }
    }
}

unsafe extern "system" fn corners_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WM_DPICHANGED, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT, WM_WINDOWPOSCHANGED,
    };

    const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
    const WM_NCUAHDRAWFRAME: u32 = 0x00AF;

    // Suppress native non-client painting so the frameless window keeps its
    // custom caption: NC paint, NC activation repaint, and the undocumented
    // NCUAH caption/frame draw messages.
    if umsg == WM_NCPAINT || umsg == WM_NCUAHDRAWCAPTION || umsg == WM_NCUAHDRAWFRAME {
        return 0;
    }
    if umsg == WM_NCACTIVATE {
        return 1;
    }

    // winit 0.30.13 only returns 0 for WM_NCCALCSIZE when wparam != 0;
    // wparam == 0 falls through to DefWindowProc, which carves a native
    // caption strip. Make the client rect equal the window rect.
    if umsg == WM_NCCALCSIZE && wparam == 0 {
        if lparam != 0 {
            let rect = unsafe { &mut *(lparam as *mut RECT) };
            let zoomed = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsZoomed(hwnd) } != 0;
            let work_area = if zoomed {
                let monitor = unsafe { MonitorFromRect(rect, MONITOR_DEFAULTTONULL) };
                if !monitor.is_null() {
                    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
                    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                        Some(info.rcWork)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            if rect.right > rect.left && rect.bottom > rect.top && zoomed {
                if let Some(work) = work_area {
                    if work.right > work.left && work.bottom > work.top {
                        rect.left = rect.left.max(work.left);
                        rect.top = rect.top.max(work.top);
                        rect.right = rect.right.min(work.right);
                        rect.bottom = rect.bottom.min(work.bottom);
                    }
                }
            }
        }
        return 0;
    }

    // Let winit handle the message first (it resizes on DPI change), then
    // bring the region in line with the result.
    let result = unsafe { windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, umsg, wparam, lparam) };
    if umsg == WM_WINDOWPOSCHANGED || umsg == WM_DPICHANGED {
        unsafe { update_corner_region(hwnd, false) };
    }
    result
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

    fn key(width: i32, height: i32, dpi: u32, zoomed: bool) -> RegionKey {
        RegionKey { ox: 0, oy: 0, width, height, dpi, zoomed }
    }

    #[test]
    fn region_is_round_rect_over_whole_window_at_96_dpi() {
        // 8px radius -> 16px ellipse; exclusive right/bottom bounds.
        assert_eq!(corner_region_args(key(860, 600, 96, false)), Some((0, 0, 861, 601, 16, 16)));
    }

    #[test]
    fn region_radius_scales_with_dpi() {
        assert_eq!(corner_region_args(key(1290, 900, 144, false)).map(|a| a.4), Some(24));
        assert_eq!(corner_region_args(key(1720, 1200, 192, false)).map(|a| a.4), Some(32));
        // 125%: 8 * 1.25 = 10px radius.
        assert_eq!(corner_region_args(key(1075, 750, 120, false)).map(|a| a.4), Some(20));
    }

    #[test]
    fn region_treats_unknown_dpi_as_96() {
        assert_eq!(corner_region_args(key(860, 600, 0, false)), corner_region_args(key(860, 600, 96, false)));
    }

    #[test]
    fn maximized_or_empty_window_gets_no_region() {
        assert_eq!(corner_region_args(key(1920, 1040, 96, true)), None);
        assert_eq!(corner_region_args(key(0, 600, 96, false)), None);
        assert_eq!(corner_region_args(key(860, -1, 96, false)), None);
    }

    #[test]
    fn region_ellipse_never_exceeds_window() {
        let args = corner_region_args(key(10, 6, 192, false)).unwrap();
        assert_eq!((args.4, args.5), (6, 6));
    }

    #[test]
    fn corner_radius_matches_windows_11_round() {
        assert_eq!(CORNER_RADIUS_DIP, 8);
    }

    #[test]
    fn region_rect_follows_visible_origin() {
        // DWM pads the rect with 7px invisible borders on the left, right
        // and bottom: the arcs center on the visible corners, not the padded
        // rect. The right/bottom bounds stay exclusive (+ 1).
        let key = RegionKey { ox: 7, oy: 0, width: 866, height: 620, dpi: 96, zoomed: false };
        assert_eq!(corner_region_args(key), Some((7, 0, 874, 621, 16, 16)));
    }

    #[test]
    fn visible_box_matches_rect_when_dwm_agrees() {
        // Plain VMs: extended bounds equal the rect, so the region is exactly
        // what the old code built (offsets zero, full size).
        assert_eq!(visible_box(104, 104, 880, 620, 104, 104, 880, 620), (0, 0, 880, 620));
    }

    #[test]
    fn visible_box_cuts_invisible_padding() {
        // GPU host: 7px invisible borders left/right/bottom, none on top.
        assert_eq!(visible_box(100, 100, 894, 620, 107, 100, 880, 620), (7, 0, 880, 620));
    }

    #[test]
    fn visible_box_falls_back_without_bounds() {
        assert_eq!(visible_box(100, 100, 880, 620, 0, 0, 0, 0), (0, 0, 880, 620));
        assert_eq!(visible_box(100, 100, 880, 620, 100, 100, -5, 620), (0, 0, 880, 620));
    }

    #[test]
    fn visible_box_clamps_runaway_bounds() {
        // Bounds must never escape the rect: clamp origin and size.
        assert_eq!(visible_box(100, 100, 880, 620, 0, 0, 2000, 2000), (0, 0, 880, 620));
        assert_eq!(visible_box(100, 100, 880, 620, 2000, 2000, 880, 620), (0, 0, 880, 620));
    }

    #[test]
    fn blur_behind_disable_uses_enable_flag_cleared() {
        // DWM_BB_ENABLE is 1. fEnable false is 0, so only that flag is named
        // and no blur region or maximized transition is set.
        let (flags, enable) = blur_behind_off();
        assert_eq!(flags, DWM_BB_ENABLE);
        assert_eq!(enable, 0);
        assert_eq!(DWM_BB_ENABLE, 1);
    }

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
