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
pub mod tab_preview;
pub mod titlebar;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod menus_tests;
#[cfg(test)]
mod window_tests;

use crate::keys::Keymap;
use crate::state::{Phase, Rundr};
use rune::{Anim, Color, Cx, El, col, el, row};
use rune_kit::Kit;

// The foundation's small widgets (`rundr_ui::widgets`) under the names the window's views use.
pub use rundr_ui::widgets::{centred, elevate, keycaps, modal, presence, spinner, tip, tooltips};

/// Tests force Reduce Motion with `RUNDR_REDUCE_MOTION=1` (or `true`); rune takes it from the
/// system otherwise. Read once.
pub(crate) fn force_reduced_motion() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| matches!(std::env::var("RUNDR_REDUCE_MOTION").as_deref(), Ok("1" | "true")))
}

/// `e`'s tooltip: `label`, with the keycaps of `action`'s key in the live keymap when it has one.
pub fn tip_keys(keymap: &Keymap, e: El, label: &str, action: Option<&str>) -> El {
    let e = tip(e, label);
    match action.and_then(|a| keymap.label_for(a)) {
        Some(binding) => e.shortcut_hint(binding.clone()).help_keys(keycaps(&binding)),
        None => e,
    }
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
    // The hover card of the tab the pointer rests on (`tab_preview`): under the menus and toasts, over the window.
    layer.extend(tab_preview::card(s, k));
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
    // A key puts a tab's hover card away (`tab_preview`); the key itself is the view's.
    s.preview_dismiss(tx);
    // A menu of `opencode-ui` keeps the keys it uses and hands every other one to the view (`Rundr::next_menu_key`).
    if s.next_menu_open() {
        return s.next_menu_key(ev, tx);
    }
    if ev.key == rune::Key::Escape && s.change_picker.is_open() {
        tx.blur();
    }
    false
}
