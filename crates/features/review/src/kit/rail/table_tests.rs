//! The pointer's transitions on the rail: every state against every event.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Hovering { .. } => "Hovering",
        State::Scrubbing { .. } => "Scrubbing",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Move { .. } => "Move",
        Event::Leave => "Leave",
        Event::Press { .. } => "Press",
        Event::Drag { .. } => "Drag",
        Event::Release => "Release",
        Event::Reset => "Reset",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Idle => "Idle".to_owned(),
        State::Hovering { frac, row } => format!("Hovering({frac:.3}, row {row})"),
        State::Scrubbing { frac, row, grab, track } => format!("Scrubbing({frac:.3}, row {row}, grab {grab}, track {track})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let fx = step(&mut s, e);
    let asked: Vec<String> = fx.jump.map(|r| format!("jump {r}")).into_iter().chain(fx.redraw.then(|| "redraw".to_owned())).collect();
    outcome(&before, &show(&s), &asked)
}

const EVENTS: [&str; 10] = ["move elsewhere", "move to the same place", "leave", "press that jumps", "press on the thumb", "drag to another row", "drag far in the same row", "drag a hair in the same row", "release", "reset"];

#[test]
fn every_state_meets_every_event() {
    let table = matrix(
        &EVENTS,
        &[
            (
                "idle",
                &[
                    "Hovering(0.700, row 20) [redraw]",
                    "Hovering(0.502, row 10) [redraw]",
                    "ignored",
                    "Scrubbing(0.200, row 4, grab 8, track 300) [jump 4, redraw]",
                    "Scrubbing(0.300, row 5, grab 2, track 300) [redraw]",
                    "ignored",
                    "ignored",
                    "ignored",
                    "ignored",
                    "ignored",
                ],
            ),
            (
                "hovering",
                &[
                    "Hovering(0.700, row 20) [redraw]",
                    "ignored",
                    "Idle [redraw]",
                    "Scrubbing(0.200, row 4, grab 8, track 300) [jump 4, redraw]",
                    "Scrubbing(0.300, row 5, grab 2, track 300) [redraw]",
                    "ignored",
                    "ignored",
                    "ignored",
                    "Idle [redraw]",
                    "Idle [redraw]",
                ],
            ),
            (
                "scrubbing",
                &[
                    "ignored",
                    "ignored",
                    "ignored",
                    "Scrubbing(0.200, row 4, grab 8, track 300) [jump 4, redraw]",
                    "Scrubbing(0.300, row 5, grab 2, track 300) [redraw]",
                    "Scrubbing(0.600, row 12, grab 3, track 300) [jump 12, redraw]",
                    "Scrubbing(0.550, row 10, grab 3, track 300) [redraw]",
                    "ignored",
                    "Idle [redraw]",
                    "Idle [redraw]",
                ],
            ),
        ],
    );
    machine_table::check(Spec {
        what: "the hunk rail's pointer",
        states: vec![
            ("idle", State::Idle),
            ("hovering", State::Hovering { frac: 0.5, row: 10 }),
            ("scrubbing", State::Scrubbing { frac: 0.5, row: 10, grab: 3.0, track: 300.0 }),
        ],
        events: vec![
            (EVENTS[0], Event::Move { frac: 0.7, row: 20 }),
            (EVENTS[1], Event::Move { frac: 0.502, row: 10 }),
            (EVENTS[2], Event::Leave),
            (EVENTS[3], Event::Press { frac: 0.2, row: 4, grab: 8.0, track: 300.0, jump: true }),
            (EVENTS[4], Event::Press { frac: 0.3, row: 5, grab: 2.0, track: 300.0, jump: false }),
            (EVENTS[5], Event::Drag { frac: 0.6, row: 12 }),
            (EVENTS[6], Event::Drag { frac: 0.55, row: 10 }),
            (EVENTS[7], Event::Drag { frac: 0.502, row: 10 }),
            (EVENTS[8], Event::Release),
            (EVENTS[9], Event::Reset),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Hovering", "Scrubbing"],
        event_variants: &["Move", "Leave", "Press", "Drag", "Release", "Reset"],
        run,
        table: &table,
    });
}
