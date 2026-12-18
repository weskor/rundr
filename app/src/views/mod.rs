//! The window, as herdr-app lays it out: the sidebar (spaces and agents) runs the window's whole
//! height down the left, its top strip under the window's own controls; right of it a column of the
//! titlebar with the space's tabs over the shown tab's panes. Over all of it float the palette, peek,
//! dialogs and toasts.

pub mod activity;
pub mod dialogs;
pub mod failure;
pub mod main_area;
pub mod overlays;
pub mod palette;
pub mod held_edit;
pub mod queue;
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

use rundr_core::boot;
use crate::state::Rundr;
use rune::{Anim, Color, Cx, El, col, el, row};
use rune_kit::Kit;
use rundr_ui::{motion, region};
use rundr_ui::widgets::tooltips;

/// Tests and headless runs force Reduce motion on with `RUNDR_REDUCE_MOTION=1` (or `true`), whatever the setting says. Read once.
pub(crate) fn force_reduced_motion() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| matches!(std::env::var("RUNDR_REDUCE_MOTION").as_deref(), Ok("1" | "true")))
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

/// Whether a page (Settings, Automations, the Board) is in the place of the panes.
pub(crate) fn page_open(s: &Rundr) -> bool {
    rundr_feature_settings::settings_open(s) || s.autos.is_open() || rundr_feature_board::BoardHost::board(s).is_open()
}

pub fn view(s: &Rundr, cx: &mut Cx<Rundr>) -> El {
    // The pill lands on whole device pixels, as Chromium places a native thumb.
    opencode_ui::scroller::set_device_scale(cx.env().scale);
    // The system's look is known here only: the state takes it before anything is built (the views that read `dark()` agree with the chrome in this very build, as the first frame is), and the terminals are coloured by it.
    if s.system_dark.replace(cx.system_dark()) != cx.system_dark() {
        s.host.post(|s, _| s.restyle_terminals());
    }
    let dark = s.dark();
    // A colour theme chosen or previewed since the terminals were coloured: they take its ground, ink and selection.
    if s.theme_seen.get() != rundr_ui::theme::version() {
        s.theme_seen.set(rundr_ui::theme::version());
        s.host.post(|s, _| s.restyle_terminals());
    }
    let k = rundr_ui::theme::kit(dark);
    let zoom = s.settings.zoom;
    s.pixel_scale.set(cx.env().scale * zoom);
    // Before anything is laid out: the rail is as wide as the window's controls need.
    let lights = titlebar::lights(cx, zoom);
    s.lights.set(lights);
    cx.titlebar_height((titlebar::HEIGHT * zoom).max(30.0));
    // The window's size in layout points (what the zoom leaves of it): under the breakpoint of its width the layout is narrow (`narrow`); its height is what a menu is fitted to. The element keyed
    // `window` is laid out inside the zoom's box, so its size is that already; in the one build before the box exists (`root`) it is the window's own size, and is taken over the zoom here.
    let size = cx.layout_size("window").unwrap_or([0.0, 0.0]);
    let over = if cx.layout_size("zoom").is_some() { 1.0 } else { zoom.max(0.01) };
    s.narrow.measure(size[0] / over, size[1] / over);
    // Reduce motion, decided here once a frame: the setting over the system's own preference (the XDG portal on Linux, the accessibility switch on macOS). rune lands everything at once with it, and what runs by hand asks `motion::reduced`.
    let reduced = force_reduced_motion() || s.settings.reduce_motion.resolve(cx.system_reduced_motion());
    cx.reduced_motion(reduced);
    motion::set_reduced(reduced);
    crate::dev::built(s.model.spaces.len());
    // A story (`--story NAME`): one component alone on a neutral ground, in place of the window (`stories`).
    if let Some(name) = s.toolbox.story {
        return crate::stories::view(name, s, cx, k);
    }
    // Before the window is the core's (`boot`): the card that says it is connecting when there is no saved window to draw, why it cannot be, or the saved window itself, not live (statuses faint and still).
    rundr_ui::stale::set(!s.boot.state.is_live());
    let failed_over = match &s.boot.state {
        boot::State::Connecting => return failure::connecting(k),
        boot::State::Failed { failure, behind: false } => return failure::failed(failure, k),
        boot::State::Failed { failure, behind: true } => Some(failure),
        boot::State::Preview { .. } | boot::State::Marked | boot::State::Live => None,
    };
    let mut layer = Vec::new();
    let band = titlebar::band(cx, zoom);
    let bar = region::wrap("titlebar", region::Fill::Width, titlebar::build(s, cx, k, &mut layer, lights));
    // Right of the sidebar: the tabs over the panes with the side region beside them (or the panel alone while it is maximised), or the Settings page while it is open.
    let main = if rundr_feature_settings::settings_open(s) {
        rundr_feature_settings::build(s, cx, k, &mut layer)
    } else if s.autos.is_open() {
        rundr_feature_automations_ui::view::build(s, cx, k, &mut layer)
    } else if rundr_feature_board::BoardHost::board(s).is_open() {
        rundr_feature_board::view::build(s, cx, k, &mut layer)
    } else {
        crate::side::view::build(s, cx, k, &mut layer)
    };
    // A page (Settings, Automations, the Board) is a region of its own; the side region is the machine's (`side.focus`).
    let main = if page_open(s) { region::wrap("page", region::Fill::Grow, main) } else { main };
    let main = crate::float::wrap(s, cx, k, main);
    let work = col().key("work").grow(1.0).min_w(0.0).h_full().child(bar).child(main);
    let body = row().key("body").w_full().grow(1.0).min_h(0.0);
    // A narrow window has no sidebar beside the panes: it is a drawer over them (`narrow::drawer`), opened from the titlebar.
    let body = if crate::narrow::is(s) {
        crate::narrow::drawer(s, cx, k, band, lights, &mut layer);
        body.child(work)
    } else {
        body.child(region::wrap("sidebar", region::Fill::Height, sidebar::build(s, cx, k, &mut layer, band, lights))).child(work).child(sidebar::resize_handle(s))
    };
    // The lifted tab or pane of a drag, and what it would land on (`drag`).
    crate::drag::overlay(s, k, &mut layer);
    overlays::build(s, cx, k, &mut layer);
    // The hover card of the tab the pointer rests on (`tab_preview`): under the menus and toasts, over the window.
    layer.extend(tab_preview::card(s, k));
    // The rewind scrubber, over everything while it is open (`toolbox::rewind`).
    rundr_feature_rewind::overlay(s, rundr_ui::theme::pal(dark), &mut layer);
    // `opencode-ui`'s menus and toast stack, and the tooltip look of the same palette's kit (which `k` is).
    s.menu_floating(rundr_ui::theme::pal(dark), &mut layer);
    tooltips(cx, k);
    // One keyboard focus ring for every control that does not set its own: OpenCode's (`opencode_ui::focus`), 2 points of `border-focus` out from the control.
    // The kit's widgets draw the same ring from the kit's `border_focus` token (`theme::kit`, built from the same `Pal`); the rows and tabs that sit flush with
    // an edge draw it inside with `FocusExt::focus_inset`.
    cx.focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, opencode_ui::focus::color(rundr_ui::theme::pal(dark)));
    let window = cx.layout_size("kit-root");
    // Hover lands at once, in both directions, for everything below, popups and the kit's controls included.
    let base = motion::instant(col().key("window").w_full().h_full().fill(k.c.bg_deep).hover_motion_within(Anim::INSTANT, Anim::INSTANT).child(body));
    // Paused under the rewind scrubber; and, only while a dictation key is held, the one handler that hears its release.
    let base = rundr_feature_rewind::pause(s, base);
    let base = if s.toolbox.dictation.holding() { base.on_key_up(rundr_feature_dictation::key_up::<Rundr>) } else { base };
    #[cfg(feature = "dev")]
    rundr_ui::frame_times::overlay(rundr_ui::theme::pal(dark), &mut layer);
    if let Some(failure) = failed_over {
        failure::over(failure, k, &mut layer);
    }
    // A loading indicator that has shown is held for a moment once its work is over: the window wakes when the hold ends (`rundr_ui::loading`).
    if let Some(wait) = rundr_ui::loading::take_wake() {
        s.host.post(move |_, tx| tx.wake_after(std::time::Duration::from_secs_f64(wait)));
    }
    root(base, layer, zoom, window).on_key_preview(keys_stay_with_the_view_when_the_file_jump_closes)
}

/// Escape in the file jump (the kit's combobox takes it and closes the popover) leaves nothing holding the keyboard, as every other way the
/// view's floating things close does. Rune hands focus to a neighbouring control when the one that held it goes (and, since a popover's trigger
/// here takes no focus, to one in the diff, a file's box, whose Space would mark it viewed instead of starting a sequence): `Tx::blur` in the
/// same key press says nothing should take it. Seen before the field is, so the key is not taken here.
fn keys_stay_with_the_view_when_the_file_jump_closes(s: &mut Rundr, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    // A key puts a tab's hover card away (`tab_preview`); the key itself is the view's.
    s.preview_dismiss(tx);
    // F6 is the window's region move, never Rune's own (it cycles the "landmarks": the toast stack is one while a card holds buttons), also when the person unbound it and also under an open menu (where
    // the regions answer "none" and the key is only taken). A terminal with the keyboard gets it for its program (`keys.json`, `terminal`), and so does a pane that is still starting (`start_key`).
    if ev.key == rune::Key::Function(6) && !tx.focused().is_some_and(|f| s.terms.values().any(|t| t.term.key() == f) || s.keyboard_element().as_deref() == Some(f)) {
        return s.handle_key(ev, tx, false) || !(ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo);
    }
    // A menu of `opencode-ui` keeps the keys it uses and hands every other one to the view (`Rundr::menu_key`).
    if s.change_menu_open() {
        return s.menu_key(ev, tx);
    }
    if ev.key == rune::Key::Escape && s.changes.review.picker.is_open() {
        tx.blur();
    }
    false
}
