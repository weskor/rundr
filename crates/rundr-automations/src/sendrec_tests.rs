//! The machine of a send record: every state against every event, then the rules (nothing is "answered" without the core's turn ending; a send the core did not see start says so; a record that cannot be
//! followed says it cannot tell), and what the store keeps.

use crate::sendrec::{Effect, End, Event, GRACE, Place, Record, Seed, Side, State, step};
use crate::sendrec_table::TABLE;
use rundr_testkit::machine_table::{self, Spec, outcome};

const T: i64 = 1_000_000;

fn label(s: &State) -> String {
    match s {
        State::Queued => "Queued".into(),
        State::Sent => "Sent".into(),
        State::Working { turn, .. } => format!("Working({turn})"),
        State::NeedsYou { turn } => format!("NeedsYou({turn})"),
        State::Answered { end, .. } => format!("Answered({})", end.word()),
        State::NotStarted => "NotStarted".into(),
        State::Gone => "Gone".into(),
        State::Superseded => "Superseded".into(),
        State::Unknown => "Unknown".into(),
    }
}

fn effect(e: &Effect) -> String {
    format!("{e:?}")
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    // `Changed` only says the record is written and the lists redraw: it is in the stories, not in every cell.
    outcome(&before, &label(&state), &effects.iter().filter(|e| **e != Effect::Changed).map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Queued => "Queued",
        State::Sent => "Sent",
        State::Working { .. } => "Working",
        State::NeedsYou { .. } => "NeedsYou",
        State::Answered { .. } => "Answered",
        State::NotStarted => "NotStarted",
        State::Gone => "Gone",
        State::Superseded => "Superseded",
        State::Unknown => "Unknown",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Delivered { .. } => "Delivered",
        Event::Terminal { .. } => "Terminal",
        Event::Ended => "Ended",
        Event::Cannot => "Cannot",
        Event::Again => "Again",
    }
}

fn delivered(started: Option<bool>) -> Event {
    Event::Delivered { status: Some("idle".into()), started, turn: 5, at: T }
}

fn terminal(word: Option<&str>, turn: u64, at: i64) -> Event {
    Event::Terminal { status: word.map(str::to_owned), turn, at }
}

pub(crate) fn states() -> Vec<(&'static str, State)> {
    vec![
        ("queued", State::Queued),
        ("sent", State::Sent),
        ("working", State::Working { turn: 5, since: T }),
        ("needs-you", State::NeedsYou { turn: 5 }),
        ("answered", State::Answered { end: End::Idle, at: T + 9_000 }),
        ("not-started", State::NotStarted),
        ("gone", State::Gone),
        ("superseded", State::Superseded),
        ("unknown", State::Unknown),
    ]
}

pub(crate) fn events() -> Vec<(&'static str, Event)> {
    vec![
        ("delivered-started", delivered(Some(true))),
        ("delivered-not-started", delivered(Some(false))),
        ("delivered-unreported", delivered(None)),
        ("turn-ended-idle", terminal(Some("idle"), 6, T + 9_000)),
        ("turn-ended-done", terminal(Some("done"), 6, T + 9_000)),
        ("turn-ended-error", terminal(Some("error"), 6, T + 9_000)),
        ("turn-ended-blocked", terminal(Some("blocked"), 6, T + 9_000)),
        ("turn-ended-working-again", terminal(Some("working"), 7, T + 9_000)),
        ("turn-ended-no-word", terminal(None, 6, T + 9_000)),
        ("same-turn-working", terminal(Some("working"), 5, T + 9_000)),
        ("same-turn-idle-early", terminal(Some("idle"), 5, T + 500)),
        ("same-turn-idle-late", terminal(Some("idle"), 5, T + GRACE)),
        ("same-turn-blocked", terminal(Some("blocked"), 5, T + 9_000)),
        ("earlier-turn", terminal(Some("idle"), 4, T + 9_000)),
        ("ended", Event::Ended),
        ("cannot", Event::Cannot),
        ("again", Event::Again),
    ]
}

#[test]
fn every_state_meets_every_event() {
    let events = events();
    let order: Vec<&'static str> = events.iter().map(|(l, _)| *l).collect();
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the machine of a send record",
        states: states(),
        events,
        state_variant,
        event_variant,
        state_variants: &["Queued", "Sent", "Working", "NeedsYou", "Answered", "NotStarted", "Gone", "Superseded", "Unknown"],
        event_variants: &["Delivered", "Terminal", "Ended", "Cannot", "Again"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

fn place(note: Option<&str>) -> Place {
    Place { path: "src/parse.rs".into(), side: Side::New, start: 10, end: 11, note: note.map(str::to_owned) }
}

fn record(note: Option<&str>, at: i64) -> Record {
    let seed = Seed { kind: crate::sendrec::Kind::Notes, source: "all changes".into(), base: "b".repeat(40), head: "c".repeat(40), places: vec![place(note)] };
    Record::of(seed, "local:/work/rundr", "[rundr] 1 review note on all changes: 1) src/parse.rs:10-11: why?", "t1", "Claude Code", at, Some("d".repeat(40)), State::Sent)
}

/// The harm to rule out: a record that says the agent answered when the core did not say its turn ended. Over every state and every event, "answered" comes only of the core's record being on a later turn.
#[test]
fn a_record_is_answered_only_when_the_cores_turn_moved_on() {
    for (sl, state) in states() {
        for (el, event) in events() {
            let mut next = state.clone();
            step(&mut next, event.clone());
            if matches!(next, State::Answered { .. }) && !matches!(state, State::Answered { .. }) {
                let later = matches!(event, Event::Terminal { turn, .. } if matches!(state, State::Working { turn: t, .. } | State::NeedsYou { turn: t } if turn > t));
                assert!(later, "{sl} x {el} became answered without the turn moving on");
            }
        }
    }
}

#[test]
fn a_status_word_on_the_same_turn_is_not_an_answer_and_a_send_with_no_status_cannot_be_told() {
    let mut r = record(None, T);
    r.feed(Event::Delivered { status: None, started: None, turn: 0, at: T });
    assert_eq!(r.state, State::Unknown, "an agent that reports nothing: rundr cannot tell");
    let mut w = record(None, T);
    w.feed(Event::Delivered { status: Some("idle".into()), started: Some(true), turn: 3, at: T });
    for word in ["idle", "done", "error"] {
        w.feed(Event::Terminal { status: Some(word.into()), turn: 3, at: T + 1_000 });
        assert!(matches!(w.state, State::Working { .. }), "{word} on the same turn: still working");
    }
    assert_eq!(w.core, Some(crate::sendrec::Core { status: Some("idle".into()), started: Some(true), turn: 3 }), "what the core said is kept");
    w.feed(Event::Terminal { status: Some("idle".into()), turn: 4, at: T + 40_000 });
    assert_eq!(w.state, State::Answered { end: End::Idle, at: T + 40_000 });
    assert!(w.unseen_answer());
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::var_os("TMPDIR").unwrap_or_else(|| "/var/tmp".into())).expect("a temp dir")
}

/// Sending the same notes again supersedes the earlier record that was still going (an answered one stays as it was); the file is what the next process reads.
#[test]
fn the_same_notes_sent_again_supersede_the_earlier_send_and_the_file_keeps_both() {
    let d = dir();
    let mut first = record(Some("n1"), T);
    first.feed(Event::Delivered { status: Some("idle".into()), started: Some(true), turn: 1, at: T });
    let mut answered = record(Some("n1"), T + 1);
    answered.state = State::Answered { end: End::Done, at: T + 5 };
    let other = record(Some("n2"), T + 2);
    for r in [first.clone(), answered.clone(), other.clone()] {
        crate::sendstore::add(d.path(), T, r).unwrap();
    }
    let again = record(Some("n1"), T + 100);
    crate::sendstore::add(d.path(), T + 100, again.clone()).unwrap();
    let file = crate::sendstore::load(d.path());
    let state = |id: &str| file.records.iter().find(|r| r.id == id).unwrap().state.clone();
    assert_eq!(state(&first.id), State::Superseded);
    assert!(matches!(state(&answered.id), State::Answered { .. }), "an answer stays an answer");
    assert_eq!(state(&other.id), State::Sent, "other notes are not touched");
    assert_eq!(file.records.len(), 4);
}

#[test]
fn the_store_is_bounded_keeps_what_is_open_and_does_not_lose_a_write_of_another_process() {
    use crate::sendstore::{KEEP_MS, RECORDS_MAX, add, load, update};
    let d = dir();
    // A hundred and twenty finished sends and one that is still going.
    let mut open = record(None, T);
    open.state = State::Working { turn: 1, since: T };
    add(d.path(), T, open.clone()).unwrap();
    for n in 0..RECORDS_MAX as i64 + 20 {
        let mut r = record(None, T + n + 1);
        r.state = State::Answered { end: End::Idle, at: T + n };
        add(d.path(), T + n, r).unwrap();
    }
    let file = load(d.path());
    assert_eq!(file.records.len(), RECORDS_MAX, "the bound");
    assert!(file.records.iter().any(|r| r.id == open.id), "the one still going is kept however many finished ones come after it");
    // A finished record older than the keeping time goes, an open one does not.
    update(d.path(), T + KEEP_MS + 10_000, |_| ()).unwrap();
    let file = load(d.path());
    assert_eq!(file.records.iter().map(|r| r.id.clone()).collect::<Vec<_>>(), [open.id.clone()]);
    // Two writers at once: every record of both is there.
    let path = d.path().to_owned();
    let threads: Vec<_> = (0..2)
        .map(|w| {
            let path = path.clone();
            std::thread::spawn(move || {
                for n in 0..15 {
                    add(&path, T, record(Some(&format!("w{w}n{n}")), T + 1_000 + n)).unwrap();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(load(d.path()).records.len(), 31, "no write was lost to the other");
}

#[test]
fn a_file_that_cannot_be_read_is_set_aside_and_never_overwritten() {
    let d = dir();
    std::fs::write(d.path().join("sends.json"), "{ not json").unwrap();
    assert!(crate::sendstore::load(d.path()).records.is_empty());
    assert_eq!(std::fs::read_to_string(d.path().join("sends.json.unreadable")).unwrap(), "{ not json");
}
