//! The recorder's transitions: every state against every event (the table, checked whole by `machine_table`), then the sequences a person goes through.

use super::*;
use crate::keyedit::stroke_of;
use crate::machine_table::{self, IGNORED, Spec, outcome};
use rune::{Key, KeyEvent, Mods, Tx};

fn stroke(c: char) -> Stroke {
    stroke_of(&KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() }, &Tx::default()).unwrap()
}

fn row(id: &str) -> At {
    At::Row(id.to_owned())
}

fn recording(id: &str, replacing: Option<&str>, strokes: &[char]) -> State {
    State::Recording { id: id.to_owned(), replacing: replacing.map(str::to_owned), strokes: strokes.iter().map(|c| stroke(*c)).collect() }
}

fn refused(id: &str, replacing: Option<&str>, strokes: &[char]) -> State {
    State::Refused { id: id.to_owned(), replacing: replacing.map(str::to_owned), strokes: strokes.iter().map(|c| stroke(*c)).collect(), why: "no".to_owned() }
}

fn clash() -> State {
    State::Clash { id: "a".to_owned(), title: "New tab".to_owned(), key: "Ctrl+T".to_owned(), strokes: vec![stroke('t')], replacing: Some("ctrl-y".to_owned()) }
}

fn said_row() -> State {
    State::Said { at: row("a"), line: Line::Done("ok".to_owned()) }
}

fn said_page() -> State {
    State::Said { at: At::Page, line: Line::Failed("keys.json could not be written".to_owned()) }
}

fn variant(s: &State) -> &'static str {
    match s {
        State::Idle => "Idle",
        State::Said { .. } => "Said",
        State::Recording { .. } => "Recording",
        State::Refused { .. } => "Refused",
        State::Clash { .. } => "Clash",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Press { .. } => "Press",
        Event::Escape => "Escape",
        Event::Erase => "Erase",
        Event::Commit => "Commit",
        Event::Stroke { .. } => "Stroke",
        Event::Unbind { .. } => "Unbind",
        Event::Reset { .. } => "Reset",
        Event::ResetAll => "ResetAll",
        Event::Reassign => "Reassign",
        Event::Dismiss => "Dismiss",
        Event::Leave => "Leave",
        Event::Applied { .. } => "Applied",
        Event::Clashed { .. } => "Clashed",
        Event::Declined { .. } => "Declined",
    }
}

fn show(s: &State) -> String {
    let at = |a: &At| match a {
        At::Row(id) => format!("row {id}"),
        At::Page => "page".to_owned(),
    };
    match s {
        State::Idle => "Idle".to_owned(),
        State::Said { at: a, line: Line::Done(w) } => format!("Said({}: done {w})", at(a)),
        State::Said { at: a, line: Line::Failed(w) } => format!("Said({}: failed {w})", at(a)),
        State::Recording { id, replacing, strokes } => format!("Recording({id}, {}, {} strokes)", replacing.as_deref().unwrap_or("one more"), strokes.len()),
        State::Refused { id, replacing, strokes, why } => format!("Refused({id}, {}, {} strokes, {why})", replacing.as_deref().unwrap_or("one more"), strokes.len()),
        State::Clash { id, strokes, .. } => format!("Clash({id}, {} strokes)", strokes.len()),
    }
}

fn effect(e: &Effect) -> String {
    match e {
        Effect::Blur => "Blur".to_owned(),
        Effect::Edit(Edit::Set { id, strokes, reassign, .. }) => format!("Set {id} {} strokes{}", strokes.len(), if *reassign { " reassign" } else { "" }),
        Effect::Edit(Edit::Remove { id, words }) => format!("Remove {id} {words}"),
        Effect::Edit(Edit::ResetOne { id }) => format!("ResetOne {id}"),
        Effect::Edit(Edit::ResetAll) => "ResetAll".to_owned(),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(effect).collect::<Vec<_>>())
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    // Press (the chip being recorded: stop), Press-other (a chip of another row: record it, the keyboard off the controls)
    ("idle", "press the recorded chip", "Recording(a, ctrl-y, 0 strokes) [Blur]"),
    ("idle", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("said row", "press the recorded chip", "Recording(a, ctrl-y, 0 strokes) [Blur]"),
    ("said row", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("said page", "press the recorded chip", "Recording(a, ctrl-y, 0 strokes) [Blur]"),
    ("said page", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("recording, none typed", "press the recorded chip", "Idle"),
    ("recording, none typed", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("recording, one typed", "press the recorded chip", "Idle"),
    ("recording, one typed", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("recording, three typed", "press the recorded chip", "Recording(a, ctrl-y, 0 strokes) [Blur]"),
    ("recording, three typed", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("refused, none typed", "press the recorded chip", "Idle"),
    ("refused, none typed", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("refused, one typed", "press the recorded chip", "Idle"),
    ("refused, one typed", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    ("clash", "press the recorded chip", "Recording(a, ctrl-y, 0 strokes) [Blur]"),
    ("clash", "press another chip", "Recording(b, one more, 0 strokes) [Blur]"),
    // Escape: recording stops; a line is not Escape's here (the page's Escape dismisses it)
    ("idle", "escape", IGNORED),
    ("said row", "escape", IGNORED),
    ("said page", "escape", IGNORED),
    ("recording, none typed", "escape", "Idle"),
    ("recording, one typed", "escape", "Idle"),
    ("recording, three typed", "escape", "Idle"),
    ("refused, none typed", "escape", "Idle"),
    ("refused, one typed", "escape", "Idle"),
    ("clash", "escape", IGNORED),
    // Erase: the last stroke; with none, the key being replaced
    ("idle", "erase", IGNORED),
    ("said row", "erase", IGNORED),
    ("said page", "erase", IGNORED),
    ("recording, none typed", "erase", "Idle [Remove a ctrl-y]"),
    ("recording, one typed", "erase", "Recording(a, ctrl-y, 0 strokes)"),
    ("recording, three typed", "erase", "Recording(a, one more, 2 strokes)"),
    ("refused, none typed", "erase", "Idle [Remove a ctrl-y]"),
    ("refused, one typed", "erase", "Refused(a, ctrl-y, 0 strokes, no)"),
    ("clash", "erase", IGNORED),
    // Commit: Enter with strokes takes them; with none it is a stroke of its own (the page sends a Stroke)
    ("idle", "commit", IGNORED),
    ("said row", "commit", IGNORED),
    ("said page", "commit", IGNORED),
    ("recording, none typed", "commit", IGNORED),
    ("recording, one typed", "commit", "Recording(a, ctrl-y, 1 strokes) [Set a 1 strokes]"),
    ("recording, three typed", "commit", "Recording(a, one more, 3 strokes) [Set a 3 strokes]"),
    ("refused, none typed", "commit", IGNORED),
    ("refused, one typed", "commit", "Recording(a, ctrl-y, 1 strokes) [Set a 1 strokes]"),
    ("clash", "commit", IGNORED),
    // A key that starts a sequence goes on; any other, and any at the longest a sequence goes, is taken as typed
    ("idle", "stroke that starts a sequence", IGNORED),
    ("idle", "stroke", IGNORED),
    ("said row", "stroke that starts a sequence", IGNORED),
    ("said row", "stroke", IGNORED),
    ("said page", "stroke that starts a sequence", IGNORED),
    ("said page", "stroke", IGNORED),
    ("recording, none typed", "stroke that starts a sequence", "Recording(a, ctrl-y, 1 strokes)"),
    ("recording, none typed", "stroke", "Recording(a, ctrl-y, 1 strokes) [Set a 1 strokes]"),
    ("recording, one typed", "stroke that starts a sequence", "Recording(a, ctrl-y, 2 strokes)"),
    ("recording, one typed", "stroke", "Recording(a, ctrl-y, 2 strokes) [Set a 2 strokes]"),
    ("recording, three typed", "stroke that starts a sequence", "Recording(a, one more, 4 strokes) [Set a 4 strokes]"),
    ("recording, three typed", "stroke", "Recording(a, one more, 4 strokes) [Set a 4 strokes]"),
    ("refused, none typed", "stroke that starts a sequence", "Recording(a, ctrl-y, 1 strokes)"),
    ("refused, none typed", "stroke", "Recording(a, ctrl-y, 1 strokes) [Set a 1 strokes]"),
    ("refused, one typed", "stroke that starts a sequence", "Recording(a, ctrl-y, 2 strokes)"),
    ("refused, one typed", "stroke", "Recording(a, ctrl-y, 2 strokes) [Set a 2 strokes]"),
    ("clash", "stroke that starts a sequence", IGNORED),
    ("clash", "stroke", IGNORED),
    // The row buttons end a recording and edit the file
    ("idle", "unbind", "Idle [Remove a ctrl-y]"),
    ("said row", "unbind", "Idle [Remove a ctrl-y]"),
    ("said page", "unbind", "Idle [Remove a ctrl-y]"),
    ("recording, none typed", "unbind", "Idle [Remove a ctrl-y]"),
    ("recording, one typed", "unbind", "Idle [Remove a ctrl-y]"),
    ("recording, three typed", "unbind", "Idle [Remove a ctrl-y]"),
    ("refused, none typed", "unbind", "Idle [Remove a ctrl-y]"),
    ("refused, one typed", "unbind", "Idle [Remove a ctrl-y]"),
    ("clash", "unbind", "Idle [Remove a ctrl-y]"),
    ("idle", "reset", "Idle [ResetOne a]"),
    ("said row", "reset", "Idle [ResetOne a]"),
    ("said page", "reset", "Idle [ResetOne a]"),
    ("recording, none typed", "reset", "Idle [ResetOne a]"),
    ("recording, one typed", "reset", "Idle [ResetOne a]"),
    ("recording, three typed", "reset", "Idle [ResetOne a]"),
    ("refused, none typed", "reset", "Idle [ResetOne a]"),
    ("refused, one typed", "reset", "Idle [ResetOne a]"),
    ("clash", "reset", "Idle [ResetOne a]"),
    ("idle", "reset all", "Idle [ResetAll]"),
    ("said row", "reset all", "Idle [ResetAll]"),
    ("said page", "reset all", "Idle [ResetAll]"),
    ("recording, none typed", "reset all", "Idle [ResetAll]"),
    ("recording, one typed", "reset all", "Idle [ResetAll]"),
    ("recording, three typed", "reset all", "Idle [ResetAll]"),
    ("refused, none typed", "reset all", "Idle [ResetAll]"),
    ("refused, one typed", "reset all", "Idle [ResetAll]"),
    ("clash", "reset all", "Idle [ResetAll]"),
    // Reassign answers a clash, and only that
    ("idle", "reassign", IGNORED),
    ("said row", "reassign", IGNORED),
    ("said page", "reassign", IGNORED),
    ("recording, none typed", "reassign", IGNORED),
    ("recording, one typed", "reassign", IGNORED),
    ("recording, three typed", "reassign", IGNORED),
    ("refused, none typed", "reassign", IGNORED),
    ("refused, one typed", "reassign", IGNORED),
    ("clash", "reassign", "Recording(a, ctrl-y, 1 strokes) [Set a 1 strokes reassign]"),
    // Dismiss takes a line away and leaves a recording as it is
    ("idle", "dismiss", IGNORED),
    ("said row", "dismiss", "Idle"),
    ("said page", "dismiss", "Idle"),
    ("recording, none typed", "dismiss", IGNORED),
    ("recording, one typed", "dismiss", IGNORED),
    ("recording, three typed", "dismiss", IGNORED),
    ("refused, none typed", "dismiss", "Recording(a, ctrl-y, 0 strokes)"),
    ("refused, one typed", "dismiss", "Recording(a, ctrl-y, 1 strokes)"),
    ("clash", "dismiss", "Idle"),
    // Leaving the page or its section ends everything
    ("idle", "leave", IGNORED),
    ("said row", "leave", "Idle"),
    ("said page", "leave", "Idle"),
    ("recording, none typed", "leave", "Idle"),
    ("recording, one typed", "leave", "Idle"),
    ("recording, three typed", "leave", "Idle"),
    ("refused, none typed", "leave", "Idle"),
    ("refused, one typed", "leave", "Idle"),
    ("clash", "leave", "Idle"),
    // What the edit came to
    ("idle", "applied", "Said(row a: done ok)"),
    ("said row", "applied", IGNORED),
    ("said page", "applied", "Said(row a: done ok)"),
    ("recording, none typed", "applied", "Said(row a: done ok)"),
    ("recording, one typed", "applied", "Said(row a: done ok)"),
    ("recording, three typed", "applied", "Said(row a: done ok)"),
    ("refused, none typed", "applied", "Said(row a: done ok)"),
    ("refused, one typed", "applied", "Said(row a: done ok)"),
    ("clash", "applied", "Said(row a: done ok)"),
    ("idle", "clashed", IGNORED),
    ("said row", "clashed", IGNORED),
    ("said page", "clashed", IGNORED),
    ("recording, none typed", "clashed", "Clash(a, 0 strokes)"),
    ("recording, one typed", "clashed", "Clash(a, 1 strokes)"),
    ("recording, three typed", "clashed", "Clash(a, 3 strokes)"),
    ("refused, none typed", "clashed", "Clash(a, 0 strokes)"),
    ("refused, one typed", "clashed", "Clash(a, 1 strokes)"),
    ("clash", "clashed", IGNORED),
    ("idle", "declined under a row", "Said(row a: failed no)"),
    ("said row", "declined under a row", "Said(row a: failed no)"),
    ("said page", "declined under a row", "Said(row a: failed no)"),
    ("recording, none typed", "declined under a row", "Refused(a, ctrl-y, 0 strokes, no)"),
    ("recording, one typed", "declined under a row", "Refused(a, ctrl-y, 0 strokes, no)"),
    ("recording, three typed", "declined under a row", "Refused(a, one more, 2 strokes, no)"),
    ("refused, none typed", "declined under a row", IGNORED),
    ("refused, one typed", "declined under a row", "Refused(a, ctrl-y, 0 strokes, no)"),
    ("clash", "declined under a row", "Said(row a: failed no)"),
    ("idle", "declined for the page", "Said(page: failed no)"),
    ("said row", "declined for the page", "Said(page: failed no)"),
    ("said page", "declined for the page", "Said(page: failed no)"),
    ("recording, none typed", "declined for the page", "Said(page: failed no)"),
    ("recording, one typed", "declined for the page", "Said(page: failed no)"),
    ("recording, three typed", "declined for the page", "Said(page: failed no)"),
    ("refused, none typed", "declined for the page", "Said(page: failed no)"),
    ("refused, one typed", "declined for the page", "Said(page: failed no)"),
    ("clash", "declined for the page", "Said(page: failed no)"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the shortcut recorder",
        states: vec![
            ("idle", State::Idle),
            ("said row", said_row()),
            ("said page", said_page()),
            ("recording, none typed", recording("a", Some("ctrl-y"), &[])),
            ("recording, one typed", recording("a", Some("ctrl-y"), &['x'])),
            ("recording, three typed", recording("a", None, &['x', 'y', 'z'])),
            ("refused, none typed", refused("a", Some("ctrl-y"), &[])),
            ("refused, one typed", refused("a", Some("ctrl-y"), &['x'])),
            ("clash", clash()),
        ],
        events: vec![
            ("press the recorded chip", Event::Press { id: "a".to_owned(), replacing: Some("ctrl-y".to_owned()) }),
            ("press another chip", Event::Press { id: "b".to_owned(), replacing: None }),
            ("escape", Event::Escape),
            ("erase", Event::Erase),
            ("commit", Event::Commit),
            ("stroke that starts a sequence", Event::Stroke { stroke: stroke('g'), leader: true }),
            ("stroke", Event::Stroke { stroke: stroke('g'), leader: false }),
            ("unbind", Event::Unbind { id: "a".to_owned(), words: "ctrl-y".to_owned() }),
            ("reset", Event::Reset { id: "a".to_owned() }),
            ("reset all", Event::ResetAll),
            ("reassign", Event::Reassign),
            ("dismiss", Event::Dismiss),
            ("leave", Event::Leave),
            ("applied", Event::Applied { at: row("a"), said: "ok".to_owned() }),
            ("clashed", Event::Clashed { title: "New tab".to_owned(), key: "Ctrl+T".to_owned() }),
            ("declined under a row", Event::Declined { at: row("a"), why: "no".to_owned() }),
            ("declined for the page", Event::Declined { at: At::Page, why: "no".to_owned() }),
        ],
        state_variant: variant,
        event_variant,
        state_variants: &["Idle", "Said", "Recording", "Refused", "Clash"],
        event_variants: &["Press", "Escape", "Erase", "Commit", "Stroke", "Unbind", "Reset", "ResetAll", "Reassign", "Dismiss", "Leave", "Applied", "Clashed", "Declined"],
        run,
        table: TABLE,
    });
}

/// Feeds events one after the other; the last state and every effect asked.
fn feed(events: impl IntoIterator<Item = Event>) -> (State, Vec<Effect>) {
    let mut state = State::Idle;
    let mut asked = Vec::new();
    for e in events {
        asked.extend(step(&mut state, e));
    }
    (state, asked)
}

fn press(id: &str, replacing: Option<&str>) -> Event {
    Event::Press { id: id.to_owned(), replacing: replacing.map(str::to_owned) }
}

#[test]
fn a_write_that_failed_is_said_under_its_row_and_not_taken_back_by_done() {
    // The old page wrote "keys.json could not be written" to a line no row showed, and the success that followed hid it. Here the one answer is the line.
    let (state, _) = feed([press("pane.zoom", Some("ctrl-y")), Event::Stroke { stroke: stroke('k'), leader: false }, Event::Declined { at: row("pane.zoom"), why: "keys.json could not be written".to_owned() }]);
    assert_eq!(state.line_of("pane.zoom"), Some(Notice::Why("keys.json could not be written")), "recording goes on, with the reason under the row");
    assert!(state.recording().is_some());
    let (state, _) = feed([Event::Unbind { id: "pane.zoom".to_owned(), words: "ctrl-y".to_owned() }, Event::Declined { at: row("pane.zoom"), why: "keys.json could not be written".to_owned() }]);
    assert_eq!(state.line_of("pane.zoom"), Some(Notice::Said(&Line::Failed("keys.json could not be written".to_owned()))));
}

#[test]
fn what_is_said_of_the_whole_page_is_a_line_of_the_page_and_no_row() {
    let (state, _) = feed([Event::ResetAll, Event::Applied { at: At::Page, said: "Every shortcut is back to its shipped keys".to_owned() }]);
    assert_eq!(state.page_line(), Some(&Line::Done("Every shortcut is back to its shipped keys".to_owned())));
    assert!(["pane.zoom", "", "tab.new"].iter().all(|id| state.line_of(id).is_none()), "no row owns it");
}

#[test]
fn a_clash_is_answered_by_reassign_with_the_strokes_it_was_typed_with() {
    let (state, asked) = feed([press("pane.zoom", None), Event::Stroke { stroke: stroke('t'), leader: false }, Event::Clashed { title: "New tab".to_owned(), key: "T".to_owned() }, Event::Reassign]);
    assert_eq!(asked.iter().map(effect).collect::<Vec<_>>(), ["Blur", "Set pane.zoom 1 strokes", "Set pane.zoom 1 strokes reassign"]);
    assert!(state.recording().is_some(), "the answer to the reassign decides the next state");
    let (state, _) = feed([press("pane.zoom", None), Event::Stroke { stroke: stroke('t'), leader: false }, Event::Clashed { title: "New tab".to_owned(), key: "T".to_owned() }, Event::Dismiss]);
    assert_eq!(state, State::Idle, "Cancel leaves the key as it was and records nothing");
}

#[test]
fn a_sequence_goes_on_until_a_stroke_is_not_a_leader_or_it_is_as_long_as_it_goes() {
    let leader = || Event::Stroke { stroke: stroke('g'), leader: true };
    let (state, asked) = feed([press("change.files", None), leader(), leader(), leader()]);
    assert_eq!(asked.len(), 1, "only the Blur: three strokes of a possible four are still open");
    assert_eq!(state.recording().map(|(_, _, s)| s.len()), Some(3));
    let (_, asked) = feed([press("change.files", None), leader(), leader(), leader(), leader()]);
    assert_eq!(asked.last().map(effect).as_deref(), Some("Set change.files 4 strokes"), "the fourth is taken as typed whatever follows it");
}
