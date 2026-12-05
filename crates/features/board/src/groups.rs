//! How the page orders the board's tasks: five groups in the order of what matters to the person (what needs them, what is being worked, what is ready, what waits, what is finished) and, inside
//! each, the order a person would read it in. The page's one piece of logic: a wrong group or order hides a task that needs the person. Pure: indexes into the snapshot's tasks, no clock.

use rundr_board::{TaskRow, TaskState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Held for a person (`blocked`), or proposed by an agent and waiting for the person to let it through.
    NeedsYou,
    /// Claimed by an agent.
    Working,
    Ready,
    /// Waits for tasks that have not completed.
    Waiting,
    /// Completed, failed or canceled: folded until the person opens it.
    Finished,
}

impl Group {
    /// The order the page lists them in.
    pub const ALL: [Group; 5] = [Group::NeedsYou, Group::Working, Group::Ready, Group::Waiting, Group::Finished];

    pub fn title(self) -> &'static str {
        match self {
            Group::NeedsYou => "Needs you",
            Group::Working => "Working",
            Group::Ready => "Ready",
            Group::Waiting => "Waiting",
            Group::Finished => "Finished",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Group::NeedsYou => "needs-you",
            Group::Working => "working",
            Group::Ready => "ready",
            Group::Waiting => "waiting",
            Group::Finished => "finished",
        }
    }
}

pub fn group_of(task: &TaskRow) -> Group {
    if task.proposed {
        return Group::NeedsYou;
    }
    match task.state {
        TaskState::Blocked => Group::NeedsYou,
        TaskState::Claimed => Group::Working,
        TaskState::Ready => Group::Ready,
        TaskState::Waiting => Group::Waiting,
        TaskState::Completed | TaskState::Failed | TaskState::Canceled => Group::Finished,
    }
}

/// The groups that hold a task, in order, each with its tasks as places in `tasks` (the snapshot lists them oldest first, which is the queue's order). A group with none is not listed.
///
/// * **Needs you:** the one held longest first (by when it last changed); a task an agent proposed is in it, until the person lets it through.
/// * **Working:** the lease that ends soonest first, so a lease that ran out is on top.
/// * **Ready** and **Waiting:** as created, the queue's order.
/// * **Finished:** the failed ones first (the group is folded, and a failure is the one finished thing that wants the person), then the rest; each the newest first (by when it last changed; of two at
///   one instant the later created).
pub fn grouped(tasks: &[TaskRow]) -> Vec<(Group, Vec<usize>)> {
    let mut out = Vec::new();
    for group in Group::ALL {
        let mut places: Vec<usize> = (0..tasks.len()).filter(|&i| group_of(&tasks[i]) == group).collect();
        if places.is_empty() {
            continue;
        }
        match group {
            Group::NeedsYou => places.sort_by_key(|&i| (tasks[i].changed_at, i)),
            Group::Working => places.sort_by_key(|&i| (tasks[i].until.is_none(), tasks[i].until, i)),
            Group::Ready | Group::Waiting => {}
            Group::Finished => places.sort_by_key(|&i| (tasks[i].state != TaskState::Failed, std::cmp::Reverse(tasks[i].changed_at), std::cmp::Reverse(i))),
        }
        out.push((group, places));
    }
    out
}
