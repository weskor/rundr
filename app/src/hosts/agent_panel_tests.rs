//! The Agent panel's loop in one process, with the window's own code and no socket: a spec is shown to the scene's own engine as an agent's `rundr show` does, a person presses in the panel, and the
//! engine holds the answer that `rundr show --wait` would read while the panel draws it as sent. The three halves (the engine's table, the panel's form and the command that carries the answer) were
//! built apart, and each was tried with a stand-in for the others; this is the only place they meet.

use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rundr_show::{Given, Wait};

use crate::state::{Host, Rundr};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The window's poll: the panel follows what the engine's table says now.
fn poll(rt: &mut Runtime<Rundr>) {
    rt.update(|s, tx| {
        s.poll_automations();
        rundr_feature_agent_panel::tick(s, tx);
    });
    frames(rt, 3);
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn words(rt: &Runtime<Rundr>) -> String {
    rt.elements().iter().filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

fn waiting(rt: &mut Runtime<Rundr>) -> Wait {
    rt.state.automations.as_mut().and_then(|a| a.client.local_engine()).expect("the scene's engine is in this process").show_wait("t1")
}

fn window(scene: &str) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new("agent-live");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).expect("the scene");
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    poll(&mut rt);
    (rt, home)
}

#[test]
fn a_press_in_the_panel_is_the_answer_the_engine_holds_for_the_wait_and_the_panel_draws_it_as_sent() {
    let (mut rt, _home) = window("agent-live");
    // The window's first look at a showing under the panel is a showing that arrived: a pick or a press takes nothing for its first 400 ms, and the person has had them by now.
    let arrived = rt.state.activity_clock.now();
    rt.state.activity_clock.pin(arrived + rundr_feature_agent_panel::machine::DWELL_MS as u64);

    let Wait::Pending { seq } = waiting(&mut rt) else { panic!("the engine holds what t1 shows, unanswered") };
    assert!(has(&rt, "agent-go") && !has(&rt, "agent-sent"), "the form is up and nothing was sent");

    // The person picks the second option, types a note, and presses the primary button.
    tap(&mut rt, "agent-which-1");
    tap(&mut rt, &format!("agent-note-field-{seq}"));
    rt.key(KeyEvent { key: Key::Text("only the term one".into()), mods: Mods::default() });
    frames(&mut rt, 3);
    tap(&mut rt, "agent-go");
    poll(&mut rt);

    let Wait::Answered { seq: answered, answer } = waiting(&mut rt) else { panic!("the press reached the engine as an answer") };
    assert_eq!(answered, seq, "to the showing it was given to");
    assert_eq!((answer.element.as_str(), &answer.value), ("go", &Given::One("fix".to_owned())), "the button's own value");
    assert_eq!(answer.values.get("which"), Some(&Given::One("term".to_owned())), "the option picked");
    assert_eq!(answer.values.get("note"), Some(&Given::One("only the term one".to_owned())), "the text typed");
    let drawn = words(&rt);
    assert!(drawn.contains("Fix the failures") && has(&rt, "agent-sent"), "the panel draws what was sent: {drawn}");
    assert!(!drawn.contains("Not sent"), "{drawn}");
}

/// The agent in `t1` shows the same form again to the scene's engine: the number of the new showing.
fn reshow(rt: &mut Runtime<Rundr>) -> u64 {
    let at = rundr_feature_agent_panel::fixtures::NOW;
    let spec = rundr_feature_agent_panel::fixtures::form().to_string();
    let seq = rt.state.automations.as_mut().expect("the scene's engine").client.show_in_process("t1", &spec, at).expect("the engine takes it");
    poll(rt);
    seq
}

fn answered_seq(rt: &mut Runtime<Rundr>) -> Option<u64> {
    match waiting(rt) {
        Wait::Answered { seq, .. } => Some(seq),
        _ => None,
    }
}

/// A press the old controls made, a press in the first 400 ms of a showing that replaced another, and the keyboard of the old field: none of them answers the new showing.
#[test]
fn a_new_showing_is_not_answered_by_a_press_meant_for_the_old_one_or_in_its_first_400_ms_or_by_the_old_field() {
    use rundr_feature_agent_panel::{machine::DWELL_MS, send};
    let (mut rt, _home) = window("agent-live");
    let Wait::Pending { seq: first } = waiting(&mut rt) else { panic!("the engine holds the first showing") };
    tap(&mut rt, &format!("agent-note-field-{first}"));
    // The field's own text input is the element that holds the keyboard.
    let typing = |rt: &Runtime<Rundr>| rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some("input"));
    assert!(typing(&rt), "the keyboard is in the first showing's field");

    let second = reshow(&mut rt);
    frames(&mut rt, 3);
    assert_ne!(second, first);
    assert!(has(&rt, &format!("agent-note-field-{second}")) && !has(&rt, &format!("agent-note-field-{first}")));
    assert!(!typing(&rt), "the keyboard did not move into the new showing's field");

    let arrived = rt.state.activity_clock.now();
    // The first 400 ms: nothing is taken, though the controls are drawn as live.
    rt.state.activity_clock.pin(arrived + 399);
    rt.update(|s, _| send(s, "t1", second, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), None, "a press 399 ms after the replace answers nothing");
    // After them, a press the old controls were drawn for is refused by its number; the new one's goes.
    rt.state.activity_clock.pin(arrived + DWELL_MS as u64);
    rt.update(|s, _| send(s, "t1", first, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), None, "a press built for number {first} sends nothing while the terminal shows {second}");
    rt.update(|s, _| send(s, "t1", second, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), Some(second), "the press for the showing that is there goes, 400 ms after it came");
}

/// The first 400 ms are for every showing that arrives under a panel in view, also the one after a clear (the form was dropped by then): a press that lands there sends nothing.
#[test]
fn a_showing_that_comes_after_a_clear_under_the_panel_takes_no_press_in_its_first_400_ms() {
    use rundr_feature_agent_panel::{machine::DWELL_MS, send};
    use rundr_feature_side::machine::Event;
    let (mut rt, _home) = window("agent-live");
    // The keyboard is in the panel, so the emptied panel stays in view (with the keyboard in the terminals the region lets go of the tab, and what comes next arrives under no panel).
    rt.update(|s, tx| { s.side_event(Event::FocusPanel, tx); });
    rt.state.automations.as_mut().expect("the scene's engine").client.pretend_show(rundr_feature_agent_panel::Snapshot::default());
    poll(&mut rt);
    let seq = reshow(&mut rt);
    frames(&mut rt, 3);
    let arrived = rt.state.activity_clock.now();
    rt.state.activity_clock.pin(arrived + DWELL_MS as u64 - 1);
    rt.update(|s, _| send(s, "t1", seq, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), None, "a press 399 ms after the first showing after a clear answers nothing");
    rt.state.activity_clock.pin(arrived + DWELL_MS as u64);
    rt.update(|s, _| send(s, "t1", seq, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), Some(seq));
}

/// What goes never moves the keyboard: the tab stays while the keyboard is in the panel (drawing that nothing is shown), and leaves, once, when the person has gone to the terminals.
#[test]
fn the_tab_of_content_that_went_stays_while_the_keyboard_is_in_the_panel_and_goes_after_it_left() {
    use rundr_feature_side::{Focus, State, machine::Event};
    use rundr_ui::window::Panel;
    let (mut rt, _home) = window("agent-live");
    let side = |rt: &Runtime<Rundr>| rt.state.side_state();
    rt.update(|s, tx| { s.side_event(Event::FocusPanel, tx); });
    assert!(matches!(side(&rt), State::Open { focus: Focus::Panel, .. }), "the keyboard is in the panel");
    rt.state.automations.as_mut().expect("the scene's engine").client.pretend_show(rundr_feature_agent_panel::Snapshot::default());
    poll(&mut rt);
    assert!(side(&rt).has(Panel::Agent) && matches!(side(&rt), State::Open { focus: Focus::Panel, .. }), "the tab stays and the keyboard with it");
    assert!(has(&rt, "agent-nothing"), "the panel says that nothing is shown");
    rt.update(|s, tx| { s.side_event(Event::LeavePanel { fits: true }, tx); });
    poll(&mut rt);
    assert!(!side(&rt).has(Panel::Agent), "the keyboard went to the terminals: the tab leaves");
}

/// What the engine holds of an ask is what its notification says: a replaced showing takes the old question's notification, and an answer takes it, with no help from the panel being in front (the window is behind).
#[test]
fn an_asks_notification_goes_when_its_showing_is_replaced_or_answered() {
    use crate::alerts::{Sent, take_sent};
    let (mut rt, _home) = window("agent-live");
    let arrived = rt.state.activity_clock.now();
    rt.state.activity_clock.pin(arrived + rundr_feature_agent_panel::machine::DWELL_MS as u64);
    rt.state.window_active = false;
    let _ = take_sent();
    rt.state.model.note_posted("t1", rundr_core::model::Posted::Ask);
    poll(&mut rt);
    assert!(!take_sent().iter().any(|x| matches!(x, Sent::Removed(_))), "the same showing: still asking");
    let second = reshow(&mut rt);
    let sent = take_sent();
    assert!(sent.contains(&Sent::Removed("ask-t1".into())), "replaced: {sent:?}");
    rt.state.model.note_posted("t1", rundr_core::model::Posted::Ask);
    let arrived = rt.state.activity_clock.now();
    rt.state.activity_clock.pin(arrived + rundr_feature_agent_panel::machine::DWELL_MS as u64);
    rt.update(|s, _| rundr_feature_agent_panel::send(s, "t1", second, "go"));
    poll(&mut rt);
    assert_eq!(answered_seq(&mut rt), Some(second), "the press was the answer");
    let sent = take_sent();
    assert!(sent.contains(&Sent::Removed("ask-t1".into())), "answered: {sent:?}");
}
