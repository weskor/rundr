//! The model's changes told to the kit, at each poll (`ChangeView::code_sync`): the syntax provider after the files changed, the layout and wrapping, the cards under lines, which unchanged ranges
//! are open (read back, see [`super::gaps`]), the lines seen and the cursor. True when something the kit draws changed.

use super::map::{cursor_line, drawn};
use super::{Highlights, Key};
use crate::prelude::*;
use rune_kit::diff::{Annotation, DiffMode, LineRef};
use rundr_change::rows::Row;
use std::collections::HashSet;
use std::rc::Rc;

/// The lines the person has seen, as the dimmer bar is drawn on them: the model's own set (`code_sync` makes it from the coverage), handed to the kit's adapter. True when it changed.
pub fn set_seen<V: ReviewViews>(v: &mut Change<V>, seen: HashSet<Key>) -> bool {
    let Some(kit) = v.views.review_mut().kit.as_deref_mut() else { return false };
    if kit.seen == seen {
        return false;
    }
    kit.seen = seen;
    true
}

pub fn sync<V: ReviewViews>(v: &mut Change<V>, files_changed: bool) -> bool {
    let Some(mut kit) = v.views.review_mut().kit.take() else { return false };
    let mut changed = false;
    if files_changed || !kit.provided {
        // New files are new lines: what was lexed for the old ones is not theirs.
        kit.hl = Rc::new(Highlights::default());
        v.body.diff.set_highlight_provider(kit.hl.clone());
        kit.provided = true;
        changed = true;
    }
    let mode = if v.drawn_split() { DiffMode::Split } else { DiffMode::Unified };
    if v.body.diff.mode() != mode {
        v.body.diff.set_mode(mode);
        changed = true;
    }
    if v.body.diff.wrap() != v.body.wrap {
        v.body.diff.set_wrap(v.body.wrap);
        changed = true;
    }
    changed |= super::gaps::read_back(v, &mut kit, files_changed);
    changed |= super::find::sync(v, &mut kit, files_changed);
    // The cards under lines: an annotation's id is an index into `cards`.
    let made = v.views.review().rows_seen;
    if kit.cards_seen != made {
        kit.cards_seen = made;
        let files = v.body.diff.files();
        let mut keys: Vec<(u32, u32, u32)> = v.views.review().under.keys().copied().collect();
        keys.sort_unstable();
        kit.cards.clear();
        let mut annotations = Vec::new();
        for key @ (f, h, i) in keys {
            let Some(l) = files.get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)) else { continue };
            let Some((side, n)) = drawn(l.kind, l.old, l.new) else { continue };
            for &r in &v.views.review().under[&key] {
                annotations.push(Annotation::new(f as usize, LineRef::new(side, n), kit.cards.len().to_string()));
                kit.cards.push((f as usize, r));
            }
        }
        v.body.diff.set_annotations(annotations);
        changed = true;
    }
    // The model's open unchanged lines: the rows in view are mapped through them.
    if kit.ctx_seen != v.body.rows_rev {
        kit.ctx_seen = v.body.rows_rev;
        kit.ctx = v.body.rows.iter().enumerate().filter_map(|(i, r)| if let Row::Ctx { f, old, new, .. } = *r { Some(((f, old, new), i)) } else { None }).collect();
    }
    let want = v.row(v.nav.cursor).and_then(|r| cursor_line(r, v.body.diff.files()));
    let before = v.body.diff.cursor();
    if before != want {
        v.body.diff.set_cursor(want);
        // A cursor the kit has no row for (a folded file's) stays unset: that is not a change to draw again at every poll.
        changed |= v.body.diff.cursor() != before;
    }
    v.views.review_mut().kit = Some(kit);
    changed
}
