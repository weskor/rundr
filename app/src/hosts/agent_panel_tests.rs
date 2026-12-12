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

#[test]
fn a_press_in_the_panel_is_the_answer_the_engine_holds_for_the_wait_and_the_panel_draws_it_as_sent() {
    let home = rundr_testkit::tmp::Tmp::new("agent-live");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "agent-live").expect("the scene");
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    poll(&mut rt);

    let Wait::Pending { seq } = waiting(&mut rt) else { panic!("the engine holds what t1 shows, unanswered") };
    assert!(has(&rt, "agent-go") && !has(&rt, "agent-sent"), "the form is up and nothing was sent");

    // The person picks the second option, types a note, and presses the primary button.
    tap(&mut rt, "agent-which-1");
    tap(&mut rt, "agent-note-field");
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
