//! "Tell the agent" is now an automation: the window's side of it. The old per-space switches become one automation per space once; a request event then reaches the agent through the engine
//! (typed plain, never while the person typed in that terminal, Enter only where the automation's mode says so); nothing of it is left in the menus and commands. The rules themselves
//! (a message a minute, joining, the text cleaned) are tested in `rundr-automations`.

use super::tell::*;
use super::tests::{answer, at, info, look};
use crate::state::Rundr;
use rundr_explain::forge::{Checks, Review};
use rundr_explain::model::Forge;
use serde_json::json;
use std::time::{Duration, Instant};

/// The instant these tests are at.
const T0: i64 = 1_800_000_000_000;

/// A window over the `change-review` scene: `sp1` has two tabs (panes `p1` on terminal `t1`, `p2` on `t2`) and `sp2` one (`p3` on `t3`). Its config folder is its own.
fn window(name: &str) -> (Rundr, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("tell-{name}"));
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "change-review").unwrap();
    build(&mut s);
    s.settings.notifications = false;
    s.activity_clock.pin(T0 as u64);
    (s, home)
}

/// Terminal `address` runs an agent and `pane` shows it.
fn agent(s: &mut Rundr, pane: &str, address: &str) {
    s.model.set_word(address, Some("idle".into()), Some("claude-code".into()), true);
    s.live.insert(
        address.to_owned(),
        json!({ "state": "live", "status": "idle", "status_ms": T0 - 60_000, "report": { "state": "idle", "app": "claude-code" }, "program": { "agent": true, "name": "Claude Code", "key": "claude" } }),
    );
    let term = rundr_term::Terminal::new(crate::theme::terminal_config(&s.settings, s.dark()));
    s.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
    crate::scenes::agent::install(s, address, crate::scenes::agent::SceneAgent::idle());
}

/// The window's clock goes on in half seconds for ten seconds, polling the automations at each: the delivery machine looks at a screen twice, 400 ms apart.
fn turns(s: &mut Rundr) {
    for turn in 1..=20 {
        s.activity_clock.pin((T0 + turn * 500) as u64);
        s.poll_automations();
    }
}

fn typed(s: &Rundr, space: &str) -> Option<Vec<u8>> {
    s.tell.last(space).map(|(_, bytes)| bytes.clone())
}

/// What a poll of `sp1`'s request finds: first a request with its checks passing (nothing is news), then the same one failing.
fn the_checks_fail(s: &mut Rundr) {
    let t0 = Instant::now();
    let l = look("fix", "a1");
    let wants = vec![("sp1".to_owned(), l.clone())];
    s.requests.plan(&wants, t0);
    answer(&mut s.requests, "sp1", &l, Ok(Some(info(Forge::Gitlab, 565, Checks::Passing, Review::Pending))), t0, 0);
    s.requests.plan(&wants, at(t0, 100));
    answer(&mut s.requests, "sp1", &l, Ok(Some(info(Forge::Gitlab, 565, Checks::Failing, Review::Pending))), t0, 100);
}

fn tell_of(s: &Rundr) -> Vec<(String, bool)> {
    let engine = &s.automations.as_ref().expect("open").engine;
    engine
        .definitions()
        .iter()
        .filter(|d| d.name == "Tell the agent")
        .map(|d| (d.directory.clone().unwrap_or_default(), d.mode == rundr_automations::model::Mode::Enter))
        .collect()
}

#[test]
fn the_old_switches_become_one_automation_per_space_once_and_the_switches_are_gone() {
    let (mut s, _home) = window("migrate");
    s.ui.tell.insert("sp1".into(), Setting { on: true, enter: true });
    s.ui.tell.insert("sp2".into(), Setting { on: false, enter: true });
    s.automations_open();
    s.poll_automations();
    let made = tell_of(&s);
    assert_eq!(made.len(), 1, "only the space that had Tell the agent on: {made:?}");
    assert!(made[0].1, "its Enter choice is the automation's mode");
    // Once: a second look changes nothing, and a deleted one does not come back.
    s.poll_automations();
    assert_eq!(tell_of(&s).len(), 1);
    let id = s.automations.as_ref().unwrap().engine.definitions().iter().find(|d| d.name == "Tell the agent").unwrap().id.clone();
    let now = rundr_core::model::now_ms() as i64;
    s.automations.as_mut().unwrap().engine.delete(&id, now).expect("delete");
    s.poll_automations();
    assert!(tell_of(&s).is_empty(), "migrated once");
    // The defaults are shipped paused.
    let engine = &s.automations.as_ref().unwrap().engine;
    assert!(engine.definitions().iter().filter(|d| d.id.starts_with("aut_default-")).all(|d| d.status == rundr_automations::model::Status::Paused));
    // Nothing of the switches is left in the commands.
    assert!(crate::commands::COMMANDS.iter().all(|c| !c.name.starts_with("request.tell")), "the commands are gone");
}

#[test]
fn a_request_event_reaches_the_agent_only_through_an_automation_typed_plain_with_no_enter() {
    let (mut s, _home) = window("event");
    agent(&mut s, "p1", "t1");
    s.automations_open();
    s.poll_automations();
    the_checks_fail(&mut s);
    s.poll_automations();
    assert_eq!(typed(&s, "sp1"), None, "no automation: the event is a toast and nothing else");
    // The person had Tell the agent on for the space: it is migrated, and the line is typed as before.
    let (mut s, _home) = window("event-on");
    agent(&mut s, "p1", "t1");
    s.ui.tell.insert("sp1".into(), Setting { on: true, enter: false });
    s.automations_open();
    s.poll_automations();
    the_checks_fail(&mut s);
    turns(&mut s);
    let bytes = typed(&s, "sp1").expect("typed into the agent");
    // The window's own terminal asked for bracketed paste (the agent stands in for Claude Code's): the text goes in between its marks, and nothing else is a control byte.
    let text = String::from_utf8(bytes).unwrap().replace("\u{1b}[200~", "").replace("\u{1b}[201~", "");
    assert!(text.starts_with("[rundr] !565: ") && text.ends_with(". See Overview."), "{text}");
    assert!(!text.bytes().any(|b| b < 0x20), "no control byte at all: no newline, no escape: {text:?}");
    assert_eq!(s.autos.scene_agents["t1"].input, text, "and it is what is on the agent's input line, not sent");
}

#[test]
fn enter_is_the_automations_mode_the_one_control_byte_typed() {
    let (mut s, _home) = window("enter");
    agent(&mut s, "p1", "t1");
    s.ui.tell.insert("sp1".into(), Setting { on: true, enter: true });
    s.automations_open();
    s.poll_automations();
    the_checks_fail(&mut s);
    turns(&mut s);
    // Enter is the last thing typed, a byte of its own, after the text was seen on the input line.
    assert_eq!(typed(&s, "sp1").as_deref(), Some(&b"\r"[..]), "the Enter key's own byte");
    let sent = &s.autos.scene_agents["t1"].submitted;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("[rundr] !565: ") && !sent[0].bytes().any(|b| b < 0x20), "{:?}", sent[0]);
}

#[test]
fn nothing_is_typed_while_the_person_typed_in_that_terminal_in_the_last_ten_seconds() {
    let (mut s, _home) = window("typing");
    agent(&mut s, "p1", "t1");
    s.ui.tell.insert("sp1".into(), Setting { on: true, enter: false });
    s.automations_open();
    s.poll_automations();
    s.person_typed("p1", b"x");
    the_checks_fail(&mut s);
    s.poll_automations();
    assert_eq!(typed(&s, "sp1"), None, "they typed a moment ago: the message waits");
    assert!(s.automations.as_ref().unwrap().engine.delivering());
}

#[test]
fn a_terminal_that_runs_no_agent_is_not_told_and_the_message_waits() {
    let (mut s, _home) = window("no-agent");
    s.ui.tell.insert("sp1".into(), Setting { on: true, enter: false });
    s.automations_open();
    s.poll_automations();
    the_checks_fail(&mut s);
    s.poll_automations();
    assert_eq!(typed(&s, "sp1"), None);
    assert!(s.automations.as_ref().unwrap().engine.delivering(), "held, with its reason in the list");
}

#[test]
fn a_question_the_person_asks_is_typed_with_no_enter_and_not_over_their_own_typing() {
    let mut t = Teller::default();
    let t0 = Instant::now();
    assert!(t.quiet("p1", t0).is_ok());
    t.typed("p1", t0);
    assert_eq!(t.quiet("p1", t0 + Duration::from_secs(9)), Err(Refusal::Typing));
    assert!(t.quiet("p1", t0 + Duration::from_secs(10)).is_ok(), "ten seconds of quiet");
    assert!(t.quiet("p9", t0).is_ok(), "another terminal's typing is not this one's");
}
