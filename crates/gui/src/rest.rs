//! UDM at rest in the tray. The main window is taken down there, not only
//! hidden: what it drew with (its screen buffers, pictures and letters on the
//! graphics card) would otherwise stay in memory all day. The card itself stays
//! ready, so that the window and the small dialogs open at once.

use slint::ComponentHandle as _;
use std::cell::Cell;

/// What Slint reads when it hides a window: with it the window goes for good
/// and is made anew at the next show.
#[cfg(windows)]
const TAKE_DOWN: &str = "SLINT_DESTROY_WINDOW_ON_HIDE";

thread_local! {
    /// The main window is gone; the value says whether it was maximized.
    static AWAY: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Hides the main window for the tray. The caller has stored its place.
pub fn put_away(ui: &crate::AppWindow) {
    let hwnd = crate::win32_theme::hwnd_of(ui.window());
    if hwnd == 0 || std::env::var("UDM_TRIAL").as_deref() == Ok("keep") {
        let _ = ui.window().hide();
        return;
    }
    AWAY.set(Some(crate::win32_theme::is_zoomed(hwnd)));
    // Only this window: the dialogs keep Slint's own way of hiding.
    #[cfg(windows)]
    std::env::set_var(TAKE_DOWN, "1");
    let _ = ui.window().hide();
    #[cfg(windows)]
    std::env::remove_var(TAKE_DOWN);
    // Once the event that hid it is done, so that nothing holds the window.
    slint::Timer::single_shot(std::time::Duration::from_millis(500), || {
        if AWAY.get().is_some() {
            cino_ui::material::forget();
            crate::kit_frame::tidy_card();
        }
    });
}

/// Call after every show of the main window. A window made anew comes a moment
/// later: then it gets back its place, its frame and the keyboard.
pub fn bring_back(g: &std::rc::Rc<crate::state::Gui>, ui: &crate::AppWindow) {
    use slint::winit_030::WinitWindowAccessor as _;
    let Some(maximized) = AWAY.take() else { return };
    let (weak, g) = (ui.as_weak(), g.clone());
    let _ = slint::spawn_local(async move {
        let Some(ui) = weak.upgrade() else { return };
        // Not kept: a window that is still held cannot be taken down.
        if ui.window().winit_window().await.is_err() {
            return;
        }
        let hwnd = crate::win32_theme::hwnd_of(ui.window());
        crate::kit_frame::dress_again(ui.window());
        // Slint makes it where the old one was, which for a maximized or a
        // minimized window is not the place to go back to.
        if maximized || crate::win32_theme::at_iconic_rect(hwnd) {
            crate::win32_theme::place_window(hwnd, *g.last_normal_rect.borrow(), maximized);
        }
        crate::state::ensure_main_chrome(&g);
        crate::state::follow_native_theme(&ui);
        crate::state::focus_native_window(ui.window());
    });
}
