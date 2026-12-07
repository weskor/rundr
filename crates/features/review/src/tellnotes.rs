//! "Send to agent": the person's notes, as one message typed into the space's agent terminal by the same seam "Ask the agent" uses
//! (`requests::ask`, `Rundr::ask_route`). The rules are Ask's: an explicit act that needs no automation, no Enter (the core presses it), the text copied where nothing can be typed into,
//! never a call to a forge and never a model. **One press sends**: the footers' and the notes popover's button and the command send every note not yet sent and every note written to since it
//! was sent; a note's own `⋯` sends that note alone, whatever its mark says. There is no dialog: the control says where the press goes (`tell`), and a toast says what went.
//!
//! **Where it goes.** One agent: typed into it, or, while it works, queued for when it is idle (the pane's queue lists it, with Send now and Remove). Several: the list "Which agent?",
//! one press on an agent. None: copied. With no note that is unsent or written to since, nothing is sent: a toast says so and that a note's `⋯` sends it again. The notes on their way (typed,
//! held, queued or waiting for the choice of an agent) are not sent again, not even from a note's `⋯`: "on their way" is read when asked, from what carries them (the window's records of a send, and the
//! list of agents the front view holds), never kept in a set of its own. The control's label is carried into the press: a press whose route is not the label's sends nothing. A key the person binds to
//! `change.tell_notes` sends on one stroke: there is no default key and nothing to confirm.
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
//! is not (nothing reached an agent). The stamp is put in every session the space's views reach (the front view's, its commits' and the range's parked under it), so a send that lands while another
//! source is shown stamps the notes of the one it was sent from.
use crate::prelude::*;
use rundr_change::tellnotes::{MESSAGE_MAX, Preview};

use rundr_automations::ask::{Ask, Payload, Told};
use rundr_change::notes::Notes;
use rundr_change::Change;
use rundr_explain::model::TellMark;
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
        // On its way: what the window's records hold (typed, held, queued) and what the list of agents waits with. Nothing else says so.
        let mut flying = self.tell_flying(&space);
        if let Some(Ask::Pick(pending)) = &v.ask {
            flying.extend(pending.payload.told.iter().map(|t| t.id.clone()));
        }
        let mut items = v.tell_items(&flying);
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

    /// The command: the notes go at once, by the seam Ask uses (typed into the agent, queued while it works, copied, or the person picks the agent), wherever the person's keys put it.
    fn change_tell_notes(&mut self, single: Option<usize>, tx: &mut rune::Tx) {
        self.change_tell_notes_as(single, None, tx);
    }

    /// The button, the menu item and the command: the notes go at once. Nothing goes when no note is new. `shown`: where the control said the press goes (`tell::way` when it was drawn); a press whose
    /// route is another now (the agents changed since) sends nothing and says so, and the view draws the new label. The command from the palette has no label (`None`) and routes as it finds.
    fn change_tell_notes_as(&mut self, single: Option<usize>, shown: Option<crate::tell::Way>, tx: &mut rune::Tx) {
        if let (Some(shown), Some(space)) = (shown, self.change_front().map(str::to_owned))
            && shown != crate::tell::way(self, &space)
        {
            return self.toast(TITLE, "This space\u{2019}s agents changed since the button was drawn. Press it again: it says where the notes go now.", false);
        }
        let preview = match self.tell_notes_preview(single) {
            Ok(preview) => preview,
            Err(why) => return self.toast(TITLE, &why, false),
        };
        let draft = preview.draft();
        if draft.included.is_empty() {
            if preview.items.iter().any(|i| i.flying) {
                return self.toast(TITLE, "Those notes are already on their way.", false);
            }
            return self.toast(TITLE, "Every note was sent already. A note\u{2019}s \u{22ef} menu sends it again.", false);
        }
        if draft.left > 0 {
            self.toast(TITLE, &format!("{} did not fit in {MESSAGE_MAX} characters and stay for the next press.", notes(draft.left)), false);
        }
        self.ask_route(&preview.space, draft.text, true, Payload { told: draft.included, seed: Some(draft.seed), now: false }, tx);
    }

    /// Notes that were queued for an agent and never went in (removed from its queue, or expired) are not "sent": the stamp comes off.
    fn tell_unmark(&mut self, space: &str, ids: &[String], now: f64) {
        let Some(v) = self.view_mut(space) else { return };
        for notes in session_notes(v) {
            notes.unmark_told(ids, now);
        }
        refresh_credits(v);
    }

    /// The notes were typed into `agent`: stamped, at once (a note that went must not look unsent because a write was late). Every session the space's views reach is asked, whichever source is in front when
    /// the send lands: a note's stamp is in its own session's `notes.json`, and a session changes only the ids it holds.
    fn tell_mark(&mut self, space: &str, told: &[Told], agent: &str, now: f64) {
        if told.is_empty() {
            return;
        }
        let mark = TellMark { at: store::now_iso(), agent: agent.to_owned() };
        let Some(v) = self.view_mut(space) else { return };
        let ids: Vec<String> = told.iter().map(|t| t.id.clone()).collect();
        for notes in session_notes(v) {
            notes.mark_told(&ids, &mark, now);
        }
        refresh_credits(v);
    }
}

/// The notes of every session a space's views reach: the front view's own and its commits' (the range's view holds those), and the same of the range's view parked under a commit's or the uncommitted changes'.
/// They are handles shared by every view of one session, so the commit's session reached from the range is the commit view's own.
fn session_notes<V>(v: &Change<V>) -> Vec<Notes> {
    [Some(v), v.parked.as_deref()].into_iter().flatten().flat_map(|top| std::iter::once(top.writing.notes.clone()).chain(top.subject.commits.sessions.values().map(|s| s.notes.clone()))).collect()
}

/// The credits of the view and of the range parked under it are made from the notes: they are made again after a stamp.
fn refresh_credits<V: rundr_change::Views>(v: &mut Change<V>) {
    v.refresh_credits();
    if let Some(parked) = v.parked.as_deref_mut() {
        parked.refresh_credits();
    }
}
impl<H: ReviewHost> TellnotesActs for H {}
