//! The lines of the list, built once for each state of what they are made from (the board as last read, the fold of the Finished group) and kept by the page ([`crate::lines`]): the list's keys, which task
//! is where, and the order the keys move in. Nothing here is built again while the board and the fold stay as they are.

use std::collections::HashMap;

use rundr_board::{TaskRow, TaskState};

use crate::groups::{self, Group};

/// What a line of the list is: a group's header (with how many it holds and how many of those failed), or a task (its place in the snapshot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Heading(Group, usize, usize),
    Task(usize),
}

pub struct Lines {
    /// Top to bottom: a header for each group that holds a task, and under it its tasks unless it is the folded Finished group.
    pub lines: Vec<Line>,
    /// The tasks the lines show, in order (places in the snapshot's tasks).
    pub order: Vec<usize>,
    /// Where each shown task's id is in [`Lines::order`].
    pub position: HashMap<String, usize>,
}

impl Lines {
    pub fn build(tasks: &[TaskRow], finished_open: bool) -> Lines {
        let (mut lines, mut order) = (Vec::new(), Vec::new());
        for (group, places) in groups::grouped(tasks) {
            let failed = places.iter().filter(|&&i| tasks[i].state == TaskState::Failed).count();
            lines.push(Line::Heading(group, places.len(), failed));
            if group != Group::Finished || finished_open {
                for i in places {
                    lines.push(Line::Task(i));
                    order.push(i);
                }
            }
        }
        let position = order.iter().enumerate().map(|(at, &i)| (tasks[i].id.clone(), at)).collect();
        Lines { lines, order, position }
    }

    /// The task the keys are on: the one chosen if it is shown, else the first one shown.
    pub fn selection(&self, chosen: Option<&str>) -> Option<usize> {
        chosen.and_then(|id| self.position.get(id)).map(|&at| self.order[at]).or_else(|| self.order.first().copied())
    }
}
