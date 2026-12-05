//! What sits over the diff or instead of it besides the composer: the panels (the list of notes, the repository grep, the
//! closing summary), and the way `Escape` and `q` peel them off one at a time; with nothing left to peel `q` closes the view's tab and
//! `Escape` does nothing. The keys the panels take are routed here first (`Rundr::change_layer_act`); everything else is the diff's.
use crate::prelude::*;
use rundr_change::layers::Panel;

use rundr_settings::seq::Act;
use rune::Tx;
use rundr_explain::store;
// ---- the window's side -------------------------------------------------------------------------------------------------

pub trait LayersActs: ReviewHost {
    /// The keys the layers take before the diff does (`true`: this one was taken): opening the panels, the notes and the
    /// selection, what a panel does with `j`, `k` and `Enter`, the file buffer's own motions, a selection's `j` and `k`.
    fn change_layer_act(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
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
            Act::ToggleWhitespace | Act::ToggleTests | Act::ToggleWrap | Act::ToggleLayout | Act::ToggleDiscussion => return self.change_option_act(act, tx),
            Act::NextThread | Act::PrevThread => {
                if let Some(message) = self.change_thread_act(id, act, tx) {
                    self.toast("Discussion", &message, false);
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
        let Some(v) = self.view_mut(id) else { return false };
        let (list, buffer) = (v.writing.panel.is_list(), v.browse.buffer.is_some());
        if !list && !buffer {
            // A selection: `j` and `k` stretch it, and any other key lets it go.
            if v.writing.selection.is_some() && !matches!(act, Act::Down | Act::Up) {
                v.writing.selection = None;
            }
            if v.writing.selection.is_some() {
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
        let Some(v) = self.view_mut(id) else { return true };
        // The summary lights no row until a key moves it (`None`): a person who has not touched the keys has not chosen one.
        let (summary, active) = match v.writing.panel {
            Panel::Notes { active } => (false, active),
            Panel::Summary { active } => (true, active.unwrap_or(0)),
            _ => return false,
        };
        let lit = matches!(v.writing.panel, Panel::Summary { active: Some(_) });
        // The summary is three or four rows, each of which goes to what of it is not read yet (`summary`); the notes list is the popover's rows.
        if summary {
            let len = crate::summary::rows(v).len();
            let current = active.min(len.saturating_sub(1));
            let moved = match act {
                Act::Down => Some(if lit { (current + 1).min(len.saturating_sub(1)) } else { 0 }),
                Act::Up => Some(current.saturating_sub(1)),
                Act::Top => Some(0),
                Act::Bottom => Some(len.saturating_sub(1)),
                _ => None,
            };
            if let Some(to) = moved {
                v.writing.panel = Panel::Summary { active: Some(to) };
            } else if act == Act::Activate {
                self.summary_go(id, current, tx);
            }
            return true;
        }
        let notes = v.listed_notes();
        let len = notes.len();
        let current = active.min(len.saturating_sub(1));
        let moved = match act {
            Act::Down => Some((current + 1).min(len.saturating_sub(1))),
            Act::Up => Some(current.saturating_sub(1)),
            Act::Top => Some(0),
            Act::Bottom => Some(len.saturating_sub(1)),
            _ => None,
        };
        if let Some(to) = moved {
            v.writing.panel = Panel::Notes { active: to };
            tx.scroll_into_view(crate::pop::notes_row_key(to));
            return true;
        }
        if act == Act::Activate
            && let Some(n) = notes.get(current).copied()
        {
            self.change_jump_note(id, n, tx);
        }
        true
    }

    /// `Escape`: takes off the innermost thing: the file picker, the composer, a panel, the file buffer, the selection, the search.
    /// False when there was none; the view stays whatever the answer.
    fn change_peel(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if self.review_mut().picker.is_open() || self.review_mut().commits_pick.is_open() {
            self.review_mut().picker.close();
            self.review_mut().commits_pick.close();
            return true;
        }
        if self.view(&id).is_some_and(|v| v.ask.is_some()) {
            self.change_ask_cancel(tx);
            return true;
        }
        let overview_cursor = self.view(&id).is_some_and(|v| v.views.overview_has_cursor());
        let Some(v) = self.view_mut(&id) else { return false };
        if v.writing.compose.is_some() {
            self.change_compose_cancel(tx);
        } else if v.writing.panel != Panel::None {
            v.writing.panel = Panel::None;
            tx.blur();
        } else if v.browse.buffer.is_some() {
            v.leave_buffer();
            self.change_remember(tx);
        } else if v.writing.selection.is_some() {
            v.writing.selection = None;
        } else if v.nav.search.open {
            self.change_search_cancel(tx);
        } else if v.mode == rundr_change::Mode::Overview && overview_cursor {
            // The cursor on a check or a commit lets go, and `j` and `k` scroll the page again.
            v.views.clear_overview_cursor();
        } else {
            return false;
        }
        true
    }

    /// `q`: what `Escape` takes off goes first; with none of it left, the view's tab closes.
    fn change_back(&mut self, tx: &mut Tx) {
        if !self.change_peel(tx) {
            self.close_change(tx);
        }
    }

    /// `space n`: the list of notes, on the note the cursor is on or the first.
    fn change_open_notes(&mut self, id: &str, tx: &mut Tx) -> bool {
        self.review_mut().picker.close();
        self.review_mut().commits_pick.close();
        if let Some(v) = self.view_mut(id) {
            v.compose_cancel();
            let listed = v.listed_notes();
            let active = v.note_at_cursor().and_then(|n| listed.iter().position(|m| *m == n)).unwrap_or(0);
            v.writing.panel = Panel::Notes { active };
        }
        self.change_send_wants(id);
        tx.focus("notes-list", false);
        true
    }

    /// `space e` and the command `change.summary`: the closing summary, which is about All changes: a commit's view, or the uncommitted changes', goes back
    /// to it first.
    fn change_open_summary(&mut self, id: &str, tx: &mut Tx) -> bool {
        self.review_mut().picker.close();
        self.review_mut().commits_pick.close();
        if self.view(id).is_some_and(|v| !v.on_range()) {
            self.change_leave_commit(id, tx);
        }
        if let Some(v) = self.view_mut(id) {
            v.compose_cancel();
            v.reading.offer = false;
            v.writing.panel = Panel::Summary { active: None };
        }
        self.change_send_wants(id);
        tx.focus("summary-list", false);
        true
    }

    /// A panel's close button, Escape, a press outside.
    fn change_panel_close(&mut self) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            v.writing.panel = Panel::None;
        }
    }

    /// Enter on a note in the list, or a press on it: the cursor goes to the note's line, its file unfolded.
    fn change_jump_note(&mut self, id: &str, n: usize, tx: &mut Tx) {
        // A note written in a commit that has no line in this diff (the line was rewritten later, or it was on a removed line): the commit's view.
        if let Some((sha, false)) = self.view(id).and_then(|v| v.writing.notes.foreign_of(n)) {
            if let Some(v) = self.view_mut(id) {
                v.writing.panel = Panel::None;
            }
            if let Err(message) = self.change_pick_source(id, rundr_change::commits::Pick::Commit(sha), tx) {
                self.toast("Notes", &message, false);
            }
            return;
        }
        let Some(v) = self.view_mut(id) else { return };
        let Some(target) = v.note_target_of(n) else {
            return self.toast("Notes", "That note's hunk is no longer in this diff.", false);
        };
        let (f, h) = target.hunk();
        let line = match target {
            rundr_change::note::Target::Lines { start, .. } => Some(start),
            rundr_change::note::Target::Hunk { .. } => None,
        };
        v.writing.panel = Panel::None;
        v.goto(f as usize, h as usize, line, tx);
        self.change_remember(tx);
    }

    /// "Export notes": `notes.md` in the session's folder (written atomically), the same text on the clipboard, and the path
    /// in a toast. Nothing goes anywhere else.
    fn change_export(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        let looks = v.looks();
        let stale = v.all_ref().lesson.walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note);
        let (Some(change), Some(index)) = (v.subject.change.as_ref(), v.subject.index.as_ref()) else { return };
        let markdown = rundr_explain::notes::notes_to_markdown_with_walkthrough(change, index, &v.writing.notes.file(), &looks, &v.writing.notes.foreign(), stale.as_deref());
        let Some(dir) = v.writing.notes.dir() else {
            return self.toast("Could not export the notes", "This change has no session folder to write into.", true);
        };
        // What was written but not saved yet goes with it: the export and notes.json say the same.
        let flushed = v.writing.notes.flush();
        let path = dir.join("notes.md");
        match flushed.map_err(|e| e.to_string()).and_then(|()| store::write_atomic(&path, markdown.as_bytes()).map_err(|e| e.to_string())) {
            Ok(()) => {
                tx.copy(markdown);
                self.toast("Notes exported", &format!("{} \u{b7} copied", path.display()), false);
            }
            Err(message) => self.toast("Could not export the notes", &message, true),
        }
    }
}
impl<H: ReviewHost> LayersActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait LayersExt {
    /// Moves the cursor to line `line` of hunk `h` of file `f` (the hunk's own row with none), unfolding the file when it is folded, opening the
    /// bar of a whitespace-only hunk a line of it is asked for in (see [`ChangeView::reveal`]) and leaving the file buffer when it is open. False
    /// when the rows have no such place.
    fn goto(&mut self, f: usize, h: usize, line: Option<u32>, tx: &mut Tx) -> bool;
}

impl<V: ReviewViews> LayersExt for Change<V> {
    /// Moves the cursor to line `line` of hunk `h` of file `f` (the hunk's own row with none), unfolding the file when it is folded, opening the
    /// bar of a whitespace-only hunk a line of it is asked for in (see [`Change<V>::reveal`]) and leaving the file buffer when it is open. False
    /// when the rows have no such place.
    fn goto(&mut self, f: usize, h: usize, line: Option<u32>, tx: &mut Tx) -> bool {
        if self.browse.buffer.is_some() {
            self.leave_buffer();
        }
        let Some(at) = self.reveal(f, h, line) else { return false };
        self.lesson.rail.focus = false;
        self.move_to(at, tx);
        true
    }
}
