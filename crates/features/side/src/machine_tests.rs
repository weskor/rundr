//! The side region's transitions: every state against every event, then the cases that tell a story.

use super::*;
use rundr_testkit::machine_table::{self, Spec, matrix, outcome};
use rundr_ui::window::Panel::{Agent, Changes, Files};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Closed => "Closed",
        State::Open { .. } => "Open",
        State::Maximised { .. } => "Maximised",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Show { .. } => "Show",
        Event::Toggle { .. } => "Toggle",
        Event::Open { .. } => "Open",
        Event::Select { .. } => "Select",
        Event::CloseTab { .. } => "CloseTab",
        Event::Close => "Close",
        Event::Maximise => "Maximise",
        Event::Restore { .. } => "Restore",
        Event::FocusPanel => "FocusPanel",
        Event::LeavePanel { .. } => "LeavePanel",
        Event::PressedPanel => "PressedPanel",
        Event::Reveal { .. } => "Reveal",
        Event::Measured { .. } => "Measured",
        Event::Withdrawn { .. } => "Withdrawn",
    }
}

/// A state with its data, as a row says it: `Open[front|behind, who has the keyboard]`.
fn describe(s: &State) -> String {
    let tabs = |t: &Tabs| [Some(t.front), t.behind, t.last].into_iter().flatten().map(|p| p.word()).collect::<Vec<_>>().join("|");
    match s {
        State::Closed => "Closed".to_owned(),
        State::Open { tabs: t, focus } => format!("Open[{}, {}]", tabs(t), if *focus == Focus::Panel { "panel" } else { "terminal" }),
        State::Maximised { tabs: t, by } => format!("Max[{}, {}]", tabs(t), if *by == By::Person { "person" } else { "narrow" }),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const EVENTS: [&str; 24] = [
    "show files", "show changes", "show files nofit", "toggle changes", "toggle files", "select files", "select changes", "close changes", "close files", "close region", "maximise", "restore",
    "restore nofit", "focus panel", "leave", "leave nofit", "pressed panel", "reveal", "reveal nofit", "fits", "nofit", "agent gone", "files gone", "open as it was",
];

#[test]
fn every_state_meets_every_event() {
    let both = Tabs { front: Changes, behind: Some(Files), last: None };
    let one = Tabs::one(Changes);
    let agent_over = Tabs { front: Agent, behind: Some(Changes), last: None };
    let table = matrix(&EVENTS, &[
        ("closed", &[
            "Open[files, panel] [Animate, Save, FocusPanel]", "Open[changes, panel] [Animate, Save, FocusPanel]", "Max[files, narrow] [Animate, Save, FocusPanel]",
            "Open[changes, panel] [Animate, Save, FocusPanel]", "Open[files, panel] [Animate, Save, FocusPanel]", "ignored", "ignored", "ignored", "ignored", "ignored",
            "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored",
            "ignored", "ignored", "Open[files|changes, panel] [Animate, Save, FocusPanel]",
        ]),
        ("open, terminal has the keyboard", &[
            "Open[files|changes, panel] [Save, FocusPanel]", "Open[changes, panel] [Save, FocusPanel]", "Open[files|changes, panel] [Save, FocusPanel]",
            "Closed [Animate, Save]", "Open[files|changes, panel] [Save, FocusPanel]", "ignored", "Open[changes, panel] [Save, FocusPanel]", "Closed [Animate, Save]",
            "ignored", "Closed [Animate, Save]", "Max[changes, person] [Animate, Save, FocusPanel]", "ignored", "ignored", "Open[changes, panel] [FocusPanel]",
            "ignored", "ignored", "Open[changes, panel]", "ignored", "ignored", "ignored", "Max[changes, narrow] [Animate, FocusPanel]",
            "ignored", "ignored", "ignored",
        ]),
        ("open, panel has the keyboard", &[
            "Open[files|changes, panel] [Save, FocusPanel]", "Open[changes, panel] [Save, FocusPanel]", "Open[files|changes, panel] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "Open[files|changes, panel] [Save, FocusPanel]", "ignored", "Open[changes, panel] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "ignored", "Closed [Animate, Save, FocusTerminal]", "Max[changes, person] [Animate, Save, FocusPanel]", "ignored",
            "ignored", "ignored", "Open[changes, terminal] [FocusTerminal]", "Open[changes, terminal] [FocusTerminal]", "ignored",
            "Open[changes, terminal] [FocusTerminal]", "Open[changes, terminal] [FocusTerminal]", "ignored", "Max[changes, narrow] [Animate, FocusPanel]",
            "ignored", "ignored", "ignored",
        ]),
        ("open, two panels", &[
            "Open[files|changes, panel] [Save, FocusPanel]", "Open[changes|files, panel] [Save, FocusPanel]", "Open[files|changes, panel] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "Open[files|changes, panel] [Save, FocusPanel]", "Open[files|changes, panel] [Save, FocusPanel]",
            "Open[changes|files, panel] [Save, FocusPanel]", "Open[files, panel] [Save]", "Open[changes, panel] [Save]", "Closed [Animate, Save, FocusTerminal]",
            "Max[changes|files, person] [Animate, Save, FocusPanel]", "ignored", "ignored", "ignored", "Open[changes|files, terminal] [FocusTerminal]",
            "Open[changes|files, terminal] [FocusTerminal]", "ignored", "Open[changes|files, terminal] [FocusTerminal]", "Open[changes|files, terminal] [FocusTerminal]",
            "ignored", "Max[changes|files, narrow] [Animate, FocusPanel]",
            "ignored", "ignored", "ignored",
        ]),
        ("maximised by the person", &[
            "Max[files|changes, person] [Save, FocusPanel]", "Max[changes, person] [Save, FocusPanel]", "Max[files|changes, person] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "Max[files|changes, person] [Save, FocusPanel]", "ignored", "Max[changes, person] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "ignored", "Closed [Animate, Save, FocusTerminal]", "ignored", "Open[changes, panel] [Animate, Save, FocusPanel]",
            "ignored", "ignored", "Open[changes, terminal] [Animate, Save, FocusTerminal]", "ignored", "ignored",
            "Open[changes, terminal] [Animate, Save, FocusTerminal]", "Closed [Animate, Save, FocusTerminal]", "ignored", "ignored",
            "ignored", "ignored", "ignored",
        ]),
        ("maximised by a narrow window", &[
            "Max[files|changes, narrow] [Save, FocusPanel]", "Max[changes, narrow] [Save, FocusPanel]", "Max[files|changes, narrow] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "Max[files|changes, narrow] [Save, FocusPanel]", "ignored", "Max[changes, narrow] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "ignored", "Closed [Animate, Save, FocusTerminal]", "ignored", "ignored", "ignored", "ignored", "ignored",
            "ignored", "ignored", "Closed [Animate, Save, FocusTerminal]", "Closed [Animate, Save, FocusTerminal]", "Open[changes, panel] [Animate]", "ignored",
            "ignored", "ignored", "ignored",
        ]),
        ("maximised, two panels", &[
            "Max[files|changes, person] [Save, FocusPanel]", "Max[changes|files, person] [Save, FocusPanel]", "Max[files|changes, person] [Save, FocusPanel]",
            "Closed [Animate, Save, FocusTerminal]", "Max[files|changes, person] [Save, FocusPanel]", "Max[files|changes, person] [Save, FocusPanel]",
            "Max[changes|files, person] [Save, FocusPanel]", "Max[files, person] [Save]", "Max[changes, person] [Save]", "Closed [Animate, Save, FocusTerminal]",
            "ignored", "Open[changes|files, panel] [Animate, Save, FocusPanel]", "ignored", "ignored", "Open[changes|files, terminal] [Animate, Save, FocusTerminal]",
            "ignored", "ignored", "Open[changes|files, terminal] [Animate, Save, FocusTerminal]", "Closed [Animate, Save, FocusTerminal]", "ignored", "ignored",
            "ignored", "ignored", "ignored",
        ]),
        ("open, the agent over the changes", &[
            "Open[files|agent|changes, panel] [Save, FocusPanel]", "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent|changes, panel] [Save, FocusPanel]",
            "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent|changes, panel] [Save, FocusPanel]", "ignored", "Open[changes|agent, panel] [Save, FocusPanel]",
            "Open[agent, panel] [Save]", "ignored", "Closed [Animate, Save, FocusTerminal]", "Max[agent|changes, person] [Animate, Save, FocusPanel]", "ignored", "ignored",
            "ignored", "Open[agent|changes, terminal] [FocusTerminal]", "Open[agent|changes, terminal] [FocusTerminal]", "ignored", "Open[agent|changes, terminal] [FocusTerminal]",
            "Open[agent|changes, terminal] [FocusTerminal]", "ignored", "Max[agent|changes, narrow] [Animate, FocusPanel]", "ignored", "ignored", "ignored",
        ]),
        ("open, only the agent", &[
            "Open[files|agent, panel] [Save, FocusPanel]", "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent, panel] [Save, FocusPanel]",
            "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent, panel] [Save, FocusPanel]", "ignored", "ignored", "ignored", "ignored",
            "Closed [Animate, Save, FocusTerminal]", "Max[agent, person] [Animate, Save, FocusPanel]", "ignored", "ignored", "ignored", "Open[agent, terminal] [FocusTerminal]",
            "Open[agent, terminal] [FocusTerminal]", "ignored", "Open[agent, terminal] [FocusTerminal]", "Open[agent, terminal] [FocusTerminal]", "ignored",
            "Max[agent, narrow] [Animate, FocusPanel]", "ignored", "ignored", "ignored",
        ]),
        ("open, the agent over the changes, terminal has the keyboard", &[
            "Open[files|agent|changes, panel] [Save, FocusPanel]", "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent|changes, panel] [Save, FocusPanel]",
            "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent|changes, panel] [Save, FocusPanel]", "ignored", "Open[changes|agent, panel] [Save, FocusPanel]",
            "Open[agent, terminal] [Save]", "ignored", "Closed [Animate, Save]", "Max[agent|changes, person] [Animate, Save, FocusPanel]", "ignored", "ignored",
            "Open[agent|changes, panel] [FocusPanel]", "ignored", "ignored", "Open[agent|changes, panel]", "ignored", "ignored", "ignored",
            "Max[agent|changes, narrow] [Animate, FocusPanel]", "Open[changes, terminal] [Save]", "ignored", "ignored",
        ]),
        ("open, only the agent, terminal has the keyboard", &[
            "Open[files|agent, panel] [Save, FocusPanel]", "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent, panel] [Save, FocusPanel]",
            "Open[changes|agent, panel] [Save, FocusPanel]", "Open[files|agent, panel] [Save, FocusPanel]", "ignored", "ignored", "ignored", "ignored",
            "Closed [Animate, Save]", "Max[agent, person] [Animate, Save, FocusPanel]", "ignored", "ignored", "Open[agent, panel] [FocusPanel]", "ignored", "ignored",
            "Open[agent, panel]", "ignored", "ignored", "ignored", "Max[agent, narrow] [Animate, FocusPanel]", "Closed [Animate, Save]", "ignored", "ignored",
        ]),
        ("maximised by a narrow window, the agent over the changes", &[
            "Max[files|agent|changes, narrow] [Save, FocusPanel]", "Max[changes|agent, narrow] [Save, FocusPanel]", "Max[files|agent|changes, narrow] [Save, FocusPanel]",
            "Max[changes|agent, narrow] [Save, FocusPanel]", "Max[files|agent|changes, narrow] [Save, FocusPanel]", "ignored", "Max[changes|agent, narrow] [Save, FocusPanel]",
            "Max[agent, narrow] [Save]", "ignored", "Closed [Animate, Save, FocusTerminal]", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored",
            "Closed [Animate, Save, FocusTerminal]", "Closed [Animate, Save, FocusTerminal]", "Open[agent|changes, panel] [Animate]", "ignored", "ignored", "ignored", "ignored",
        ]),
    ]);
    let (closed, term, panel) = (State::Closed, State::Open { tabs: one, focus: Focus::Terminal }, State::Open { tabs: one, focus: Focus::Panel });
    machine_table::check(Spec {
        what: "the side region",
        states: vec![
            ("closed", closed),
            ("open, terminal has the keyboard", term),
            ("open, panel has the keyboard", panel),
            ("open, two panels", State::Open { tabs: both, focus: Focus::Panel }),
            ("maximised by the person", State::Maximised { tabs: one, by: By::Person }),
            ("maximised by a narrow window", State::Maximised { tabs: one, by: By::Narrow }),
            ("maximised, two panels", State::Maximised { tabs: both, by: By::Person }),
            ("open, the agent over the changes", State::Open { tabs: agent_over, focus: Focus::Panel }),
            ("open, only the agent", State::Open { tabs: Tabs::one(Agent), focus: Focus::Panel }),
            ("maximised by a narrow window, the agent over the changes", State::Maximised { tabs: agent_over, by: By::Narrow }),
            ("open, the agent over the changes, terminal has the keyboard", State::Open { tabs: agent_over, focus: Focus::Terminal }),
            ("open, only the agent, terminal has the keyboard", State::Open { tabs: Tabs::one(Agent), focus: Focus::Terminal }),
        ],
        events: vec![
            ("show files", Event::Show { panel: Files, fits: true }),
            ("show changes", Event::Show { panel: Changes, fits: true }),
            ("show files nofit", Event::Show { panel: Files, fits: false }),
            ("toggle changes", Event::Toggle { panel: Changes, fits: true }),
            ("toggle files", Event::Toggle { panel: Files, fits: true }),
            ("select files", Event::Select { panel: Files }),
            ("select changes", Event::Select { panel: Changes }),
            ("close changes", Event::CloseTab { panel: Changes }),
            ("close files", Event::CloseTab { panel: Files }),
            ("close region", Event::Close),
            ("maximise", Event::Maximise),
            ("restore", Event::Restore { fits: true }),
            ("restore nofit", Event::Restore { fits: false }),
            ("focus panel", Event::FocusPanel),
            ("leave", Event::LeavePanel { fits: true }),
            ("leave nofit", Event::LeavePanel { fits: false }),
            ("pressed panel", Event::PressedPanel),
            ("reveal", Event::Reveal { fits: true }),
            ("reveal nofit", Event::Reveal { fits: false }),
            ("fits", Event::Measured { fits: true }),
            ("nofit", Event::Measured { fits: false }),
            ("agent gone", Event::Withdrawn { panel: Agent }),
            ("files gone", Event::Withdrawn { panel: Files }),
            ("open as it was", Event::Open { tabs: Tabs { front: Files, behind: Some(Changes), last: None }, fits: true }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Closed", "Open", "Maximised"],
        event_variants: &["Show", "Toggle", "Open", "Select", "CloseTab", "Close", "Maximise", "Restore", "FocusPanel", "LeavePanel", "PressedPanel", "Reveal", "Measured", "Withdrawn"],
        run,
        table: &table,
    });
}

/// Content that goes never moves the keyboard: no state and no panel's `Withdrawn` yields `FocusTerminal`, and while the keyboard is in the panel or the region is maximised the state does not change.
#[test]
fn content_that_goes_never_moves_the_keyboard() {
    let all = [Changes, Files, Agent];
    let tabs = [Tabs::one(Changes), Tabs::one(Agent), Tabs { front: Agent, behind: Some(Changes), last: None }, Tabs { front: Changes, behind: Some(Agent), last: Some(Files) }];
    let mut states = vec![State::Closed];
    for t in tabs {
        states.extend([State::Open { tabs: t, focus: Focus::Terminal }, State::Open { tabs: t, focus: Focus::Panel }, State::Maximised { tabs: t, by: By::Person }, State::Maximised { tabs: t, by: By::Narrow }]);
    }
    for state in states {
        for panel in all {
            let mut s = state;
            let effects = step(&mut s, Event::Withdrawn { panel });
            assert!(!effects.contains(&Effect::FocusTerminal), "{} + Withdrawn {panel:?} gave the keyboard to the terminal", describe(&state));
            if state.owner() == Owner::Panel {
                assert_eq!((s, effects.len()), (state, 0), "{} + Withdrawn {panel:?} changed something under the person's hands", describe(&state));
            }
        }
    }
}

fn after(mut s: State, events: &[Event]) -> State {
    for e in events {
        step(&mut s, *e);
    }
    s
}

#[test]
fn a_narrow_window_maximises_and_a_wider_one_restores_what_the_person_did_not_maximise() {
    let shown = after(State::Closed, &[Event::Show { panel: Changes, fits: true }]);
    // The window narrows: maximised by the window; it widens: side by side again, the keyboard in the panel.
    let narrow = after(shown, &[Event::Measured { fits: false }]);
    assert_eq!(describe(&narrow), "Max[changes, narrow]");
    assert_eq!(describe(&after(narrow, &[Event::Measured { fits: true }])), "Open[changes, panel]");
    // Maximised by hand, the same widening leaves it maximised.
    let by_hand = after(shown, &[Event::Maximise, Event::Measured { fits: false }, Event::Measured { fits: true }]);
    assert_eq!(describe(&by_hand), "Max[changes, person]");
}

#[test]
fn escape_at_the_top_of_a_panel_gives_the_keyboard_back_and_keeps_the_panel() {
    let mut s = after(State::Closed, &[Event::Show { panel: Files, fits: true }]);
    assert_eq!(s.owner(), Owner::Panel);
    assert_eq!(step(&mut s, Event::LeavePanel { fits: true }), vec![Effect::FocusTerminal]);
    assert_eq!((s.owner(), s.front()), (Owner::Terminal, Some(Files)));
    // A panel that cannot sit beside the terminals has no terminal to give the keyboard to: Escape does nothing there.
    let mut narrow = after(State::Closed, &[Event::Show { panel: Files, fits: false }]);
    assert!(step(&mut narrow, Event::LeavePanel { fits: false }).is_empty());
    assert!(narrow.is_maximised());
}

#[test]
fn the_region_never_holds_a_panel_it_has_no_tab_for() {
    let mut s = after(State::Closed, &[Event::Show { panel: Changes, fits: true }, Event::Show { panel: Files, fits: true }]);
    assert_eq!(s.tabs(), Some(Tabs { front: Files, behind: Some(Changes), last: None }));
    step(&mut s, Event::CloseTab { panel: Files });
    assert_eq!(s.tabs(), Some(Tabs::one(Changes)));
    step(&mut s, Event::CloseTab { panel: Changes });
    assert_eq!(s, State::Closed);
    // A restart restores the region with the keyboard in the terminals.
    assert_eq!(State::Open { tabs: Tabs::one(Files), focus: Focus::Panel }.restored(), State::Open { tabs: Tabs::one(Files), focus: Focus::Terminal });
}
