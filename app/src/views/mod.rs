//! The window: a titlebar with the space's tabs, the sidebar (spaces and agents), the
//! shown tab's panes, and what's over them (palette, peek, dialogs, toasts).

pub mod data;
pub mod failure;
pub mod main_area;
pub mod overlays;
pub mod palette;
pub mod sidebar;
pub mod titlebar;

use crate::state::{Phase, Rundr};
use rune::{Color, Cx, El, col, el, row};
use rune_kit::Kit;

pub fn keycaps(label: &str) -> Vec<String> {
    let mac = |c: char| "\u{2303}\u{2325}\u{21e7}\u{2318}".contains(c);
    if !label.starts_with(mac) && label.contains('+') && label.chars().count() > 1 {
        return label.split('+').filter(|p| !p.is_empty()).map(str::to_owned).collect();
    }
    // The Mac's glyphs are a cap each; what follows them is one key (`F2`, `Tab`).
    let glyphs = label.chars().take_while(|c| "\u{2303}\u{2325}\u{21e7}\u{2318}".contains(*c)).count();
    let (mods, key) = label.char_indices().nth(glyphs).map_or((label, ""), |(i, _)| label.split_at(i));
    mods.chars().map(|c| c.to_string()).chain((!key.is_empty()).then(|| key.to_owned())).collect()
}

/// A shipped program icon (`claude`, `vim`) at `size` points, in `color` when it's a one-colour
/// glyph (`tint`); the brand marks keep their own. Empty until the picture has been rasterised.
pub fn program_icon(s: &Rundr, _k: &Kit, icon: &str, tint: bool, size: f32, color: Color) -> El {
    let frame = el().size(size, size);
    match s.icons.get(icon, tint, color, size, s.pixel_scale.get()) {
        Some(image) => frame.pixels(image.pixels()),
        None => frame,
    }
}

/// The window's content: at zoom 1 plainly, else drawn at `zoom` times its size in a box the
/// window's size over `zoom`, so layout is done at the zoomed size and fills the window.
fn root(base: El, layer: Vec<El>, zoom: f32, window: Option<[f32; 2]>) -> El {
    match window {
        Some([w, h]) if (zoom - 1.0).abs() > 0.001 => el()
            .key("kit-root")
            .w_full()
            .h_full()
            .child(el().key("zoom").w(w / zoom).h(h / zoom).scale(zoom).origin(0.0, 0.0).child(base.w_full().h_full()).children(layer)),
        _ => rune_kit::root(base, layer),
    }
}

pub fn view(s: &Rundr, cx: &mut Cx<Rundr>) -> El {
    // The system's look is known here only: tell the state, which colours the terminals.
    if s.system_dark != cx.system_dark() {
        let now = cx.system_dark();
        s.host.post(move |s, _| {
            s.system_dark = now;
            s.restyle_terminals();
        });
    }
    let dark = s.settings.theme.dark(cx.system_dark());
    let k = rune_theme_opencode::kit(dark);
    let zoom = s.settings.zoom;
    s.pixel_scale.set(cx.env().scale * zoom);
    cx.titlebar_height((titlebar::HEIGHT * zoom).max(30.0));
    match &s.phase {
        Phase::Connecting => return failure::connecting(k),
        Phase::Failed(f) => return failure::failed(f, k),
        Phase::Running => {}
    }
    let mut layer = Vec::new();
    let bar = titlebar::build(s, cx, k, &mut layer);
    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar::build(s, cx, k, &mut layer))
        .child(main_area::build(s, cx, k, &mut layer))
        .child(sidebar::resize_handle(s));
    overlays::build(s, cx, k, &mut layer);
    let window = cx.layout_size("kit-root");
    root(col().key("window").w_full().h_full().fill(k.c.bg_deep).child(bar).child(body), layer, zoom, window)
}

#[cfg(test)]
mod tests {
    use super::keycaps;

    #[test]
    fn labels_split_into_keycaps() {
        assert_eq!(keycaps("\u{21e7}\u{2318}T"), ["\u{21e7}", "\u{2318}", "T"]);
        assert_eq!(keycaps("Ctrl+Shift+T"), ["Ctrl", "Shift", "T"]);
        assert_eq!(keycaps("\u{2318}+"), ["\u{2318}", "+"]);
        assert_eq!(keycaps("F2"), ["F2"]);
        assert_eq!(keycaps("\u{21e7}F2"), ["\u{21e7}", "F2"]);
    }
}
