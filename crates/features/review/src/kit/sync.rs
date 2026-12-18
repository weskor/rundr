//! The model's changes told to the kit, at each poll (`ChangeView::code_sync`): the syntax provider after the files changed, the layout and wrapping, the cards under lines, which unchanged ranges
//! are open (read back, see [`super::gaps`]), the lines seen and the cursor. True when something the kit draws changed.

use super::map::cursor_line;
use super::Key;
use rundr_ui::kitdiff::Highlights;
use crate::prelude::*;
use rune_kit::diff::DiffMode;
use rundr_change::rows::Row;
use std::collections::HashSet;
use std::rc::Rc;

/// The lines the person has seen, as the dimmer bar is drawn on them: the model's own set (`code_sync` makes it from the coverage), handed to the kit's adapter. True when it changed.
pub fn set_seen<V: ReviewViews>(v: &mut Change<V>, seen: HashSet<Key>) -> bool {
    let kit = &mut v.views.review_mut().kit;
    if kit.seen == seen {
        return false;
    }
    kit.seen = seen;
    kit.seen_rev += 1;
    true
}

pub fn sync<V: ReviewViews>(v: &mut Change<V>, files_changed: bool) -> bool {
    let mut kit = std::mem::take(&mut v.views.review_mut().kit);
    // New files are other ranges: a press that waited for texts of the old ones opens nothing of theirs.
    if files_changed {
        kit.pressed.clear();
    }
    // What the model keeps out of its rows is kept out of the kit's files too: a new state is told everything again.
    let mut changed = super::quiet::sync(v, &mut kit, files_changed);
    let files_changed = files_changed || changed;
    if changed {
        kit.hl = None;
        kit.cards_seen = u64::MAX;
        kit.sel_seen = None;
    }
    let mode = if v.drawn_split() { DiffMode::Split } else { DiffMode::Unified };
    let wrap = v.body.wrap;
    // What the kit draws: the shadow, or, with none, the model's own state (`v.body.diff`), told everything below.
    let diff = super::pick(&mut kit.quiet, &mut v.body.diff);
    if files_changed || kit.hl.is_none() {
        // New files are new lines: what was lexed for the old ones is not theirs.
        let hl = Rc::new(Highlights::default());
        diff.set_highlight_provider(hl.clone());
        kit.hl = Some(hl);
        kit.files_gen += 1;
        // The hunk rail holds nothing of the files it showed.
        kit.rail.clear();
        changed = true;
    }
    if diff.mode() != mode {
        diff.set_mode(mode);
        changed = true;
    }
    if diff.wrap() != wrap {
        diff.set_wrap(wrap);
        changed = true;
    }
    changed |= super::gaps::read_back(v, &mut kit, files_changed);
    changed |= super::find::sync(v, &mut kit, files_changed);
    // The cards under lines: an annotation's id is its card's own key.
    let made = v.views.review().rows_seen;
    if kit.cards_seen != made {
        kit.cards_seen = made;
        // Where each card hangs is the kit's file (`quiet::kit_file`); a card in a file that is not drawn hangs nowhere (the model hangs a card under the removed half of a whitespace pair on its added half itself).
        let place = |f: usize| super::quiet::kit_file(&kit, f);
        let cards = super::notes::cards_of(super::model(v).files(), &v.views.review().under, &place);
        super::pick(&mut kit.quiet, &mut v.body.diff).set_annotations(cards.annotations.clone());
        kit.cards = cards;
        changed = true;
    }
    // A selection the model made (the keys): the kit shows it. One the kit made is already there.
    if kit.sel_seen != Some(v.writing.selection) {
        kit.sel_seen = Some(v.writing.selection);
        let want = crate::codeview::model_selection(v).and_then(|r| super::quiet::kit_range(&kit, r));
        let diff = super::pick(&mut kit.quiet, &mut v.body.diff);
        if diff.selection() != want {
            diff.set_selection(want);
            changed = true;
        }
    }
    // The model's open unchanged lines: the rows in view are mapped through them.
    if kit.ctx_seen != v.body.rows_rev {
        kit.ctx_seen = v.body.rows_rev;
        kit.ctx = v.body.rows.iter().enumerate().filter_map(|(i, r)| if let Row::Ctx { f, old, new, .. } = *r { Some(((f, old, new), i)) } else { None }).collect();
    }
    let want = v.row(v.nav.cursor).and_then(|r| cursor_line(r, super::model(v).files())).and_then(|line| super::quiet::kit_line(&kit, line));
    let diff = super::pick(&mut kit.quiet, &mut v.body.diff);
    let before = diff.cursor();
    if before != want {
        diff.set_cursor(want);
        // A cursor the kit has no row for (a folded file's) stays unset: that is not a change to draw again at every poll.
        changed |= diff.cursor() != before;
    }
    v.views.review_mut().kit = kit;
    changed
}
