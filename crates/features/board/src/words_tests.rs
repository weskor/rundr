//! When the page is drawn again: at the instant a word of the page reads differently, and not otherwise.

use super::*;
use crate::fixtures::{self, MIN, task};
use rundr_board::TaskState;

#[test]
fn the_lease_words_at_the_edges_of_a_minute() {
    let table = [(120_000, "2 min left"), (61_000, "2 min left"), (60_000, "1 min left"), (59_999, "under 1 min left"), (1, "under 1 min left"), (0, "expired"), (-5, "expired"), (59 * MIN, "59 min left"), (60 * MIN, "1 h left"), (119 * MIN + 1, "2 h left")];
    for (left, said) in table {
        assert_eq!(lease(1_000_000 + left, 1_000_000), said, "{left} ms left");
    }
}

#[test]
fn what_is_not_committed_is_said_as_files() {
    let table = [((0, false), None), ((1, false), Some("1 file uncommitted")), ((14, false), Some("14 files uncommitted")), ((2_000, true), Some("2000+ uncommitted"))];
    for ((files, more), said) in table {
        assert_eq!(uncommitted(files, more).as_deref(), said, "{files} {more}");
    }
}

/// The instant the next-change says is exactly where the words differ: walking the clock a second at a time, a word changes if and only if the clock passes the instant said before it.
#[test]
fn the_page_is_drawn_again_exactly_where_a_lease_word_changes() {
    let mut claimed = fixtures::claimed("1", "t", fixtures::agent("claude", "t1"), 0, 0);
    let until = claimed.until.expect("a lease");
    // The last post is two and a half days old: its age stays "2 d ago" all along, so only the lease moves the page.
    claimed.last_post_at = until - 60 * fixtures::HOUR;
    for (from, to) in [(-70_000, 130_000), (59 * MIN - 5_000, 61 * MIN + 5_000)] {
        let mut due: Option<Ms> = None;
        let mut before: Option<String> = None;
        for left in (from..to).rev().step_by(1_000) {
            let now = until - left;
            let said = lease(until, now);
            if let (Some(due), Some(was)) = (due, &before) {
                assert_eq!(now >= due, *was != said, "at {left} ms left: {was:?} then {said:?}, due at {due}");
            }
            due = Some(now.saturating_add(next_change(std::slice::from_ref(&claimed), now, true, None, None)));
            before = Some(said);
        }
    }
}

#[test]
fn a_watchless_page_ignores_the_leases() {
    let mut claimed = fixtures::claimed("1", "t", fixtures::agent("claude", "t1"), 10 * MIN, 0);
    let until = claimed.until.expect("a lease");
    claimed.last_post_at = until - 60 * fixtures::HOUR;
    let tasks = [claimed];
    let now = until - 10 * MIN;
    assert!(next_change(&tasks, now, false, None, None) > 60 * MIN, "while nothing watches the lease no lease word moves");
    assert!(next_change(&tasks, now, true, None, None) <= MIN);
}

#[test]
fn ages_move_while_nothing_is_claimed() {
    let ready = task("1", "t", TaskState::Ready, 5 * MIN, 0);
    let tasks = [ready];
    let at = tasks[0].last_post_at;
    assert_eq!(next_change(&tasks, at, true, None, None), MIN, "'just now' becomes '1 min ago' at the minute");
    assert_eq!(next_change(&tasks, at + 59_999, true, None, None), 1);
    assert_eq!(next_change(&tasks, at + 59 * MIN, true, None, None), MIN, "'59 min ago' becomes '1 h ago'");
}

#[test]
fn the_selected_tasks_own_ages_and_the_snapshots_move_the_page() {
    let t = task("1", "t", TaskState::Ready, 10 * MIN, 5 * MIN);
    let tasks = [TaskRow { last_post_at: fixtures::NOW - 3 * fixtures::HOUR, ..t.clone() }];
    let now = fixtures::NOW;
    assert!(next_change(&tasks, now, true, None, None) > 30 * MIN, "a post 3 h ago stays '3 h ago' for most of an hour");
    assert!(next_change(&tasks, now, true, Some(&t), None) <= MIN, "the selected task's changed 5 min ago turns 6 min");
    assert!(next_change(&tasks, now, true, None, Some(now - 30_000)) <= 30_000, "the snapshot's own age");
}
