//! The titlebar: the space's tabs (herdr-app's tabs mod) and, while its Change view is open, one more tab after them (the Changes tab,
//! rundr's own), with a new-tab button, and the Changes button that opens or toggles that view. As in herdr-app it is the strip over the panes, right of the sidebar, which runs
//! the window's whole height (its own top strip, with the sidebar toggle, is `sidebar::top`). The empty
//! stretch of the strip drags the window and double-clicking it zooms it, as the sidebar's top strip does.

use super::data::{self, TabInfo};
use crate::change::CHANGES_TAB;
use crate::state::Rundr;
use opencode_ui::focus::FocusExt as _;
use rune::{Cx, Drag, El, Tx, icon, row, text};
use rune_kit::shell::{TabItem, TabItemStatus, TabOrientation, TabReorder, TabStrip, WindowTitlebar};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The Changes button's height (herdr-app's panel buttons) and its icon's size.
const HEIGHT_BUTTON: f32 = 26.0;
const ICON: f32 = 14.0;

/// The titlebar's height at zoom 1, points.
pub const HEIGHT: f32 = 44.0;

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
    let selected = info.active && s.change_front().is_none() && s.files_front().is_none();
    let item = TabItem::new(info.id.clone(), title).status(status.filter(|st| !selected || *st == TabItemStatus::Busy));
    let item = match info.icon.as_deref() {
        Some(icon) => item.avatar(super::program_icon(s, k, icon, info.tint, 14.0, k.c.text_muted)),
        None => item.icon(&ic::EDIT),
    };
    item.decorate(move |e, _| {
        let id = id.clone();
        e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::tab(s, &id, [press.x, press.y], tx))
    })
}

/// The Changes tab: the last tab of the strip while the selected space's Change view is open, built with the kit's own tab (the same pill,
/// icon slot, title, close button, hover and `matched`, motion and separators as the real tabs), as a `TabItem` after theirs. It is rundr's
/// own, not a tab of the synced layout, so it differs in what the strip cannot know: its label is the request's number where the space has
/// a request (`!565`, `#12`) and "Changes" where it has none, its tooltip has the label and the key of `change.open`, it is never dragged
/// (its `on_drag` is replaced by one that does nothing; the strip's own would lift it) and it stays where it is while real tabs are dragged
/// past it (`on_reorder` keeps them in front of it), it has no rename and no status, and its menu has only Close tab.
fn changes_item<'a>(s: &'a Rundr) -> TabItem<'a, Rundr> {
    let (label, tip) = crate::change::request::tab_words(s, s.model.active.as_deref().unwrap_or_default());
    TabItem::new(CHANGES_TAB, label).icon(&crate::icons::CHANGES).decorate(move |e, _| {
        let e = e
            .on_drag(|_: &mut Rundr, _: &mut Drag, _: &mut Tx| {})
            .offset(0.0, 0.0)
            .on_secondary_press(|s: &mut Rundr, press, tx: &mut Tx| crate::menus::changes_tab(s, [press.x, press.y], tx));
        super::tip_keys(&s.keymap, e, &tip, Some("change.open"))
    })
}

/// The Files tab: after the Changes one, built like it (the kit's tab, never dragged, closed with its cross or `tab.close`).
fn files_item<'a>(s: &'a Rundr) -> TabItem<'a, Rundr> {
    TabItem::new(crate::files::FILES_TAB, "Files").icon(&ic::FILETREE).decorate(move |e, _| {
        let e = e
            .on_drag(|_: &mut Rundr, _: &mut Drag, _: &mut Tx| {})
            .offset(0.0, 0.0)
            .on_secondary_press(|s: &mut Rundr, press, tx: &mut Tx| crate::menus::files_tab(s, [press.x, press.y], tx));
        super::tip_keys(&s.keymap, e, "The files of this space", Some("files.open"))
    })
}

/// The trailing "Open files" button, beside "Open changes" while the pane is closed: the same 26 pt pill with only its icon (a second label would take the tab
/// strip's room), named by its tooltip and its label. For a space on another machine it is there and off, and says why in its tooltip (the folder is on that
/// machine, which this one does not read).
fn files_button(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let remote = s.model.active.as_deref().is_some_and(|id| s.change_is_remote(id));
    let mark = icon(&ic::FILETREE, ICON).color(if remote { c.icon_faint } else { c.icon_muted }).a11y_hidden();
    let button = row()
        .key("titlebar-files")
        .role("button")
        .label(if remote { "Open files (not available: files are read on this computer only)" } else { "Open files" })
        .size(HEIGHT_BUTTON, HEIGHT_BUTTON)
        .center()
        .radius(k.radius.md)
        .fill(rune::Color::TRANSPARENT)
        .focusable(true)
        .focus_default(crate::theme::pal(k.dark))
        .child(mark);
    if remote {
        return super::tip(button, crate::files::REMOTE);
    }
    let button = button.hover(c.hover).press(c.pressed).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("files.open", serde_json::Value::Null, tx));
    super::tip_keys(&s.keymap, button, "Open files", Some("files.open"))
}

/// The trailing "Open changes" button, herdr-app's panel button (its tab strip's `panelButton`): a 14 pt icon and a label in a 26 pt
/// pill on the tab's own radius, dim until hovered. The kit's `Button` has no 26 pt size and its icons are 16 (or 14 at 20 pt),
/// so it is built here on the kit's tokens. It is the way in while the selected space's view is closed: pressing it opens the view (its
/// Changes tab, selected). While the view is open the Changes tab is in the strip and says so, and the button is not drawn: it would only be a
/// second "Changes" beside the tab, and the tab (or `cmd-1`…`cmd-9`) is what toggles between the view and the terminals. Shown for every
/// space (not on the empty window, which has none); a space the view cannot read (another machine, not a git checkout) says so inside the view.
fn changes_button(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let mark = row().key("icon").size(ICON, ICON).center().child(icon(&crate::icons::CHANGES, ICON).color(c.icon_muted).a11y_hidden());
    let button = row()
        .key("titlebar-changes")
        .role("button")
        .label("Open changes")
        .h(HEIGHT_BUTTON)
        .px(8.0)
        .gap(5.0)
        .center_y()
        .radius(k.radius.md)
        .fill(rune::Color::TRANSPARENT)
        .focusable(true)
        .focus_default(crate::theme::pal(k.dark))
        .child(mark)
        .child(text("Open changes").key("label").font(k.ty.text_xsmall_medium).color(c.text_muted).a11y_hidden())
        .hover(c.hover)
        .press(c.pressed)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.open", serde_json::Value::Null, tx));
    super::tip_keys(&s.keymap, button, "Open changes", Some("change.open"))
}

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>, lights: f32) -> El {
    let infos: Vec<TabInfo> = s.model.active_space().map(|sp| data::tab_infos(&s.model, sp, &s.live)).unwrap_or_default();
    // While the Change view is in front its tab is the selected one and no real tab is.
    let front = s.change_front().is_some();
    let files_front = s.files_front().is_some();
    let active = if front {
        Some(CHANGES_TAB)
    } else if files_front {
        Some(crate::files::FILES_TAB)
    } else {
        infos.iter().find(|t| t.active).map(|t| t.id.as_str())
    };
    let real = infos.len();
    let plus = IconButton::new(&ic::PLUS)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("New tab")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("tab.new", serde_json::Value::Null, tx))
        .build(k)
        .key("new-tab");
    let plus = super::tip_keys(&s.keymap, plus, "New tab", Some("tab.new"));
    let strip = TabStrip::new("tabs", TabOrientation::Horizontal)
        .tabs(infos.iter().map(|i| item_of(s, i, k)).chain(s.change_open().then(|| changes_item(s))).chain(s.files_open().then(|| files_item(s))))
        .active(active)
        // A tab can be the place a peek flies to (keep as tab).
        .matched_prefix(Some("tab"))
        .viewport_width(cx.layout_size("tabs").map(|z| z[0]))
        .drag_state(&s.tabs, |s: &mut Rundr| &mut s.tabs)
        .close_icon(&ic::XMARK_SMALL)
        .trailing_action(plus)
        .on_select(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.select", json!({ "id": id }), tx))
        .on_close(|s: &mut Rundr, id: &str, tx: &mut Tx| s.run("tab.close", json!({ "id": id }), tx))
        .on_double_click(|s: &mut Rundr, id: &str, tx: &mut Tx| {
            if id != CHANGES_TAB && id != crate::files::FILES_TAB {
                s.run("tab.rename", json!({ "id": id }), tx);
            }
        })
        // The Changes tab is after the real ones, and a real tab dropped on or after it lands last among them.
        .on_reorder(move |s: &mut Rundr, r: TabReorder, tx: &mut Tx| {
            let to = r.to.min(real.saturating_sub(1));
            if to != r.from {
                s.run("tab.move", json!({ "id": r.id, "index": to + 1 }), tx);
            }
        })
        .build_layered(k, layer);
    // The lights are the sidebar's to keep clear of; the strip's own leading edge starts at the sidebar's right edge. The window zooms its own
    // layout (`root`'s scale, not `Cx::zoom`), so the insets are window points and the kit, which no longer takes a zoom, is given layout points.
    let mut insets = cx.chrome_insets();
    let zoom = s.settings.zoom.max(0.01);
    insets.leading = 0.0;
    insets.trailing /= zoom;
    insets.height /= zoom;
    // 10 points at the trailing edge as at the leading one, and herdr-app's.
    let bar = WindowTitlebar::from_insets(insets).leading_padding(tabs_room(lights, s.sidebar_width()) + 10.0).trailing_padding(10.0).tabs(strip);
    // With no space (the empty window) there is nothing to review and no view to open: the buttons are not drawn. While a view is open its tab
    // is in the strip and its button is not drawn either: it is the way in, and the tab is already the way back and forth.
    let buttons: Vec<El> = [(!s.change_open()).then(|| changes_button(s, k)), (!s.files_open()).then(|| files_button(s, k))].into_iter().flatten().collect();
    match s.model.active_space() {
        Some(_) if !buttons.is_empty() => bar.trailing(row().key("titlebar-views").gap(2.0).center_y().children(buttons)).build(k),
        _ => bar.build(k),
    }
}
