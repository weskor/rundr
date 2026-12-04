//! The delivery machine: every state against every event, then the rules that are rundr's own (a message a minute, messages join, a message is never dropped, a guard over the screen, nothing but
//! one plain line, Hold for me sends nothing, a fresh agent), and what the core's answers become. The sending itself is herdr-core's (`terminal.send`): see `rundr-core`'s fake and
//! `examples/send_conformance.rs`.

use crate::deliver::{Dest, Effect, Event, First, Flight, Memory, Offer, READ_WITHIN, Reach, SCREEN_RETRY, Spawned, State, View, join, step, typed_text};
use crate::deliver_table::TABLE;
use crate::gate::{Ask, Cause, Why};
use crate::model::Delivered;
use crate::report::Rest;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn offer(ticket: u64, dest: Dest, enter: bool) -> Offer {
    Offer { ticket, text: format!("message {ticket}"), clause: None, enter, dest, wait_turn: false }
}

/// A message for the workspace's agent that is sent when it is at rest.
fn send(ticket: u64) -> Offer {
    offer(ticket, Dest::Agent { preferred: None, strict: false }, true)
}

/// The same in Hold for me: held for the person.
fn hold(ticket: u64) -> Offer {
    offer(ticket, Dest::Agent { preferred: None, strict: false }, false)
}

fn fresh(ticket: u64, enter: bool) -> Offer {
    offer(ticket, Dest::Fresh { program: "claude".into(), tell_parent: false }, enter)
}

fn view() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], default: Some("t1".into()), ..View::default() }
}

fn question() -> Why {
    Why::new(Cause::Asks(Ask::Question), "Claude Code is asking a question")
}

/// The same agent, at rest by `done`: its turn ended and it waits for the next prompt.
fn done_view() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Ok(Rest::Done) }], default: Some("t1".into()), ..View::default() }
}

fn blocked() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), ready: Err(question()) }], default: Some("t1".into()), ..View::default() }
}

/// What Claude Code shows between turns.
fn idle_screen() -> String {
    "⏺ Done.\n\n╭──────────────────────────────────────╮\n│ > Try \"fix lint\"                     │\n╰──────────────────────────────────────╯\n  ? for shortcuts".to_owned()
}

fn asks_screen() -> String {
    "╭──────────────────────────────╮\n│ Do you want to proceed?      │\n│ ❯ 1. Yes                     │\n│   2. No                      │\n╰──────────────────────────────╯".to_owned()
}

fn delivered() -> Delivered {
    Delivered { status: Some("idle".into()), started: Some(true), turn: 3, changed: false, uncertain: false }
}

/// What the core answers a send to an agent that said `done` when the text went in on `status`.
fn delivered_on(status: Option<&str>) -> Delivered {
    Delivered { status: status.map(str::to_owned), started: Some(true), turn: 3, changed: false, uncertain: false }
}

fn flight(rest: Vec<Offer>) -> Flight {
    Flight { terminal: "t1".into(), name: "Claude Code".into(), at: Rest::Idle, group: vec![send(1)], rest, text: "message 1".into() }
}

/// A flight to the agent that said `done`.
fn flight_done(rest: Vec<Offer>) -> Flight {
    Flight { at: Rest::Done, ..flight(rest) }
}

fn label(state: &State) -> String {
    let mem = |m: &Memory| format!("{}{}", m.told.map(|t| format!(" told@{}", t / 1000)).unwrap_or_default(), m.retry_at.map(|t| format!(" retry@{}", t / 1000)).unwrap_or_default());
    let at = |at: Rest| if at == Rest::Done { ", done" } else { "" };
    let tickets = |offers: &[Offer]| offers.iter().map(|o| o.ticket.to_string()).collect::<Vec<_>>().join(",");
    match state {
        State::Open(m) => format!("Open{}", mem(m)),
        State::Holding { memory, offers, why } => format!("Holding({}{}{})", tickets(offers), why.as_ref().map(|w| format!(": {}", w.words)).unwrap_or_default(), mem(memory)),
        State::Checking { memory, flight, .. } => format!("Checking({}; rest {}{}{})", tickets(&flight.group), flight.rest.len(), at(flight.at), mem(memory)),
        State::Sending { memory, flight } => format!("Sending({}; rest {}{}{})", tickets(&flight.group), flight.rest.len(), at(flight.at), mem(memory)),
        State::Spawning { offer, rest, memory } => format!("Spawning({}, rest {}{})", offer.ticket, rest.len(), mem(memory)),
        State::Following { offer, address, rest, why, memory } => format!("Following({}, {address}, rest {}{}{})", offer.ticket, rest.len(), why.as_ref().map(|w| format!(": {}", w.words)).unwrap_or_default(), mem(memory)),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Read { terminal } => format!("Read({terminal})"),
        Effect::Send { terminal, text, tickets, at } => format!("Send({terminal}, {text:?}, {tickets:?}{})", if *at == Rest::Done { ", without if" } else { "" }),
        Effect::Spawn { ticket, program, task, tell_parent } => format!("Spawn({ticket}, {program}{}{})", task.as_ref().map(|f| format!(", {f:?}")).unwrap_or_default(), if *tell_parent { ", tell parent" } else { "" }),
        Effect::Hold { ticket, terminal, text, .. } => format!("Hold({ticket}, {terminal}, {text:?})"),
        Effect::Notify { ticket, text, .. } => format!("Notify({ticket}, {text:?})"),
        Effect::Accepted { ticket, summary, delivered } => format!("Accepted({ticket}, {summary}{})", delivered.as_ref().map(|d| format!(", turn {}", d.turn)).unwrap_or_default()),
        Effect::Waiting { ticket, why } => format!("Waiting({ticket}, {})", why.words),
        Effect::Wake(t) => format!("Wake({})", t / 1000),
        Effect::Skipped { ticket, why } => format!("Skipped({ticket}, {why})"),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Open(_) => "Open",
        State::Holding { .. } => "Holding",
        State::Checking { .. } => "Checking",
        State::Sending { .. } => "Sending",
        State::Spawning { .. } => "Spawning",
        State::Following { .. } => "Following",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Offer { .. } => "Offer",
        Event::Look { .. } => "Look",
        Event::Screen { .. } => "Screen",
        Event::Sent { .. } => "Sent",
        Event::Started { .. } => "Started",
        Event::Withdraw { .. } => "Withdraw",
        Event::Leave => "Leave",
        Event::Hurry => "Hurry",
    }
}

const T: i64 = 1_000_000;

#[test]
fn every_state_meets_every_event() {
    let told = |ago: i64| Memory { told: Some(T - ago * 1000), retry_at: None };
    let gap = || Some(Why::new(Cause::Gap, "sent less than a minute ago"));
    let states = vec![
        ("open", State::Open(Memory::default())),
        ("open-told-30s-ago", State::Open(told(30))),
        ("holding", State::Holding { memory: Memory::default(), offers: vec![send(1)], why: None }),
        ("holding-told-30s-ago", State::Holding { memory: told(30), offers: vec![send(1)], why: gap() }),
        ("holding-refused", State::Holding { memory: Memory { retry_at: Some(T + 5_000), ..Memory::default() }, offers: vec![send(1)], why: Some(Why::new(Cause::Asks(Ask::Confirm), "Claude Code is asking you to confirm")) }),
        ("holding-hold-mode", State::Holding { memory: Memory::default(), offers: vec![hold(1)], why: None }),
        ("holding-fresh", State::Holding { memory: Memory::default(), offers: vec![fresh(1, true)], why: None }),
        ("holding-fresh-hold-mode", State::Holding { memory: Memory::default(), offers: vec![fresh(1, false)], why: None }),
        ("checking", State::Checking { memory: Memory::default(), flight: flight(vec![send(2)]), since: T }),
        ("checking-done", State::Checking { memory: Memory::default(), flight: flight_done(vec![send(2)]), since: T }),
        ("sending", State::Sending { memory: Memory::default(), flight: flight(vec![send(2)]) }),
        ("sending-done", State::Sending { memory: Memory::default(), flight: flight_done(vec![send(2)]) }),
        ("spawning", State::Spawning { memory: Memory::default(), offer: fresh(1, true), rest: vec![] }),
        ("spawning-hold-mode", State::Spawning { memory: Memory::default(), offer: fresh(1, false), rest: vec![] }),
        ("following", State::Following { memory: Memory::default(), offer: fresh(1, true), address: "t9".into(), rest: vec![], why: None }),
    ];
    let capped = View { fresh_open: 3, fresh_cap: Some(3), ..view() };
    let screen = |result: Result<String, String>| Event::Screen { now: T, terminal: "t1".into(), result };
    let spawned = |first: First| Event::Started { now: T, result: Ok(Spawned { address: "t9".into(), first }) };
    let booted = View { agents: vec![Reach { address: "t9".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], ..View::default() };
    let booted_done = View { agents: vec![Reach { address: "t9".into(), name: "Claude Code".into(), ready: Ok(Rest::Done) }], ..View::default() };
    let events = vec![
        ("offer", Event::Offer { offer: send(7), now: T }),
        ("look", Event::Look { now: T, view: view() }),
        ("look-blocked", Event::Look { now: T, view: blocked() }),
        ("look-done", Event::Look { now: T, view: done_view() }),
        ("look-no-agent", Event::Look { now: T, view: View::default() }),
        ("look-capped", Event::Look { now: T, view: capped }),
        ("look-booted", Event::Look { now: T, view: booted }),
        ("look-booted-done", Event::Look { now: T, view: booted_done }),
        ("look-late", Event::Look { now: T + 100_000, view: view() }),
        ("screen-idle", screen(Ok(idle_screen()))),
        ("screen-asks", screen(Ok(asks_screen()))),
        ("screen-failed", screen(Err("the terminal went away".into()))),
        ("sent", Event::Sent { now: T, result: Ok(delivered()) }),
        ("sent-on-done", Event::Sent { now: T, result: Ok(delivered_on(Some("done"))) }),
        ("sent-on-working", Event::Sent { now: T, result: Ok(delivered_on(Some("working"))) }),
        ("sent-refused", Event::Sent { now: T, result: Err(question()) }),
        ("sent-failed", Event::Sent { now: T, result: Err(Why::new(Cause::Retry, "no reply from core")) }),
        ("started-sent", spawned(First::Sent(delivered()))),
        ("started-no-template", spawned(First::None)),
        ("started-not-sent", spawned(First::NotSent("not ready".into()))),
        ("started-failed", Event::Started { now: T, result: Err("no such program".into()) }),
        ("withdraw", Event::Withdraw { ticket: 1 }),
        ("hurry", Event::Hurry),
        ("leave", Event::Leave),
    ];
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the delivery machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Open", "Holding", "Checking", "Sending", "Spawning", "Following"],
        event_variants: &["Offer", "Look", "Screen", "Sent", "Started", "Withdraw", "Leave", "Hurry"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

// ---- the stories --------------------------------------------------------------------------------------------------------------------------------

/// Feeds events in order and gives back every effect, as lines.
fn play(state: &mut State, events: Vec<Event>) -> Vec<String> {
    events.into_iter().flat_map(|e| step(state, e)).map(|e| effect(&e)).collect()
}

fn look(now: i64) -> Event {
    Event::Look { now, view: view() }
}

fn screen(now: i64, text: String) -> Event {
    Event::Screen { now, terminal: "t1".into(), result: Ok(text) }
}

fn sent(now: i64) -> Event {
    Event::Sent { now, result: Ok(delivered()) }
}

/// A message goes in, its terminal's screen is read once, and one call to the core is made: what it said is what is recorded.
#[test]
fn a_message_is_sent_after_one_look_at_the_screen_and_the_cores_answer_is_what_is_recorded() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T), screen(T, idle_screen()), sent(T + 100)]);
    assert_eq!(effects, ["Read(t1)", "Send(t1, \"message 1\", [1])", "Accepted(1, Sent; the agent started working, turn 3)"]);
    assert_eq!(label(&state), "Open told@1000");
}

/// Hold for me: nothing is read, nothing is sent; the message is held for the person and the run is handed over as held. No state of the machine in Hold for me ever asks for a send.
#[test]
fn wait_mode_sends_nothing_and_holds_the_message_for_the_terminal_it_would_have_gone_to() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: hold(1), now: T }, look(T)]);
    assert_eq!(effects, ["Hold(1, t1, \"message 1\")", "Accepted(1, Held for you)"]);
    assert_eq!(label(&state), "Open");
    // Not even when the agent is blocked, busy or the minute has not passed: held messages are not sent, so none of those is a reason.
    let mut state = State::Open(Memory { told: Some(T), retry_at: None });
    let effects = play(&mut state, vec![Event::Offer { offer: hold(2), now: T }, Event::Look { now: T + 1, view: blocked() }]);
    assert_eq!(effects, ["Hold(2, t1, \"message 2\")", "Accepted(2, Held for you)"]);
    assert!(effects.iter().all(|e| !e.starts_with("Send") && !e.starts_with("Read")));
}

/// One message a minute to a workspace: the next waits, says why, and goes at the minute.
#[test]
fn a_second_message_waits_for_the_minute_and_goes_when_it_has_passed() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T), screen(T, idle_screen()), sent(T)]);
    let effects = play(&mut state, vec![Event::Offer { offer: send(2), now: T + 10_000 }, look(T + 10_000)]);
    assert_eq!(effects, ["Waiting(2, sent less than a minute ago)", "Wake(1060)"]);
    assert_eq!(play(&mut state, vec![look(T + 60_000)]), ["Read(t1)"]);
}

/// What waits for the same terminal when its moment comes is sent as one message.
#[test]
fn what_waits_for_the_same_terminal_is_sent_as_one_message() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Offer { offer: send(2), now: T }, look(T), screen(T, idle_screen())]);
    assert_eq!(effects, ["Read(t1)", "Send(t1, \"message 1 message 2\", [1, 2])"]);
    // The legacy one-liners of one request are worded as before.
    let clause = |ticket: u64, c: &str| Offer { clause: Some(("!565".into(), c.into())), ..send(ticket) };
    let text = join([(clause(1, "check failed: \"lint\"").clause.as_ref(), "x"), (clause(2, "a thread was opened").clause.as_ref(), "y")]);
    assert!(text.starts_with("[rundr] !565: check failed: \"lint\"; a thread was opened"), "{text}");
}

/// Nothing is dropped: no agent terminal, a terminal that says it is not at rest, a refusal, a call that failed. Each waits, with its reason, and what could be tried again is.
#[test]
fn a_message_that_cannot_go_waits_with_its_reason_and_nothing_is_sent() {
    let mut state = State::new();
    let none = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: View::default() }]);
    assert_eq!(none, ["Waiting(1, no agent terminal in this workspace)"]);
    let asked = play(&mut state, vec![Event::Look { now: T + 1, view: blocked() }]);
    assert_eq!(asked, ["Waiting(1, Claude Code is asking a question)"]);
    assert!(none.iter().chain(&asked).all(|e| !e.starts_with("Send") && !e.starts_with("Read")));
    // The core refuses what was called for (the word changed since the record): the same waiting, and not again before the retry.
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T), screen(T, idle_screen())]);
    let refused = play(&mut state, vec![Event::Sent { now: T + 50, result: Err(Why::new(Cause::Working, "Claude Code is working")) }]);
    assert_eq!(refused, ["Waiting(1, Claude Code is working)", "Wake(1005)"]);
    assert_eq!(play(&mut state, vec![look(T + 1_000)]), ["Wake(1005)"], "not again before it");
    assert_eq!(play(&mut state, vec![look(T + 5_100)]), ["Read(t1)"]);
}

/// An agent that rests in `done` is sent to: the core has no `if` for `done`, so the call has none; an agent that says `idle` is sent to with `if: "idle"`. The screen guard applies to both.
#[test]
fn an_agent_that_says_done_is_sent_to_without_if_and_one_that_says_idle_with_it() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: done_view() }, screen(T, idle_screen())]);
    assert_eq!(effects, ["Read(t1)", "Send(t1, \"message 1\", [1], without if)"]);
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: view() }, screen(T, idle_screen())]);
    assert_eq!(effects, ["Read(t1)", "Send(t1, \"message 1\", [1])"], "`idle` is the call with `if`");
    // A screen that asks something holds a done agent's message as it holds an idle agent's.
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: done_view() }, screen(T, asks_screen())]);
    assert!(effects.iter().all(|e| !e.starts_with("Send")), "{effects:?}");
}

/// The harm to rule out for `done`: the core cannot be told to type only into a `done` agent, so the one defence is its answer. A status that is not `done` or `idle` means the text went into an agent
/// that had turned `working` (or reported an error) after the look: the run is recorded as sent, with the warning and what the core said, and it is **never sent again**.
#[test]
fn a_message_that_went_into_a_done_agent_that_had_turned_working_is_recorded_with_a_warning_and_not_sent_again() {
    for status in [Some("working"), Some("error"), None] {
        let mut state = State::new();
        play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: done_view() }, screen(T, idle_screen())]);
        let effects = play(&mut state, vec![Event::Sent { now: T + 50, result: Ok(delivered_on(status)) }]);
        let said = status.unwrap_or("had no status");
        assert_eq!(effects, [format!("Accepted(1, Sent into a changed state: Claude Code was done when rundr looked, and {said} when the text went in. It is not sent again, turn 3)")], "{status:?}");
        assert_eq!(label(&state), "Open told@1000", "{status:?}: handed over, the minute starts, nothing waits");
        // Nothing is tried again, now or later.
        let later = play(&mut state, vec![look(T + 5_000), look(T + 120_000)]);
        assert!(later.is_empty(), "{status:?}: {later:?}");
    }
    // The core's answer on `done` or `idle` is the ordinary delivery.
    for status in ["done", "idle"] {
        let mut state = State::new();
        play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Look { now: T, view: done_view() }, screen(T, idle_screen())]);
        let effects = play(&mut state, vec![Event::Sent { now: T + 50, result: Ok(delivered_on(Some(status))) }]);
        assert_eq!(effects, ["Accepted(1, Sent; the agent started working, turn 3)"], "{status}");
    }
    // `if: "idle"` is the core's own refusal of a word that changed: for an idle agent the answer is never a warning.
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T), screen(T, idle_screen())]);
    let effects = play(&mut state, vec![Event::Sent { now: T + 50, result: Ok(delivered_on(Some("working"))) }]);
    assert_eq!(effects, ["Accepted(1, Sent; the agent started working, turn 3)"]);
}

/// The one guard rundr keeps over the screen: a screen that asks something holds the message, whatever the status said.
#[test]
fn a_screen_that_asks_something_holds_the_message_and_it_is_looked_at_again_later() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T), screen(T, asks_screen())]);
    assert_eq!(effects, ["Read(t1)", "Waiting(1, Claude Code is asking you to choose)", "Wake(1005)"]);
    assert!(effects.iter().all(|e| !e.starts_with("Send")));
    assert_eq!(play(&mut state, vec![look(T + 5_000)]), ["Read(t1)"]);
}

#[test]
fn a_look_at_a_screen_that_never_answers_is_given_up_on_and_tried_again() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, look(T)]);
    assert_eq!(play(&mut state, vec![look(T + READ_WITHIN - 1)]), Vec::<String>::new());
    let effects = play(&mut state, vec![look(T + READ_WITHIN)]);
    assert_eq!(effects[0], "Waiting(1, could not read Claude Code's screen: it did not answer)");
    assert_eq!(label(&state), format!("Holding(1: could not read Claude Code's screen: it did not answer retry@{})", (T + READ_WITHIN + SCREEN_RETRY) / 1000));
}

/// What is sent is one plain line, whatever a template, a script or a forge put in it: the core takes nothing out of what it pastes but the paste end.
#[test]
fn what_is_sent_is_one_plain_line_with_no_control_character_in_it() {
    let hostile = "line one\nline two\r\u{3}\u{1b}[201~\r\u{7f}\u{200b}\u{202e}tab\there\u{0}end";
    let text = typed_text(hostile);
    assert!(!text.chars().any(|c| c.is_control() || c == '\u{200b}' || c == '\u{202e}'), "{text:?}");
    assert!(text.starts_with("line one line two"), "{text:?}");
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: Offer { text: hostile.into(), ..send(1) }, now: T }, look(T), screen(T, idle_screen())]);
    let send_line = effects.iter().find(|e| e.starts_with("Send")).expect("a send");
    assert!(!send_line.contains("\\u{1b}") && !send_line.contains("\\r") && !send_line.contains("\\n"), "{send_line}");
    // A message that is nothing once made plain is passed over, not sent.
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: Offer { text: "\u{1b}[201~\r\n".into(), ..send(1) }, now: T }, look(T)]);
    assert_eq!(effects, ["Skipped(1, the message was empty once it was made plain text)"]);
}

/// A fresh agent: with Enter the core is asked to start it with the task; a first message that went in is the run's message; one that did not goes to that terminal like any other, once it is at rest.
#[test]
fn a_fresh_agent_is_started_with_its_task_and_a_first_message_that_did_not_go_in_follows_the_ordinary_way() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: fresh(1, true), now: T }, look(T)]);
    assert_eq!(effects, ["Spawn(1, claude, \"message 1\")"]);
    let started = |first: First| Event::Started { now: T + 10, result: Ok(Spawned { address: "t9".into(), first }) };
    // The core sent it (a template run).
    let mut sent_by_core = State::Spawning { memory: Memory::default(), offer: fresh(1, true), rest: vec![] };
    assert_eq!(play(&mut sent_by_core, vec![started(First::Sent(delivered()))]), ["Accepted(1, Started claude; its first message went in, turn 3)"]);
    // No template: the program alone. It is not at rest yet: the row says why, and nothing is guessed about how long it takes.
    let up = View { agents: vec![Reach { address: "t9".into(), name: "Claude Code".into(), ready: Err(Why::new(Cause::Unknown, "Claude Code has not reported a status")) }], ..View::default() };
    let effects = play(&mut state, vec![started(First::None), Event::Look { now: T + 20, view: up }]);
    assert_eq!(effects, ["Wake(1000)", "Waiting(1, Claude Code has not reported a status)"]);
    let ready = View { agents: vec![Reach { address: "t9".into(), name: "Claude Code".into(), ready: Ok(Rest::Idle) }], ..View::default() };
    let effects = play(&mut state, vec![Event::Look { now: T + 30, view: ready }]);
    assert_eq!(effects, ["Read(t9)"]);
    let effects = play(&mut state, vec![Event::Screen { now: T + 40, terminal: "t9".into(), result: Ok(idle_screen()) }, sent(T + 50)]);
    assert_eq!(effects, ["Send(t9, \"message 1\", [1])", "Accepted(1, Sent; the agent started working, turn 3)"]);
}

/// Hold for me and a fresh agent: it is started bare, and its message is held for the person.
#[test]
fn a_fresh_agent_in_wait_mode_is_started_bare_and_its_message_is_held() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: fresh(1, false), now: T }, look(T)]);
    assert_eq!(effects, ["Spawn(1, claude)"]);
    let effects = play(&mut state, vec![Event::Started { now: T + 10, result: Ok(Spawned { address: "t9".into(), first: First::None }) }]);
    assert_eq!(effects, ["Hold(1, t9, \"message 1\")", "Accepted(1, Started claude)"]);
}

#[test]
fn past_the_limit_of_agent_tabs_a_fresh_agent_is_skipped_with_the_reason() {
    let mut state = State::new();
    let capped = View { fresh_open: 3, fresh_cap: Some(3), ..view() };
    let effects = play(&mut state, vec![Event::Offer { offer: fresh(1, true), now: T }, Event::Look { now: T, view: capped }]);
    assert_eq!(effects.len(), 1);
    assert!(effects[0].starts_with("Skipped(1, 3 agents started by automations are still open"), "{effects:?}");
}

#[test]
fn a_message_an_automation_took_back_is_not_sent_and_one_in_flight_stays_the_cores() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Offer { offer: send(2), now: T }, look(T), screen(T, idle_screen())]);
    // Both went as one; one taking back its message while the send is in flight changes nothing about what is in flight.
    play(&mut state, vec![Event::Withdraw { ticket: 2 }]);
    assert_eq!(play(&mut state, vec![sent(T + 10)]), ["Accepted(1, Sent; the agent started working, turn 3)", "Accepted(2, Sent; the agent started working, turn 3)"]);
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: send(1), now: T }, Event::Withdraw { ticket: 1 }]);
    assert_eq!(label(&state), "Open");
}
