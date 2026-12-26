//! W4: every UDM window runs on the kit-defined window frame
//! (cino-ui 0.6.0 from crates.io, O-2).
//!
//! Caption windows (main + dialogs) bind through
//! `cino_ui::windows::bind_frame`: WS_OVERLAPPEDWINDOW is retained, a
//! subclass answers WM_NCHITTEST with real HT codes (HTCAPTION drag,
//! HTMAXBUTTON Snap Layouts, resize edges/corners), and backdrop/border/
//! blur are off. Corners use `CornerMode::Auto`: on Windows 11 with a
//! hardware GPU DWM rounds them smoothly (with its shadow); elsewhere
//! the round-rect window region cuts the 8 DIP corners (O-1). The
//! painted caption strip only paints; its hover/pressed/maximized/
//! active state arrives through the generated `WindowFrame` property
//! this module writes.
//!
//! Non-caption surfaces (tray popup) take
//! `apply_chrome_when_ready`: the same region/backdrop/border
//! treatment without caption semantics or a style change.
//!
//! Off Windows both paths are inert and the painted strip keeps its
//! callback fallback (`WindowFrame.native == false`).

/// Caption geometry for one window, in logical pixels. Must match the
/// painted strip in the .slint scene (strip height, 46px buttons).
pub struct FrameSpec {
    pub caption_height: i32,
    pub minimize: bool,
    pub maximize: bool,
    pub resizable: bool,
    /// Interactive rectangles inside the caption strip (menus), as
    /// `[left, top, right, bottom]` logical pixels.
    pub exclusions: Vec<[i32; 4]>,
    #[cfg(windows)]
    pub backdrop: cino_ui::windows::BackdropMode,
}

impl FrameSpec {
    /// Main window: kit `CAPTION_STRIP_HEIGHT` (44px) strip across the
    /// full window width (`AppLayout` / `TitleBar`). The menu bar sits
    /// below the strip. The one interactive rectangle in the strip is
    /// the brand row (logo + "UDM", goes home) at the top of the
    /// sidebar; it must match `SidebarBrandRow` in app.slint
    /// (x 12, y 4, 120 x 36).
    #[cfg(test)]
    pub fn main_window() -> Self {
        Self::main_window_with_backdrop(0)
    }

    /// Main window with the initial Windows 11 backdrop pre-configured so
    /// `bind_frame` attaches ClearGlass/Acrylic on the very first HWND bind
    /// instead of flashing an unblurred transparent frame.
    pub fn main_window_with_backdrop(family: i32) -> Self {
        #[cfg(not(windows))]
        let _ = family;
        Self {
            caption_height: cino_ui::layout::CAPTION_STRIP_HEIGHT,
            minimize: true,
            maximize: true,
            resizable: true,
            // The kit takes the whole strip for dragging; caption.rs keeps the
            // tabs and buttons in it clickable.
            exclusions: Vec::new(),
            #[cfg(windows)]
            backdrop: backdrop_for(family),
        }
    }

    /// Dialog windows: 32px ChromeOverlay strip, no menu exclusions.
    pub fn dialog() -> Self {
        Self {
            caption_height: 32,
            minimize: true,
            maximize: true,
            resizable: true,
            exclusions: Vec::new(),
            #[cfg(windows)]
            backdrop: cino_ui::windows::BackdropMode::None,
        }
    }

    /// Resizable dialog configured with the active theme's initial DWM backdrop.
    pub fn dialog_with_backdrop(family: i32) -> Self {
        #[cfg(not(windows))]
        let _ = family;
        Self {
            #[cfg(windows)]
            backdrop: backdrop_for(family),
            ..Self::dialog()
        }
    }

    /// Fixed-size form dialogs (Browser download, QuickAdd; owner
    /// report 2026-12-15): no maximize button, no resize edges. The
    /// kit hit test honors these flags, but kit install still ORs
    /// WS_OVERLAPPEDWINDOW into the style, so the caller also strips
    /// WS_THICKFRAME/WS_MAXIMIZEBOX (win32_theme) - sysmenu Maximize
    /// and Win+Up read the style bits, not the hit test.
    pub fn fixed_dialog() -> Self {
        Self {
            caption_height: 32,
            minimize: true,
            maximize: false,
            resizable: false,
            exclusions: Vec::new(),
            #[cfg(windows)]
            backdrop: cino_ui::windows::BackdropMode::None,
        }
    }

    /// Fixed-size dialog configured with the active theme's initial DWM backdrop.
    pub fn fixed_dialog_with_backdrop(family: i32) -> Self {
        #[cfg(not(windows))]
        let _ = family;
        Self {
            #[cfg(windows)]
            backdrop: backdrop_for(family),
            ..Self::fixed_dialog()
        }
    }
}

/// The generated Slint `WindowFrame` value for a spec before/without a
/// native binding (non-Windows, or the first paint on Windows).
fn frame_value(
    spec: &FrameSpec,
    native: bool,
    active: bool,
    maximized: bool,
    hover: i32,
    pressed: i32,
    smooth: bool,
) -> crate::WindowFrame {
    crate::WindowFrame {
        native,
        active,
        maximized,
        resizable: spec.resizable,
        minimize: spec.minimize,
        maximize: spec.maximize,
        radius: 8.0,
        caption_height: spec.caption_height as f32,
        button_width: 46.0,
        // 0 = buttons span the whole caption strip (the 0.4 behavior).
        button_height: 0.0,
        hover_hit: hover,
        pressed_hit: pressed,
        smooth,
    }
}

/// Bind one caption window to the kit native frame. `apply` writes the
/// frame state into the component (and any mirrored flags). The
/// returned timer must be kept alive for the window's lifetime; the
/// caller stores it with the session (Gui::frame_timers).
pub fn bind<C>(
    ui: &C,
    spec: FrameSpec,
    mut apply: impl FnMut(&C, crate::WindowFrame) + 'static,
) -> slint::Timer
where
    C: slint::ComponentHandle + 'static,
{
    apply(ui, frame_value(&spec, false, true, false, 0, 0, false));
    #[cfg(windows)]
    {
        let config = cino_ui::windows::FrameConfig {
            radius: 8,
            caption_height: spec.caption_height,
            button_width: 46,
            minimize: spec.minimize,
            maximize: spec.maximize,
            resizable: spec.resizable,
            exclusions: spec.exclusions.clone(),
            // Smooth DWM corners (anti-aliased, Windows 11 shadow) on
            // Windows 11 with a hardware GPU; the GDI region elsewhere
            // (Windows 10, VMs, the basic display driver).
            corners: cino_ui::windows::CornerMode::Auto,
            backdrop: spec.backdrop,
            ..Default::default()
        };
        cino_ui::windows::bind_frame(ui, config, move |ui, _config, state| {
            apply(
                ui,
                frame_value(
                    &spec,
                    state.native,
                    state.active,
                    state.maximized,
                    state.hover_hit,
                    state.pressed_hit,
                    state.smooth,
                ),
            );
        })
    }
    #[cfg(not(windows))]
    {
        let _ = &spec;
        slint::Timer::default()
    }
}

/// Region/backdrop/border chrome for a non-caption surface (popup).
/// Call after `show()`; the kit retries until the HWND
/// exists. No DWM shadow: backdrop none, border color none, blur off,
/// corners cut by the kit region.
pub fn apply_surface_chrome<C>(ui: &C)
where
    C: slint::ComponentHandle + 'static,
{
    #[cfg(windows)]
    cino_ui::windows::apply_chrome_when_ready(ui);
    #[cfg(not(windows))]
    let _ = ui;
}

/// The `ICON` resource id in packaging/windows/udm.rc, for the season.
#[cfg(windows)]
fn icon_resource() -> u16 {
    if crate::season::christmas() {
        env!("UDM_CHRISTMAS_ICON").parse().unwrap_or(4)
    } else {
        3
    }
}
/// Icon sizes at 100%: the title bar and Alt+Tab, and the taskbar button.
#[cfg(any(windows, test))]
const TITLE_ICON_DIP: u32 = 16;
#[cfg(any(windows, test))]
const TASKBAR_ICON_DIP: u32 = 24;

#[cfg(any(windows, test))]
fn icon_px(dip: u32, dpi: u32) -> u32 {
    (dip * dpi.max(96) + 48) / 96
}

/// The app icon at the size Windows shows it. A Slint `icon:` image reaches
/// Windows as one 256 px picture, which it then shrinks roughly: the taskbar
/// button looked jagged. icon.ico has a frame drawn for each size.
#[cfg(windows)]
fn exe_icon(dip: u32) -> Option<slint::winit_030::winit::window::Icon> {
    use slint::winit_030::winit::{
        dpi::PhysicalSize, platform::windows::IconExtWindows, window::Icon,
    };
    let px = icon_px(dip, crate::tray::taskbar_dpi());
    Icon::from_resource(icon_resource(), Some(PhysicalSize::new(px, px))).ok()
}

/// UDM's icon on a window that is about to be made.
#[cfg(windows)]
pub fn with_icons(
    attrs: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
    use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows as _;
    attrs
        .with_window_icon(exe_icon(TITLE_ICON_DIP))
        .with_taskbar_icon(exe_icon(TASKBAR_ICON_DIP))
}

/// What [`select_backend`] gives every window, for the main window when Slint has
/// made it anew: that one comes without.
pub fn dress_again(window: &slint::Window) {
    #[cfg(windows)]
    {
        use slint::winit_030::winit::platform::windows::{CornerPreference, WindowExtWindows as _};
        use slint::winit_030::WinitWindowAccessor as _;
        window.with_winit_window(|w| {
            w.set_corner_preference(CornerPreference::Round);
            w.set_window_icon(exe_icon(TITLE_ICON_DIP));
            w.set_taskbar_icon(exe_icon(TASKBAR_ICON_DIP));
        });
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Select the winit backend with the round corner preference at HWND
/// creation. Must run before the first Slint component is created.
///
/// Same hook as `cino_ui::windows::select_backend` plus the UDM window
/// class, which `first_frame` (installed here, on the UI thread, before
/// any window exists) paints in the theme color at the first show.
pub fn select_backend() {
    #[cfg(windows)]
    {
        use slint::winit_030::winit::platform::windows::{
            CornerPreference, WindowAttributesExtWindows,
        };
        crate::first_frame::install();
        let selected = select_renderer(|| {
            slint::BackendSelector::new().with_winit_window_attributes_hook(|attrs| {
                with_icons(attrs.with_corner_preference(CornerPreference::Round))
                    .with_class_name(crate::first_frame::WINDOW_CLASS)
            })
        });
        match selected {
            Ok(()) => tracing::info!(
                cpu = CPU_DRAWS.load(std::sync::atomic::Ordering::Relaxed),
                "renderer chosen"
            ),
            Err(error) => tracing::warn!(%error, "cannot choose a renderer"),
        }
    }
}

#[cfg(windows)]
static CPU_DRAWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The graphics card draws, through Direct3D 12. It is started here, so that a PC
/// without one, or with a driver that does not start, gets the CPU instead of an
/// empty window. Whoever sets `SLINT_BACKEND` gets what they name.
#[cfg(windows)]
pub fn select_renderer(
    backend: impl Fn() -> slint::BackendSelector,
) -> Result<(), slint::PlatformError> {
    use std::sync::atomic::Ordering;
    if let Ok(asked) = std::env::var("SLINT_BACKEND") {
        CPU_DRAWS.store(asked.contains("software"), Ordering::Relaxed);
        return backend().select();
    }
    if std::env::var("UDM_TRIAL").as_deref() == Ok("auto") {
        return backend().require_wgpu_30(cino_ui::windows::graphics_when_shown()).select();
    }
    if let Some(card) = cino_ui::windows::graphics() {
        if let slint::wgpu_30::WGPUConfiguration::Manual { device, .. } = &card {
            CARD.with(|kept| _ = kept.set(device.clone()));
        }
        match backend().require_wgpu_30(card).select() {
            Ok(()) => return Ok(()),
            Err(error) => tracing::warn!(%error, "the graphics card cannot draw"),
        }
    }
    CPU_DRAWS.store(true, Ordering::Relaxed);
    backend().renderer_name("software".into()).select()
}

/// The theme that shows what is behind the window: Glass.
#[cfg(windows)]
fn glassy(family: i32) -> bool {
    family == 2
}

#[cfg(windows)]
fn backdrop_for(family: i32) -> cino_ui::windows::BackdropMode {
    use cino_ui::windows::BackdropMode;
    if reduced_transparency() || !glassy(family) {
        BackdropMode::None
    } else {
        BackdropMode::ClearGlass
    }
}

#[cfg(windows)]
std::thread_local! {
    /// The window that has it, and whether it is glass.
    static LAST_BACKDROP: std::cell::Cell<Option<(isize, bool)>> = const { std::cell::Cell::new(None) };
    /// The card that all windows share.
    static CARD: std::cell::OnceCell<slint::wgpu_30::wgpu::Device> = const { std::cell::OnceCell::new() };
}

/// Lets the card give back what no window uses any more. It does so by itself
/// only when something is drawn, and in the tray nothing is.
pub fn tidy_card() {
    #[cfg(windows)]
    CARD.with(|card| {
        if let Some(card) = card.get() {
            let _ = card.poll(slint::wgpu_30::wgpu::PollType::wait_indefinitely());
        }
    });
}

/// Returns `true` when the last applied DWM backdrop is a translucent glass
/// mode.
pub fn backdrop_is_active_glass() -> bool {
    #[cfg(windows)]
    {
        LAST_BACKDROP.with(|cell| cell.get().is_some_and(|(_, glass)| glass))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Whether windows are solid: Windows is set that way, or the CPU draws, whose
/// windows have no alpha and would be black behind the glass.
pub fn reduced_transparency() -> bool {
    #[cfg(windows)]
    {
        CPU_DRAWS.load(std::sync::atomic::Ordering::Relaxed)
            || cino_ui::windows::should_reduce_transparency()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Apply the cino-ui Windows 11 backdrop matching the active theme, honoring
/// OS reduced-transparency settings.
/// Glass uses `ClearGlass`, every other theme stays solid. Skips redundant
/// DWM calls when the effective backdrop has not changed, so toggling the
/// accent or language never flashes.
/// Returns `(reduced_transparency, mica_active)` for `Theme`.
pub fn apply_backdrop(
    window: &slint::Window,
    family: i32,
    dark: bool,
    _smooth: bool,
) -> (bool, bool) {
    #[cfg(windows)]
    {
        use cino_ui::windows::{set_window_backdrop, BackdropMode};

        let reduce = reduced_transparency();
        let glass = !reduce && glassy(family);
        let mode = if glass {
            BackdropMode::ClearGlass
        } else {
            BackdropMode::None
        };
        let now = (crate::win32_theme::hwnd_of(window), glass);
        let unchanged = LAST_BACKDROP.with(|cell| cell.get() == Some(now));
        if !unchanged && set_window_backdrop(window, mode, dark).is_ok() {
            LAST_BACKDROP.with(|cell| cell.set(Some(now)));
        }
        (reduce, false)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, family, dark, _smooth);
        (false, false)
    }
}

/// Copy all `cino-ui` `Theme` global properties from the main window onto a
/// secondary window (`PopupWindow`, `DetailWindow`, etc.) so
/// the accent, reduced transparency, the Windows contrast
/// theme and the Windows text size always stay in sync.
pub fn sync_kit_theme(src: &crate::Theme<'_>, dst: &crate::Theme<'_>) {
    dst.set_dark(src.get_dark());
    dst.set_accent(src.get_accent());
    dst.set_reduced_transparency(src.get_reduced_transparency());
    dst.set_mica_active(src.get_mica_active());
    dst.set_contrast_colors(src.get_contrast_colors());
    dst.set_high_contrast(src.get_high_contrast());
    dst.set_text_scale(src.get_text_scale());
}

/// A secondary window (browser download, quick add, drop target, batch)
/// sets family, dark and accent from the main window's indexes in
/// its own apply-appearance; this adds the rest of the main kit theme (the
/// accent again, as one on Auto has no index, reduced transparency, contrast,
/// text size). It leaves the other index-driven inputs to the dialog. Cheap: Slint ignores a set
/// to the value a property already has.
pub fn follow_main_theme(main: &crate::AppWindow, dst: &crate::Theme<'_>) {
    use slint::ComponentHandle as _;
    let src = main.global::<crate::Theme>();
    dst.set_accent(src.get_accent());
    dst.set_reduced_transparency(src.get_reduced_transparency());
    dst.set_contrast_colors(src.get_contrast_colors());
    dst.set_high_contrast(src.get_high_contrast());
    dst.set_text_scale(src.get_text_scale());
}

/// The main window's DWM backdrop on a secondary window, once it is shown
/// (an unrealised window has no HWND to set it on).
pub fn backdrop_like_main(main: &crate::AppWindow, window: &slint::Window) {
    apply_window_backdrop(window, main.get_theme_family(), main.get_theme_index() == 0);
}

static LESS_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// "Animation effects" of Windows is off. `glyphs::dress` tells each window.
pub fn less_motion() -> bool {
    LESS_MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Puts the Windows contrast theme and text size (`OsSettings`) on `theme`.
/// Reduced transparency stays with [`apply_backdrop`], which also decides
/// the DWM backdrop.
pub fn apply_os_settings(theme: &crate::Theme<'_>, os: cino_ui::accessibility::OsSettings) {
    use crate::ContrastColors;
    match os.contrast {
        Some(p) => {
            theme.set_contrast_colors(cino_ui::contrast_colors!(ContrastColors, p));
            theme.set_high_contrast(true);
        }
        None => theme.set_high_contrast(false),
    }
    theme.set_text_scale(os.text_scale);
}

/// Reads the Windows contrast theme and text size now, puts them on the main
/// window, and keeps following them (`cino_ui::prefs::watch_os`, polled).
/// Secondary windows pick them up through [`sync_kit_theme`]. Keep the
/// returned timer alive for the life of the event loop.
pub fn follow_os_settings(ui: &crate::AppWindow) -> slint::Timer {
    use slint::ComponentHandle as _;
    let first = cino_ui::accessibility::os_settings();
    let calm = |ui: &crate::AppWindow, on| {
        LESS_MOTION.store(on, std::sync::atomic::Ordering::Relaxed);
        ui.global::<crate::UdmState>().invoke_calm(on);
    };
    calm(ui, first.reduced_motion);
    apply_os_settings(&ui.global::<crate::Theme>(), first);
    let weak = ui.as_weak();
    cino_ui::prefs::watch_os(first, move |os| {
        if let Some(ui) = weak.upgrade() {
            tracing::info!(
                high_contrast = os.contrast.is_some(),
                text_scale = os.text_scale,
                less_motion = os.reduced_motion,
                "os accessibility settings changed"
            );
            calm(&ui, os.reduced_motion);
            apply_os_settings(&ui.global::<crate::Theme>(), os);
        }
    })
}

/// Apply the active DWM backdrop to a secondary window (Detail, QuickAdd, etc.)
/// without touching the main window's cached backdrop state.
pub fn apply_window_backdrop(window: &slint::Window, family: i32, dark: bool) {
    #[cfg(windows)]
    {
        let mode = backdrop_for(family);
        let _ = cino_ui::windows::set_window_backdrop(window, mode, dark);
    }
    #[cfg(not(windows))]
    {
        let _ = (window, family, dark);
    }
}

/// Apply Windows 11 DWM rounded corners and the theme's backdrop to
/// the frameless tray popup, skipping redundant DWM calls while unchanged so
/// periodic tray refreshes never flicker.
pub fn apply_popup_chrome(window: &slint::Window, family: i32, dark: bool) {
    #[cfg(windows)]
    {
        use std::cell::Cell;
        thread_local! {
            static LAST_POPUP: Cell<Option<(isize, i32, bool)>> = const { Cell::new(None) };
        }
        let hwnd = crate::win32_theme::hwnd_of(window);
        if hwnd == 0 {
            return;
        }
        let key = (hwnd, family, dark);
        if LAST_POPUP.with(|cell| cell.get() == Some(key)) {
            return;
        }
        let _ = cino_ui::windows::apply_chrome(window, None);
        let mode = backdrop_for(family);
        if cino_ui::windows::set_window_backdrop(window, mode, dark).is_ok() {
            LAST_POPUP.with(|cell| cell.set(Some(key)));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, family, dark);
    }
}

#[cfg(test)]
mod icon_tests {
    use super::{icon_px, TASKBAR_ICON_DIP, TITLE_ICON_DIP};

    #[test]
    fn window_icons_follow_the_display_scale() {
        let sizes = |dip| [96, 120, 144, 192].map(|dpi| icon_px(dip, dpi));
        assert_eq!(sizes(TITLE_ICON_DIP), [16, 20, 24, 32]);
        assert_eq!(sizes(TASKBAR_ICON_DIP), [24, 30, 36, 48]);
    }
}
