//! "Send notes to the agent", in process over the `change-notes` scene (two notes): what the message says (one line, a place and a signature and the words of every
//! note, cut to the cap), the preview that shows it first and types nothing, the seam it goes through (the same as Ask: one agent typed into with no Enter, several a
//! choice, none a copy; never needing the "Tell the agent" switch), the mark a typed note gets and a copied one does not, sending again, and the note's own menu.

use super::ask::Ask;
use super::tellnotes::{self, Item, MESSAGE_MAX, Preview, Told};
use super::tests::scene;
use crate::requests::tell::Setting;
use crate::state::{Overlay, Rundr};
use crate::toasts::ToastView;
use rune::Tx;
use serde_json::json;

fn notes_scene(name: &str) -> Rundr {
    scene(name, "change-notes")
}

fn agent(s: &mut Rundr, address: &str, program: &str) {
    let key = program.to_lowercase().replace(' ', "-");
    s.live.insert(address.to_owned(), json!({ "title": address, "program": { "name": program, "key": key, "icon": "claude", "tint": false, "shell": false, "agent": true } }));
}

fn typed(s: &Rundr) -> Option<String> {
    s.tell.last("sp1").map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap())
}

fn toasts(s: &mut Rundr) -> Vec<ToastView> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts()
}

fn preview(s: &Rundr) -> Option<&Preview> {
    s.overlays.iter().find_map(|o| if let Overlay::TellNotes(p) = o { Some(&**p) } else { None })
}

fn told_of(s: &Rundr) -> Vec<Option<String>> {
    let v = &s.changes["sp1"];
    v.listed_notes().into_iter().map(|n| v.notes.get(n).and_then(|note| note.told.as_ref().map(|t| t.agent.clone()))).collect()
}

fn send(s: &mut Rundr) {
    s.change_tell_notes_send(&mut Tx::default());
}

const WHERE: &str = "[rundr] 2 review notes on all changes: 1) src/review/parse.rs:10 (in pub fn read_header(text: &str) -> Option<Header>): ";

#[test]
fn the_message_is_one_plain_line_with_every_notes_place_signature_and_words() {
    let mut s = notes_scene("tell-message");
    s.change_tell_notes_open(None).unwrap();
    let draft = preview(&s).unwrap().draft();
    assert!(draft.text.starts_with(WHERE), "{}", draft.text);
    assert!(draft.text.contains("; 2) src/review/parse.rs:41-42 (in pub fn read_line(raw: &str) -> Option<Line>): Why a tilde?"), "{}", draft.text);
    assert!(!draft.text.chars().any(char::is_control), "one line of plain text: {:?}", draft.text);
    assert!(draft.text.chars().count() <= MESSAGE_MAX);
    assert_eq!((draft.included.len(), draft.left, draft.skipped), (2, 0, 0));
}

#[test]
fn the_preview_types_nothing_and_its_button_types_the_exact_text_with_no_enter_and_without_the_tell_switch() {
    let mut s = notes_scene("tell-typed");
    agent(&mut s, "t2", "Claude Code");
    assert_eq!(s.tell_setting("sp1"), Setting::default(), "Tell the agent is off");
    s.change_tell_notes_open(None).unwrap();
    assert_eq!(typed(&s), None, "opening the preview types nothing");
    let shown = preview(&s).unwrap().draft().text;
    send(&mut s);
    assert!(preview(&s).is_none(), "the preview is gone");
    assert_eq!(typed(&s), Some(shown), "what the preview showed is what was typed, byte for byte");
    assert!(!typed(&s).unwrap().bytes().any(|b| b < 0x20), "no Enter");
    assert_eq!(s.tell_setting("sp1"), Setting::default(), "the switch was not touched");
    let shown = toasts(&mut s);
    assert_eq!((shown[0].title.as_str(), shown[0].show.as_deref()), ("Typed into Claude Code", Some("t2")), "{shown:?}");
    assert_eq!(told_of(&s), [Some("Claude Code".into()), Some("Claude Code".into())], "both notes are marked");
}

#[test]
fn enter_follows_only_where_the_space_says_so() {
    let mut s = notes_scene("tell-enter");
    agent(&mut s, "t2", "Claude Code");
    s.set_tell("sp1", None, Some(true));
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    assert!(typed(&s).unwrap().ends_with('\r'), "Press Enter after it is on: the line is submitted");
}

#[test]
fn with_no_agent_the_text_is_copied_a_toast_says_so_and_nothing_is_marked_sent() {
    let mut s = notes_scene("tell-copy");
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    assert_eq!(typed(&s), None);
    let titles: Vec<String> = toasts(&mut s).into_iter().map(|t| t.title).collect();
    assert_eq!(titles, ["No agent in this space \u{b7} notes copied"]);
    assert_eq!(told_of(&s), [None, None], "a copy reached no agent");
}

#[test]
fn with_several_agents_the_person_chooses_and_the_notes_are_marked_when_it_is_typed() {
    let mut s = notes_scene("tell-pick");
    agent(&mut s, "t1", "Claude Code");
    agent(&mut s, "t2", "omp");
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    let Some(Ask::Pick(pending)) = s.changes["sp1"].ask.clone() else { panic!("Which agent? is open") };
    assert_eq!((pending.agents.len(), pending.told.len()), (2, 2));
    assert_eq!(typed(&s), None);
    assert_eq!(told_of(&s), [None, None], "nothing is marked before it is typed");
    s.change_ask_choose(1, &mut Tx::default());
    assert!(typed(&s).unwrap().starts_with("[rundr] 2 review notes"));
    assert_eq!(told_of(&s), [Some("omp".into()), Some("omp".into())]);
}

#[test]
fn a_note_that_was_sent_is_left_out_until_included_and_a_single_note_goes_whatever_its_mark_says() {
    let mut s = notes_scene("tell-again");
    agent(&mut s, "t2", "Claude Code");
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    // Every note is sent: the preview opens with them included, and unchecking leaves nothing to type.
    s.change_tell_notes_open(None).unwrap();
    let p = preview(&s).unwrap();
    assert!(p.again, "opens with the sent notes included, so there is something to decide");
    assert_eq!(p.sent_count(), 2);
    s.change_tell_notes_again(false);
    assert_eq!(preview(&s).unwrap().draft().text, "", "nothing left to send");
    s.change_tell_notes_again(true);
    assert_eq!(preview(&s).unwrap().draft().included.len(), 2);
    s.change_tell_notes_close();
    // One note, from its menu: it goes on its own, as the only note of the message.
    s.change_tell_notes_open(Some(1)).unwrap();
    let p = preview(&s).unwrap();
    assert!(p.single);
    let text = p.draft().text;
    assert!(text.starts_with("[rundr] 1 review note on all changes: 1) src/review/parse.rs:41-42"), "{text}");
    assert!(!text.contains("parse.rs:10"), "{text}");
    send(&mut s);
    assert_eq!(typed(&s), Some(text));
}

#[test]
fn a_note_written_to_after_it_was_sent_goes_again_by_itself() {
    let mut s = notes_scene("tell-edited");
    agent(&mut s, "t2", "Claude Code");
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    let v = &s.changes["sp1"];
    let first = v.listed_notes()[0];
    let id = v.notes.get(first).unwrap().id.clone();
    // The mark is older than the note's last write.
    v.notes.mark_told(&[id], &rundr_explain::model::TellMark { at: "2000-01-01T00:00:00.000Z".into(), agent: "Claude Code".into() }, 0.0);
    let items = v.tell_items();
    assert_eq!(items.iter().map(|i| i.sent).collect::<Vec<_>>(), [false, true], "the first was written to since, the second was not");
    let p = Preview { space: "sp1".into(), source: "all changes".into(), items, again: false, single: false };
    let draft = p.draft();
    assert_eq!((draft.included.len(), draft.skipped), (1, 1));
    assert!(draft.text.starts_with("[rundr] 1 review note on all changes: 1) src/review/parse.rs:10"), "{}", draft.text);
    assert!(tellnotes::told_words(&s.changes["sp1"].notes.get(first).unwrap(), rundr_core::model::now_ms()).unwrap().ends_with("\u{b7} edited since"));
}

fn item(n: usize, body: &str) -> Item {
    Item { told: Told { id: format!("n{n}"), commit: None }, place: format!("src/a.rs:{n}"), signature: String::new(), body: body.to_owned(), sent: false }
}

#[test]
fn notes_that_do_not_fit_stay_for_another_send_and_the_first_is_cut_to_fit_if_it_alone_is_too_long() {
    let p = Preview { space: "sp1".into(), source: "all changes".into(), items: (1..=20).map(|n| item(n, &format!("{n} {}", "word ".repeat(100)))).collect(), again: false, single: false };
    let d = p.draft();
    assert!(d.text.chars().count() <= MESSAGE_MAX, "{}", d.text.chars().count());
    assert!(d.included.len() < 20 && d.left == 20 - d.included.len() && d.left > 0, "{} included, {} left", d.included.len(), d.left);
    assert!(d.text.starts_with(&format!("[rundr] {} review notes", d.included.len())));
    let one = Preview { items: vec![item(1, &"x ".repeat(3000))], ..p };
    let d = one.draft();
    assert_eq!((d.included.len(), d.left), (1, 0));
    assert!(d.text.chars().count() <= MESSAGE_MAX && d.text.starts_with("[rundr] 1 review note on all changes: 1) src/a.rs:1: x x"), "{}", d.text.chars().count());
}

#[test]
fn what_a_note_holds_cannot_make_the_message_more_than_plain_words() {
    let p = Preview { space: "sp1".into(), source: "all changes".into(), items: vec![item(1, "run\r\nthis\u{1b}[2J\u{7} now\u{200b}")], again: false, single: false };
    let text = p.draft().text;
    assert_eq!(text, "[rundr] 1 review note on all changes: 1) src/a.rs:1: run this now");
}

#[test]
fn a_sent_mark_is_stored_backward_compatibly_and_the_notes_file_keeps_it() {
    // A note file from before the mark loads; a note without it is written without the field.
    let old = r#"{"id":"n1","hunkId":"h","path":"a.rs","scope":"line","lineIdx":1,"oldNo":null,"newNo":2,"quote":null,"body":"b","createdAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-01-01T00:00:00.000Z"}"#;
    let note: rundr_explain::model::Note = serde_json::from_str(old).unwrap();
    assert!(note.told.is_none() && !note.edited_since_told());
    assert!(!serde_json::to_string(&note).unwrap().contains("told"));
    let mut s = notes_scene("tell-stored");
    agent(&mut s, "t2", "Claude Code");
    s.change_tell_notes_open(None).unwrap();
    send(&mut s);
    let dir = s.changes["sp1"].notes.dir().unwrap();
    let file = rundr_explain::store::load_notes(&dir).unwrap();
    assert!(file.notes.iter().all(|n| n.told.as_ref().is_some_and(|t| t.agent == "Claude Code")), "written at once");
}

#[test]
fn it_is_a_command_in_the_palette_that_no_key_needs_and_the_notes_lists_have_the_button() {
    assert!(crate::commands::palette_entries().iter().any(|(title, action)| title == "Send notes to the agent\u{2026}" && action == "change.tell_notes"));
    let mut s = notes_scene("tell-command");
    let mut tx = Tx::default();
    s.run("change.tell_notes", json!({}), &mut tx);
    assert!(preview(&s).is_some(), "the command opens the preview");
    assert_eq!(typed(&s), None);
}
