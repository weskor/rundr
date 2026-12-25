//! What an agent's row in the sidebar can unfold: its last activity line and its sub-agents, read from the core's record
//! of each terminal (`terminal.list`), with no protocol of its own. Pure data in, words out; `views/activity.rs` draws it.
//!
//! What the record gives, per program, is the same for all of them: the terminal's own `title` (what the program last
//! wrote there: Claude Code, Codex, omp and the rest each set it to their task or current action), the status word and
//! when it last changed (`status_ms`), when the terminal started (`created_ms`) and ended (`finished_ms`), and a `parent`
//! terminal. A sub-agent is a live terminal whose `parent` is the agent's. Nothing is read from an agent's own logs, and
//! a field a record does not have shows nothing.

use crate::agents::{Kid, tree};
use rundr_core::terminal::{TerminalRecord, Terminals};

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

impl Mark {
    /// The core's status word for it, what the state's mark is picked by; nothing for one that has none.
    pub fn word(self) -> &'static str {
        match self {
            Mark::Running => "working",
            Mark::Waiting => "blocked",
            Mark::Done => "done",
            Mark::Failed => "error",
            Mark::Unknown => "",
        }
    }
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

    /// The run times it shows, in milliseconds: what the sidebar draws at the row's end (the line's time since its state changed, each sub-agent's run time). The window words them
    /// (`rundr_ui::when::duration`); a time that reads the same as before is nothing to redraw, so a change in the words is what a tick asks for.
    pub fn times(&self) -> Vec<u64> {
        self.line.iter().filter_map(|l| l.since_ms).chain(self.subs.iter().filter_map(|s| s.elapsed_ms)).collect()
    }
}

fn mark_of(record: &TerminalRecord) -> Mark {
    match record.status() {
        Some("working") => Mark::Running,
        Some("blocked") => Mark::Waiting,
        Some("done" | "idle") => Mark::Done,
        Some("error") => Mark::Failed,
        _ => Mark::Unknown,
    }
}

fn title_of(record: &TerminalRecord) -> Option<&str> {
    Some(record.title.trim()).filter(|t| !t.is_empty())
}

/// The name a sub-agent goes by: the one it was given, else its program's, else its address.
pub fn name_of<'a>(record: Option<&'a TerminalRecord>, address: &'a str) -> &'a str {
    record.and_then(|r| Some(r.name.as_str()).filter(|n| !n.is_empty()).or_else(|| r.program_name())).unwrap_or(address)
}

/// The sub-agent's run time at `now`: running and waiting ones count from their start; finished ones stop at their last change (the
/// terminal's end when it has ended) and keep that time.
fn run_time(record: &TerminalRecord, mark: Mark, now: u64) -> Option<u64> {
    let start = record.created_ms?;
    match mark {
        Mark::Done | Mark::Failed => {
            let end = record.finished_ms.or(record.status_ms)?;
            end.checked_sub(start)
        }
        _ => Some(now.saturating_sub(start)),
    }
}

/// What `address` unfolds to at `now` (ms since the epoch). `stamp` is the sidebar's own time of the agent's last change (0: none),
/// used when the record has no `status_ms`.
pub fn derive(live: &Terminals, kids: &[Kid], address: &str, now: u64, stamp: u64) -> Activity {
    let record = live.get(address);
    // The agent's row is named by its title when that tells the task; the line is the last thing it did, so it is not that title again.
    let (name, key) = (record.and_then(TerminalRecord::program_name), record.and_then(TerminalRecord::program_key));
    let line = record.and_then(title_of).filter(|text| !rundr_core::titles::is_the_rows_task(text, name, key)).map(|text| {
        let at = record.and_then(|r| r.status_ms).or((stamp > 0).then_some(stamp));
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
/// in every render). A view counts by [`Clock::drawn`], which moves only when the window is about to draw (`read_if`): a build is a pure function of state, so two builds with no
/// commit between them (Rune's live-only check) read the same words.
#[derive(Debug)]
pub struct Clock {
    pinned: Option<u64>,
    read: u64,
    pub second: u64,
    /// The times the unfolded rows read at the last second that was looked at: a tick that finds the same words has nothing to draw.
    pub shown: Vec<String>,
}

impl Default for Clock {
    fn default() -> Self {
        Clock { pinned: None, read: rundr_core::model::now_ms(), second: 0, shown: Vec::new() }
    }
}

impl Clock {
    pub fn pin(&mut self, ms: u64) {
        self.pinned = Some(ms);
    }

    /// The time as it is (a poll's, a deadline's): the wall's, or the pinned one. A view does not read this one: [`Clock::drawn`].
    pub fn now(&self) -> u64 {
        self.pinned.unwrap_or_else(rundr_core::model::now_ms)
    }

    /// The time a view counts by: the pinned one, else the time of the last poll that told the window to draw.
    pub fn drawn(&self) -> u64 {
        self.pinned.unwrap_or(self.read)
    }

    /// The window's poll, at its end: when it says the view will be built again, the views' time moves on to now. Returns `changed`.
    pub fn read_if(&mut self, changed: bool) -> bool {
        if changed {
            self.read = self.now();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_core::programs::Program;

    const NOW: u64 = 1_800_000_000_000;

    fn kid(address: &str, parent: Option<&str>, live: bool) -> Kid {
        Kid { address: address.into(), parent: parent.map(str::to_owned), live, status: None }
    }

    fn world(records: &[(&str, TerminalRecord)]) -> Terminals {
        records.iter().map(|(a, r)| ((*a).to_owned(), r.clone())).collect()
    }

    #[test]
    fn the_first_row_is_never_the_title_the_agent_row_already_says() {
        let line = |title: &str| derive(&world(&[("t1", TerminalRecord { title: title.into(), program: Program { name: "Claude Code".into(), key: "claude".into(), ..Default::default() }, ..Default::default() })]), &[kid("t1", None, true)], "t1", NOW, 0).line.map(|l| l.text);
        assert_eq!(line("Remove the old toast code"), None, "the row says it");
        assert_eq!(line("\u{2733} Remove the old toast code"), None, "marked the same");
        assert_eq!(line("~/src/rundr"), Some("~/src/rundr".into()), "a folder is not the row's title");
        assert_eq!(line("Claude Code"), Some("Claude Code".into()), "nor is the program");
    }

    #[test]
    fn a_running_sub_agent_counts_from_its_start_and_a_done_one_stops_at_its_last_change() {
        let live = world(&[
            ("t1", TerminalRecord { title: "Fix the build".into(), status: Some("working".into()), status_ms: Some(NOW - 5_000), ..Default::default() }),
            ("t2", TerminalRecord { name: "reviewer".into(), title: "reading src/lib.rs".into(), status: Some("working".into()), created_ms: Some(NOW - 125_000), ..Default::default() }),
            ("t3", TerminalRecord { title: "cargo test".into(), status: Some("done".into()), created_ms: Some(NOW - 90_000), status_ms: Some(NOW - 30_000), program: Program { name: "omp".into(), ..Default::default() }, ..Default::default() }),
        ]);
        let kids = [kid("t1", None, true), kid("t2", Some("t1"), true), kid("t3", Some("t1"), true)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert_eq!(a.line, None, "its title is what the agent row says");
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
            ("t1", TerminalRecord { title: "x".into(), ..Default::default() }),
            ("a", TerminalRecord { status: Some("error".into()), created_ms: Some(NOW - 10_000), finished_ms: Some(NOW - 4_000), ..Default::default() }),
            ("b", TerminalRecord { status: Some("blocked".into()), created_ms: Some(NOW - 3_000), ..Default::default() }),
            ("c", TerminalRecord { status: Some("thinking-hard".into()), ..Default::default() }),
            ("d", TerminalRecord { status: Some("done".into()), ..Default::default() }),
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
        let live = world(&[("t1", TerminalRecord { title: "  ".into(), status: Some("working".into()), ..Default::default() }), ("t2", TerminalRecord { status: Some("working".into()), ..Default::default() })]);
        let kids = [kid("t1", None, true), kid("t2", Some("t1"), false)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert!(a.is_empty(), "{a:?}");
        assert!(a.times().is_empty());
        assert!(derive(&live, &kids, "nobody", NOW, 0).is_empty(), "an address the core does not list");
    }

    #[test]
    fn the_line_falls_back_to_the_sidebars_own_stamp_and_has_no_time_without_either() {
        let live = world(&[("t1", TerminalRecord { title: "~/src/costs".into(), ..Default::default() })]);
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
        let live = world(&[("t1", TerminalRecord::default()), ("a", TerminalRecord { status: Some("working".into()), ..Default::default() }), ("b", TerminalRecord { status: Some("working".into()), ..Default::default() }), ("c", TerminalRecord { status: Some("idle".into()), ..Default::default() })]);
        let kids = [kid("t1", None, true), kid("a", Some("t1"), true), kid("c", Some("t1"), true), kid("b", Some("a"), true)];
        let a = derive(&live, &kids, "t1", NOW, 0);
        assert_eq!(a.subs.iter().map(|s| (s.address.as_str(), s.depth)).collect::<Vec<_>>(), [("a", 0), ("b", 1), ("c", 0)]);
        assert_eq!(a, derive(&live, &kids, "t1", NOW, 0), "the same input gives the same rows");
    }

    #[test]
    fn the_time_a_view_counts_by_moves_only_when_the_poll_says_the_view_is_built_again() {
        let mut clock = Clock { read: 1, ..Clock::default() };
        let seen = clock.drawn();
        // Two builds with no poll that asked for a draw between them read the same time, whatever the wall's clock does.
        assert_eq!(clock.drawn(), seen);
        assert!(!clock.read_if(false));
        assert_eq!(clock.drawn(), seen, "a poll with nothing to draw leaves it");
        assert!(clock.read_if(true));
        assert!(clock.drawn() > seen, "a poll that draws brings it to the wall's time");
        clock.pin(NOW);
        assert!(clock.read_if(true));
        assert_eq!(clock.drawn(), NOW, "a pinned clock stays where it was put");
    }
}
