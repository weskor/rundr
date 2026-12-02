//! The window, as herdr-app lays it out: the sidebar (spaces and agents) runs the window's whole
//! height down the left, its top strip under the window's own controls; right of it a column of the
//! titlebar with the space's tabs over the shown tab's panes. Over all of it float the palette, peek,
//! dialogs and toasts.

pub mod activity;
pub mod data;
pub mod failure;
pub mod main_area;
pub mod overlays;
pub mod palette;
mod palette_about;
pub mod send_refused;
pub mod why_terminal;
pub mod sidebar;
pub mod titlebar;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod menus_tests;
#[cfg(test)]
mod window_tests;

use crate::keys::Keymap;
use crate::state::{Phase, Rundr};
use rune::{Anim, Color, Cx, El, Shadow, SpringPair, Transition, col, el, row};
use rune_kit::{Kit, TooltipAppearance, TooltipStyle};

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

/// Tests force Reduce Motion with `RUNDR_REDUCE_MOTION=1` (or `true`); rune takes it from the
/// system otherwise. Read once.
pub(crate) fn force_reduced_motion() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| matches!(std::env::var("RUNDR_REDUCE_MOTION").as_deref(), Ok("1" | "true")))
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

/// `e`'s tooltip: `label`, with the keycaps of `action`'s key in the live keymap when it has one.
pub fn tip_keys(keymap: &Keymap, e: El, label: &str, action: Option<&str>) -> El {
    let e = tip(e, label);
    match action.and_then(|a| keymap.label_for(a)) {
        Some(binding) => e.shortcut_hint(binding.clone()).help_keys(keycaps(&binding)),
        None => e,
    }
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
        Some([w, h]) if (zoom - 1.0).abs() > 0.001 => {
            let within = base.hover_within_curves();
            let root = el().key("kit-root").w_full().h_full();
            let root = match within {
                Some((enter, exit)) => root.hover_motion_within(enter, exit),
                None => root,
            };
            root.child(el().key("zoom").w(w / zoom).h(h / zoom).scale(zoom).origin(0.0, 0.0).child(base.w_full().h_full()).children(layer))
        }
        _ => rune_kit::root(base, layer),
    }
}

pub fn view(s: &Rundr, cx: &mut Cx<Rundr>) -> El {
    // The pill lands on whole device pixels, as Chromium places a native thumb.
    opencode_ui::scroller::set_device_scale(cx.env().scale);
    // The system's look is known here only: tell the state, which colours the terminals.
    if s.system_dark != cx.system_dark() {
        let now = cx.system_dark();
        s.host.post(move |s, _| {
            s.system_dark = now;
            s.restyle_terminals();
        });
    }
    let dark = s.settings.theme.dark(cx.system_dark());
    // A colour theme chosen or previewed since the terminals were coloured: they take its ground, ink and selection.
    if s.theme_seen.get() != crate::theme::version() {
        s.theme_seen.set(crate::theme::version());
        s.host.post(|s, _| s.restyle_terminals());
    }
    let k = crate::theme::kit(dark);
    let zoom = s.settings.zoom;
    s.pixel_scale.set(cx.env().scale * zoom);
    // Before anything is laid out: the rail is as wide as the window's controls need.
    let lights = titlebar::lights(cx, zoom);
    s.lights.set(lights);
    cx.titlebar_height((titlebar::HEIGHT * zoom).max(30.0));
    // The window's width in layout points (what the zoom leaves of it): under the breakpoint the layout is narrow (`narrow`).
    s.narrow.measure(cx.layout_size("window").map_or(0.0, |size| size[0]) / zoom.max(0.01));
    if force_reduced_motion() {
        cx.reduced_motion(true);
    }
    // A story (`--story NAME`): one component alone on a neutral ground, in place of the window (`stories`).
    if let Some(name) = s.toolbox.story {
        return crate::stories::view(name, s, cx, k).transition(presence(k));
    }
    match &s.phase {
        Phase::Connecting => return failure::connecting(k).transition(presence(k)),
        Phase::Failed(f) => return failure::failed(f, k).transition(presence(k)),
        Phase::Running => {}
    }
    let mut layer = Vec::new();
    let band = titlebar::band(cx, zoom);
    let bar = titlebar::build(s, cx, k, &mut layer, lights);
    // Right of the sidebar: the tabs over the panes, over the Change view when the space has it in front, or over the Settings page while it is open.
    let main = if s.settings_open() {
        crate::settings_page::build(s, cx, k, &mut layer)
    } else if s.autos.is_open() {
        crate::autopage::view::build(s, cx, k, &mut layer)
    } else if s.change_front().is_some() {
        if s.changes_next() { crate::change::next::frame::build(s, cx, k, &mut layer) } else { crate::change::view::build(s, cx, k, &mut layer) }
    } else if s.files_front().is_some() {
        crate::files::view::build(s, cx, k, &mut layer)
    } else {
        main_area::build(s, cx, k)
    };
    let work = col().key("work").grow(1.0).min_w(0.0).h_full().child(bar).child(main);
    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        // The sidebar's width and what it moves (the tabs, the panes) reflow on the kit's folding spring.
        .motion(k.motion.disclosure);
    // A narrow window has no sidebar beside the panes: it is a drawer over them (`narrow::drawer`), opened from the titlebar.
    let body = if crate::narrow::is(s) {
        crate::narrow::drawer(s, cx, k, band, lights, &mut layer);
        body.child(work)
    } else {
        body.child(sidebar::build(s, cx, k, &mut layer, band, lights)).child(work).child(sidebar::resize_handle(s))
    };
    // The lifted tab or pane of a drag, and what it would land on (`drag`).
    crate::drag::overlay(s, k, &mut layer);
    overlays::build(s, cx, k, &mut layer);
    // The rewind scrubber, over everything while it is open (`toolbox::rewind`).
    crate::toolbox::rewind::overlay(s, crate::theme::pal(dark), &mut layer);
    // `opencode-ui`'s menus and toast stack, and the tooltip look of the same palette's kit (which `k` is).
    s.next_floating(crate::theme::pal(dark), &mut layer);
    tooltips(cx, k);
    // One keyboard focus ring for every control that does not set its own: OpenCode's (`opencode_ui::focus`), 2 points of `border-focus` out from the control.
    // The kit's widgets draw the same ring from the kit's `border_focus` token (`theme::kit`, built from the same `Pal`); the rows and tabs that sit flush with
    // an edge draw it inside with `FocusExt::focus_inset`.
    cx.focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, opencode_ui::focus::color(crate::theme::pal(dark)));
    let window = cx.layout_size("kit-root");
    // Hover lands at once, in both directions, for everything below, popups and the kit's controls included.
    let base = col().key("window").w_full().h_full().fill(k.c.bg_deep).hover_motion_within(Anim::INSTANT, Anim::INSTANT).child(body);
    // Paused under the rewind scrubber; and, only while a dictation key is held, the one handler that hears its release.
    let base = crate::toolbox::rewind::pause(s, base);
    let base = if s.toolbox.dictation.holding() { base.on_key_up(crate::toolbox::dictation::key_up) } else { base };
    root(base, layer, zoom, window).on_key_preview(keys_stay_with_the_view_when_the_file_jump_closes).transition(presence(k))
}

/// Escape in the file jump (the kit's combobox takes it and closes the popover) leaves nothing holding the keyboard, as every other way the
/// view's floating things close does. Rune hands focus to a neighbouring control when the one that held it goes (and, since a popover's trigger
/// here takes no focus, to one in the diff, a file's box, whose Space would mark it viewed instead of starting a sequence): `Tx::blur` in the
/// same key press says nothing should take it. Seen before the field is, so the key is not taken here.
fn keys_stay_with_the_view_when_the_file_jump_closes(s: &mut Rundr, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    // A menu of `opencode-ui` keeps the keys it uses and hands every other one to the view (`Rundr::next_menu_key`).
    if s.next_menu_open() {
        return s.next_menu_key(ev, tx);
    }
    if ev.key == rune::Key::Escape && s.change_picker.is_open() {
        tx.blur();
    }
    false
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
