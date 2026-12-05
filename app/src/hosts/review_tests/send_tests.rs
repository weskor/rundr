//! Sending a review, in process: the setting, when the button can open the preview and why not, the preview's words and its focus (Cancel has it, Enter
//! sends nothing, Tab reaches the confirm button, which sends), "Send again", what a send that went does to the notes and what one that failed shows, the
//! progress and what cancels it, and that no key, no sequence and no palette command leads to a send. A send is `rundr_change::send::Poster`: here a recorder that
//! touches nothing (the library's own calls are `crates/rundr-explain/tests/forge_post.rs`'s, against a fake `glab`).

use rundr_change::Mode;
use rune::Tx;
use crate::state::Rundr;
use rundr_feature_review::traits::*;
use crate::change::entry_tests::event_of;
use rundr_change::notes::Scope;
use rundr_change::send::{Job, Phase, Ready, Sending};
use crate::change::tests::{runtime, scene, without_code_marks};
use crate::change::ChangeView;
use crate::requests::Detail;
use rundr_change::request::Fetch;
use rundr_settings::Settings;
use crate::state::Overlay;
use crate::toasts::ToastView;
use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime};
use rundr_explain::forge::post::{Cleanup, PostError, Posted, Progress, Sent, Why};
use rundr_explain::forge::{ForgeError, RequestState};
use rundr_explain::model::{Forge, Note, PostMark};
use rundr_explain::{paths, store};
use serde_json::json;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What a send was asked to do.
#[derive(Clone, Debug)]
struct Called {
    number: u64,
    expect: String,
    bodies: Vec<String>,
    ids: Vec<String>,
}

static CALLS: Mutex<Vec<Called>> = Mutex::new(Vec::new());

/// Sends nothing and records what it was asked (the tests of one binary run side by side: each is told apart by its request's number).
fn recording(job: &Job, _: &dyn Fn(Progress)) -> Result<Posted, PostError> {
    let ids: Vec<String> = job.plan.items.iter().map(|i| i.note.id.clone()).collect();
    let bodies = job.plan.items.iter().map(|i| i.body.clone()).collect();
    CALLS.lock().unwrap().push(Called { number: job.number, expect: job.expect_head.clone(), bodies, ids });
    let results = job.plan.items.iter().enumerate().map(|(i, item)| Sent { note: item.note.clone(), label: item.label.clone(), draft: 100 + i as u64 }).collect();
    Ok(Posted { url: job.plan.url.clone(), number: job.number, head_sha: job.expect_head.clone(), at: store::now_iso(), results })
}

fn calls_of(number: u64) -> Vec<Called> {
    CALLS.lock().unwrap().iter().filter(|c| c.number == number).cloned().collect()
}

/// `change-send-review` as a person reaches it: sending allowed, the dialog not open yet, a request of this test's own number.
fn sendable(name: &str, number: u64) -> Rundr {
    let mut s = scene(name, "change-send-review");
    s.changes.review.send = None;
    s.overlays.clear();
    s.changes.review.poster = recording;
    s.requests.details.get_mut("sp1").unwrap().details.as_mut().unwrap().number = number;
    s
}

fn previewed(name: &str, number: u64) -> Rundr {
    let mut s = sendable(name, number);
    s.change_send_open().expect("the preview opens");
    s
}

fn details(s: &mut Rundr) -> &mut rundr_explain::forge::RequestDetails {
    s.requests.details.get_mut("sp1").unwrap().details.as_mut().unwrap()
}

fn sending(s: &Rundr) -> &Sending {
    s.changes.review.send.as_ref().expect("a send is open")
}

fn toasts(s: &mut Rundr) -> Vec<ToastView> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts()
}

fn window(s: Rundr) -> Runtime<Rundr> {
    let mut rt = runtime(s, (1280.0, 800.0));
    rt.invalidate();
    frames(&mut rt, 8);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn element(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn keyed(rt: &Runtime<Rundr>, prefix: &str) -> Vec<ElementInfo> {
    rt.elements().into_iter().filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with(prefix))).collect()
}

/// The texts of the Markdown a comment of the preview is drawn as, top to bottom (the kit marks a code span with isolate marks, which are left out).
fn rendered(rt: &Runtime<Rundr>, n: usize) -> Vec<String> {
    let marker = format!("/send-item-{n}/body-block/");
    rt.elements().into_iter().filter(|e| !e.exiting && e.path.contains(&marker)).filter_map(|e| e.text).map(|t| without_code_marks(&t)).collect()
}

/// The text of the elements with `key` inside the element keyed `inside`.
fn said_in(rt: &Runtime<Rundr>, inside: &str, key: &str) -> Vec<String> {
    let marker = format!("/{inside}/");
    rt.elements().into_iter().filter(|e| !e.exiting && e.key.as_deref() == Some(key) && e.path.contains(&marker)).filter_map(|e| e.text).collect()
}

fn texts(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.text).collect()
}

/// Scrolls the preview's body until the element keyed `key` is on show in the dialog: the dialog is Large (600 high at most), so the notes that are not sent are below
/// its fold, and a press there would land on what is outside the dialog.
fn reveal(rt: &mut Runtime<Rundr>, key: &str) {
    for _ in 0..60 {
        let dialog = element(rt, "send-review-dialog").expect("the preview is open");
        let e = element(rt, key).unwrap_or_else(|| panic!("{key} is not drawn"));
        let y = e.rect[1] + e.rect[3] / 2.0;
        let (top, bottom) = (dialog.rect[1] + 64.0, dialog.rect[1] + dialog.rect[3] - 64.0);
        if y >= top && y <= bottom {
            return;
        }
        rt.wheel(dialog.rect[0] + dialog.rect[2] / 2.0, dialog.rect[1] + dialog.rect[3] / 2.0, if y > bottom { -120.0 } else { 120.0 });
        frames(rt, 3);
    }
    panic!("{key} could not be scrolled to");
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let e = element(rt, key).unwrap_or_else(|| panic!("{key} is not drawn"));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 8);
}

fn press(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    frames(rt, 4);
}

fn focused(rt: &Runtime<Rundr>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key.clone().or(Some(e.path)))
}

fn session_dir(s: &Rundr) -> std::path::PathBuf {
    paths::session_dir_in(&rundr_settings::home_dir().join("explain"), s.changes["sp1"].subject.change.as_ref().unwrap()).unwrap()
}

fn notes_on_disk(s: &Rundr) -> Vec<Note> {
    store::load_notes(&session_dir(s)).unwrap().notes
}

// ---- the setting -------------------------------------------------------------------------------------------------------------------------

#[test]
fn sending_is_off_until_the_person_turns_it_on_and_a_file_from_before_the_setting_loads() {
    assert!(!Settings::default().allow_posting);
    assert!(!Settings::parse(r#"{"font_size": 15}"#).unwrap().allow_posting, "a file from before the setting existed");
    let on = Settings::parse(r#"{"allow_posting": true}"#).unwrap();
    assert!(on.allow_posting);
    assert!(Settings::default().text().contains(r#""allow_posting": false"#), "written where a person looks for it");
    assert!(on.text().contains(r#""allow_posting": true"#));
    assert!(Settings::parse(r#"{"allow_posting": "yes"}"#).is_err());
}

#[test]
fn with_the_setting_off_nothing_about_sending_is_drawn_and_the_command_refuses() {
    let mut s = sendable("send-off", 9001);
    s.settings.allow_posting = false;
    assert_eq!(s.send_ready("sp1"), None);
    let why = s.change_send_open().expect_err("refused");
    assert!(why.contains("Allow sending reviews to GitLab"), "{why}");
    assert!(s.changes.review.send.is_none() && s.overlays.is_empty());
    s.change_open_summary("sp1", &mut Tx::default());
    let rt = window(s);
    assert!(element(&rt, "summary-close").is_some(), "the closing summary is there");
    assert!(element(&rt, rundr_feature_review::sendview::BUTTON).is_none() && element(&rt, rundr_feature_review::sendview::CAVEAT).is_none(), "and has no Send review button or reason");
    assert!(calls_of(9001).is_empty());
}

#[test]
fn the_button_opens_a_preview_where_it_can_and_says_why_where_it_cannot() {
    // Ready: the request is open, at the head of the range, with notes to send.
    let mut s = sendable("send-ready", 9002);
    assert_eq!(s.send_ready("sp1"), Some(Ready::Go(5)));
    // The ways it cannot, each with its words.
    let no = |s: &Rundr| match s.send_ready("sp1") {
        Some(Ready::No(why)) => why,
        other => panic!("{other:?}"),
    };
    details(&mut s).state = RequestState::Merged;
    assert_eq!(no(&s), "The request is merged, so there is nothing to send to");
    details(&mut s).state = RequestState::Closed;
    assert!(no(&s).contains("closed"));
    details(&mut s).state = RequestState::Open;
    details(&mut s).forge = Forge::Github;
    assert!(no(&s).contains("GitLab"), "GitHub is read-only here");
    details(&mut s).forge = Forge::Gitlab;
    details(&mut s).head_sha = Some("f".repeat(40));
    assert_eq!(s.send_ready("sp1"), Some(Ready::Refresh), "the request has moved on from the range that was read");
    details(&mut s).head_sha = Some(rundr_change::fixture::HEAD.to_owned());
    // No request at all, one being read, one that could not be read.
    let detail = s.requests.details.remove("sp1").unwrap();
    let info = s.requests.found.remove("sp1");
    assert_eq!(no(&s), "This branch has no open request");
    s.requests.details.insert("sp1".into(), Detail::new(Fetch::Loading, None));
    assert_eq!(no(&s), "Reading the request\u{2026}");
    s.requests.details.insert("sp1".into(), Detail::new(Fetch::Failed(ForgeError::Offline(Forge::Gitlab)), None));
    assert_eq!(no(&s), "The request could not be read: glab could not reach the forge");
    s.requests.details.insert("sp1".into(), detail);
    s.requests.found.extend(info.map(|i| ("sp1".to_owned(), i)));
    // A commit's view, or the uncommitted changes, is not the range.
    s.changes.get_mut("sp1").unwrap().subject.source = rundr_change::commits::Source::Worktree;
    assert!(no(&s).contains("All changes"));
    s.changes.get_mut("sp1").unwrap().subject.source = rundr_change::commits::Source::All;
    // Every note sent already, or empty: nothing to send.
    let ids: Vec<String> = s.changes["sp1"].writing.notes.file().notes.iter().map(|n| n.id.clone()).collect();
    let mark = PostMark { at: store::now_iso(), url: None, request_number: 9002, head_sha: rundr_change::fixture::HEAD.to_owned() };
    s.changes["sp1"].writing.notes.mark_posted(&ids, &mark, 0.0);
    assert!(no(&s).contains("No note is left to send"));
    // And the command opens the preview only where the button would: here it cannot.
    assert!(s.change_send_open().is_err() && s.changes.review.send.is_none() && s.overlays.is_empty());
}

#[test]
fn when_the_request_has_moved_the_button_says_refresh_first_and_the_command_refuses() {
    let mut s = sendable("send-refresh", 9005);
    details(&mut s).head_sha = Some("f".repeat(40));
    s.change_open_summary("sp1", &mut Tx::default());
    let err = s.change_send_open().expect_err("refused");
    assert!(err.contains("refresh first"), "{err}");
    assert!(s.changes.review.send.is_none() && s.overlays.is_empty());
    let rt = window(s);
    assert!(texts(&rt).iter().any(|t| t == "Refresh first"), "{:?}", texts(&rt));
    assert!(!texts(&rt).iter().any(|t| t == "Send review\u{2026}"));
    assert!(calls_of(9005).is_empty());
}

// ---- the preview ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_preview_names_the_request_the_account_and_every_comment_as_it_goes_and_what_is_not_sent() {
    let rt = window(previewed("send-preview", 9006));
    let all = texts(&rt);
    for want in ["Send 5 notes as comments to !9006?", "Carry the section git prints after the second @@", "Merges into develop", "As weskor on gitlab.com", "Not sent (2)"] {
        assert!(all.iter().any(|t| t == want), "{want}: {all:?}");
    }
    // The five comments, in the diff's order, each with where it goes and its text whole.
    let labels: Vec<String> = (0..5).map(|n| said_in(&rt, &format!("send-item-{n}"), "label").remove(0)).collect();
    assert_eq!(labels, ["src/review/parse.rs:10", "src/review/parse.rs:41-42", "src/review/parse.rs:41 (old)", "src/review/fold.rs:30 (hunk)", "note on the request"]);
    let bodies: Vec<String> = (0..5).map(|n| rendered(&rt, n).join("\n")).collect();
    assert_eq!(bodies[0], "Is section trimmed anywhere else? The header keeps whatever git prints.", "{:?}", rendered(&rt, 0));
    assert_eq!(bodies[3], "(on this hunk)\nThe new label reads well; the plural could come from one place.", "{:?}", rendered(&rt, 3));
    assert_eq!(bodies[4], "src/review/older.rs:17\nThis file's reader was dropped: is the fallback still needed?", "{:?}", rendered(&rt, 4));
    assert!(bodies.iter().all(|b| !b.contains('`')), "rendered as Markdown: no literal backticks: {bodies:?}");
    assert_eq!(said_in(&rt, "send-item-4", "general"), ["not on a line"]);
    // What is not sent, with its reason, and "Send again" only where a note was sent and written to since.
    assert_eq!(said_in(&rt, "send-unsent-0", "reason"), ["Nothing is written in it."]);
    assert!(said_in(&rt, "send-unsent-1", "reason")[0].starts_with("Sent before and changed since."));
    assert_eq!(keyed(&rt, "send-again-").len(), 1);
    assert!(texts(&rt).iter().any(|t| t == "1 note was already sent, left out."));
    // The buttons: the confirm button is named for what it does.
    assert!(texts(&rt).iter().any(|t| t == "Send 5 comments") && texts(&rt).iter().any(|t| t == "Cancel"));
}

#[test]
fn cancel_has_the_keyboard_enter_sends_nothing_tab_reaches_the_confirm_button_and_the_named_button_sends() {
    let mut rt = window(previewed("send-focus", 9007));
    assert_eq!(focused(&rt).as_deref(), Some("send-cancel"), "the dialog opens on Cancel");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(matches!(sending(&rt.state).phase, Phase::Preview), "Enter on Cancel does not send");
    assert!(calls_of(9007).is_empty());
    // Tab goes on to the confirm button, and Shift+Tab back to Cancel: both are reachable from the keyboard.
    press(&mut rt, Key::Tab, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("send-confirm"));
    press(&mut rt, Key::Tab, Mods { shift: true, ..Mods::default() });
    assert_eq!(focused(&rt).as_deref(), Some("send-cancel"));
    // Nothing above sent anything; the named button does, with the plan the preview showed.
    assert!(calls_of(9007).is_empty());
    tap(&mut rt, "send-confirm");
    let deadline = Instant::now() + Duration::from_secs(5);
    while calls_of(9007).is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let calls = calls_of(9007);
    assert_eq!(calls.len(), 1, "one send");
    assert_eq!((calls[0].expect.as_str(), calls[0].ids.len()), (rundr_change::fixture::HEAD, 5));
    assert_eq!(calls[0].bodies[0], "Is `section` trimmed anywhere else? The header keeps whatever git prints.", "the plan the preview showed, in its order");
    assert!(matches!(sending(&rt.state).phase, Phase::Working { .. }), "the dialog is now a send going on");
}

#[test]
fn cancel_and_escape_close_the_preview_and_send_nothing() {
    let mut rt = window(previewed("send-cancel", 9008));
    tap(&mut rt, "send-cancel");
    assert!(rt.state.changes.review.send.is_none() && rt.state.overlays.is_empty());
    let mut rt = window(previewed("send-escape", 9008));
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.changes.review.send.is_none() && rt.state.overlays.is_empty());
    assert!(calls_of(9008).is_empty());
}

#[test]
fn send_again_puts_a_note_that_was_sent_and_written_to_since_back_in_as_a_new_comment_and_leave_out_takes_it_out() {
    let mut rt = window(previewed("send-again", 9009));
    let again = keyed(&rt, "send-again-")[0].key.clone().unwrap();
    reveal(&mut rt, &again);
    tap(&mut rt, &again);
    assert!(texts(&rt).iter().any(|t| t == "Send 6 notes as comments to !9009?"), "{:?}", texts(&rt).iter().filter(|t| t.contains("Send") || t.contains("Include")).collect::<Vec<_>>());
    assert!(texts(&rt).iter().any(|t| t == "Send 6 comments") && texts(&rt).iter().any(|t| t == "Not sent (1)"));
    let item = rt.state.changes.review.send.as_ref().unwrap().plan.items.iter().find(|i| i.body.contains("(I tried it: it does.)")).expect("the edited text goes").clone();
    assert!(texts(&rt).iter().any(|t| t == "Included: posts as a new comment") && (0..8).any(|n| rendered(&rt, n).iter().any(|t| t.contains("(I tried it: it does.)"))));
    let leave = keyed(&rt, "send-leave-")[0].key.clone().unwrap();
    tap(&mut rt, &leave);
    assert!(texts(&rt).iter().any(|t| t == "Send 5 notes as comments to !9009?") && keyed(&rt, "send-leave-").is_empty());
    // Chosen again, it is what goes.
    let again = keyed(&rt, "send-again-")[0].key.clone().unwrap();
    tap(&mut rt, &again);
    let (space, job) = rt.state.change_send_begin().expect("a job");
    assert_eq!((space.as_str(), job.plan.items.len()), ("sp1", 6));
    assert!(job.plan.items.iter().any(|i| i.note.id == item.note.id));
}

// ---- what a send does -------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_review_that_went_marks_the_notes_so_they_are_not_sent_again_and_is_told_with_a_button_to_open_the_request() {
    let mut s = previewed("send-done", 9010);
    let (space, job) = s.change_send_begin().expect("a job");
    let posted = recording(&job, &|_| {}).expect("recorded");
    let before: Vec<(String, String)> = s.changes["sp1"].writing.notes.file().notes.iter().map(|n| (n.id.clone(), n.updated_at.clone())).collect();
    s.change_send_done(&space, Ok(posted), 1.0);
    assert!(s.changes.review.send.is_none() && s.overlays.is_empty(), "the dialog is gone");
    let shown = toasts(&mut s);
    assert_eq!(shown[0].title, "Review sent to !9010", "the number is the request's own");
    assert_eq!(shown[0].body, "5 comments as weskor");
    assert_eq!(shown[0].open.as_deref(), Some("https://gitlab.com/acme/rundr/-/merge_requests/565"), "the button opens the request, on its own host");
    // The five are stamped in the notes the view holds and in notes.json (written at once), and nothing else about them changed.
    let on_disk = notes_on_disk(&s);
    let sent: Vec<&Note> = on_disk.iter().filter(|n| n.posted.as_ref().is_some_and(|p| p.head_sha == rundr_change::fixture::HEAD)).collect();
    assert_eq!(sent.len(), 5 + 2, "the five that went and the two that were sent before");
    assert_eq!(sent.iter().filter(|n| n.posted.as_ref().is_some_and(|p| p.request_number == 9010 && p.url.is_some())).count(), 5, "stamped with the request's number and address");
    let after: Vec<(String, String)> = s.changes["sp1"].writing.notes.file().notes.iter().map(|n| (n.id.clone(), n.updated_at.clone())).collect();
    assert_eq!(before, after, "no note's own time moved: a later edit still shows");
    // A second plan has nothing left to send but the notes written since; the edited one is listed, not sent.
    let again = s.send_plan("sp1", &[], false).unwrap();
    assert_eq!((again.items.len(), again.already_sent), (0, 6));
    assert!(again.unsent.iter().any(|u| u.why == Why::Edited));
    assert_eq!(s.send_ready("sp1").map(|r| matches!(r, Ready::No(_))), Some(true), "so there is nothing to offer");
}

#[test]
fn editing_a_sent_note_marks_it_edited_since_and_it_goes_again_only_by_send_again_while_a_new_note_goes_by_itself() {
    let mut s = previewed("send-edit", 9011);
    let (space, job) = s.change_send_begin().unwrap();
    let posted = recording(&job, &|_| {}).unwrap();
    s.change_send_done(&space, Ok(posted), 1.0);
    std::thread::sleep(Duration::from_millis(15));
    let (index, notes) = {
        let v = &s.changes["sp1"];
        (v.subject.index.clone().unwrap(), v.writing.notes.clone())
    };
    let (file, hunk) = (&index.files[0], &index.files[0].hunks[0]);
    let first = notes.find(hunk, Scope::Lines { start: 4, end: 4 }).expect("the first note");
    notes.commit(file, hunk, Scope::Lines { start: 4, end: 4 }, Some(first), "Is `section` trimmed anywhere else? (Edited.)", 2.0);
    assert!(notes.get(first).unwrap().edited_since_posted() && notes.get(first).unwrap().posted.is_some(), "nothing is cleared on the forge's side or here: it is marked");
    notes.commit(file, hunk, Scope::Lines { start: 6, end: 6 }, None, "A new note.", 2.0);
    let plan = s.send_plan("sp1", &[], false).unwrap();
    assert_eq!(plan.items.iter().map(|i| i.body.as_str()).collect::<Vec<_>>(), ["A new note."]);
    let edited = plan.unsent.iter().find(|u| u.why == Why::Edited && u.note.id == "nfixture1").expect("listed");
    assert!(edited.reason.contains("Include it"));
    let chosen = s.send_plan("sp1", &["nfixture1".to_owned()], false).unwrap();
    assert!(chosen.items.iter().any(|i| i.body == "Is `section` trimmed anywhere else? (Edited.)"), "Send again posts the new text as a new comment");
}

#[test]
fn a_failure_is_a_dialog_that_says_exactly_what_happened_and_marks_nothing() {
    let cases = [
        (
            PostError::Create { n: 3, of: 5, cause: ForgeError::Failed("422 nope".into()), cleanup: Cleanup { removed: 2, stuck: vec![], unknown: 0 } },
            "Nothing was sent",
            "2 drafts made so far were removed again",
            false,
        ),
        (
            PostError::Create { n: 3, of: 5, cause: ForgeError::Failed("500 nope".into()), cleanup: Cleanup { removed: 1, stuck: vec![(102, ForgeError::Failed("403".into()))], unknown: 0 } },
            "1 draft left on GitLab",
            "draft 102",
            true,
        ),
        (PostError::Publish { cause: ForgeError::Failed("500 nope".into()), left: 5 }, "5 drafts left on GitLab, not published", "Nothing was retried", true),
        (PostError::Refused(rundr_explain::forge::post::Refusal::HeadMoved { expected: "a".into(), actual: None }), "The request has new commits", "The request has new commits; refresh first.", false),
    ];
    for (n, (error, title, said, opens)) in cases.into_iter().enumerate() {
        let mut s = previewed(&format!("send-failed-{n}"), 9013);
        let (space, _job) = s.change_send_begin().unwrap();
        let explain = error.explain();
        s.change_send_done(&space, Err(error), 1.0);
        assert!(matches!(sending(&s).phase, Phase::Failed(_)), "{title}: the dialog stays");
        let mut rt = window(s);
        assert!(texts(&rt).iter().any(|t| t == title), "{title}: {:?}", texts(&rt));
        assert_eq!(said_in(&rt, "dialog-body", "send-failure"), std::slice::from_ref(&explain));
        assert!(explain.contains(said), "{explain}");
        assert_eq!(element(&rt, "send-open").is_some(), opens, "{title}: the button to the request is there where drafts are left");
        assert_eq!(focused(&rt).as_deref(), Some("send-cancel"), "{title}: it opens on Close");
        assert!(notes_on_disk(&rt.state).iter().filter(|n| n.posted.as_ref().is_some_and(|p| p.request_number == 565)).count() <= 2, "nothing was marked as sent");
        tap(&mut rt, "send-cancel");
        assert!(rt.state.changes.review.send.is_none() && rt.state.overlays.is_empty(), "Close closes");
    }
}

#[test]
fn while_it_goes_on_the_dialog_says_how_far_it_is_cannot_be_dismissed_and_cancels_only_until_the_publish() {
    let mut s = previewed("send-progress", 9014);
    let (_, job) = s.change_send_begin().unwrap();
    s.change_send_progress(Progress::Creating { n: 3, of: 5 });
    let mut rt = window(s);
    assert!(texts(&rt).iter().any(|t| t == "Creating comment 3 of 5\u{2026}") && element(&rt, "send-progress").is_some());
    assert!(element(&rt, "send-cancel").is_some() && texts(&rt).iter().any(|t| t == "Sending 5 notes as comments to !9014"));
    // Escape and the close button do nothing now; Cancel asks the worker to stop, and the dialog says so.
    rt.state.change_send_dismiss();
    assert!(rt.state.changes.review.send.is_some() && !rt.state.overlays.is_empty());
    assert!(!job.cancel.load(std::sync::atomic::Ordering::SeqCst));
    rt.state.change_send_cancel();
    assert!(job.cancel.load(std::sync::atomic::Ordering::SeqCst) && rt.state.changes.review.send.is_some(), "the worker is asked; it ends the dialog when it has removed what it made");
    rt.invalidate();
    frames(&mut rt, 8);
    assert!(texts(&rt).iter().any(|t| t == "Stopping, and taking away what was made\u{2026}"));
    assert!(element(&rt, "send-cancel").is_none(), "asked once");
    // The publish: from there it cannot be cancelled.
    let mut s = previewed("send-publishing", 9015);
    let (_, job) = s.change_send_begin().unwrap();
    s.change_send_progress(Progress::Publishing);
    s.change_send_cancel();
    assert!(!job.cancel.load(std::sync::atomic::Ordering::SeqCst), "not after the publish has begun");
    let rt = window(s);
    assert!(texts(&rt).iter().any(|t| t == "Publishing the review\u{2026}"));
    assert!(element(&rt, "send-cancel").is_none(), "no Cancel once the publish has begun");
    assert!(texts(&rt).iter().any(|t| t.contains("cannot be cancelled")));
}

#[test]
fn turning_the_setting_off_while_the_preview_is_open_means_its_button_sends_nothing() {
    let mut s = previewed("send-off-late", 9016);
    s.settings.allow_posting = false;
    assert!(s.change_send_begin().is_none());
    assert!(s.changes.review.send.is_none() && s.overlays.is_empty());
    let shown = toasts(&mut s);
    assert_eq!(shown[0].title, "Nothing was sent");
    assert!(calls_of(9016).is_empty());
}

#[test]
fn notes_marked_as_sent_are_written_at_once_and_survive_a_restart() {
    let tmp = rundr_testkit::tmp::Tmp::new("send-mark");
    let mut note = Note {
        id: "n1".into(),
        hunk_id: "h".into(),
        path: "a".into(),
        scope: rundr_explain::model::NoteScope::Line,
        line_idx: Some(0),
        line_end: None,
        old_no: None,
        new_no: Some(1),
        quote: None,
        body: "b".into(),
        created_at: "2026-11-19T10:00:00.000Z".into(),
        updated_at: "2026-11-19T10:00:00.000Z".into(),
        posted: None,
        told: None,
    };
    let file = rundr_explain::model::NotesFile { notes: vec![note.clone()], ..Default::default() };
    let notes = rundr_change::notes::Notes::open(file, Some(tmp.to_path_buf()));
    let mark = PostMark { at: "2026-11-19T11:00:00.000Z".into(), url: Some("https://gitlab.com/a/b/-/merge_requests/1".into()), request_number: 1, head_sha: "c".repeat(40) };
    assert_eq!(notes.mark_posted(&["n1".to_owned(), "nope".to_owned()], &mark, 0.0), 1);
    assert!(!notes.unsaved(), "written already");
    note.posted = Some(mark);
    assert_eq!(store::load_notes(&tmp).unwrap().notes, vec![note], "the note, its time and its mark");
}

// ---- no key, no sequence and no palette command sends ----------------------------------------------------------------------------------------

#[test]
fn no_bound_key_no_sequence_and_no_palette_command_sends_and_the_one_command_that_leads_there_only_opens_the_preview() {
    use rundr_settings::keys::Section;
    let mut s = sendable("send-keys", 9020);
    let bound: Vec<String> = crate::keys::defaults().listing().into_iter().filter(|(sec, ..)| *sec == Section::Change).map(|(_, label, _)| label).collect();
    let mut tx = Tx::default();
    let mut presses: Vec<Vec<KeyEvent>> = bound.iter().map(|l| vec![event_of(l)]).collect();
    presses.extend(rundr_settings::seq::BINDINGS.iter().map(|(keys, _)| keys.iter().map(|k| event_of(if *k == "space" { "Space" } else { k })).collect()));
    let mut now = 0.0;
    let mut used = 0usize;
    for mode in [Mode::Review, Mode::Walkthrough, Mode::Overview] {
        for keys in &presses {
            // The view is open and in front, in `mode`, with nothing over it, sending allowed and ready.
            open_in_front(&mut s);
            let v: &mut ChangeView = s.changes.get_mut("sp1").unwrap();
            v.mode = mode;
            v.reset_layers();
            v.nav.search.open = false;
            s.overlays.clear();
            s.changes.review.send = None;
            for ev in keys {
                now += 0.01;
                s.poll_change_at(now, &mut tx);
                used += usize::from(s.change_key(ev, &mut tx));
            }
            now += 1.0;
            s.poll_change_at(now, &mut tx);
            assert!(s.changes.review.send.is_none(), "{keys:?} in {mode:?} opened a send");
            assert!(!s.overlays.iter().any(|o| matches!(o, Overlay::SendReview)), "{keys:?} in {mode:?} opened the preview");
            assert!(calls_of(9020).is_empty(), "{keys:?} in {mode:?} sent");
        }
    }
    assert!(used > 60, "{used} presses were used by the view");
    // The palette: the one entry that is about sending a review opens the preview; no other entry sends one. The other is "Send notes to the agent…", which
    // opens its own preview and types into an agent's terminal (never a forge call: see tellnotes_tests).
    let entries = crate::commands::palette_entries();
    // `sends.*` are the commands that show what came of a send (the changes since a note, the agent's terminal, the queue's list): they type nothing and send nothing; the queue's own Send now is a press in its dialog.
    let sending: Vec<&(String, String)> = entries.iter().filter(|(_, action)| !action.starts_with("sends.")).filter(|(title, action)| title.to_lowercase().contains("send") || action.contains("send")).collect();
    assert_eq!(sending.len(), 3, "{sending:?}");
    assert_eq!((sending[0].0.as_str(), sending[0].1.as_str()), ("Send review\u{2026}", "change.send"));
    assert_eq!((sending[1].0.as_str(), sending[1].1.as_str()), ("Send notes to the agent\u{2026}", "change.tell_notes"));
    // The third sends what an automation holds for the agent in front (an agent's terminal, never a forge): `automations.held_send`.
    assert_eq!((sending[2].0.as_str(), sending[2].1.as_str()), ("Automations: send the held message", "automations.held_send"));
    let mut commands: Vec<&str> = crate::commands::all().map(|c| c.name).filter(|n| !n.starts_with("sends.") && (n.contains("send") || n.contains("post") || n.contains("publish"))).collect();
    commands.sort_unstable();
    assert_eq!(commands, ["automations.held_send", "change.send"]);
    open_in_front(&mut s);
    s.changes.get_mut("sp1").unwrap().mode = Mode::Review;
    s.overlays.clear();
    s.changes.review.send = None;
    s.run("change.send", serde_json::Value::Null, &mut tx);
    assert!(matches!(sending_phase(&s), Some(Phase::Preview)), "the command opened the preview");
    assert!(s.overlays.iter().any(|o| matches!(o, Overlay::SendReview)));
    assert!(calls_of(9020).is_empty(), "and sent nothing");
    // With the setting off the command opens nothing at all.
    s.changes.review.send = None;
    s.overlays.clear();
    s.settings.allow_posting = false;
    s.run("change.send", json!({}), &mut tx);
    assert!(s.changes.review.send.is_none() && s.overlays.is_empty());
}

fn sending_phase(s: &Rundr) -> Option<&Phase> {
    s.changes.review.send.as_ref().map(|s| &s.phase)
}

/// The Change view of `sp1` is open and in front (a key such as `q` closes it, and the next press must find it again).
fn open_in_front(s: &mut Rundr) {
    s.side_put("sp1", rundr_feature_side::State::Open { tabs: rundr_feature_side::Tabs::one(rundr_ui::window::Panel::Changes), focus: rundr_feature_side::Focus::Panel });
}

/// A send of the person's own that was not sent (`scenes/send.rs`): nothing was sent, the dialog says what rundr sees, its Cancel has the keyboard (so
/// Enter sends nothing), and "Type anyway" is offered only where rundr cannot tell what the terminal is, never where the agent asks something.
#[test]
fn a_send_that_was_not_typed_has_cancel_on_the_keyboard_and_offers_type_anyway_only_where_rundr_cannot_tell() {
    // (scene, what the dialog says first, whether "Send anyway" is offered)
    let scenes = [
        ("send-refused-blocked", "is asking for permission", false),
        ("send-refused-unknown", "can\u{2019}t tell whether", true),
        ("send-refused-shell", "doesn\u{2019}t know this terminal as an agent", true),
    ];
    for (name, title, anyway) in scenes {
        let mut rt = window(scene(&format!("refused-{name}"), name));
        let says = |rt: &Runtime<Rundr>, words: &str| rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.contains(words)));
        assert!(element(&rt, "send-refused-body").is_some(), "{name}: the dialog");
        assert_eq!(element(&rt, "send-refused-detail").is_some(), !anyway, "{name}: where sending anyway is the choice the body is one sentence, not a second paragraph");
        assert_eq!(element(&rt, "send-refused-why").is_some(), anyway, "{name}: \"Why?\" is in the foot of the question");
        assert!(says(&rt, title), "{name}: the title says {title:?}");
        assert!(says(&rt, "Why is the section trimmed here"), "{name}: the text that was not typed is shown");
        assert!(element(&rt, "send-refused-copy").is_some() && element(&rt, "send-refused-cancel").is_some(), "{name}: copy and cancel");
        assert_eq!(element(&rt, "send-refused-anyway").is_some(), anyway, "{name}: Type anyway only where rundr cannot tell");
        assert_eq!(focused(&rt).as_deref(), Some("send-refused-cancel"), "{name}: Cancel has the keyboard, so Enter types nothing");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(element(&rt, "send-refused-body").is_some(), "{name}: Enter on Cancel is no press: the dialog is still asking");
        assert!(!toasts(&mut rt.state).iter().any(|t| t.title.contains("Typed")), "{name}: nothing was sent");
    }
}
