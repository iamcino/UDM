//! Windows tray integration. A left-button release shows the main window
//! (restore/focus); a right-button release toggles the Slint popover
//! using the event's physical click point and icon rect. Events are drained
//! non-blockingly by the existing GUI poll; no worker or second runtime.
//! The icon and update badge retain their lifetime and failure behavior.
//! No native mouse menu is attached: it would steal focus from the popover.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    /// Explicit main-window Active downloads command.
    ShowPopup,
    /// Show/raise the main window (tray double-click).
    Show,
    ClickPopup(ClickAnchor),
    /// "Show UDM" / "Hide UDM" menu item.
    ToggleShowHide,
    PauseAll,
    ResumeAll,
    /// "Check for Updates" menu item: the same manual check as the
    /// Settings button (0.2.2; the tray menu had no way to ask).
    CheckForUpdates,
    Exit,
}

/// The Slint popover handles clicks; native menus are not attached.
#[cfg(windows)]
pub const MENU_ON_LEFT_CLICK: bool = false;

/// Visibility after a Show action. The previous state is ignored on
/// purpose: hidden, visible, and minimized all become a single visible
/// un-minimized window. A second call stays there. Nothing in this
/// result asks the caller to hide the window or create another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownWindow {
    pub visible: bool,
    pub minimized: bool,
}

pub fn after_show(_before: ShownWindow) -> ShownWindow {
    ShownWindow {
        visible: true,
        minimized: false,
    }
}

/// A tray click captured in physical virtual-desktop pixels. Never sample
/// the cursor later: the user may have moved it before the GUI poll runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClickAnchor {
    pub point: (i32, i32),
    pub icon: (i32, i32, i32, i32),
}

/// Place beside the taskbar edge containing the icon, then clamp within
/// that monitor's work area. Only local sizes/margins are DPI-scaled;
/// absolute desktop coordinates (including negative ones) stay physical.
pub fn popup_position(
    anchor: ClickAnchor,
    area: (i32, i32, i32, i32),
    size: (i32, i32),
    scale: f32,
) -> (i32, i32) {
    let (l, t, r, b) = area;
    let (w, h) = size;
    let gap = (8.0
        * if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        })
    .round() as i32;
    let (il, it, ir, ib) = if anchor.icon.2 > anchor.icon.0 && anchor.icon.3 > anchor.icon.1 {
        anchor.icon
    } else {
        (
            anchor.point.0,
            anchor.point.1,
            anchor.point.0 + 1,
            anchor.point.1 + 1,
        )
    };
    let (cx, cy) = anchor.point;
    let (x, y) = if ib <= t {
        (cx - w / 2, t + gap) // top taskbar
    } else if ir <= l {
        (l + gap, cy - h / 2) // left taskbar
    } else if il >= r {
        (r - w - gap, cy - h / 2) // right taskbar
    } else {
        (cx - w / 2, it.min(b) - h - gap) // bottom, auto-hidden, or overflow icon
    };
    (x.clamp(l, (r - w).max(l)), y.clamp(t, (b - h).max(t)))
}

/// Logical height before the work-area cap. Header (54), the gap under
/// the row card (10) and the bottom bar (70) total 134. Each row is
/// 62px; the empty state occupies one row. The optional more line adds 24.
pub fn popup_height(row_count: usize, has_more: bool) -> f32 {
    134.0 + row_count.max(1) as f32 * 62.0 + if has_more { 24.0 } else { 0.0 }
}

pub fn physical_size(logical: (f32, f32), scale: f32) -> (i32, i32) {
    (
        (logical.0 * scale).round() as i32,
        (logical.1 * scale).round() as i32,
    )
}

/// Current physical cursor position, or `None` when the platform cannot
/// report it (non-Windows builds and the headless test platform).
pub fn cursor_point() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                return Some((pt.x, pt.y));
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// True when `point` is inside `rect` grown by `margin` on every side.
/// A non-positive rect (no icon geometry from the tray event) never
/// matches; callers fall back to the click point.
pub fn point_in_rect_expanded(point: (i32, i32), rect: (i32, i32, i32, i32), margin: i32) -> bool {
    let (left, top, right, bottom) = rect;
    if right <= left || bottom <= top {
        return false;
    }
    point.0 >= left - margin
        && point.0 <= right + margin
        && point.1 >= top - margin
        && point.1 <= bottom + margin
}

/// Unit 2: was the focus loss caused by a tray-icon activation? The popup
/// stores the click that opened it; a click on the same icon (or within a
/// few pixels of the recorded point when the tray event carried no rect)
/// is the toggle, not a click-away.
pub fn click_is_tray_activation(anchor: &ClickAnchor, cursor: Option<(i32, i32)>) -> bool {
    let Some(point) = cursor else {
        return false;
    };
    if point_in_rect_expanded(point, anchor.icon, 8) {
        return true;
    }
    // Overflow/keyboard activation can report a zero rect; the recorded
    // click point is still the icon.
    (point.0 - anchor.point.0).abs() <= 12 && (point.1 - anchor.point.1).abs() <= 12
}

/// Shipped per-size tray PNG frames.
pub const TRAY_SIZES: [u32; 7] = [16, 20, 24, 32, 40, 48, 64];

/// Map a Windows DPI (96 = 100%, 144 = 150%, 192 = 200%) to the target
/// physical small-icon width in pixels.
pub fn target_icon_px_for_dpi(dpi: u32) -> u32 {
    (16 * dpi.max(96) + 48) / 96
}

/// Select the smallest shipped tray frame >= `target_px` (or 64 if larger).
pub fn select_frame_size(target_px: u32) -> u32 {
    for &s in &TRAY_SIZES {
        if s >= target_px {
            return s;
        }
    }
    64
}

/// What the tray icon shows: the accent its rim glows in while downloads
/// run, the update arrow, and whether the taskbar is light.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TrayLook {
    pub accent: Option<[u8; 3]>,
    pub badge: bool,
    pub light: bool,
    /// The theme's place in `usagi::config::THEME_NAMES`: whose rabbit.
    pub theme: i32,
}

/// The empty graphite tile at every tray size, with Cino-UI's rim mask
/// (`cino_ui::tray::TrayArt`). Written by tools/make_icons.py.
pub static TRAY_BIN: &[u8] = include_bytes!("../assets/icons/tray.bin");

/// Puts the rabbit of a theme on the tray's tile (straight RGBA). It is drawn
/// for the ground it stands on, a dark tile or a light one.
#[cfg(any(windows, test))]
fn stand_rabbit(tile: &mut [u8], size: usize, theme: i32, light: bool) -> Option<()> {
    use crate::logo::Look;
    let look = match Look::of_theme(theme) {
        Look::Plain => Look::Cinder,
        look => look,
    };
    // Classic is a tile of its own.
    if look == Look::Classic {
        let own = crate::logo::draw(look, !light, size as u32)?;
        tile.fill(0);
        for (to, from) in tile.chunks_exact_mut(4).zip(own.pixels()) {
            let c = from.demultiply();
            to.copy_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        return Some(());
    }
    // An even rest puts the rabbit in the middle, as in tools/make_icons.py.
    let rest = (size as f32 * 0.08).round() as usize;
    let own = size - 2 * rest;
    let rabbit = crate::logo::draw(look, !light, own as u32)?;
    for (k, pixel) in rabbit.data().chunks_exact(4).enumerate() {
        let i = ((k / own + rest) * size + k % own + rest) * 4;
        let left = 255 - u16::from(pixel[3]);
        for c in 0..3 {
            let under = u16::from(tile[i + c]) * left / 255;
            tile[i + c] = (u16::from(pixel[c]) + under).min(255) as u8;
        }
    }
    Some(())
}

/// RGBA for `look` at the frame for `target_px`. The rabbit is the theme's
/// and keeps its colours (`Recolor::None`): only the tile follows the taskbar
/// and the rim the accent. The update mark is Cino-UI's Windows 11 style dot in
/// Fluent blue (`DOT_BLUE`), the hue of the in-app update glyph.
#[cfg(any(windows, test))]
pub fn build_tray_rgba(target_px: u32, look: TrayLook) -> Option<(Vec<u8>, u32, u32)> {
    use cino_ui::tray::{paint_update_dot, Look, Recolor, Taskbar, TrayArt, DOT_BLUE};
    let art = TrayArt::parse(TRAY_BIN).ok()?;
    let frame = art.pick(target_px as usize);
    let mut rgba = frame.render_on(
        &Look {
            accent: look.accent,
            recolor: Recolor::None,
            badge: false,
        },
        Taskbar::from_light(look.light),
    );
    stand_rabbit(&mut rgba, frame.size, look.theme, look.light)?;
    if look.badge {
        paint_update_dot(&mut rgba, frame.size, DOT_BLUE);
    }
    // At 96 DPI the antialiased arrow loses its shoulders. Snap the ink to
    // the pixel grid inside the kit's dot, leaving its rim and gap intact.
    if look.badge && frame.size == 16 {
        for (y, half_width) in [(1, 0), (2, 1), (3, 2), (4, 0), (5, 0)] {
            for x in 12 - half_width..=12 + half_width {
                let p = (y * frame.size + x) * 4;
                rgba[p..p + 4].fill(255);
            }
        }
    }
    Some((rgba, frame.size as u32, frame.size as u32))
}

/// Whether the icon on screen (`shown` at `shown_size`) must be replaced to
/// show `want` at `want_size`. `shown` is `None` until a `set_icon` worked.
pub fn icon_is_stale(
    shown: Option<TrayLook>,
    shown_size: u32,
    want: TrayLook,
    want_size: u32,
) -> bool {
    shown != Some(want) || shown_size != want_size
}

#[cfg(windows)]
pub fn action_for_icon_event(event: &tray_icon::TrayIconEvent) -> Option<TrayAction> {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
    match event {
        // Cino 22:23: left click opens/focuses the main window, right
        // click toggles the popup. Button-downs stay unmapped.
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } => Some(TrayAction::Show),
        TrayIconEvent::Click {
            button: MouseButton::Right,
            button_state: MouseButtonState::Up,
            position,
            rect,
            ..
        } => Some(TrayAction::ClickPopup(ClickAnchor {
            point: (position.x.round() as i32, position.y.round() as i32),
            icon: (
                rect.position.x.round() as i32,
                rect.position.y.round() as i32,
                (rect.position.x + rect.size.width as f64).round() as i32,
                (rect.position.y + rect.size.height as f64).round() as i32,
            ),
        })),
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => Some(TrayAction::Show),
        _ => None,
    }
}

/// Pair the release following a native left double-click across poll ticks.
/// A new left-down cancels the pair, and right clicks remain independent.
/// Both the double-click and a single left release map to Show; the paired
/// release is still suppressed so one gesture shows the window once.
#[cfg(windows)]
#[derive(Default)]
pub struct IconEventMapper {
    suppress_left_release: bool,
}

#[cfg(windows)]
impl IconEventMapper {
    pub fn map(&mut self, event: &tray_icon::TrayIconEvent) -> Option<TrayAction> {
        use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
        match event {
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                self.suppress_left_release = true;
            }
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state,
                ..
            } => {
                if *button_state == MouseButtonState::Down {
                    // L4 r3: tray click produced no show action at all -
                    // the release never reached the icon (shell ate it /
                    // icon moved between down and up). Show on button-down
                    // like native tray apps; suppress the paired release
                    // so one gesture still shows exactly once.
                    self.suppress_left_release = true;
                    return Some(TrayAction::Show);
                } else if std::mem::take(&mut self.suppress_left_release) {
                    return None;
                }
            }
            _ => {}
        }
        action_for_icon_event(event)
    }
}

#[cfg(windows)]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::TrayAction;

    const ID_SHOW_HIDE: &str = "udm.tray.show_hide";
    const ID_PAUSE_ALL: &str = "udm.tray.pause_all";
    const ID_RESUME_ALL: &str = "udm.tray.resume_all";
    const ID_EXIT: &str = "udm.tray.exit";

    fn text(vi: bool, en: &'static str, vi_text: &'static str) -> &'static str {
        if vi {
            vi_text
        } else {
            en
        }
    }

    pub struct Tray {
        // Kept alive for the lifetime of the app; dropping the TrayIcon
        // removes the icon from the notification area.
        _icon: TrayIcon,
        menu: Menu,
        listener: Option<BroadcastListener>,
        show_hide: MenuItem,
        summary_total: MenuItem,
        summary_files: Vec<MenuItem>,
        popup_item: MenuItem,
        pause_all: MenuItem,
        resume_all: MenuItem,
        check_updates: MenuItem,
        exit: MenuItem,
        visible: bool,
        vi: bool,
        summary_cache: String,
        tooltip_cache: Option<String>,
        frame_size: u32,
        /// The look on screen (`None` until a `set_icon` worked) and the
        /// look wanted; `apply_look` closes the gap.
        shown: Option<super::TrayLook>,
        want: super::TrayLook,
        /// When the taskbar colour was last read (re-read every 2 s, and on
        /// WM_SETTINGCHANGE), and when a failed `set_icon` may be retried.
        taskbar_read: std::time::Instant,
        retry_at: Option<std::time::Instant>,
        icon_events: std::cell::RefCell<super::IconEventMapper>,
        /// The notification-area id of our icon, once a notification found
        /// it (see [`Tray::notify`]).
        notify_id: Option<u32>,
    }

    struct BroadcastListener {
        hwnd: isize,
    }

    static TASKBAR_CREATED_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static TASKBAR_CREATED_FLAG: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    static DPI_OR_SETTING_FLAG: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    static SHOW_WINDOW_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static SHOW_WINDOW_FLAG: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    /// The data folder this process uses. It is the listener window's
    /// title, so a second start finds the UDM that holds the same folder
    /// and not, say, a portable copy that runs beside it.
    static DATA_FOLDER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    const LISTENER_CLASS: &str = "UDM_TrayBroadcastListener";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn show_window_msg() -> u32 {
        use windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
        unsafe { RegisterWindowMessageW(wide("UDM.ShowMainWindow").as_ptr()) }
    }

    /// Name the data folder before the tray is created.
    pub fn set_data_folder(folder: &str) {
        let _ = DATA_FOLDER.set(folder.to_owned());
    }

    /// Ask the UDM that already runs on `folder` to show its window. `false`
    /// when none answers: it is still starting or already closing, or
    /// UDM-cli holds the folder.
    pub fn show_running_instance(folder: &str) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
        };
        let (class, title, msg) = (wide(LISTENER_CLASS), wide(folder), show_window_msg());
        unsafe {
            let hwnd = FindWindowW(class.as_ptr(), title.as_ptr());
            if hwnd == 0 || msg == 0 {
                return false;
            }
            // The user just started this process, so it may hand its right
            // to come to the front to the running one.
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            AllowSetForegroundWindow(pid);
            PostMessageW(hwnd, msg, 0, 0) != 0
        }
    }

    unsafe extern "system" fn listener_wndproc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        use std::sync::atomic::Ordering;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DefWindowProcW, WM_DPICHANGED, WM_ENDSESSION, WM_SETTINGCHANGE,
        };
        let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        if tb_msg != 0 && msg == tb_msg {
            TASKBAR_CREATED_FLAG.store(true, Ordering::Relaxed);
        } else if msg != 0 && msg == SHOW_WINDOW_MSG.load(Ordering::Relaxed) {
            SHOW_WINDOW_FLAG.store(true, Ordering::Relaxed);
        } else if msg == WM_DPICHANGED || msg == WM_SETTINGCHANGE {
            DPI_OR_SETTING_FLAG.store(true, Ordering::Relaxed);
        } else if msg == WM_ENDSESSION && wparam != 0 {
            crate::life::session_ended();
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    impl BroadcastListener {
        fn new() -> Option<Self> {
            use std::sync::atomic::Ordering;
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, RegisterClassW, RegisterWindowMessageW, WNDCLASSW, WS_POPUP,
            };
            let tb_name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
            let class_name = wide(LISTENER_CLASS);
            let title = wide(DATA_FOLDER.get().map_or(LISTENER_CLASS, String::as_str));
            SHOW_WINDOW_MSG.store(show_window_msg(), Ordering::Relaxed);
            unsafe {
                let msg_id = RegisterWindowMessageW(tb_name.as_ptr());
                if msg_id != 0 {
                    TASKBAR_CREATED_MSG.store(msg_id, Ordering::Relaxed);
                }
                let hinst = GetModuleHandleW(core::ptr::null());
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(listener_wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: 0,
                    hCursor: 0,
                    hbrBackground: 0,
                    lpszMenuName: core::ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    hinst,
                    core::ptr::null(),
                );
                if hwnd == 0 {
                    None
                } else {
                    Some(Self { hwnd })
                }
            }
        }

        fn pump(&self) {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
            };
            unsafe {
                let mut msg: MSG = core::mem::zeroed();
                while PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    impl Drop for BroadcastListener {
        fn drop(&mut self) {
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
            if self.hwnd != 0 {
                unsafe {
                    DestroyWindow(self.hwnd);
                }
            }
        }
    }

    const ID_SUMMARY_TOTAL: &str = "udm.tray.summary_total";
    const ID_SUMMARY_FILE: [&str; 3] = [
        "udm.tray.summary_file_0",
        "udm.tray.summary_file_1",
        "udm.tray.summary_file_2",
    ];
    pub const DEFAULT_TOOLTIP: &str = "UDM - Universal Download Manager";
    const ID_POPUP: &str = "udm.tray.popup";
    const ID_CHECK_UPDATES: &str = "udm.tray.check_updates";

    /// Debug-only rig marker so a UIAutomation rig can tell this build's
    /// tray icon apart from another UDM instance sharing the overflow.
    /// Release builds never read the variable.
    fn rig_tooltip(text: String) -> String {
        #[cfg(debug_assertions)]
        if std::env::var_os("UDM_POPUP_RIG_TIP").is_some() {
            return format!("{text} RIG");
        }
        text
    }

    impl Tray {
        pub fn new(vi: bool) -> Option<Tray> {
            let want = super::TrayLook {
                light: cino_ui::windows::taskbar_prefers_light(),
                ..Default::default()
            };
            let (icon, frame_size) = load_icon_for_current_dpi(want)?;
            let listener = BroadcastListener::new();
            let show_hide =
                MenuItem::with_id(ID_SHOW_HIDE, text(vi, "Hide UDM", "Ẩn UDM"), true, None);
            let pause_all = MenuItem::with_id(
                ID_PAUSE_ALL,
                text(vi, "Pause all", "Tạm dừng tất cả"),
                true,
                None,
            );
            let resume_all = MenuItem::with_id(
                ID_RESUME_ALL,
                text(vi, "Resume all", "Tiếp tục tất cả"),
                true,
                None,
            );
            let check_updates = MenuItem::with_id(
                ID_CHECK_UPDATES,
                text(vi, "Check for Updates", "Kiểm tra cập nhật"),
                true,
                None,
            );
            let summary_total = MenuItem::with_id(ID_SUMMARY_TOTAL, "", false, None);
            let summary_files: Vec<MenuItem> = ID_SUMMARY_FILE
                .iter()
                .map(|id| MenuItem::with_id(*id, "", false, None))
                .collect();
            let mut top: Vec<&dyn tray_icon::menu::IsMenuItem> = vec![&summary_total];
            for f in &summary_files {
                top.push(f);
            }
            let summary_sep = PredefinedMenuItem::separator();
            top.push(&summary_sep);
            let popup_item = MenuItem::with_id(
                ID_POPUP,
                text(
                    vi,
                    "Active downloads\u{2026}",
                    "T\u{1ea3}i \u{0111}ang ch\u{1ea1}y\u{2026}",
                ),
                true,
                None,
            );
            let exit = MenuItem::with_id(ID_EXIT, text(vi, "Exit", "Thoát"), true, None);
            let menu = Menu::new();
            menu.append_items(&top).ok()?;
            menu.append_items(&[
                &popup_item,
                &PredefinedMenuItem::separator(),
                &show_hide,
                &PredefinedMenuItem::separator(),
                &pause_all,
                &resume_all,
                &check_updates,
                &PredefinedMenuItem::separator(),
                &exit,
            ])
            .ok()?;
            let icon_handle = TrayIconBuilder::new()
                // Both mouse buttons open the Slint popover; a native right menu
                // would steal focus before its click event is drained.
                // Existing commands remain available in the main window.
                .with_menu_on_left_click(super::MENU_ON_LEFT_CLICK)
                .with_tooltip(&rig_tooltip("UDM - Universal Download Manager".to_string()))
                .with_icon(icon)
                .build()
                .ok()?;
            tracing::info!(vi, frame_size, "tray icon initialized");
            Some(Tray {
                _icon: icon_handle,
                menu,
                listener,
                show_hide,
                summary_total,
                summary_files,
                popup_item,
                pause_all,
                resume_all,
                check_updates,
                exit,
                visible: true,
                vi,
                summary_cache: String::new(),
                tooltip_cache: None,
                frame_size,
                shown: Some(want),
                want,
                taskbar_read: std::time::Instant::now(),
                retry_at: None,
                icon_events: Default::default(),
                notify_id: None,
            })
        }

        /// Drain pending tray/menu events without blocking. Called from
        /// the GUI poll timer, so this runs on the event-loop thread.
        pub fn drain(&self) -> Vec<TrayAction> {
            let mut actions = Vec::new();
            if SHOW_WINDOW_FLAG.swap(false, std::sync::atomic::Ordering::Relaxed) {
                actions.push(TrayAction::Show);
            }
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                let action = if event.id() == self.show_hide.id() {
                    TrayAction::ToggleShowHide
                } else if event.id() == self.popup_item.id() {
                    TrayAction::ShowPopup
                } else if event.id() == self.pause_all.id() {
                    TrayAction::PauseAll
                } else if event.id() == self.resume_all.id() {
                    TrayAction::ResumeAll
                } else if event.id() == self.check_updates.id() {
                    TrayAction::CheckForUpdates
                } else if event.id() == self.exit.id() {
                    TrayAction::Exit
                } else {
                    continue;
                };
                actions.push(action);
            }
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                tracing::debug!(?event, "tray icon event received");
                if let Some(action) = self.icon_events.borrow_mut().map(&event) {
                    actions.push(action);
                }
            }
            actions
        }

        /// G3 summary block: set the totals line, up to three active-file
        /// lines (missing lines are blanked) and the tooltip (`None`
        /// restores the static product tooltip). Identical content is a
        /// no-op, so callers may invoke this on every poll tick; state.rs
        /// additionally throttles to about one update per second.
        pub fn set_summary(&mut self, total: &str, files: &[String], tooltip: Option<&str>) {
            let mut key = String::from(total);
            for f in files {
                key.push('\n');
                key.push_str(f);
            }
            key.push('|');
            key.push_str(tooltip.unwrap_or(""));
            if key == self.summary_cache {
                return;
            }
            self.summary_cache = key;
            self.tooltip_cache = tooltip.map(str::to_string);
            self.summary_total.set_text(total);
            for (i, item) in self.summary_files.iter().enumerate() {
                item.set_text(files.get(i).map(String::as_str).unwrap_or(""));
            }
            let tip = rig_tooltip(tooltip.unwrap_or(DEFAULT_TOOLTIP).to_string());
            let _ = self._icon.set_tooltip(Some(&tip));
        }

        /// Show or hide the green up arrow that signals a held update
        /// candidate. Display-only: the badge is a pure function of durable
        /// state, recomputed by the GUI at launch, on every check completion
        /// and after apply. Identical state is a no-op, so callers may
        /// invoke it on every poll tick.
        pub fn set_update_badge(&mut self, on: bool) {
            self.want.badge = on;
            self.apply_look();
        }

        /// Show the rabbit of this theme. Identical state is a no-op.
        pub fn set_theme(&mut self, theme: i32) {
            self.want.theme = theme;
            self.apply_look();
        }

        /// Light the tile's rim in `accent` while downloads run (`None`
        /// when idle). Identical state is a no-op.
        pub fn set_activity(&mut self, accent: Option<[u8; 3]>) {
            self.want.accent = accent;
            self.apply_look();
        }

        /// Puts the wanted look on screen at the taskbar's frame size, if it
        /// is not there already. A failed `set_icon` (taskbar not up yet at
        /// logon) is retried at most once a second.
        fn apply_look(&mut self) {
            let now = std::time::Instant::now();
            let want_size = super::select_frame_size(current_target_icon_px());
            if !super::icon_is_stale(self.shown, self.frame_size, self.want, want_size) {
                return;
            }
            if self.retry_at.is_some_and(|t| now < t) {
                return;
            }
            let shown = load_icon_for_current_dpi(self.want)
                .and_then(|(icon, size)| self._icon.set_icon(Some(icon)).ok().map(|_| size));
            match shown {
                Some(frame_size) => {
                    self.shown = Some(self.want);
                    self.frame_size = frame_size;
                    self.retry_at = None;
                }
                None => self.retry_at = Some(now + std::time::Duration::from_secs(1)),
            }
        }

        /// Re-register after Explorer restart (`TaskbarCreated`), follow the
        /// taskbar colour (WM_SETTINGCHANGE "ImmersiveColorSet", with a 2 s
        /// re-read as a safety net, like Yeager) and re-select the exact
        /// per-size tray frame when the taskbar DPI changes.
        pub fn refresh_icon_if_needed(&mut self) {
            use std::sync::atomic::Ordering;
            if let Some(listener) = self.listener.as_ref() {
                listener.pump();
            }
            if TASKBAR_CREATED_FLAG.swap(false, Ordering::Relaxed) {
                self.want.light = cino_ui::windows::taskbar_prefers_light();
                self.taskbar_read = std::time::Instant::now();
                if let Some((icon, frame_size)) = load_icon_for_current_dpi(self.want) {
                    let tip = self.tooltip_cache.as_deref().unwrap_or(DEFAULT_TOOLTIP);
                    if let Ok(rebuilt) = TrayIconBuilder::new()
                        .with_menu_on_left_click(super::MENU_ON_LEFT_CLICK)
                        .with_tooltip(tip)
                        .with_icon(icon)
                        .build()
                    {
                        let _ = &self.menu;
                        self._icon = rebuilt;
                        self.notify_id = None;
                        self.frame_size = frame_size;
                        self.shown = Some(self.want);
                        tracing::info!(frame_size, "tray icon re-registered on TaskbarCreated");
                    }
                }
                DPI_OR_SETTING_FLAG.store(false, Ordering::Relaxed);
                return;
            }
            let setting_changed = DPI_OR_SETTING_FLAG.swap(false, Ordering::Relaxed);
            if setting_changed || self.taskbar_read.elapsed() >= std::time::Duration::from_secs(2) {
                self.want.light = cino_ui::windows::taskbar_prefers_light();
                self.taskbar_read = std::time::Instant::now();
            }
            if setting_changed {
                // A DPI change can keep the frame size but still needs a
                // fresh bitmap handle from the shell.
                self.shown = None;
                self.retry_at = None;
            }
            self.apply_look();
        }

        /// Show a notification from the tray icon as a notification-area
        /// balloon. Windows shows it on screen but does not keep it in the
        /// Notification Center, so it is only the fallback for the toast
        /// ([`crate::toast`]). Returns false when the icon did not take it
        /// (the icon is gone, or Explorer is restarting).
        pub fn notify(&mut self, note: &crate::notify::Note) -> bool {
            use windows_sys::Win32::UI::Shell::{
                Shell_NotifyIconW, NIF_INFO, NIIF_NONE, NIIF_RESPECT_QUIET_TIME, NIIF_WARNING,
                NIM_MODIFY, NOTIFYICONDATAW,
            };
            fn copy_wide(dst: &mut [u16], text: &str) {
                let room = dst.len().saturating_sub(1);
                for (slot, unit) in dst.iter_mut().zip(text.encode_utf16().take(room)) {
                    *slot = unit;
                }
            }
            // SAFETY: NOTIFYICONDATAW is a plain C struct; all-zero is a valid
            // empty value for every field, including the union.
            let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self._icon.window_handle() as isize;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = if note.warning {
                NIIF_WARNING
            } else {
                NIIF_NONE
            } | NIIF_RESPECT_QUIET_TIME;
            copy_wide(&mut nid.szInfoTitle, &note.title);
            copy_wide(&mut nid.szInfo, &note.body);
            // tray-icon numbers its icons in creation order and does not
            // expose the number. Every icon has its own hidden window, so the
            // one id that window accepts is ours; it is kept once found and
            // looked up again after the icon is rebuilt.
            let mut candidates: Vec<u32> = self.notify_id.into_iter().collect();
            candidates.extend((1..=64).filter(|id| Some(*id) != self.notify_id));
            for id in candidates {
                nid.uID = id;
                // SAFETY: `nid` is initialised above and outlives the call.
                if unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) } != 0 {
                    self.notify_id = Some(id);
                    return true;
                }
            }
            self.notify_id = None;
            tracing::warn!("tray notification not shown: the icon did not accept it");
            false
        }

        pub fn is_visible(&self) -> bool {
            self.visible
        }

        pub fn set_visible(&mut self, visible: bool) {
            self.visible = visible;
            self.show_hide.set_text(if visible {
                text(self.vi, "Hide UDM", "Ẩn UDM")
            } else {
                text(self.vi, "Show UDM", "Hiện UDM")
            });
        }
    }

    /// Work area (physical pixels, virtual-screen coordinates) of the
    /// monitor at the captured click point (or cursor for non-tray callers),
    /// as (left, top, right, bottom). Falls back to the
    /// primary work area when the monitor cannot be determined. The
    /// downloads popup anchors inside this rectangle and clamps to it,
    /// so it can never straddle two monitors (field case 2026-11-16:
    /// first open landed across the seam - placement used only the
    /// primary work area with a not-yet-settled first-show size).
    pub fn work_area_at(point: Option<(i32, i32)>) -> (i32, i32, i32, i32) {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, SystemParametersInfoW, SPI_GETWORKAREA,
        };
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if let Some((x, y)) = point {
                pt = POINT { x, y };
            }
            if point.is_some() || GetCursorPos(&mut pt) != 0 {
                let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                if monitor != 0 {
                    let mut info = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        rcMonitor: RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        rcWork: RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        dwFlags: 0,
                    };
                    if GetMonitorInfoW(monitor, &mut info) != 0 {
                        let w = info.rcWork;
                        return (w.left, w.top, w.right, w.bottom);
                    }
                }
            }
            let mut area = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut area as *mut RECT as *mut core::ffi::c_void,
                0,
            );
            (area.left, area.top, area.right, area.bottom)
        }
    }

    /// Query taskbar DPI from `Shell_TrayWnd` HWND, falling back to system DPI.
    pub fn taskbar_dpi() -> u32 {
        use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
        let class_name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        unsafe {
            let hwnd = FindWindowW(class_name.as_ptr(), core::ptr::null());
            if hwnd != 0 {
                let dpi = GetDpiForWindow(hwnd);
                if dpi > 0 {
                    return dpi;
                }
            }
            let sys = GetDpiForSystem();
            if sys > 0 {
                sys
            } else {
                96
            }
        }
    }

    pub fn current_target_icon_px() -> u32 {
        use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
        use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
        let dpi = taskbar_dpi();
        let sm = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
        if sm > 0 {
            sm as u32
        } else {
            super::target_icon_px_for_dpi(dpi)
        }
    }

    fn load_icon_for_current_dpi(look: super::TrayLook) -> Option<(Icon, u32)> {
        let target_px = current_target_icon_px();
        let (rgba, w, h) = super::build_tray_rgba(target_px, look)?;
        let icon = Icon::from_rgba(rgba, w, h).ok()?;
        Some((icon, w))
    }

    /// Makes Windows draw the tray menu dark or light to match the app
    /// theme, the way Yeager and EasyKey do: the native menu follows the
    /// OS, so an app whose theme overrides the OS must say so through two
    /// undocumented uxtheme exports (by ordinal), present since
    /// Windows 10 1903. Called from state.rs at every theme funnel;
    /// deduped so the auto-theme re-resolve on the slow tick does not
    /// re-flush needlessly (field report 2026-11-17: the menu rendered
    /// light while the app was dark).
    pub fn set_menu_theme(dark: bool) {
        use std::sync::atomic::{AtomicI8, Ordering};
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        const SET_PREFERRED_APP_MODE: usize = 135;
        const FLUSH_MENU_THEMES: usize = 136;
        const FORCE_DARK: i32 = 2;
        const FORCE_LIGHT: i32 = 3;
        static LAST: AtomicI8 = AtomicI8::new(-1);
        let want = i8::from(dark);
        if LAST.swap(want, Ordering::Relaxed) == want {
            return;
        }
        let name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
        // SAFETY: uxtheme stays loaded for the life of the process; the
        // ordinals have had these signatures since they were added, and
        // are checked for presence before the calls.
        unsafe {
            let uxtheme = LoadLibraryW(name.as_ptr());
            if uxtheme == 0 {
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
}

#[cfg(not(windows))]
mod imp {
    use super::TrayAction;

    pub struct Tray;

    impl Tray {
        pub fn new(_vi: bool) -> Option<Tray> {
            None
        }

        pub fn drain(&self) -> Vec<TrayAction> {
            Vec::new()
        }

        pub fn is_visible(&self) -> bool {
            true
        }

        pub fn set_visible(&mut self, _visible: bool) {}

        pub fn set_summary(&mut self, _total: &str, _files: &[String], _tooltip: Option<&str>) {}

        pub fn set_update_badge(&mut self, _on: bool) {}

        pub fn set_theme(&mut self, _theme: i32) {}

        pub fn set_activity(&mut self, _accent: Option<[u8; 3]>) {}

        pub fn refresh_icon_if_needed(&mut self) {}

        pub fn notify(&mut self, _note: &crate::notify::Note) -> bool {
            false
        }
    }

    pub fn work_area_at(point: Option<(i32, i32)>) -> (i32, i32, i32, i32) {
        (0, 0, 1920, 1040)
    }

    pub fn set_menu_theme(_dark: bool) {}
}

#[cfg(windows)]
pub use imp::{set_data_folder, show_running_instance, taskbar_dpi};
pub use imp::{set_menu_theme, work_area_at, Tray};

/// Cursor fallback for non-tray surfaces such as the drop target.
pub fn cursor_work_area() -> (i32, i32, i32, i32) {
    work_area_at(None)
}

#[cfg(test)]
mod tests {
    use super::{
        after_show, click_is_tray_activation, physical_size, point_in_rect_expanded, popup_height,
        popup_position, ClickAnchor, ShownWindow, TrayAction,
    };

    #[test]
    fn tray_activation_matches_the_icon_rect_and_the_recorded_point() {
        let anchor = ClickAnchor {
            point: (100, 100),
            icon: (80, 80, 120, 120),
        };
        // Cursor on the icon (even on its edge plus margin).
        assert!(click_is_tray_activation(&anchor, Some((82, 118))));
        assert!(click_is_tray_activation(&anchor, Some((127, 127))));
        // A click on a neighbouring window is not a tray activation.
        assert!(!click_is_tray_activation(&anchor, Some((300, 300))));
        // Zero rect (overflow/keyboard): fall back to the recorded point.
        let point_only = ClickAnchor {
            point: (100, 100),
            icon: (0, 0, 0, 0),
        };
        assert!(click_is_tray_activation(&point_only, Some((106, 94))));
        assert!(!click_is_tray_activation(&point_only, Some((160, 160))));
        // No cursor reading means the caller must treat it as a click-away.
        assert!(!click_is_tray_activation(&anchor, None));
    }

    #[test]
    fn expanded_rect_rejects_empty_geometry() {
        assert!(point_in_rect_expanded((100, 100), (90, 90, 110, 110), 0));
        assert!(!point_in_rect_expanded((112, 100), (90, 90, 110, 110), 0));
        assert!(point_in_rect_expanded((115, 100), (90, 90, 110, 110), 8));
        assert!(!point_in_rect_expanded((100, 100), (0, 0, 0, 0), 8));
    }

    #[test]
    fn popup_height_matches_surface_layout() {
        let header = 54;
        let card_gap = 10;
        let bar = 70;
        let row = 62;
        let more_line = 24;
        let chrome = header + card_gap + bar;

        for count in [0usize, 1, 3] {
            let slots = count.max(1);
            for more in [false, true] {
                let expected = chrome + slots * row + if more { more_line } else { 0 };
                let height = popup_height(count, more);
                assert_eq!(height, expected as f32, "rows={count}, more={more}");
                for scale in [1.0, 1.25, 1.5] {
                    let pixels = physical_size((460.0, height), scale).1;
                    assert_eq!(pixels, (expected as f32 * scale).round() as i32);
                }
            }
        }

        // Pin the Slint binding to the same independently counted blocks.
        let binding = format!(
            r#"height: min(root.available-height, {chrome}px + max(1, root.rows.length) * {row}px + (root.more-text != "" ? {more_line}px : 0px));"#
        );
        assert!(include_str!("../ui/popup.slint").contains(&binding));
    }

    #[test]
    fn popup_height_caps_at_short_work_area() {
        // P-AC4: capped at a 360px work area; the rows scroll inside
        // the Flickable while header and action row stay fixed.
        assert_eq!(popup_height(6, false).min(360.0), 360.0);
    }

    #[test]
    fn show_is_idempotent_and_never_hides() {
        let hidden = ShownWindow {
            visible: false,
            minimized: true,
        };
        let once = after_show(hidden);
        assert_eq!(
            once,
            ShownWindow {
                visible: true,
                minimized: false,
            }
        );
        let twice = after_show(once);
        assert_eq!(twice, once);
        let already = after_show(ShownWindow {
            visible: true,
            minimized: false,
        });
        assert!(already.visible);
        assert!(!already.minimized);
    }

    #[test]
    fn anchors_all_taskbar_edges() {
        let area = (0, 40, 1920, 1040);
        let at = |point, icon| popup_position(ClickAnchor { point, icon }, area, (392, 400), 1.0);
        assert_eq!(at((1700, 1060), (1680, 1040, 1720, 1080)), (1504, 632));
        assert_eq!(at((500, 20), (480, 0, 520, 40)), (304, 48));
        assert_eq!(at((-20, 500), (-40, 480, 0, 520)), (8, 300));
        assert_eq!(at((1940, 500), (1920, 480, 1960, 520)), (1520, 300));
    }

    #[test]
    fn dpi_and_negative_monitor_coordinates_are_not_double_scaled() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = physical_size((392.0, 418.0), scale);
            let area = (-2560, -720, 0, 680);
            let anchor = ClickAnchor {
                point: (-80, 700),
                icon: (-100, 680, -60, 720),
            };
            let (x, y) = popup_position(anchor, area, size, scale);
            assert_eq!(x, -size.0);
            assert_eq!(y, 680 - size.1 - (8.0 * scale).round() as i32);
            assert!(x >= area.0 && y >= area.1);
        }
    }

    #[test]
    fn clamps_corners_and_oversized_window_without_panicking() {
        let a = ClickAnchor {
            point: (9999, -999),
            icon: (9990, 50, 10000, 60),
        };
        assert_eq!(
            popup_position(a, (100, 100, 500, 500), (200, 200), 1.0),
            (300, 108)
        );
        assert_eq!(
            popup_position(a, (100, 100, 500, 500), (800, 800), 1.0),
            (100, 100)
        );
    }

    #[test]
    fn all_edges_at_fractional_dpi_on_offset_monitors_stay_in_work_area() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (l, t) in [(-2560, -1440), (-1920, 0), (1920, 300), (0, 0)] {
                let area = (l, t, l + 1920, t + 1040);
                let size = physical_size((392.0, 418.0), scale);
                let anchors = [
                    ClickAnchor {
                        point: (l + 1800, t + 1060),
                        icon: (l + 1780, t + 1040, l + 1820, t + 1080),
                    },
                    ClickAnchor {
                        point: (l + 500, t - 20),
                        icon: (l + 480, t - 40, l + 520, t),
                    },
                    ClickAnchor {
                        point: (l - 20, t + 500),
                        icon: (l - 40, t + 480, l, t + 520),
                    },
                    ClickAnchor {
                        point: (l + 1940, t + 500),
                        icon: (l + 1920, t + 480, l + 1960, t + 520),
                    },
                ];
                for a in anchors {
                    let (x, y) = popup_position(a, area, size, scale);
                    assert!(
                        x >= l && y >= t && x + size.0 <= area.2 && y + size.1 <= area.3,
                        "{a:?} {area:?} {scale} -> {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn missing_icon_rect_uses_click_point_instead_of_desktop_origin() {
        let a = ClickAnchor {
            point: (-500, 1060),
            icon: (0, 0, 0, 0),
        };
        assert_eq!(
            popup_position(a, (-1920, 0, 0, 1040), (392, 400), 1.25),
            (-696, 630)
        );
    }

    #[cfg(windows)]
    #[test]
    fn left_double_click_maps_to_show() {
        use tray_icon::{dpi, MouseButton, Rect, TrayIconEvent, TrayIconId};
        let event = TrayIconEvent::DoubleClick {
            id: TrayIconId::new("udm"),
            position: dpi::PhysicalPosition::new(1.0, 2.0),
            rect: Rect {
                position: dpi::PhysicalPosition::new(3.0, 4.0),
                size: dpi::PhysicalSize::new(5, 6),
            },
            button: MouseButton::Left,
        };
        assert_eq!(super::action_for_icon_event(&event), Some(TrayAction::Show));
    }

    #[cfg(windows)]
    #[test]
    fn right_double_click_stays_unmapped() {
        use tray_icon::{dpi, MouseButton, Rect, TrayIconEvent, TrayIconId};
        let event = TrayIconEvent::DoubleClick {
            id: TrayIconId::new("udm"),
            position: dpi::PhysicalPosition::new(1.0, 2.0),
            rect: Rect {
                position: dpi::PhysicalPosition::new(3.0, 4.0),
                size: dpi::PhysicalSize::new(5, 6),
            },
            button: MouseButton::Right,
        };
        assert_eq!(super::action_for_icon_event(&event), None);
    }

    #[cfg(windows)]
    #[test]
    fn button_releases_map_to_show_and_popup_with_exact_anchor() {
        use tray_icon::{dpi, MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};
        // Cino 22:23: left release shows the main window, right release
        // toggles the popup. Downs stay unmapped on both buttons.
        for button in [MouseButton::Left, MouseButton::Right] {
            for state in [MouseButtonState::Up, MouseButtonState::Down] {
                let event = TrayIconEvent::Click {
                    id: TrayIconId::new("udm"),
                    position: dpi::PhysicalPosition::new(-123.0, 1050.0),
                    rect: Rect {
                        position: dpi::PhysicalPosition::new(-140.0, 1040.0),
                        size: dpi::PhysicalSize::new(24, 40),
                    },
                    button,
                    button_state: state,
                };
                let expected = match (button, state) {
                    (MouseButton::Left, MouseButtonState::Up) => Some(TrayAction::Show),
                    (MouseButton::Right, MouseButtonState::Up) => {
                        Some(TrayAction::ClickPopup(ClickAnchor {
                            point: (-123, 1050),
                            icon: (-140, 1040, -116, 1080),
                        }))
                    }
                    _ => None,
                };
                assert_eq!(super::action_for_icon_event(&event), expected);
            }
        }
    }
}

#[cfg(all(test, windows))]
mod paired_release_tests {
    use super::*;
    use tray_icon::{dpi, MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};
    fn click(button: MouseButton, state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: TrayIconId::new("udm"),
            position: dpi::PhysicalPosition::new(12.0, 34.0),
            rect: Rect::default(),
            button,
            button_state: state,
        }
    }
    fn double() -> TrayIconEvent {
        TrayIconEvent::DoubleClick {
            id: TrayIconId::new("udm"),
            position: dpi::PhysicalPosition::new(12.0, 34.0),
            rect: Rect::default(),
            button: MouseButton::Left,
        }
    }
    #[test]
    fn double_click_release_across_polls_leaves_main_without_popover() {
        let mut mapper = IconEventMapper::default();
        let mut popup = false;
        let mut main = false;
        for event in [
            click(MouseButton::Left, MouseButtonState::Up),
            double(),
            click(MouseButton::Left, MouseButtonState::Up),
        ] {
            match mapper.map(&event) {
                Some(TrayAction::ClickPopup(_)) => popup = true,
                Some(TrayAction::Show) => {
                    popup = false;
                    main = true;
                }
                None => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(main && !popup);
        assert_eq!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Up)),
            Some(TrayAction::Show)
        );
    }
    #[test]
    fn right_click_and_new_left_click_are_not_swallowed() {
        let mut mapper = IconEventMapper::default();
        assert_eq!(mapper.map(&double()), Some(TrayAction::Show));
        assert!(matches!(
            mapper.map(&click(MouseButton::Right, MouseButtonState::Up)),
            Some(TrayAction::ClickPopup(_))
        ));
        // L4 r3: left button-down shows immediately; its paired
        // release is suppressed, a later fresh release still shows.
        assert_eq!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Down)),
            Some(TrayAction::Show)
        );
        assert_eq!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Up)),
            None
        );
        assert_eq!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Up)),
            Some(TrayAction::Show)
        );
    }
}

#[cfg(test)]
mod tray_art_tests {
    use super::{
        build_tray_rgba, icon_is_stale, select_frame_size, stand_rabbit, target_icon_px_for_dpi,
        TrayLook,
    };
    use cino_ui::tray::TrayArt;

    const PINK: [u8; 3] = [0xb8, 0x32, 0x68];

    fn art() -> TrayArt<'static> {
        TrayArt::parse(super::TRAY_BIN).expect("tray.bin parses")
    }

    /// The pixels no part of the default rabbit reaches.
    fn bare(size: usize, light: bool) -> Vec<bool> {
        let on = |ground: u8| {
            let mut tile = vec![ground; size * size * 4];
            stand_rabbit(&mut tile, size, 0, light).unwrap();
            tile
        };
        let (black, white) = (on(0), on(255));
        let clear = |i: usize| (0..3).all(|c| black[i * 4 + c] == 0 && white[i * 4 + c] == 255);
        (0..size * size).map(clear).collect()
    }

    fn luma(px: &[u8]) -> f32 {
        0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32
    }

    #[test]
    fn tray_bin_parses_with_all_sizes() {
        let sizes: Vec<u32> = art().sizes().map(|s| s as u32).collect();
        assert_eq!(sizes, super::TRAY_SIZES.to_vec());
        for size in super::TRAY_SIZES {
            let (rgba, w, h) = build_tray_rgba(size, TrayLook::default()).unwrap();
            assert_eq!((w, h), (size, size));
            assert_eq!(rgba.len(), (size * size * 4) as usize);
        }
    }

    #[test]
    fn frame_matches_taskbar_dpi() {
        for (dpi, size) in [(96, 16), (120, 20), (144, 24), (192, 32)] {
            assert_eq!(select_frame_size(target_icon_px_for_dpi(dpi)), size);
            let (_, w, _) =
                build_tray_rgba(target_icon_px_for_dpi(dpi), TrayLook::default()).unwrap();
            assert_eq!(w, size, "{dpi} dpi");
        }
    }

    #[test]
    fn light_taskbar_lightens_the_tile() {
        let frame = art().pick(32);
        let (night, day) = (bare(32, false), bare(32, true));
        let dark = build_tray_rgba(32, TrayLook::default()).unwrap().0;
        let light = build_tray_rgba(
            32,
            TrayLook {
                light: true,
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        let mut tile = 0;
        for i in 0..32 * 32 {
            let px = i * 4;
            if night[i] && day[i] && frame.rim[i] < 32 && dark[px + 3] == 255 {
                tile += 1;
                assert!(luma(&dark[px..px + 3]) < 50.0, "dark tile at {i}");
                assert!(luma(&light[px..px + 3]) > 200.0, "light tile at {i}");
            }
        }
        assert!(tile > 20, "tile {tile}");
    }

    /// Seven themes, seven rabbits, each readable on both tiles.
    #[test]
    fn every_theme_has_its_own_rabbit() {
        for light in [false, true] {
            let mut seen: Vec<Vec<u8>> = Vec::new();
            for theme in 0..usagi::config::THEME_NAMES.len() as i32 {
                let look = TrayLook {
                    light,
                    theme,
                    ..Default::default()
                };
                let rgba = build_tray_rgba(16, look).unwrap().0;
                let tile = if light { 236.0 } else { 24.0 };
                let clear = rgba
                    .chunks_exact(4)
                    .filter(|px| px[3] == 255 && (luma(px) - tile).abs() > 60.0)
                    .count();
                assert!(
                    clear >= 30,
                    "theme {theme}, light {light}: {clear} pixels stand out"
                );
                assert!(!seen.contains(&rgba), "theme {theme} looks like another");
                seen.push(rgba);
            }
        }
        // A theme that is not in the table gets UDM's own rabbit.
        let own = build_tray_rgba(24, TrayLook::default()).unwrap();
        let other = TrayLook {
            theme: 99,
            ..Default::default()
        };
        assert_eq!(build_tray_rgba(24, other).unwrap(), own);
    }

    #[test]
    fn activity_lights_rim_in_accent() {
        let frame = art().pick(32);
        for light in [false, true] {
            let idle = build_tray_rgba(
                32,
                TrayLook {
                    light,
                    ..Default::default()
                },
            )
            .unwrap()
            .0;
            let busy = build_tray_rgba(
                32,
                TrayLook {
                    light,
                    accent: Some(PINK),
                    ..Default::default()
                },
            )
            .unwrap()
            .0;
            let rim = (0..32 * 32)
                .filter(|&i| frame.rim[i] > 200 && frame.logo[i] == 0)
                .collect::<Vec<_>>();
            assert!(!rim.is_empty());
            for i in rim {
                let (r, g) = (busy[i * 4] as i32, busy[i * 4 + 1] as i32);
                assert!(
                    r - g > 80,
                    "busy rim at {i} not pink: {:?}",
                    &busy[i * 4..i * 4 + 3]
                );
                let (r, g) = (idle[i * 4] as i32, idle[i * 4 + 1] as i32);
                assert!(
                    (r - g).abs() < 30,
                    "idle rim at {i} tinted: {:?}",
                    &idle[i * 4..i * 4 + 3]
                );
            }
        }
    }

    #[test]
    fn update_arrow_has_a_head_and_stem_at_100_percent() {
        let coverage = [false, true].map(|light| {
            let (rgba, width, _) = build_tray_rgba(
                16,
                TrayLook {
                    light,
                    badge: true,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(width, 16);
            // Tip, two shoulders, and a continuous shaft inside the blue dot.
            [(12, 1), (11, 2), (12, 2), (13, 2), (12, 3), (12, 4)]
                .into_iter()
                .filter(|&(x, y)| {
                    let p = (y * 16 + x) * 4;
                    rgba[p + 3] == 255 && rgba[p..p + 3].iter().all(|&c| c > 230)
                })
                .count()
        });
        assert_eq!(coverage, [6, 6], "white arrow pixels on dark and light");
    }

    #[test]
    fn badge_is_drawn_on_both_taskbars() {
        for light in [false, true] {
            for size in [16, 24, 32] {
                let plain = build_tray_rgba(
                    size,
                    TrayLook {
                        light,
                        ..Default::default()
                    },
                )
                .unwrap()
                .0;
                let badged = build_tray_rgba(
                    size,
                    TrayLook {
                        light,
                        badge: true,
                        ..Default::default()
                    },
                )
                .unwrap()
                .0;
                let n = size as usize;
                // Top-right corner holds the blue dot with its white arrow,
                // cut out of the tile by a transparent gap.
                let corner = (0..n / 2).flat_map(|y| (n / 2..n).map(move |x| (y * n + x) * 4));
                let blue = corner
                    .clone()
                    .filter(|&p| {
                        badged[p + 3] == 255 && badged[p + 2] as i32 - badged[p] as i32 > 120
                    })
                    .count();
                let white = corner
                    .clone()
                    .filter(|&p| badged[p..p + 3].iter().all(|&c| c > 230) && badged[p + 3] == 255)
                    .count();
                let cut = corner
                    .filter(|&p| plain[p + 3] == 255 && badged[p + 3] < 64)
                    .count();
                assert!(blue >= 6, "{size}px light={light}: {blue} blue pixels");
                assert!(white >= 1, "{size}px light={light}: no white arrow");
                assert!(cut >= 3, "{size}px light={light}: {cut} cut-out pixels");
                assert_ne!(plain, badged);
            }
        }
    }

    #[test]
    fn light_tile_has_no_row_lines() {
        // 0.11.1 fits the dark tile with one straight line, so every tile
        // pixel (no rabbit) lands on Cino-UI's light ramp, mixed with the
        // light edge colour by the rim glow; the old per-row mean left
        // visible steps between rows.
        let (top, bottom) = cino_ui::tray::LIGHT_TILE;
        let edge = cino_ui::tray::LIGHT_EDGE;
        for size in [48usize, 64] {
            let frame = art().pick(size);
            let bare = bare(size, true);
            let light = build_tray_rgba(
                size as u32,
                TrayLook {
                    light: true,
                    ..Default::default()
                },
            )
            .unwrap()
            .0;
            // Per row: the sum and count of (got - want) over tile pixels.
            let mut rows = vec![(0f32, 0u32); size];
            for i in 0..size * size {
                // Skip the rabbit and a 1px ring round it.
                let (x, y) = ((i % size) as isize, (i / size) as isize);
                let near_rabbit = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (nx, ny) = (x + dx, y + dy);
                        (0..size as isize).contains(&nx)
                            && (0..size as isize).contains(&ny)
                            && !bare[ny as usize * size + nx as usize]
                    })
                });
                if near_rabbit || frame.rim[i] >= 32 || frame.rgba[i * 4 + 3] != 255 {
                    continue;
                }
                let t = (i / size) as f32 / (size - 1) as f32;
                let m = frame.rim[i] as f32 / 255.0;
                for k in 0..3 {
                    let ramp = top[k] as f32 + (bottom[k] as f32 - top[k] as f32) * t;
                    let want = ramp * (1.0 - m) + edge[k] as f32 * m;
                    let off = light[i * 4 + k] as f32 - want;
                    rows[i / size].0 += off;
                    rows[i / size].1 += 1;
                }
            }
            let checked: u32 = rows.iter().map(|r| r.1).sum();
            for (y, &(sum, n)) in rows.iter().enumerate() {
                if n >= 6 {
                    let mean = sum / n as f32;
                    assert!(
                        mean.abs() <= 2.0,
                        "{size}px row {y} sits {mean} off the ramp (a row line)"
                    );
                }
            }
            assert!(checked >= 10, "{size}px: only {checked} tile pixels");
        }
    }

    /// Evidence sheet for the PR: every look at 16/20/24/32 px on a dark
    /// and a light taskbar, blown up 4x. Writes tray-looks.png under
    /// UDM_TRAY_RENDER_DIR.
    #[test]
    #[ignore = "evidence generator: run explicitly with UDM_TRAY_RENDER_DIR set"]
    fn tray_look_sheet() {
        let Some(dir) = std::env::var_os("UDM_TRAY_RENDER_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        const K: usize = 4;
        const CELL: usize = 32 * K + 16;
        let on = |theme| TrayLook {
            theme,
            ..Default::default()
        };
        let looks = [
            on(0),
            on(1),
            on(2),
            on(3),
            on(4),
            on(5),
            on(6),
            on(7),
            TrayLook {
                accent: Some(PINK),
                ..Default::default()
            },
            TrayLook {
                accent: Some([0x09, 0x69, 0xda]),
                ..Default::default()
            },
            TrayLook {
                badge: true,
                ..Default::default()
            },
        ];
        let sizes = [16u32, 20, 24, 32];
        let (w, h) = (CELL * sizes.len() * looks.len(), CELL * 2);
        let mut sheet = vec![0u8; w * h * 3];
        for (row, light) in [false, true].into_iter().enumerate() {
            let bar: [u8; 3] = if light {
                [0xee, 0xee, 0xee]
            } else {
                [0x20, 0x20, 0x20]
            };
            for px in sheet[row * CELL * w * 3..(row + 1) * CELL * w * 3].chunks_exact_mut(3) {
                px.copy_from_slice(&bar);
            }
            for (li, look) in looks.iter().enumerate() {
                for (si, &size) in sizes.iter().enumerate() {
                    let (rgba, n, _) = build_tray_rgba(size, TrayLook { light, ..*look }).unwrap();
                    let n = n as usize;
                    let (ox, oy) = ((li * sizes.len() + si) * CELL + 8, row * CELL + 8);
                    for y in 0..n * K {
                        for x in 0..n * K {
                            let p = &rgba[((y / K) * n + x / K) * 4..][..4];
                            let a = p[3] as u32;
                            let o = ((oy + y) * w + ox + x) * 3;
                            for k in 0..3 {
                                sheet[o + k] =
                                    ((p[k] as u32 * a + bar[k] as u32 * (255 - a)) / 255) as u8;
                            }
                        }
                    }
                }
            }
        }
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            dir.join("tray-looks.png"),
            &sheet,
            w as u32,
            h as u32,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }

    #[test]
    fn tray_look_dedupes() {
        let idle = TrayLook::default();
        let busy = TrayLook {
            accent: Some(PINK),
            ..idle
        };
        assert!(icon_is_stale(None, 24, idle, 24));
        assert!(!icon_is_stale(Some(idle), 24, idle, 24));
        assert!(icon_is_stale(Some(idle), 24, busy, 24));
        assert!(icon_is_stale(Some(busy), 24, busy, 32));
        assert!(icon_is_stale(
            Some(idle),
            24,
            TrayLook {
                light: true,
                ..idle
            },
            24
        ));
    }
}
