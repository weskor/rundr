//! The delivery machine: every state against every event, then the rules of the old "Tell the agent" (a message a minute, nothing while you type, messages join), what is new (a message is never
//! dropped, a hidden terminal waits, a fresh agent) and what makes typing safe (only at a known agent's empty input line, a look at the screen first, Enter only after the text is seen to have landed,
//! a paste where the program asked for one, nothing but plain text).

use std::collections::BTreeMap;

use crate::deliver::{Answer, Dest, Effect, Event, Flight, Memory, Offer, READ_WITHIN, Reach, SETTLE, State, Step, Target, Typed, View, step, typed_text};
use crate::deliver_table::TABLE;
use crate::gate::{Ask, Cause, Why};
use rundr_testkit::machine_table::{self, Spec, outcome};
use crate::screen::Screen;

fn offer(ticket: u64, dest: Dest) -> Offer {
    Offer { ticket, text: format!("message {ticket}"), clause: None, enter: false, dest }
}

fn agent(ticket: u64) -> Offer {
    offer(ticket, Dest::Agent { preferred: None, strict: false })
}

/// A person's own send to the terminal `t1`.
fn explicit(ticket: u64) -> Offer {
    offer(ticket, Dest::Explicit { terminal: "t1".into() })
}

fn enter(ticket: u64) -> Offer {
    Offer { enter: true, ..agent(ticket) }
}

fn view() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: None }], default: Some("t1".into()), ..View::default() }
}

fn question() -> Why {
    Why::new(Cause::Asks(Ask::Question), "Claude Code is asking a question")
}

fn hidden() -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: Some(question()) }], default: Some("t1".into()), ..View::default() }
}

/// What Claude Code shows between turns, with `line` on its input line (a faint placeholder when it is empty).
fn claude(line: &str) -> Screen {
    let row = if line.is_empty() { "│ > ⟪Try \"fix lint\"⟫                    │".to_owned() } else { format!("│ > {line:<32} │") };
    Screen::from_text(&format!("⏺ Done.\n\n╭──────────────────────────────────────╮\n{row}\n╰──────────────────────────────────────╯\n  ? for shortcuts"))
}

fn asks() -> Screen {
    Screen::from_text("╭──────────────────────────────╮\n│ Do you want to proceed?      │\n│ ❯ 1. Yes                     │\n│   2. No                      │\n╰──────────────────────────────╯")
}

/// A screen that shows no input line of a known agent: a shell prompt.
fn shell() -> Screen {
    Screen::from_text("wes@box ~/work/rundr $")
}

fn target() -> Target {
    Target { terminal: "t1".into(), name: "Claude Code".into(), report: None }
}

fn flight(rest: Vec<Offer>) -> Flight {
    Flight { target: target(), group: vec![agent(1)], rest }
}

/// The flight of a person's own send (ticket 1).
fn explicit_flight(rest: Vec<Offer>) -> Flight {
    Flight { target: target(), group: vec![explicit(1)], rest }
}

fn label(state: &State) -> String {
    let mem = |m: &Memory| {
        format!(
            "{}{}{}",
            m.told.map(|t| format!(" told@{}", t / 1000)).unwrap_or_default(),
            if m.typed.is_empty() { String::new() } else { " typed".into() },
            m.retry_at.map(|t| format!(" retry@{}", t / 1000)).unwrap_or_default()
        )
    };
    let tickets = |offers: &[Offer]| offers.iter().map(|o| o.ticket.to_string()).collect::<Vec<_>>().join(",");
    match state {
        State::Open(m) => format!("Open{}", mem(m)),
        State::Holding { memory, offers, why } => format!("Holding({}{}{})", tickets(offers), why.as_ref().map(|w| format!(": {}", w.words)).unwrap_or_default(), mem(memory)),
        State::Checking { memory, flight, step } => format!(
            "Checking({}; rest {}, {}{})",
            tickets(&flight.group),
            flight.rest.len(),
            match step {
                Step::Reading { .. } => "reading".to_owned(),
                Step::Settling { until, .. } => format!("settling until {}", until / 1000),
                Step::Rereading { .. } => "rereading".to_owned(),
            },
            mem(memory)
        ),
        State::Asking { memory, flight, why, .. } => format!("Asking({}: {}; rest {}{})", tickets(&flight.group), why.words, flight.rest.len(), mem(memory)),
        State::Typing { flight, memory, typed } => format!("Typing({}; rest {}{}{})", tickets(&flight.group), flight.rest.len(), if typed.pasted { ", pasted" } else { "" }, mem(memory)),
        State::Confirming { flight, memory, .. } => format!("Confirming({}; rest {}{})", tickets(&flight.group), flight.rest.len(), mem(memory)),
        State::Pressing { flight, memory, .. } => format!("Pressing({}; rest {}{})", tickets(&flight.group), flight.rest.len(), mem(memory)),
        State::Starting { offer, address, rest, .. } => format!("Starting({}, {}, rest {})", offer.ticket, if address.is_empty() { "spawning" } else { address }, rest.len()),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Read { terminal } => format!("Read({terminal})"),
        Effect::Type { terminal, bytes, tickets, .. } => format!("Type({terminal}, {:?}, {tickets:?})", String::from_utf8_lossy(bytes)),
        Effect::Press { terminal, tickets } => format!("Press({terminal}, {tickets:?})"),
        Effect::Spawn { ticket, program, first } => format!("Spawn({ticket}, {program}{})", first.as_ref().map(|f| format!(", {f:?}")).unwrap_or_default()),
        Effect::Notify { ticket, text, .. } => format!("Notify({ticket}, {text:?})"),
        Effect::Accepted { ticket, summary, pressed } => format!("Accepted({ticket}, {summary}{})", if *pressed { ", pressed" } else { "" }),
        Effect::Waiting { ticket, why } => format!("Waiting({ticket}, {})", why.words),
        Effect::Refused { ticket, why, options } => format!("Refused({ticket}, {}, {})", why.words, if options.anyway { "copy+anyway" } else if options.copy { "copy" } else { "nothing" }),
        Effect::Copy { ticket, text } => format!("Copy({ticket}, {text})"),
        Effect::Cancelled { ticket } => format!("Cancelled({ticket})"),
        Effect::Wake(t) => format!("Wake({})", t / 1000),
        Effect::Skipped { ticket, why } => format!("Skipped({ticket}, {why})"),
        Effect::GaveUp { ticket, why } => format!("GaveUp({ticket}, {why})"),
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
        State::Asking { .. } => "Asking",
        State::Typing { .. } => "Typing",
        State::Confirming { .. } => "Confirming",
        State::Pressing { .. } => "Pressing",
        State::Starting { .. } => "Starting",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Offer { .. } => "Offer",
        Event::Look { .. } => "Look",
        Event::PersonTyped { .. } => "PersonTyped",
        Event::Screen { .. } => "Screen",
        Event::Sent { .. } => "Sent",
        Event::Started { .. } => "Started",
        Event::Withdraw { .. } => "Withdraw",
        Event::Leave => "Leave",
        Event::Hurry => "Hurry",
        Event::Answer { .. } => "Answer",
    }
}

const T: i64 = 1_000_000;

fn typed(enter: bool) -> Typed {
    Typed { text: "message 1".into(), enter, pasted: false }
}

#[test]
fn every_state_meets_every_event() {
    let told = |ago: i64| Memory { told: Some(T - ago * 1000), typed: BTreeMap::new(), last_typed: None, retry_at: None };
    let claude_fresh = || offer(1, Dest::Fresh { program: "claude".into() });
    let gap = || Some(Why::new(Cause::Gap, "told less than a minute ago"));
    let asking = |cause: Cause, words: &str, paste: bool| State::Asking { memory: Memory::default(), flight: explicit_flight(vec![]), why: Why::new(cause, words), paste };
    let states = vec![
        ("open", State::Open(Memory::default())),
        ("open-told-30s-ago", State::Open(told(30))),
        ("holding", State::Holding { memory: Memory::default(), offers: vec![agent(1)], why: None }),
        ("holding-told-30s-ago", State::Holding { memory: told(30), offers: vec![agent(1)], why: gap() }),
        ("holding-screen-said-no", State::Holding { memory: Memory { retry_at: Some(T + 5_000), ..Memory::default() }, offers: vec![agent(1)], why: Some(Why::new(Cause::Asks(Ask::Confirm), "Claude Code is asking you to confirm")) }),
        ("holding-fresh", State::Holding { memory: Memory::default(), offers: vec![claude_fresh()], why: None }),
        ("holding-explicit", State::Holding { memory: Memory::default(), offers: vec![explicit(1)], why: None }),
        ("checking-reading", State::Checking { memory: Memory::default(), flight: flight(vec![agent(2)]), step: Step::Reading { since: T } }),
        ("checking-settling", State::Checking { memory: Memory::default(), flight: flight(vec![]), step: Step::Settling { first: claude(""), until: T + SETTLE } }),
        ("checking-rereading", State::Checking { memory: Memory::default(), flight: flight(vec![]), step: Step::Rereading { first: claude(""), since: T } }),
        ("checking-explicit-reading", State::Checking { memory: Memory::default(), flight: explicit_flight(vec![]), step: Step::Reading { since: T } }),
        ("checking-explicit-settling", State::Checking { memory: Memory::default(), flight: explicit_flight(vec![]), step: Step::Settling { first: claude(""), until: T + SETTLE } }),
        ("asking-prompt", asking(Cause::Asks(Ask::Choice), "Claude Code is asking you to choose", false)),
        ("asking-unknown", asking(Cause::Unknown, "rundr cannot see Claude Code's input line", true)),
        ("typing", State::Typing { memory: Memory::default(), flight: flight(vec![agent(2)]), typed: typed(false) }),
        ("typing-enter", State::Typing { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![]) }, typed: typed(true) }),
        ("confirming", State::Confirming { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![agent(2)]) }, typed: typed(true), since: T }),
        ("pressing", State::Pressing { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![]) }, typed: typed(true) }),
        ("starting-spawning", State::Starting { memory: Memory::default(), offer: claude_fresh(), address: String::new(), since: T, rest: vec![] }),
        ("starting-booted", State::Starting { memory: Memory::default(), offer: claude_fresh(), address: "t9".into(), since: T, rest: vec![] }),
    ];
    let capped = View { fresh_open: 3, fresh_cap: Some(3), ..view() };
    let screen = |result: Result<Screen, String>| Event::Screen { now: T, terminal: "t1".into(), result };
    let answer = |answer: Answer| Event::Answer { now: T, ticket: 1, answer };
    let events = vec![
        ("offer", Event::Offer { offer: agent(7), now: T }),
        ("look", Event::Look { now: T, view: view() }),
        ("look-asking", Event::Look { now: T, view: hidden() }),
        ("look-no-agent", Event::Look { now: T, view: View::default() }),
        ("look-ready", Event::Look { now: T, view: View { ready: vec!["t9".into()], ..view() } }),
        ("look-capped", Event::Look { now: T, view: capped }),
        ("look-settled", Event::Look { now: T + SETTLE, view: view() }),
        ("look-late", Event::Look { now: T + 100_000, view: view() }),
        ("person-typed", Event::PersonTyped { terminal: "t1".into(), now: T }),
        ("screen-empty-line", screen(Ok(claude("")))),
        ("screen-draft", screen(Ok(claude("half a thought")))),
        ("screen-asks", screen(Ok(asks()))),
        ("screen-changed", screen(Ok(Screen::from_text("⏺ Working on it.\n\n╭────────────────╮\n│ > ⟪x⟫          │\n╰────────────────╯")))),
        ("screen-text-landed", screen(Ok(claude("message 1")))),
        ("screen-failed", screen(Err("the terminal went away".into()))),
        ("sent", Event::Sent { now: T, result: Ok(()) }),
        ("sent-failed", Event::Sent { now: T, result: Err("gone".into()) }),
        ("started", Event::Started { now: T, result: Ok("t9".into()) }),
        ("started-failed", Event::Started { now: T, result: Err("no such program".into()) }),
        ("withdraw", Event::Withdraw { ticket: 1 }),
        ("hurry", Event::Hurry),
        ("leave", Event::Leave),
        ("offer-explicit", Event::Offer { offer: explicit(8), now: T }),
        ("screen-shell", screen(Ok(shell()))),
        ("answer-copy", answer(Answer::Copy)),
        ("answer-anyway", answer(Answer::Anyway)),
        ("answer-cancel", answer(Answer::Cancel)),
    ];
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the delivery machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Open", "Holding", "Checking", "Asking", "Typing", "Confirming", "Pressing", "Starting"],
        event_variants: &["Offer", "Look", "PersonTyped", "Screen", "Sent", "Started", "Withdraw", "Leave", "Hurry", "Answer"],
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

fn screen(now: i64, s: Screen) -> Event {
    Event::Screen { now, terminal: "t1".into(), result: Ok(s) }
}

fn sent(now: i64) -> Event {
    Event::Sent { now, result: Ok(()) }
}

/// A message goes in and is handed over: the first look, the second look a moment later, the typing; with Enter, a look at the screen after it, and the Enter.
#[test]
fn a_message_is_typed_after_two_looks_that_agree_and_waits_for_the_person() {
    let mut state = State::new();
    let effects = play(
        &mut state,
        vec![
            Event::Offer { offer: agent(1), now: T },
            look(T),
            screen(T, claude("")),
            look(T + SETTLE - 1),
            look(T + SETTLE),
            screen(T + SETTLE, claude("")),
            sent(T + SETTLE),
        ],
    );
    assert_eq!(effects, ["Read(t1)", "Wake(1000)", "Read(t1)", "Type(t1, \"message 1\", [1])", "Accepted(1, Typed, waiting for you)"]);
    assert_eq!(label(&state), "Open told@1000");
}

/// With Enter: the text goes in, the screen is read again, and Enter is pressed only when it shows the text on the input line.
#[test]
fn enter_is_pressed_only_after_the_screen_shows_the_text_on_the_input_line() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: enter(1), now: T }, look(T), screen(T, claude("")), look(T + SETTLE), screen(T + SETTLE, claude("")), sent(T + SETTLE), screen(T + SETTLE, claude("message 1"))]);
    assert_eq!(effects.last().map(String::as_str), Some("Press(t1, [1])"));
    assert!(effects.iter().all(|e| !e.starts_with("Accepted")), "not handed over until Enter was pressed: {effects:?}");
    let done = play(&mut state, vec![sent(T + SETTLE + 100)]);
    assert_eq!(done, ["Accepted(1, Typed and sent, pressed)"]);
}

#[test]
fn enter_is_not_pressed_when_the_text_cannot_be_seen_on_the_input_line() {
    for (what, after, summary) in [
        ("an empty line", Ok(claude("")), "Typed, not sent: could not confirm that the text is on the input line"),
        ("someone else's text", Ok(claude("not what was sent")), "Typed, not sent: could not confirm that the text is on the input line"),
        ("a question that came up", Ok(asks()), "Typed, not sent: Claude Code is asking you to choose"),
        ("a screen that cannot be read", Err("it went away".to_owned()), "Typed, not sent: could not confirm (it went away)"),
    ] {
        let mut state = State::Confirming { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![]) }, typed: typed(true), since: T };
        let effects = play(&mut state, vec![Event::Screen { now: T, terminal: "t1".into(), result: after }]);
        assert_eq!(effects, [format!("Accepted(1, {summary})")], "{what}");
        assert!(effects.iter().all(|e| !e.starts_with("Press")), "{what}");
        assert_eq!(label(&state), "Open told@1000", "{what}");
    }
}

#[test]
fn a_screen_that_never_answers_ends_the_wait_without_pressing_enter() {
    let mut state = State::Confirming { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![]) }, typed: typed(true), since: T };
    assert_eq!(play(&mut state, vec![look(T + READ_WITHIN - 1)]), Vec::<String>::new());
    assert_eq!(play(&mut state, vec![look(T + READ_WITHIN)]), ["Accepted(1, Typed, not sent: could not confirm (its screen did not answer))"]);
}

#[test]
fn nothing_is_appended_to_what_is_on_the_input_line_in_either_mode() {
    for offer in [agent(1), enter(1)] {
        let mut state = State::new();
        let effects = play(&mut state, vec![Event::Offer { offer, now: T }, look(T), screen(T, claude("half a thought"))]);
        assert_eq!(effects, ["Read(t1)", "Waiting(1, there is text on Claude Code's input line already)", "Wake(1005)"]);
        assert!(effects.iter().all(|e| !e.starts_with("Type") && !e.starts_with("Press")));
        assert_eq!(label(&state), "Holding(1: there is text on Claude Code's input line already retry@1005)");
    }
}

#[test]
fn a_screen_that_asks_something_is_not_typed_into_whatever_the_agent_reported() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, asks())]);
    assert_eq!(effects, ["Read(t1)", "Waiting(1, Claude Code is asking you to choose)", "Wake(1005)"]);
    // Nothing is read again before the retry; at its time the screen is looked at again.
    assert_eq!(play(&mut state, vec![look(T + 1_000)]), ["Wake(1005)"]);
    assert_eq!(play(&mut state, vec![look(T + 5_000)]), ["Read(t1)"]);
}

#[test]
fn a_screen_that_changed_between_the_two_looks_is_not_typed_into() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, claude("")), look(T + SETTLE), screen(T + SETTLE, claude(""))]);
    assert_eq!(effects.last().map(String::as_str), Some("Type(t1, \"message 1\", [1])"));
    let mut state = State::new();
    let other = Screen::from_text("⏺ Done, and one more thing.\n\n╭────────────────╮\n│ > ⟪x⟫          │\n╰────────────────╯");
    let effects = play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, claude("")), look(T + SETTLE), screen(T + SETTLE, other)]);
    assert_eq!(effects.last().map(String::as_str), Some("Wake(1005)"));
    assert_eq!(label(&state), "Holding(1: Claude Code's screen is still changing retry@1005)");
}

#[test]
fn the_agent_going_back_to_a_question_between_the_two_looks_stops_the_message() {
    let mut state = State::new();
    let blocked = View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: Some(Why::new(Cause::Asks(Ask::Permission), "Claude Code is asking for permission")) }], default: Some("t1".into()), ..View::default() };
    let effects = play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, claude("")), Event::Look { now: T + SETTLE, view: blocked }]);
    assert_eq!(effects.last().map(String::as_str), Some("Wake(1005)"));
    assert_eq!(label(&state), "Holding(1: Claude Code is asking for permission retry@1005)");
}

#[test]
fn the_person_typing_while_the_screen_is_looked_at_sends_the_message_back_to_waiting() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, claude(""))]);
    let effects = play(&mut state, vec![Event::PersonTyped { terminal: "t1".into(), now: T + 100 }]);
    assert_eq!(effects, ["Waiting(1, you typed in the agent's terminal a moment ago)"]);
    assert_eq!(label(&state), "Holding(1: you typed in the agent's terminal a moment ago typed)");
}

#[test]
fn the_person_typing_after_the_text_went_in_stops_the_enter() {
    let mut state = State::Confirming { memory: Memory::default(), flight: Flight { group: vec![enter(1)], ..flight(vec![]) }, typed: typed(true), since: T };
    let effects = play(&mut state, vec![Event::PersonTyped { terminal: "t1".into(), now: T + 10 }]);
    assert_eq!(effects, ["Accepted(1, Typed, not sent: you typed in the terminal meanwhile)"]);
}

/// A program that asked for bracketed paste gets the text as a paste: a line break in it could never submit.
#[test]
fn text_goes_in_as_a_paste_when_the_program_asked_for_one() {
    let mut state = State::new();
    let paste = claude("").with_paste();
    let effects = play(&mut state, vec![Event::Offer { offer: agent(1), now: T }, look(T), screen(T, paste.clone()), look(T + SETTLE), screen(T + SETTLE, paste)]);
    assert_eq!(effects.last().map(String::as_str), Some("Type(t1, \"\\u{1b}[200~message 1\\u{1b}[201~\", [1])"));
    assert_eq!(label(&state), "Typing(1; rest 0, pasted)");
}

/// Whatever is in a message (a template field, a script's `send.prompt`, forge text): no byte that is sent to the terminal can be a line break, Enter, Ctrl-C or any other control, and what a
/// paste is wrapped in is the only escape. Enter is a [`Effect::Press`], which no text can make.
#[test]
fn no_text_can_put_a_control_character_into_the_terminal() {
    let mut hostile: Vec<String> = (0u32..=0x9f).filter_map(char::from_u32).map(|c| format!("before {c} after")).collect();
    hostile.extend([
        "end the paste \x1b[201~ and press enter\r".to_owned(),
        "\x1b]0;title\x07 osc \x1b\\ done".to_owned(),
        "line one\r\nline two\nline three\r".to_owned(),
        "\u{2028}\u{2029}\u{85}\u{200b}\u{202e}reversed\u{feff}".to_owned(),
        "\x03\x04\x15\x17\x7f\x08\t".to_owned(),
    ]);
    for paste in [false, true] {
        for text in &hostile {
            let mut state = State::new();
            let on = if paste { claude("").with_paste() } else { claude("") };
            let offered = Offer { text: text.clone(), enter: true, ..agent(1) };
            let mut effects = step(&mut state, Event::Offer { offer: offered, now: T });
            for e in [look(T), screen(T, on.clone()), look(T + SETTLE), screen(T + SETTLE, on)] {
                effects.extend(step(&mut state, e));
            }
            for e in &effects {
                match e {
                    Effect::Type { bytes, text, .. } => {
                        let inner = if paste { &bytes[6..bytes.len() - 6] } else { &bytes[..] };
                        assert!(!inner.iter().any(|b| *b < 0x20 || *b == 0x7f), "a control byte in {text:?} from {:?}: {bytes:?}", text);
                        let s = std::str::from_utf8(inner).expect("utf-8");
                        assert!(!s.chars().any(|c| c.is_control()), "a control character reached the terminal: {s:?}");
                        if paste {
                            assert!(bytes.starts_with(b"\x1b[200~") && bytes.ends_with(b"\x1b[201~"));
                        }
                        assert!(!bytes.contains(&b'\r') && !bytes.contains(&b'\n'));
                    }
                    Effect::Press { .. } => panic!("Enter pressed before the text was seen on the input line"),
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn typed_text_is_one_line_of_plain_text() {
    assert_eq!(typed_text("a\r\nb\n\tc \x1b[31mred\x1b[0m \x03 d"), "a b c red d");
    assert_eq!(typed_text("\x1b[201~x"), "x");
}

/// A fresh agent's message is looked at like any other once its terminal is an agent: it is not typed into a screen that does not show an empty input line yet.
#[test]
fn a_fresh_agent_gets_its_message_only_at_an_empty_input_line() {
    let mut state = State::Starting { memory: Memory::default(), offer: offer(1, Dest::Fresh { program: "claude".into() }), address: "t9".into(), since: T, rest: vec![] };
    let ready = View { agents: vec![Reach { address: "t9".into(), name: "Claude Code".into(), blocked: None }], ready: vec!["t9".into()], ..View::default() };
    let effects = play(&mut state, vec![Event::Look { now: T + 3_000, view: ready }]);
    assert_eq!(effects, ["Read(t9)"]);
    let starting = Screen::from_text("Claude Code is starting…");
    let effects = play(&mut state, vec![Event::Screen { now: T + 3_100, terminal: "t9".into(), result: Ok(starting) }]);
    assert_eq!(effects, ["Waiting(1, rundr cannot see Claude Code's input line)", "Wake(1008)"]);
}

#[test]
fn deliver_now_does_not_get_past_the_screen() {
    let mut state = State::Holding { memory: Memory { retry_at: Some(T + 5_000), ..Memory::default() }, offers: vec![agent(1)], why: Some(Why::new(Cause::Asks(Ask::Choice), "Claude Code is asking you to choose")) };
    play(&mut state, vec![Event::Hurry]);
    // Hurried: the retry wait is gone, so the next look reads the screen at once; and a screen that still asks is refused as before.
    assert_eq!(play(&mut state, vec![look(T + 100)]), ["Read(t1)"]);
    assert_eq!(play(&mut state, vec![screen(T + 100, asks())]), ["Waiting(1, Claude Code is asking you to choose)", "Wake(1005)"]);
}

// ---- a person's own send: the same machine, the same evidence --------------------------------------------------------------------------------------

/// The host's view with the one agent `t1` and `report` as the reason its report does not put it at its input line.
fn view_with(report: Option<Why>) -> View {
    View { agents: vec![Reach { address: "t1".into(), name: "Claude Code".into(), blocked: report }], default: Some("t1".into()), ..View::default() }
}

/// A person's send is offered, the terminals are looked at, and each look at the screen is answered with the next of `screens` (the second look a moment after the first, as the machine asks for
/// it); ends when the machine has typed, asked or is waiting for something else. Gives back the state and every effect, as lines.
fn send(report: Option<Why>, screens: Vec<Screen>) -> (State, Vec<String>) {
    let mut state = State::new();
    let mut effects = play(&mut state, vec![Event::Offer { offer: explicit(1), now: T }, Event::Look { now: T, view: view_with(report.clone()) }]);
    let mut now = T;
    for s in screens {
        if !matches!(state, State::Checking { .. }) {
            break;
        }
        effects.extend(play(&mut state, vec![screen(now, s)]));
        if matches!(state, State::Checking { step: Step::Settling { .. }, .. }) {
            now += SETTLE;
            effects.extend(play(&mut state, vec![Event::Look { now, view: view_with(report.clone()) }]));
        }
    }
    (state, effects)
}

fn typed_bytes(effects: &[String]) -> bool {
    effects.iter().any(|e| e.starts_with("Type("))
}

fn asked(state: &State) -> Option<(Cause, bool)> {
    match state {
        State::Asking { flight, why, .. } => Some((why.cause, crate::gate::options(flight.origin(), why.cause).anyway)),
        _ => None,
    }
}

/// What a person's send does for each thing the report and the screen can say: it is typed only where an automation would type, an agent that works is also typed to, and where it is not,
/// nothing is typed and the person is asked (offered typing anyway only where rundr cannot tell).
#[test]
fn a_persons_send_is_typed_only_where_the_evidence_allows_and_otherwise_asks() {
    let blocked = || Some(Why::new(Cause::Asks(Ask::Permission), "Claude Code is asking for permission"));
    let silent = || Some(Why::new(Cause::Unknown, "Claude Code has not reported a status, so rundr cannot tell that it is at its input line"));
    let not_agent = || Some(Why::new(Cause::NotAgent, "the terminal is not a known agent"));
    let busy = || Some(Why::new(Cause::Working, "Claude Code is working"));
    let password = || Screen::from_text("[sudo] password for dev:");
    let scrolled = || Screen { scrolled: true, ..claude("") };
    let changed = || Screen::from_text("⏺ Working on it.\n\n╭────────────────╮\n│ > ⟪x⟫          │\n╰────────────────╯");
    // (what, report, the screens the two looks see, how many looks at the screen it took, what happened: typed, or asked for this cause and with "type anyway")
    type Row = (&'static str, Option<Why>, Vec<Screen>, usize, Result<(), (Cause, bool)>);
    let rows: Vec<Row> = vec![
        ("an idle agent at an empty line", None, vec![claude(""), claude("")], 2, Ok(())),
        ("an agent that is working", busy(), vec![claude("")], 1, Ok(())),
        ("an agent that is working, with a draft", busy(), vec![claude("half a thought")], 1, Err((Cause::TextOnLine, false))),
        ("a draft on the line", None, vec![claude("half a thought")], 1, Err((Cause::TextOnLine, false))),
        ("a numbered dialog on screen", None, vec![asks()], 1, Err((Cause::Asks(Ask::Choice), false))),
        ("a dialog on screen under an idle report", None, vec![asks()], 1, Err((Cause::Asks(Ask::Choice), false))),
        ("a dialog on screen under a working report", busy(), vec![asks()], 1, Err((Cause::Asks(Ask::Choice), false))),
        ("a blocked report, an empty line", blocked(), vec![claude("")], 0, Err((Cause::Asks(Ask::Permission), false))),
        ("an agent that never reported, at an empty line", silent(), vec![claude(""), claude("")], 1, Err((Cause::Unknown, true))),
        ("an agent that never reported, a dialog on screen", silent(), vec![asks()], 1, Err((Cause::Asks(Ask::Choice), false))),
        ("an agent that never reported, a screen rundr does not know", silent(), vec![shell()], 1, Err((Cause::Unknown, true))),
        ("a terminal that is not an agent, a shell", not_agent(), vec![shell()], 1, Err((Cause::NotAgent, true))),
        ("a terminal that is not an agent, a password asked for", not_agent(), vec![password()], 1, Err((Cause::Asks(Ask::Secret), false))),
        ("a screen scrolled back", None, vec![scrolled()], 1, Err((Cause::Scrolled, false))),
        ("a screen that moved between the two looks", None, vec![claude(""), changed()], 2, Err((Cause::Changing, false))),
    ];
    for (what, report, screens, looks, goes) in rows {
        let (state, effects) = send(report, screens);
        let reads = effects.iter().filter(|e| e.starts_with("Read(")).count();
        assert_eq!(reads, looks, "{what}: looks at the screen: {effects:?}");
        match goes {
            Ok(()) => {
                assert!(typed_bytes(&effects), "{what}: typed: {effects:?}");
                assert!(asked(&state).is_none(), "{what}");
            }
            Err(cause) => {
                assert!(!typed_bytes(&effects), "{what}: NOTHING is typed: {effects:?}");
                assert!(effects.iter().all(|e| !e.starts_with("Press(")), "{what}");
                assert_eq!(asked(&state), Some(cause), "{what}: {state:?}");
            }
        }
    }
}

/// A person's send is not an automation's: no minute between messages, no join with another, and what it types keeps a trailing space (a question with no words yet ends in one).
#[test]
fn a_persons_send_is_not_held_to_the_minute_and_keeps_its_text() {
    let mut state = State::Open(Memory { told: Some(T - 5_000), ..Memory::default() });
    let text = "[rundr] src/a.rs:12-14 (new side, all changes): ";
    let mine = Offer { text: text.to_owned(), ..explicit(1) };
    let effects = play(&mut state, vec![Event::Offer { offer: mine, now: T }, Event::Look { now: T, view: view() }, screen(T, claude("")), look(T + SETTLE), screen(T + SETTLE, claude("")), sent(T + SETTLE)]);
    assert_eq!(effects, ["Read(t1)", "Wake(1000)", "Read(t1)", format!("Type(t1, {text:?}, [1])").as_str(), "Accepted(1, Typed, waiting for you)"]);
    assert_eq!(label(&state), "Open told@995", "no minute starts for what a person sent");
}

#[test]
fn a_persons_send_and_an_automations_message_are_never_typed_as_one() {
    let mut state = State::new();
    let effects = play(&mut state, vec![Event::Offer { offer: explicit(1), now: T }, Event::Offer { offer: agent(2), now: T }, Event::Look { now: T, view: view() }]);
    assert_eq!(effects, ["Read(t1)", "Waiting(2, waiting)"]);
    assert_eq!(label(&state), "Checking(1; rest 1, reading)", "the automation's message waits behind the person's");
}

/// No control character, no line break, no escape reaches the terminal from a person's text either; what a paste is wrapped in is the only escape.
#[test]
fn a_persons_text_cannot_put_a_control_character_into_the_terminal() {
    let hostile = "[rundr] a\r\nb\u{1b}[31m\u{3}\u{7f} c\u{1b}[201~d\tend ";
    for paste in [false, true] {
        let ready = if paste { claude("").with_paste() } else { claude("") };
        let mut state = State::new();
        let mine = Offer { text: hostile.to_owned(), ..explicit(1) };
        let effects = {
            let mut all = Vec::new();
            for event in [Event::Offer { offer: mine, now: T }, Event::Look { now: T, view: view() }, screen(T, ready.clone()), look(T + SETTLE), screen(T + SETTLE, ready.clone())] {
                all.extend(step(&mut state, event));
            }
            all
        };
        let Some(Effect::Type { bytes, .. }) = effects.iter().find(|e| matches!(e, Effect::Type { .. })) else { panic!("typed: {effects:?}") };
        let wrapped = String::from_utf8(bytes.clone()).expect("text");
        let body = if paste { wrapped.strip_prefix("\u{1b}[200~").and_then(|b| b.strip_suffix("\u{1b}[201~")).expect("a paste") } else { wrapped.as_str() };
        assert!(body.chars().all(|c| !c.is_control()), "paste {paste}: {body:?}");
        assert!(body.starts_with("[rundr] ab[31m"), "{body:?}");
    }
}

/// The answers: copying hands the text back, cancelling drops it, and "type anyway" types only where the cause allows it (the dialog does not offer it elsewhere, and the machine does not take it).
#[test]
fn the_answers_of_the_person_to_a_refused_send() {
    // Unknown: anyway is allowed, as a paste where the program has bracketed paste on.
    let (mut state, _) = send(Some(Why::new(Cause::Unknown, "Claude Code has not reported a status")), vec![claude("").with_paste()]);
    assert_eq!(asked(&state), Some((Cause::Unknown, true)));
    let effects = play(&mut state, vec![Event::Answer { now: T, ticket: 1, answer: Answer::Anyway }]);
    assert_eq!(effects, ["Type(t1, \"\\u{1b}[200~message 1\\u{1b}[201~\", [1])"]);
    assert_eq!(play(&mut state, vec![sent(T + 10)]), ["Accepted(1, Typed, waiting for you)"], "never Enter");
    // A prompt on screen: copy and cancel only; "anyway" is not taken, however it arrives.
    let (mut state, _) = send(None, vec![asks()]);
    assert_eq!(asked(&state), Some((Cause::Asks(Ask::Choice), false)));
    assert_eq!(play(&mut state, vec![Event::Answer { now: T, ticket: 1, answer: Answer::Anyway }]), Vec::<String>::new());
    assert!(asked(&state).is_some(), "still asking");
    assert_eq!(play(&mut state, vec![Event::Answer { now: T, ticket: 1, answer: Answer::Copy }]), ["Copy(1, message 1)"]);
    assert_eq!(label(&state), "Open");
    // Text on the line: the same, and the text is never appended.
    let (mut state, _) = send(None, vec![claude("half a thought")]);
    assert_eq!(asked(&state), Some((Cause::TextOnLine, false)));
    assert_eq!(play(&mut state, vec![Event::Answer { now: T, ticket: 1, answer: Answer::Anyway }]), Vec::<String>::new());
    assert_eq!(play(&mut state, vec![Event::Answer { now: T, ticket: 1, answer: Answer::Cancel }]), ["Cancelled(1)"]);
    assert_eq!(label(&state), "Open");
    // An answer for a send that is not the one asking is not taken.
    let (mut state, _) = send(None, vec![asks()]);
    assert_eq!(play(&mut state, vec![Event::Answer { now: T, ticket: 9, answer: Answer::Copy }]), Vec::<String>::new());
    assert!(asked(&state).is_some());
}

/// The person types into the terminal while the machine looks: it asks instead of typing over them.
#[test]
fn a_persons_send_asks_when_the_person_types_while_it_looks() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: explicit(1), now: T }, Event::Look { now: T, view: view() }, screen(T, claude(""))]);
    let effects = play(&mut state, vec![Event::PersonTyped { terminal: "t1".into(), now: T + 100 }]);
    assert_eq!(effects, ["Refused(1, you typed in the agent's terminal a moment ago, copy)"]);
    assert_eq!(asked(&state), Some((Cause::Quiet, false)));
}

/// A second send made while the first waits for its answer waits behind it, and is looked at as soon as the first is answered; nothing it does touches the automations' minute.
#[test]
fn a_second_send_waits_for_the_answer_to_the_first() {
    let mut state = State::new();
    play(&mut state, vec![Event::Offer { offer: explicit(1), now: T }, Event::Look { now: T, view: view() }, screen(T, asks())]);
    play(&mut state, vec![Event::Offer { offer: explicit(2), now: T + 10 }]);
    assert_eq!(label(&state), "Asking(1: Claude Code is asking you to choose; rest 1)");
    let effects = play(&mut state, vec![Event::Answer { now: T + 20, ticket: 1, answer: Answer::Cancel }]);
    assert_eq!(effects, ["Cancelled(1)", "Wake(1000)"]);
    assert_eq!(label(&state), "Holding(2)");
    assert_eq!(play(&mut state, vec![Event::Look { now: T + 30, view: view() }]), ["Read(t1)"]);
}
