//! How tall the window is, for the dialogs' height rule (at most the window less `layout::dialog::EDGE` on each side, the body scrolling between the title and the
//! footer). The preset that draws the dialogs of both Changes views, and the keys of a dialog's body, are the foundation's (`rundr_ui::dialog`).

/// How tall the window is, as the last layout found it (a window not laid out yet is as tall as the smallest the app is made for).
pub fn window_h() -> f32 {
    rune::memo::layout_size("window").map_or(700.0, |size| size[1])
}
