use rundr_automations::ask::place_text;
use rundr_explain::model::ExcerptRef;
use std::ops::Range;
use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// The page the walkthrough is on: the step's number, or one past the last for the rest.
    pub fn read_page(&self) -> usize {
        if self.lesson.walk.closing { self.steps().len() } else { self.lesson.walk.step.min(self.steps().len().saturating_sub(1)) }
    }
    /// Where an excerpt of the step starts and ends in its file, for the reference a question carries: the numbers of the first and the last line
    /// of it that have one (the new side's where there is one), none where the hunk is not in this diff.
    pub fn place_of(&self, e: &ExcerptRef) -> String {
        let lines = self.excerpt_place(e).and_then(|(f, h)| {
            let hunk = self.body.diff.files().get(f as usize)?.hunks.get(h as usize)?;
            let (from, to) = crate::steps::span(e, hunk.lines.len())?;
            let numbers = |range: Range<u32>| -> Vec<u32> { range.filter_map(|at| hunk.lines.get(at as usize).and_then(|l| l.new.or(l.old))).collect() };
            let all = numbers(from..to + 1);
            Some((*all.first()?, *all.last()?))
        });
        place_text(e.path, lines)
    }
    /// The kit's file of also-file `j` of the step on this page.
    pub fn also_file(&self, j: usize) -> Option<usize> {
        let step = self.steps().get(self.lesson.walk.step)?;
        self.body.diff.file_index(&step.also.get(j)?.path)
    }
    /// Counts the changed lines of excerpt `i` of step `n` as seen, through the walkthrough (`via.walkthrough`). True when coverage changed.
    pub fn mark_excerpt(&mut self, n: usize, i: usize, now: f64) -> bool {
        let Some(excerpt) = self.steps().get(n).and_then(|s| s.excerpt_at(i)).filter(|e| !e.stale).map(|e| (e.hunk_id.to_owned(), e.line_start, e.line_end)) else { return false };
        let Some(index) = self.subject.index.as_ref() else { return false };
        let Some((file, hunk)) = index.files.iter().find_map(|f| f.hunks.iter().find(|h| h.id == excerpt.0).map(|h| (f, h))) else { return false };
        let probe = ExcerptRef { hunk_id: &excerpt.0, hunk_ref: "", path: "", line_start: excerpt.1, line_end: excerpt.2, excerpt: "", caption: "", notes: &[], stale: false };
        let Some((from, to)) = crate::steps::span(&probe, hunk.lines.len()) else { return false };
        let lines: Vec<u32> = (from..=to).collect();
        self.reading.cover.mark_walkthrough(index, file, hunk, &lines, now)
    }
}
