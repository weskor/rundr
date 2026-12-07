//! "Send to agent": the person's notes, as one message typed into the space's agent terminal by the same seam "Ask the agent" uses
//! (`requests::ask`, `Rundr::ask_route`). The rules are Ask's: an explicit act that needs no automation, no Enter (the core presses it), the text copied where nothing can be typed into,
//! never a call to a forge and never a model. **One press sends**: the footers' and the notes popover's button and the command send every note not yet sent and every note written to since it
//! was sent; a note's own `⋯` sends that note alone, whatever its mark says. There is no dialog: the control says where the press goes (`tell`), and a toast says what went.
//!
//! **Where it goes.** One agent: typed into it, or, while it works, queued for when it is idle (the pane's queue lists it, with Send now and Remove). Several: the list "Which agent?",
//! one press on an agent. None: copied. With no note that is unsent or written to since, nothing is sent: a toast says so and that a note's `⋯` sends it again. The notes on their way (typed,
//! queued or waiting for the choice of an agent) count as sent, so a second press never sends them twice.
//!
//! **The message** is one line of plain text (`rundr_automations::text::clean`: a line break typed into a terminal would submit the line it ends):
//!
//! ```text
//! [rundr] 3 review notes on all changes: 1) src/a.rs:12-14 (in fn parse): why is this trimmed; 2) src/b.rs:5: rename this; 3) …
//! ```
//!
//! each note as `path:line(s)` (the numbers the diff shows, `(old)` after a range on removed lines), the hunk's signature where it has one, and the
//! note's words. At most [`MESSAGE_MAX`] characters: the notes that do not fit stay for the next press, and the toast says how many.
//!
//! **The mark.** A note that was typed into a terminal (or queued) is stamped `told` (when, and which agent), in its session's `notes.json`; one that was only copied
//! is not (nothing reached an agent). The notes written in a commit's view are stamped in that commit's session, as sending a review does.
use crate::prelude::*;
use rundr_change::tellnotes::{MESSAGE_MAX, Preview};

use rundr_automations::ask::{Payload, Told};
use rundr_explain::model::{Sha, TellMark};
use rundr_explain::store;

/// The title of the toasts of this send.
const TITLE: &str = "Send to agent";

/// "1 note" or "3 notes".
pub fn notes(n: usize) -> String {
    if n == 1 { "1 note".to_owned() } else { format!("{n} notes") }
}

/// What the toast says was copied where the notes could not be typed.
pub fn copied(n: usize) -> String {
    format!("{} copied", notes(n))
}

/// The title of a toast about a send: "3 notes sent to omp" for the notes of `told`, "Sent to omp" for any other text (`verb`: "sent to", "queued for").
pub fn went(told: usize, verb: &str, whom: &str) -> String {
    if told > 0 {
        return format!("{} {verb} {whom}", notes(told));
    }
    let mut verb = verb.to_owned();
    verb[..1].make_ascii_uppercase();
    format!("{verb} {whom}")
}

pub trait TellnotesActs: ReviewHost {
    /// The message of the front view's notes (`change.tell_notes`; `single`: one note's number, from its `⋯`), or why there is none.
    fn tell_notes_preview(&self, single: Option<usize>) -> Result<Preview, String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        let v = self.view(&space).ok_or("the change is not loaded yet")?;
        let mut items = v.tell_items();
        if let Some(n) = single {
            let id = v.writing.notes.get(n).map(|note| note.id.clone()).ok_or("that note is not there")?;
            items.retain(|i| i.told.id == id);
        }
        if items.is_empty() {
            return Err("there are no notes to send: press c on a line to write one".into());
        }
        let (base, head) = v.subject.change.as_ref().map(|c| (c.base.clone(), c.head.clone())).unwrap_or_default();
        Ok(Preview { space, source: v.source_words(), items, single: single.is_some(), base, head })
    }

    /// The button, the menu item and the command: the notes go at once, by the seam Ask uses (typed into the agent, queued while it works, copied, or the person picks the agent).
    /// Nothing goes when no note is new.
    fn change_tell_notes(&mut self, single: Option<usize>, tx: &mut rune::Tx) {
        let preview = match self.tell_notes_preview(single) {
            Ok(preview) => preview,
            Err(why) => return self.toast(TITLE, &why, false),
        };
        let draft = preview.draft();
        if draft.included.is_empty() {
            return self.toast(TITLE, "Every note was sent already. A note\u{2019}s \u{22ef} menu sends it again.", false);
        }
        if draft.left > 0 {
            self.toast(TITLE, &format!("{} did not fit in {MESSAGE_MAX} characters and stay for the next press.", notes(draft.left)), false);
        }
        if let Some(v) = self.view_mut(&preview.space) {
            v.told_flying.extend(draft.included.iter().map(|t| t.id.clone()));
        }
        self.ask_route(&preview.space, draft.text, true, Payload { told: draft.included, seed: Some(draft.seed), now: false }, tx);
    }

    /// The notes of `told` are no longer on their way: they were typed (and stamped), queued, copied instead, or the send was given up.
    fn tell_release(&mut self, space: &str, told: &[Told]) {
        if let Some(v) = self.view_mut(space) {
            for t in told {
                v.told_flying.remove(&t.id);
            }
        }
    }

    /// Notes that were queued for an agent and never went in (removed from its queue, or expired) are not "sent": the stamp comes off.
    fn tell_unmark(&mut self, space: &str, ids: &[String], now: f64) {
        let Some(v) = self.view_mut(space) else { return };
        v.writing.notes.unmark_told(ids, now);
        let sessions: Vec<_> = v.subject.commits.sessions.values().collect();
        for session in sessions {
            session.notes.unmark_told(ids, now);
        }
        v.refresh_credits();
    }

    /// The notes were typed into `agent`: stamped, at once (a note that went must not look unsent because a write was late).
    fn tell_mark(&mut self, space: &str, told: &[Told], agent: &str, now: f64) {
        self.tell_release(space, told);
        if told.is_empty() {
            return;
        }
        let mark = TellMark { at: store::now_iso(), agent: agent.to_owned() };
        let Some(v) = self.view_mut(space) else { return };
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
impl<H: ReviewHost> TellnotesActs for H {}
