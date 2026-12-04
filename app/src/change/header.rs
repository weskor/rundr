//! The 48 pt header of the Changes view: the three modes as plain tabs at the left (`Overview · Walkthrough 2/4 · Review 4`), the change's title
//! after them (not on the Overview, whose page says it), and at the right a spinner while something is being read or written and the `⋯` menu. No sub-bar and no hint line:
//! the keys are in tooltips and in the menu. The tab anatomy is OpenCode's: 28 tall, 6 pt corners, 10 pt of padding; the active tab on `layer2`
//! and in the medium weight, the others quiet. A count after a name is muted (the faint ink is under 4.5:1 on the tab's fill).

use super::{ChangeView, request};
use rundr_ui::caveat;
use rundr_change::{Load, Mode};
use rundr_ui::buttons::leaves_keys;
use super::frame::busy;
use rundr_ui::layout::bar::{BAR_H, BAR_PAD};
use rundr_ui::buttons::CONTROL_H;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use opencode_ui::popup::Align;
use rune::{Color, El, Tx, col, row, text};
use serde_json::json;

/// What the header keeps for itself before the notices' chips get any room: the three tabs, the least of the title, the menu, the gaps and the padding.
const KEPT: f32 = 580.0;
/// The panel width from which the header draws the change's title after the tabs.
const TITLE_FROM: f32 = 600.0;
/// Under this panel width the header's tabs are drawn closer.
const COMPACT_BELOW: f32 = 360.0;

/// What a tab is: its key, its name, its tooltip and the mode it shows.
struct Tab {
    key: &'static str,
    name: &'static str,
    tip: &'static str,
    mode: &'static str,
}

/// A tab, the count after it, whether it is the one in front and whether it can be pressed.
fn tab(p: &Pal, Tab { key, name, tip, mode }: Tab, count: Option<String>, active: bool, enabled: bool, compact: bool) -> El {
    let ink = if active { p.text } else { p.muted };
    let mut t = row()
        .key(key)
        .h(CONTROL_H)
        .px(if compact { 6.0 } else { 10.0 })
        .gap(if compact { 4.0 } else { 8.0 })
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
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
        t = t.child(text(count).font(UI.features("'tnum' 1")).color(p.muted).single_line().key("count"));
    }
    if !enabled {
        return t.opacity(0.5).inert();
    }
    leaves_keys(t.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.mode", json!({ "mode": mode }), tx)))
}

/// After "Open in Review" from a step: the way back to it (`w` does the same), a ghost text button after the title.
fn back(p: &Pal, v: Option<&ChangeView>) -> Option<El> {
    let v = v.filter(|v| v.mode == Mode::Review)?;
    let label = match v.lesson.back? {
        rundr_change::Back::Step(n) => format!("Back to step {}", n + 1),
        rundr_change::Back::Rest => "Back to the rest".to_owned(),
    };
    let b = row()
        .key("step-back")
        .h(24.0)
        .px(8.0).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .shrink()
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.clone())
        .help(format!("{label} (w)"))
        .child(text(label).font(UI_MED).color(p.muted).single_line());
    Some(leaves_keys(b).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.mode", json!({ "mode": "walkthrough" }), tx)))
}

/// What the change is called: the request's title, else the change's own, else the branch.
fn title_of(s: &Rundr, v: Option<&ChangeView>, space: &str) -> (String, String) {
    let change = v.and_then(|v| v.all_ref().subject.change.as_ref());
    let branch = change.and_then(|ch| ch.branch.clone()).unwrap_or_default();
    let title = request::title(s, space).or_else(|| change.filter(|ch| ch.title != ch.label).map(|ch| ch.title.clone())).or_else(|| change.map(|ch| ch.label.clone())).unwrap_or_else(|| "Changes".to_owned());
    let tip = if branch.is_empty() { title.clone() } else { format!("{title}\n{branch}") };
    (title, tip)
}

/// The notices (newer commits, a walkthrough out of date, files changed on disk) as chips, and the one popover that lists
/// them with their buttons, in OpenCode's list look under the chips while it is open (`space r`). Nothing is started by it: its buttons do.
fn notices(s: &Rundr, v: &ChangeView, p: &'static Pal, space: &str, layer: &mut Vec<El>, room: f32) -> Option<El> {
    let notices = super::notices::list(s, v, space);
    if notices.is_empty() {
        return None;
    }
    let nk = opencode_ui::palette::kit(p);
    let chips = row().key("change-notices-trigger").child(super::notices::chips(nk, &notices, room));
    if s.changes.notices.is_open_for(space) {
        let body = col().key(super::notices::POPOVER).role("dialog").label("Notices").w(360.0).padding(12.0).child(super::notices::body(nk, &notices));
        rundr_ui::list::under(s, p, super::notices::POPOVER, "change-notices-trigger", Align::End, "Notices", body, |s: &mut Rundr| s.change_notices_close(), true, layer);
    }
    Some(chips)
}
/// The marks of the walkthrough in front: hunks the model did not see (left out of its prompt for size) and hunks it saw only the start of. A figure that is
/// the whole of the change says nothing; a walkthrough that is not is never read as one.
fn walkthrough_marks(v: &ChangeView, p: &Pal) -> Vec<El> {
    let mut marks = Vec::new();
    let (Some(w), Some(index)) = (v.lesson.walkthrough.as_ref(), v.subject.index.as_ref()) else { return marks };
    let unseen = w.meta.unseen_hunks(index);
    let nk = opencode_ui::palette::kit(p);
    if let Some(what) = rundr_change::caveat::omitted(&unseen.omitted) {
        marks.push(caveat::mark(nk, rundr_change::caveat::KEY_OMITTED, what));
    }
    if let Some(what) = rundr_change::caveat::cut(&unseen.cut) {
        marks.push(caveat::mark(nk, rundr_change::caveat::KEY_CUT, what));
    }
    marks
}

/// The header: tabs, title, and at the right the notices (newer commits, a walkthrough out of date, files changed on disk: only while there are any, as
/// the chips), the spinner and the menu. `layer` takes the menu's and the notices' popovers.
pub fn build(s: &Rundr, v: Option<&ChangeView>, space: &str, layer: &mut Vec<El>) -> El {
    let p = rundr_feature_review::pal(s);
    let mode = v.map_or(Mode::Review, |v| v.mode);
    let empty = v.is_some_and(|v| matches!(v.all_ref().subject.load, Load::Empty));
    let ready = v.is_some_and(|v| v.ready_to_read());
    let files = v.filter(|_| ready).map(|v| v.body.diff.files().len()).filter(|n| *n > 0);
    // While a walkthrough is being written the tab says so, and how far it is: Writing... 2/5.
    let (walk_name, walk) = rundr_feature_walkthrough::states::tab(v);
    // A panel under 360 points (beside the terminals, at its least) draws the three tabs closer so they and the menu fit.
    let compact = v.is_some_and(|v| v.browse.tree.card_w > 0.0 && v.browse.tree.card_w < COMPACT_BELOW);
    let tabs = row()
        .key("change-tabs")
        .gap(if compact { 2.0 } else { 8.0 })
        .center_y()
        .child(tab(p, Tab { key: "tab-overview", name: "Overview", tip: "Overview (3)", mode: "overview" }, None, mode == Mode::Overview, true, compact))
        .child(tab(p, Tab { key: "tab-walkthrough", name: walk_name, tip: "Walkthrough (1)", mode: "walkthrough" }, walk, mode == Mode::Walkthrough, !empty, compact))
        .child(tab(p, Tab { key: "tab-review", name: "Review", tip: "Review (2)", mode: "review" }, files.map(|n| n.to_string()), mode == Mode::Review, !empty, compact));
    // The Overview page repeats the request's title in its own head, 60 pt below: there the header holds only the tabs, the request's number and what
    // fails in it. Every other mode is named by the title after the tabs.
    let mut name = row().key("change-name").grow(1.0).min_w(0.0).gap(8.0).center_y();
    // In a panel too narrow to give the title a few words after the tabs (beside the terminals) it is not drawn: a sliver of it is not a title. Its tooltip is the tab's own.
    let roomy = v.is_none_or(|v| v.browse.tree.card_w <= 0.0 || v.browse.tree.card_w >= TITLE_FROM);
    if mode != Mode::Overview && roomy {
        let (title, tip) = title_of(s, v, space);
        name = name.child(text(title).font(UI_MED).color(p.text).truncate_fade().min_w(0.0).shrink().key("change-title").help(tip));
    }
    // What the model did not see whole of the change: the walkthrough's own caveats, beside its title.
    if let Some(v) = v.filter(|v| v.mode == Mode::Walkthrough && v.on_range() && v.ready_to_read()) {
        name = name.children(walkthrough_marks(v, p));
    }
    // The request's number, a quiet link that opens it, and what fails in it: pressing that is the Overview at the checks.
    let request = super::request::link(s, space, opencode_ui::palette::kit(p));
    let mut bar = row().key("change-header").w_full().h(BAR_H).px(BAR_PAD).gap(12.0).center_y().child(tabs).child(name.children(request).children(back(p, v)));
    if let Some(chips) = v.and_then(|v| notices(s, v, p, space, layer, (v.browse.tree.card_w - KEPT).max(0.0))) {
        bar = bar.child(chips);
    }
    // The ring turns while the change is read, a walkthrough is written, or (on the Overview) the request is read.
    let reading = v.is_some_and(|v| v.mode == Mode::Overview) && s.request_detail(space).is_some_and(|d| d.fetch == rundr_change::request::Fetch::Loading);
    if (busy(v) && !s.change_is_remote(space)) || reading {
        bar = bar.child(row().key("change-busy").size(CONTROL_H, CONTROL_H).center().role("status").label("Working").child(opencode_ui::style::activity_ring(p)));
    }
    // Closing the view is the side region's: its tab's cross and its close button.
    bar.child(super::menu::build(s))
}
