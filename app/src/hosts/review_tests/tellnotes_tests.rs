//! "Send to agent", in process over the `change-notes` scene (two notes): what the message says (one line, a place and a signature and the words of every note, cut to the
//! cap), that one press sends it with no dialog, the seam it goes through (the same as Ask: one agent typed into with no Enter, several a choice that types nothing before
//! it is made, none a copy; needing no automation), the mark a typed note gets and a copied one does not, that nothing new sends nothing and a second press never sends a
//! note twice, and the note's own menu.

use rundr_change::host::ChangeHost;
use rundr_feature_review::ReviewAgents;
use rune::Tx;
use crate::state::Rundr;
use rundr_feature_review::traits::*;
use rundr_automations::ask::Ask;
use rundr_change::tellnotes::MESSAGE_MAX;
use rundr_change::tellnotes::{Item, Preview};
use rundr_automations::ask::{Told};
use crate::change::tests::scene;
use crate::toasts::ToastView;
use serde_json::json;
use crate::requests::records::Queued;
use rundr_feature_review::tell::Way;

fn notes_scene(name: &str) -> Rundr {
    scene(name, "change-notes")
}

fn agent(s: &mut Rundr, address: &str, program: &str) {
    crate::requests::send_support::idle_agent(s, address, program);
}

/// What was last typed for the space, as text, once the sends have settled (a send is typed after its second look at the screen).
fn typed(s: &mut Rundr) -> Option<String> {
    crate::requests::send_support::typed_text(s, "sp1")
}

fn toasts(s: &mut Rundr) -> Vec<ToastView> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts()
}

fn titles(s: &mut Rundr) -> Vec<String> {
    toasts(s).into_iter().map(|t| t.title).collect()
}

fn draft(s: &Rundr) -> rundr_change::tellnotes::Draft {
    s.tell_notes_preview(None).unwrap().draft()
}

fn told_of(s: &Rundr) -> Vec<Option<String>> {
    let v = &s.changes["sp1"];
    v.listed_notes().into_iter().map(|n| v.writing.notes.get(n).and_then(|note| note.told.as_ref().map(|t| t.agent.clone()))).collect()
}

fn press(s: &mut Rundr) {
    s.change_tell_notes(None, &mut Tx::default());
}

const WHERE: &str = "[rundr] 2 review notes on all changes: 1) src/review/parse.rs:10 (in pub fn read_header(text: &str) -> Option<Header>): ";

#[test]
fn the_message_is_one_plain_line_with_every_notes_place_signature_and_words() {
    let s = notes_scene("tell-message");
    let draft = draft(&s);
    assert!(draft.text.starts_with(WHERE), "{}", draft.text);
    assert!(draft.text.contains("; 2) src/review/parse.rs:41-42 (in pub fn read_line(raw: &str) -> Option<Line>): Why a tilde?"), "{}", draft.text);
    assert!(!draft.text.chars().any(char::is_control), "one line of plain text: {:?}", draft.text);
    assert!(draft.text.chars().count() <= MESSAGE_MAX);
    assert_eq!((draft.included.len(), draft.left), (2, 0));
}

#[test]
fn one_press_types_the_exact_text_into_the_one_agent_and_marks_the_notes_and_a_second_press_sends_nothing() {
    let mut s = notes_scene("tell-typed");
    agent(&mut s, "t2", "Claude Code");
    let shown = draft(&s).text;
    assert_eq!(typed(&mut s), None);
    press(&mut s);
    assert!(s.overlays.is_empty(), "no dialog stands between the press and the send");
    assert_eq!(typed(&mut s), Some(shown.clone()), "what the notes say is what was typed, byte for byte");
    assert!(!shown.bytes().any(|b| b < 0x20), "no control character");
    let shown_toasts = toasts(&mut s);
    assert_eq!((shown_toasts[0].title.as_str(), shown_toasts[0].show.as_deref()), ("2 notes sent to Claude Code in another tab", Some("t2")), "{shown_toasts:?}");
    assert_eq!(told_of(&s), [Some("Claude Code".into()), Some("Claude Code".into())], "both notes are marked");
    // Nothing is new: no message goes, and the toast says every note was sent and how to send one again.
    press(&mut s);
    let again = toasts(&mut s);
    assert_eq!(again.iter().filter(|t| t.title.contains("sent to")).count(), 1, "only the first press sent: {again:?}");
    assert!(again.iter().any(|t| t.body.contains("sent already") && t.body.contains("menu sends it again")), "{again:?}");
    assert_eq!(draft(&s).included.len(), 0);
}

#[test]
fn with_no_agent_the_text_is_copied_a_toast_says_so_and_nothing_is_marked_sent() {
    let mut s = notes_scene("tell-copy");
    press(&mut s);
    assert_eq!(typed(&mut s), None);
    assert_eq!(titles(&mut s), ["No agent in this space \u{b7} 2 notes copied"]);
    assert_eq!(told_of(&s), [None, None], "a copy reached no agent");
    assert_eq!(draft(&s).included.len(), 2, "a copy is not a send: the notes are still new");
}

#[test]
fn with_several_agents_the_person_chooses_and_nothing_is_typed_or_marked_before() {
    let mut s = notes_scene("tell-pick");
    agent(&mut s, "t1", "Claude Code");
    agent(&mut s, "t2", "omp");
    press(&mut s);
    let Some(Ask::Pick(pending)) = s.changes["sp1"].ask.clone() else { panic!("Which agent? is open") };
    assert_eq!((pending.agents.len(), pending.payload.told.len()), (2, 2));
    assert_eq!(typed(&mut s), None);
    assert_eq!(told_of(&s), [None, None], "nothing is marked before it is typed");
    // Pressing again while the list waits adds nothing: the notes are on their way.
    press(&mut s);
    assert!(matches!(s.changes["sp1"].ask, Some(Ask::Pick(_))) && typed(&mut s).is_none());
    // Closing the list sends nothing, and the notes are new again.
    s.change_ask_dismiss();
    assert!(s.changes["sp1"].ask.is_none() && typed(&mut s).is_none());
    assert_eq!(draft(&s).included.len(), 2);
    press(&mut s);
    s.change_ask_choose(1, &mut Tx::default());
    assert!(typed(&mut s).unwrap().starts_with("[rundr] 2 review notes"));
    assert_eq!(told_of(&s), [Some("omp".into()), Some("omp".into())]);
}

fn two_agents(name: &str) -> Rundr {
    let mut s = notes_scene(name);
    agent(&mut s, "t1", "Claude Code");
    agent(&mut s, "t2", "omp");
    s
}

fn on_their_way(s: &mut Rundr) -> bool {
    toasts(s).iter().any(|t| t.body.contains("on their way"))
}

#[test]
fn a_press_while_the_list_of_agents_is_open_sends_nothing_and_after_a_layer_reset_dropped_it_the_notes_go_again() {
    let mut s = two_agents("tell-pick-reset");
    press(&mut s);
    assert!(matches!(&s.changes["sp1"].ask, Some(Ask::Pick(p)) if p.payload.told.len() == 2));
    press(&mut s);
    assert!(on_their_way(&mut s), "the notes the list waits with are on their way");
    assert!(matches!(&s.changes["sp1"].ask, Some(Ask::Pick(p)) if p.payload.told.len() == 2) && typed(&mut s).is_none());
    // The list goes with a layer reset (a mode switch, the space left), not with Escape: nothing carries the notes any more.
    s.view_mut("sp1").unwrap().reset_layers();
    assert!(s.changes["sp1"].ask.is_none());
    assert_eq!(draft(&s).included.len(), 2, "nothing is on its way: no id was left behind");
    press(&mut s);
    assert!(matches!(&s.changes["sp1"].ask, Some(Ask::Pick(p)) if p.payload.told.len() == 2), "the button sends again");
}

#[test]
fn a_press_while_a_message_with_the_notes_is_queued_sends_nothing_and_once_removed_from_the_queue_the_notes_go_again() {
    let mut s = notes_scene("tell-queued");
    agent(&mut s, "t2", "Claude Code");
    let told = draft(&s).included;
    let agent = s.ask_agents("sp1").remove(0);
    // The message is on its way into the agent's queue: the engine has not answered.
    let payload = rundr_automations::ask::Payload { told: told.clone(), seed: None, now: false };
    s.delivery.queuing.insert("queue:t2:1".into(), Queued { space: "sp1".into(), key: "k".into(), agent, text: "x".into(), payload, record: None, dir: None, stored: false, applied: None });
    press(&mut s);
    assert!(on_their_way(&mut s) && typed(&mut s).is_none(), "a message being queued carries its notes");
    // The engine says yes: the notes are stamped, and a press still sends nothing.
    s.queued_to_agent_answered("queue:t2:1", Ok(()), &mut Tx::default());
    press(&mut s);
    assert!(typed(&mut s).is_none());
    // The message was removed from the queue (or expired): its stamp comes off and the notes go again.
    let ids: Vec<String> = told.iter().map(|t| t.id.clone()).collect();
    s.tell_unmark("sp1", &ids, 0.0);
    press(&mut s);
    assert!(typed(&mut s).unwrap().starts_with("[rundr] 2 review notes"));
}

#[test]
fn the_menu_item_of_a_note_on_its_way_sends_nothing_but_one_that_was_sent_goes_again() {
    let mut s = two_agents("tell-single-flying");
    press(&mut s);
    s.change_tell_notes(Some(1), &mut Tx::default());
    assert!(on_their_way(&mut s));
    assert!(matches!(&s.changes["sp1"].ask, Some(Ask::Pick(p)) if p.payload.told.len() == 2), "the list still holds both notes: one note's press did not replace it");
    s.change_ask_dismiss();
    s.change_tell_notes(Some(1), &mut Tx::default());
    assert!(matches!(&s.changes["sp1"].ask, Some(Ask::Pick(p)) if p.payload.told.len() == 1), "nothing carries the note any more: it goes");
}

#[test]
fn a_press_whose_route_is_not_the_one_its_label_said_sends_nothing() {
    let mut s = notes_scene("tell-route");
    // "Copy notes" was drawn; an agent has started since.
    agent(&mut s, "t2", "Claude Code");
    s.change_tell_notes_as(None, Some(Way::Copy), &mut Tx::default());
    assert!(typed(&mut s).is_none() && told_of(&s) == [None, None], "the label said copy: nothing was typed");
    assert!(toasts(&mut s).iter().any(|t| t.body.contains("agents changed")));
    // "Send to Claude Code" was drawn; a second agent has appeared: no list opens, nothing is typed.
    agent(&mut s, "t1", "omp");
    s.change_tell_notes_as(None, Some(Way::One("t2".into())), &mut Tx::default());
    assert!(typed(&mut s).is_none() && s.changes["sp1"].ask.is_none());
    // The label that is true goes.
    s.change_tell_notes_as(None, Some(Way::Pick), &mut Tx::default());
    assert!(matches!(s.changes["sp1"].ask, Some(Ask::Pick(_))));
}

#[test]
fn a_second_press_while_the_first_send_is_held_by_the_core_sends_nothing_and_the_notes_are_read_from_that_send() {
    use rundr_core::fake::{self, Options, Timing};
    let mut s = notes_scene("tell-held");
    s.settings.change_snapshots = false;
    let (core, fake) = fake::start(Options { timing: Timing::REAL, ..Options::default() }).expect("a fake core");
    fake.add_terminal("t2", &["claude"], "/work/rundr", json!({}));
    fake.report("t2", "claude-code", "idle");
    s.core = Some(core.clone());
    agent(&mut s, "t2", "Claude Code");
    // The person is typing in the terminal: the core holds the send for their draft, so it is not finished.
    let viewer = core.attach("t2", 80, 24, json!({})).expect("a viewer");
    core.input(viewer.channel, b"half a sentence");
    assert!(fake.wait_until(std::time::Duration::from_secs(5), |f| f.typed("t2") == b"half a sentence"));
    std::mem::forget(viewer);
    press(&mut s);
    assert_eq!(s.sends.sends_keys().len(), 1, "the first send is in flight");
    assert_eq!(told_of(&s), [None, None], "and not stamped");
    assert_eq!(s.tell_flying("sp1").len(), 2);
    press(&mut s);
    assert!(on_their_way(&mut s));
    assert_eq!(s.sends.sends_keys().len(), 1, "a second press made no second send");
    assert!(fake.sends().len() <= 1, "{:?}", fake.sends());
}

#[test]
fn a_note_that_was_sent_is_left_out_and_a_single_note_goes_whatever_its_mark_says() {
    let mut s = notes_scene("tell-again");
    agent(&mut s, "t2", "Claude Code");
    press(&mut s);
    assert_eq!(draft(&s).text, "", "every note is sent: nothing is left to type");
    // One note, from its menu: it goes on its own, as the only note of the message.
    let preview = s.tell_notes_preview(Some(1)).unwrap();
    assert!(preview.single);
    let text = preview.draft().text;
    assert!(text.starts_with("[rundr] 1 review note on all changes: 1) src/review/parse.rs:41-42"), "{text}");
    assert!(!text.contains("parse.rs:10"), "{text}");
    s.change_tell_notes(Some(1), &mut Tx::default());
    assert_eq!(typed(&mut s), Some(text));
}

#[test]
fn a_note_written_to_after_it_was_sent_goes_again_by_itself() {
    let mut s = notes_scene("tell-edited");
    agent(&mut s, "t2", "Claude Code");
    press(&mut s);
    let v = &s.changes["sp1"];
    let first = v.listed_notes()[0];
    let id = v.writing.notes.get(first).unwrap().id.clone();
    // The mark is older than the note's last write.
    v.writing.notes.mark_told(&[id], &rundr_explain::model::TellMark { at: "2000-01-01T00:00:00.000Z".into(), agent: "Claude Code".into() }, 0.0);
    let items = v.tell_items(&[]);
    assert_eq!(items.iter().map(|i| i.sent).collect::<Vec<_>>(), [false, true], "the first was written to since, the second was not");
    let draft = draft(&s);
    assert_eq!(draft.included.len(), 1);
    assert!(draft.text.starts_with("[rundr] 1 review note on all changes: 1) src/review/parse.rs:10"), "{}", draft.text);
    assert!(rundr_change::tellnotes::told_words(&s.changes["sp1"].writing.notes.get(first).unwrap(), rundr_core::model::now_ms()).unwrap().ends_with("\u{b7} edited since"));
}

fn item(n: usize, body: &str) -> Item {
    Item { told: Told { id: format!("n{n}"), commit: None }, place: format!("src/a.rs:{n}"), signature: String::new(), body: body.to_owned(), sent: false, flying: false, at: rundr_automations::sendrec::Place { path: "src/a.rs".into(), side: rundr_automations::sendrec::Side::New, start: n as u32, end: n as u32, note: Some(format!("n{n}")) } }
}

#[test]
fn notes_that_do_not_fit_stay_for_another_send_and_the_first_is_cut_to_fit_if_it_alone_is_too_long() {
    let p = Preview { space: "sp1".into(), source: "all changes".into(), items: (1..=20).map(|n| item(n, &format!("{n} {}", "word ".repeat(100)))).collect(), single: false, base: String::new(), head: String::new() };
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
    let p = Preview { space: "sp1".into(), source: "all changes".into(), items: vec![item(1, "run\r\nthis\u{1b}[2J\u{7} now\u{200b}")], single: false, base: String::new(), head: String::new() };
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
    press(&mut s);
    let dir = s.changes["sp1"].writing.notes.dir().unwrap();
    let file = rundr_explain::store::load_notes(&dir).unwrap();
    assert!(file.notes.iter().all(|n| n.told.as_ref().is_some_and(|t| t.agent == "Claude Code")), "written at once");
}

#[test]
fn it_is_a_command_in_the_palette_that_no_key_needs_and_it_sends() {
    assert!(crate::commands::palette_entries().iter().any(|(title, action)| title == "Send notes to the agent" && action == "change.tell_notes"));
    let mut s = notes_scene("tell-command");
    agent(&mut s, "t2", "Claude Code");
    s.run("change.tell_notes", json!({}), &mut Tx::default());
    assert!(typed(&mut s).unwrap().starts_with("[rundr] 2 review notes"), "the command sends at once");
}
