//! Real-window frames of the main window: the production component on the
//! winit backend with the production kit frame, captured by window handle
//! through PrintWindow. Sample rows only: no engine, tray or registry access,
//! so it can run beside an installed UDM without touching its autostart entry
//! or browser registration.
//!
//! Needs an interactive session and the main thread:
//! `UDM_REAL_WINDOW_DIR=<dir> UDM-<hash>.exe --ignored --exact
//! real_window_tests::real_window_frames --test-threads=1`
use crate::mainwin_redesign_tests::{fill, samples, ACCENTS};
use crate::AppWindow;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition, LogicalSize};
use std::{cell::RefCell, fmt::Write, path::PathBuf, rc::Rc, time::Duration};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, HDC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, PW_RENDERFULLCONTENT,
};

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> i32;
}

struct Shot {
    name: String,
    language: i32,
    theme: i32,
    accent: i32,
    size: (f32, f32),
    /// Pointer position, measured from the right edge when negative.
    hover: Option<(f32, f32)>,
}

fn shots() -> Vec<Shot> {
    let mut out = Vec::new();
    for (theme, t) in [(0, "dark"), (1, "light")] {
        let mut add = |name: String, language, accent, size, hover| {
            out.push(Shot {
                name,
                language,
                theme,
                accent,
                size,
                hover,
            })
        };
        let full = (1280.0, 760.0);
        for (accent, a) in ["blue", "green", "orange", "pink", "purple"]
            .iter()
            .enumerate()
        {
            add(format!("main-{t}-en-{a}"), 0, accent as i32, full, None);
        }
        add(format!("main-{t}-vi-blue"), 1, 0, full, None);
        add(format!("main-{t}-en-800"), 0, 0, (800.0, 460.0), None);
        // First row: its middle sits at y=275 under the control card and header.
        for (name, at) in [
            ("action-open", (-138.0, 275.0)),
            ("action-folder", (-86.0, 275.0)),
            ("action-recycle", (-50.0, 275.0)),
            ("sidebar-active", (80.0, 186.0)),
        ] {
            add(format!("hover-{name}-{t}"), 0, 0, full, Some(at));
        }
    }
    out
}

/// Put the pointer where the shot wants it, or on empty table space.
fn point(ui: &AppWindow, s: &Shot) {
    let (x, y) = s.hover.unwrap_or((700.0, 700.0));
    let x = if x < 0.0 { s.size.0 + x } else { x };
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(x, y),
    });
}

/// The window as DWM composes it, as RGB.
fn print_window(hwnd: HWND) -> (Vec<u8>, u32, u32) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        assert_ne!(GetWindowRect(hwnd, &mut r), 0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        assert!(w > 0 && h > 0, "zero window rect");
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(0);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
        assert!(bitmap != 0 && !bits.is_null());
        let old = SelectObject(dc, bitmap);
        let ok = PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT);
        let raw = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let rgb = raw
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        assert_ne!(ok, 0, "PrintWindow failed");
        (rgb, w as u32, h as u32)
    }
}

#[test]
#[ignore = "opens a real window; needs an interactive session"]
fn real_window_frames() {
    let dir = PathBuf::from(std::env::var_os("UDM_REAL_WINDOW_DIR").expect("UDM_REAL_WINDOW_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    crate::kit_frame::select_backend(false);
    let ui = AppWindow::new().unwrap();
    fill(&ui, 0, 0, samples());
    ui.set_chrome_active(true);
    let _frame = crate::kit_frame::bind(
        &ui,
        crate::kit_frame::FrameSpec::main_window(),
        |ui, frame| {
            ui.set_window_maximized(frame.maximized);
            ui.set_frame(frame);
        },
    );

    let shots = shots();
    let total = shots.len();
    let manifest = Rc::new(RefCell::new(String::new()));
    let (weak, log, out) = (ui.as_weak(), manifest.clone(), dir.clone());
    let (mut index, mut tries) = (0, 0);
    let mut last: Option<Vec<u8>> = None;
    let mut rest = Vec::new();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(1000),
        move || {
            let ui = weak.unwrap();
            if index == shots.len() {
                let _ = slint::quit_event_loop();
                return;
            }
            let s = &shots[index];
            tries += 1;
            assert!(tries < 12, "{}: frame never settled", s.name);
            if tries == 1 {
                let mut rows = samples();
                rows[1].selected = true;
                fill(&ui, s.language, s.theme, rows);
                ui.set_selected_count(1);
                ui.set_selected_size("6.2 GiB".into());
                ui.set_can_strip_pause(true);
                ui.set_can_strip_cancel(true);
                ui.set_accent_index(s.accent);
                ui.invoke_apply_native_theme();
                ui.window().set_size(LogicalSize::new(s.size.0, s.size.1));
                return;
            }
            if tries == 2 {
                // One tick later, so the new size is laid out under the pointer.
                point(&ui, s);
                return;
            }
            let hwnd = crate::win32_theme::hwnd_of(ui.window());
            let mut cloaked = 0u32;
            unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    &mut cloaked as *mut u32 as *mut _,
                    4,
                );
            }
            assert!(
                crate::win32_theme::is_window_visible(hwnd)
                    && !crate::win32_theme::is_iconic(hwnd)
                    && cloaked == 0,
                "window hidden, minimized or cloaked"
            );
            // Settled means two equal captures one second apart.
            let (rgb, w, h) = print_window(hwnd);
            if last.as_ref() != Some(&rgb) {
                last = Some(rgb);
                return;
            }
            let scale = crate::win32_theme::dpi_scale(hwnd);
            assert!(
                (w as f32 - s.size.0 * scale).abs() <= 2.0
                    && (h as f32 - s.size.1 * scale).abs() <= 2.0,
                "{}: captured {w}x{h} at scale {scale}",
                s.name
            );
            // The chosen accent is on screen and no other accent is.
            let count = |c: (u8, u8, u8)| {
                rgb.chunks_exact(3)
                    .filter(|p| (p[0], p[1], p[2]) == c)
                    .count()
            };
            let counts: Vec<usize> = ACCENTS.iter().map(|c| count(*c)).collect();
            for (i, n) in counts.iter().enumerate() {
                if i as i32 == s.accent {
                    assert!(*n > 1500, "{}: accent missing, {counts:?}", s.name);
                } else {
                    assert!(*n < 60, "{}: old accent on screen, {counts:?}", s.name);
                }
            }
            // Accent blue, English, full size comes first in each theme.
            if s.hover.is_some() && rgb == rest {
                // A real mouse event replaces the injected pointer. Say where
                // the real one is and point again; `tries` bounds the loop.
                let mut at = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut at) };
                eprintln!("{}: no hover, OS cursor at {},{}", s.name, at.x, at.y);
                point(&ui, s);
                last = None;
                return;
            }
            if s.accent == 0 && s.language == 0 && s.hover.is_none() && s.size.0 == 1280.0 {
                rest = rgb.clone();
            }
            let file = format!("{}.png", s.name);
            image::save_buffer(out.join(&file), &rgb, w, h, image::ColorType::Rgb8).unwrap();
            writeln!(
                log.borrow_mut(),
                "{file} hwnd={hwnd:#x} px={w}x{h} scale={scale} accent_px={counts:?} ticks={tries}"
            )
            .unwrap();
            index += 1;
            tries = 0;
            last = None;
        },
    );
    ui.show().unwrap();
    slint::run_event_loop_until_quit().unwrap();
    ui.hide().unwrap();
    let manifest = manifest.borrow();
    assert_eq!(manifest.lines().count(), total);
    std::fs::write(dir.join("frames.txt"), manifest.as_str()).unwrap();
}
