//! What a note is anchored to when the gutter's `+` writes it, and that deleting one asks, whoever asks, about the note it was asked of.

use crate::change::tests::scene;
use crate::state::{Overlay, Rundr};
use opencode_code_view::notes::{LineNotes, LineRange};
use rundr_change::rows::Row;
use rundr_feature_review::diff::{DiffExt, Notes};
use rune::Tx;
use rundr_feature_review::codeview::CodeviewExt as _;
use rune_kit::diff::Side;
use serde_json::{Value, json};

fn new_numbers(s: &Rundr) -> (String, Vec<u32>) {
    let file = &s.changes["sp1"].body.diff.files()[0];
    (file.path().to_owned(), file.hunks[0].lines.iter().filter_map(|l| l.new).collect())
}

/// What a send to the agent would say of the notes: `place` of each, in the notes list's order.
fn places(s: &Rundr) -> Vec<String> {
    s.changes["sp1"].tell_items().into_iter().map(|i| i.place).collect()
}

#[test]
fn the_plus_of_a_dragged_range_writes_the_note_on_the_range_and_one_outside_it_on_its_own_line() {
    let mut s = scene("plus-range", "change-review");
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().code_sync();
    let (path, lines) = new_numbers(&s);
    let (a, b) = (lines[1], lines[lines.len() - 2]);
    assert!(b > a + 1, "a range of several lines");
    // Drag a to b: the "+" on the last line says "Note on lines a-b", and its press is the press on line b.
    s.changes.get_mut("sp1").unwrap().select_lines(0, LineRange { start: a, end: b, side: Some(Side::New), end_side: None });
    Notes { space: "sp1".into() }.plus(&mut s, &path, Some(Side::New), b, &mut tx);
    let v = s.changes.get_mut("sp1").unwrap();
    let Some(rundr_change::note::Target::Lines { start, end, .. }) = v.writing.compose.map(|c| c.target) else { panic!("the composer opened on lines") };
    assert!(end > start, "the composer is on the range, not on one line");
    v.compose_save("Look at all of these.", 1.0);
    assert_eq!(places(&s), [format!("{path}:{a}-{b}")], "what a send says names the range, not its last line");
    // A "+" on a line outside the selection is that line.
    let v = s.changes.get_mut("sp1").unwrap();
    v.select_lines(0, LineRange { start: a, end: b, side: Some(Side::New), end_side: None });
    Notes { space: "sp1".into() }.plus(&mut s, &path, Some(Side::New), lines[0], &mut tx);
    let v = s.changes.get_mut("sp1").unwrap();
    assert_eq!(v.writing.selection.map(|x| x.range().0 == x.range().1), Some(true));
    v.compose_save("Just this one.", 2.0);
    assert_eq!(places(&s).len(), 2);
    assert!(places(&s).contains(&format!("{path}:{}", lines[0])));
}

fn confirm(s: &Rundr) -> Option<(Value, String)> {
    s.overlays.iter().find_map(|o| match o {
        Overlay::Confirm { command, args, .. } => Some((args.clone(), command.clone())),
        _ => None,
    })
}

fn on_note(s: &mut Rundr, n: u32) {
    let v = s.changes.get_mut("sp1").unwrap();
    v.nav.cursor = v.body.rows.iter().position(|r| matches!(r, Row::Saved { n: m, .. } if *m == n)).expect("a saved note row");
}

#[test]
fn deleting_a_note_asks_whether_it_is_d_d_the_menu_or_the_command_and_refuses_another_note() {
    let mut s = scene("delete-asks", "change-notes");
    let mut tx = Tx::default();
    let count = |s: &Rundr| s.changes["sp1"].writing.notes.count();
    let two = count(&s);
    assert!(two >= 2);
    // d d: the act the key fires. Nothing goes until the confirm's Delete.
    on_note(&mut s, 0);
    s.change_act(rundr_settings::seq::Act::NoteDelete, &mut tx);
    let (args, command) = confirm(&s).expect("d d asks");
    assert_eq!((command.as_str(), args["confirmed"].clone()), ("change.note_delete", json!(true)));
    assert_eq!(count(&s), two, "asking deletes nothing");
    let first = args["note"].as_str().unwrap().to_owned();
    // The cursor moves to the other note before Delete is pressed: the answer is refused in words, and nothing is lost.
    s.overlays.clear();
    on_note(&mut s, 1);
    s.run("change.note_delete", args.clone(), &mut tx);
    assert_eq!(count(&s), two, "the question was about another note");
    s.pump_toasts(&mut tx);
    assert!(s.shown_toasts().iter().any(|t| t.body.contains("nothing was deleted")));
    // A confirmed delete that names no note deletes nothing either.
    s.run("change.note_delete", json!({ "confirmed": true }), &mut tx);
    assert_eq!(count(&s), two);
    // The menu's way (the command with the note named) asks about that note and the same answer deletes exactly it.
    on_note(&mut s, 0);
    s.run("change.note_delete", json!({ "note": first }), &mut tx);
    let (args, _) = confirm(&s).expect("the menu asks");
    assert_eq!(args["note"], json!(first));
    s.run("change.note_delete", args, &mut tx);
    assert_eq!(count(&s), two - 1);
    assert!(s.changes["sp1"].writing.notes.all().iter().all(|n| n.id != first), "the note the question named is the one that went");
}

/// The question never says "not sent anywhere" of a note that went somewhere: deleting removes it here only, and a posted comment stays on the request under the person's name.
#[test]
fn the_delete_question_says_where_the_note_already_went() {
    let mut s = scene("delete-says-where", "change-notes");
    let mut tx = Tx::default();
    let ask = |s: &mut Rundr, tx: &mut Tx| {
        s.overlays.clear();
        on_note(s, 0);
        s.run("change.note_delete", Value::Null, tx);
        s.overlays.iter().find_map(|o| match o {
            Overlay::Confirm { detail, args, .. } => Some((detail.clone(), args["note"].as_str().unwrap().to_owned())),
            _ => None,
        })
        .expect("the question")
    };
    let (detail, id) = ask(&mut s, &mut tx);
    let state = |s: &Rundr| s.changes["sp1"].writing.notes.all().iter().find(|n| n.id == id).map(|n| (n.posted.is_some(), n.told.is_some())).unwrap();
    assert_eq!(state(&s), (false, false), "the scene's first note went nowhere yet");
    assert!(detail.contains("not sent anywhere"), "{detail}");
    // Which note is asked about comes first: its first words and where it is, then where it went.
    let note = s.changes["sp1"].writing.notes.all().iter().find(|n| n.id == id).cloned().unwrap();
    let place = format!("{}:{}", note.path, note.new_no.or(note.old_no).expect("a note on a line"));
    let first: String = note.body.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
    let (at_first, at_place, at_went) = (detail.find(&first), detail.find(&place), detail.find("not sent anywhere"));
    assert!(at_first.is_some() && at_place.is_some() && at_first < at_went && at_place < at_went, "{detail}");
    let ids = [id.clone()];
    s.changes["sp1"].writing.notes.mark_told(&ids, &rundr_explain::model::TellMark { at: "2000-01-01T00:00:00.000Z".into(), agent: "Claude Code".into() }, 0.0);
    let (detail, _) = ask(&mut s, &mut tx);
    assert!(detail.contains("Removed here only") && detail.contains("agent already has it") && !detail.contains("request") && !detail.contains("not sent"), "{detail}");
    let mark = rundr_explain::model::PostMark { at: "2000-01-01T00:00:00.000Z".into(), url: None, request_number: 565, head_sha: rundr_change::fixture::HEAD.to_owned() };
    s.changes["sp1"].writing.notes.mark_posted(&ids, &mark, 0.0);
    let (detail, _) = ask(&mut s, &mut tx);
    assert!(detail.contains("stays on the request") && detail.contains("agent already has it") && !detail.contains("not sent"), "{detail}");
    s.changes["sp1"].writing.notes.unmark_told(&ids, 0.0);
    let (detail, _) = ask(&mut s, &mut tx);
    assert!(detail.contains("Removed here only") && detail.contains("stays on the request") && !detail.contains("agent") && !detail.contains("not sent"), "{detail}");
}

fn window(s: Rundr) -> rune::Runtime<Rundr> {
    let mut rt = crate::change::tests::runtime(s, (1280.0, 800.0));
    rt.invalidate();
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut rune::Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn focused(rt: &rune::Runtime<Rundr>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key)
}

#[test]
fn escape_on_a_sidebar_row_gives_the_keyboard_back_to_the_terminal_and_never_acts_in_the_changes_view() {
    let mut s = scene("escape-region", "side-changes");
    s.changes.get_mut("sp1").unwrap().writing.selection = Some(rundr_change::select::Selection { f: 0, h: 0, anchor: 3, head: 5 });
    let mut rt = window(s);
    // Tab walked out of the panel: the ring is on the sidebar while the side machine still has the panel owning the keys.
    rt.update(|_, tx| tx.focus("footer-board", true));
    frames(&mut rt, 3);
    assert_eq!(focused(&rt).as_deref(), Some("footer-board"));
    assert!(rt.state.side_keys(), "the machine has not heard of it");
    let escape = rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() };
    let mut taken = false;
    rt.update(|s, tx| taken = s.handle_key(&escape, tx, false));
    assert!(taken, "the region took it");
    frames(&mut rt, 3);
    assert!(rt.state.changes["sp1"].writing.selection.is_some(), "Escape in the sidebar did not peel the Changes view's selection");
    assert!(!rt.state.side_keys(), "the terminals have the keys again: focus {:?} state {:?}", focused(&rt), rt.state.side_state());
    assert!(focused(&rt).is_some_and(|k| k.starts_with("rundr-term")), "the ring is back in the terminal: {:?}", focused(&rt));
}
