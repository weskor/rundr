//! The request's existing discussion in the Change view, read-only: its review threads under the lines they are on in Review (unified and split) and
//! in the Read layout, a mark in the icon column, `]d` and `[d` between them, the header's "N unresolved", and a section of the Overview that lists
//! every one. This file is what it does (the state, where a thread goes, the folds, the jumps, the words); what it looks like is [`super::discussview`];
//! what reads it is `requests::discussion`, and where a thread belongs against the diff is `rundr_explain::discussion::place`.
//!
//! The threads are the forge's and are not trusted: a note's body is drawn as Markdown after `rundr_change::safe::sanitize` has read it (an image is its alt
//! text and address as text, so nothing is fetched; a link that is not `https://` is not a link), and a link that is left opens only through
//! `Rundr::change_open_link`, with its whole address in its tooltip first. Nothing here writes anywhere: no reply, no resolving, no note in
//! `notes.json`, nothing in the export. Coverage is untouched: a thread row is not a line, so reading past it counts for nothing.
//!
//! Threads live on the view of the range (All changes): a commit's view and the uncommitted changes have none of their own.
use super::ext::*;
use rundr_change::discuss::outdated_words;

use rundr_settings::seq::Act;
use rundr_change::rows::{self, Row};
use super::ChangeView;
use crate::state::Rundr;
use rune::Tx;

// ---- the words -------------------------------------------------------------------------------------------------------------------------

// ---- the view's side -------------------------------------------------------------------------------------------------------------------
// ---- the window's side -------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// `change.discussion` with `unresolved`: Review goes to the first thread that waits for an answer, on a line of the diff (the Overview's list
    /// when none is); the Overview goes to its Discussion section.
    pub fn change_discussion_jump(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let in_review = self.changes.get(&id).is_some_and(|v| v.mode == rundr_change::Mode::Review);
        // Review goes to the thread only where the discussion is among the rows: hidden, the list on the Overview is the way to it.
        let first = self.changes.get(&id).and_then(|v| v.all_ref().first_unresolved().filter(|_| v.all_ref().discuss.shown).map(|t| (t, v.on_range())));
        match first {
            Some((t, true)) if in_review => {
                if let Some(v) = self.changes.get_mut(&id) {
                    v.goto_thread(t, tx);
                }
                self.change_remember(tx);
            }
            _ => {
                self.change_mode(rundr_change::Mode::Overview, tx);
                self.overview_goto(&id, rundr_feature_overview::Section::Discussion, tx);
            }
        }
    }

    /// `Enter` on a thread of the Overview that is on a line of the diff: Review, the cursor on it. One that is not says why.
    pub fn change_goto_thread(&mut self, id: &str, t: usize, tx: &mut Tx) {
        let placed = self.changes.get(id).and_then(|v| v.all_ref().discuss.list.get(t)).is_some_and(|e| e.at.is_some());
        if !placed {
            let words = self.changes.get(id).and_then(|v| v.all_ref().discuss.list.get(t)).and_then(|e| e.outdated().map(outdated_words)).unwrap_or("This thread is not on a line of this change.");
            return self.toast("Discussion", words, false, None);
        }
        self.change_mode(rundr_change::Mode::Review, tx);
        // The range's own view: a commit's has none.
        if !self.changes.get(id).is_some_and(ChangeView::on_range)
            && let Err(message) = self.change_pick_source(id, rundr_change::commits::Pick::All, tx)
        {
            return self.toast("Discussion", message, false, None);
        }
        if let Some(v) = self.changes.get_mut(id) {
            if !v.discuss.shown {
                self.toast("Discussion", "The discussion is hidden: space d shows it.", false, None);
                return;
            }
            v.goto_thread(t, tx);
        }
        self.change_remember(tx);
    }

    /// `] d` and `[ d` in Review.
    pub(super) fn change_thread_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> Option<String> {
        let v = self.changes.get_mut(id)?;
        v.jump_thread(act == Act::NextThread, tx).err()
    }

    /// A press on "N replies" or "Hide replies" of thread `t` of the front view.
    pub fn change_thread_replies(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_replies(t);
        }
    }

    /// A press on "Show all" or "Show less" under the first note of thread `t` of the front view.
    pub fn change_thread_whole(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_whole(t);
        }
    }

    /// A press on the fold button of resolved thread `t` of the front view.
    pub fn change_thread_fold(&mut self, t: usize) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.all_mut().discuss_fold(t);
        }
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait DiscussExt {
    /// `] d` and `[ d`: the cursor goes to the next or the previous thread among the rows. Says why when there is none that way.
    fn jump_thread(&mut self, forward: bool, tx: &mut Tx) -> Result<(), String>;
    /// Puts the cursor on thread `t`'s row, unfolding its file, and says whether it is there.
    fn goto_thread(&mut self, t: usize, tx: &mut Tx) -> bool;
}

impl DiscussExt for ChangeView {
    /// `] d` and `[ d`: the cursor goes to the next or the previous thread among the rows. Says why when there is none that way.
    fn jump_thread(&mut self, forward: bool, tx: &mut Tx) -> Result<(), String> {
        if !self.discuss.shown {
            return Err("The discussion is hidden: space d shows it.".to_owned());
        }
        if !self.body.rows.iter().any(|r| matches!(r, Row::Thread { .. })) {
            return Err("No discussion on the lines of this change.".to_owned());
        }
        let to = if forward { rows::next_thread(&self.body.rows, self.nav.cursor) } else { rows::prev_thread(&self.body.rows, self.nav.cursor) };
        if to == self.nav.cursor {
            return Err(if forward { "No more discussion below." } else { "No more discussion above." }.to_owned());
        }
        self.lesson.rail.focus = false;
        self.move_to(to, tx);
        Ok(())
    }

    /// Puts the cursor on thread `t`'s row, unfolding its file, and says whether it is there.
    fn goto_thread(&mut self, t: usize, tx: &mut Tx) -> bool {
        let Some(at) = self.discuss.list.get(t).and_then(|e| e.at) else { return false };
        if !self.discuss.shown {
            return false;
        }
        if !self.goto(at.f as usize, at.h as usize, Some(at.line), tx) {
            return false;
        }
        match self.body.rows.iter().position(|r| matches!(r, Row::Thread { t: n, .. } if *n as usize == t)) {
            Some(row) => {
                self.move_to(row, tx);
                true
            }
            None => false,
        }
    }
}
