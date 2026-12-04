//! The unfolded part of an agent's row in the sidebar: a disclosure chevron before the row's mark (shown on hover and focus, and while the row is open), and under the row a `layer1` card of
//! 24 pt rows, in the same anatomy as the lists: the agent's last activity line and its sub-agents (a status mark, the title with its muted detail after it in the same run, the run
//! time in tabular digits at the end). What they say comes from `activity::derive`; nothing here reads the core.

use rundr_core::activity::{self, Activity, Mark as Status, Sub};
use crate::agents::Kid;
use crate::state::Rundr;
use rundr_ui::theme;
use rune::{El, Tx, col, el, row};
use rune_kit::Kit;
use rundr_ui::rows::{Mark, Row};
use rundr_ui::tokens::{self, elevation::Elevated as _, radius, space};
use serde_json::json;

/// What an agent's row gets when it has something to unfold.
pub(super) struct Unfold {
    /// The disclosure button for the row's end.
    pub chevron: El,
    /// The card under the row: none while folded.
    pub card: Option<El>,
}

/// The chevron's slot.
const CHEVRON: f32 = 16.0;

/// The agent's unfolding: `None` when its record has no last line and no sub-agents (a row with nothing to open has no chevron).
pub(super) fn unfold(s: &Rundr, k: &Kit, kids: &[Kid], address: &str, pane: &str) -> Option<Unfold> {
    let activity = s.activity(kids, address);
    if activity.is_empty() {
        return None;
    }
    let open = s.activity_open(address);
    Some(Unfold { chevron: chevron(k, address, open), card: open.then(|| card(s, k, address, pane, &activity)) })
}

/// OpenCode's disclosure triangle (`style::arrow`) in a 16 point button: it is a button of the row, reached by Tab and pressed with Enter or Space like
/// the other row controls, and its tooltip says what it does.
fn chevron(k: &Kit, address: &str, open: bool) -> El {
    let label = if open { "Hide activity" } else { "Show activity" };
    let address = address.to_owned();
    let arrow = opencode_ui::style::arrow(theme::pal(k.dark), open).color(tokens::colors(k.dark).icon_faint).a11y_hidden();
    let button = row()
        .key(format!("ag-toggle-{address}"))
        .size(CHEVRON, CHEVRON)
        .center()
        .radius(radius::SMALL)
        .hover(tokens::colors(k.dark).hover)
        .focusable(true)
        .focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, tokens::colors(k.dark).focus)
        .role("button")
        .label(label)
        .expanded(open)
        .child(arrow)
        .on_press(move |s: &mut Rundr| s.toggle_activity(&address));
    rundr_ui::widgets::tip(button, label)
}

/// The card of an open agent: its last line, then its sub-agents depth first, on `layer1`, `radius::CARD_INNER`, raised.
fn card(s: &Rundr, k: &Kit, address: &str, pane: &str, activity: &Activity) -> El {
    let mut rows: Vec<El> = Vec::new();
    if let Some(line) = &activity.line {
        rows.push(last_line(k, address, pane, &line.text, line.since_ms));
    }
    rows.extend(activity.subs.iter().map(|sub| sub_row(s, k, sub)));
    col().key(format!("act-card-{address}")).w_full().py(space::S2).mt(space::S1).mb(space::S2).radius(radius::CARD_INNER).fill(tokens::colors(k.dark).layer1).raised(theme::pal(k.dark)).children(rows)
}

/// The agent's last activity line: what its terminal's title says, one line that fades at the cut (the whole of it in the tooltip), and how long ago its state last changed. Pressing it
/// shows the agent's terminal as its row does.
fn last_line(k: &Kit, address: &str, pane: &str, line: &str, since: Option<u64>) -> El {
    let pane = pane.to_owned();
    // The line has no mark of its own: an empty lead keeps its words where the sub-agents' titles are.
    let mut r = Row::new(format!("act-{address}"), line.to_owned()).small().quiet(true).lead(el().size(space::ICON, space::ICON));
    if let Some(ms) = since {
        r = r.mark(Mark::Count(activity::elapsed(ms))).mark_key(format!("act-time-{address}"));
    }
    let e = r.build(k).label(line.to_owned()).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx));
    rundr_ui::widgets::tip(e, line)
}

fn word(mark: Status) -> &'static str {
    match mark {
        Status::Running => "working",
        Status::Waiting => "needs you",
        Status::Done => "done",
        Status::Failed => "failed",
        Status::Unknown => "",
    }
}

/// A sub-agent's mark: the ring spinner while it works, OpenCode's status dot otherwise (its done green, its failed red, its warning amber; faint when
/// the record has no word).
fn mark(k: &Kit, address: &str, mark: Status) -> El {
    let slot = el().key(format!("sub-mark-{address}")).size(space::ICON, space::ICON).center().a11y_hidden();
    let pal = theme::pal(k.dark);
    match mark {
        Status::Running => slot.child(rundr_ui::widgets::spinner(k, 14.0)),
        Status::Done => slot.child(opencode_ui::widgets::status_dot(pal, "connected")),
        Status::Failed => slot.child(opencode_ui::widgets::status_dot(pal, "failed")),
        Status::Waiting => slot.child(opencode_ui::widgets::status_dot(pal, "needs_auth")),
        Status::Unknown => slot.child(opencode_ui::widgets::status_dot(pal, "")),
    }
}

/// One sub-agent: mark, title with its muted detail after it, its run time. Pressing it peeks at its terminal, and its right-click menu is the sub-agent's.
fn sub_row(s: &Rundr, k: &Kit, sub: &Sub) -> El {
    let address = sub.address.clone();
    let shown = s.is_peeking() == Some(sub.address.as_str());
    let status = word(sub.mark);
    let said = [Some(sub.title.as_str()), sub.detail.as_deref(), (!status.is_empty()).then_some(status)].into_iter().flatten().collect::<Vec<_>>();
    let mut r = Row::new(format!("sub-{address}"), sub.title.clone()).small().quiet(true).depth(u8::try_from(sub.depth).unwrap_or(u8::MAX)).selected(shown).lead(mark(k, &address, sub.mark));
    if let Some(detail) = &sub.detail {
        r = r.detail(detail.clone());
    }
    if let Some(ms) = sub.elapsed_ms {
        r = r.mark(Mark::Count(activity::elapsed(ms))).mark_key(format!("sub-time-{address}"));
    }
    let e = r
        .build(k)
        .label(said.join(", "))
        .on_press_tx({
            let address = address.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)
        })
        .on_secondary_press({
            let address = address.clone();
            move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::sub_agent(s, &address, [press.x, press.y], tx)
        });
    rundr_ui::widgets::tip(e, &said.join("\n"))
}
