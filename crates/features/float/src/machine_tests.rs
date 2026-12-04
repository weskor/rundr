//! The floating pane: every state against every event, and the rules that are harm if broken (a rect from a bigger window comes back inside, the card never keeps the keyboard when it goes).

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};

const AREA: [f32; 2] = [1000.0, 700.0];
const RECT: Rect = [100.0, 100.0, 480.0, 320.0];

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Docked { .. } => "Docked",
        State::Floating { .. } => "Floating",
        State::Minimised { .. } => "Minimised",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Float { .. } => "Float",
        Event::Dock => "Dock",
        Event::Minimise => "Minimise",
        Event::Restore => "Restore",
        Event::Pressed => "Pressed",
        Event::Take => "Take",
        Event::Yield => "Yield",
        Event::Place { .. } => "Place",
        Event::Fit { .. } => "Fit",
        Event::Gone => "Gone",
    }
}

fn describe(s: &State) -> String {
    match s {
        State::Docked { last } => format!("Docked({last:?})"),
        State::Floating { pane, rect, keys } => format!("Floating({pane} {rect:?} {keys:?})"),
        State::Minimised { pane, rect } => format!("Minimised({pane} {rect:?})"),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn floating(keys: Keys) -> State {
    State::Floating { pane: "p1".into(), rect: RECT, keys }
}

#[test]
fn every_state_meets_every_event() {
    let events = ["float", "float another", "dock", "minimise", "restore", "pressed", "take", "yield", "place", "fit smaller", "gone"];
    let table = matrix(&events, &[
        (
            "docked",
            &[
                "Floating(p1 [504.0, 364.0, 480.0, 320.0] Held) [Save, FocusFloat]",
                "Floating(p2 [504.0, 364.0, 480.0, 320.0] Held) [Save, FocusFloat]",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
            ],
        ),
        (
            "floating, keys away",
            &[
                "ignored",
                "ignored",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save]",
                "Minimised(p1 [100.0, 100.0, 480.0, 320.0]) [Save]",
                "ignored",
                "Floating(p1 [100.0, 100.0, 480.0, 320.0] Held)",
                "Floating(p1 [100.0, 100.0, 480.0, 320.0] Held) [FocusFloat]",
                "ignored",
                "Floating(p1 [0.0, 20.0, 320.0, 200.0] Away)",
                "Floating(p1 [0.0, 0.0, 400.0, 300.0] Away) [Save]",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save]",
            ],
        ),
        (
            "floating, keys held",
            &[
                "ignored",
                "ignored",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save, FocusTerminal]",
                "Minimised(p1 [100.0, 100.0, 480.0, 320.0]) [Save, FocusTerminal]",
                "ignored",
                "ignored",
                "ignored",
                "Floating(p1 [100.0, 100.0, 480.0, 320.0] Away)",
                "Floating(p1 [0.0, 20.0, 320.0, 200.0] Held)",
                "Floating(p1 [0.0, 0.0, 400.0, 300.0] Held) [Save]",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save, FocusTerminal]",
            ],
        ),
        (
            "minimised",
            &[
                "Floating(p1 [100.0, 100.0, 480.0, 320.0] Held) [Save, FocusFloat]",
                "ignored",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save]",
                "ignored",
                "Floating(p1 [100.0, 100.0, 480.0, 320.0] Held) [Save, FocusFloat]",
                "ignored",
                "ignored",
                "ignored",
                "ignored",
                "Minimised(p1 [0.0, 0.0, 400.0, 300.0]) [Save]",
                "Docked(Some([100.0, 100.0, 480.0, 320.0])) [Save]",
            ],
        ),
    ]);
    machine_table::check(Spec {
        what: "a space's floating pane",
        states: vec![
            ("docked", State::Docked { last: None }),
            ("floating, keys away", floating(Keys::Away)),
            ("floating, keys held", floating(Keys::Held)),
            ("minimised", State::Minimised { pane: "p1".into(), rect: RECT }),
        ],
        events: vec![
            ("float", Event::Float { pane: "p1".into(), area: AREA }),
            ("float another", Event::Float { pane: "p2".into(), area: AREA }),
            ("dock", Event::Dock),
            ("minimise", Event::Minimise),
            ("restore", Event::Restore),
            ("pressed", Event::Pressed),
            ("take", Event::Take),
            ("yield", Event::Yield),
            ("place", Event::Place { rect: [-5.0, 20.0, 10.0, 10.0], area: AREA }),
            ("fit smaller", Event::Fit { area: [400.0, 300.0] }),
            ("gone", Event::Gone),
        ],
        state_variant,
        event_variant,
        state_variants: &["Docked", "Floating", "Minimised"],
        event_variants: &["Float", "Dock", "Minimise", "Restore", "Pressed", "Take", "Yield", "Place", "Fit", "Gone"],
        run,
        table: &table,
    });
}

#[test]
fn another_pane_cannot_float_over_the_one_that_does() {
    // The window docks the first and floats the second; the machine alone never drops a floating pane silently.
    for state in [floating(Keys::Away), floating(Keys::Held), State::Minimised { pane: "p1".into(), rect: RECT }] {
        let mut s = state.clone();
        let other = step(&mut s, Event::Float { pane: "p2".into(), area: AREA });
        assert_eq!(s.pane(), Some("p1"));
        assert!(other.is_empty() || s != state);
    }
}

#[test]
fn a_rect_from_a_bigger_window_comes_back_inside() {
    let rect = [1500.0, 900.0, 900.0, 800.0];
    for area in [[1000.0, 700.0], [640.0, 400.0], [300.0, 150.0], [0.0, 0.0]] {
        let [x, y, w, h] = clamp(rect, area);
        assert!(x >= 0.0 && y >= 0.0 && x + w <= area[0] + 0.001 && y + h <= area[1] + 0.001, "{area:?} -> {:?}", [x, y, w, h]);
        assert!(w >= MIN[0].min(area[0]) && h >= MIN[1].min(area[1]), "the floor holds where the area allows it");
    }
    let mut s = State::Floating { pane: "p1".into(), rect, keys: Keys::Away };
    assert_eq!(step(&mut s, Event::Fit { area: [1000.0, 700.0] }), vec![Effect::Save]);
    let (_, r) = s.floating().unwrap();
    assert!(r[0] + r[2] <= 1000.0 && r[1] + r[3] <= 700.0);
}

#[test]
fn a_card_that_stops_floating_gives_the_keyboard_back_and_remembers_its_place() {
    for event in [Event::Dock, Event::Minimise, Event::Gone] {
        let mut s = floating(Keys::Held);
        assert!(step(&mut s, event.clone()).contains(&Effect::FocusTerminal), "{event:?}");
        assert!(!s.has_keys());
    }
    let mut s = floating(Keys::Away);
    step(&mut s, Event::Dock);
    assert_eq!(s, State::Docked { last: Some(RECT) });
    let again = step(&mut s, Event::Float { pane: "p3".into(), area: AREA });
    assert_eq!(s.floating(), Some(("p3", RECT)));
    assert!(again.contains(&Effect::FocusFloat));
}

#[test]
fn a_restart_leaves_the_keyboard_with_the_terminals() {
    assert_eq!(floating(Keys::Held).restored(), floating(Keys::Away));
    assert_eq!(State::Minimised { pane: "p1".into(), rect: RECT }.restored(), State::Minimised { pane: "p1".into(), rect: RECT });
}
