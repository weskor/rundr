//! The 48 pt header of the `next` view: the three modes as plain tabs at the left (`Overview · Walkthrough 2/4 · Review 4`), the change's title
//! after them, and at the right a spinner while something is being read or written, the `⋯` menu and close. No sub-bar and no hint line:
//! the keys are in tooltips and in the menu. The tab anatomy is OpenCode's: 28 tall, 6 pt corners, 10 pt of padding; the active tab on `layer2`
//! and in the medium weight, the others quiet. A count after a name is faint.

use super::super::{ChangeView, Load, Mode, request, view::leaves_keys};
use super::frame::{BAR_H, BAR_PAD, CONTROL_H, busy, icon_button};
use crate::state::Rundr;
use crate::views;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Color, El, Tx, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// What the header keeps for itself before the notices' chips get any room: the three tabs, the least of the title, the menu and close, the gaps and the padding.
const KEPT: f32 = 620.0;

/// What a tab is: its key, its name, its tooltip and the mode it shows.
struct Tab {
    key: &'static str,
    name: &'static str,
    tip: &'static str,
    mode: &'static str,
}

/// A tab, the count after it, whether it is the one in front and whether it can be pressed.
fn tab(p: &Pal, Tab { key, name, tip, mode }: Tab, count: Option<String>, active: bool, enabled: bool) -> El {
    let ink = if active { p.text } else { p.muted };
    let mut t = row()
        .key(key)
        .h(CONTROL_H)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if active { p.layer2 } else { Color::TRANSPARENT })
        .hover(if active { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .label(name.to_owned())
        .help(tip.to_owned())
        .focus_selected(active)
        .child(text(name.to_owned()).font(if active { UI_MED } else { UI }).color(ink).single_line().key("name"));
    if let Some(count) = count {
        t = t.child(text(count).font(UI.features("'tnum' 1")).color(p.faint).single_line().key("count"));
    }
    if !enabled {
        return t.opacity(0.5).inert();
    }
    leaves_keys(t.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.mode", json!({ "mode": mode }), tx)))
}

/// What the change is called: the request's title, else the change's own, else the branch.
fn title_of(s: &Rundr, v: Option<&ChangeView>, space: &str) -> (String, String) {
    let change = v.and_then(|v| v.all_ref().change.as_ref());
    let branch = change.and_then(|ch| ch.branch.clone()).unwrap_or_default();
    let title = request::title(s, space).or_else(|| change.filter(|ch| ch.title != ch.label).map(|ch| ch.title.clone())).or_else(|| change.map(|ch| ch.label.clone())).unwrap_or_else(|| "Changes".to_owned());
    let tip = if branch.is_empty() { title.clone() } else { format!("{title}\n{branch}") };
    (title, tip)
}

/// The header: tabs, title, and at the right the notices (newer commits, a walkthrough out of date, files changed on disk: only while there are any, as
/// the classic view's chips), the spinner, the menu and close. `layer` takes the menu's and the notices' popovers.
pub fn build(s: &Rundr, v: Option<&ChangeView>, k: &Kit, space: &str, layer: &mut Vec<El>) -> El {
    let p = super::pal(s);
    let mode = v.map_or(Mode::Review, |v| v.mode);
    let empty = v.is_some_and(|v| matches!(v.all_ref().load, Load::Empty));
    let ready = v.is_some_and(|v| v.ready_to_read());
    let files = v.filter(|_| ready).map(|v| v.diff.files().len()).filter(|n| *n > 0);
    let walk = v.filter(|v| !v.steps().is_empty()).map(|v| {
        let (done, total) = v.steps_done();
        format!("{done}/{total}")
    });
    let tabs = row()
        .key("change-tabs")
        .gap(4.0)
        .center_y()
        .child(tab(p, Tab { key: "tab-overview", name: "Overview", tip: "Overview (3)", mode: "overview" }, None, mode == Mode::Overview, true))
        .child(tab(p, Tab { key: "tab-walkthrough", name: "Walkthrough", tip: "Walkthrough (1)", mode: "walkthrough" }, walk, mode == Mode::Walkthrough, !empty))
        .child(tab(p, Tab { key: "tab-review", name: "Review", tip: "Review (2)", mode: "review" }, files.map(|n| n.to_string()), mode == Mode::Review, !empty));
    let (title, tip) = title_of(s, v, space);
    let title = text(title).font(UI_MED).color(p.text).truncate().min_w(0.0).shrink().key("change-title").help(tip);
    let mut bar = row().key("change-header").w_full().h(BAR_H).px(BAR_PAD).gap(12.0).center_y().child(tabs).child(row().key("change-name").grow(1.0).min_w(0.0).child(title));
    if let Some(chips) = v.and_then(|v| super::super::notices::build(s, v, space, k, layer, (v.tree.card_w - KEPT).max(0.0))) {
        bar = bar.child(chips);
    }
    if busy(v) {
        bar = bar.child(row().key("change-busy").size(CONTROL_H, CONTROL_H).center().role("status").label("Working").child(opencode_ui::style::activity_ring(p)));
    }
    let close = icon_button(p, "change-close", &ic::CLOSE, "Close changes", 28.0, false).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.close", serde_json::Value::Null, tx));
    bar.child(super::menu::build(s, v, space, layer)).child(views::tip_keys(&s.keymap, close, "Close changes", Some("change.close")))
}
