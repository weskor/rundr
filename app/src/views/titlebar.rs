//! The titlebar: the space's tabs (herdr-app's tabs mod) with a new-tab button, and at the end the Changes and Files buttons, which toggle those panels of the side region beside the terminals: 28 pt
//! icon buttons on the 28 pt grid, each named by its tooltip (label and key).
//! As in herdr-app it is the strip over the panes, right of the sidebar, which runs the window's whole height (its own top strip, with the sidebar toggle, is `sidebar::top`). The empty
//! stretch of the strip drags the window and double-clicking it zooms it, as the sidebar's top strip does.
//!
//! Tabs are the kit's (OpenCode's title-bar tab: 28 pt, the avatar and the title that fades at its cut, the status mark that gives its place to the close button on hover, 1.5 pt
//! separators); they share one width, the longest title's (`rundr_ui::tab_width`) up to 224 pt, and when the strip is full they shrink to [`TAB_READ`] at the least ([`TAB_MIN`] where every title is short) and then the strip scrolls, 24 pt fades at both edges.
//! The selected tab wears a 0.5 pt `border` ring, so it reads on a light ground too. At 1100 pt and over the Changes and Files buttons say their words. OpenCode has no menu of the tabs that did not fit: while the strip
//! scrolls, rundr adds one, a 28 pt button at the end whose menu lists every tab with its state. Resting on a real tab shows its preview card (`tab_preview`).

use rundr_core::view_data::{self as data, TabInfo};
use crate::state::Rundr;
use opencode_ui::focus::FocusExt as _;
use opencode_ui::popup::{Indicator, Item, Menu};
use rune::{Cx, El, Tx, el, icon, row};
use rune_kit::shell::{TabItem, TabItemStatus, TabOrientation, TabOverflow, TabStrip, TabWords, WindowTitlebar};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::agent_mark::{AgentState, MarkSize, agent_mark};
use rundr_ui::window::Panel;
use rundr_ui::tokens::{self, radius, space};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The kit the tab strip is built with: `k`, but with what a tab is filled with while it is the selected one (`pressed`, a translucent white over the
/// strip's ground in the kit) as OpenCode's panel tab has it: `layer_02`, opaque (`features/panels/src/view/strip.rs`, the tab at `side-tab-<id>`: h 28, r 6,
/// `layer2` when active and clear otherwise, its close button on hover). The rest of the tab (the 28 pt pill, its 6 pt radius, the avatar and title, the 20 pt
/// close slot that shows on hover, the middle-click close) is the kit's, which draws OpenCode's own title-bar tab; the pill's 6 pt inset and gap are the kit's
/// and cannot be set from outside it.
fn tab_kit(k: &Kit) -> Kit {
    let mut tk = k.clone();
    tk.c.pressed = k.c.layer_02;
    tk
}

/// The titlebar's height at zoom 1, points.
pub const HEIGHT: f32 = 44.0;

/// The gap the strip leaves between tabs (the kit's), and between the controls at the titlebar's end.
const TAB_GAP: f32 = 6.0;
/// The narrowest a tab of short titles gets: icon, a three-letter title whole and the status slot (the kit gives every tab one width); `TAB_MAX` is for a long title, else it is as wide as the longest needs.
/// Tabs with longer titles shrink only to `TAB_READ` (about ten letters stay) before the strip scrolls: a title cut to "Fix t" tells nothing.
const TAB_MIN: f32 = 88.0;
const TAB_READ: f32 = 152.0;
const TAB_MAX: f32 = 224.0;
/// The window width from which the Changes and Files buttons say their words (OpenCode's titlebar does).
const WORDS_FROM: f32 = 1100.0;
const END_GAP: f32 = space::S1;
/// The kit's end slot of a tab (20 wide, 4 from the tab's end): the mark is centred in it.
const TAB_SLOT: f32 = 20.0;
const TAB_SLOT_END: f32 = 4.0;
/// The height of a tab (the kit's `row_height`).
const TAB_H: f32 = 28.0;

/// Where the traffic lights' last edge is from the window's leading edge on macOS: 16 points in, 14 wide, 23
/// apart (rune places them there in a band this tall, and `rune::Chrome` has the pitch).
const LIGHTS_END: f32 = 16.0 + 2.0 * rune::Chrome::TRAFFIC_PITCH + rune::Chrome::TRAFFIC_LIGHT;

/// `RUNDR_TRAFFIC_LIGHTS=1` lays a run out as macOS's window does, with room kept for the traffic lights, for a
/// render or test on a machine that has none; with `--chrome` the headless run also paints them where macOS puts
/// them. Where the window really has them it changes nothing.
pub fn emulates_lights() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RUNDR_TRAFFIC_LIGHTS").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")))
}

/// The frame a headless run draws for `RUNDR_TRAFFIC_LIGHTS`: the traffic lights where macOS puts them in this
/// band (16 points in, centred), which `--chrome` paints and checks the layout against.
pub fn emulated_chrome() -> rune::Chrome {
    rune::Chrome { traffic_lights: Some((16.0, ((HEIGHT - rune::Chrome::TRAFFIC_LIGHT) / 2.0).round())), ..rune::Chrome::DEFAULT }
}

/// Layout points the window's own controls take at the leading edge (the macOS traffic lights; 0 in full screen
/// and where the window keeps its native frame), at UI zoom `zoom`: insets are window points, the layout is drawn
/// at `zoom` times their size.
pub fn lights(cx: &Cx<Rundr>, zoom: f32) -> f32 {
    let own = cx.chrome_insets().leading;
    let points = if own > 0.0 || !emulates_lights() { own } else { LIGHTS_END };
    points / zoom.max(0.01)
}

/// The height of the window's top band, which the sidebar's top strip and the tab strip share, in layout points.
pub fn band(cx: &Cx<Rundr>, zoom: f32) -> f32 {
    let height = cx.chrome_insets().height;
    if height > 0.0 { height / zoom.max(0.01) } else { HEIGHT }
}

/// How far the tab strip starts from its left edge to stay clear of the traffic lights: what the sidebar's own
/// width does not already cover. Nothing in the usual cases (the sidebar, even as a rail, is as wide as the lights
/// need); the lights' whole width when the sidebar is not there.
pub fn tabs_room(lights: f32, sidebar_width: f32) -> f32 {
    (lights - sidebar_width).max(0.0)
}

/// Whether `count` tabs at the strip's narrowest (`floor`) do not fit `room` points (the strip's width less its new-tab button): the strip then scrolls.
pub fn overflows(count: usize, room: f32, floor: f32) -> bool {
    count > 1 && count as f32 * floor + (count as f32 - 1.0) * TAB_GAP > room
}

/// What a tab says at its end: a live microphone in one of its panes (`danger`, as the pane's header says it), else the state of its terminals, which is `agent_mark` at dot size as everywhere. The kit's own dots
/// are not used: it is given a placeholder in its end slot (so the slot, its room and its hiding under the pointer are the kit's) and the mark is drawn over it.
fn end_mark(s: &Rundr, info: &TabInfo, status: Option<&str>, k: &Kit) -> Option<(&'static str, El)> {
    let recording = rundr_feature_dictation::recording_place(s).is_some_and(|place| s.model.tabs().find(|t| t.id == info.id).is_some_and(|t| t.root.panes().iter().any(|p| s.pane_key(&p.id) == place)));
    let key = format!("tab-state-{}", info.id);
    if recording && !info.active {
        let dot = tokens::colors(k.dark).danger;
        return Some(("Recording", el().key(key).size(space::REC_DOT, space::REC_DOT).radius(radius::round(space::REC_DOT)).fill(dot)));
    }
    // A saved window shows no ring that turns (`rundr_ui::stale`); the tab that was shown looks selected, and so has no mark (a working one keeps its ring).
    let state = status.and_then(AgentState::from_word).filter(|st| *st != AgentState::Working || !rundr_ui::stale::is()).filter(|st| !info.active || *st == AgentState::Working)?;
    Some((state.words(), agent_mark(k, &key, state, MarkSize::Dot)))
}

/// What a tab's end mark says: the most urgent word among its terminals' (`rundr_core::view_data::tab_status`), as the sidebar's rows say theirs.
fn status_of(s: &Rundr, id: &str, words: &HashMap<String, &'static str>) -> Option<&'static str> {
    s.model.tabs().find(|t| t.id == id).and_then(|t| data::tab_status(t, words))
}

fn item_of<'a>(s: &Rundr, info: &'a TabInfo, near: [Option<&TabInfo>; 2], words: &HashMap<String, &'static str>, k: &Kit) -> TabItem<'a, Rundr> {
    let title = info.shown();
    let (id, ids) = (info.id.clone(), near.into_iter().flatten().chain([info]).map(|t| format!("t-{}", t.id)).collect::<Vec<_>>());
    let selected = info.active;
    let mark = end_mark(s, info, status_of(s, &info.id, words), k);
    let item = TabItem::new(info.id.clone(), title).status(mark.as_ref().map(|_| TabItemStatus::Busy));
    let item = match info.icon.as_deref() {
        Some(icon) => item.avatar(super::program_icon(s, k, icon, info.tint, 14.0, k.c.text_muted)),
        None => item.icon(&ic::EDIT),
    };
    let lifted = s.drag.state.dragging_tab() == Some(id.as_str());
    let (ring, pal) = (tokens::elevation::ring_out(tokens::colors(k.dark).border), rundr_ui::theme::pal(k.dark));
    item.decorate(move |e, _| {
        let e = if selected { e.box_shadow(ring) } else { e };
        // Over the kit's placeholder in the end slot, which gives its place to the close button under the pointer (the slot's hover group).
        let e = match mark {
            Some((words, dot)) => e.description(words).child(el().key("tab-state").w(TAB_SLOT).pin(None, Some(0.0), Some(TAB_SLOT_END), Some(0.0)).center().inert().a11y_hidden().group_opacity(1.0, 0.0).child(dot)),
            None => e,
        };
        // The kit's close is 20 pt: the ring round it makes it 24 to hit (`widgets::hit_ring`; the kit's own is `tab_strip/tab.rs`, `SLOT`).
        let e = e.children(rundr_ui::widgets::hit_ring(TAB_H, TAB_SLOT_END, TAB_SLOT, {
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("tab.close", json!({ "id": id }), tx)
        }));
        let e = crate::drag::tab(e, &id, lifted);
        // A tab the keyboard reaches is brought into the strip's view (the kit scrolls only to the selected one) with its neighbours, so it stands clear of the 24 pt fade at the strip's edge; its ring is drawn inside it.
        let e = e.focus_inset(pal).on_focus_change({ let ids = ids.clone(); move |_: &mut Rundr, on, tx: &mut Tx| if on { ids.iter().for_each(|id| tx.scroll_into_view_in("tabs-scroll", id.clone())) } });
        e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
            s.preview_dismiss(tx);
            crate::menus::tab(s, &id, [press.x, press.y], tx)
        })
    })
}

/// A 28 pt ghost icon button of the titlebar, named by its label. `on` is a toggled panel button's state while its view is in front (OpenCode's): the glyph `icon`, on the `layer2`
/// fill the active panel tab has.
fn end_button(k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    end_button_open(k, key, glyph, label, on, false, press)
}

/// [`end_button`] that is the trigger of a menu: `open` while its menu shows (`rundr_ui::menu::trigger`).
fn end_button_open(k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, open: bool, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    let button = IconButton::new(glyph).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label).on_press(press);
    let button = if on { button.state(rune_kit::State::Pressed) } else { button };
    let built = button.build(k).key(key).preserve_focus_on_press(true);
    let built = if on { built.fill(tokens::colors(k.dark).layer2) } else { built };
    rundr_ui::menu::trigger(built, tokens::colors(k.dark), open)
}

/// The Changes and Files toggles: the icon and, from [`WORDS_FROM`] points of window, the label beside it (`UI`, `muted`; 28 pt, the ghost button's hover wash), as OpenCode's titlebar has them; the same fill while on.
fn panel_toggle(s: &Rundr, k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    if s.narrow.width() < WORDS_FROM {
        return end_button(k, key, glyph, label, on, press);
    }
    let c = tokens::colors(k.dark);
    let built = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true).press_on_return().preserve_focus_on_press(true)
        .h(space::H_CONTROL)
        .px(space::S4)
        .gap(space::S3)
        .center_y()
        .radius(radius::CONTROL)
        .hover(c.hover)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .child(icon(glyph, space::ICON).color(c.icon_muted).a11y_hidden())
        .child(rune::text(label).font(tokens::ty::UI).color(c.muted).single_line())
        .on_press(press);
    if on { built.fill(c.layer2) } else { built }
}

/// [`end_button`] that runs `command`, with its tooltip's label and key.
fn command_button(s: &Rundr, k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, command: &'static str) -> El {
    let button = end_button(k, key, glyph, label, on, move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx));
    rundr_settings::keys::tip_keys(&s.keymap, button, label, Some(command))
}

/// A panel's toggle at the trailing end of the titlebar: off while its panel is not in the side region (pressing it opens the panel, with the keyboard), on while it is. Pressing it while it is in front closes
/// the region; while the other panel is in front it brings this one forward. Its tooltip says which, with the key of the command that opens the panel.
fn panel_button(s: &Rundr, k: &Kit, key: &'static str, glyph: &'static rune::Icon, panel: Panel, labels: [&'static str; 3], command: &'static str) -> El {
    let state = s.side_state();
    let on = state.has(panel);
    let label = if !on { labels[0] } else if state.front() == Some(panel) { labels[1] } else { labels[2] };
    let button = panel_toggle(s, k, key, glyph, label, on, move |s: &mut Rundr, tx: &mut Tx| s.run("side.toggle", json!({ "panel": panel.word() }), tx));
    // From `WORDS_FROM` the button says its words and its tooltip is its keys alone; narrower it is an icon, and the tooltip names it.
    if s.narrow.width() >= WORDS_FROM { rundr_settings::keys::tip_keys_only(&s.keymap, button, Some(command), false) } else { rundr_settings::keys::tip_keys(&s.keymap, button, label, Some(command)) }
}

/// The trailing "Files" toggle, beside "Changes", always there. For a space on another machine it is there and off, and says why in its tooltip (the folder is on that machine, which this one does not read).
fn files_button(s: &Rundr, k: &Kit) -> El {
    if !s.model.active.as_deref().is_some_and(|id| s.change_is_remote(id)) {
        return panel_button(s, k, "titlebar-files", &ic::FILETREE, Panel::Files, ["Open files", "Hide files", "Show files"], "files.open");
    }
    let mark = icon(&ic::FILETREE, space::ICON).color(tokens::colors(k.dark).icon_faint).a11y_hidden();
    let button = row().key("titlebar-files").role("button").label("Open files (not available: files are read on this computer only)").size(space::H_CONTROL, space::H_CONTROL).center().radius(radius::CONTROL).child(mark);
    rundr_ui::widgets::tip(button, rundr_feature_files::REMOTE)
}

/// The Agent toggle, there while an agent of the space shows something; a dot on it while nothing of it was looked at (the panel never opens by itself).
fn agent_button(s: &Rundr, k: &Kit) -> Option<El> {
    let space = s.model.active.as_deref().filter(|id| rundr_feature_agent_panel::available(s, id))?;
    let (button, accent) = (panel_button(s, k, "titlebar-agent", &ic::SPEECH_BUBBLE, Panel::Agent, ["Open agent", "Hide agent", "Show agent"], "agent.open"), tokens::colors(k.dark).accent);
    Some(if rundr_feature_agent_panel::unread(s, space) { button.child(el().key("titlebar-agent-dot").size(7.0, 7.0).radius(radius::round(7.0)).fill(accent).a11y_hidden()) } else { button })
}

impl Rundr {
    /// Opens the menu of every tab of the selected space, under its button: choosing one shows it, as pressing its tab does.
    fn tabs_menu(&mut self, tx: &mut Tx) {
        let Some(space) = self.model.active_space() else { return };
        let mut menu = Menu::new("Tabs").width(260.0);
        let words = crate::agents::family_words(&self.agent_rows(), &self.kids(), &self.tracker);
        for t in data::tab_infos(&self.model, space, &self.live) {
            let item = Item::new(t.id.clone(), t.name.clone()).checked(t.active);
            menu = menu.item(match status_of(self, &t.id, &words) {
                Some("working") => item.status(Indicator::Connecting),
                Some("blocked") => item.status(Indicator::Incompatible),
                Some("done") => item.status(Indicator::Healthy),
                _ => item,
            });
        }
        self.show_menu(menu, "tabs-all", tx, |s: &mut Rundr, picked, tx| {
            if let Some(id) = picked {
                s.run("tab.select", json!({ "id": id }), tx);
                tx.scroll_into_view_in("tabs-scroll", format!("t-{id}"));
            }
        });
    }
}

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>, lights: f32) -> El {
    let infos: Vec<TabInfo> = s.model.active_space().map(|sp| data::tab_infos(&s.model, sp, &s.live)).unwrap_or_default();
    let words = crate::agents::family_words(&s.agent_rows(), &s.kids(), &s.tracker);
    let active = infos.iter().find(|t| t.active).map(|t| t.id.as_str());
    let plus = command_button(s, k, "new-tab", &ic::PLUS, "New tab", false, "tab.new");
    let widest = rundr_ui::tab_width::widest(k, infos.iter().map(TabInfo::shown), TAB_MIN, TAB_MAX);
    let strip = TabStrip::new("tabs", TabOrientation::Horizontal)
        .tabs(infos.iter().enumerate().map(|(n, i)| item_of(s, i, [n.checked_sub(1).and_then(|p| infos.get(p)), infos.get(n + 1)], &words, k)))
        .active(active)
        .viewport_width(cx.layout_size("tabs").map(|z| z[0]))
        .overflow(TabOverflow::ShrinkThenScroll { min_width: widest.min(TAB_READ), max_width: widest, pinned_width: 36.0, fade_width: 24.0 })
        .drag_state(&s.tabs, |s: &mut Rundr| &mut s.tabs)
        .close_icon(&ic::XMARK_SMALL).help_when_truncated(false).overflow_chevrons(false) // rundr's own hover card and "All tabs" button do those
        .busy_indicator(|_| el().size(MarkSize::Dot.boxed(), MarkSize::Dot.boxed()))
        .words(TabWords { close: "Close tab", busy: "Working", attention: "Needs you", unread: "Done", failed: "Failed", saved: "Saved" })
        .trailing_action(plus)
        .on_select(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.select", json!({ "id": id }), tx))
        .on_hover(|s: &mut Rundr, id: &str, inside: bool, tx: &mut Tx| s.preview_hover(id, inside, tx))
        .on_close(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.close", json!({ "id": id }), tx))
        .on_double_click(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.rename", json!({ "id": id }), tx))
        // A real tab is dragged by the machine of `drag` (its tabs carry its handler), which says what a drop does; the strip's own reorder is not used.
        .build_layered(&tab_kit(k), layer);
    // The tabs and the new-tab button are one Tab stop: the selected tab, with ← and → between them.
    let strip = rundr_ui::roving::around(strip);
    // The lights are the sidebar's to keep clear of; the strip's own leading edge starts at the sidebar's right edge. The window zooms its own
    // layout (`root`'s scale, not `Cx::zoom`), so the insets are window points and the kit, which no longer takes a zoom, is given layout points.
    let mut insets = cx.chrome_insets();
    let zoom = s.settings.zoom.max(0.01);
    insets.leading = 0.0;
    insets.trailing /= zoom;
    insets.height /= zoom;
    // 8 points at the trailing edge as at the leading one: the controls sit on the cards' own inset.
    let mut bar = WindowTitlebar::from_insets(insets).leading_padding(tabs_room(lights, s.sidebar_taken()) + space::INSET).trailing_padding(space::INSET).tabs(strip);
    // A narrow window's sidebar is a drawer over the panes: its toggle is the titlebar's first control (`narrow`).
    if crate::narrow::is(s) {
        bar = bar.leading(super::sidebar::toggle(s, k).key("titlebar-sidebar-toggle"));
    }
    // The strip's width as it would be without the menu button, which takes room from it once it is there (measured, so nothing here guesses the titlebar's padding).
    let count = infos.len();
    let room = cx.layout_size("tabs").map(|z| z[0] + if cx.layout_size("tabs-all").is_some() { space::H_CONTROL + END_GAP } else { 0.0 } - space::H_CONTROL - TAB_GAP);
    let scrolls = room.is_some_and(|room| overflows(count, room, widest.min(TAB_READ)));
    // The buttons are not drawn on the empty window (nothing to review, no view to open). Each is always there otherwise and is on, as a toggled panel button is, while its view is in front: pressing it then
    // shows that view's tab again, as it does while the view is open behind another tab.
    let all = scrolls.then(|| rundr_ui::widgets::tip(end_button_open(k, "tabs-all", &ic::MENU, "All tabs", false, s.menu_open_at("tabs-all"), |s: &mut Rundr, tx: &mut Tx| s.tabs_menu(tx)), "All tabs"));
    let buttons: Vec<El> = [all, Some(panel_button(s, k, "titlebar-changes", &rundr_ui::icons::CHANGES, Panel::Changes, ["Open changes", "Hide changes", "Show changes"], "change.open")), Some(files_button(s, k)), agent_button(s, k)].into_iter().flatten().collect();
    let built = match s.model.active_space() {
        Some(_) => bar.trailing(rundr_ui::roving::toolbar(row().key("titlebar-views").gap(END_GAP).center_y().children(buttons), "Views")).build(k),
        _ => bar.build(k),
    };
    // The band is where a tab or a pane header dragged onto it lands among the tabs (`drag`).
    built.on_layout_tx(|s: &mut Rundr, r: [f32; 4], tx: &mut Tx| {
        s.drag.note("titlebar", r);
        tx.live_only();
    })
}
