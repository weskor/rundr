//! "Send notes to the agent": the person's notes, as one message typed into the space's agent terminal by the same seam "Ask the agent" uses
//! (`requests::ask`, `Rundr::ask_route`). The rules are Ask's: an explicit act that needs no automation, no Enter (you press it), the text copied where nothing can be typed into, never a call to a
//! forge and never a model. Nothing is sent before a preview shows the exact text and its button is pressed.
//!
//! **The message** is one line of plain text (`rundr_automations::text::clean`: a line break typed into a terminal would submit the line it ends):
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
use rundr_change::tellnotes::Preview;

use rundr_automations::ask::Told;
use crate::state::Rundr;
use rundr_explain::model::{Sha, TellMark};
use rundr_explain::store;

/// What the toast says was copied where the message could not be typed.
pub const COPIED: &str = "notes copied";

impl Rundr {
    /// The preview for the front view's notes (`change.tell_notes`; `single`: one note's number, from its `⋯`), or why there is none. When every note was
    /// sent already it opens with them included, so there is something to see and to decide.
    pub fn tell_notes_preview(&self, single: Option<usize>) -> Result<Preview, String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let v = self.changes.get(&space).ok_or("the change is not loaded yet")?;
        let mut items = v.tell_items();
        if let Some(n) = single {
            let id = v.writing.notes.get(n).map(|note| note.id.clone()).ok_or("that note is not there")?;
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
        // A second preview takes the first one's place (`overlay::machine`).
        self.open_overlay(crate::state::Overlay::TellNotes(Box::new(preview)));
        Ok(())
    }

    /// The preview's "Include the notes already sent" box.
    pub fn change_tell_notes_again(&mut self, again: bool) {
        if let Some(p) = self.overlays.tell_notes_mut() {
            p.again = again;
        }
    }

    /// The preview's close: nothing is sent.
    pub fn change_tell_notes_close(&mut self) {
        self.cancel_overlay(crate::overlay::machine::Kind::TellNotes);
    }

    /// The preview's one filled button: the message is typed into the space's agent (or copied, or the person picks the agent), by the seam Ask uses.
    pub fn change_tell_notes_send(&mut self, tx: &mut rune::Tx) {
        let Some(crate::state::Overlay::TellNotes(p)) = self.overlays.iter().rev().find(|o| matches!(o, crate::state::Overlay::TellNotes(_))) else { return };
        let (space, draft) = (p.space.clone(), p.draft());
        self.finish_overlay(crate::overlay::machine::Kind::TellNotes);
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
        v.writing.notes.mark_told(&own, &mark, now);
        let commits: Vec<Sha> = v.subject.commits.sessions.keys().cloned().collect();
        for sha in commits {
            let mine: Vec<String> = told.iter().filter(|t| t.commit.as_ref() == Some(&sha)).map(|t| t.id.clone()).collect();
            if let Some(session) = v.subject.commits.sessions.get(&sha).filter(|_| !mine.is_empty()) {
                session.notes.mark_told(&mine, &mark, now);
            }
        }
        v.refresh_credits();
    }
}
