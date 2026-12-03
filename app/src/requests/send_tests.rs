//! A person's own send in the window: the delivery machine's decision carried out, the dialog it asks when it types nothing, and what each answer does.
//!
//! The machine's rules are tested in `rundr-automations` (`deliver_tests.rs`: every state against every event, the evidence table, the answers). What is tested here is the window's half:
//! the screen it reads is the terminal's own copy, the text goes through the keyboard's path after the second look and never with Enter, a refused send types **nothing**, the dialog offers what
//! `gate::options` allows for the cause, and the answers do what they say.

use rundr_automations::ask::Agent;
use rundr_automations::scene_agent::SceneAgent;
use crate::state::{Overlay, Rundr};
use rundr_automations::deliver::Answer;
use rundr_automations::gate::{Ask, Cause};
use rune::Tx;
use serde_json::{Value, json};

/// The instant these tests are at.
const T0: i64 = 1_800_000_000_000;

/// A window over the `change-review` scene: `sp1` has two tabs (panes `p1` on terminal `t1`, `p2` on `t2`) and `sp2` one (`p3` on `t3`). Its config folder is its own.
fn window(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("send-{name}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "change-review").unwrap();
    build(&mut s);
    s.settings.notifications = false;
    s.activity_clock.pin(T0 as u64);
    (s, home)
}

/// What the core says of a terminal that reported `word` (and `kind` for a block) a minute ago.
fn record(word: Option<&str>, kind: Option<&str>, agent: bool, key: &str) -> Value {
    let mut r = json!({ "state": "live", "program": { "agent": agent, "name": "Claude Code", "key": key } });
    if let Some(word) = word {
        r["status"] = json!(word);
        r["status_ms"] = json!(T0 - 60_000);
        r["report"] = json!({ "state": word, "app": "claude-code", "kind": kind });
    }
    r
}

/// Terminal `address` has `record`, pane `pane` shows it, and `agent` is what its screen shows.
fn terminal(s: &mut Rundr, pane: &str, address: &str, record: Value, agent: SceneAgent) {
    if let Some(word) = record["status"].as_str() {
        s.model.set_word(address, Some(word.into()), Some("claude-code".into()), true);
    }
    s.live.insert(address.to_owned(), record);
    let term = rundr_term::Terminal::new(crate::look::terminal_config(&s.settings, s.dark()));
    s.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
    crate::scenes::agent::install(s, address, agent);
}

/// An agent that reported `idle`, showing `agent`'s screen, on pane `p1` and terminal `t1`.
fn idle(s: &mut Rundr, agent: SceneAgent) -> Agent {
    terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), agent);
    s.ask_agents("sp1").into_iter().find(|a| a.address == "t1").expect("the agent is listed")
}

/// The window's clock goes on in half seconds for two seconds from where it is, polling the sends at each: the machine looks at a screen twice, 400 ms apart.
fn turns(s: &mut Rundr) {
    let begin = rundr_feature_automations_ui::autos_now(s);
    for turn in 1..=4 {
        s.activity_clock.pin((begin + turn * 500) as u64);
        s.poll_sends(&mut Tx::default());
    }
}

fn typed(s: &Rundr) -> Option<String> {
    s.tell.last("sp1").map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
}

fn titles(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts().into_iter().map(|t| t.title).collect()
}

const TEXT: &str = "[rundr] src/a.rs:1-2 (new side, all changes): why?";

fn send(s: &mut Rundr, agent: &Agent, text: &str) {
    s.ask_deliver_as("sp1", agent, text.to_owned(), Vec::new(), "question copied", &mut Tx::default());
}

fn dialog(s: &Rundr) -> bool {
    s.overlays.iter().any(|o| matches!(o, Overlay::SendRefused))
}

fn asked(s: &Rundr) -> Option<(Cause, bool)> {
    s.sends.asked.as_ref().map(|a| (a.why.cause, a.options.anyway))
}

/// The agent's input line, as the scene's stand-in for it holds it.
fn line(s: &Rundr) -> String {
    s.autos.scene_agents["t1"].input.clone()
}

// ---- typed ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_idle_agent_at_its_empty_input_line_gets_the_text_after_the_second_look_and_never_an_enter() {
    let (mut s, _home) = window("typed");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    assert_eq!(typed(&s), None, "nothing at once: the screen is looked at twice, 400 ms apart");
    assert!(!dialog(&s));
    turns(&mut s);
    assert_eq!(typed(&s), Some(format!("\u{1b}[200~{TEXT}\u{1b}[201~")), "typed as a paste, where the program asked for bracketed paste");
    assert_eq!(line(&s), TEXT, "it is on the agent's input line");
    assert!(s.autos.scene_agents["t1"].submitted.is_empty(), "and Enter was never pressed");
    assert_eq!(titles(&mut s), ["Typed into Claude Code"]);
    assert!(!dialog(&s) && s.sends.asked.is_none());
    // The person's own press is not held to the automations' minute: another one goes the same way.
    s.autos.scene_agents.get_mut("t1").unwrap().input.clear();
    crate::scenes::agent::install(&mut s, "t1", SceneAgent::idle());
    send(&mut s, &a, "[rundr] and this?");
    turns(&mut s);
    assert_eq!(line(&s), "[rundr] and this?");
}

#[test]
fn a_text_that_ends_in_a_space_keeps_it_and_no_control_character_is_typed() {
    let (mut s, _home) = window("plain");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, "[rundr] src/a.rs:1 (new side, all changes): ");
    turns(&mut s);
    assert_eq!(line(&s), "[rundr] src/a.rs:1 (new side, all changes): ", "a question with no words yet ends in a space, and the space is typed");
    let (mut s, _home) = window("plain-hostile");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, "[rundr] a\r\nb\u{1b}[31m\u{3}\u{7f}c\t!");
    turns(&mut s);
    let bytes = typed(&s).expect("typed");
    let body = bytes.strip_prefix("\u{1b}[200~").and_then(|b| b.strip_suffix("\u{1b}[201~")).expect("a paste");
    assert!(body.chars().all(|c| !c.is_control()), "{body:?}");
    assert_eq!(body, "[rundr] ab[31mc!");
}

#[test]
fn an_agent_that_is_working_is_typed_to_after_one_look() {
    let (mut s, _home) = window("working");
    let mut working = SceneAgent::idle();
    working.working = Some("Fix the failing palette test".into());
    terminal(&mut s, "p1", "t1", record(Some("working"), None, true, "claude"), working);
    let a = s.ask_agents("sp1").into_iter().find(|a| a.address == "t1").unwrap();
    send(&mut s, &a, TEXT);
    assert_eq!(typed(&s), Some(format!("\u{1b}[200~{TEXT}\u{1b}[201~")), "at once: a screen that moves is not looked at twice");
    assert!(!dialog(&s));
}

// ---- not typed -----------------------------------------------------------------------------------------------------------------------------

/// Each thing that makes a send not typed: nothing reaches the terminal, the dialog is asked, and it offers typing anyway only where rundr cannot tell what the terminal is doing.
#[test]
fn a_send_that_the_evidence_does_not_allow_types_nothing_and_asks() {
    type Setup = Box<dyn Fn(&mut Rundr)>;
    let cases: Vec<(&str, Setup, Cause, bool)> = vec![
        ("a permission question in its report", Box::new(|s| terminal(s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::idle())), Cause::Asks(Ask::Permission), false),
        ("a question in its report", Box::new(|s| terminal(s, "p1", "t1", record(Some("blocked"), Some("question"), true, "claude"), SceneAgent::idle())), Cause::Asks(Ask::Question), false),
        ("an error in its report", Box::new(|s| terminal(s, "p1", "t1", record(Some("error"), None, true, "claude"), SceneAgent::idle())), Cause::Asks(Ask::Failed), false),
        ("a dialog on its screen under an idle report", Box::new(|s| terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), SceneAgent::asking())), Cause::Asks(Ask::Choice), false),
        ("a draft on its input line", Box::new(|s| terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), SceneAgent::with_draft("half a thought"))), Cause::TextOnLine, false),
        ("a screen rundr does not know", Box::new(|s| terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), SceneAgent::plain("wes@box ~/work/rundr $"))), Cause::Unknown, true),
        ("a password asked for", Box::new(|s| terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), SceneAgent::plain("[sudo] password for dev:"))), Cause::Asks(Ask::Secret), false),
        ("an agent program that never reported", Box::new(|s| terminal(s, "p1", "t1", record(None, None, false, "claude"), SceneAgent::idle())), Cause::Unknown, true),
        ("a status that was never given a time", Box::new(|s| {
            let mut r = record(Some("idle"), None, true, "claude");
            r["status_ms"] = Value::Null;
            terminal(s, "p1", "t1", r, SceneAgent::idle());
        }), Cause::Unknown, true),
    ];
    for (what, setup, cause, anyway) in cases {
        let (mut s, _home) = window("refused");
        setup(&mut s);
        // The agent the person chose: a terminal of the space the window shows (a known program that never reported is not one `ask_agents` lists).
        let a = Agent { key: "p1".into(), address: "t1".into(), name: "Claude Code".into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), attached: true };
        let before = line(&s);
        send(&mut s, &a, TEXT);
        turns(&mut s);
        assert_eq!(typed(&s), None, "{what}: NOTHING is typed");
        assert_eq!(line(&s), before, "{what}: and the agent's input line is as it was");
        assert!(dialog(&s), "{what}: the dialog is open");
        assert_eq!(asked(&s), Some((cause, anyway)), "{what}");
        assert!(titles(&mut s).iter().all(|t| !t.starts_with("Typed into")), "{what}");
    }
}

#[test]
fn a_terminal_that_is_not_a_known_agent_asks_and_offers_to_type_anyway() {
    let (mut s, _home) = window("not-agent");
    terminal(&mut s, "p1", "t1", json!({ "state": "live", "program": { "agent": false, "name": "zsh", "key": "zsh", "shell": true } }), SceneAgent::plain("wes@box ~/work/rundr $"));
    let a = Agent { key: "p1".into(), address: "t1".into(), name: "zsh".into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), attached: true };
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert_eq!(asked(&s), Some((Cause::NotAgent, true)));
    assert_eq!(typed(&s), None);
    // A prompt in a terminal that is not an agent forbids it all the same.
    let (mut s, _home) = window("not-agent-password");
    terminal(&mut s, "p1", "t1", json!({ "state": "live", "program": { "agent": false, "name": "zsh", "key": "zsh", "shell": true } }), SceneAgent::plain("[sudo] password for dev:"));
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert_eq!(asked(&s), Some((Cause::Asks(Ask::Secret), false)));
}

#[test]
fn a_screen_that_changes_between_the_two_looks_asks_and_types_nothing() {
    let (mut s, _home) = window("changing");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    let mut busy = SceneAgent::idle();
    busy.working = Some("Fix the failing palette test".into());
    crate::scenes::agent::install(&mut s, "t1", busy);
    turns(&mut s);
    assert_eq!(asked(&s), Some((Cause::Changing, false)));
    assert_eq!(typed(&s), None);
}

#[test]
fn the_person_typing_in_the_terminal_while_it_looks_makes_it_ask_instead_of_typing_over_them() {
    let (mut s, _home) = window("person");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    s.auto_person_typed("p1", b"a");
    turns(&mut s);
    assert_eq!(asked(&s), Some((Cause::Quiet, false)));
    assert_eq!(typed(&s), None);
}

// ---- the answers ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn copy_instead_copies_and_types_nothing_and_cancel_drops_the_text() {
    let (mut s, _home) = window("answers");
    let a = idle(&mut s, SceneAgent::asking());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert!(dialog(&s));
    s.send_answer(Answer::Copy, &mut Tx::default());
    assert!(!dialog(&s) && s.sends.asked.is_none());
    assert_eq!(typed(&s), None);
    assert_eq!(titles(&mut s), ["Not typed into Claude Code \u{b7} question copied"]);
    // Cancel: nothing is copied and nothing is said.
    let a = idle(&mut s, SceneAgent::asking());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    s.send_answer(Answer::Cancel, &mut Tx::default());
    assert!(!dialog(&s) && typed(&s).is_none());
    assert_eq!(titles(&mut s), ["Not typed into Claude Code \u{b7} question copied"], "no second toast: nothing was copied the second time");
}

/// "Type anyway" is taken only where the cause allows it, even if something asks for it by another way than the dialog's button.
#[test]
fn type_anyway_types_where_rundr_cannot_tell_and_is_not_taken_where_something_asks_the_person() {
    // Rundr cannot tell: typed (a paste), no Enter.
    let (mut s, _home) = window("anyway");
    let a = idle(&mut s, SceneAgent::plain("wes@box ~/work/rundr $"));
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert_eq!(asked(&s), Some((Cause::Unknown, true)));
    s.send_answer(Answer::Anyway, &mut Tx::default());
    assert_eq!(typed(&s), Some(format!("\u{1b}[200~{TEXT}\u{1b}[201~")));
    assert!(!dialog(&s));
    assert_eq!(titles(&mut s), ["Typed into Claude Code"]);
    // A dialog on the screen: asking for it changes nothing, and the question stays.
    let (mut s, _home) = window("anyway-dialog");
    let a = idle(&mut s, SceneAgent::asking());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    s.send_answer(Answer::Anyway, &mut Tx::default());
    assert_eq!(typed(&s), None, "never typed over a dialog");
    assert!(dialog(&s) && asked(&s).is_some(), "the question stays");
    // Text on the line: the same.
    let (mut s, _home) = window("anyway-draft");
    let a = idle(&mut s, SceneAgent::with_draft("half a thought"));
    send(&mut s, &a, TEXT);
    turns(&mut s);
    s.send_answer(Answer::Anyway, &mut Tx::default());
    assert_eq!(line(&s), "half a thought", "never appended to what is there");
    assert!(dialog(&s));
}

#[test]
fn a_dialog_closed_another_way_is_a_give_up_and_the_next_send_goes_through() {
    let (mut s, _home) = window("dismiss");
    let a = idle(&mut s, SceneAgent::asking());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert!(dialog(&s));
    // Escape, the cross, a press outside it, or the overlay popped by anything else.
    s.close_overlay();
    turns(&mut s);
    assert!(s.sends.asked.is_none() && typed(&s).is_none());
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    assert_eq!(line(&s), TEXT, "the machine is not stuck on the send that was given up");
}

#[test]
fn a_second_send_made_while_the_first_is_asked_about_waits_for_the_answer() {
    let (mut s, _home) = window("second");
    let a = idle(&mut s, SceneAgent::asking());
    send(&mut s, &a, TEXT);
    turns(&mut s);
    send(&mut s, &a, "[rundr] the second");
    turns(&mut s);
    assert_eq!(s.sends.asked.as_ref().map(|a| a.ticket), Some(1), "the first is still what the dialog asks");
    s.send_answer(Answer::Cancel, &mut Tx::default());
    // The agent is back at its empty line meanwhile: the second goes.
    crate::scenes::agent::install(&mut s, "t1", SceneAgent::idle());
    turns(&mut s);
    turns(&mut s);
    assert_eq!(line(&s), "[rundr] the second");
}
