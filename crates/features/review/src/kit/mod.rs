//! The review drawn by the kit's own diff view (`rune_kit::diff::DiffView`), behind a switch: slice 1 of the move off the vendored viewer (`vendor/opencode/crates/opencode-code-view/src/diff/`), whose
//! plan is `s24-diffview/PLAN.md`. The switch is the environment variable `RUNDR_DIFF=kit`, read once at start and honoured by every review that is made (the window, every scene and pose, the perf
//! scenes). There is no setting, no command and no row on the Settings page: it is for the owner and for the looks, and it goes with the old viewer. With it off a view holds no kit state and starts
//! no thread.
//!
//! The kit's `DiffState` is the model's own (`Change::body.diff`): the model already keeps the files, which of them are folded and which unchanged ranges are open there, so there is one copy of the files
//! and the chevron, the model's fold and the kit's `set_collapsed` are one fact. What the adapter keeps beside it ([`KitDoc`]) is only what the kit has no place for:
//! - [`map`]: the model's rows and the kit's, one for the other (pure, tested);
//! - [`gaps`]: the ranges of unchanged lines, which the kit opens by itself and the model reads back;
//! - [`highlight`]: syntax colour from a worker, and how its arrival asks for the one redraw;
//! - [`look`]: the colours; [`view`]: the `DiffView` and rundr's own file header, cursor and seen bars on it;
//! - [`find`]: the matches of the find bar in the lines the kit shows, marked by the kit's `marks`;
//! - [`follow`]: what follows the scroll (the rows in view) and what scrolls (to the cursor, to a file); [`sync`]: the model's changes told to the kit.
//!
//! Not in this slice, and what each does with the switch on: notes, threads and the composer are drawn under their line (`set_annotations`) but the plus in the gutter is the kit's own and does
//! nothing; selection and copy: the kit's, not wired to the model's; hunks folded to one row, hidden files and whitespace-only
//! pairs (`set_quiet`, `set_hidden_files`): drawn as ordinary lines and files, the model's rows for them are not in the kit; the walkthrough's excerpts keep the vendored viewer.

pub mod find;
mod follow;
mod gaps;
mod highlight;
mod look;
mod map;
mod sync;
mod view;

pub use follow::{rows_in_view, scroll_to};
pub use sync::{set_seen, sync};
pub use view::column;

use crate::prelude::*;
use highlight::Highlights;
use rundr_change::rows::Row;
use rune_kit::diff::Side;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Whether the switch is on for this run: `RUNDR_DIFF=kit`, read once.
pub fn on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| wanted(std::env::var("RUNDR_DIFF").ok().as_deref()));
    *ON
}

/// What `RUNDR_DIFF` says: the kit's view for `kit`, the vendored one for anything else or nothing.
pub fn wanted(var: Option<&str>) -> bool {
    var == Some("kit")
}

/// A line of one side of one file, by the number it has there.
type Key = (usize, Side, u32);

/// What the adapter keeps of a view drawn by the kit.
pub struct KitDoc {
    /// The syntax colours the kit asks for, and whether the kit was given them (again after the files changed).
    hl: Rc<Highlights>,
    provided: bool,
    /// The cards that hang under a line (a note, a thread, the composer), by the id of the kit's annotation, with the file they are in, and the model's `rows_seen` they were made from.
    cards: Vec<(usize, Row)>,
    cards_seen: u64,
    /// The model's open unchanged lines by (file, old, new): the row of each, for the rows in view; and the `rows_rev` that was made from.
    ctx: HashMap<(u32, u32, u32), usize>,
    ctx_seen: u64,
    /// The lines the person has seen (what the dimmer bar is drawn on).
    seen: HashSet<Key>,
    /// The kit's `rev` the ranges of unchanged lines were last read at, and how much of each was hidden then.
    gaps_rev: u64,
    hidden: Vec<Vec<Option<u32>>>,
    /// The find's matches in the lines the kit shows, while the bar is open.
    find: find::KitFind,
}

impl KitDoc {
    fn new() -> KitDoc {
        KitDoc { hl: Rc::default(), provided: false, cards: Vec::new(), cards_seen: u64::MAX, ctx: HashMap::new(), ctx_seen: u64::MAX, seen: HashSet::new(), gaps_rev: u64::MAX, hidden: Vec::new(), find: find::KitFind::default() }
    }
}

/// Whether `v` is drawn by the kit; a view that is not yet is made one when the switch is on.
pub fn ensure<V: ReviewViews>(v: &mut Change<V>) -> bool {
    ensure_if(v, on())
}

fn ensure_if<V: ReviewViews>(v: &mut Change<V>, on: bool) -> bool {
    if v.views.review().kit.is_none() && on {
        v.views.review_mut().kit = Some(Box::new(KitDoc::new()));
    }
    v.views.review().kit.is_some()
}

/// The scene's entry (`perf-review-unified-kit`): the view of `space` is drawn by the kit whatever the switch says.
pub fn enter<H: ReviewHost>(s: &mut H, space: &str) {
    if let Some(v) = s.view_mut(space) {
        v.views.review_mut().kit.get_or_insert_with(|| Box::new(KitDoc::new()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_views::{ChangeView, home};
    use crate::traits::*;
    use rundr_change::fixture_split::{self, PAIR};
    use rundr_change::{Open, Want};
    use rune_kit::diff::Expand;

    fn view(name: &str) -> ChangeView {
        let root = home(name).join("explain");
        let _ = std::fs::remove_dir_all(&root);
        ChangeView::ready(1, fixture_split::loaded(&root), None)
    }

    fn kit_view(name: &str) -> ChangeView {
        let mut v = view(name);
        assert!(ensure_if(&mut v, true));
        v.code_sync();
        v
    }

    fn ctx(v: &ChangeView) -> usize {
        v.body.rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).count()
    }

    fn with_texts(v: &mut ChangeView) {
        let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
        v.texts_arrived(Want { file: 0, gap: 1, how: Open::Down }, Ok((old, new))).expect("the file's texts");
        v.code_sync();
    }

    #[test]
    fn the_switch_is_the_word_kit_and_nothing_else() {
        assert!(wanted(Some("kit")));
        assert!(!wanted(None));
        assert!(!wanted(Some("")));
        assert!(!wanted(Some("old")));
        assert!(!wanted(Some("KIT")));
    }

    /// With the switch off a view holds no kit state at all: nothing to start a thread with, and the vendored viewer's document is the one that is kept up to date.
    #[test]
    fn a_view_made_with_the_switch_off_holds_no_kit_state() {
        let mut v = view("kit-off");
        assert!(!ensure_if(&mut v, wanted(None)));
        v.code_sync();
        assert!(v.views.review().kit.is_none() || on(), "no kit state unless the run's switch is on");
        assert!(!v.views.review().doc.files().is_empty() || on(), "the vendored document holds the files");
    }

    /// The model's cursor line is the line the kit marks, after a poll, whichever row of the model the cursor is on; on a header, a bar or a note the kit marks no line.
    #[test]
    fn a_poll_puts_the_kits_cursor_on_the_models_line() {
        let mut v = kit_view("kit-cursor");
        assert!(v.body.rows.iter().any(|r| matches!(r, Row::Line { .. })));
        for at in 0..v.body.rows.len() {
            v.nav.cursor = at;
            v.code_sync();
            let marked = v.body.diff.cursor();
            match v.body.rows[at] {
                Row::Line { f, h, i } => {
                    let l = &v.body.diff.files()[f as usize].hunks[h as usize].lines[i as usize];
                    let marked = marked.unwrap_or_else(|| panic!("the kit marks the line of row {at}"));
                    assert_eq!((marked.file, marked.at.line), (f as usize, l.new.or(l.old).unwrap()), "row {at}");
                }
                Row::Ctx { f, new, .. } => assert_eq!(marked.map(|m| (m.file, m.at.line)), Some((f as usize, new))),
                row => assert_eq!(marked, None, "the kit marks no line on {row:?}"),
            }
        }
    }

    /// Opening lines by the kit's own separator and by the model's commands leave both with the same lines: what the kit opened is a row of the model's after a poll, and what the model opened is not read
    /// back as if the kit had (it would be in the history twice).
    #[test]
    fn opening_a_gap_in_the_kit_and_in_the_model_leaves_both_with_the_same_lines() {
        let mut v = kit_view("kit-gap");
        with_texts(&mut v);
        assert!(v.fold_every());
        v.code_sync();
        let (model_gap, kit_gap) = (0, 1);
        let before = ctx(&v);
        let hidden = |v: &ChangeView, gap: usize| v.body.diff.hidden(0, gap).expect("the file has its texts");
        assert!(hidden(&v, model_gap) > 0 && hidden(&v, kit_gap) > 0, "both ranges are folded");
        // The model's own command: the kit moves, the model's rows move with it, and a poll finds nothing to read back.
        let was = hidden(&v, model_gap);
        assert!(v.expand(0, model_gap, Expand::Up));
        v.rebuild_rows();
        let (history, after_model) = (v.body.history.len(), ctx(&v));
        assert_eq!(after_model, before + (was - hidden(&v, model_gap)) as usize);
        v.code_sync();
        assert_eq!(v.body.history.len(), history, "what the model opened is not read back");
        assert_eq!(ctx(&v), after_model);
        // The kit's own separator: the model reads it back.
        let was = hidden(&v, kit_gap);
        v.body.diff.expand(0, kit_gap, Expand::Down);
        let moved = was - hidden(&v, kit_gap);
        assert!(moved > 0, "the kit opened lines");
        assert!(v.code_sync());
        assert_eq!(ctx(&v), after_model + moved as usize, "the kit's lines are rows of the model's");
        assert_eq!(hidden(&v, kit_gap) > 0, v.body.rows.contains(&Row::Bar { f: 0, gap: kit_gap as u32 }), "a bar where the kit has lines still hidden, and none where it has not");
    }
}
