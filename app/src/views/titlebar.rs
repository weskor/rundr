//! The titlebar: the space's tabs (herdr-app's tabs mod) and, while its Change view is open, one more tab after them (the Changes tab,
//! rundr's own), with a new-tab button, and at the end the Changes and Files buttons that open those views: 28 pt icon buttons on the 28 pt grid, each named by its tooltip (label and key).
//! As in herdr-app it is the strip over the panes, right of the sidebar, which runs the window's whole height (its own top strip, with the sidebar toggle, is `sidebar::top`). The empty
//! stretch of the strip drags the window and double-clicking it zooms it, as the sidebar's top strip does.
//!
//! Tabs are the kit's (OpenCode's title-bar tab: 28 pt, the avatar and the title that fades at its cut, the status mark that gives its place to the close button on hover, 1.5 pt
//! separators); they share the strip from 224 pt down to 28 and then the strip scrolls, 24 pt fades at both edges. OpenCode has no menu of the tabs that did not fit: while the strip
//! scrolls, rundr adds one, a 28 pt button at the end whose menu lists every tab with its state. Resting on a real tab shows its preview card (`tab_preview`).

use super::data::{self, TabInfo};
use crate::change::CHANGES_TAB;
use crate::state::Rundr;
use opencode_ui::popup::{Indicator, Item, Menu};
use rune::{Cx, Drag, El, Tx, icon, row};
use rune_kit::shell::{TabItem, TabItemStatus, TabOrientation, TabOverflow, TabStrip, TabWords, WindowTitlebar};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::tokens::{self, radius, space};
use serde_json::{Value, json};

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
const END_GAP: f32 = space::S1;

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

/// Whether `count` tabs at the strip's narrowest do not fit `room` points (the strip's width less its new-tab button): the strip then scrolls.
pub fn overflows(count: usize, room: f32) -> bool {
    let TabOverflow::ShrinkThenScroll { min_width, .. } = TabOverflow::HORIZONTAL_DEFAULT else { return false };
    count > 1 && count as f32 * min_width + (count as f32 - 1.0) * TAB_GAP > room
}

fn item_of<'a>(s: &Rundr, info: &'a TabInfo, k: &Kit) -> TabItem<'a, Rundr> {
    let status = match info.status {
        Some("working") => Some(TabItemStatus::Busy),
        Some("blocked") => Some(TabItemStatus::Attention),
        Some("done") => Some(TabItemStatus::Unread),
        _ => None,
    };
    let title = if info.zoomed { format!("{} (zoomed)", info.name) } else { info.name.clone() };
    let id = info.id.clone();
    // The tab that was shown looks selected, and so has no status dot (the busy ring apart), unless the Changes tab is in front of it.
    let selected = info.active && s.change_front().is_none() && rundr_feature_files::files_front(s).is_none();
    let item = TabItem::new(info.id.clone(), title).status(status.filter(|st| !selected || *st == TabItemStatus::Busy));
    let item = match info.icon.as_deref() {
        Some(icon) => item.avatar(super::program_icon(s, k, icon, info.tint, 14.0, k.c.text_muted)),
        None => item.icon(&ic::EDIT),
    };
    let lifted = s.drag.state.dragging_tab() == Some(id.as_str());
    item.decorate(move |e, _| {
        let e = crate::drag::tab(e, &id, lifted);
        e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
            s.preview_dismiss(tx);
            crate::menus::tab(s, &id, [press.x, press.y], tx)
        })
    })
}

/// The Changes tab: the last tab of the strip while the selected space's Change view is open, built with the kit's own tab (the same pill,
/// icon slot, title, close button, hover and `matched`, motion and separators as the real tabs), as a `TabItem` after theirs. It is rundr's
/// own, not a tab of the synced layout, so it differs in what the strip cannot know: its label is the request's number where the space has
/// a request (`!565`, `#12`) and "Changes" where it has none, its tooltip has the label and the key of `change.open`, it is never dragged
/// (its `on_drag` is replaced by one that does nothing; a real tab's is `drag`'s) and no drop puts a real tab after it (`drag::hit` knows only the real
/// tabs), it has no rename and no status, and its menu has only Close tab.
fn changes_item<'a>(s: &'a Rundr) -> TabItem<'a, Rundr> {
    let (label, tip) = crate::change::request::tab_words(s, s.model.active.as_deref().unwrap_or_default());
    TabItem::new(CHANGES_TAB, label).icon(&rundr_ui::icons::CHANGES).decorate(move |e, _| {
        let e = e
            .on_drag(|_: &mut Rundr, _: &mut Drag, _: &mut Tx| {})
            .offset(0.0, 0.0)
            .on_secondary_press(|s: &mut Rundr, press, tx: &mut Tx| crate::menus::changes_tab(s, [press.x, press.y], tx));
        rundr_settings::keys::tip_keys(&s.keymap, e, &tip, Some("change.open"))
    })
}

/// The Files tab: after the Changes one, built like it (the kit's tab, never dragged, closed with its cross or `tab.close`).
fn files_item<'a>(s: &'a Rundr) -> TabItem<'a, Rundr> {
    TabItem::new(rundr_feature_files::FILES_TAB, "Files").icon(&ic::FILETREE).decorate(move |e, _| {
        let e = e
            .on_drag(|_: &mut Rundr, _: &mut Drag, _: &mut Tx| {})
            .offset(0.0, 0.0)
            .on_secondary_press(|s: &mut Rundr, press, tx: &mut Tx| crate::menus::files_tab(s, [press.x, press.y], tx));
        rundr_settings::keys::tip_keys(&s.keymap, e, "The files of this space", Some("files.open"))
    })
}

/// A 28 pt ghost icon button of the titlebar, named by its label. `on` is a toggled panel button's state while its view is in front (OpenCode's): the glyph `icon`, on the `layer2`
/// fill the active panel tab has.
fn end_button(k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    let button = IconButton::new(glyph).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(press);
    let button = if on { button.state(rune_kit::State::Pressed) } else { button };
    let built = button.build(k).key(key);
    if on { built.fill(tokens::colors(k.dark).layer2) } else { built }
}

/// [`end_button`] that runs `command`, with its tooltip's label and key.
fn command_button(s: &Rundr, k: &Kit, key: &'static str, glyph: &'static rune::Icon, label: &'static str, on: bool, command: &'static str) -> El {
    let button = end_button(k, key, glyph, label, on, move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx));
    rundr_settings::keys::tip_keys(&s.keymap, button, label, Some(command))
}

/// The trailing "Open files" button, beside "Open changes", always there; on while the Files pane is in front. For a space on another machine it is there and off, and says why in its tooltip (the folder is on
/// that machine, which this one does not read).
fn files_button(s: &Rundr, k: &Kit) -> El {
    if !s.model.active.as_deref().is_some_and(|id| s.change_is_remote(id)) {
        return command_button(s, k, "titlebar-files", &ic::FILETREE, "Open files", rundr_feature_files::files_front(s).is_some(), "files.open");
    }
    let mark = icon(&ic::FILETREE, space::ICON).color(tokens::colors(k.dark).icon_faint).a11y_hidden();
    let button = row().key("titlebar-files").role("button").label("Open files (not available: files are read on this computer only)").size(space::H_CONTROL, space::H_CONTROL).center().radius(radius::CONTROL).child(mark);
    rundr_ui::widgets::tip(button, rundr_feature_files::REMOTE)
}

impl Rundr {
    /// Opens the menu of every tab of the selected space, under its button: choosing one shows it, as pressing its tab does.
    fn tabs_menu(&mut self, tx: &mut Tx) {
        let Some(space) = self.model.active_space() else { return };
        let front = self.change_front().is_some();
        let files = rundr_feature_files::files_front(self).is_some();
        let mut menu = Menu::new("Tabs").width(260.0);
        for t in data::tab_infos(&self.model, space, &self.live) {
            let item = Item::new(t.id.clone(), t.name.clone()).checked(t.active && !front && !files);
            menu = menu.item(match t.status {
                Some("working") => item.status(Indicator::Connecting),
                Some("blocked") => item.status(Indicator::Incompatible),
                Some("done") => item.status(Indicator::Healthy),
                _ => item,
            });
        }
        if self.change_open() {
            menu = menu.item(Item::new(CHANGES_TAB, "Changes").checked(front).icon(&rundr_ui::icons::CHANGES));
        }
        if rundr_feature_files::files_open(self) {
            menu = menu.item(Item::new(rundr_feature_files::FILES_TAB, "Files").checked(files).icon(&ic::FILETREE));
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
    // While the Change view is in front its tab is the selected one and no real tab is.
    let front = s.change_front().is_some();
    let files_front = rundr_feature_files::files_front(s).is_some();
    let active = if front {
        Some(CHANGES_TAB)
    } else if files_front {
        Some(rundr_feature_files::FILES_TAB)
    } else {
        infos.iter().find(|t| t.active).map(|t| t.id.as_str())
    };
    let plus = command_button(s, k, "new-tab", &ic::PLUS, "New tab", false, "tab.new");
    let strip = TabStrip::new("tabs", TabOrientation::Horizontal)
        .tabs(infos.iter().map(|i| item_of(s, i, k)).chain(s.change_open().then(|| changes_item(s))).chain(rundr_feature_files::files_open(s).then(|| files_item(s))))
        .active(active)
        // A tab can be the place a peek flies to (keep as tab).
        .matched_prefix(Some("tab"))
        .viewport_width(cx.layout_size("tabs").map(|z| z[0]))
        .drag_state(&s.tabs, |s: &mut Rundr| &mut s.tabs)
        .close_icon(&ic::XMARK_SMALL)
        .words(TabWords { close: "Close tab", busy: "Working", attention: "Needs you", unread: "Done", failed: "Failed" })
        .trailing_action(plus)
        .on_select(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.select", json!({ "id": id }), tx))
        .on_hover(|s: &mut Rundr, id: &str, inside: bool, tx: &mut Tx| s.preview_hover(id, inside, tx))
        .on_close(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.close", json!({ "id": id }), tx))
        .on_double_click(|s: &mut Rundr, id: &str, tx: &mut Tx| {
            if id != CHANGES_TAB && id != rundr_feature_files::FILES_TAB {
                s.run("tab.rename", json!({ "id": id }), tx);
            }
        })
        // A real tab is dragged by the machine of `drag` (its tabs carry its handler), which says what a drop does; the strip's own reorder is not used.
        .build_layered(&tab_kit(k), layer);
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
    let count = infos.len() + usize::from(s.change_open()) + usize::from(rundr_feature_files::files_open(s));
    let room = cx.layout_size("tabs").map(|z| z[0] + if cx.layout_size("tabs-all").is_some() { space::H_CONTROL + END_GAP } else { 0.0 } - space::H_CONTROL - TAB_GAP);
    let scrolls = room.is_some_and(|room| overflows(count, room));
    // The buttons are not drawn on the empty window (nothing to review, no view to open). Each is always there otherwise and is on, as a toggled panel button is, while its view is in front: pressing it then
    // shows that view's tab again, as it does while the view is open behind another tab.
    let all = scrolls.then(|| end_button(k, "tabs-all", &ic::MENU, "All tabs", false, |s: &mut Rundr, tx: &mut Tx| s.tabs_menu(tx)));
    let buttons: Vec<El> = [all, Some(command_button(s, k, "titlebar-changes", &rundr_ui::icons::CHANGES, "Open changes", front, "change.open")), Some(files_button(s, k))].into_iter().flatten().collect();
    let built = match s.model.active_space() {
        Some(_) => bar.trailing(row().key("titlebar-views").gap(END_GAP).center_y().children(buttons)).build(k),
        _ => bar.build(k),
    };
    // The band is where a tab or a pane header dragged onto it lands among the tabs (`drag`).
    built.on_layout_tx(|s: &mut Rundr, r: [f32; 4], tx: &mut Tx| {
        s.drag.note("titlebar", r);
        tx.live_only();
    })
}
