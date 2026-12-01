//! What an agent's row in the sidebar can unfold: its last activity line and its sub-agents, read from the core's record
//! of each terminal (`terminal.list`), with no protocol of its own. Pure data in, words out; `views/activity.rs` draws it.
//!
//! What the record gives, per program, is the same for all of them: the terminal's own `title` (what the program last
//! wrote there: Claude Code, Codex, omp and the rest each set it to their task or current action), the status word and
//! when it last changed (`status_ms`), when the terminal started (`created_ms`) and ended (`finished_ms`), and a `parent`
//! terminal. A sub-agent is a live terminal whose `parent` is the agent's. Nothing is read from an agent's own logs, and
//! a field a record does not have shows nothing.

use crate::agents::{Kid, tree};
use crate::state::Rundr;
use serde_json::Value;
use std::collections::HashMap;

/// How a sub-agent is doing, as its status word says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `working`: the ring spinner.
    Running,
    /// `blocked`: it is waiting for someone.
    Waiting,
    /// `done` or `idle`: it finished what it had.
    Done,
    /// `error`.
    Failed,
    /// No word (or one this version does not know).
    Unknown,
}

/// One sub-agent row.
#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    /// The terminal's address: the row's key and what pressing it shows.
    pub address: String,
    /// How deep it hangs: 0 under the agent, 1 under a sub-agent, and so on.
    pub depth: usize,
    /// Its name, else its program's, else its address.
    pub title: String,
    /// What its terminal's title says (its task or current action), unless that is the name again.
    pub detail: Option<String>,
    pub mark: Mark,
    /// How long it has run: since it started while it works or waits, and from its start to its last change once done or
    /// failed (frozen). None when the record has no start.
    pub elapsed_ms: Option<u64>,
}

/// The agent's own last activity line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// Since its status word last changed (`status_ms`; else the sidebar's own stamp of the change), when known.
    pub since_ms: Option<u64>,
}

/// What an agent unfolds to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    pub line: Option<Line>,
    pub subs: Vec<Sub>,
}

impl Activity {
    /// A row with nothing to unfold has no chevron.
    pub fn is_empty(&self) -> bool {
        self.line.is_none() && self.subs.is_empty()
    }

    /// The run times it shows, as they read: what the sidebar draws at the row's end (the line's time since its state changed, each sub-agent's run time).
    /// A time that reads the same as before is nothing for the window to redraw, so a change in these words is what a tick asks for.
    pub fn times(&self) -> Vec<String> {
        self.line.iter().filter_map(|l| l.since_ms).chain(self.subs.iter().filter_map(|s| s.elapsed_ms)).map(elapsed).collect()
    }
}

/// "12s", "3m 05s", "1h 02m"; under a second is "0s".
pub fn elapsed(ms: u64) -> String {
    let t = ms / 1000;
    match t {
        0..60 => format!("{t}s"),
        60..3600 => format!("{}m {:02}s", t / 60, t % 60),
        _ => format!("{}h {:02}m", t / 3600, t / 60 % 60),
    }
}

fn mark_of(record: &Value) -> Mark {
    match record["status"].as_str() {
        Some("working") => Mark::Running,
        Some("blocked") => Mark::Waiting,
        Some("done" | "idle") => Mark::Done,
        Some("error") => Mark::Failed,
        _ => Mark::Unknown,
    }
}

fn title_of(record: &Value) -> Option<&str> {
    record["title"].as_str().map(str::trim).filter(|t| !t.is_empty())
}

/// The name a sub-agent goes by: the one it was given, else its program's, else its address.
pub fn name_of<'a>(record: Option<&'a Value>, address: &'a str) -> &'a str {
    record.and_then(|r| r["name"].as_str().filter(|n| !n.is_empty()).or_else(|| r["program"]["name"].as_str().filter(|n| !n.is_empty()))).unwrap_or(address)
}

/// The sub-agent's run time at `now`: running and waiting ones count from their start; finished ones stop at their last change (the
/// terminal's end when it has ended) and keep that time.
fn run_time(record: &Value, mark: Mark, now: u64) -> Option<u64> {
    let start = record["created_ms"].as_u64()?;
    match mark {
        Mark::Done | Mark::Failed => {
            let end = record["finished_ms"].as_u64().or_else(|| record["status_ms"].as_u64())?;
            end.checked_sub(start)
        }
        _ => Some(now.saturating_sub(start)),
    }
}

/// What `address` unfolds to at `now` (ms since the epoch). `stamp` is the sidebar's own time of the agent's last change (0: none),
/// used when the record has no `status_ms`.
pub fn derive(live: &HashMap<String, Value>, kids: &[Kid], address: &str, now: u64, stamp: u64) -> Activity {
    let record = live.get(address);
    let line = record.and_then(title_of).map(|text| {
        let at = record.and_then(|r| r["status_ms"].as_u64()).or((stamp > 0).then_some(stamp));
        Line { text: text.to_owned(), since_ms: at.map(|at| now.saturating_sub(at)) }
    });
    let subs = tree(kids, address)
        .iter()
        .map(|row| {
            let kid = &kids[row.kid];
            let record = live.get(&kid.address);
            let title = name_of(record, &kid.address).to_owned();
            let detail = record.and_then(title_of).filter(|t| *t != title).map(str::to_owned);
            let mark = record.map_or(Mark::Unknown, mark_of);
            Sub { address: kid.address.clone(), depth: row.lines.len() - 1, title, detail, mark, elapsed_ms: record.and_then(|r| run_time(r, mark, now)) }
        })
        .collect();
    Activity { line, subs }
}

/// The clock the activity rows count by: the real one, or a fixed one (a scene or a test pins it so the times read the same
/// in every render).
#[derive(Debug, Default)]
pub struct Clock {
    pinned: Option<u64>,
    second: u64,
    /// The times the unfolded rows read at the last second that was looked at: a tick that finds the same words has nothing to draw.
    shown: Vec<String>,
}

impl Clock {
    pub fn pin(&mut self, ms: u64) {
        self.pinned = Some(ms);
    }

    pub fn now(&self) -> u64 {
        self.pinned.unwrap_or_else(rundr_core::model::now_ms)
    }
}

impl Rundr {
    /// Whether `address`'s row is unfolded (the person's own choice, kept in `ui.json` and never synced; folded until they open it).
    pub fn activity_open(&self, address: &str) -> bool {
        self.ui.agents_open.iter().any(|a| a == address)
    }

    pub fn toggle_activity(&mut self, address: &str) {
        match self.ui.agents_open.iter().position(|a| a == address) {
            Some(i) => {
                self.ui.agents_open.remove(i);
            }
            None => self.ui.agents_open.push(address.to_owned()),
        }
        self.save_ui();
    }

    /// What `address` unfolds to now.
    pub fn activity(&self, kids: &[Kid], address: &str) -> Activity {
        derive(&self.live, kids, address, self.activity_clock.now(), self.tracker.since(address))
    }

    /// Runs twice a second: true when a time an unfolded row shows reads differently from the last look, so the window draws it (the odometer rolls the digits
    /// that changed). A time that counts in seconds asks once a second, one that counts in minutes (an hour and more) once a minute, and finished
    /// sub-agents and a folded row ask never. A pinned clock (a scene's, a test's) asks only when it is moved to a time that reads differently.
    pub fn activity_tick(&mut self) -> bool {
        if self.ui.agents_open.is_empty() || self.rail() {
            return false;
        }
        let second = self.activity_clock.now() / 1000;
        if second == self.activity_clock.second {
            return false;
        }
        self.activity_clock.second = second;
        let kids = self.kids();
        let shown: Vec<String> = self.ui.agents_open.iter().flat_map(|a| self.activity(&kids, a).times()).collect();
        if shown == self.activity_clock.shown {
            return false;
        }
        self.activity_clock.shown = shown;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_800_000_000_000;

    fn kid(address: &str, parent: Option<&str>, live: bool) -> Kid {
        Kid { address: address.into(), parent: parent.map(str::to_owned), live, status: None }
    }

    fn world(records: &[(&str, Value)]) -> HashMap<String, Value> {
        records.iter().map(|(a, r)| ((*a).to_owned(), r.clone())).collect()
    }

    #[test]
    fn elapsed_reads_seconds_minutes_with_two_digit_seconds_and_hours_with_two_digit_minutes() {
        assert_eq!(elapsed(0), "0s");
        assert_eq!(elapsed(999), "0s", "under a second is zero, not one");
        assert_eq!(elapsed(12_000), "12s");
        assert_eq!(elapsed(59_999), "59s");
        assert_eq!(elapsed(60_000), "1m 00s");
        assert_eq!(elapsed(185_000), "3m 05s");
        assert_eq!(elapsed(3_599_999), "59m 59s");
        assert_eq!(elapsed(3_600_000), "1h 00m");
        assert_eq!(elapsed(3_600_000 * 26 + 61_000), "26h 01m");
    }

    #[test]
    fn a_running_sub_agent_counts_from_its_start_and_a_done_one_stops_at_its_last_change() {
        let live = world(&[
            ("t1", json!({ "title": "Fix the build", "status": "working", "status_ms": NOW - 5_000 })),
            ("t2", json!({ "name": "reviewer", "title": "reading src/lib.rs", "status": "working", "created_ms": NOW - 125_000 })),
            ("t3", json!({ "title": "cargo test", "status": "done", "created_ms": NOW - 90_000, "status_ms": NOW - 30_000, "program": { "name": "omp" } })),
        ]);
        let kids = [kid("t1", None, true), kid("t2", Some("t1"), true), kid("t3", Some("t1"), true)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert_eq!(a.line, Some(Line { text: "Fix the build".into(), since_ms: Some(5_000) }));
        assert_eq!(a.subs.len(), 2);
        assert_eq!((a.subs[0].title.as_str(), a.subs[0].detail.as_deref(), a.subs[0].mark, a.subs[0].elapsed_ms), ("reviewer", Some("reading src/lib.rs"), Mark::Running, Some(125_000)));
        // The same record a minute later: the running one went on, the done one stays at 60 s.
        let later = derive(&live, &kids, "t1", NOW + 60_000, 0);
        assert_eq!(later.subs[0].elapsed_ms, Some(185_000));
        assert_eq!((later.subs[1].title.as_str(), later.subs[1].mark, later.subs[1].elapsed_ms), ("omp", Mark::Done, Some(60_000)));
        assert_eq!(later.subs[1].detail.as_deref(), Some("cargo test"));
    }

    #[test]
    fn failed_waiting_and_unknown_words_and_a_missing_start_are_told_apart_and_nothing_is_invented() {
        let live = world(&[
            ("t1", json!({ "title": "x" })),
            ("a", json!({ "status": "error", "created_ms": NOW - 10_000, "finished_ms": NOW - 4_000 })),
            ("b", json!({ "status": "blocked", "created_ms": NOW - 3_000 })),
            ("c", json!({ "status": "thinking-hard" })),
            ("d", json!({ "status": "done" })),
        ]);
        let kids = [kid("t1", None, true), kid("a", Some("t1"), true), kid("b", Some("t1"), true), kid("c", Some("t1"), true), kid("d", Some("t1"), true), kid("ghost", Some("t1"), true)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        let got: Vec<_> = a.subs.iter().map(|s| (s.title.as_str(), s.mark, s.elapsed_ms)).collect();
        assert_eq!(
            got,
            [("a", Mark::Failed, Some(6_000)), ("b", Mark::Waiting, Some(3_000)), ("c", Mark::Unknown, None), ("d", Mark::Done, None), ("ghost", Mark::Unknown, None)],
            "ghost has no record at all: a row by its address and no time"
        );
        assert!(a.subs.iter().all(|s| s.detail.is_none()), "no title, no detail");
    }

    #[test]
    fn a_row_with_no_title_and_no_sub_agents_has_nothing_to_unfold_and_ended_children_are_not_listed() {
        let live = world(&[("t1", json!({ "title": "  ", "status": "working" })), ("t2", json!({ "status": "working" }))]);
        let kids = [kid("t1", None, true), kid("t2", Some("t1"), false)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert!(a.is_empty(), "{a:?}");
        assert!(a.times().is_empty());
        assert!(derive(&live, &kids, "nobody", NOW, 0).is_empty(), "an address the core does not list");
    }

    #[test]
    fn the_line_falls_back_to_the_sidebars_own_stamp_and_has_no_time_without_either() {
        let live = world(&[("t1", json!({ "title": "Join the refund tables" }))]);
        let kids = [kid("t1", None, true)];
        assert_eq!(derive(&live, &kids, "t1", NOW, NOW - 61_000).line.unwrap().since_ms, Some(61_000));
        let none = derive(&live, &kids, "t1", NOW, 0);
        assert_eq!(none.line.as_ref().unwrap().since_ms, None);
        assert!(none.times().is_empty());
        // A stamp in the future (a clock that moved back) is zero, never a wrapped number.
        assert_eq!(derive(&live, &kids, "t1", NOW, NOW + 9_000).line.unwrap().since_ms, Some(0));
    }

    #[test]
    fn sub_agents_keep_the_trees_order_and_depth_whatever_order_the_records_come_in() {
        let live = world(&[("t1", json!({})), ("a", json!({ "status": "working" })), ("b", json!({ "status": "working" })), ("c", json!({ "status": "idle" }))]);
        let kids = [kid("t1", None, true), kid("a", Some("t1"), true), kid("c", Some("t1"), true), kid("b", Some("a"), true)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert_eq!(a.subs.iter().map(|s| (s.address.as_str(), s.depth)).collect::<Vec<_>>(), [("a", 0), ("b", 1), ("c", 0)]);
        assert_eq!(a, derive(&live, &kids, "t1", NOW, 0), "the same input gives the same rows");
    }
}
