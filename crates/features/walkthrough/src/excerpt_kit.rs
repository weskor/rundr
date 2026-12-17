//! The walkthrough's excerpts drawn by the kit's diff view (`rune_kit::diff::DiffView`), with `RUNDR_DIFF=kit` (`rundr_ui::kitdiff::on`); with it off none of this runs and the vendored viewer draws.
//!
//! An excerpt is a file of one hunk (the lines the step quotes), and each excerpt has a `DiffState` of its own ([`KitEx`]), drawn `whole` (every row stacked, no scroll area of its own) with no file header (the
//! card draws it: `header_height(0.0)`). The kit keys a row by its file's index (`df<i>.n12`), so excerpt `i`'s file is the `i`th of its state's files, after `i` empty ones, and `show_only` shows it alone: the
//! keys of two excerpts on a page never meet, and the poses' `df0.n41` is the first excerpt's line as before.
//!
//! The kit's file has no whole text, so it draws a separator ("N unchanged lines") above the hunk where the hunk does not start at line 1: an excerpt is the lines quoted and nothing around them (what the
//! vendored viewer's bare document did), so that row is drawn with no height. What a line carries beside the kit's own colours (the seen bar, the wash of a line with a note, the cursor's bar, the gutter's
//! plus) is `rundr_ui::kitdiff::marks`, laid over the row from `decorate_row`, as Review's does; the cards under a line (the walkthrough's remarks, the person's notes, threads, the composer) are the kit's
//! annotation rows.

use crate::excerpt::{Ex, Notes, remark};
use crate::prelude::*;
use crate::read::Stop;
use opencode_code_view::notes::{PlusRest, comment_bg, plus_button};
use opencode_ui::palette::{Pal, kit};
use rundr_change::ids::row_key;
use rundr_change::rows::Row;
use rundr_explain::model::ExcerptNote;
use rundr_ui::kitdiff::marks::{LineMarks, Part, code_col, drawn_h, mark_line, plus_at, without_outline};
use rundr_ui::kitdiff::{Highlights, diff_look};
use rundr_ui::tokens::ty;
use rune::{El, Tx, el};
use rune_kit::diff::{Annotation, DiffLabel, DiffLine, DiffRowKind, DiffRowMeta, DiffSelectEvent, DiffSelectPhase, DiffState, DiffView, FoldRow, LineKind, LineRef, Side};
use rune_kit::syntax::SyntaxTheme;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What a card under a line of an excerpt is: one of the step's remarks (by its place in the excerpt's list), or a row of the model (a note, a thread, the composer).
#[derive(Clone, Copy)]
enum Card {
    Remark(usize),
    Row(Row),
}

/// What an excerpt keeps for the kit: its state, the syntax colours asked for, which lines are seen, where the cursor is, the key of each line's row and what each card is.
pub struct KitEx {
    state: DiffState,
    hl: Rc<Highlights>,
    seen: HashSet<(Side, u32)>,
    cursor: Option<u32>,
    lit: Option<(u32, u32)>,
    keys: Vec<Option<String>>,
    cards: HashMap<String, Card>,
}

impl KitEx {
    /// The kit's state for excerpt `i`, whose lines are `file` (one hunk), each drawn with the side and number `at` says.
    pub fn new(i: usize, file: rune_kit::diff::FileDiff, at: &[(Side, u32)]) -> KitEx {
        let mut blank = file.clone();
        blank.hunks.clear();
        let mut files: Vec<_> = (0..i).map(|_| blank.clone()).collect();
        files.push(file);
        let mut state = DiffState::new(files);
        // The vendored viewer's excerpts wrapped, in the unified layout, whatever Review's layout is.
        state.set_wrap(true);
        state.show_only(Some(i));
        let hl = Rc::new(Highlights::default());
        state.set_highlight_provider(hl.clone());
        // The key of each line's row, which the kit tells for its cursor's line (never one built by hand); the row's own, not the line element inside a row that holds cards.
        let keys = at
            .iter()
            .map(|&(side, n)| {
                state.set_cursor(Some(DiffLine { file: i, at: LineRef::new(side, n) }));
                state.cursor_key().map(|k| k.strip_suffix("/line").map_or(k.clone(), str::to_owned))
            })
            .collect();
        state.set_cursor(None);
        KitEx { state, hl, seen: HashSet::new(), cursor: None, lit: None, keys, cards: HashMap::new() }
    }

    /// Excerpt `i`'s file.
    pub fn file_of(&self, i: usize) -> Option<&rune_kit::diff::FileDiff> {
        self.state.files().get(i)
    }

    /// The key of the row of line `k`.
    pub fn row_key(&self, k: u32) -> Option<String> {
        self.keys.get(k as usize)?.clone()
    }

    /// The lines seen, as (side, number). True when it changed.
    pub fn set_seen(&mut self, seen: HashSet<(Side, u32)>) -> bool {
        if self.seen == seen {
            return false;
        }
        self.seen = seen;
        true
    }

    /// The lines drawn with the seen bar, as (side, number).
    pub fn seen(&self) -> &HashSet<(Side, u32)> {
        &self.seen
    }

    /// The line the read cursor is on. True when it changed.
    pub fn set_cursor(&mut self, k: Option<u32>) -> bool {
        if self.cursor == k {
            return false;
        }
        self.cursor = k;
        true
    }

    /// Lights the lines `from` to `to` (the run the narration has reached), or none. True when it changed. The kit's own selection is not used: it would replace the red or green of a changed line.
    pub fn set_lit(&mut self, run: Option<(u32, u32)>) -> bool {
        if self.lit == run {
            return false;
        }
        self.lit = run;
        true
    }

    /// The cards under the excerpt's lines: the step's remarks, then what the person's notes made, in order under each line.
    pub fn set_cards(&mut self, i: usize, at: &[(Side, u32)], notes: &[ExcerptNote], under: &HashMap<u32, Vec<Row>>) {
        let mut found: Vec<(u32, usize, String, Card)> = notes.iter().enumerate().map(|(n, note)| (note.line, 0, format!("remark-{i}-{n}"), Card::Remark(n))).collect();
        for (&k, rows) in under {
            found.extend(rows.iter().enumerate().map(|(j, &r)| (k, j + 1, row_key(r), Card::Row(r))));
        }
        found.sort_by_key(|(k, j, ..)| (*k, *j));
        let mut annotations = Vec::with_capacity(found.len());
        self.cards.clear();
        for (k, _, id, card) in found {
            let Some(&(side, n)) = at.get(k as usize) else { continue };
            annotations.push(Annotation::new(i, LineRef::new(side, n), id.clone()));
            self.cards.insert(id, card);
        }
        self.state.set_annotations(annotations);
    }
}

/// The scene's entry (`perf-walk-read-kit`): the excerpts of the view of `space` are drawn by the kit whatever the switch says.
pub fn enter<H: WalkHost>(s: &mut H, space: &str) {
    if let Some(v) = s.view_mut(space) {
        v.views.walk_mut().ex.kit = true;
    }
}

/// The kit's state of excerpt `i` of the view of `space`; where there is none, an empty one.
fn state<'a, H: WalkHost>(s: &'a H, space: &str, i: usize) -> &'a DiffState {
    s.view(space).and_then(|v| v.views.walk().ex.list.get(i)?.kit.as_ref()).map_or(&s.walk().kit_none, |k| &k.state)
}

fn state_mut<'a, H: WalkHost>(s: &'a mut H, space: &str, i: usize) -> &'a mut DiffState {
    if s.view(space).and_then(|v| v.views.walk().ex.list.get(i)?.kit.as_ref()).is_none() {
        return &mut s.walk_mut().kit_none;
    }
    &mut s.view_mut(space).and_then(|v| v.views.walk_mut().ex.list.get_mut(i)?.kit.as_mut()).expect("the excerpt is there: checked above").state
}

/// The line of excerpt `i` that `side` and `line` name, as the kit's plus and gutter name it: an unchanged line by either of its numbers.
pub fn line_of<H: WalkHost>(s: &H, space: &str, i: usize, side: Side, line: u32) -> Option<u32> {
    Notes { space: space.to_owned(), i }.ex(s)?.1.by_line.get(&(side, line)).copied()
}

/// The gutter's plus on a line of excerpt `i`: the cursor goes to the line and the composer opens under it.
pub fn plus<H: WalkHost>(s: &mut H, space: &str, i: usize, side: Side, line: u32, tx: &mut Tx) {
    let Some(k) = line_of(s, space, i, side, line) else { return };
    s.read_cursor_to(Stop::Line(i, k));
    if let Some(id) = s.change_front().map(str::to_owned) {
        s.read_note(&id, tx);
    }
}

/// What the kit's drag on the numbers did: the cursor goes to the line it began on, and the kit's own selection is the gesture's, so it is cleared when it ends (the cursor is the model's, and is what is drawn).
fn selected<H: WalkHost>(s: &mut H, space: &str, i: usize, ev: DiffSelectEvent) {
    let (r, ended) = match ev.phase {
        DiffSelectPhase::Active(Some(r)) => (r, false),
        DiffSelectPhase::Ended(Some(r)) => (r, true),
        _ => return,
    };
    let Some(k) = line_of(s, space, i, r.start.side, r.start.line) else { return };
    s.read_cursor_to(Stop::Line(i, k));
    if ended {
        state_mut(s, space, i).set_selection(None);
    }
}

/// The code of excerpt `i`: the kit's view, with the cards under lines and what a line carries. `width` is the width the code is drawn at (the card's, less its border).
pub fn code<H: WalkHost>(s: &H, p: &'static Pal, space: &str, i: usize, kx: &KitEx, width: f32) -> El {
    let quiet = without_outline(kit(p));
    let k = &*quiet;
    let (sg, sm) = (space.to_owned(), space.to_owned());
    let mut dv = DiffView::new(move |s: &H| state(s, &sg, i), move |s: &mut H| state_mut(s, &sm, i))
        .key(crate::excerpt::code_key(i))
        .look(diff_look(p, k))
        .syntax_theme(p.syntax.syntax(SyntaxTheme::from_kit(k), p.diff_add, p.diff_del))
        .code_font(ty::CODE_ROW)
        .fold_row(FoldRow::LineInfo)
        .labels(|label| match label {
            DiffLabel::UnmodifiedLines(1) => Some("1 unchanged line".to_owned()),
            DiffLabel::UnmodifiedLines(n) => Some(format!("{n} unchanged lines")),
            _ => None,
        })
        .whole(true)
        .sticky_headers(false)
        .header_height(0.0);
    let gutter = dv.annotation_gutter_w(&kx.state, i);
    let sp = space.to_owned();
    dv = dv.annotation({
        let sp = sp.clone();
        move |s: &H, a: &Annotation| {
            let Some((_, ex)) = (Notes { space: sp.clone(), i }).ex(s) else { return el() };
            let Some(card) = ex.kit.as_ref().and_then(|k| k.cards.get(&a.id)).copied() else { return el() };
            let band = rune::col().key(format!("kit-card-{}", a.id)).w_full().pl(gutter + 12.0).pr(12.0).fill(comment_bg(p));
            match card {
                // The remark's own band runs edge to edge: it takes back the padding the band gives it.
                Card::Remark(n) => ex.notes.get(n).map_or_else(el, |note| band.child(remark(p, i, n, note, a.at.line, gutter + 12.0))),
                Card::Row(r) => {
                    let card = s.line_card(p, &sp, r);
                    band.py(6.0).child(if matches!(r, Row::Compose { .. }) { rune::col().key(crate::read::READ_COMPOSE).w_full().child(card) } else { card })
                }
            }
        }
    });
    dv = dv.on_select_event({
        let sp = sp.clone();
        move |s: &mut H, ev: DiffSelectEvent, _tx: &mut Tx| selected(s, &sp, i, ev)
    });
    dv = dv.decorate_row(move |s: &H, meta: DiffRowMeta, row_el: El| {
        let Some((v, ex)) = (Notes { space: sp.clone(), i }).ex(s) else { return row_el };
        match (meta.kind, ex.kit.as_ref()) {
            (DiffRowKind::Line, Some(kx)) => line::<H>(v, p, &sp, i, ex, kx, (gutter, width), meta, row_el),
            // The separator above a hunk that does not start at line 1: the excerpt is the lines it quotes, so there is none.
            (DiffRowKind::Gap(_), _) => el().a11y_hidden().inert(),
            _ => row_el,
        }
    });
    let out = dv.build(s, k);
    // The syntax colours the build asked for go to the worker, whose answer is the one redraw for them.
    kx.hl.dispatch(s, kx.state.files());
    out
}

/// What a line of the excerpt carries, drawn over its row.
#[allow(clippy::too_many_arguments)]
fn line<H: WalkHost>(v: &CV<H>, p: &'static Pal, space: &str, i: usize, ex: &Ex, kx: &KitEx, (gutter, width): (f32, f32), meta: DiffRowMeta, row_el: El) -> El {
    // The line's side and number as the model has them: a removed line has an old number only, any other its new one.
    let at = meta.new_line.map(|n| (Side::New, n)).or(meta.old_line.map(|n| (Side::Old, n)));
    let Some((side, n)) = at else { return row_el };
    let k = ex.by_line.get(&(side, n)).copied();
    let noted = k.is_some_and(|k| ex.notes.iter().any(|note| note.line == k) || ex.place.is_some_and(|(f, h)| v.has_note(f as usize, h as usize, ex.first + k)));
    let carded = k.is_some_and(|k| ex.notes.iter().any(|note| note.line == k) || ex.has_cards_under(k));
    // A card under the line makes the row taller than the line: a mark is the line's own height, as many lines as it wraps to.
    let under_card = carded.then(|| kx.state.line_text(i, LineRef::new(side, n)).map_or(opencode_code_view::LINE_H, |t| drawn_h(t, true, code_col(width, gutter))));
    let st = &kx.state;
    // The lines the person is dragging over (the kit's selection) and the run the narration is on.
    let picked = st.selection().is_some_and(|r| match (st.row_of_line(i, r.start.side, r.start.line), st.row_of_line(i, r.end.side, r.end.line)) {
        (Some(a), Some(b)) => (a.min(b)..=a.max(b)).contains(&meta.index),
        _ => false,
    });
    let lit = k.is_some_and(|k| kx.lit.is_some_and(|(from, to)| (from..=to).contains(&k)));
    let on_cursor = k.is_some() && kx.cursor == k;
    // An excerpt is one column: a row is a line, which is added, removed or unchanged by the numbers it has.
    let kind = match (meta.old_line, meta.new_line) {
        (None, Some(_)) => LineKind::Added,
        (Some(_), None) => LineKind::Removed,
        _ => LineKind::Context,
    };
    let marks = LineMarks { kind, noted, seen: kx.seen.contains(&(side, n)), picked, lit, cursor: on_cursor, under_card, held: false };
    let Some(_) = k else { return mark_line(p, row_el, Part::Row, &marks) };
    // The plus: 24 pt to hit, in the gutter's last 11 and the code's padding after it, shown under the pointer and, quiet, on the cursor's line.
    let rest = if on_cursor { PlusRest::Quiet } else { PlusRest::Hidden };
    let sp = space.to_owned();
    mark_line(p, row_el, Part::Row, &marks).hover_group().child(plus_button(p, plus_at(gutter), "Add a note", "Add a note", rest, move |s: &mut H, tx: &mut Tx| plus(s, &sp, i, side, n, tx)).key("comment-plus"))
}
