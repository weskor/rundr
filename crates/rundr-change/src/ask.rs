use crate::commits::Source;
use crate::rows::Row;
use rundr_automations::ask::{About, Ask, Side};
use rune_kit::diff::LineKind;
use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// Whether the prompt has the keyboard.
    pub fn ask_typing(&self) -> bool {
        matches!(self.ask, Some(Ask::Prompt(_)))
    }
    /// What the view shows, as a reference says it.
    pub fn source_words(&self) -> String {
        match &self.subject.source {
            Source::All => "all changes".to_owned(),
            Source::Commit(c) => format!("commit {}", crate::commits::short(&c.sha)),
            Source::Worktree => "uncommitted".to_owned(),
            Source::Since(kind) => crate::since::words(*kind).to_owned(),
        }
    }
    /// Lines `from` to `to` (indices into the hunk's lines, either way round) of hunk `h` of file `f`, as a question names them: the old side for a
    /// range that starts on a removed line, else the new; the numbers are the ones the lines have on that side.
    pub fn ask_about(&self, f: u32, h: u32, from: u32, to: u32) -> Option<About> {
        let file = self.body.diff.files().get(f as usize)?;
        let lines = &file.hunks.get(h as usize)?.lines;
        let (first, last) = (from.min(to) as usize, from.max(to) as usize);
        let side = if lines.get(first)?.kind == LineKind::Removed { Side::Old } else { Side::New };
        let numbers: Vec<u32> = lines.iter().skip(first).take(last - first + 1).filter_map(|l| if side == Side::Old { l.old } else { l.new }).collect();
        Some(About { path: file.path().to_owned(), start: *numbers.first()?, end: *numbers.last()?, side, source: self.source_words() })
    }
    /// What Review's key asks about: the selection, else the cursor's line. Says why when the cursor is on neither.
    pub fn ask_review(&self) -> Result<About, String> {
        let about = match (self.writing.selection, self.row(self.nav.cursor)) {
            (Some(sel), _) => {
                let (from, to) = sel.range();
                self.ask_about(sel.f, sel.h, from, to)
            }
            (None, Some(Row::Line { f, h, i })) => self.ask_about(f, h, i, i),
            _ => return Err("Put the cursor on a line of a hunk, or select some lines, to ask about them.".to_owned()),
        };
        about.ok_or_else(|| "Those lines are not in this diff.".to_owned())
    }
    /// What the composer is open on, for the button beside it: its lines (none for a note on a hunk).
    pub fn ask_composer(&self) -> Option<About> {
        match self.writing.compose?.target {
            crate::note::Target::Lines { f, h, start, end } => self.ask_about(f, h, start, end),
            crate::note::Target::Hunk { .. } => None,
        }
    }
}
