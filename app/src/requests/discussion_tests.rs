//! When the request's threads are read (`requests::discussion`): not before Review or the Overview was shown, then once for what the watcher found, again
//! when its head or its comments moved, never past the watcher's caps, with its back-off and its stops, and only on a refresh with the setting off.
//! Where threads sit is asked again, not read again, when the view's range changed.

use super::discussion::{Done, Seams};
use rundr_change::discuss::Talk;
use super::tests::{answer, at, info, known_of, look, open, watched_of, wants};
use super::*;
use rundr_explain::discussion::Placement;
use rundr_explain::forge::watch::{Fingerprint, Step};
use rundr_explain::forge::{Checks, Discussions, Review};
use std::collections::HashMap;

fn threads() -> Discussions {
    Discussions { number: 565, forge: Forge::Gitlab, threads: Vec::new(), truncated: false }
}

fn done(placed_for: Option<(&str, &str)>) -> Result<Done, ForgeError> {
    Ok(Done { discussions: Some(threads()), placements: Vec::new(), placed_for: placed_for.map(|(a, b)| (a.to_owned(), b.to_owned())) })
}

fn ranges(range: Option<(&str, &str)>) -> HashMap<String, (String, String)> {
    range.map(|(a, b)| ("sp1".to_owned(), (a.to_owned(), b.to_owned()))).into_iter().collect()
}

/// A watcher that has found request 565 for each of `spaces` (head `a1`) and has been told Review of each is shown.
fn watching(spaces: &[&str]) -> (Watcher, Instant) {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let wanted = wants(spaces);
    // The looks start two at a time: each is answered at once, so the next two start.
    loop {
        let planned = w.plan(&wanted, t0);
        if planned.is_empty() {
            break;
        }
        for (id, l) in &planned {
            let mut found = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
            found.head_sha = Some("a1".into());
            answer(&mut w, id, l, Ok(Some(found)), t0, 0);
            w.want_talk(id, false);
        }
    }
    (w, t0)
}

fn started(w: &mut Watcher, now: Instant, watching: bool, range: Option<(&str, &str)>) -> Vec<(String, Option<u64>, bool)> {
    w.plan_talks(&wants(&["sp1"]), &ranges(range), now, watching).into_iter().map(|(id, _, number, reuse)| (id, number, reuse.is_some())).collect()
}

/// The watcher's poll of `sp1` (due `secs` after `t0`) finds request 565 at `head`, with the fingerprint's comments `remarks`.
fn poll(w: &mut Watcher, t0: Instant, secs: u64, head: &str, remarks: &str) {
    let planned = w.plan(&wants(&["sp1"]), at(t0, secs));
    assert_eq!(planned.len(), 1, "the poll is due");
    let mut found = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
    found.head_sha = Some(head.into());
    let step = Step::Read { known: known_of(&found), fingerprint: Some(Fingerprint { status: head.into(), remarks: remarks.into() }), read: Box::new(watched_of(&found)) };
    w.finish("sp1", &planned[0].1, Ok(Reply { viewer: None, step }), at(t0, secs));
}

#[test]
fn nothing_is_read_until_review_or_the_overview_was_shown_and_then_once_for_the_request_the_watcher_found() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    let first = w.plan(&wants(&["sp1"]), t0);
    answer(&mut w, "sp1", &first[0].1, open(565), t0, 0);
    assert!(started(&mut w, at(t0, 1), true, None).is_empty(), "no view asked: nothing is asked of the forge");
    w.want_talk("sp1", false);
    assert_eq!(started(&mut w, at(t0, 2), true, None), [("sp1".to_owned(), Some(565), false)], "read, not just placed");
    assert_eq!(w.talks["sp1"].fetch, Fetch::Loading);
    assert!(started(&mut w, at(t0, 3), true, None).is_empty(), "not again while it runs");
    w.finish_talk("sp1", &look("fix", "a1"), done(None), at(t0, 4));
    let t = &w.talks["sp1"];
    assert_eq!((t.fetch.clone(), t.discussions.is_some(), t.stamp), (Fetch::Ready, true, 1));
    assert!(started(&mut w, at(t0, 5), true, None).is_empty(), "read once for what the watcher found: not on every poll");
}

#[test]
fn a_new_head_or_a_new_comment_is_read_again_and_a_poll_that_finds_the_same_is_not() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, t0, true, None).len(), 1);
    w.finish_talk("sp1", &look("fix", "a1"), done(None), at(t0, 1));
    // The first poll counted no comments; the next one does: that is a different request than the one read.
    poll(&mut w, t0, 100, "a1", "2 1 0");
    assert_eq!(started(&mut w, at(t0, 101), true, None).len(), 1, "the comments are counted now");
    w.finish_talk("sp1", &look("fix", "a1"), done(None), at(t0, 102));
    poll(&mut w, t0, 200, "a1", "2 1 0");
    assert!(started(&mut w, at(t0, 201), true, None).is_empty(), "the same head and the same comments");
    poll(&mut w, t0, 300, "a1", "3 1 0");
    assert_eq!(started(&mut w, at(t0, 301), true, None).len(), 1, "a new comment");
    w.finish_talk("sp1", &look("fix", "a1"), done(None), at(t0, 302));
    poll(&mut w, t0, 400, "b2", "3 1 0");
    assert_eq!(started(&mut w, at(t0, 401), true, None).len(), 1, "a new head: lines may have moved under the threads");
}

#[test]
fn with_watching_off_only_a_refresh_reads_and_it_looks_the_branchs_request_up_itself() {
    let (mut w, t0) = (Watcher::default(), Instant::now());
    w.want_talk("sp1", false);
    assert!(started(&mut w, t0, false, None).is_empty(), "no request found, no setting: nothing");
    w.want_talk("sp1", true);
    assert_eq!(started(&mut w, at(t0, 1), false, None), [("sp1".to_owned(), None, false)], "a refresh asks, and the watcher has no number for it");
    w.finish_talk("sp1", &look("fix", "a1"), Ok(Done { discussions: None, placements: Vec::new(), placed_for: None }), at(t0, 2));
    assert_eq!(w.talks["sp1"].fetch, Fetch::Empty, "the branch has no request");
    assert!(started(&mut w, at(t0, 3), false, None).is_empty(), "and it is not asked again by itself");
}

#[test]
fn reads_share_the_in_flight_cap_with_the_looks_and_back_off_like_them() {
    let (mut w, t0) = watching(&["a", "b", "c"]);
    let ids = wants(&["a", "b", "c"]);
    let first = w.plan_talks(&ids, &HashMap::new(), at(t0, 1), true);
    assert_eq!(first.len(), 2, "never more than two run at once");
    let (failed, l) = (first[0].0.clone(), first[0].1.clone());
    w.finish_talk(&failed, &l, Err(ForgeError::Failed("boom".into())), at(t0, 2));
    assert_eq!(w.talks[&failed].fetch, Fetch::Failed(ForgeError::Failed("boom".into())));
    let next = w.plan_talks(&ids, &HashMap::new(), at(t0, 3), true);
    assert_eq!(next.len(), 1, "the slot the failure freed goes to the one that waited");
    assert!(next[0].0 != failed && next[0].0 != first[1].0, "the failed one waits its back-off, the other is running");
    w.finish_talk(&next[0].0, &next[0].1, done(None), at(t0, 4));
    w.finish_talk(&first[1].0, &first[1].1, done(None), at(t0, 4));
    assert!(w.plan_talks(&ids, &HashMap::new(), at(t0, 100), true).is_empty(), "inside the back-off (twice the 90 s of a request that is open): nothing");
    let later = w.plan_talks(&ids, &HashMap::new(), at(t0, 2 + 181), true);
    assert_eq!(later.iter().map(|(id, ..)| id.as_str()).collect::<Vec<_>>(), [failed.as_str()], "after it, the one that failed is asked again");
}

#[test]
fn a_forge_that_is_not_installed_is_not_asked_before_a_refresh_and_a_refresh_asks_anyway() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, t0, true, None).len(), 1);
    w.finish_talk("sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
    assert!(w.stopped_for(Forge::Gitlab, None), "the forge is given up on");
    // The branch got a new commit: the request moved, and there is no CLI to ask.
    w.found.get_mut("sp1").unwrap().head_sha = Some("b2".into());
    assert!(started(&mut w, at(t0, 1000), true, None).is_empty(), "the head moved, and the forge has no CLI: not asked");
    w.want_talk("sp1", true);
    assert_eq!(started(&mut w, at(t0, 1001), true, None).len(), 1, "a refresh asks all the same");
}

#[test]
fn a_range_the_threads_were_not_placed_for_is_placed_again_without_reading_them_again() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, t0, true, Some(("b1", "h1"))).len(), 1);
    w.finish_talk("sp1", &look("fix", "a1"), done(Some(("b1", "h1"))), at(t0, 1));
    assert!(started(&mut w, at(t0, 2), true, Some(("b1", "h1"))).is_empty(), "placed for the range the view has");
    assert_eq!(started(&mut w, at(t0, 3), true, Some(("b1", "h2"))), [("sp1".to_owned(), Some(565), true)], "the view's range moved: only the placing, from what was read");
    w.finish_talk("sp1", &look("fix", "a1"), done(Some(("b1", "h2"))), at(t0, 4));
    // A view that has not loaded has no range to place against: nothing to do until it has.
    assert!(started(&mut w, at(t0, 5), true, None).is_empty());
    assert_eq!(w.talks["sp1"].stamp, 2, "each answer is a new version for the views");
}

#[test]
fn an_answer_for_a_branch_the_space_has_left_is_dropped_and_what_was_read_goes_with_the_branch() {
    let (mut w, t0) = watching(&["sp1"]);
    assert_eq!(started(&mut w, t0, true, None).len(), 1);
    // The space moved to another branch while the read ran.
    w.plan(&[("sp1".to_owned(), look("other", "c3"))], at(t0, 1000));
    w.finish_talk("sp1", &look("fix", "a1"), done(None), at(t0, 1001));
    let t: &Talk = &w.talks["sp1"];
    assert!(t.discussions.is_none() && t.fetch == Fetch::Idle, "nothing of the old branch's request is kept");
}

#[test]
fn a_read_with_no_diff_to_place_against_places_nothing_and_a_placing_asks_the_forge_for_nothing() {
    let read = super::discussion::work(Seams { lookup: |_, _| Ok(Some(threads())), placer: |_, _, _| vec![Placement::General] }, Path::new("/work"), Some(7), None, None).unwrap();
    assert_eq!((read.discussions.is_some(), read.placed_for), (true, None), "no diff to place against: not placed");
    let again = super::discussion::work(Seams { lookup: |_, _| panic!("a placing reads nothing"), placer: |_, _, _| Vec::new() }, Path::new("/work"), Some(7), Some(threads()), None).unwrap();
    assert!(again.discussions.is_some());
}
