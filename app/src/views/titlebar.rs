//! The titlebar: the space's tabs (herdr-app's tabs mod) with a new-tab button, and the palette, machines
//! and settings buttons. As in herdr-app it is the strip over the panes, right of the sidebar, which runs
//! the window's whole height (its own top strip, with the sidebar toggle, is `sidebar::top`). The empty
//! stretch of the strip drags the window and double-clicking it zooms it, as the sidebar's top strip does.

use super::data::{self, TabInfo};
use crate::state::Rundr;
use rune::{Cx, El, PopupItem, PopupMenu, Tx, row};
use rune_kit::shell::{TabItem, TabItemStatus, TabOrientation, TabReorder, TabStrip, WindowTitlebar};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The id of the Change view's chip among the tabs (a real tab's id is `tb…`).
const CHANGE_TAB: &str = "change";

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
    let item = TabItem::new(info.id.clone(), title).status(status.filter(|st| !info.active || *st == TabItemStatus::Busy));
    let item = match info.icon.as_deref() {
        Some(icon) => item.avatar(super::program_icon(s, k, icon, info.tint, 14.0, k.c.text_muted)),
        None => item.icon(&ic::EDIT),
    };
    item.decorate(move |e, _| {
        let id = id.clone();
        e.on_secondary_press(move |_: &mut Rundr, press, tx: &mut Tx| {
            let id = id.clone();
            let menu = PopupMenu::new()
                .item(PopupItem::new("rename", "Rename"))
                .item(PopupItem::new("settle", "Put away"))
                .separator()
                .item(PopupItem::new("close", "Close tab"));
            tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| {
                let (name, args) = match picked.as_deref() {
                    Some("rename") => ("tab.rename", json!({ "id": id })),
                    Some("settle") => ("tab.settle", json!({ "id": id })),
                    Some("close") => ("tab.close", json!({ "id": id })),
                    _ => return,
                };
                s.run(name, args, tx);
            });
        })
    })
}

/// A titlebar button that runs a command; its tooltip says what it is and which key runs it.
fn tool(k: &Kit, s: &Rundr, icon: &'static rune::Icon, label: &'static str, key: &'static str, action: &'static str) -> El {
    let button = IconButton::new(icon)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label(label)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run_action(action, tx))
        .build(k)
        .key(key);
    super::tip_keys(&s.keymap, button, label, Some(action))
}

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>, lights: f32) -> El {
    let infos: Vec<TabInfo> = s.model.active_space().map(|sp| data::tab_infos(&s.model, sp, &s.live)).unwrap_or_default();
    // The Change view's chip trails the tabs while it is open; it is the selected one while the view is in front.
    let active = if s.change_front().is_some() { Some(CHANGE_TAB.to_owned()) } else { infos.iter().find(|t| t.active).map(|t| t.id.clone()) };
    let plus = IconButton::new(&ic::PLUS)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("New tab")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("tab.new", serde_json::Value::Null, tx))
        .build(k)
        .key("new-tab");
    let plus = super::tip_keys(&s.keymap, plus, "New tab", Some("tab.new"));
    let strip = TabStrip::new("tabs", TabOrientation::Horizontal)
        .tabs(infos.iter().map(|i| item_of(s, i, k)).chain(s.change_open().then(|| TabItem::new(CHANGE_TAB, "Change").icon(&ic::REVIEW))))
        .active(active.as_deref())
        // A tab can be the place a peek flies to (keep as tab).
        .matched_prefix(Some("tab"))
        .viewport_width(cx.layout_size("tabs").map(|z| z[0]))
        .drag_state(&s.tabs, |s: &mut Rundr| &mut s.tabs)
        .close_icon(&ic::XMARK_SMALL)
        .trailing_action(plus)
        .on_select(|s: &mut Rundr, id: &str, tx: &mut Tx| if id == CHANGE_TAB { s.run("change.open", serde_json::Value::Null, tx) } else { s.run("tab.select", json!({ "id": id }), tx) })
        .on_close(|s: &mut Rundr, id: &str, tx: &mut Tx| if id == CHANGE_TAB { s.run("change.close", serde_json::Value::Null, tx) } else { s.run("tab.close", json!({ "id": id }), tx) })
        .on_double_click(|s: &mut Rundr, id: &str, tx: &mut Tx| {
            if id != CHANGE_TAB {
                s.run("tab.rename", json!({ "id": id }), tx)
            }
        })
        .on_reorder(|s: &mut Rundr, r: TabReorder, tx: &mut Tx| {
            if r.id != CHANGE_TAB {
                s.run("tab.move", json!({ "id": r.id, "index": r.to + 1 }), tx)
            }
        })
        .build_layered(k, layer);
    let tools = row()
        .key("tools")
        .gap(2.0)
        .center_y()
        .child(tool(k, s, &ic::MAGNIFYING_GLASS, "Command palette", "palette", "app.palette"))
        .child(tool(k, s, &ic::MONITOR, "Machines", "machines", "app.machines"))
        .child(tool(k, s, &ic::SETTINGS_GEAR, "Settings", "settings", "app.settings"));
    // The lights are the sidebar's to keep clear of; the strip's own leading edge starts at the sidebar's right edge.
    let mut insets = cx.chrome_insets();
    insets.leading = 0.0;
    WindowTitlebar::from_insets(insets, s.settings.zoom).leading_padding(tabs_room(lights, s.sidebar_width()) + 10.0).tabs(strip).trailing(tools).build(k)
}
