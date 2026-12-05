//! When a question of a script is shown in a window: never over the keyboard by itself, only where the person started the run a moment ago and nothing else is open; an answered one is not shown again
//! while the engine still lists it; a hidden one is told of again.

use super::ask::{Arrived, WAITED_FOR, open_waiting, sync_with};
use super::Page;
use rundr_automations::asking::{Prompt, Waiting};
use serde_json::json;

fn question(id: &str, automation: &str) -> Waiting {
    Waiting { id: id.into(), workspace: "w1".into(), automation: automation.into(), name: "Summarise".into(), since: 0, deadline: 600_000, prompt: Prompt::from_args("input", &json!({ "title": "Which range?" })).expect("a question") }
}

const NONE: (bool, bool) = (false, false);

#[test]
fn a_question_opens_by_itself_only_where_the_person_started_the_run_just_now_and_nothing_is_open() {
    let w = [question("q1", "a1")];
    // Another window (it started nothing), the same window long after, a run of another automation, or an overlay open: only a notice.
    for (what, started, now, overlays) in [("no run here", None, 1_000, NONE), ("long after", Some(("a1", 0)), WAITED_FOR + 1, NONE), ("another automation", Some(("a2", 0)), 1_000, NONE), ("a dialog is open", Some(("a1", 0)), 1_000, (true, false))] {
        let mut page = Page { started: started.map(|(id, at)| (id.to_owned(), at)), ..Page::default() };
        assert!(matches!(sync_with(&mut page, &w, now, overlays), Some(Arrived::Notice(_))), "{what}");
        assert!(page.ask.is_none(), "{what}: nothing is shown, so nothing takes the keyboard");
        assert_eq!(sync_with(&mut page, &w, now, overlays), None, "{what}: told of once");
    }
    let mut page = Page { started: Some(("a1".into(), 0)), ..Page::default() };
    assert_eq!(sync_with(&mut page, &w, 1_000, NONE), Some(Arrived::Open));
    assert_eq!(page.ask.as_ref().map(|a| a.waiting.id.as_str()), Some("q1"));
}

#[test]
fn a_question_answered_here_is_not_shown_again_while_the_engine_still_lists_it() {
    let w = [question("q1", "a1")];
    let mut page = Page { started: Some(("a1".into(), 0)), ..Page::default() };
    assert_eq!(sync_with(&mut page, &w, 1_000, NONE), Some(Arrived::Open));
    // The window answers (what `send` does) and live.json has not caught up.
    page.ask = None;
    page.answered.insert("q1".into());
    page.started = Some(("a1".into(), 0));
    assert_eq!(sync_with(&mut page, &w, 1_500, NONE), None, "not opened again on the same question");
    assert!(!open_waiting(&mut page, &w), "nor by the Answer button");
    // It leaves the list: forgotten, so a question of the same id (never) or a later one is judged afresh.
    assert_eq!(sync_with(&mut page, &[], 2_000, NONE), None);
    assert!(page.answered.is_empty() && page.noticed.is_empty());
}

#[test]
fn a_hidden_question_stays_and_is_told_of_again_and_one_that_is_gone_is_dropped() {
    let w = [question("q1", "a1")];
    let mut page = Page::default();
    assert!(matches!(sync_with(&mut page, &w, 0, NONE), Some(Arrived::Notice(_))));
    assert!(open_waiting(&mut page, &w), "Answer shows it");
    assert_eq!(sync_with(&mut page, &w, 100, (true, true)), None, "shown, and the palette is up");
    // Escape (`hide`): shown no more, told of again.
    page.ask = None;
    page.noticed.remove("q1");
    assert!(matches!(sync_with(&mut page, &w, 200, NONE), Some(Arrived::Notice(_))));
    assert!(open_waiting(&mut page, &w));
    // Another window answered it.
    assert_eq!(sync_with(&mut page, &[], 300, (true, true)), Some(Arrived::Gone));
    assert!(page.ask.is_none());
}
