//! The grouping and the order: what a person who needs to act on the board sees first. A wrong group hides a task that needs them.

use super::fixtures::{self, HOUR, MIN, task};
use super::groups::*;
use rundr_board::{TaskRow, TaskState};

const ALL_STATES: [TaskState; 7] = [TaskState::Waiting, TaskState::Ready, TaskState::Claimed, TaskState::Blocked, TaskState::Completed, TaskState::Failed, TaskState::Canceled];

fn ids(tasks: &[TaskRow], groups: &[(Group, Vec<usize>)], group: Group) -> Vec<String> {
    groups.iter().filter(|(g, _)| *g == group).flat_map(|(_, places)| places.iter().map(|&i| tasks[i].id.clone())).collect()
}

#[test]
fn every_state_is_in_the_group_that_says_what_it_needs() {
    let table = [
        (TaskState::Blocked, Group::NeedsYou),
        (TaskState::Claimed, Group::Working),
        (TaskState::Ready, Group::Ready),
        (TaskState::Waiting, Group::Waiting),
        (TaskState::Completed, Group::Finished),
        (TaskState::Failed, Group::Finished),
        (TaskState::Canceled, Group::Finished),
    ];
    assert_eq!(table.len(), ALL_STATES.len());
    for state in ALL_STATES {
        let (_, want) = table.iter().find(|(s, _)| *s == state).expect("a row for every state");
        assert_eq!(group_of(&task("1", "t", state, HOUR, MIN)), *want, "{state:?}");
    }
}

#[test]
fn a_proposed_task_waits_in_needs_you_in_the_order_it_was_held_and_leaves_it_when_let_through() {
    let proposed = |id: &str, state, changed| TaskRow { proposed: true, ..task(id, "t", state, 5 * HOUR, changed) };
    let mut tasks = vec![
        task("1", "ready, the person's", TaskState::Ready, 6 * HOUR, 6 * HOUR),
        proposed("2", TaskState::Ready, HOUR),
        proposed("3", TaskState::Waiting, 3 * HOUR),
        task("4", "held", TaskState::Blocked, 5 * HOUR, 2 * HOUR),
    ];
    let groups = grouped(&tasks);
    assert_eq!(ids(&tasks, &groups, Group::NeedsYou), ["3", "4", "2"], "held the longest first, a proposal among the holds");
    assert_eq!(ids(&tasks, &groups, Group::Ready), ["1"]);
    assert!(ids(&tasks, &groups, Group::Waiting).is_empty());
    // let through, the snapshot says it is no longer proposed: it is where its state puts it
    tasks[1].proposed = false;
    assert_eq!(ids(&tasks, &grouped(&tasks), Group::Ready), ["1", "2"]);
}

#[test]
fn a_task_is_in_exactly_one_group_and_the_groups_come_in_the_order_of_what_matters() {
    let tasks: Vec<TaskRow> = ALL_STATES.iter().enumerate().flat_map(|(i, s)| (0..2).map(move |n| task(&format!("{}", i * 2 + n), "t", *s, HOUR, MIN))).collect();
    let groups = grouped(&tasks);
    assert_eq!(groups.iter().map(|(g, _)| *g).collect::<Vec<_>>(), Group::ALL);
    let mut seen: Vec<usize> = groups.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..tasks.len()).collect::<Vec<_>>(), "every task once");
}

#[test]
fn a_group_with_no_task_is_not_listed() {
    let tasks = vec![task("1", "t", TaskState::Ready, HOUR, MIN), task("2", "t", TaskState::Completed, HOUR, MIN)];
    assert_eq!(grouped(&tasks).iter().map(|(g, _)| *g).collect::<Vec<_>>(), [Group::Ready, Group::Finished]);
    assert!(grouped(&[]).is_empty());
}

#[test]
fn inside_a_group_the_order_is_the_one_a_person_acts_in() {
    let mut tasks = vec![
        // Held: the one held longest first.
        task("1", "held late", TaskState::Blocked, 5 * HOUR, 10 * MIN),
        task("2", "held early", TaskState::Blocked, 5 * HOUR, 3 * HOUR),
        // Working: the lease that ends first, a lease that ran out on top.
        fixtures::claimed("3", "long", fixtures::agent("claude", "t1"), 30 * MIN, MIN),
        fixtures::claimed("4", "ran out", fixtures::agent("claude", "t1"), -5 * MIN, MIN),
        fixtures::claimed("5", "short", fixtures::agent("omp", "t2"), MIN, MIN),
        // Ready and waiting: as created.
        task("6", "ready first", TaskState::Ready, 4 * HOUR, 3 * HOUR),
        task("7", "ready second", TaskState::Ready, 3 * HOUR, HOUR),
        task("8", "waits first", TaskState::Waiting, 4 * HOUR, 3 * HOUR),
        task("9", "waits second", TaskState::Waiting, 3 * HOUR, 5 * MIN),
        // Finished: the failed ones first, then the rest; the newest first, of two at one instant the later created.
        task("10", "done long ago", TaskState::Completed, 9 * HOUR, 8 * HOUR),
        task("11", "failed just now", TaskState::Failed, 9 * HOUR, MIN),
        task("12", "canceled with it", TaskState::Canceled, 9 * HOUR, MIN),
        task("14", "failed long ago", TaskState::Failed, 30 * HOUR, 20 * HOUR),
    ];
    // A claim with no end (a snapshot that lacks it) is last of the working, not first.
    tasks.push(TaskRow { until: None, ..fixtures::claimed("13", "no end", fixtures::agent("omp", "t2"), MIN, MIN) });
    let groups = grouped(&tasks);
    assert_eq!(ids(&tasks, &groups, Group::NeedsYou), ["2", "1"]);
    assert_eq!(ids(&tasks, &groups, Group::Working), ["4", "5", "3", "13"]);
    assert_eq!(ids(&tasks, &groups, Group::Ready), ["6", "7"]);
    assert_eq!(ids(&tasks, &groups, Group::Waiting), ["8", "9"]);
    assert_eq!(ids(&tasks, &groups, Group::Finished), ["11", "14", "12", "10"]);
}

#[test]
fn a_failure_in_the_folded_group_is_counted_on_its_header_and_is_the_first_task_when_it_opens() {
    use crate::lines::{Line, Lines};
    let tasks = vec![task("1", "done", TaskState::Completed, 9 * HOUR, MIN), task("2", "broke", TaskState::Failed, 9 * HOUR, 5 * HOUR), task("3", "ready", TaskState::Ready, HOUR, MIN)];
    let folded = Lines::build(&tasks, false);
    assert_eq!(folded.lines, [Line::Heading(Group::Ready, 1, 0), Line::Task(2), Line::Heading(Group::Finished, 2, 1)]);
    assert_eq!(folded.order, [2], "a folded task is not on the keys' way");
    assert_eq!(folded.selection(Some("2")), Some(2), "a selection inside the fold falls back to the first one shown");
    let open = Lines::build(&tasks, true);
    assert_eq!(open.order, [2, 1, 0], "the failed one leads the group");
    assert_eq!(open.selection(Some("2")), Some(1));
}
