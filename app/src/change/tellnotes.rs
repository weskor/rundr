//! "Send notes to the agent": the person's notes, as one message typed into the space's agent terminal by the same seam "Ask the agent" uses
//! (`requests::ask`, `Rundr::ask_route`). The rules are Ask's: an explicit act, never needing the space's "Tell the agent" switch (which stays about the
//! watcher's automatic lines), no Enter unless the space's "Press Enter after it" is on, the text copied where nothing can be typed into, never a call to a
//! forge and never a model. Nothing is sent before a preview shows the exact text and its button is pressed.
//!
//! **The message** is one line of plain text (`tell::clean`: a line break typed into a terminal would submit the line it ends):
//!
//! ```text
//! [rundr] 3 review notes on all changes: 1) src/a.rs:12-14 (in fn parse): why is this trimmed; 2) src/b.rs:5: rename this; 3) …
//! ```
//!
//! each note as `path:line(s)` (the numbers the diff shows, `(old)` after a range on removed lines), the hunk's signature where it has one, and the
//! note's words. At most [`MESSAGE_MAX`] characters: the notes that do not fit are left for another send and the preview says how many. A note that
//! was sent and not written to since is left out unless the person includes it; one written to since goes again by itself. A note sent from its own `⋯` goes
//! alone, whatever its mark says.
//!
//! **The mark.** A note that was typed into a terminal is stamped `told` (when, and which agent), in its session's `notes.json`; one that was only copied
//! is not (nothing reached an agent). The notes written in a commit's view are stamped in that commit's session, as sending a review does.

use super::ChangeView;
use crate::requests::tell;
use crate::state::Rundr;
use rundr_explain::model::{Note, Sha, TellMark};
use rundr_explain::notes::{anchor_text, note_anchor};
use rundr_explain::store;

/// The longest message, in characters. Long enough for a dozen notes; a person's own question is 300 (`tell::MESSAGE_MAX`).
pub const MESSAGE_MAX: usize = 4000;
/// The most characters of one note's words in the message.
const NOTE_MAX: usize = 600;
/// What the toast says was copied where the message could not be typed.
pub const COPIED: &str = "notes copied";

/// A note to stamp once it was typed: its id, and the commit whose session holds it (none: the shown view's own).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub id: String,
    pub commit: Option<Sha>,
}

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
            part.push_str(&format!(": {}", tell::clean(&item.body, NOTE_MAX)));
            parts.push(part);
            if self.render(&parts).chars().count() > MESSAGE_MAX && !included.is_empty() {
                parts.pop();
                break;
            }
            included.push(item.told.clone());
        }
        let text = if parts.is_empty() { String::new() } else { tell::clean(&self.render(&parts), MESSAGE_MAX) };
        Draft { text, left: chosen.len() - included.len(), included, skipped }
    }
}

impl ChangeView {
    /// The notes of the shown view as the message says them, in the order of the notes list. A note written in a commit's view is stamped in that commit's
    /// session; every other one in this view's own.
    pub fn tell_items(&self) -> Vec<Item> {
        let hunk_of = |note: &Note| self.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
        self.listed_notes()
            .into_iter()
            .filter_map(|n| {
                let note = self.notes.get(n)?;
                let hunk = hunk_of(&note);
                let commit = self.notes.foreign_of(n).map(|(sha, _)| sha);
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
    Some(format!("Sent to {} {}{}", mark.agent, super::overview::ago(now_ms, then), if note.edited_since_told() { " \u{b7} edited since" } else { "" }))
}

impl Rundr {
    /// The preview for the front view's notes (`change.tell_notes`; `single`: one note's number, from its `⋯`), or why there is none. When every note was
    /// sent already it opens with them included, so there is something to see and to decide.
    pub fn tell_notes_preview(&self, single: Option<usize>) -> Result<Preview, String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let v = self.changes.get(&space).ok_or("the change is not loaded yet")?;
        let mut items = v.tell_items();
        if let Some(n) = single {
            let id = v.notes.get(n).map(|note| note.id.clone()).ok_or("that note is not there")?;
            items.retain(|i| i.told.id == id);
        }
        if items.is_empty() {
            return Err("there are no notes to send: press c on a line to write one".into());
        }
        let mut preview = Preview { space, source: v.source_words(), items, again: false, single: single.is_some() };
        preview.again = preview.draft().included.is_empty();
        Ok(preview)
    }

    /// Opens the preview of "Send notes to the agent": the exact text, where it goes, and the buttons. Nothing is typed.
    pub fn change_tell_notes_open(&mut self, single: Option<usize>) -> Result<(), String> {
        let preview = self.tell_notes_preview(single)?;
        self.overlays.retain(|o| !matches!(o, crate::state::Overlay::TellNotes(_)));
        self.open_overlay(crate::state::Overlay::TellNotes(Box::new(preview)));
        Ok(())
    }

    /// The preview's "Include the notes already sent" box.
    pub fn change_tell_notes_again(&mut self, again: bool) {
        if let Some(crate::state::Overlay::TellNotes(p)) = self.overlays.last_mut() {
            p.again = again;
        }
    }

    /// The preview's close: nothing is sent.
    pub fn change_tell_notes_close(&mut self) {
        self.overlays.retain(|o| !matches!(o, crate::state::Overlay::TellNotes(_)));
    }

    /// The preview's one filled button: the message is typed into the space's agent (or copied, or the person picks the agent), by the seam Ask uses.
    pub fn change_tell_notes_send(&mut self, tx: &mut rune::Tx) {
        let Some(crate::state::Overlay::TellNotes(p)) = self.overlays.iter().rev().find(|o| matches!(o, crate::state::Overlay::TellNotes(_))) else { return };
        let (space, draft) = (p.space.clone(), p.draft());
        self.change_tell_notes_close();
        if draft.text.is_empty() {
            return;
        }
        self.ask_route(&space, draft.text, true, draft.included, tx);
    }

    /// The notes were typed into `agent`: stamped, at once (a note that went must not look unsent because a write was late).
    pub fn tell_mark(&mut self, space: &str, told: &[Told], agent: &str, now: f64) {
        if told.is_empty() {
            return;
        }
        let mark = TellMark { at: store::now_iso(), agent: agent.to_owned() };
        let Some(v) = self.changes.get_mut(space) else { return };
        let own: Vec<String> = told.iter().filter(|t| t.commit.is_none()).map(|t| t.id.clone()).collect();
        v.notes.mark_told(&own, &mark, now);
        let commits: Vec<Sha> = v.commits.sessions.keys().cloned().collect();
        for sha in commits {
            let mine: Vec<String> = told.iter().filter(|t| t.commit.as_ref() == Some(&sha)).map(|t| t.id.clone()).collect();
            if let Some(session) = v.commits.sessions.get(&sha).filter(|_| !mine.is_empty()) {
                session.notes.mark_told(&mine, &mark, now);
            }
        }
        v.refresh_credits();
    }
}
