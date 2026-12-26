//! Shared winit window operations for the frameless cino-ui chrome.
//! Edge numbers are the cino-ui ResizeFrame contract:
//! 0 top, 1 bottom, 2 left, 3 right, 4 top-left, 5 top-right,
//! 6 bottom-left, 7 bottom-right.

use slint::winit_030::winit::window::ResizeDirection;
use slint::winit_030::WinitWindowAccessor;

pub fn drag(window: &slint::Window) {
    let _ = window.with_winit_window(|winit| {
        let _ = winit.drag_window();
    });
}

pub fn resize(window: &slint::Window, edge: i32) {
    let direction = match edge {
        0 => ResizeDirection::North,
        1 => ResizeDirection::South,
        2 => ResizeDirection::West,
        3 => ResizeDirection::East,
        4 => ResizeDirection::NorthWest,
        5 => ResizeDirection::NorthEast,
        6 => ResizeDirection::SouthWest,
        _ => ResizeDirection::SouthEast,
    };
    let _ = window.with_winit_window(|winit| {
        let _ = winit.drag_resize_window(direction);
    });
}

pub fn minimize(window: &slint::Window) {
    window.set_minimized(true);
}

pub fn toggle_maximize(window: &slint::Window) {
    let hwnd = crate::win32_theme::hwnd_of(window);
    let maximized = hwnd != 0 && crate::win32_theme::is_zoomed(hwnd);
    window.set_maximized(!maximized);
}

/// The main window's preferred and smallest size (ui/app.slint), at 100%.
#[cfg(any(windows, test))]
const MAIN_SIZE: (f32, f32) = (1120.0, 680.0);
#[cfg(any(windows, test))]
const MAIN_MIN: (f32, f32) = (1060.0, 600.0);
/// Free space kept round a window that had to shrink.
#[cfg(any(windows, test))]
const EDGE: f32 = 8.0;
/// Windows opens each new window a step further down and to the right. With
/// less room than this it can end up behind the taskbar.
#[cfg(any(windows, test))]
const CASCADE: f32 = 120.0;

/// Size (at 100%) and position (in pixels) for the first show of the main
/// window in the work area `(left, top, right, bottom)`, or `None` when the
/// screen has room to spare and Windows may place it.
#[cfg(any(windows, test))]
fn first_placement(area: (i32, i32, i32, i32), scale: f32) -> Option<((f32, f32), (i32, i32))> {
    let (left, top, right, bottom) = area;
    let room = ((right - left) as f32 / scale, (bottom - top) as f32 / scale);
    if room.0 >= MAIN_SIZE.0 + CASCADE && room.1 >= MAIN_SIZE.1 + CASCADE {
        return None;
    }
    let size = (
        MAIN_SIZE.0.min(room.0 - 2.0 * EDGE).max(MAIN_MIN.0),
        MAIN_SIZE.1.min(room.1 - 2.0 * EDGE).max(MAIN_MIN.1),
    );
    // Centred; on a screen smaller than the smallest size, the title bar
    // stays in view.
    let start =
        |from: i32, room: f32, size: f32| from + ((room - size).max(0.0) / 2.0 * scale) as i32;
    Some((
        size,
        (start(left, room.0, size.0), start(top, room.1, size.1)),
    ))
}

/// Before its first show, make the main window fit the main screen. At 150%
/// on a Full HD screen the preferred size is taller than the space above
/// the taskbar.
pub fn fit_main_window(window: &slint::Window) {
    #[cfg(windows)]
    {
        let scale = crate::tray::taskbar_dpi() as f32 / 96.0;
        let area = crate::tray::work_area_at(Some((0, 0)));
        if let Some(((w, h), (x, y))) = first_placement(area, scale) {
            window.set_size(slint::LogicalSize::new(w, h));
            window.set_position(slint::PhysicalPosition::new(x, y));
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Before its first show, put a window of a fixed size (logical pixels) in the
/// middle of the main screen.
pub fn centre_on_screen(window: &slint::Window, size: (f32, f32)) {
    #[cfg(windows)]
    {
        let scale = crate::tray::taskbar_dpi() as f32 / 96.0;
        let (left, top, right, bottom) = crate::tray::work_area_at(Some((0, 0)));
        let middle =
            |from: i32, to: i32, size: f32| from + ((to - from) - (size * scale) as i32).max(0) / 2;
        window.set_position(slint::PhysicalPosition::new(
            middle(left, right, size.0),
            middle(top, bottom, size.1),
        ));
    }
    #[cfg(not(windows))]
    let _ = (window, size);
}

/// Wire the four chrome callbacks every frameless dialog exposes and
/// bind the window to the kit native frame (W4). The close callback
/// stays window-specific because each surface owns a different
/// close/confirm path. The binding timer is kept in Gui::frame_timers.
#[macro_export]
macro_rules! wire_frameless_chrome_ops {
    ($window:expr, $gui:expr) => {{
        let family = $gui
            .ui
            .upgrade()
            .map(|ui| ui.get_theme_family())
            .unwrap_or(0);
        let frame_timer = $crate::kit_frame::bind(
            &$window,
            $crate::kit_frame::FrameSpec::dialog_with_backdrop(family),
            |window, frame| {
                window.set_window_maximized(frame.maximized);
                window.set_frame(frame);
            },
        );
        $gui.frame_timers.borrow_mut().push(frame_timer);
        let weak = $window.as_weak();
        $window.on_chrome_minimize(move || {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::minimize(window.window());
            }
        });
        let weak = $window.as_weak();
        $window.on_chrome_toggle_maximize(move || {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::toggle_maximize(window.window());
                let hwnd = $crate::win32_theme::hwnd_of(window.window());
                if hwnd != 0 {
                    window.set_window_maximized($crate::win32_theme::is_zoomed(hwnd));
                }
            }
        });
        let weak = $window.as_weak();
        $window.on_chrome_drag(move || {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::drag(window.window());
            }
        });
        let weak = $window.as_weak();
        $window.on_chrome_resize(move |edge| {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::resize(window.window(), edge);
            }
        });
    }};
}

/// Fixed-size form dialog wiring (Browser download, QuickAdd): same
/// chrome callbacks as `wire_frameless_chrome_ops!` except maximize
/// and resize are no-ops, the frame spec drops both affordances, and
/// a poll timer strips WS_THICKFRAME/WS_MAXIMIZEBOX after kit install
/// ORs WS_OVERLAPPEDWINDOW in (the timer then only reads the style).
#[macro_export]
macro_rules! wire_fixed_dialog_chrome_ops {
    ($window:expr, $gui:expr) => {{
        let family = $gui
            .ui
            .upgrade()
            .map(|ui| ui.get_theme_family())
            .unwrap_or(0);
        let frame_timer = $crate::kit_frame::bind(
            &$window,
            $crate::kit_frame::FrameSpec::fixed_dialog_with_backdrop(family),
            |window, frame| {
                window.set_window_maximized(frame.maximized);
                window.set_frame(frame);
            },
        );
        $gui.frame_timers.borrow_mut().push(frame_timer);
        let weak = $window.as_weak();
        let style_timer = slint::Timer::default();
        style_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(100),
            move || {
                if let Some(window) = weak.upgrade() {
                    let hwnd = $crate::win32_theme::hwnd_of(window.window());
                    $crate::win32_theme::enforce_fixed_dialog_style(hwnd);
                }
            },
        );
        $gui.frame_timers.borrow_mut().push(style_timer);
        let weak = $window.as_weak();
        $window.on_chrome_minimize(move || {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::minimize(window.window());
            }
        });
        $window.on_chrome_toggle_maximize(|| {});
        let weak = $window.as_weak();
        $window.on_chrome_drag(move || {
            if let Some(window) = weak.upgrade() {
                $crate::window_ops::drag(window.window());
            }
        });
        $window.on_chrome_resize(|_| {});
    }};
}

#[cfg(test)]
mod placement_tests {
    use super::{first_placement, MAIN_MIN, MAIN_SIZE};

    #[test]
    fn sizes_match_the_main_window() {
        let source = include_str!("../ui/app.slint");
        for (name, px) in [
            ("preferred-width", MAIN_SIZE.0),
            ("preferred-height", MAIN_SIZE.1),
            ("min-width", MAIN_MIN.0),
            ("min-height", MAIN_MIN.1),
        ] {
            assert!(source.contains(&format!("{name}: {px}px;")), "{name}");
        }
    }

    #[test]
    fn a_roomy_screen_is_left_to_windows() {
        assert_eq!(first_placement((0, 0, 1920, 1032), 1.0), None);
        assert_eq!(first_placement((0, 0, 2560, 1368), 1.5), None);
        assert_eq!(first_placement((0, 0, 3840, 2088), 1.5), None);
    }

    #[test]
    fn a_full_hd_screen_at_150_percent_shows_the_whole_window() {
        let area = (0, 0, 1920, 1008);
        let ((w, h), (x, y)) = first_placement(area, 1.5).unwrap();
        assert_eq!((w, h), (1120.0, 656.0));
        assert_eq!((x, y), (120, 12));
        assert!(y + (h * 1.5) as i32 <= area.3);
    }

    #[test]
    fn a_tight_screen_keeps_the_size_and_centres() {
        // 1366 x 768 at 100%: it fits, but not a step further down.
        let (size, (x, y)) = first_placement((0, 0, 1366, 720), 1.0).unwrap();
        assert_eq!(size, MAIN_SIZE);
        assert_eq!((x, y), (123, 20));
    }

    #[test]
    fn a_screen_below_the_smallest_size_keeps_the_title_bar_in_view() {
        // Taskbar on the left and top: the area does not start at 0, 0.
        let (size, at) = first_placement((60, 40, 1366, 768), 1.5).unwrap();
        assert_eq!(size, MAIN_MIN);
        assert_eq!(at, (60, 40));
    }
}
