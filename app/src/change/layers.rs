//! What sits over the diff or instead of it besides the composer: the panels (the list of notes, the repository grep, the
//! closing summary), and the way `Escape` and `q` peel them off one at a time; with nothing left to peel `q` closes the view's tab and
//! `Escape` does nothing. The keys the panels take are routed here first (`Rundr::change_layer_act`); everything else is the diff's.

use super::keys::Act;
use super::{ChangeView, index_file};
use crate::state::Rundr;
use rune::Tx;
use rundr_explain::coverage::{ClosingSummary, LookEntry, Standing, closing_summary, hunk_standings};
use rundr_explain::model::Note;
use rundr_explain::notes::{anchor_text, note_anchor, order_notes};
use rundr_explain::store;

/// The panel in front of the diff, if there is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    /// `space n`: every note; `active` is the row the keys are on, in the order of [`ChangeView::listed_notes`].
    Notes { active: usize },
    /// `space g`: the repository search (its state is [`ChangeView::grep`]).
    Grep,
    /// `space e`: the closing summary; `active` is the hunk the keys are on, in [`ChangeView::summary`]'s list.
    Summary { active: usize },
}

impl Panel {
    /// Whether the panel is a list the view's own keys move in (`j`, `k`, `Enter`), as opposed to one with an input.
    pub fn is_list(self) -> bool {
        matches!(self, Panel::Notes { .. } | Panel::Summary { .. })
    }
}

/// One line of the closing summary's lists: a hunk and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryHunk {
    pub standing: Standing,
    /// The kit's file and the hunk in it, which `goto` takes.
    pub f: usize,
    pub h: usize,
    pub path: String,
    pub title: String,
}

/// What the closing summary panel shows: the figures and the hunks they count, grouped by where they stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub figures: ClosingSummary,
    /// Reviewed, then scrolled past, then pending, each in diff order.
    pub hunks: Vec<SummaryHunk>,
    /// The steps of the walkthrough that ask for a close look, not read yet first.
    pub looks: Vec<LookEntry>,
}

impl ChangeView {
    /// Whether keys go to the diff: no search input, composer or grep input has them.
    pub fn keys_free(&self) -> bool {
        !self.search.open && self.compose.is_none() && self.panel != Panel::Grep && !self.ask_typing()
    }

    /// Whether something covers the diff, so what is in its rows is not being read.
    pub fn covered(&self) -> bool {
        self.compose.is_some() || self.panel != Panel::None || self.buffer.is_some()
    }

    /// Lets go of everything that sits over the diff (the view closed, or its space was left).
    pub fn reset_layers(&mut self) {
        self.panel = Panel::None;
        self.ask = None;
        self.selection = None;
        self.compose_cancel();
        if self.buffer.is_some() {
            self.leave_buffer();
        }
    }

    /// The notes in the order the list and the export read them: by file, hunk and line; those whose hunk is no longer in the
    /// diff come last. Indices into the view's notes.
    pub fn listed_notes(&self) -> Vec<usize> {
        let all = self.notes.all();
        let Some(index) = &self.index else { return (0..all.len()).collect() };
        let ordered = order_notes(index, &all);
        let position = |note: &Note| all.iter().position(|n| n.id == note.id);
        ordered.placed.iter().map(|p| p.note).chain(ordered.unanchored.iter().copied()).filter_map(position).collect()
    }

    /// Where note `n` is, as the export says it (`src/app.rs:12-14`), and its body.
    pub fn note_line(&self, n: usize) -> Option<(String, String)> {
        let note = self.notes.get(n)?;
        let hunk = self.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
        Some((anchor_text(&note_anchor(&note, hunk)), note.body.clone()))
    }

    /// Whether note `n`'s hunk is no longer in the diff (a refresh moved the range, or the code was rewritten): the notes list and the
    /// export say so. A note written in a commit's view that has no line here is not "unanchored": it is listed under its commit
    /// ([`ChangeView::note_origin`]).
    pub fn note_unanchored(&self, n: usize) -> bool {
        if self.notes.foreign_of(n).is_some() {
            return false;
        }
        let (Some(note), Some(index)) = (self.notes.get(n), self.index.as_ref()) else { return false };
        !index.files.iter().any(|f| f.hunks.iter().any(|h| h.id == note.hunk_id))
    }

    /// What the notes list says of a note written in a commit's view: "commit 1a2b3c4" where it is on a line of this diff, "From commit
    /// 1a2b3c4" where it has none.
    pub fn note_origin(&self, n: usize) -> Option<String> {
        let (sha, mapped) = self.notes.foreign_of(n)?;
        let short = super::commits::short(&sha);
        Some(if mapped { format!("commit {short}") } else { format!("From commit {short}") })
    }

    /// The summary of the change as it stands.
    pub fn summary(&self) -> Option<Summary> {
        let index = self.index.as_ref()?;
        // Its notes are the ones the view shows: those written here and those written in the commits.
        let figures = ClosingSummary { notes: self.notes.count() as u32, ..closing_summary(index, &self.cover.file(), &self.notes.file(), &self.cover.excluded()) };
        let mut hunks: Vec<SummaryHunk> = hunk_standings(index, &self.cover.file(), &self.cover.excluded())
            .into_iter()
            .filter_map(|(fi, hi, standing)| {
                let file = index.files.get(fi)?;
                let f = self.diff.file_index(&file.path)?;
                // The kit's file has the same hunks, or the index would not have been matched to it.
                index_file(&self.index, &self.file_map, f)?;
                Some(SummaryHunk { standing, f, h: hi, path: file.path.clone(), title: self.hunk_title(f, hi) })
            })
            .collect();
        let rank = |s: Standing| match s {
            Standing::Viewed => 0,
            Standing::Seen => 1,
            Standing::NotSeen => 2,
        };
        hunks.sort_by_key(|h| rank(h.standing));
        // The look-closely steps, the ones not done yet first (the walkthrough's order within each).
        let mut looks = self.looks();
        looks.sort_by_key(|l| l.done);
        Some(Summary { figures, hunks, looks })
    }

    /// Every file that counts is viewed: the footer offers the summary.
    pub fn all_viewed(&self) -> bool {
        let t = self.total();
        t.files_total > 0 && t.files_viewed == t.files_total
    }

    /// Looks at whether every file that counts is viewed now, once the view's reading has been looked at: the footer's offer of the
    /// summary appears when the last one has just been viewed, and goes when one stops being so. A change that is already
    /// viewed when it is first looked at offers nothing.
    pub fn watch_offer(&mut self) {
        // The summary is about All changes, so a commit that is viewed through, and the uncommitted changes, offer nothing.
        let now = self.all_viewed() && self.on_range();
        if now && self.was_read == Some(false) {
            self.offer = true;
        }
        if !now {
            self.offer = false;
        }
        self.was_read = Some(now);
    }

    /// Moves the cursor to line `line` of hunk `h` of file `f` (the hunk's own row with none), unfolding the file when it is folded, opening the
    /// bar of a whitespace-only hunk a line of it is asked for in (see [`ChangeView::reveal`]) and leaving the file buffer when it is open. False
    /// when the rows have no such place.
    pub fn goto(&mut self, f: usize, h: usize, line: Option<u32>, tx: &mut Tx) -> bool {
        if self.buffer.is_some() {
            self.leave_buffer();
        }
        let Some(at) = self.reveal(f, h, line) else { return false };
        self.rail.focus = false;
        self.move_to(at, tx);
        true
    }
}

// ---- the window's side -------------------------------------------------------------------------------------------------

impl Rundr {
    /// The keys the layers take before the diff does (`true`: this one was taken): opening the panels, the notes and the
    /// selection, what a panel does with `j`, `k` and `Enter`, the file buffer's own motions, a selection's `j` and `k`.
    pub(super) fn change_layer_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        match act {
            Act::OpenNotes => return self.change_open_notes(id, tx),
            Act::OpenFiles => return self.change_open_files(id),
            Act::OpenCommits => return self.change_open_commits(id),
            Act::NextCommit | Act::PrevCommit => {
                self.change_step_commit(act == Act::NextCommit, tx);
                return true;
            }
            Act::OpenGrep => return self.change_open_grep(id, tx),
            Act::OpenSummary => return self.change_open_summary(id, tx),
            Act::TreeToggle | Act::TreeFocus => return self.change_tree_act(id, act, tx),
            Act::ToggleWhitespace | Act::ToggleTests | Act::ToggleWrap | Act::CycleStyle | Act::ToggleLayout | Act::ToggleDiscussion => return self.change_option_act(act, tx),
            Act::NextThread | Act::PrevThread => {
                if let Some(message) = self.change_thread_act(id, act, tx) {
                    self.toast("Discussion", message, false, None);
                }
                return true;
            }
            Act::ScrollRight | Act::ScrollLeft => {
                self.change_scroll_x(act == Act::ScrollRight, tx);
                return true;
            }
            _ => {}
        }
        if self.change_note_act(id, act, tx) {
            return true;
        }
        let Some(v) = self.changes.get_mut(id) else { return false };
        let (list, buffer) = (v.panel.is_list(), v.buffer.is_some());
        if !list && !buffer {
            // A selection: `j` and `k` stretch it, and any other key lets it go.
            if v.selection.is_some() && !matches!(act, Act::Down | Act::Up) {
                v.selection = None;
            }
            if v.selection.is_some() {
                v.select_move(act == Act::Down, tx);
                return true;
            }
            return false;
        }
        // A list panel or the file buffer: the keys move in it, and nothing reaches the diff behind it.
        if list { self.change_panel_list_act(id, act, tx) } else { self.change_buffer_act(id, act, tx) }
    }

    /// `j`, `k` and `Enter` in the list of notes or the summary. Every other key is the panel's too: none reaches the diff.
    fn change_panel_list_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        let Some(v) = self.changes.get_mut(id) else { return true };
        let (summary, active) = match v.panel {
            Panel::Notes { active } => (false, active),
            Panel::Summary { active } => (true, active),
            _ => return false,
        };
        // The `next` view's summary is three or four rows, each of which goes to what of it is not read yet (`next::summary`).
        if summary && v.next.on {
            let len = super::next::summary::rows(v).len();
            let current = active.min(len.saturating_sub(1));
            let moved = match act {
                Act::Down => Some((current + 1).min(len.saturating_sub(1))),
                Act::Up => Some(current.saturating_sub(1)),
                Act::Top => Some(0),
                Act::Bottom => Some(len.saturating_sub(1)),
                _ => None,
            };
            if let Some(to) = moved {
                v.panel = Panel::Summary { active: to };
            } else if act == Act::Activate {
                self.next_summary_go(id, current, tx);
            }
            return true;
        }
        let (notes, summary_rows) = (v.listed_notes(), v.summary());
        // The summary has one cursor over its rows as drawn: the look-closely steps, then the hunks.
        let (looks, hunks) = summary_rows.map_or_else(|| (Vec::new(), Vec::new()), |s| (s.looks, s.hunks));
        let len = if summary { looks.len() + hunks.len() } else { notes.len() };
        let current = active.min(len.saturating_sub(1));
        let moved = match act {
            Act::Down => Some((current + 1).min(len.saturating_sub(1))),
            Act::Up => Some(current.saturating_sub(1)),
            Act::Top => Some(0),
            Act::Bottom => Some(len.saturating_sub(1)),
            _ => None,
        };
        if let Some(to) = moved {
            v.panel = if summary { Panel::Summary { active: to } } else { Panel::Notes { active: to } };
            tx.scroll_into_view(if summary { super::panels::summary_row_key(to, &looks) } else { super::panels::notes_row_key(to) });
            return true;
        }
        if act == Act::Activate {
            if summary {
                if let Some(l) = looks.get(current) {
                    self.change_jump_step(l.step, tx);
                } else if let Some(h) = hunks.get(current - looks.len()) {
                    v.panel = Panel::None;
                    v.goto(h.f, h.h, None, tx);
                    self.change_remember(tx);
                }
            } else if let Some(n) = notes.get(current).copied() {
                self.change_jump_note(id, n, tx);
            }
        }
        true
    }

    /// `Escape`: takes off the innermost thing: the file picker, the composer, a panel, the file buffer, the selection, the search.
    /// False when there was none; the view stays whatever the answer.
    pub fn change_peel(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if self.change_picker.is_open() || self.change_commits.is_open() {
            self.change_picker.close();
            self.change_commits.close();
            return true;
        }
        if self.changes.get(&id).is_some_and(|v| v.ask.is_some()) {
            self.change_ask_cancel(tx);
            return true;
        }
        let Some(v) = self.changes.get_mut(&id) else { return false };
        if v.compose.is_some() {
            self.change_compose_cancel(tx);
        } else if v.panel != Panel::None {
            v.panel = Panel::None;
            tx.blur();
        } else if v.buffer.is_some() {
            v.leave_buffer();
            self.change_remember(tx);
        } else if v.selection.is_some() {
            v.selection = None;
        } else if v.search.open {
            self.change_search_cancel(tx);
        } else if v.mode == super::Mode::Overview && v.overview.cursor.is_some() {
            // The cursor on a check or a commit lets go, and `j` and `k` scroll the page again.
            v.overview.cursor = None;
        } else {
            return false;
        }
        true
    }

    /// `q`: what `Escape` takes off goes first; with none of it left, the view's tab closes.
    pub fn change_back(&mut self, tx: &mut Tx) {
        if !self.change_peel(tx) {
            self.close_change(tx);
        }
    }

    /// `space n`: the list of notes, on the note the cursor is on or the first.
    pub(super) fn change_open_notes(&mut self, id: &str, tx: &mut Tx) -> bool {
        self.change_picker.close();
        self.change_commits.close();
        if let Some(v) = self.changes.get_mut(id) {
            v.compose_cancel();
            let listed = v.listed_notes();
            let active = v.note_at_cursor().and_then(|n| listed.iter().position(|m| *m == n)).unwrap_or(0);
            v.panel = Panel::Notes { active };
        }
        self.change_send_wants(id);
        tx.focus("notes-list", false);
        true
    }

    /// `space e` and the command `change.summary`: the closing summary, which is about All changes: a commit's view, or the uncommitted changes', goes back
    /// to it first.
    pub fn change_open_summary(&mut self, id: &str, tx: &mut Tx) -> bool {
        self.change_picker.close();
        self.change_commits.close();
        if self.changes.get(id).is_some_and(|v| !v.on_range()) {
            self.change_leave_commit(id, tx);
        }
        if let Some(v) = self.changes.get_mut(id) {
            v.compose_cancel();
            v.offer = false;
            v.panel = Panel::Summary { active: 0 };
        }
        self.change_send_wants(id);
        tx.focus("summary-list", false);
        true
    }

    /// A panel's close button, Escape, a press outside.
    pub fn change_panel_close(&mut self) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.panel = Panel::None;
        }
    }

    /// Enter on a note in the list, or a press on it: the cursor goes to the note's line, its file unfolded.
    pub fn change_jump_note(&mut self, id: &str, n: usize, tx: &mut Tx) {
        // A note written in a commit that has no line in this diff (the line was rewritten later, or it was on a removed line): the commit's view.
        if let Some((sha, false)) = self.changes.get(id).and_then(|v| v.notes.foreign_of(n)) {
            if let Some(v) = self.changes.get_mut(id) {
                v.panel = Panel::None;
            }
            if let Err(message) = self.change_pick_source(id, super::commits::Pick::Commit(sha), tx) {
                self.toast("Notes", message, false, None);
            }
            return;
        }
        let Some(v) = self.changes.get_mut(id) else { return };
        let Some(target) = v.note_target_of(n) else {
            return self.toast("Notes", "That note's hunk is no longer in this diff.", false, None);
        };
        let (f, h) = target.hunk();
        let line = match target {
            super::note::Target::Lines { start, .. } => Some(start),
            super::note::Target::Hunk { .. } => None,
        };
        v.panel = Panel::None;
        v.goto(f as usize, h as usize, line, tx);
        self.change_remember(tx);
    }

    /// A press on a hunk of the summary: the cursor goes there.
    pub fn change_jump_hunk(&mut self, f: usize, h: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.changes.get_mut(&id) {
            v.panel = Panel::None;
            v.goto(f, h, None, tx);
        }
        self.change_remember(tx);
    }

    /// "Export notes": `notes.md` in the session's folder (written atomically), the same text on the clipboard, and the path
    /// in a toast. Nothing goes anywhere else.
    pub fn change_export(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let looks = v.looks();
        let stale = v.all_ref().walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note);
        let (Some(change), Some(index)) = (v.change.as_ref(), v.index.as_ref()) else { return };
        let markdown = rundr_explain::notes::notes_to_markdown_with_walkthrough(change, index, &v.notes.file(), &looks, &v.notes.foreign(), stale.as_deref());
        let Some(dir) = v.notes.dir() else {
            return self.toast("Could not export the notes", "This change has no session folder to write into.", true, None);
        };
        // What was written but not saved yet goes with it: the export and notes.json say the same.
        let flushed = v.notes.flush();
        let path = dir.join("notes.md");
        match flushed.map_err(|e| e.to_string()).and_then(|()| store::write_atomic(&path, markdown.as_bytes()).map_err(|e| e.to_string())) {
            Ok(()) => {
                tx.copy(markdown);
                self.toast("Notes exported", format!("{} \u{b7} copied", path.display()), false, None);
            }
            Err(message) => self.toast("Could not export the notes", message, true, None),
        }
    }
}
