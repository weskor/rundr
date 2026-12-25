//! A person's own send in the window: one call to the core's `terminal.send` (here the scene's stand-in for it: a window with no core answers from the terminal's record as the core does), the dialog it
//! asks, and what each answer does.
//!
//! The machine's rules are tested in `rundr-automations` (`explicit_tests.rs`: every state against every event). What is tested here is the window's half: the record is read first, a refused send
//! sends **nothing**, the dialog offers what `gate::options` allows for the cause, the answers do what they say, and the text is one plain line. That the call has no `if` and never `force` is
//! tested over the fake core in `automations::reach_tests`.

use rundr_core::programs::Program;
use rundr_core::terminal::{Report, TerminalRecord};
use rundr_automations::ask::Agent;
use rundr_automations::scene_agent::SceneAgent;
use crate::state::{Overlay, Rundr};
use rundr_automations::explicit::Answer;
use rundr_automations::gate::{Ask, Cause};
use rune::Tx;
use serde_json::json;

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
    s.lists.clock.pin(T0 as u64);
    (s, home)
}

/// What the core says of a terminal that reported `word` (and `kind` for a block) a minute ago.
fn record(word: Option<&str>, kind: Option<&str>, agent: bool, key: &str) -> TerminalRecord {
    let report = Report { app: word.map(|_| "claude-code".into()), kind: kind.map(str::to_owned) };
    let program = Program { agent, name: "Claude Code".into(), key: key.into(), ..Default::default() };
    TerminalRecord { live: true, status: word.map(str::to_owned), status_ms: word.map(|_| T0 as u64 - 60_000), report, program, ..Default::default() }
}

/// Terminal `address` has `record`, pane `pane` shows it, and `agent` is what its screen shows.
fn terminal(s: &mut Rundr, pane: &str, address: &str, record: TerminalRecord, agent: SceneAgent) {
    if let Some(word) = record.status() {
        s.model.set_word(address, Some(word.into()), Some("claude-code".into()), true);
    }
    s.known.live.insert(address.to_owned(), record);
    let term = rundr_term::Terminal::new(crate::look::terminal_config(&s.settings, s.dark()));
    s.panes.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
    crate::scenes::agent::install(s, address, agent);
}

/// An agent that reported `idle`, showing `agent`'s screen, on pane `p1` and terminal `t1`.
fn idle(s: &mut Rundr, agent: SceneAgent) -> Agent {
    terminal(s, "p1", "t1", record(Some("idle"), None, true, "claude"), agent);
    s.ask_agents("sp1").into_iter().find(|a| a.address == "t1").expect("the agent is listed")
}

fn sent(s: &Rundr) -> Option<String> {
    s.delivery.sent.last("sp1").cloned()
}

fn titles(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts().into_iter().map(|t| t.title).collect()
}

const TEXT: &str = "[rundr] src/a.rs:1-2 (new side, all changes): why?";

fn send(s: &mut Rundr, agent: &Agent, text: &str) {
    s.ask_deliver_as("sp1", agent, text.to_owned(), Default::default(), "question copied", &mut Tx::default());
}

fn dialog(s: &Rundr) -> bool {
    s.over.overlays.iter().any(|o| matches!(o, Overlay::SendRefused))
}

fn asked(s: &Rundr) -> Option<(Cause, bool)> {
    s.sends.asked.as_ref().map(|a| (a.why.cause, a.options.anyway))
}

/// The agent's input line, as the scene's stand-in for it holds it.
fn line(s: &Rundr) -> String {
    s.autos.scene_agents["t1"].input.clone()
}

fn agent_of(name: &str) -> Agent {
    Agent { key: "p1".into(), address: "t1".into(), name: name.into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), main: false, queueable: false }
}

// ---- sent ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn an_idle_agent_gets_the_text_at_once_as_one_message_and_the_person_is_not_held_to_a_minute() {
    let (mut s, _home) = window("sent");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    assert_eq!(sent(&s).as_deref(), Some(TEXT));
    assert_eq!(s.autos.scene_agents["t1"].submitted, [TEXT], "the core pressed Enter: the agent has the question");
    assert_eq!(titles(&mut s), ["Sent to Claude Code"]);
    assert!(!dialog(&s) && s.sends.asked.is_none());
    send(&mut s, &a, "[rundr] and this?");
    assert_eq!(s.autos.scene_agents["t1"].submitted.len(), 2, "the person's own press is not held to the automations' minute");
}

#[test]
fn a_send_from_the_panel_beside_the_terminal_marks_its_pane_and_leaves_the_panel_and_the_keyboard_and_one_in_another_tab_is_said_with_the_button_that_shows_it() {
    use rundr_feature_side::{Focus, State, Tabs};
    let (mut s, _home) = window("beside");
    let beside = State::Open { tabs: Tabs::one(rundr_ui::window::Panel::Changes), focus: Focus::Panel };
    s.side_put("sp1", beside);
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    assert!(s.sends.marked("t1"), "the pane the text went to says so for a moment");
    assert_eq!(s.side_state(), beside, "the panel stays open and keeps the keyboard");
    assert_eq!(titles(&mut s), ["Sent to Claude Code"]);
    assert!(s.shown_toasts().iter().all(|t| t.show.is_none()), "it is in view: nothing to show");
    // An agent in the space's other tab: the toast says so and offers Show; nothing is switched, nothing is marked.
    let (mut s, _home) = window("other-tab");
    s.side_put("sp1", beside);
    terminal(&mut s, "p2", "t2", record(Some("idle"), None, true, "claude"), SceneAgent::idle());
    let b = s.ask_agents("sp1").into_iter().find(|a| a.address == "t2").expect("listed");
    let shown = s.model.active_tab().map(|t| t.id.clone());
    s.ask_deliver_as("sp1", &b, TEXT.to_owned(), Default::default(), "question copied", &mut Tx::default());
    assert_eq!(titles(&mut s), ["Sent to Claude Code in another tab"]);
    assert_eq!(s.shown_toasts().iter().filter_map(|t| t.show.clone()).collect::<Vec<_>>(), ["t2"]);
    assert!(!s.sends.marked("t2"));
    assert_eq!((s.model.active_tab().map(|t| t.id.clone()), s.side_state()), (shown, beside), "no tab was switched and the panel did not move");
}

#[test]
fn a_text_that_ends_in_a_space_keeps_it_and_no_control_character_is_sent() {
    let (mut s, _home) = window("plain");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, "[rundr] src/a.rs:1 (new side, all changes): ");
    assert_eq!(sent(&s).as_deref(), Some("[rundr] src/a.rs:1 (new side, all changes): "), "a question with no words yet ends in a space, and the space is sent");
    let (mut s, _home) = window("plain-hostile");
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, "[rundr] a\r\nb\u{1b}[31m\u{3}\u{7f}c\t!");
    let text = sent(&s).expect("sent");
    assert!(text.chars().all(|c| !c.is_control()), "{text:?}");
    assert_eq!(text, "[rundr] ab[31mc!");
}

#[test]
fn an_agent_that_is_working_is_sent_to_at_once_a_person_may_ask_while_it_works() {
    let (mut s, _home) = window("working");
    terminal(&mut s, "p1", "t1", record(Some("working"), None, true, "claude"), SceneAgent::idle());
    let a = s.ask_agents("sp1").into_iter().find(|a| a.address == "t1").unwrap();
    send(&mut s, &a, TEXT);
    assert_eq!(sent(&s).as_deref(), Some(TEXT), "no `if`: the core queues it for the agent");
    assert!(!dialog(&s));
}

// ---- not sent ------------------------------------------------------------------------------------------------------------------------------

/// What makes a send ask first or be refused: nothing reaches the terminal, the dialog is asked, and it offers sending anyway only where rundr cannot tell what the terminal is doing.
#[test]
fn a_send_that_the_record_does_not_allow_sends_nothing_and_asks() {
    type Setup = Box<dyn Fn(&mut Rundr)>;
    let cases: Vec<(&str, Setup, Cause, bool)> = vec![
        ("a blocked report: the core refuses it", Box::new(|s| terminal(s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::idle())), Cause::Asks(Ask::Permission), false),
        ("an agent program that never reported", Box::new(|s| terminal(s, "p1", "t1", record(None, None, false, "claude"), SceneAgent::idle())), Cause::Unknown, true),
    ];
    for (what, setup, cause, anyway) in cases {
        let (mut s, _home) = window("refused");
        setup(&mut s);
        let a = agent_of("Claude Code");
        let before = line(&s);
        send(&mut s, &a, TEXT);
        assert_eq!(sent(&s), None, "{what}: NOTHING is sent");
        assert_eq!(line(&s), before, "{what}: and the agent's input line is as it was");
        assert!(dialog(&s), "{what}: the dialog is open");
        assert_eq!(asked(&s), Some((cause, anyway)), "{what}");
        assert!(titles(&mut s).iter().all(|t| !t.starts_with("Sent to")), "{what}");
    }
}

#[test]
fn a_terminal_that_is_not_a_known_agent_asks_and_offers_to_type_anyway() {
    let (mut s, _home) = window("not-agent");
    terminal(&mut s, "p1", "t1", TerminalRecord { live: true, program: Program { name: "zsh".into(), key: "zsh".into(), shell: true, ..Default::default() }, ..Default::default() }, SceneAgent::plain("wes@box ~/work/rundr $"));
    let a = agent_of("zsh");
    send(&mut s, &a, TEXT);
    assert_eq!(asked(&s), Some((Cause::NotAgent, true)));
    assert_eq!(sent(&s), None);
}

// ---- the answers ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn copy_instead_copies_and_sends_nothing_and_cancel_drops_the_text() {
    let (mut s, _home) = window("answers");
    terminal(&mut s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::asking());
    let a = agent_of("Claude Code");
    send(&mut s, &a, TEXT);
    assert!(dialog(&s));
    s.send_answer(Answer::Copy, &mut Tx::default());
    assert!(!dialog(&s) && s.sends.asked.is_none());
    assert_eq!(sent(&s), None);
    assert_eq!(titles(&mut s), ["Not sent to Claude Code \u{b7} question copied"]);
    // Cancel: nothing is copied and nothing is said.
    send(&mut s, &a, TEXT);
    s.send_answer(Answer::Cancel, &mut Tx::default());
    assert!(!dialog(&s) && sent(&s).is_none());
    assert_eq!(titles(&mut s), ["Not sent to Claude Code \u{b7} question copied"], "no second toast: nothing was copied the second time");
}

/// "Type anyway" is taken only where the cause allows it, even if something asks for it by another way than the dialog's button.
#[test]
fn type_anyway_sends_where_rundr_cannot_tell_and_is_not_taken_where_the_program_asks_the_person() {
    let (mut s, _home) = window("anyway");
    terminal(&mut s, "p1", "t1", record(None, None, false, "claude"), SceneAgent::idle());
    let a = agent_of("Claude Code");
    send(&mut s, &a, TEXT);
    assert_eq!(asked(&s), Some((Cause::Unknown, true)));
    s.send_answer(Answer::Anyway, &mut Tx::default());
    assert_eq!(sent(&s).as_deref(), Some(TEXT), "confirmed by the person: the same call, with no `if`");
    assert!(!dialog(&s));
    // A program that asks the person: asking for it changes nothing, and the question stays.
    let (mut s, _home) = window("anyway-blocked");
    terminal(&mut s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::asking());
    let a = agent_of("Claude Code");
    send(&mut s, &a, TEXT);
    s.send_answer(Answer::Anyway, &mut Tx::default());
    assert_eq!(sent(&s), None, "never sent to a program that asks the person");
    assert!(dialog(&s) && asked(&s).is_some(), "the question stays");
}

#[test]
fn a_dialog_closed_another_way_is_a_give_up_and_the_next_send_goes_through() {
    let (mut s, _home) = window("dismiss");
    terminal(&mut s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::asking());
    let a = agent_of("Claude Code");
    send(&mut s, &a, TEXT);
    assert!(dialog(&s));
    // Escape, the cross, a press outside it, or the overlay popped by anything else.
    s.close_overlay();
    s.poll_sends(&mut Tx::default());
    assert!(s.sends.asked.is_none() && sent(&s).is_none());
    let a = idle(&mut s, SceneAgent::idle());
    send(&mut s, &a, TEXT);
    assert_eq!(sent(&s).as_deref(), Some(TEXT), "nothing is stuck on the send that was given up");
}

#[test]
fn a_second_send_made_while_the_first_is_asked_about_waits_for_the_answer() {
    let (mut s, _home) = window("second");
    terminal(&mut s, "p1", "t1", record(Some("blocked"), Some("permission"), true, "claude"), SceneAgent::asking());
    let a = agent_of("Claude Code");
    send(&mut s, &a, TEXT);
    send(&mut s, &a, "[rundr] the second");
    assert_eq!(s.sends.asked.as_ref().map(|a| a.ticket), Some(1), "the first is still what the dialog asks");
    s.send_answer(Answer::Cancel, &mut Tx::default());
    assert_eq!(s.sends.asked.as_ref().map(|a| a.ticket), Some(2), "then the second is asked");
    assert!(dialog(&s));
}

// ---- a send the core holds, and one the window stopped waiting for ---------------------------------------------------------------------------

/// A window over a fake core with the real timing (a send waits up to 60 s for a person's draft) whose terminal `t1` has a draft the person is typing: the core holds a send to it.
fn held_by_the_core() -> (Rundr, rundr_core::fake::Fake, Agent, rundr_testkit::tmp::Tmp) {
    use rundr_core::fake::{self, Options, Timing};
    let (mut s, home) = window("held-by-core");
    let (core, fake) = fake::start(Options { timing: Timing::REAL, ..Options::default() }).expect("a fake core");
    fake.add_terminal("t1", &["claude"], "/work/rundr", json!({}));
    fake.report("t1", "claude-code", "idle");
    s.link.core = Some(core.clone());
    let a = idle(&mut s, SceneAgent::idle());
    let viewer = core.attach("t1", 80, 24, json!({})).expect("a viewer");
    core.input(viewer.channel, b"half a sentence");
    assert!(fake.wait_until(std::time::Duration::from_secs(5), |f| f.typed("t1") == b"half a sentence"), "the person has a draft");
    std::mem::forget(viewer);
    (s, fake, a, home)
}

#[test]
fn a_send_the_core_holds_for_the_persons_draft_says_so_and_cancel_or_two_minutes_say_it_may_have_been_sent_and_never_offer_it_again() {
    let (mut s, fake, a, _home) = held_by_the_core();
    send(&mut s, &a, TEXT);
    let ticket = *s.sends.sends_keys().first().expect("the send is in flight");
    assert!(s.sends.waiting_ticket("t1").is_none(), "a send that is quick says nothing");
    s.sends_feed(ticket, rundr_automations::explicit::Event::Tick { now: rundr_automations::explicit::WAITING_AFTER }, &mut Tx::default());
    assert_eq!(s.sends.waiting_ticket("t1"), Some(ticket), "after two seconds the pane says the core is waiting for the person to finish typing");
    // Cancel: the window stops waiting. It may still go in when the person stops typing: it says so, with the button that shows the terminal, and offers no retry.
    s.send_give_up("t1", &mut Tx::default());
    s.pump_toasts(&mut Tx::default());
    let toast = s.shown_toasts().into_iter().find(|t| t.title.contains(rundr_automations::explicit::MAY_HAVE_BEEN_SENT)).expect("it says it may have been sent");
    assert_eq!(toast.show.as_deref(), Some("t1"), "with the button that shows the terminal");
    assert!(s.sends.waiting_ticket("t1").is_none() && fake.sends().len() <= 1, "nothing asks the core again: {:?}", fake.sends());
    s.sends_feed(ticket, rundr_automations::explicit::Event::Tick { now: 1000.0 }, &mut Tx::default());
    assert!(fake.sends().len() <= 1, "the person's draft is still being waited for by the one call");
}
