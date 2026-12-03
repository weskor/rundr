use rundr_explain::model::Note;
use rundr_explain::notes::{anchor_text, note_anchor};
use crate::{Change, Views};
use rundr_automations::ask::Told;

/// A note as the message says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub told: Told,
    /// `src/a.rs:12-14`, or `src/a.rs:12-14 (old)`.
    pub place: String,
    /// The hunk's signature (`fn parse`), or empty.
    pub signature: String,
    pub body: String,
    /// It was sent to an agent and has not been written to since.
    pub sent: bool,
}

/// What the preview shows and what is typed: the notes the message holds, in order, and what it leaves out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub space: String,
    /// What the notes are about, as Ask says it: "all changes", "commit 1a2b3c4", "uncommitted".
    pub source: String,
    pub items: Vec<Item>,
    /// Sent notes go again.
    pub again: bool,
    /// One note, sent from its `⋯`: it goes whatever its mark says.
    pub single: bool,
}

/// The message made of a preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    /// The notes in it.
    pub included: Vec<Told>,
    /// Notes that did not fit in [`MESSAGE_MAX`].
    pub left: usize,
    /// Notes already sent and left out.
    pub skipped: usize,
}

impl Preview {
    /// The notes this send would hold, before the length is looked at.
    fn chosen(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| self.again || self.single || !i.sent)
    }

    /// Notes already sent that this send leaves out (and the person may include).
    pub fn sent_count(&self) -> usize {
        if self.single { 0 } else { self.items.iter().filter(|i| i.sent).count() }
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
        let skipped = self.items.len() - chosen.len();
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
        Draft { text, left: chosen.len() - included.len(), included, skipped }
    }
}

/// The longest message, in characters. Long enough for a dozen notes; a person's own question is 300 (`rundr_automations::text::MESSAGE_MAX`).
pub const MESSAGE_MAX: usize = 4000;

/// The most characters of one note's words in the message.
const NOTE_MAX: usize = 600;

impl<V: Views> Change<V> {
    /// The notes of the shown view as the message says them, in the order of the notes list. A note written in a commit's view is stamped in that commit's
    /// session; every other one in this view's own.
    pub fn tell_items(&self) -> Vec<Item> {
        let hunk_of = |note: &Note| self.subject.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
        self.listed_notes()
            .into_iter()
            .filter_map(|n| {
                let note = self.writing.notes.get(n)?;
                let hunk = hunk_of(&note);
                let commit = self.writing.notes.foreign_of(n).map(|(sha, _)| sha);
                Some(Item {
                    told: Told { id: note.id.clone(), commit },
                    place: anchor_text(&note_anchor(&note, hunk)),
                    signature: hunk.map(|h| h.section.trim().trim_end_matches('{').trim_end().to_owned()).unwrap_or_default(),
                    body: note.body.clone(),
                    sent: note.told.is_some() && !note.edited_since_told(),
                })
            })
            .collect()
    }
}
/// "Sent to Claude Code 2h ago" and " · edited since": what a note's card and the notes list say of a note that went to an agent.
pub fn told_words(note: &Note, now_ms: u64) -> Option<String> {
    let mark = note.told.as_ref()?;
    let then = rundr_explain::forge::parse_time(&mark.at)?;
    Some(format!("Sent to {} {}{}", mark.agent, crate::safe::ago(now_ms, then), if note.edited_since_told() { " \u{b7} edited since" } else { "" }))
}
