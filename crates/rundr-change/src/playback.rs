use rundr_explain::model::ExcerptRef;
use crate::walk::{self};
use crate::Mode;
use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// Takes `walkthrough` as the one the view plays: the player starts on its first step, not playing, and what was worked out for the
    /// last one (the reveal plan, the placed diagram, the narration's colours) is dropped.
    pub fn install_walkthrough(&mut self, walkthrough: Option<rundr_explain::model::Walkthrough>) {
        self.lesson.walkthrough = walkthrough;
        self.lesson.walk = walk::Walk::new(self.steps(), self.views.wpm());
        self.lesson.plan = self.lesson.walkthrough.as_ref().map(|w| crate::reveal::plan(&w.nodes, &w.edges, &w.steps)).unwrap_or_default();
        self.views.forget_walkthrough();
        self.lesson.stale_open.clear();
    }
    /// Whether the player is what the view shows: Walkthrough mode, a change to read and a walkthrough with steps.
    pub fn walk_ready(&self) -> bool {
        self.mode == Mode::Walkthrough && self.ready_to_read() && !self.steps().is_empty()
    }
    /// The file and hunk of the kit's state that `excerpt` is in.
    pub fn excerpt_place(&self, excerpt: &ExcerptRef) -> Option<(u32, u32)> {
        // A stale excerpt (its lines are not in this change) is in no hunk, whatever id it still carries.
        if excerpt.stale {
            return None;
        }
        let f = self.body.diff.file_index(excerpt.path)?;
        let h = crate::index_file(&self.subject.index, &self.body.file_map, f)?.hunks.iter().position(|h| h.id == excerpt.hunk_id)?;
        Some((f as u32, h as u32))
    }
    /// The file and hunk of the kit's state that step `n`'s first live excerpt (the one "Open in Review" goes to) is in.
    pub fn step_place(&self, n: usize) -> Option<(u32, u32)> {
        self.excerpt_place(&self.steps().get(n)?.live_excerpts().next()?)
    }
    /// Counts the changed lines of every excerpt of step `n` as seen, through the walkthrough (`via.walkthrough`). True when coverage changed.
    pub fn mark_step(&mut self, n: usize, now: f64) -> bool {
        let count = self.steps().get(n).map_or(0, |s| s.excerpt_count());
        let mut changed = false;
        for i in 0..count {
            changed |= self.mark_excerpt(n, i, now);
        }
        changed
    }
}
