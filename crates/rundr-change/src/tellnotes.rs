//! What "Send to agent" sends (the press and where it goes are `rundr_feature_review::tellnotes`): the notes of the shown view as items, and the one-line message made of the ones to send, cut at
//! [`MESSAGE_MAX`] characters (the notes that do not fit stay for the next press). A note is left out when it was sent to an agent and not written to since, or is on its way; a note
//! sent from its own `⋯` goes alone, whatever its mark says, unless it is on its way.

use rundr_explain::model::Note;
use rundr_explain::notes::{anchor_text, note_anchor};
use crate::{Change, Views};
use rundr_automations::ask::Told;
use rundr_automations::sendrec::{Place, Seed, Side};

/// A note as the message says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub told: Told,
    /// `src/a.rs:12-14`, or `src/a.rs:12-14 (old)`.
    pub place: String,
    /// The hunk's signature (`fn parse`), or empty.
    pub signature: String,
    pub body: String,
    /// It was sent to an agent (it carries the stamp) and has not been written to since.
    pub sent: bool,
    /// It is on its way to an agent right now (typed, held, queued, or waiting for the choice of an agent): nothing sends it again, not even its own `⋯`.
    pub flying: bool,
    /// Where it is, as a send record keeps it.
    pub at: Place,
}

/// What a press of "Send to agent" sends: the notes of the view, from which the message is made ([`Preview::draft`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub space: String,
    /// What the notes are about, as Ask says it: "all changes", "commit 1a2b3c4", "uncommitted".
    pub source: String,
    pub items: Vec<Item>,
    /// One note, sent from its `⋯`: it goes whatever its mark says.
    pub single: bool,
    /// The ids of the diff the notes are on (its base and head), for the send's record.
    pub base: String,
    pub head: String,
}

/// The message made of a preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    /// The notes in it.
    pub included: Vec<Told>,
    /// Notes that did not fit in [`MESSAGE_MAX`].
    pub left: usize,
    /// What the send is about: where each included note is, in which diff.
    pub seed: Seed,
}

impl Preview {
    /// The notes this send would hold, before the length is looked at.
    fn chosen(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.flying && (self.single || !i.sent))
    }

    /// The text of the notes in `parts` (each `1) path:line (in fn): words`), as the message says them: a line of plain words with no full stop of its own, so
    /// the last note's words end it.
    fn render(&self, parts: &[String]) -> String {
        let count = if parts.len() == 1 { "1 review note".to_owned() } else { format!("{} review notes", parts.len()) };
        format!("[rundr] {count} on {}: {}", self.source, parts.join("; "))
    }

    /// The message: the chosen notes in order, as many whole ones as fit in [`MESSAGE_MAX`] (the first is cut to fit if it alone is too long).
    pub fn draft(&self) -> Draft {
        let chosen: Vec<&Item> = self.chosen().collect();
        let (mut parts, mut included): (Vec<String>, Vec<Told>) = (Vec::new(), Vec::new());
        for item in &chosen {
            let mut part = format!("{}) {}", parts.len() + 1, item.place);
            if !item.signature.is_empty() {
                part.push_str(&format!(" (in {})", item.signature));
            }
            part.push_str(&format!(": {}", rundr_automations::text::clean(&item.body, NOTE_MAX)));
            parts.push(part);
            if self.render(&parts).chars().count() > MESSAGE_MAX && !included.is_empty() {
                parts.pop();
                break;
            }
            included.push(item.told.clone());
        }
        let text = if parts.is_empty() { String::new() } else { rundr_automations::text::clean(&self.render(&parts), MESSAGE_MAX) };
        let seed = Seed { kind: rundr_automations::sendrec::Kind::Notes, source: self.source.clone(), base: self.base.clone(), head: self.head.clone(), places: chosen.iter().take(included.len()).map(|i| i.at.clone()).collect() };
        Draft { text, left: chosen.len() - included.len(), included, seed }
    }
}

/// The longest message, in characters. Long enough for a dozen notes; a person's own question is 300 (`rundr_automations::text::MESSAGE_MAX`).
pub const MESSAGE_MAX: usize = 4000;

/// The most characters of one note's words in the message.
const NOTE_MAX: usize = 600;

/// Where a note is, from the anchor the message says (`path:12-14`, `path:7` (old), or the file alone for a note whose hunk is gone).
fn place_of(note: &Note, anchor: &rundr_explain::notes::Anchor) -> Place {
    let numbers = anchor.reference.strip_prefix(note.path.as_str()).and_then(|rest| rest.strip_prefix(':')).map(|rest| rest.split_once('-').map_or((rest, rest), |(a, b)| (a, b)));
    let (start, end) = numbers.and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((0, 0));
    Place { path: note.path.clone(), side: if anchor.old { Side::Old } else { Side::New }, start, end, note: Some(note.id.clone()) }
}

impl<V: Views> Change<V> {
    /// The notes of the shown view as the message says them, in the order of the notes list. A note written in a commit's view is stamped in that commit's
    /// session; every other one in this view's own.
    /// What a question about `about` in this view is about, for the send's record: the place and the ids of the diff.
    pub fn ask_seed(&self, about: &rundr_automations::ask::About) -> Seed {
        let (base, head) = self.subject.change.as_ref().map(|c| (c.base.clone(), c.head.clone())).unwrap_or_default();
        Seed { kind: rundr_automations::sendrec::Kind::Ask, source: about.source.clone(), base, head, places: vec![about.place_of()] }
    }

    /// `flying`: the ids of the notes on their way (the caller reads them from what carries them).
    pub fn tell_items(&self, flying: &[String]) -> Vec<Item> {
        let hunk_of = |note: &Note| self.subject.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
        self.listed_notes()
            .into_iter()
            .filter_map(|n| {
                let note = self.writing.notes.get(n)?;
                let hunk = hunk_of(&note);
                let commit = self.writing.notes.foreign_of(n).map(|(sha, _)| sha);
                let anchor = note_anchor(&note, hunk);
                Some(Item {
                    told: Told { id: note.id.clone(), commit },
                    at: place_of(&note, &anchor),
                    place: anchor_text(&anchor),
                    signature: hunk.map(|h| h.section.trim().trim_end_matches('{').trim_end().to_owned()).unwrap_or_default(),
                    body: note.body.clone(),
                    sent: note.told.is_some() && !note.edited_since_told(),
                    flying: flying.contains(&note.id),
                })
            })
            .collect()
    }
}
/// "Sent to Claude Code 2h ago" and " · edited since": what a note's card and the notes list say of a note that went to an agent.
pub fn told_words(note: &Note, now_ms: u64) -> Option<String> {
    let mark = note.told.as_ref()?;
    let then = rundr_explain::forge::parse_time(&mark.at)?;
    Some(format!("Sent to {} {}{}", mark.agent, rundr_kernel::when::ago(then * 1000, now_ms as i64), if note.edited_since_told() { " \u{b7} edited since" } else { "" }))
}
