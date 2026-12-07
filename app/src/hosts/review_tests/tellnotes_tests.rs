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
use rundr_change::Mode;
use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime};
use crate::change::entry_tests::event_of;
use crate::change::tests::runtime;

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

// ---- a press on a working agent: the notes are on their way from the press on ------------------------------------------------------------------

fn queuing_keys(s: &Rundr) -> Vec<String> {
    let mut keys: Vec<String> = s.delivery.queuing.keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn two_quick_presses_on_a_working_agent_queue_the_notes_once_and_an_answer_of_no_frees_them() {
    // The busy scene: Claude Code works and the engine that holds the queue runs.
    let mut s = scene("tell-quick-busy", "tell-notes-busy");
    // The worker that writes the record has not answered: only the press has been.
    press(&mut s);
    assert_eq!(queuing_keys(&s).len(), 1, "the press put the message on its way at once");
    assert_eq!(s.tell_flying("sp1").len(), 2);
    press(&mut s);
    assert_eq!(queuing_keys(&s).len(), 1, "a second press queued nothing");
    assert!(on_their_way(&mut s));
    // The engine says no: the notes are not on their way any more and a press queues them again.
    let key = queuing_keys(&s).remove(0);
    s.queued_to_agent_answered(&key, Err("the engine is gone".into()), &mut Tx::default());
    assert!(s.delivery.queuing.is_empty() && s.tell_flying("sp1").is_empty());
    assert_eq!(draft(&s).included.len(), 2, "the notes were not stamped");
    press(&mut s);
    assert_eq!(queuing_keys(&s).len(), 1);
}

#[test]
fn a_queue_command_that_timed_out_is_not_on_its_way_and_its_notes_can_be_sent_again() {
    use rundr_feature_automations_ui::calls::Calls;
    let mut s = scene("tell-timeout", "tell-notes-busy");
    press(&mut s);
    let key = queuing_keys(&s).remove(0);
    // The command was sent and the engine did not answer in time.
    let calls: &mut Calls<_> = &mut s.autos.calls;
    let command = rundr_automations::engine::Command::Queue { workspace: "k".into(), terminal: "t1".into(), text: "x".into(), origin: rundr_automations::held::Origin::Message, record: None };
    assert!(calls.send(&key, 0.0, command).is_some());
    assert_eq!(s.tell_flying("sp1").len(), 2, "waiting for the engine: still on its way");
    assert!(s.autos.calls.tick(60.0) && s.autos.calls.failure(&key).is_some());
    assert!(s.tell_flying("sp1").is_empty(), "no answer: not on its way");
    press(&mut s);
    assert_eq!(queuing_keys(&s).len(), 2, "the notes were queued again");
    // A late yes for the first command still stamps its notes and takes its entry away.
    s.queued_to_agent_answered(&key, Ok(()), &mut Tx::default());
    assert_eq!(queuing_keys(&s).len(), 1);
    assert_eq!(told_of(&s), [Some("Claude Code".into()), Some("Claude Code".into())]);
}

#[test]
fn an_agent_that_only_started_or_stopped_working_is_the_same_agent_and_another_one_is_not() {
    let mut s = scene("tell-same", "tell-notes-busy");
    // The button was drawn while Claude Code was idle, and it works now: the press goes (queued).
    s.change_tell_notes_as(None, Some(Way::One("t1".into())), &mut Tx::default());
    assert_eq!(queuing_keys(&s).len(), 1);
    assert!(!toasts(&mut s).iter().any(|t| t.body.contains("agents changed")));
    // Drawn while it worked, idle now: typed.
    let mut s = notes_scene("tell-same-idle");
    agent(&mut s, "t2", "Claude Code");
    s.change_tell_notes_as(None, Some(Way::One("t2".into())), &mut Tx::default());
    assert!(typed(&mut s).is_some_and(|t| t.starts_with("[rundr] 2 review notes")));
    // Another agent than the one drawn: nothing goes.
    let mut s = scene("tell-other", "tell-notes-busy");
    s.change_tell_notes_as(None, Some(Way::One("t9".into())), &mut Tx::default());
    assert!(queuing_keys(&s).is_empty() && toasts(&mut s).iter().any(|t| t.body.contains("agents changed")));
}

// ---- a send that lands while another source is shown ---------------------------------------------------------------------------------------------

#[test]
fn a_send_that_lands_while_a_commits_view_is_shown_stamps_the_notes_of_every_session_and_nothing_goes_twice() {
    use rundr_automations::explicit::Event;
    use rundr_automations::model::Delivered;
    use rundr_change::commits::Pick;
    use rundr_change::fixture_commits::{B, HEAD_RS};
    use rundr_change::notes::Scope;
    use rundr_core::fake::{self, Options, Timing};
    use rundr_explain::model::Marker;
    let mut s = scene("tell-lands", "change-commits");
    s.settings.change_snapshots = false;
    let pick = |s: &mut Rundr, to: Pick| s.change_pick_source("sp1", to, &mut Tx::default()).unwrap();
    let write = |s: &mut Rundr, body: &str| {
        let v = s.changes.get_mut("sp1").unwrap();
        let index = v.subject.index.clone().unwrap();
        let file = index.files.iter().find(|f| f.path == HEAD_RS).unwrap();
        let hunk = &file.hunks[0];
        let at = hunk.lines.iter().position(|l| l.marker == Marker::Add && l.new_no == Some(8)).unwrap() as u32;
        v.writing.notes.commit(file, hunk, Scope::Lines { start: at, end: at }, None, body, 1.0);
    };
    // One note written in All changes, one in commit b2's view (it is listed in All changes too).
    write(&mut s, "in the range");
    pick(&mut s, Pick::Commit(B.to_owned()));
    write(&mut s, "in the commit");
    for v in s.changes.values_mut() {
        v.all_mut().refresh_credits();
    }
    pick(&mut s, Pick::All);
    assert_eq!(draft(&s).included.len(), 2);
    assert!(draft(&s).included.iter().any(|t| t.commit.is_some()), "one of them is the commit's");
    // The core holds the send while the person types in the terminal: it is not finished.
    let (core, fake) = fake::start(Options { timing: Timing::REAL, ..Options::default() }).expect("a fake core");
    fake.add_terminal("t1", &["agent"], "/work/rundr", json!({}));
    fake.report("t1", "claude-code", "idle");
    s.core = Some(core.clone());
    agent(&mut s, "t1", "Claude Code");
    let viewer = core.attach("t1", 80, 24, json!({})).expect("a viewer");
    core.input(viewer.channel, b"half a sentence");
    assert!(fake.wait_until(std::time::Duration::from_secs(5), |f| f.typed("t1") == b"half a sentence"));
    press(&mut s);
    let ticket = s.sends.sends_keys().remove(0);
    // The person opens the commit's view; the send lands there.
    pick(&mut s, Pick::Commit(B.to_owned()));
    s.sends_feed(ticket, Event::Sent { result: Ok(Delivered::default()) }, &mut Tx::default());
    assert!(s.sends.sends_keys().is_empty(), "the send is done");
    pick(&mut s, Pick::All);
    for v in s.changes.values_mut() {
        v.all_mut().refresh_credits();
    }
    assert_eq!(told_of(&s), [Some("Claude Code".into()), Some("Claude Code".into())], "both notes are stamped, the commit's too");
    assert_eq!(draft(&s).included.len(), 0, "and the next press has nothing to send");
    press(&mut s);
    assert!(s.sends.sends_keys().is_empty(), "no second send");
    std::mem::forget(viewer);
}

// ---- no key, no sequence and no palette entry sends by accident ---------------------------------------------------------------------------------

#[test]
fn no_default_key_and_no_sequence_sends_to_an_agent_and_the_palette_entries_and_commands_that_send_are_the_known_ones() {
    use rundr_settings::keys::Section;
    let mut s = notes_scene("tell-keys");
    agent(&mut s, "t2", "Claude Code");
    let bound: Vec<String> = crate::keys::defaults().listing().into_iter().filter(|(sec, ..)| *sec == Section::Change).map(|(_, label, _)| label).collect();
    let mut presses: Vec<Vec<KeyEvent>> = bound.iter().map(|l| vec![event_of(l)]).collect();
    presses.extend(rundr_settings::seq::BINDINGS.iter().map(|(keys, _)| keys.iter().map(|k| event_of(if *k == "space" { "Space" } else { k })).collect()));
    let (mut tx, mut now, mut used) = (Tx::default(), 0.0, 0usize);
    for mode in [Mode::Review, Mode::Walkthrough, Mode::Overview] {
        for keys in &presses {
            // The view is open and in front, in `mode`, with nothing over it.
            s.side_put("sp1", rundr_feature_side::State::Open { tabs: rundr_feature_side::Tabs::one(rundr_ui::window::Panel::Changes), focus: rundr_feature_side::Focus::Panel });
            let v = s.changes.get_mut("sp1").unwrap();
            v.mode = mode;
            v.reset_layers();
            v.nav.search.open = false;
            s.overlays.clear();
            for ev in keys {
                now += 0.01;
                s.poll_change_at(now, &mut tx);
                used += usize::from(s.change_key(ev, &mut tx));
            }
            now += 1.0;
            s.poll_change_at(now, &mut tx);
            assert!(typed(&mut s).is_none() && s.sends.sends_keys().is_empty() && s.delivery.queuing.is_empty(), "{keys:?} in {mode:?} sent");
            assert!(!matches!(s.changes["sp1"].ask, Some(Ask::Pick(_))), "{keys:?} in {mode:?} opened the list of agents");
        }
    }
    assert!(used > 60, "{used} presses were used by the view");
    // The palette: what says send, post or publish is known (a new one is seen here). `sends.*` show what came of a send and type nothing.
    let entries = crate::commands::palette_entries();
    let sending: Vec<(&str, &str)> = entries.iter().filter(|(_, action)| !action.starts_with("sends.")).filter(|(title, action)| title.to_lowercase().contains("send") || action.contains("send")).map(|(t, a)| (t.as_str(), a.as_str())).collect();
    assert_eq!(sending, [("Send notes to the agent", "change.tell_notes"), ("Automations: send the held message", "automations.held_send")], "{sending:?}");
    let mut commands: Vec<&str> = crate::commands::all().map(|c| c.name).filter(|n| !n.starts_with("sends.") && (n.contains("send") || n.contains("tell") || n.contains("post") || n.contains("publish"))).collect();
    commands.sort_unstable();
    assert_eq!(commands, ["automations.held_send", "change.tell_notes"]);
}

// ---- the dialog of a send that was not typed -------------------------------------------------------------------------------------------------

fn element(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// A send that was not typed (`scenes/send.rs`): nothing was sent and Cancel has the keyboard, so Enter sends nothing.
#[test]
fn a_send_that_was_not_typed_has_cancel_on_the_keyboard_and_enter_types_nothing() {
    for name in ["send-refused-blocked", "send-refused-unknown", "send-refused-shell"] {
        let mut rt = runtime(scene(&format!("refused-{name}"), name), (1280.0, 800.0));
        rt.invalidate();
        for _ in 0..8 {
            rt.frame(1.0 / 60.0);
        }
        assert!(element(&rt, "send-refused-body").is_some(), "{name}: the dialog");
        let focused = rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key.clone().or(Some(e.path)));
        assert_eq!(focused.as_deref(), Some("send-refused-cancel"), "{name}: Cancel has the keyboard, so Enter types nothing");
        let before = rt.state.delivery.sent.last("sp1").cloned();
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!(element(&rt, "send-refused-body").is_some(), "{name}: Enter on Cancel is no press: the dialog still asks");
        assert_eq!(rt.state.delivery.sent.last("sp1").cloned(), before, "{name}: nothing was typed");
    }
}
