//! First visible frame in the theme color.
//!
//! RED-FIRST STUB: records the color and installs nothing, which is the
//! e8bdf4f behavior (no first-frame paint). The implementation replaces
//! this body; the tests below are the contract.

use std::cell::Cell;

/// Window class of every UDM Slint window (set by the backend hook).
pub const WINDOW_CLASS: &str = "UDM.Window";

thread_local! {
    static BACKGROUND: Cell<u32> = const { Cell::new(0x001e_1c1c) };
}

fn colorref(color: slint::Color) -> u32 {
    u32::from(color.red()) | (u32::from(color.green()) << 8) | (u32::from(color.blue()) << 16)
}

/// The theme window background the next first frame is painted with.
pub fn set_background(color: slint::Color) {
    BACKGROUND.with(|c| c.set(colorref(color)));
}

/// Arm the first-frame paint for UDM windows created on this thread.
pub fn install() {}

#[cfg(all(test, windows))]
mod tests {
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject, FillRect,
        GetPixel, SelectObject, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, HDC,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SendMessageW, ShowWindow,
        CS_HREDRAW, CS_VREDRAW, SW_HIDE, SW_SHOWNOACTIVATE, WM_ERASEBKGND,
        WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    };

    const MAGENTA: u32 = 0x00ff_00ff;

    thread_local! {
        static ERASES: RefCell<Vec<LRESULT>> = const { RefCell::new(Vec::new()) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Outermost subclass: records what the window answered to every
    /// real WM_ERASEBKGND (1 = background painted, 0 = left unpainted).
    unsafe extern "system" fn recorder(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        if msg == WM_ERASEBKGND {
            ERASES.with(|e| e.borrow_mut().push(result));
        }
        result
    }

    /// A class with winit's exact shape (winit 0.30.13
    /// platform_impl/windows/window.rs:1409-1423): CS_HREDRAW |
    /// CS_VREDRAW and NO background brush.
    fn register(class: &str) -> Vec<u16> {
        let name = wide(class);
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(std::ptr::null()),
                hIcon: 0,
                hCursor: 0,
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: name.as_ptr(),
                hIconSm: 0,
            };
            // A second registration (another test) fails harmlessly.
            RegisterClassExW(&wc);
        }
        name
    }

    fn create(class: &[u16]) -> HWND {
        let title = wide("first-frame fixture");
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                100,
                100,
                320,
                200,
                0,
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        assert_ne!(hwnd, 0, "fixture window not created");
        unsafe { SetWindowSubclass(hwnd, Some(recorder), 0x5eed, 0) };
        hwnd
    }

    /// Show the hidden window and return the answers to the real
    /// WM_ERASEBKGND messages ShowWindow sent.
    fn show(hwnd: HWND) -> Vec<LRESULT> {
        ERASES.with(|e| e.borrow_mut().clear());
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        ERASES.with(|e| e.borrow().clone())
    }

    /// Send WM_ERASEBKGND with a magenta memory DC; return the answer
    /// and the pixel the window left in it.
    fn erase_probe(hwnd: HWND) -> (LRESULT, u32) {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = 400;
            info.bmiHeader.biHeight = -300;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let dc: HDC = CreateCompatibleDC(0);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
            assert!(bitmap != 0, "probe bitmap");
            let old = SelectObject(dc, bitmap);
            let magenta = CreateSolidBrush(MAGENTA);
            let all = RECT {
                left: 0,
                top: 0,
                right: 400,
                bottom: 300,
            };
            FillRect(dc, &all, magenta);
            DeleteObject(magenta);
            let answer = SendMessageW(hwnd, WM_ERASEBKGND, dc as WPARAM, 0);
            let pixel = GetPixel(dc, 4, 4);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            (answer, pixel)
        }
    }

    fn rgb(r: u8, g: u8, b: u8) -> u32 {
        u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
    }

    /// The first frame of a UDM window is painted in the theme window
    /// background at ShowWindow, before any Slint present; after the
    /// first WM_PAINT the erase behavior is the untouched default; a
    /// re-show (tray Show) arms it again; foreign classes are untouched.
    #[test]
    fn first_erase_after_show_paints_the_theme_background() {
        super::install();
        let udm = register(super::WINDOW_CLASS);
        let other = register("UDM.FirstFrame.Foreign");
        for (theme, color) in [
            ("light", slint::Color::from_rgb_u8(0xec, 0xec, 0xf0)),
            ("dark", slint::Color::from_rgb_u8(0x1c, 0x1c, 0x1e)),
        ] {
            super::set_background(color);
            let want = rgb(color.red(), color.green(), color.blue());
            let hwnd = create(&udm);

            // An interactive desktop erases synchronously inside
            // ShowWindow (that erase is the first composed frame); a
            // non-interactive one (service session) defers it, and only
            // the armed-erase probe below can speak there.
            let during_show = show(hwnd);
            if during_show.is_empty() {
                eprintln!("{theme}: no show-time WM_ERASEBKGND (non-interactive desktop)");
            }
            assert!(
                during_show.iter().all(|r| *r == 1),
                "{theme}: show-time WM_ERASEBKGND left the surface unpainted \
                 (answers {during_show:?}; 0 = NULL class brush, the black first frame)"
            );
            let (answer, pixel) = erase_probe(hwnd);
            assert_eq!(
                (answer, pixel),
                (1, want),
                "{theme}: armed erase must paint Theme.window-bg {want:#08x}, got {pixel:#08x}"
            );

            // The first WM_PAINT disarms: steady-state erase is the default.
            unsafe { UpdateWindow(hwnd) };
            assert_eq!(
                erase_probe(hwnd),
                (0, MAGENTA),
                "{theme}: after the first paint erase must stay the default"
            );

            // Tray Show of a hidden window is a first frame again.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            let reshow = show(hwnd);
            assert!(
                (during_show.is_empty() || !reshow.is_empty()) && reshow.iter().all(|r| *r == 1),
                "{theme}: re-show erase answers {reshow:?}"
            );
            assert_eq!(erase_probe(hwnd), (1, want), "{theme}: re-show is armed");
            unsafe { DestroyWindow(hwnd) };

            let foreign = create(&other);
            let answers = show(foreign);
            assert!(
                answers.iter().all(|r| *r == 0),
                "{theme}: a non-UDM class must not be painted, answers {answers:?}"
            );
            unsafe { DestroyWindow(foreign) };
        }
    }
}
