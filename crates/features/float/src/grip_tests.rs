//! The gesture on the floating card: every state against every event, and the floors and edges.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

const AREA: [f32; 2] = [1000.0, 700.0];
const FROM: Rect = [500.0, 300.0, 400.0, 300.0];
const SE: Grip = Grip::Size { x: Some(Side::Far), y: Some(Side::Far) };

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Active { .. } => "Active",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Down { .. } => "Down",
        Event::Move { .. } => "Move",
        Event::Up { .. } => "Up",
    }
}

fn run(mut s: State, e: Event) -> String {
    let describe = |s: &State| match s {
        State::Idle => "Idle".to_owned(),
        State::Active { grip, press, from } => format!("Active({grip:?} at {press:?} from {from:?})"),
    };
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[test]
fn every_state_meets_every_event() {
    let active = "Active(Move at [510.0, 310.0] from [500.0, 300.0, 400.0, 300.0])";
    let events = ["press", "move", "release", "cancel"];
    let table = matrix(&events, &[
        ("idle", &[active, "ignored", "ignored", "ignored"]),
        ("active", &["ignored", "Active(Move at [510.0, 310.0] from [500.0, 300.0, 400.0, 300.0]) [Place([520.0, 330.0, 400.0, 300.0])]", "Idle [Settled]", "Idle [Place([500.0, 300.0, 400.0, 300.0]), Settled]"]),
    ]);
    machine_table::check(Spec {
        what: "the gesture on the floating card",
        states: vec![("idle", State::Idle), ("active", State::Active { grip: Grip::Move, press: [510.0, 310.0], from: FROM })],
        events: vec![
            ("press", Event::Down { grip: Grip::Move, at: [510.0, 310.0], rect: FROM }),
            ("move", Event::Move { at: [530.0, 340.0], area: AREA }),
            ("release", Event::Up { cancelled: false }),
            ("cancel", Event::Up { cancelled: true }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Idle", "Active"],
        event_variants: &["Down", "Move", "Up"],
        run,
        table: &table,
    });
}

fn drag(grip: Grip, by: [f32; 2]) -> Rect {
    let mut s = State::Idle;
    step(&mut s, Event::Down { grip, at: [0.0, 0.0], rect: FROM });
    match step(&mut s, Event::Move { at: by, area: AREA }).as_slice() {
        [Effect::Place(r)] => *r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn sizing_keeps_the_floor_and_the_area() {
    // The corner shrinks the card to 320 by 200 and no further, and does not push the far edge out of the area.
    assert_eq!(drag(SE, [-500.0, -500.0]), [500.0, 300.0, 320.0, 200.0]);
    assert_eq!(drag(SE, [900.0, 900.0]), [500.0, 300.0, 500.0, 400.0]);
    // The near edges hold the far ones: the card grows left and up to the area's edge, shrinks to the floor.
    let nw = Grip::Size { x: Some(Side::Near), y: Some(Side::Near) };
    assert_eq!(drag(nw, [-900.0, -900.0]), [0.0, 0.0, 900.0, 600.0]);
    assert_eq!(drag(nw, [900.0, 900.0]), [580.0, 400.0, 320.0, 200.0]);
    // An edge moves one axis only.
    assert_eq!(drag(Grip::Size { x: Some(Side::Far), y: None }, [40.0, 40.0]), [500.0, 300.0, 440.0, 300.0]);
}

#[test]
fn moving_keeps_the_card_whole_in_the_area() {
    assert_eq!(drag(Grip::Move, [900.0, 900.0]), [600.0, 400.0, 400.0, 300.0]);
    assert_eq!(drag(Grip::Move, [-900.0, -900.0]), [0.0, 0.0, 400.0, 300.0]);
}
