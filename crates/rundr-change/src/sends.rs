//! What a note, a question and the Overview say of a send to an agent, as data: one line for each record ([`rundr_automations::sendrec`]), what it offers, and where the changes since are. Pure: the words
//! are the data of the record and a clock, so every state's line is read in one place. The limits are in the words: rundr knows the core's turn ended and what changed in the working tree since the
//! send; it does not know what the agent said (the terminal holds that), and cannot tell who changed a file (an agent, another agent, the person): so it says "changed since your note", never "the
//! agent changed".

use rundr_automations::model::Ms;
use rundr_automations::sendrec::{Record, State};
use rundr_kernel::when::ago;

/// What a line looks like: which mark leads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Waiting its turn in the queue, or in flight: a quiet dot.
    Waiting,
    /// The one busy glyph (the ring spinner at 14).
    Busy,
    /// The agent answered, or ended some other way and nothing needs the person.
    Done,
    /// The person is needed in the terminal.
    Needs,
    /// Not started, ended, or not known: muted words.
    Muted,
}

/// What a line offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The Review source "Since your note 14:02", at the first changed hunk nearest the note.
    ShowChanges,
    /// The agent's terminal beside the panel.
    ShowTerminal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub tone: Tone,
    pub text: String,
    /// The words for a row that has no room for more ("Answered 3m ago", "Working…").
    pub short: String,
    /// More words for the tooltip: the limit that applies.
    pub why: Option<String>,
    pub acts: Vec<Act>,
}

/// One agent's queue, as the strips say it: "2 queued for Claude Code", and why it waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub terminal: String,
    pub agent: String,
    pub count: usize,
    /// Why nothing goes now: "waiting for it to finish", "waiting: the agent needs you"; none when it is about to go.
    pub waiting: Option<String>,
}

impl Queued {
    /// What the count in a pane's strip is followed by: "queued for Claude Code", then why it waits.
    pub fn detail(&self) -> String {
        let base = format!("queued for {}", self.agent);
        match &self.waiting {
            Some(why) => format!("{base} \u{b7} {why}"),
            None => base,
        }
    }

    /// "2 queued for Claude Code", then why it waits.
    pub fn words(&self) -> String {
        let base = format!("{} queued for {}", self.count, self.agent);
        match &self.waiting {
            Some(why) => format!("{base} \u{b7} {why}"),
            None => base,
        }
    }
}

/// The send records of the view's space, as the window copied them, and what the queue says of the ones that wait.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub records: Vec<Record>,
    /// The ids of the records whose snapshot is still kept.
    pub kept: std::collections::HashSet<String>,
    /// Where each queued record is in its agent's queue (1 is next), by record id.
    pub queue: std::collections::HashMap<String, usize>,
    /// The queues of this space's agents that have something in them.
    pub queues: Vec<Queued>,
    /// The ledger's revision these were copied at.
    pub rev: u64,
}

impl View {
    /// The newest record that carries note `id`.
    pub fn for_note(&self, id: &str) -> Option<&Record> {
        self.records.iter().rev().find(|r| r.places.iter().any(|p| p.note.as_deref() == Some(id)) && !matches!(r.state, State::Superseded))
    }

    /// The newest question about lines that is going, or answered and not looked at yet.
    pub fn ask_news(&self) -> Option<&Record> {
        self.records.iter().rev().find(|r| r.kind == rundr_automations::sendrec::Kind::Ask && (r.state.is_open() || r.unseen_answer()))
    }

    /// The line of `record`: its place in the queue and its snapshot are this view's to know.
    pub fn line(&self, record: &Record, now: Ms) -> Line {
        line(record, now, self.queue.get(&record.id).copied(), self.kept.contains(&record.id))
    }
}

/// What the head of a note's card says of what became of it, from its send's record: "queued for Claude Code", "sending to Claude Code…", "sent to Claude Code 2 min ago" (the turn is going, over, not seen to
/// start or not known), the line's short words where it did not go ("terminal closed"), and, for a note that was posted too, "posted 3 h ago" after it (`posted`: the words, if it was). A note sent before
/// records existed (`told`: the agent it went to) says "sent to {agent}". Never "sent" for a record that is queued, in flight or ended without it. `None`: a draft.
pub fn note_head(record: Option<&Record>, told: Option<&str>, posted: Option<String>, now: Ms) -> Option<String> {
    let sent = match record {
        Some(r) => match &r.state {
            State::Queued => Some(format!("queued for {}", r.agent)),
            State::Sent => Some(format!("sending to {}\u{2026}", r.agent)),
            State::Working { .. } | State::NeedsYou { .. } | State::Answered { .. } | State::NotStarted | State::Unknown => Some(format!("sent to {} {}", r.agent, ago(r.at, now))),
            State::Gone => Some(line(r, now, None, false).short.to_lowercase()),
            State::Superseded => Some(format!("sent to {} {}", r.agent, ago(r.at, now))),
        },
        None => told.map(|agent| format!("sent to {agent}")),
    };
    let posted = posted.map(|p| p.to_lowercase());
    match (sent, posted) {
        (Some(s), Some(p)) => Some(format!("{s} \u{b7} {p}")),
        (s, p) => s.or(p),
    }
}

fn files(n: u32) -> String {
    match n {
        0 => "nothing changed".to_owned(),
        1 => "1 file changed".to_owned(),
        n => format!("{n} files changed"),
    }
}

pub fn ordinal(n: usize) -> String {
    match n {
        1 => "next".to_owned(),
        2 => "2nd in line".to_owned(),
        3 => "3rd in line".to_owned(),
        n => format!("{n}th in line"),
    }
}

/// The line of `record` at `now`. `place`: where it is in the agent's queue (1 is next), for a queued one. `snapshot_kept`: the snapshot the record points at is still on disk.
pub fn line(record: &Record, now: Ms, place: Option<usize>, snapshot_kept: bool) -> Line {
    let agent = &record.agent;
    let can_show = record.snapshot.is_some() && snapshot_kept;
    match &record.state {
        State::Queued => Line { tone: Tone::Waiting, short: match place { Some(n) if n > 1 => format!("Queued \u{b7} {}", ordinal(n)), _ => "Queued".to_owned() }, text: match place { Some(n) if n > 1 => format!("Queued for {agent} \u{b7} {}", ordinal(n)), _ => format!("Queued for {agent}") }, why: Some(format!("It is sent when {agent} is idle, and not before: until then nothing was sent.")), acts: Vec::new() },
        State::Sent => Line { tone: Tone::Waiting, short: "Sending\u{2026}".to_owned(), text: format!("Sending to {agent}\u{2026}"), why: None, acts: Vec::new() },
        State::Working { .. } => Line { tone: Tone::Busy, short: "Working\u{2026}".to_owned(), text: format!("{agent} is working on this\u{2026}"), why: Some("rundr knows the agent's turn is going on. What it says and does is in its terminal.".to_owned()), acts: vec![Act::ShowTerminal] },
        State::Answered { at, .. } => {
            let mut text = format!("Answered {}", ago(*at, now));
            let short = text.clone();
            let mut acts = Vec::new();
            match (record.changed, can_show) {
                (Some(n), true) => {
                    text.push_str(&format!(" \u{b7} {} since your note", files(n)));
                    acts.push(Act::ShowChanges);
                }
                (None, true) => acts.push(Act::ShowChanges),
                _ => {}
            }
            acts.push(Act::ShowTerminal);
            Line { tone: Tone::Done, short, text, why: Some("rundr knows the agent's turn ended and what changed in the working tree since your note. It cannot tell who changed it, and what the agent said is in its terminal.".to_owned()), acts }
        }
        State::NeedsYou { .. } => Line { tone: Tone::Needs, short: "Needs you".to_owned(), text: "Needs you in the terminal".to_owned(), why: None, acts: vec![Act::ShowTerminal] },
        State::NotStarted => Line { tone: Tone::Muted, short: "Not started".to_owned(), text: "Not started".to_owned(), why: Some(format!("rundr cannot tell whether {agent} started on it: it did not report working within a few seconds, or it reports no status.")), acts: vec![Act::ShowTerminal] },
        State::Gone => Line { tone: Tone::Muted, short: "Terminal closed".to_owned(), text: "Terminal closed".to_owned(), why: None, acts: Vec::new() },
        State::Unknown => Line { tone: Tone::Muted, short: "Cannot tell".to_owned(), text: format!("Sent to {agent} {} \u{b7} rundr cannot tell what came of it", ago(record.at, now)), why: Some("The core's record of the terminal no longer shows the turn this was sent on.".to_owned()), acts: vec![Act::ShowTerminal] },
        State::Superseded => Line { tone: Tone::Muted, short: "Sent again".to_owned(), text: "Sent again".to_owned(), why: None, acts: Vec::new() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_automations::sendrec::{End, Kind, Place, Seed, Side};

    fn record(state: State) -> Record {
        let seed = Seed { kind: Kind::Notes, source: "all changes".into(), base: "b".repeat(40), head: "c".repeat(40), places: vec![Place { path: "a.rs".into(), side: Side::New, start: 3, end: 3, note: Some("n1".into()) }] };
        Record::of(seed, "w", "[rundr] 1 review note", "t1", "Claude Code", 1_000, Some("d".repeat(40)), state)
    }

    #[test]
    fn the_words_never_say_the_agent_changed_a_file_and_an_answer_offers_the_changes_only_while_the_snapshot_is_kept() {
        let mut r = record(State::Answered { end: End::Idle, at: 61_000 });
        r.changed = Some(2);
        let l = line(&r, 121_000, None, true);
        assert_eq!(l.text, "Answered 1 min ago \u{b7} 2 files changed since your note");
        assert_eq!(l.acts, [Act::ShowChanges, Act::ShowTerminal]);
        assert!(!l.text.to_lowercase().contains("agent changed"));
        let gone = line(&r, 121_000, None, false);
        assert_eq!(gone.acts, [Act::ShowTerminal], "the snapshot was pruned: nothing to read the changes against");
        r.changed = Some(0);
        assert!(line(&r, 121_000, None, true).text.ends_with("nothing changed since your note"));
    }

    #[test]
    fn a_note_head_says_what_its_record_says_and_both_when_it_was_sent_and_posted() {
        let posted = || Some("Posted 3 h ago \u{b7} edited since".to_owned());
        let r = |state| record(state);
        let table = [
            (Some(r(State::Queued)), None, None, Some("queued for Claude Code")),
            (Some(r(State::Sent)), None, None, Some("sending to Claude Code\u{2026}")),
            (Some(r(State::Working { turn: 1, since: 1 })), None, None, Some("sent to Claude Code 1 min ago")),
            (Some(r(State::NeedsYou { turn: 1 })), None, None, Some("sent to Claude Code 1 min ago")),
            (Some(r(State::Answered { end: End::Done, at: 2 })), None, None, Some("sent to Claude Code 1 min ago")),
            (Some(r(State::NotStarted)), None, None, Some("sent to Claude Code 1 min ago")),
            (Some(r(State::Unknown)), None, None, Some("sent to Claude Code 1 min ago")),
            // The terminal ended: it never says "sent".
            (Some(r(State::Gone)), None, None, Some("terminal closed")),
            // Both: when it was sent and when it was posted.
            (Some(r(State::Answered { end: End::Done, at: 2 })), None, posted(), Some("sent to Claude Code 1 min ago \u{b7} posted 3 h ago \u{b7} edited since")),
            (Some(r(State::Queued)), None, posted(), Some("queued for Claude Code \u{b7} posted 3 h ago \u{b7} edited since")),
            // No record: an older send, a post only, a draft.
            (None, Some("Codex"), None, Some("sent to Codex")),
            (None, None, posted(), Some("posted 3 h ago \u{b7} edited since")),
            (None, None, None, None),
        ];
        for (record, told, posted, want) in table {
            assert_eq!(note_head(record.as_ref(), told, posted, 61_000 + 1_000).as_deref(), want, "{:?}", record.as_ref().map(|r| &r.state));
        }
    }

    #[test]
    fn every_state_has_words_and_only_a_going_one_is_busy() {
        for state in [State::Queued, State::Sent, State::Working { turn: 1, since: 1 }, State::NeedsYou { turn: 1 }, State::Answered { end: End::Done, at: 2 }, State::NotStarted, State::Gone, State::Superseded, State::Unknown] {
            let busy = matches!(state, State::Working { .. });
            let l = line(&record(state), 5_000, Some(2), true);
            assert!(!l.text.is_empty());
            assert_eq!(l.tone == Tone::Busy, busy);
        }
        assert_eq!(line(&record(State::Queued), 5_000, Some(2), true).text, "Queued for Claude Code \u{b7} 2nd in line");
        assert_eq!(line(&record(State::NotStarted), 5_000, None, true).text, "Not started");
    }
}
