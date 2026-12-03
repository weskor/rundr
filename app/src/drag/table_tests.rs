//! The drag machine's transitions: every state against every event (geometry is given, never measured).

use super::machine::{Dwell, Effect, Event, Geometry, Intent, SLOP, Source, SpaceRow, State, step};
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn geometry() -> Geometry {
    Geometry {
        strip: Some([0.0, 0.0, 1000.0, 44.0]),
        tabs: vec![("a".into(), [10.0, 8.0, 130.0, 28.0]), ("b".into(), [146.0, 8.0, 130.0, 28.0]), ("c".into(), [282.0, 8.0, 130.0, 28.0])],
        spaces: vec![SpaceRow { space: "sp1".into(), rect: [0.0, 60.0, 260.0, 28.0], accepts: false }, SpaceRow { space: "sp2".into(), rect: [0.0, 90.0, 260.0, 28.0], accepts: true }],
        panes: vec![("p1".into(), [270.0, 60.0, 400.0, 500.0]), ("p2".into(), [680.0, 60.0, 300.0, 500.0])],
    }
}

fn tab(id: &str) -> Source {
    Source::Tab { tab: id.into(), shown: false, alone: false }
}

/// A tab pressed and dragged to `at`.
fn lifted(at: [f32; 2]) -> State {
    let mut state = State::Idle;
    step(&mut state, Event::Down { source: tab("a"), touch: false });
    step(&mut state, Event::Move { at, dx: 40.0, dy: 0.0, grab: [5.0, 5.0], geometry: Some(geometry()), now: 0.0 });
    state
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Pending { .. } => "Pending",
        State::Dragging { .. } => "Dragging",
        State::Dropped => "Dropped",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Down { .. } => "Down",
        Event::Move { .. } => "Move",
        Event::Tick { .. } => "Tick",
        Event::Up => "Up",
        Event::Cancel => "Cancel",
        Event::Press => "Press",
    }
}

fn intent_name(intent: &Intent) -> &'static str {
    match intent {
        Intent::PlaceTab { .. } => "place the tab",
        Intent::JoinSpace { .. } => "join a space",
        Intent::CombineTabs { .. } => "combine tabs",
        Intent::SplitInto { .. } => "split into a pane",
        Intent::MovePane { .. } => "move a pane",
        Intent::PaneToTab { .. } => "pane to a tab",
        Intent::MoveSpace { .. } => "move a space",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Dragging { dwell, intent, .. } => {
            let dwell = match dwell {
                Dwell::None => "no dwell".to_owned(),
                Dwell::Waiting { tab, .. } => format!("waiting on {tab}"),
                Dwell::Armed(tab) => format!("armed on {tab}"),
            };
            format!("Dragging({dwell}, {})", intent.as_ref().map_or("no target", intent_name))
        }
        other => state_variant(other).to_owned(),
    }
}

fn effect(e: &Effect) -> Vec<String> {
    match e {
        Effect::None => Vec::new(),
        Effect::Redraw { wake_after: Some(d) } => vec![format!("Redraw, wake in {}ms", d.as_millis())],
        Effect::Redraw { wake_after: None } => vec!["Redraw".to_owned()],
        Effect::Click => vec!["Click".to_owned()],
        Effect::Commit { intent } => vec![format!("Commit: {}", intent_name(intent))],
        Effect::Cancelled => vec!["Cancelled".to_owned()],
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effect(&effects))
}

const I: &str = IGNORED;
const MOVED: &str = "Dragging(no dwell, no target) [Redraw]";

#[test]
fn every_state_meets_every_event() {
    let labels = ["down", "move under the slop", "move far, geometry given", "move far, no geometry", "tick before the dwell is due", "tick after the dwell is due", "up", "cancel", "press"];
    // A press becomes a drag only past the slop and with the geometry measured; a drag follows the pointer, counts a dwell over a tab and arms it; a release commits what it
    // is over, or nothing; the click after a drag is not one.
    let table = machine_table::matrix(
        &labels,
        &[
            ("idle", &["Pending", I, I, I, I, I, I, I, "Idle [Click]"]),
            ("pending", &[I, I, MOVED, I, I, I, "Idle", "Idle", "Idle [Click]"]),
            ("dragging over nothing", &[I, MOVED, MOVED, MOVED, I, I, "Dropped [Cancelled]", "Idle [Cancelled]", I]),
            ("dragging at a pane's edge", &[I, MOVED, MOVED, MOVED, I, I, "Dropped [Commit: split into a pane]", "Idle [Cancelled]", I]),
            ("dragging in the strip", &[I, MOVED, MOVED, MOVED, I, I, "Dropped [Commit: place the tab]", "Idle [Cancelled]", I]),
            ("dragging over a tab, waiting", &[I, MOVED, MOVED, MOVED, "Dragging(waiting on b, no target) [Redraw, wake in 120ms]", "Dragging(armed on b, combine tabs) [Redraw]", "Dropped [Cancelled]", "Idle [Cancelled]", I]),
            ("dropped", &["Pending", I, I, I, I, I, I, I, "Idle"]),
        ],
    );
    machine_table::check(Spec {
        what: "dragging a tab or a pane",
        states: vec![
            ("idle", State::Idle),
            ("pending", State::Pending { source: tab("a"), touch: false }),
            ("dragging over nothing", lifted([20.0, 300.0])),
            ("dragging at a pane's edge", lifted([280.0, 300.0])),
            ("dragging in the strip", lifted([800.0, 20.0])),
            ("dragging over a tab, waiting", lifted([200.0, 20.0])),
            ("dropped", State::Dropped),
        ],
        events: labels
            .into_iter()
            .zip([
                Event::Down { source: tab("b"), touch: false },
                Event::Move { at: [20.0, 20.0], dx: SLOP - 1.0, dy: 0.0, grab: [0.0; 2], geometry: Some(geometry()), now: 0.0 },
                Event::Move { at: [20.0, 300.0], dx: SLOP + 20.0, dy: 0.0, grab: [0.0; 2], geometry: Some(geometry()), now: 0.1 },
                Event::Move { at: [20.0, 300.0], dx: SLOP + 20.0, dy: 0.0, grab: [0.0; 2], geometry: None, now: 0.1 },
                Event::Tick { now: 0.1 },
                Event::Tick { now: 1.0 },
                Event::Up,
                Event::Cancel,
                Event::Press,
            ])
            .collect(),
        state_variant,
        event_variant,
        state_variants: &["Idle", "Pending", "Dragging", "Dropped"],
        event_variants: &["Down", "Move", "Tick", "Up", "Cancel", "Press"],
        run,
        table: &table,
    });
}
