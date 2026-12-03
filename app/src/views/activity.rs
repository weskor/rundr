//! The unfolded part of an agent's row in the sidebar: a disclosure chevron at the row's end, and under the row, one `INDENT` in, the
//! agent's last activity line and its sub-agents, in OpenCode's row anatomy (`subagent_card`: a status mark, the title, a muted detail,
//! the run time in tabular digits). What they say comes from `activity::derive`; nothing here reads the core.

use crate::activity::{self, Activity, Mark, Sub};
use crate::agents::Kid;
use crate::state::Rundr;
use crate::theme;
use rune::{Cursor, El, Tx, el, row, text};
use rune_kit::shell::{INDENT, ROW_HEIGHT};
use rune_kit::Kit;
use serde_json::json;

/// What an agent's row gets when it has something to unfold.
pub(super) struct Unfold {
    /// The disclosure button for the row's trailing end.
    pub chevron: El,
    /// The rows under it: none while folded.
    pub rows: Vec<El>,
}

/// What the chevron is and how wide its slot is.
pub(super) const CHEVRON: f32 = 16.0;

/// What a title is worth in points per character and the most it takes of a row, before its detail gets the rest.
const TITLE_GLYPH: f32 = 6.9;
const TITLE_MAX: f32 = 112.0;
/// A run time's points per character, and the least room a detail needs to be drawn at all.
const TIME_GLYPH: f32 = 6.5;
const DETAIL_MIN: f32 = 40.0;

/// The agent's unfolding: `None` when its record has no last line and no sub-agents (a row with nothing to open has no chevron).
pub(super) fn unfold(s: &Rundr, k: &Kit, kids: &[Kid], address: &str, pane: &str) -> Option<Unfold> {
    let activity = s.activity(kids, address);
    if activity.is_empty() {
        return None;
    }
    let open = s.activity_open(address);
    Some(Unfold { chevron: chevron(k, address, open), rows: if open { rows(s, k, address, pane, &activity) } else { Vec::new() } })
}

/// OpenCode's disclosure triangle (`style::arrow`) in a 16 point button: it is a button of the row, reached by Tab and pressed with Enter or Space like
/// the other row controls, and its tooltip says what it does.
fn chevron(k: &Kit, address: &str, open: bool) -> El {
    let label = if open { "Hide activity" } else { "Show activity" };
    let address = address.to_owned();
    let arrow = opencode_ui::style::arrow(theme::pal(k.dark), open).color(k.c.icon_faint).a11y_hidden();
    let button = row()
        .key(format!("ag-toggle-{address}"))
        .size(CHEVRON, CHEVRON)
        .center()
        .radius(k.radius.sm)
        .hover(k.c.hover)
        .focusable(true)
        .focus_ring(2.0, 0.0, k.c.border_focus)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .expanded(open)
        .child(arrow)
        .on_press(move |s: &mut Rundr| s.toggle_activity(&address));
    super::tip(button, label)
}

/// The rows of an open agent: its last line, then its sub-agents depth first.
fn rows(s: &Rundr, k: &Kit, address: &str, pane: &str, activity: &Activity) -> Vec<El> {
    let mut out = Vec::new();
    if let Some(line) = &activity.line {
        out.push(indent(0, last_line(k, address, pane, &line.text, line.since_ms)));
    }
    for sub in &activity.subs {
        out.push(indent(sub.depth, sub_row(s, k, sub)));
    }
    out
}

/// A row pushed in `depth + 1` indents: its own box starts there, so its hover and fill do too.
fn indent(depth: usize, e: El) -> El {
    row().w_full().pl(INDENT * (depth as f32 + 1.0)).child(e)
}

/// The agent's last activity line: what its terminal's title says, one line cut with an ellipsis (the whole of it in the tooltip), and how long
/// ago its state last changed. Pressing it shows the agent's terminal as its row does.
fn last_line(k: &Kit, address: &str, pane: &str, line: &str, since: Option<u64>) -> El {
    let c = &k.c;
    let pane = pane.to_owned();
    let mut r = row()
        .key(format!("act-{address}"))
        .w_full()
        .h(ROW_HEIGHT)
        .pl(16.0) // the text starts where the agent's name does: 32 from the row's left, and the box is one `INDENT` in
        .pr(8.0)
        .gap(8.0)
        .center_y().radius(crate::tokens::radius::CONTROL)
        .hover(c.hover)
        .role("button")
        .label(line.to_owned())
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx))
        .child(text(line.to_owned()).key("line").font(k.ty.small).color(c.text_muted).truncate().shrink().grow(1.0));
    if let Some(ms) = since {
        r = r.child(time(k, format!("act-time-{address}"), ms));
    }
    super::tip(r, line)
}

/// A run time as a count: the odometer rolls the digits that change, tabular, at the row's end.
fn time(k: &Kit, key: String, ms: u64) -> El {
    opencode_ui::odometer::odometer_end(key, activity::elapsed(ms), (ms / 1000) as f64, k.ty.small, k.c.text_faint)
}

fn word(mark: Mark) -> &'static str {
    match mark {
        Mark::Running => "working",
        Mark::Waiting => "needs you",
        Mark::Done => "done",
        Mark::Failed => "failed",
        Mark::Unknown => "",
    }
}

/// A sub-agent's mark: the ring spinner while it works, OpenCode's status dot otherwise (its done green, its failed red, its warning amber; faint when
/// the record has no word).
fn mark(k: &Kit, address: &str, mark: Mark) -> El {
    let slot = el().key(format!("sub-mark-{address}")).size(16.0, 16.0).center().a11y_hidden();
    let pal = theme::pal(k.dark);
    match mark {
        Mark::Running => slot.child(super::spinner(k, 14.0)),
        Mark::Done => slot.child(opencode_ui::widgets::status_dot(pal, "connected")),
        Mark::Failed => slot.child(opencode_ui::widgets::status_dot(pal, "failed")),
        Mark::Waiting => slot.child(opencode_ui::widgets::status_dot(pal, "needs_auth")),
        Mark::Unknown => slot.child(opencode_ui::widgets::status_dot(pal, "")),
    }
}

/// One sub-agent: mark, title, its muted detail, its run time. Pressing it peeks at its terminal, and its right-click menu is the sub-agent's.
fn sub_row(s: &Rundr, k: &Kit, sub: &Sub) -> El {
    let c = &k.c;
    let address = sub.address.clone();
    let shown = s.is_peeking() == Some(sub.address.as_str());
    let status = word(sub.mark);
    let said = [Some(sub.title.as_str()), sub.detail.as_deref(), (!status.is_empty()).then_some(status)].into_iter().flatten().collect::<Vec<_>>();
    // The title keeps its room first (the detail takes what it leaves), as the agent row's name does.
    let title_width = (sub.title.chars().count() as f32 * TITLE_GLYPH).min(TITLE_MAX);
    let mut words = row().grow(1.0).min_w(0.0).gap(5.0).center_y().child(text(sub.title.clone()).key("title").font(k.ty.text_xsmall).color(c.text_base).truncate().w(title_width).min_w(title_width));
    // The detail gets what the title and the time leave; without room for a few letters it is left out, not shown as a bare ellipsis.
    let time_width = sub.elapsed_ms.map_or(0.0, |ms| activity::elapsed(ms).chars().count() as f32 * TIME_GLYPH + 8.0);
    let room = s.sidebar_width() - 16.0 - INDENT * (sub.depth as f32 + 1.0) - 16.0 - 24.0 - time_width - title_width - 5.0;
    if let Some(detail) = sub.detail.as_ref().filter(|_| room >= DETAIL_MIN) {
        words = words.child(text(detail.clone()).key("detail").font(k.ty.small).color(c.text_muted).truncate().shrink());
    }
    let mut r = row()
        .key(format!("sub-{address}"))
        .w_full()
        .h(ROW_HEIGHT)
        .px(8.0)
        .gap(8.0)
        .center_y().radius(crate::tokens::radius::CONTROL)
        .fill(if shown { c.layer_02 } else { rune::Color::TRANSPARENT })
        .hover(c.hover)
        .role("button")
        .label(said.join(", "))
        .on_press_tx({
            let address = address.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)
        })
        .child(mark(k, &address, sub.mark))
        .child(words);
    if let Some(ms) = sub.elapsed_ms {
        r = r.child(time(k, format!("sub-time-{address}"), ms));
    }
    let tip = said.join("\n");
    super::tip(r.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::sub_agent(s, &address, [press.x, press.y], tx)), &tip)
}
