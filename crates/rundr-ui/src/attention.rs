//! Asking the platform to mark the window when something waits for the person and another window is in front.

use std::sync::Mutex;

/// The window the person is in, to ask for its attention from any thread (`window_is`). One handle is enough: rundr has one native window (every space, tab and float lives inside it), and Rune calls `on_window`
/// again for the same window after a Wayland close or a GPU release, `window_gone` before each teardown.
static WINDOW: Mutex<Option<rune::WindowHandle>> = Mutex::new(None);

/// The native window exists (again): where the attention requests go.
pub fn window_is(window: &rune::WindowHandle) {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(window.clone());
}

/// The native window is about to be destroyed or released: no request goes to a handle that is dead.
pub fn window_gone(_: &rune::WindowHandle) {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Marks the window: once, the platform clears it when the window is focused (the Dock icon bounces once on a Mac; Hyprland marks the window urgent).
pub fn ask() {
    if let Some(window) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        window.request_attention(Some(rune::Attention::Informational));
    }
}
