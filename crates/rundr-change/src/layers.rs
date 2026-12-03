use crate::index_file;
use rundr_explain::coverage::{ClosingSummary, Standing, closing_summary, hunk_standings};
use rundr_explain::model::Note;
use rundr_explain::notes::{anchor_text, note_anchor, order_notes};
use crate::{Change, Views};
use rundr_explain::coverage::{LookEntry};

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

impl<V: Views> Change<V> {
    /// Whether keys go to the diff: no search input, composer or grep input has them.
    pub fn keys_free(&self) -> bool {
        !self.nav.search.open && self.writing.compose.is_none() && self.writing.panel != Panel::Grep && !self.ask_typing()
    }
    /// Whether something covers the diff, so what is in its rows is not being read.
    pub fn covered(&self) -> bool {
        self.writing.compose.is_some() || self.writing.panel != Panel::None || self.browse.buffer.is_some()
    }
    /// Lets go of everything that sits over the diff (the view closed, or its space was left).
    pub fn reset_layers(&mut self) {
        self.writing.panel = Panel::None;
        self.ask = None;
        self.writing.selection = None;
        self.compose_cancel();
        if self.browse.buffer.is_some() {
            self.leave_buffer();
        }
    }
    /// The notes in the order the list and the export read them: by file, hunk and line; those whose hunk is no longer in the
    /// diff come last. Indices into the view's notes.
    pub fn listed_notes(&self) -> Vec<usize> {
        let all = self.writing.notes.all();
        let Some(index) = &self.subject.index else { return (0..all.len()).collect() };
        let ordered = order_notes(index, &all);
        let position = |note: &Note| all.iter().position(|n| n.id == note.id);
        ordered.placed.iter().map(|p| p.note).chain(ordered.unanchored.iter().copied()).filter_map(position).collect()
    }
    /// Where note `n` is, as the export says it (`src/app.rs:12-14`), and its body.
    pub fn note_line(&self, n: usize) -> Option<(String, String)> {
        let note = self.writing.notes.get(n)?;
        let hunk = self.subject.index.as_ref().and_then(|i| i.files.iter().find(|f| f.path == note.path)).and_then(|f| f.hunks.iter().find(|h| h.id == note.hunk_id));
        Some((anchor_text(&note_anchor(&note, hunk)), note.body.clone()))
    }
    /// Whether note `n`'s hunk is no longer in the diff (a refresh moved the range, or the code was rewritten): the notes list and the
    /// export say so. A note written in a commit's view that has no line here is not "unanchored": it is listed under its commit
    /// ([`ChangeView::note_origin`]).
    pub fn note_unanchored(&self, n: usize) -> bool {
        if self.writing.notes.foreign_of(n).is_some() {
            return false;
        }
        let (Some(note), Some(index)) = (self.writing.notes.get(n), self.subject.index.as_ref()) else { return false };
        !index.files.iter().any(|f| f.hunks.iter().any(|h| h.id == note.hunk_id))
    }
    /// What the notes list says of a note written in a commit's view: "commit 1a2b3c4" where it is on a line of this diff, "From commit
    /// 1a2b3c4" where it has none.
    pub fn note_origin(&self, n: usize) -> Option<String> {
        let (sha, mapped) = self.writing.notes.foreign_of(n)?;
        let short = crate::commits::short(&sha);
        Some(if mapped { format!("commit {short}") } else { format!("From commit {short}") })
    }
    /// The summary of the change as it stands.
    pub fn summary(&self) -> Option<Summary> {
        let index = self.subject.index.as_ref()?;
        // Its notes are the ones the view shows: those written here and those written in the commits.
        let figures = ClosingSummary { notes: self.writing.notes.count() as u32, ..closing_summary(index, &self.reading.cover.file(), &self.writing.notes.file(), &self.reading.cover.excluded()) };
        let mut hunks: Vec<SummaryHunk> = hunk_standings(index, &self.reading.cover.file(), &self.reading.cover.excluded())
            .into_iter()
            .filter_map(|(fi, hi, standing)| {
                let file = index.files.get(fi)?;
                let f = self.body.diff.file_index(&file.path)?;
                // The kit's file has the same hunks, or the index would not have been matched to it.
                index_file(&self.subject.index, &self.body.file_map, f)?;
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
        if now && self.reading.was_read == Some(false) {
            self.reading.offer = true;
        }
        if !now {
            self.reading.offer = false;
        }
        self.reading.was_read = Some(now);
    }
}
