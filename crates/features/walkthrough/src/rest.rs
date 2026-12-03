//! The rest of a walkthrough: the files that need no close reading (`Walkthrough.rest`, groups of renames, snapshots, lockfiles), the rail that
//! lists them under the steps, the keys that move in it, and Review's jump to the steps that ask for a close look (`]l`, `[l`). Pure rules and
//! the view's own state; `stepsview` and `read` draw them.
use crate::prelude::*;
use rune::Tx;
// ---- the window's side -----------------------------------------------------------------------------------------------------------

pub trait RestActs: WalkHost {
    /// A press on a group of the rest (the rail's row, or the closing card's): it opens or closes in the rail.
    fn change_rest_toggle(&mut self, g: usize, _tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.view_mut(&id) {
            v.rest_toggle(g);
        }
    }

    /// A press on a file of group `g` (the rail's row, or the closing card's): Review, on the file's header.
    fn change_rest_file(&mut self, g: usize, i: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let now = tx.clock();
        let Some(v) = self.view(&id) else { return };
        let Some(path) = v.rest().get(g).and_then(|group| group.files.get(i)).cloned() else { return };
        let file = v.body.diff.file_index(&path);
        let went = file.is_some_and(|f| self.open_file_in_review(&id, f, now, tx));
        if !went {
            return self.toast("The rest", &format!("\u{201c}{path}\u{201d} is not in this diff."), true);
        }
        self.change_remember(tx);
    }
}
impl<H: WalkHost> RestActs for H {}

pub trait RestActs2: WalkHost {
    /// A press on a look-closely step of the closing summary: the panel goes, and the cursor is on the first line of the step's excerpt in Review.
    fn change_jump_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        v.writing.panel = rundr_change::layers::Panel::None;
        let title = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        let shown = self.show_step(&id, n, tx);
        if !shown {
            return self.toast("Step", &format!("\u{201c}{title}\u{201d} is not in this diff."), true);
        }
        self.change_remember(tx);
    }
}
impl<H: WalkHost> RestActs2 for H {}

/// The steps' rail's own keys, on the view: it scrolls the rail's row into view.
pub trait RailExt {
    /// `j` and `k` while the rail has the keys.
    fn rail_move(&mut self, down: bool, tx: &mut Tx);
}

impl<V: WalkViews> RailExt for Change<V> {
    fn rail_move(&mut self, down: bool, tx: &mut Tx) {
        let items = self.rail_items();
        let last = items.len().saturating_sub(1);
        self.lesson.rail.cursor = if down { (self.lesson.rail.cursor + 1).min(last) } else { self.lesson.rail.cursor.saturating_sub(1) };
        if let Some(item) = items.get(self.lesson.rail.cursor) {
            tx.scroll_into_view(rundr_change::rest::rail_key(*item));
        }
    }
}
