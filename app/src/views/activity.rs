//! The unfolded part of an agent's row in the sidebar: a disclosure chevron before the row's mark (shown on hover and focus, and while the row is open), and under the row a `layer1` card of
//! 24 pt rows, in the same anatomy as the lists: the agent's last activity line and its sub-agents (a lead slot of 20 pt that holds an `agent_mark`, the title with its muted detail after it
//! in the same run, the run time in its own tabular column at the end). What they say comes from `activity::derive`; nothing here reads the core.

use rundr_core::activity::{Activity, Mark as Status, Sub};
use crate::agents::Kid;
use crate::state::Rundr;
use rundr_ui::theme;
use rune::{El, Tx, col, el};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_ui::agent_mark::{AgentState, MarkSize, agent_mark};
use rundr_ui::rows::{Mark, Row};
use rundr_ui::tokens::{self, Ground, elevation::Elevated as _, radius, space};
use serde_json::json;

/// What an agent's row gets when it has something to unfold.
pub(super) struct Unfold {
    /// The disclosure button for the row's end.
    pub chevron: El,
    /// The card under the row, and how tall it is with its margins: none while folded.
    pub card: Option<(El, f32)>,
}

/// The chevron's slot, and the kit's stroke chevron in it (never a filled triangle: that is a state's).
const CHEVRON: f32 = 16.0;
const CHEVRON_GLYPH: f32 = 12.0;

/// The agent's unfolding: `None` when its record has no last line and no sub-agents (a row with nothing to open has no chevron).
pub(super) fn unfold(s: &Rundr, k: &Kit, kids: &[Kid], address: &str, pane: &str) -> Option<Unfold> {
    let activity = s.activity(kids, address);
    if activity.is_empty() {
        return None;
    }
    let open = s.activity_open(address);
    Some(Unfold { chevron: chevron(k, address, open), card: open.then(|| card(s, k, address, pane, &activity)) })
}

/// The kit's stroke chevron in a 16 point button, pressed with the pointer. It is not a Tab stop (the row is one stop of the agents' list): → on the row opens the activity and ← closes it, and
/// its tooltip says so in caps.
fn chevron(k: &Kit, address: &str, open: bool) -> El {
    let label = if open { "Hide activity" } else { "Show activity" };
    let address = address.to_owned();
    let arrow = rune::icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, CHEVRON_GLYPH).color(tokens::colors(k.dark).icon_faint).a11y_hidden();
    let c = tokens::colors(k.dark);
    // 16 pt drawn, 24 pt to hit (`hit_box`): the agent's rows are 28 apart, so the box stays inside its own.
    let button = rundr_ui::widgets::hit_box(arrow, Some(CHEVRON), CHEVRON, c.hover, c.pressed, radius::SMALL)
        .key(format!("ag-toggle-{address}"))
        .role("button")
        .label(label)
        .expanded(open)
        .on_press(move |s: &mut Rundr| s.toggle_activity(&address));
    rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(button, label), [if open { "Left" } else { "Right" }])
}

/// The card of an open agent: its last line, then its sub-agents depth first, on `layer1`, `radius::CARD_INNER`, raised.
fn card(s: &Rundr, k: &Kit, address: &str, pane: &str, activity: &Activity) -> (El, f32) {
    let mut rows: Vec<El> = Vec::new();
    if let Some(line) = &activity.line {
        rows.push(last_line(k, address, pane, &line.text, line.since_ms));
    }
    rows.extend(activity.subs.iter().map(|sub| sub_row(s, k, sub)));
    // 24 pt rows between 4 pt of padding, 2 pt over the card and 4 under it.
    let height = space::H_SMALL * rows.len() as f32 + 2.0 * space::S2 + space::S1 + space::S2;
    (col().key(format!("act-card-{address}")).w_full().py(space::S2).mt(space::S1).mb(space::S2).radius(radius::CARD_INNER).fill(tokens::colors(k.dark).layer1).raised(theme::pal(k.dark)).children(rows), height)
}

/// The agent's last activity line: what its terminal's title says, one line that fades at the cut (the whole of it in the tooltip), and how long ago its state last changed. Pressing it
/// shows the agent's terminal as its row does. Its lead is a neutral speech bubble in `icon_faint`, not the state again: the state is on the row above.
fn last_line(k: &Kit, address: &str, pane: &str, line: &str, since: Option<u64>) -> El {
    let pane = pane.to_owned();
    let mut r = Row::new(format!("act-{address}"), line.to_owned()).small().quiet(true).ground(Ground::Layer1).lead(el().key(format!("act-lead-{address}")).size(space::ICON, space::ICON).center().a11y_hidden().child(rune::icon(&ic::SPEECH_BUBBLE, space::ICON_ROW).color(tokens::colors(k.dark).icon_faint)));
    if let Some(ms) = since {
        r = r.mark(Mark::Time(rundr_ui::when::short(ms))).mark_key(format!("act-time-{address}"));
    }
    let e = r.build(k).label(line.to_owned()).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx));
    rundr_ui::widgets::tip_row(e, &since.map_or_else(|| line.to_owned(), |ms| format!("{line}\n{} in this state", rundr_ui::when::duration(ms))))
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

/// A sub-agent's mark: `agent_mark`, as everywhere (a record with no status word has none).
fn mark(k: &Kit, address: &str, mark: Status) -> El {
    let state = match mark {
        Status::Running => Some(AgentState::Working),
        Status::Done => Some(AgentState::Done),
        Status::Failed => Some(AgentState::Failed),
        Status::Waiting => Some(AgentState::NeedsYou),
        Status::Unknown => None,
    };
    el().key(format!("sub-mark-{address}")).size(space::ICON, space::ICON).center().a11y_hidden().children(state.map(|state| agent_mark(k, &format!("sub-{address}"), state, MarkSize::Glyph)))
}

/// One sub-agent: mark, title with its muted detail after it, its run time. Pressing it peeks at its terminal, and its right-click menu is the sub-agent's.
fn sub_row(s: &Rundr, k: &Kit, sub: &Sub) -> El {
    let address = sub.address.clone();
    let shown = s.is_peeking() == Some(sub.address.as_str());
    let status = word(sub.mark);
    let said = [Some(sub.title.as_str()), sub.detail.as_deref(), (!status.is_empty()).then_some(status)].into_iter().flatten().collect::<Vec<_>>();
    let mut r = Row::new(format!("sub-{address}"), sub.title.clone()).small().quiet(true).ground(Ground::Layer1).depth(u8::try_from(sub.depth).unwrap_or(u8::MAX)).selected(shown).lead(mark(k, &address, sub.mark));
    // The row says the name and the status word; the sentence of what it is doing is in the tooltip.
    if !status.is_empty() {
        r = r.detail(status.to_owned());
    }
    if let Some(ms) = sub.elapsed_ms {
        r = r.mark(Mark::Time(rundr_ui::when::short(ms))).mark_key(format!("sub-time-{address}"));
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
    let took = sub.elapsed_ms.map(|ms| format!("{} running", rundr_ui::when::duration(ms)));
    rundr_ui::widgets::tip_row(e, &said.into_iter().map(str::to_owned).chain(took).collect::<Vec<_>>().join("\n"))
}
