//! The tabs, the search field and the settings button of the main window sit
//! in the caption strip. The kit's frame answers "caption" for that whole
//! strip, so Windows would drag the window instead of sending the clicks. This
//! subclass answers "client" for the parts that take clicks.

use std::cell::Cell;

/// The clickable parts, in logical pixels: the left group from the left edge
/// (from, to), the right group from the right edge (from, to), and the height
/// of the strip.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Parts {
    sides: [f32; 4],
    height: f32,
}

/// The top edge still resizes the window.
const EDGE: f32 = 6.0;

thread_local! {
    // The window, its layout and its messages share the UI thread.
    static PARTS: Cell<Parts> = Cell::default();
}

pub fn place(sides: [f32; 4], height: f32) {
    PARTS.with(|parts| parts.set(Parts { sides, height }));
}

/// `x` and `y` in the client area, `width` of it, all in logical pixels.
#[cfg_attr(not(windows), allow(dead_code))]
fn takes_clicks(parts: Parts, x: f32, y: f32, width: f32, maximized: bool) -> bool {
    let [left, left_end, right_end, right] = parts.sides;
    let edge = if maximized { 0.0 } else { EDGE };
    let from_right = width - x;
    (edge..parts.height).contains(&y)
        && ((left..left_end).contains(&x) || (right_end..right).contains(&from_right))
}

/// Puts the answer in front of the kit's. Windows asks the subclass that was
/// added last first, and adding it again changes nothing.
#[cfg(windows)]
pub fn install(hwnd: isize) {
    // SAFETY: called on the UI thread, which owns the window.
    unsafe { imp::SetWindowSubclass(hwnd, Some(imp::caption_proc), imp::SUBCLASS_ID, 0) };
}

#[cfg(not(windows))]
pub fn install(_hwnd: isize) {}

#[cfg(windows)]
mod imp {
    use super::{takes_clicks, PARTS};
    use std::cell::Cell;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    pub use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, IsZoomed, HTCLIENT, WM_NCDESTROY, WM_NCHITTEST,
    };

    pub const SUBCLASS_ID: usize = 0x00f1_ca9b;

    fn over_a_control(hwnd: HWND, lparam: LPARAM) -> bool {
        // Signed: a monitor to the left has negative coordinates.
        let mut at = POINT {
            x: i32::from(lparam as u16 as i16),
            y: i32::from((lparam >> 16) as u16 as i16),
        };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: both structures outlive the calls that fill them.
        let (known, dpi, maximized) = unsafe {
            (
                ScreenToClient(hwnd, &mut at) != 0 && GetClientRect(hwnd, &mut rect) != 0,
                GetDpiForWindow(hwnd),
                IsZoomed(hwnd) != 0,
            )
        };
        let logical = |v: i32| v as f32 * 96.0 / dpi.max(1) as f32;
        known
            && takes_clicks(
                PARTS.with(Cell::get),
                logical(at.x),
                logical(at.y),
                logical(rect.right),
                maximized,
            )
    }

    pub unsafe extern "system" fn caption_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        match msg {
            WM_NCHITTEST if over_a_control(hwnd, lparam) => return HTCLIENT as LRESULT,
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(caption_proc), SUBCLASS_ID);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_buttons_take_clicks_and_the_rest_drags() {
        let parts = Parts {
            sides: [12.0, 400.0, 146.0, 230.0],
            height: 44.0,
        };
        let at = |x, y| takes_clicks(parts, x, y, 1120.0, false);
        assert!(at(12.0, 20.0) && at(399.0, 20.0));
        assert!(!at(400.0, 20.0), "between the groups");
        assert!(at(1120.0 - 200.0, 20.0), "search and settings");
        assert!(!at(1120.0 - 100.0, 20.0), "the window's own buttons");
        assert!(!at(50.0, 44.0), "below the strip");
        assert!(!at(50.0, 3.0), "the edge that resizes");
        assert!(takes_clicks(parts, 50.0, 3.0, 1120.0, true));
    }

    #[test]
    fn nothing_takes_clicks_before_the_first_layout() {
        assert!(!takes_clicks(Parts::default(), 0.0, 10.0, 1120.0, false));
    }
}
