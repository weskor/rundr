//! The small pieces every surface of the window and every feature is drawn with: keycaps, elevation, the scrim and the
//! modal layer, whole-point centring, tooltips and the busy ring. None of them reads the window's state: they take the kit (`theme::kit`) or an element.

use crate::tokens::{self, On, radius, space};
use rune::{Chord, Cx, Direction, El, KeyPlatform, Shadow, Transition, Tx, col, el, icon, row, text};
use opencode_ui::keycap;
pub use opencode_ui::keycap::{Size as KeySize, Tone as KeyTone};
use opencode_ui::palette::Pal;
use rune_kit::{Kit, TooltipAppearance, TooltipStyle};

/// How one key is written in a cap, the one function that decides it for every caller and every platform (OpenCode's spelling, `keymap::base::caps`): `Enter` and `Return` are the word `Enter` (OpenCode draws Desktop's submit hint as a glyph; rundr writes the word, as it writes `Esc` and `Tab`: one kind of cap for the named keys),
/// `Escape` is `Esc`, `space` is `Space`; a modifier is the Mac's glyph (`⌃ ⌥ ⇧ ⌘`) on a Mac and OpenCode's word (`Ctrl`, `Alt`, `Shift`, `Super`) elsewhere, whichever way the caller wrote it;
/// `mod` is the platform's main modifier (`⌘`, `Ctrl`). The cap draws the name in capitals (`keycap::cap`), so the case is the cap's, not the caller's.
pub fn spell(key: &str) -> String {
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    let pick = |glyph: &str, word: &str| (if mac { glyph } else { word }).to_owned();
    match key.to_ascii_lowercase().as_str() {
        "enter" | "return" | "\u{21a9}" | "\u{23ce}" | "\u{21b5}" => "Enter".to_owned(),
        "esc" | "escape" => "Esc".to_owned(),
        "ctrl" | "control" | "\u{2303}" => pick("\u{2303}", "Ctrl"),
        "alt" | "option" | "\u{2325}" => pick("\u{2325}", "Alt"),
        "shift" | "\u{21e7}" => pick("\u{21e7}", "Shift"),
        "cmd" | "command" | "super" | "\u{2318}" => pick("\u{2318}", "Super"),
        "mod" | "primary" => pick("\u{2318}", "Ctrl"),
        "space" => "Space".to_owned(),
        "tab" => "Tab".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "delete" | "del" => "Delete".to_owned(),
        "pageup" | "pgup" | "page up" => "Page Up".to_owned(),
        "pagedown" | "pgdn" | "page down" => "Page Down".to_owned(),
        "up" => "\u{2191}".to_owned(),
        "down" => "\u{2193}".to_owned(),
        "left" => "\u{2190}".to_owned(),
        "right" => "\u{2192}".to_owned(),
        _ => key.to_owned(),
    }
}

/// The caps a key label with no chord behind it is drawn as (a sequence's, the grammar's literal keys, a person's typing), each spelled by [`spell`]: `⇧⌘T` is three,
/// `Ctrl+Shift+T` three, `space u` two, `Page Down` one, `F2` one. Where a `Chord` exists, [`chord_caps`] is the way: it does not read a label back.
pub fn keycaps(label: &str) -> Vec<String> {
    let mac = |c: char| "\u{2303}\u{2325}\u{21e7}\u{2318}".contains(c);
    let page = matches!(label.to_ascii_lowercase().as_str(), "page up" | "page down");
    let caps: Vec<String> = if page {
        // One key whose name has a space in it, not a sequence.
        vec![label.to_owned()]
    } else if is_sequence(label) {
        // A sequence (`space u`) is one cap a key.
        label.split_whitespace().map(str::to_owned).collect()
    } else if !label.starts_with(mac) && label.contains('+') && label.chars().count() > 1 {
        // `Ctrl++` is Ctrl and the plus key.
        let (rest, plus) = label.strip_suffix("++").map_or((label, false), |rest| (rest, true));
        rest.split('+').filter(|p| !p.is_empty()).map(str::to_owned).chain(plus.then(|| "+".to_owned())).collect()
    } else {
        // The Mac's glyphs are a cap each; what follows them is one key (`F2`, `Tab`).
        let glyphs = label.chars().take_while(|c| mac(*c)).count();
        let (mods, key) = label.char_indices().nth(glyphs).map_or((label, ""), |(i, _)| label.split_at(i));
        mods.chars().map(|c| c.to_string()).chain((!key.is_empty()).then(|| key.to_owned())).collect()
    };
    caps.iter().map(|c| spell(c)).collect()
}

/// The caps of a chord (`Chord`, one stroke) on this platform, OpenCode's (`keymap::caps`): built from the chord's modifiers and key, so `Page Down` alone is one cap. Its Enter glyph is [`spell`]'s word.
pub fn chord_caps(chord: Chord) -> Vec<String> {
    opencode_ui::keymap::caps(chord).into_iter().map(|cap| spell(&cap)).collect()
}

/// What a person says for one cap: `⌃` and `Ctrl` are "Control", `Esc` is "Escape".
fn say(cap: &str) -> String {
    match cap {
        "\u{2303}" | "Ctrl" => "Control",
        "\u{2325}" => "Option",
        "\u{21e7}" => "Shift",
        "\u{2318}" => "Command",
        "Esc" => "Escape",
        "\u{2191}" => "Up arrow",
        "\u{2193}" => "Down arrow",
        "\u{2190}" => "Left arrow",
        "\u{2192}" => "Right arrow",
        "+" => "Plus",
        "-" => "Minus",
        "=" => "Equals",
        "," => "Comma",
        "." => "Period",
        "`" => "Backtick",
        "'" => "Apostrophe",
        other => return other.to_owned(),
    }
    .to_owned()
}

/// The one place a key hint is made (every entry point below ends here): OpenCode's caps, one square a key, as one group whose name is the keys said ("Control Shift N", "Enter", "Page Down") and whose caps are hidden
/// from the accessibility tree (the kit's old `Keybind` did the same), so a reader says the name and not each cap.
/// A chord is its keys together ("Control Shift N"); a sequence is one after another, spoken so ("G, then G", "Space, then U").
fn hint<S: AsRef<str>>(p: &Pal, caps: &[S], size: KeySize, tone: KeyTone, sequence: bool) -> El {
    let name = caps.iter().map(|c| say(c.as_ref())).collect::<Vec<_>>().join(if sequence { ", then " } else { " " });
    caps.iter().fold(row().role("group").label(name).dir(Direction::Ltr).gap(size.gap()).center_y(), |r, c| r.child(keycap::cap(p, c.as_ref(), size, tone).a11y_hidden()))
}

/// A key hint: the keys of `label` (`Ctrl+Shift+T`, `space u`, `\u{2318}Enter`) as OpenCode's caps (`opencode_ui::keycap`), `tone` for the surface they sit on
/// (a plain row, the lit row, a quiet one). Every key hint of the window is this, [`key_caps`] or [`help_keys`] for a tooltip: none writes a key as text or draws a cap of its own.
pub fn key_hint(p: &Pal, label: &str, size: KeySize, tone: KeyTone) -> El {
    hint(p, &keycaps(label), size, tone, is_sequence(label))
}

/// Whether `label` is keys one after another (`g g`, `space u`) and not one chord (`Ctrl+K`) or one key with a space in its name (`Page Down`).
fn is_sequence(label: &str) -> bool {
    !label.contains('+') && label.contains(' ') && !matches!(label.to_ascii_lowercase().as_str(), "page up" | "page down")
}

/// The hints of `labels`, each a [`key_hint`], parted by a dim "or" (for the surface `on`): two chords for one command with only a gap between them read as one chord.
pub fn key_alternatives<'a>(p: &Pal, labels: impl IntoIterator<Item = &'a str>, size: KeySize, tone: KeyTone, on: On) -> El {
    let dim = tokens::colors(p.dark).dim(on);
    labels.into_iter().enumerate().fold(row().gap(8.0).center_y(), |r, (n, label)| {
        let r = if n > 0 { r.child(text("or").font(crate::tokens::ty::UI).color(dim).single_line()) } else { r };
        r.child(key_hint(p, label, size, tone))
    })
}

/// [`key_hint`] for keys already split (`["Shift", "Enter"]`, or a chord's [`chord_caps`]), each spelled by [`spell`].
pub fn key_caps<S: AsRef<str>>(p: &Pal, caps: &[S], size: KeySize, tone: KeyTone) -> El {
    hint(p, &caps.iter().map(|c| spell(c.as_ref())).collect::<Vec<_>>(), size, tone, false)
}

/// A line of key hints in words (`j k` move, `Enter` sends it): each group the keys as small caps and what they do after them, in the dim ink of the surface `on` ([`On::LAYER1`] in a dialog, [`On::Card`]
/// on a page), the groups 12 pt apart; wraps where the room is short.
pub fn key_line(p: &Pal, key: &str, groups: &[(&str, &str)], on: On) -> El {
    let dim = tokens::colors(p.dark).dim(on);
    let line = row().key(key.to_owned()).gap(12.0).center_y().flex_wrap().shrink().min_w(0.0);
    groups.iter().enumerate().fold(line, |line, (n, (keys, what))| {
        line.child(row().key(format!("{key}-{n}")).gap(6.0).center_y().child(key_hint(p, keys, KeySize::Sm, KeyTone::Row)).child(text((*what).to_owned()).font(crate::tokens::ty::UI_SMALL).color(dim).single_line()))
    })
}

/// `e`'s tooltip keys: `keys`, spelled as [`spell`] does, drawn by the tooltip's caps (`tooltips`).
pub fn help_keys<S: AsRef<str>>(e: El, keys: impl IntoIterator<Item = S>) -> El {
    e.help_keys(keys.into_iter().map(|k| spell(k.as_ref())).collect::<Vec<_>>())
}

/// `e` raised on `layers`, one of the kit's elevation tokens (`k.elevation.overlay` for what
/// floats over the window), with the kit's ring recolouring.
pub fn elevate(k: &Kit, mut e: El, layers: &[Shadow]) -> El {
    for layer in k.shadow_layers(layers) {
        e = e.box_shadow(layer);
    }
    e
}

/// `size` points of a surface the window centres, moved to the nearest size that leaves whole points of margin on both sides
/// of `window`. A percentage of the window is not whole, so the surface, centred, would start on a fraction of a point and
/// every icon and glyph inside it draw soft at scale 1 (rune draws a quad at a fraction by sampling between texels).
pub fn centred(window: f32, size: f32) -> f32 {
    window - 2.0 * ((window - size) / 2.0).round()
}

/// A scrim over the window with `surface` over it, `top` points from the top (centred when
/// `None`); the surface's own `modal` closes the overlay on Escape and on a press outside. A dialog is there in the frame it opens and gone in the frame it closes, as OpenCode's
/// `widgets::modal` (its scrim and layer are `Transition::none()`): a dialog is the answer to a key or a press and the person is waiting at it.
pub fn modal(k: &Kit, key: &str, top: Option<f32>, surface: El) -> [El; 2] {
    let scrim = el().key(format!("{key}-scrim")).absolute(0.0, 0.0).w_full().h_full().fill(k.c.scrim).transition(Transition::none()).a11y_hidden();
    let place = col().key(format!("{key}-layer")).absolute(0.0, 0.0).w_full().h_full().items_center();
    let place = match top {
        Some(top) => place.pt(top),
        None => place.justify_center(),
    };
    [scrim, place.child(surface.transition(Transition::none()))]
}

/// `e`'s tooltip: `label`.
pub fn tip(e: El, label: &str) -> El {
    e.help(label)
}

/// The tooltip of a row of a list (a space, an agent, a footer entry, a check, a step): on the trailing side of the row, 8 pt past its end and centred down it (Rune places a side tooltip so), and never under it, where
/// it would cover the next row and the target of the next arrow key. Where there is no room on the trailing side it goes to the leading one. A control in a bar keeps [`tip`]: under it.
pub fn tip_row(e: El, label: &str) -> El {
    e.help(label).help_side(rune::Side::Right)
}

/// A tooltip for the pointer alone, as a layer over the whole of the element it is the **first child** of (so a button or a revealed control in the element, painted after it, keeps its own): a card or a path that
/// would open over what the keyboard just opened. Rune's `HelpLook::on_focus` opens the tooltip of the element that has the keyboard at once, and only of that element: a layer nothing focuses never opens by a key.
/// The element keeps its own words as its label for a screen reader. `side` is where it goes (`None`: under the element, as [`tip`]; `Some(Side::Right)`: on the trailing side of a row, as [`tip_row`]).
pub fn pointer_tip(label: &str, side: Option<rune::Side>) -> El {
    let layer = el().key("pointer-tip").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).a11y_hidden().help(label);
    match side {
        Some(side) => layer.help_side(side),
        None => layer,
    }
}

/// A tooltip of keys alone, for a control whose words are on it (a row or a button that says "Settings" needs no tooltip that says it again): the keys as caps, placed as [`tip_row`] is when `row` is true and under
/// the control when not. Rune has no tooltip without words, so the first cap starts the tooltip's text (`\u{1f}` is the mark Rune's `help_keys` puts before a key).
pub fn tip_keys_only<S: AsRef<str>>(e: El, keys: impl IntoIterator<Item = S>, row: bool) -> El {
    let mut keys = keys.into_iter().map(|k| spell(k.as_ref()));
    let Some(first) = keys.next() else { return e };
    let e = e.help(format!("\u{1f}{first}")).help_keys(keys.collect::<Vec<_>>());
    if row { e.help_side(rune::Side::Right) } else { e }
}

/// How tooltips look in a window: the kit's, with its keys drawn as OpenCode's small caps (`keycap::Size::Sm`, the row tone) like every other key hint. Also tells the in-tree caps (palette, menus,
/// the keys help) the window's pixel scale, which they centre their glyphs on (`keycap::set_scale`): the one place both roots of the window (the app and a story) pass every frame. A tooltip's own
/// caps are drawn by rune's `HelpLook`, which does not read that scale.
pub fn tooltips<S: 'static>(cx: &mut Cx<S>, k: &Kit) {
    keycap::set_scale(cx.env().scale);
    let p = crate::theme::pal(k.dark);
    let (side, pad, radius, gap, font) = KeySize::Sm.metrics();
    let look = TooltipStyle::from_kit(k, TooltipAppearance::Compact)
        .help_look()
        .keycaps(keycap::fill(p, KeyTone::Row), keycap::ink(p, KeyTone::Row), font, true)
        .keycap_shape(side, pad, radius, gap, 6.0);
    cx.help_look(look);
}

/// The one busy form of the app, in the kit's muted icon ink: the working mark's (`agent_mark::busy`), so a loading row and a row whose agent works look alike. Every row, card and dialog that works draws this.
pub fn spinner(k: &Kit, size: f32) -> El {
    spinner_in(size, tokens::colors(k.dark).icon_muted)
}

/// [`spinner`] in an ink of its own: on a filled button.
pub fn spinner_in(size: f32, ink: rune::Color) -> El {
    let busy = crate::agent_mark::busy(size, ink);
    if crate::stale::is() { busy.opacity(crate::stale::FAINT) } else { busy }
}

/// A pressable thing drawn `w` (`None`: as wide as its words) by `h` that a person must be able to hit: the element that takes the press, at least `HIT` (24 pt) across each way, with `drawn` (the glyph or the words) centred in it,
/// `wash` (the hover overlay) drawn on the `w` by `h` it always was, with `corner` radius, and `pressed` (the overlay while the pointer is down, on the whole 24 pt box: the person sees what they hit). The drawing is not changed and takes no more room (the 24 pt box has a negative margin of the 2 to 4 pt it adds
/// on each side), so a row or a header lays out as before; the extra is only where the pointer lands. The caller keys the result and gives it its role, label, tooltip and press. **Keep 2 pt inside a clipping parent** (`card::clipped`, a
/// scroller): the box's extra 2 to 4 pt past the drawing is clipped at its edge, so a thing at a clipping parent's edge keeps its drawn size to hit, and one in the last row of a scroller is cut. The keyboard's focus ring is the box's, rounded to `corner` plus the extra,
/// concentric with the wash.
/// Where two such things stand closer than `HIT` apart (a row's two end actions, a close next to a count) their boxes overlap in the gap and the later one in the tree is the one hit there: say so where you put them.
/// Nothing already 24 across both ways grows. Use it for every small pressable: a close, a disclosure toggle, a text action.
pub fn hit_box(drawn: El, w: Option<f32>, h: f32, wash: rune::Color, pressed: rune::Color, corner: f32) -> El {
    // A width of `None` is the drawing's own (a text action): it is already as wide as it needs to be, and only grows up and down.
    let (gx, gy) = (w.map_or(0.0, |w| ((space::HIT - w) / 2.0).max(0.0)), ((space::HIT - h) / 2.0).max(0.0));
    let lit = el().key("hit-wash").pin(Some(gx), Some(gy), Some(gx), Some(gy)).radius(corner).fill(wash).group_opacity(0.0, 1.0).a11y_hidden();
    let outer = rune::row().h(h + 2.0 * gy).mx(-gx).my(-gy).center().radius(corner + gx.max(gy)).press(pressed).hover_group().child(lit).child(drawn);
    match w {
        Some(w) => outer.w(w + 2.0 * gx),
        None => outer,
    }
}

/// The 24 pt hit area of a button that is not ours to resize (the kit's tab close: a 20 pt `IconButton` in `rune-kit`'s `tab_strip/tab.rs`, `SLOT`), as four pieces round it that take its press: a `side` pt square (the button) `end` from the
/// right edge of a row `row_h` high and centred in it, gets a ring of `HIT`'s extra on each side, in four boxes that touch the button and never cover it (a control under another that takes input is a press on the wrong control). Add them as children
/// of the element the button is in (positioned against it). They have no role and no name: the button stays the control a screen reader finds, and the ring is only where a pointer that missed it lands. The caller says what the press does,
/// the same as the button's.
pub fn hit_ring<S: 'static>(row_h: f32, end: f32, side: f32, press: impl Fn(&mut S, &mut Tx) + Clone + 'static) -> [El; 4] {
    let gap = (space::HIT - side) / 2.0;
    let top = ((row_h - space::HIT) / 2.0).max(0.0);
    let piece = |key: &'static str, right: f32, y: f32, w: f32, h: f32| {
        let press = press.clone();
        el().key(key).role("none").a11y_hidden().pin(None, Some(y), Some(right), None).size(w, h).on_press(move |s: &mut S, tx: &mut Tx| press(s, tx))
    };
    [
        piece("hit-ring-left", end + side, top, gap, space::HIT),
        piece("hit-ring-right", end - gap, top, gap, space::HIT),
        piece("hit-ring-top", end, top, side, gap),
        piece("hit-ring-bottom", end, top + space::HIT - gap, side, gap),
    ]
}

/// The 20 pt button of a slot (a close, a row's end action, "New space"): `glyph` in the muted ink with the hover and pressed wash of a 4 pt-cornered 20 pt square, and the 24 pt hit area of [`hit_box`]. The caller keys the
/// result and gives it its label, tooltip and press (`.on_press(…)`).
pub fn slot_button(k: &Kit, glyph: &'static rune::Icon) -> El {
    let c = tokens::colors(k.dark);
    hit_box(icon(glyph, space::ICON).color(c.icon_muted).a11y_hidden(), Some(space::H_SLOT), space::H_SLOT, c.hover, c.pressed, radius::SMALL).role("button")
}

/// The 20 pt cell a [`slot_button`] stands in at the end of a row that has no padding of its own to take the 2 pt its hit box adds on each side: 24 wide with a margin of those 2 pt, so the row lays out as it would with
/// the 20 pt drawing and no box is wider than its parent. (A row with padding at that end, or a [`crate::rows::Row`]'s slot, already holds it.)
pub fn slot_cell(button: El) -> El {
    rune::el().size(space::HIT, space::H_SLOT).mx((space::H_SLOT - space::HIT) / 2.0).center().child(button)
}
