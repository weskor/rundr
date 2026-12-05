//! When the page is drawn again: at the instant a word of the page reads differently, and not otherwise.

use super::*;
use crate::fixtures::{self, MIN, task};
use rundr_board::TaskState;

#[test]
fn the_lease_words_at_the_edges_of_a_minute() {
    let table = [(120_000, "2 m left"), (61_000, "2 m left"), (60_000, "1 m left"), (59_999, "under a minute"), (1, "under a minute"), (0, "lease ran out"), (-5, "lease ran out"), (59 * MIN, "59 m left"), (60 * MIN, "1 h left")];
    for (left, said) in table {
        assert_eq!(lease(1_000_000 + left, 1_000_000), said, "{left} ms left");
    }
    assert!(!lease_late(1_060_000, 1_000_000) && lease_late(1_059_999, 1_000_000) && lease_late(1_000_000, 1_000_000));
}

#[test]
fn what_is_not_committed_is_said_as_files() {
    let table = [((0, false), None), ((1, false), Some("1 file uncommitted")), ((14, false), Some("14 files uncommitted")), ((2_000, true), Some("2000+ uncommitted"))];
    for ((files, more), said) in table {
        assert_eq!(uncommitted(files, more).as_deref(), said, "{files} {more}");
    }
}

#[test]
fn the_stamp_changes_exactly_where_the_lease_words_do() {
    let mut claimed = fixtures::claimed("1", "t", fixtures::agent("claude", "t1"), 0, 0);
    let until = claimed.until.expect("a lease");
    // The last post is two and a half days old: its age stays "2 d ago" all along, so only the lease moves the stamp.
    claimed.last_post_at = until - 60 * fixtures::HOUR;
    // Walk the clock by seconds across the edges: no minute of "1 m left", the warning and the end.
    for (from, to) in [(-70_000, 130_000), (59 * MIN - 5_000, 61 * MIN + 5_000)] {
        let mut before: Option<(u64, String)> = None;
        for left in (from..to).step_by(1_000) {
            let now = until - left;
            let stamp = clock_stamp(std::slice::from_ref(&claimed), now, true, None);
            let said = lease(until, now);
            if let Some((was_stamp, was_said)) = &before {
                assert_eq!(*was_stamp == stamp, *was_said == said, "at {left} ms left: {was_said:?} then {said:?}");
            }
            before = Some((stamp, said));
        }
    }
}

#[test]
fn a_watchless_stamp_ignores_the_leases() {
    let mut claimed = fixtures::claimed("1", "t", fixtures::agent("claude", "t1"), 10 * MIN, 0);
    let until = claimed.until.expect("a lease");
    claimed.last_post_at = until - 60 * fixtures::HOUR;
    let tasks = [claimed];
    assert_eq!(clock_stamp(&tasks, until - 10 * MIN, false, None), clock_stamp(&tasks, until - 3 * MIN, false, None), "while nothing watches the lease no lease word moves");
    assert_ne!(clock_stamp(&tasks, until - 10 * MIN, true, None), clock_stamp(&tasks, until - 3 * MIN, true, None));
}

#[test]
fn ages_move_while_nothing_is_claimed() {
    let ready = task("1", "t", TaskState::Ready, 5 * MIN, 0);
    let tasks = [ready];
    let at = tasks[0].last_post_at;
    let stamp = |ms: Ms| clock_stamp(&tasks, at + ms, true, None);
    assert_eq!(stamp(0), stamp(59_999));
    assert_ne!(stamp(59_999), stamp(60_000), "'just now' becomes '1 m ago'");
    assert_eq!(stamp(60_000), stamp(119_999));
    assert_ne!(stamp(119_999), stamp(120_000));
    assert_ne!(stamp(59 * MIN), stamp(60 * MIN), "'59 m ago' becomes '1 h ago'");
}

#[test]
fn the_selected_tasks_own_ages_move_the_stamp() {
    let t = task("1", "t", TaskState::Ready, 10 * MIN, 5 * MIN);
    let tasks = [TaskRow { last_post_at: fixtures::NOW, ..t.clone() }];
    // Created 10 minutes and changed 5 minutes before NOW; the last post is at NOW and stays "just now".
    let stamp = |ms: Ms, selected: Option<&TaskRow>| clock_stamp(&tasks, fixtures::NOW + ms, true, selected);
    assert_eq!(stamp(0, None), stamp(30_000, None));
    assert_ne!(stamp(0, Some(&t)), stamp(MIN, Some(&t)));
    assert_ne!(stamp(0, Some(&t)), stamp(0, None));
}
