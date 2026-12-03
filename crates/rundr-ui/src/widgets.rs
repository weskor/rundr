//! The small pieces every surface of the window and every feature is drawn with: keycaps, elevation, the modal and presence transitions, the scrim and the
//! modal layer, whole-point centring, tooltips and the busy ring. None of them reads the window's state: they take the kit (`theme::kit`) or an element.

use rune::{Cx, El, Shadow, SpringPair, Transition, col, el};
use rune_kit::{Kit, TooltipAppearance, TooltipStyle};

/// The caps a key label is drawn as: `⇧⌘T` is three, `Ctrl+Shift+T` three, `space u` two, `F2` one.
pub fn keycaps(label: &str) -> Vec<String> {
    let mac = |c: char| "\u{2303}\u{2325}\u{21e7}\u{2318}".contains(c);
    // A sequence (`space u`) is one cap a key.
    if !label.contains('+') && label.contains(' ') {
        return label.split_whitespace().map(str::to_owned).collect();
    }
    if !label.starts_with(mac) && label.contains('+') && label.chars().count() > 1 {
        // `Ctrl++` is Ctrl and the plus key.
        let (rest, plus) = label.strip_suffix("++").map_or((label, false), |rest| (rest, true));
        return rest.split('+').filter(|p| !p.is_empty()).map(str::to_owned).chain(plus.then(|| "+".to_owned())).collect();
    }
    // The Mac's glyphs are a cap each; what follows them is one key (`F2`, `Tab`).
    let glyphs = label.chars().take_while(|c| "\u{2303}\u{2325}\u{21e7}\u{2318}".contains(*c)).count();
    let (mods, key) = label.char_indices().nth(glyphs).map_or((label, ""), |(i, _)| label.split_at(i));
    mods.chars().map(|c| c.to_string()).chain((!key.is_empty()).then(|| key.to_owned())).collect()
}

/// `e` raised on `layers`, one of the kit's elevation tokens (`k.elevation.overlay` for what
/// floats over the window), with the kit's ring recolouring.
pub fn elevate(k: &Kit, mut e: El, layers: &[Shadow]) -> El {
    for layer in k.shadow_layers(layers) {
        e = e.box_shadow(layer);
    }
    e
}

/// How a modal surface enters and leaves: scaled from 0.96 about its centre, with a fade, on the
/// kit's overlay spring (the kit's own Dialog uses the same one).
pub fn modal_transition(k: &Kit) -> Transition {
    Transition::scale(0.96).springs(SpringPair::new(k.motion.overlay, k.motion.overlay))
}

/// How a whole screen replaces another (connecting, the window, why it failed): a soft blur and a
/// fade on the overlay spring, so the two cross-fade in place.
pub fn presence(k: &Kit) -> Transition {
    Transition::blur(PRESENCE_BLUR).springs(SpringPair::new(k.motion.overlay, k.motion.overlay))
}

/// The blur a screen leaves and arrives with, in points (the kit allows up to 4).
const PRESENCE_BLUR: f32 = 1.5;

/// The scrim behind a modal: the surface's spring, fading only.
fn scrim_transition(k: &Kit) -> Transition {
    Transition::opacity().springs(SpringPair::new(k.motion.overlay, k.motion.overlay))
}

/// `size` points of a surface the window centres, moved to the nearest size that leaves whole points of margin on both sides
/// of `window`. A percentage of the window is not whole, so the surface, centred, would start on a fraction of a point and
/// every icon and glyph inside it draw soft at scale 1 (rune draws a quad at a fraction by sampling between texels).
pub fn centred(window: f32, size: f32) -> f32 {
    window - 2.0 * ((window - size) / 2.0).round()
}

/// A scrim over the window with `surface` over it, `top` points from the top (centred when
/// `None`); the surface's own `modal` closes the overlay on Escape and on a press outside.
pub fn modal(k: &Kit, key: &str, top: Option<f32>, surface: El) -> [El; 2] {
    let scrim = el().key(format!("{key}-scrim")).absolute(0.0, 0.0).w_full().h_full().fill(k.c.scrim).transition(scrim_transition(k)).a11y_hidden();
    let place = col().key(format!("{key}-layer")).absolute(0.0, 0.0).w_full().h_full().items_center();
    let place = match top {
        Some(top) => place.pt(top),
        None => place.justify_center(),
    };
    [scrim, place.child(surface.transition(modal_transition(k)))]
}

/// `e`'s tooltip: `label`.
pub fn tip(e: El, label: &str) -> El {
    e.help(label)
}

/// How tooltips look in a window: the kit's, so a tooltip's keys are keycaps.
pub fn tooltips<S: 'static>(cx: &mut Cx<S>, k: &Kit) {
    cx.help_look(TooltipStyle::from_kit(k, TooltipAppearance::Compact).help_look());
}

/// The one busy ring of the app (OpenCode's `busy_glyph`: the kit's radar spinner at `size` in the kit's muted icon ink): every row, card and dialog that works draws
/// this, so they all read alike at any size.
pub fn spinner(k: &Kit, size: f32) -> El {
    opencode_ui::style::busy_glyph(k, size)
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
        assert_eq!(keycaps("Ctrl++"), ["Ctrl", "+"]);
    }
}
