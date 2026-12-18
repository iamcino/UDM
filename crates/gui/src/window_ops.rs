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

/// Wire the four chrome callbacks every frameless dialog exposes and
/// bind the window to the kit native frame (W4). The close callback
/// stays window-specific because each surface owns a different
/// close/confirm path. The binding timer is kept in Gui::frame_timers.
#[macro_export]
macro_rules! wire_frameless_chrome_ops {
    ($window:expr, $gui:expr) => {{
        let (family, frosted) = $gui
            .ui
            .upgrade()
            .map(|ui| (ui.get_theme_family(), ui.get_theme_frosted()))
            .unwrap_or((0, false));
        let frame_timer = $crate::kit_frame::bind(
            &$window,
            $crate::kit_frame::FrameSpec::dialog_with_backdrop(family, frosted),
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
        let (family, frosted) = $gui
            .ui
            .upgrade()
            .map(|ui| (ui.get_theme_family(), ui.get_theme_frosted()))
            .unwrap_or((0, false));
        let frame_timer = $crate::kit_frame::bind(
            &$window,
            $crate::kit_frame::FrameSpec::fixed_dialog_with_backdrop(family, frosted),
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
