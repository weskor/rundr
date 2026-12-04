//! The machine of a message held for the person: every state against every event, then the rules (nothing is sent until the person says so, several are sent together as one, what the person edits is
//! made plain text, a refusal keeps the messages, they expire and are recorded as expired).

use crate::held::{Effect, Event, Item, Origin, Outcome, State, step, text_of};
use crate::report::Rest;
use crate::held_table::TABLE;
use crate::model::Delivered;
use rundr_testkit::machine_table::{self, Spec, outcome};

const T: i64 = 1_000_000;
const DAY: i64 = 24 * 3_600_000;

fn item(id: u64, text: &str) -> Item {
    Item { automation: "aut_1".into(), name: "Reviewer commented".into(), text: text.into(), clause: None, at: T, expires: T + DAY, id, origin: Origin::Automation, uid: format!("u{id}"), record: None }
}

/// A message the person queued: a note on a place, with its send record.
fn mine(id: u64, text: &str) -> Item {
    Item { origin: Origin::Note { place: "src/a.rs:12".into() }, automation: String::new(), name: String::new(), record: Some(format!("rec{id}")), ..item(id, text) }
}

fn delivered() -> Delivered {
    Delivered { status: Some("idle".into()), started: Some(true), turn: 2, changed: false, uncertain: false }
}

fn ids(items: &[Item]) -> String {
    items.iter().map(|i| i.id.to_string()).collect::<Vec<_>>().join(",")
}

fn label(state: &State) -> String {
    let queued = |q: &[Item]| if q.is_empty() { String::new() } else { format!(" queued {}", ids(q)) };
    match state {
        State::Held { items } => format!("Held({})", ids(items)),
        State::Checking { items, id, at } => format!("Checking({} for {id} at {at:?})", ids(items)),
        State::Editing { items, queued: q, only } => format!("Editing({}{}{})", only.map_or(String::new(), |id| format!("only {id} of ")), ids(items), queued(q)),
        State::Sending { items, text, queued: q, at } => format!("Sending({}, {text:?}{}{})", ids(items), queued(q), at.map_or(String::new(), |a| format!(" at {a:?}"))),
        State::Sent { items, queued: q, .. } => format!("Sent({}{})", ids(items), queued(q)),
        State::Discarded { items } => format!("Discarded({})", ids(items)),
        State::Expired { items } => format!("Expired({})", ids(items)),
        State::Failed { items, why } => format!("Failed({}: {why})", ids(items)),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Deliver { text, at } => format!("Deliver({text:?}{})", at.map_or(String::new(), |a| format!(" at {a:?}"))),
        Effect::Read => "Read".to_owned(),
        Effect::Settled { items, outcome } => format!("Settled({}, {})", ids(items), match outcome {
            Outcome::Sent(_) => "sent",
            Outcome::Discarded => "discarded",
            Outcome::Expired => "expired",
        }),
        Effect::Failed { items, why } => format!("Failed({}, {why})", ids(items)),
        Effect::Changed => "Changed".to_owned(),
        Effect::Wake(t) => format!("Wake({})", t / 1000),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    // `Changed` only says the lists redraw: it is in the stories, not in every cell of the table.
    outcome(&before, &label(&state), &effects.iter().filter(|e| **e != Effect::Changed).map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Held { .. } => "Held",
        State::Checking { .. } => "Checking",
        State::Editing { .. } => "Editing",
        State::Sending { .. } => "Sending",
        State::Sent { .. } => "Sent",
        State::Discarded { .. } => "Discarded",
        State::Expired { .. } => "Expired",
        State::Failed { .. } => "Failed",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Add { .. } => "Add",
        Event::Edit { .. } => "Edit",
        Event::SendOne { .. } => "SendOne",
        Event::Remove { .. } => "Remove",
        Event::Move { .. } => "Move",
        Event::Rest { .. } => "Rest",
        Event::Screen { .. } => "Screen",
        Event::EditDone { .. } => "EditDone",
        Event::EditCancel => "EditCancel",
        Event::Send => "Send",
        Event::Delivered { .. } => "Delivered",
        Event::Refused { .. } => "Refused",
        Event::Discard => "Discard",
        Event::Tick { .. } => "Tick",
    }
}

fn states() -> Vec<(&'static str, State)> {
    let expiring = || vec![Item { expires: T + 1_000, ..item(1, "first") }, item(2, "second")];
    vec![
        ("held", State::Held { items: vec![item(1, "first")] }),
        ("held-two", State::Held { items: vec![item(1, "first"), item(2, "second")] }),
        ("held-one-expiring", State::Held { items: expiring() }),
        ("queued-two", State::Held { items: vec![mine(1, "first"), mine(2, "second")] }),
        ("queued-behind-automation", State::Held { items: vec![item(1, "check failed"), mine(2, "second")] }),
        ("checking", State::Checking { items: vec![mine(1, "first"), mine(2, "second")], id: 1, at: Rest::Idle }),
        ("editing", State::Editing { items: vec![item(1, "first")], queued: vec![], only: None }),
        ("editing-one", State::Editing { items: vec![mine(1, "first"), mine(2, "second")], queued: vec![], only: Some(2) }),
        ("sending", State::Sending { items: vec![item(1, "first")], text: "first".into(), queued: vec![item(3, "third")], at: None }),
        ("sending-queued", State::Sending { items: vec![mine(1, "first")], text: "first".into(), queued: vec![mine(2, "second")], at: Some(Rest::Idle) }),
        ("sent", State::Sent { items: vec![item(1, "first")], delivered: delivered(), queued: vec![] }),
        ("discarded", State::Discarded { items: vec![item(1, "first")] }),
        ("expired", State::Expired { items: vec![item(1, "first")] }),
        ("failed", State::Failed { items: vec![item(1, "first")], why: "Claude Code is blocked (permission)".into() }),
    ]
}

fn events() -> Vec<(&'static str, Event)> {
    vec![
        ("add", Event::Add { item: item(9, "ninth") }),
        ("edit", Event::Edit { only: None }),
        ("edit-one", Event::Edit { only: Some(2) }),
        ("send-one", Event::SendOne { id: 1 }),
        ("remove", Event::Remove { id: 1 }),
        ("move-down", Event::Move { id: 1, up: false }),
        ("move-up", Event::Move { id: 2, up: true }),
        ("rest-idle", Event::Rest { at: Rest::Idle }),
        ("rest-done", Event::Rest { at: Rest::Done }),
        ("screen-clear", Event::Screen { asks: false }),
        ("screen-asks", Event::Screen { asks: true }),
        ("edit-done", Event::EditDone { text: "edited\ntext".into() }),
        ("edit-done-empty", Event::EditDone { text: "\r\n".into() }),
        ("edit-cancel", Event::EditCancel),
        ("send", Event::Send),
        ("delivered", Event::Delivered { delivered: delivered() }),
        ("refused", Event::Refused { why: "Claude Code is blocked (permission)".into() }),
        ("discard", Event::Discard),
        ("tick-early", Event::Tick { now: T + 500 }),
        ("tick-late", Event::Tick { now: T + 2_000 }),
    ]
}

#[test]
fn every_state_meets_every_event() {
    let (states, events) = (states(), events());
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the machine of a held message",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Held", "Checking", "Editing", "Sending", "Sent", "Discarded", "Expired", "Failed"],
        event_variants: &["Add", "Edit", "EditDone", "EditCancel", "Send", "SendOne", "Delivered", "Refused", "Discard", "Remove", "Move", "Rest", "Screen", "Tick"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

fn play(state: &mut State, events: Vec<Event>) -> Vec<String> {
    events.into_iter().flat_map(|e| step(state, e)).filter(|e| *e != Effect::Changed).map(|e| effect(&e)).collect()
}

/// The harm to rule out: a message that was held is typed somewhere before the person asked. Nothing but Send, and the dialog's text, asks the host to deliver anything.
#[test]
fn nothing_is_delivered_until_the_person_says_so() {
    let mut state = State::new(item(1, "first"));
    let asked = play(&mut state, vec![Event::Add { item: item(2, "second") }, Event::Tick { now: T + 1 }, Event::Edit { only: None }, Event::EditCancel, Event::Tick { now: T + 2 }]);
    assert!(asked.iter().all(|e| !e.starts_with("Deliver")), "{asked:?}");
    assert_eq!(label(&state), "Held(1,2)");
    assert_eq!(play(&mut state, vec![Event::Send]), ["Deliver(\"first second\")"], "Send: both, as one message");
}

#[test]
fn several_messages_for_one_terminal_queue_in_order_and_go_together_as_one() {
    let mut state = State::new(item(1, "check failed"));
    play(&mut state, vec![Event::Add { item: item(2, "a thread was opened") }]);
    assert_eq!(text_of(state.items()), "check failed a thread was opened");
    let clause = |id: u64, c: &str| Item { clause: Some(("!565".into(), c.into())), ..item(id, "x") };
    let mut state = State::new(clause(1, "check failed: \"lint\""));
    play(&mut state, vec![Event::Add { item: clause(2, "a thread was opened") }]);
    assert!(text_of(state.items()).starts_with("[rundr] !565: check failed: \"lint\"; a thread was opened"), "{}", text_of(state.items()));
}

/// What the person edits is sent as one plain line: the core takes nothing out of what it pastes but the paste end.
#[test]
fn the_dialogs_text_is_made_one_plain_line_before_it_is_sent() {
    let mut state = State::new(item(1, "first"));
    play(&mut state, vec![Event::Edit { only: None }]);
    let asked = play(&mut state, vec![Event::EditDone { text: "line one\nline two\r\u{3}\u{1b}[201~\rend".into() }]);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("Deliver(\"line one line two"), "{asked:?}");
    assert!(!asked[0].contains("\\u{1b}") && !asked[0].contains("\\r") && !asked[0].contains("\\n"), "{asked:?}");
}

/// A refused send keeps the messages, says why, and the person can try again, edit them or discard them. Never forced.
#[test]
fn a_refusal_keeps_the_messages_and_the_person_decides() {
    let mut state = State::new(item(1, "first"));
    play(&mut state, vec![Event::Add { item: item(2, "second") }, Event::Send]);
    let effects = play(&mut state, vec![Event::Add { item: item(3, "third") }, Event::Refused { why: "Claude Code is blocked (permission)".into() }]);
    assert_eq!(effects, ["Failed(1,2,3, Claude Code is blocked (permission))"], "what came while it was sent is kept with the rest");
    assert_eq!(label(&state), "Failed(1,2,3: Claude Code is blocked (permission))");
    assert_eq!(play(&mut state, vec![Event::Send]), ["Deliver(\"first second third\")"]);
    play(&mut state, vec![Event::Refused { why: "again".into() }]);
    assert_eq!(play(&mut state, vec![Event::Discard]), ["Settled(1,2,3, discarded)"]);
}

/// What came while the first were being sent is not lost when they have gone in: the machine says what was queued.
#[test]
fn what_came_while_a_send_was_in_flight_is_still_held_after_it() {
    let mut state = State::new(item(1, "first"));
    play(&mut state, vec![Event::Send, Event::Add { item: item(2, "second") }]);
    assert_eq!(play(&mut state, vec![Event::Delivered { delivered: delivered() }]), ["Settled(1, sent)"]);
    assert!(state.is_over());
    assert_eq!(ids(state.queued()), "2");
}

#[test]
fn messages_expire_one_by_one_when_their_time_has_passed_and_are_recorded() {
    let mut state = State::Held { items: vec![Item { expires: T + 1_000, ..item(1, "first") }, item(2, "second")] };
    assert_eq!(play(&mut state, vec![Event::Tick { now: T + 500 }]), [format!("Wake({})", (T + 1_000) / 1000)], "the next time something expires");
    assert_eq!(play(&mut state, vec![Event::Tick { now: T + 2_000 }]), ["Settled(1, expired)".to_owned(), format!("Wake({})", (T + DAY) / 1000)]);
    assert_eq!(label(&state), "Held(2)");
    assert_eq!(play(&mut state, vec![Event::Tick { now: T + DAY }]), ["Settled(2, expired)"]);
    assert!(state.is_over());
}

/// The person's queue: one message at a time, in order, each only once the agent is at rest and its screen asks nothing; the next waits for that turn to end (the next `Rest`).
#[test]
fn the_queue_delivers_one_message_per_rest_in_order_and_only_to_a_screen_that_asks_nothing() {
    let mut state = State::Held { items: vec![mine(1, "first"), mine(2, "second")] };
    // Nothing is typed by waiting, by time, or by an agent that is not at rest.
    let asked = play(&mut state, vec![Event::Tick { now: T + 1 }, Event::Screen { asks: false }, Event::Delivered { delivered: delivered() }]);
    assert!(asked.iter().all(|e| !e.starts_with("Deliver")), "{asked:?}");
    // At rest: the screen is read; a screen that asks something is a reason to wait, and nothing goes.
    assert_eq!(play(&mut state, vec![Event::Rest { at: Rest::Idle }]), ["Read"]);
    assert_eq!(play(&mut state, vec![Event::Screen { asks: true }]), Vec::<String>::new());
    assert_eq!(label(&state), "Held(1,2)");
    // Clear: the first goes alone, `if idle` for an agent at rest by `idle`; the second waits behind it.
    play(&mut state, vec![Event::Rest { at: Rest::Idle }]);
    assert_eq!(play(&mut state, vec![Event::Screen { asks: false }]), ["Deliver(\"first\" at Idle)"]);
    assert_eq!(play(&mut state, vec![Event::Rest { at: Rest::Idle }, Event::Rest { at: Rest::Idle }]), Vec::<String>::new(), "a look while it is in flight asks for nothing");
    assert_eq!(play(&mut state, vec![Event::Delivered { delivered: delivered() }]), ["Settled(1, sent)"]);
    assert!(state.is_over());
    assert_eq!(ids(state.queued()), "2", "what was behind it is held again, by the engine, for the next rest");
    let mut next = State::Held { items: state.queued().to_vec() };
    assert_eq!(play(&mut next, vec![Event::Rest { at: Rest::Done }, Event::Screen { asks: false }]), ["Read", "Deliver(\"second\" at Done)"]);
}

/// The queue never forces anything: a refusal (the agent turned blocked or busy between the look and the call) types nothing and puts the message back at its place; it is not a failure the person has to clear.
#[test]
fn a_refused_queue_delivery_goes_back_in_line_and_types_nothing() {
    let mut state = State::Held { items: vec![mine(1, "first"), mine(2, "second")] };
    play(&mut state, vec![Event::Rest { at: Rest::Idle }, Event::Screen { asks: false }]);
    let asked = play(&mut state, vec![Event::Refused { why: "Claude Code is blocked (permission)".into() }]);
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(label(&state), "Held(1,2)");
    assert!(state.is_open());
}

/// An automation's message that waits for the person is not delivered by the agent being idle, and does not hold the person's own messages up.
#[test]
fn an_automations_message_waits_for_the_person_and_does_not_hold_the_queue_up() {
    let mut state = State::Held { items: vec![item(1, "check failed"), mine(2, "second")] };
    assert_eq!(state.next_queued().map(|i| i.id), Some(2));
    play(&mut state, vec![Event::Rest { at: Rest::Idle }]);
    assert_eq!(play(&mut state, vec![Event::Screen { asks: false }]), ["Deliver(\"second\" at Idle)"]);
    let mut only = State::Held { items: vec![item(1, "check failed")] };
    assert!(play(&mut only, vec![Event::Rest { at: Rest::Idle }, Event::Screen { asks: false }]).is_empty());
    // Send is the automations' messages; the person's wait their turn.
    let mut both = State::Held { items: vec![item(1, "check failed"), mine(2, "second")] };
    assert_eq!(play(&mut both, vec![Event::Send]), ["Deliver(\"check failed\")"]);
    assert_eq!(ids(both.queued()), "2");
}

/// Edit of one queued message keeps it queued at its place, as one plain line; it is not sent by being edited.
#[test]
fn editing_one_queued_message_changes_its_text_and_keeps_its_place() {
    let mut state = State::Held { items: vec![mine(1, "first"), mine(2, "second")] };
    let asked = play(&mut state, vec![Event::Edit { only: Some(2) }, Event::Add { item: mine(3, "third") }, Event::EditDone { text: "better\nsecond\u{1b}[201~".into() }]);
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(label(&state), "Held(1,2,3)");
    assert_eq!(state.items()[1].text, "better second", "one plain line: no break, no escape");
}
