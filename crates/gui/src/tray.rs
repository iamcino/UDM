//! Windows tray integration. Both button releases open the Slint popover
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

pub fn physical_size(logical: (f32, f32), scale: f32) -> (i32, i32) {
    (
        (logical.0 * scale).round() as i32,
        (logical.1 * scale).round() as i32,
    )
}

#[cfg(windows)]
pub fn action_for_icon_event(event: &tray_icon::TrayIconEvent) -> Option<TrayAction> {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left | MouseButton::Right,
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
                    self.suppress_left_release = false;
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
        update_badge: bool,
        icon_events: std::cell::RefCell<super::IconEventMapper>,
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

    impl Tray {
        pub fn new(vi: bool) -> Option<Tray> {
            let icon = load_icon()?;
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
                .with_tooltip("UDM - Universal Download Manager")
                .with_icon(icon)
                .build()
                .ok()?;
            tracing::info!(vi, "tray icon initialized");
            Some(Tray {
                _icon: icon_handle,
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
                update_badge: false,
                icon_events: Default::default(),
            })
        }

        /// Drain pending tray/menu events without blocking. Called from
        /// the GUI poll timer, so this runs on the event-loop thread.
        pub fn drain(&self) -> Vec<TrayAction> {
            let mut actions = Vec::new();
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
            self.summary_total.set_text(total);
            for (i, item) in self.summary_files.iter().enumerate() {
                item.set_text(files.get(i).map(String::as_str).unwrap_or(""));
            }
            let _ = self
                ._icon
                .set_tooltip(Some(tooltip.unwrap_or(DEFAULT_TOOLTIP)));
        }

        /// Swap the tray icon between the plain art and the green up-arrow
        /// variant that signals a held update candidate. Display-only: the
        /// badge is a pure function of durable state, recomputed by the GUI
        /// at launch, on every check completion and after apply. Identical
        /// state is a no-op, so callers may invoke it on every poll tick.
        pub fn set_update_badge(&mut self, on: bool) {
            if on == self.update_badge {
                return;
            }
            let icon = if on { load_icon_update() } else { load_icon() };
            let Some(icon) = icon else { return };
            if self._icon.set_icon(Some(icon)).is_ok() {
                self.update_badge = on;
            }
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

    fn icon_from_png(png: &[u8]) -> Option<Icon> {
        let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        let (width, height) = (img.width(), img.height());
        Icon::from_rgba(img.into_raw(), width, height).ok()
    }

    fn load_icon() -> Option<Icon> {
        icon_from_png(include_bytes!("../assets/tray/tray-32.png"))
    }

    /// The same 32 px art with a bright green up-arrow badge at the
    /// bottom-right, shown while a verified update candidate is held.
    fn load_icon_update() -> Option<Icon> {
        icon_from_png(include_bytes!("../assets/tray/tray-32-update.png"))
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
    }

    pub fn work_area_at(point: Option<(i32, i32)>) -> (i32, i32, i32, i32) {
        (0, 0, 1920, 1040)
    }

    pub fn set_menu_theme(_dark: bool) {}
}

pub use imp::{set_menu_theme, work_area_at, Tray};

/// Cursor fallback for non-tray surfaces such as the drop target.
pub fn cursor_work_area() -> (i32, i32, i32, i32) {
    work_area_at(None)
}

#[cfg(test)]
mod tests {
    use super::{after_show, physical_size, popup_position, ClickAnchor, ShownWindow, TrayAction};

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
    fn both_button_releases_preserve_exact_anchor_and_down_is_ignored() {
        use tray_icon::{dpi, MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};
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
                let expected = if state == MouseButtonState::Up {
                    Some(TrayAction::ClickPopup(ClickAnchor {
                        point: (-123, 1050),
                        icon: (-140, 1040, -116, 1080),
                    }))
                } else {
                    None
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
        assert!(matches!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Up)),
            Some(TrayAction::ClickPopup(_))
        ));
    }
    #[test]
    fn right_click_and_new_left_click_are_not_swallowed() {
        let mut mapper = IconEventMapper::default();
        assert_eq!(mapper.map(&double()), Some(TrayAction::Show));
        assert!(matches!(
            mapper.map(&click(MouseButton::Right, MouseButtonState::Up)),
            Some(TrayAction::ClickPopup(_))
        ));
        assert_eq!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Down)),
            None
        );
        assert!(matches!(
            mapper.map(&click(MouseButton::Left, MouseButtonState::Up)),
            Some(TrayAction::ClickPopup(_))
        ));
    }
}
