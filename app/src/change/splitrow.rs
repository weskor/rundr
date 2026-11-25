//! A line of code in the split layout: two halves in one row, the old half's grid (bar, A, its gutter, its text), a one point divider and
//! the new half's (its bar, its gutter, its text). The grid is `layout.rs`'s; what is on the halves is the unified row's own parts
//! (`view::wash`, `first_col`, `number`, `text_cell`), so a half looks like the unified line of the same kind in every change style.
//!
//! A row stands for one or two lines of a hunk ([`super::split::Pair`]): a changed pair has the removed line left and the added line
//! right with the words that changed marked on both; a pure removal has an empty right half and a pure addition an empty left one (the
//! kit's `layer_01`, the surface colour of a card, so the cell reads as "nothing here" and not as a blank line); an unchanged line is on
//! both halves with the new side's colours. Under "hide whitespace changes" a whitespace-only pair is one row of unmarked, untinted halves.
//! The model under it is the unified one's: the cursor, the dwell, selections and notes name the same lines, and a half's number is a
//! press target that selects its own line.

use super::layout::{self, DIVIDER};
use super::view::{CodeLine, LINE_H, Look, cursor_mark, first_col, kind_word, mark_slot, number, number_color, text_cell, wash};
use super::split::Pair;
use super::ChangeView;
use rune::{Color, El, col, el, row};
use rune_kit::diff::{LineKind, Side};
use rundr_explain::whitespace::Ws;
use std::ops::Range;

/// An unchanged line opened from a range: the same text on both halves, the old and the new number.
pub(super) fn ctx_row(v: &ChangeView, l: &Look, i: usize, f: usize, old: u32, new: u32, here: bool) -> El {
    let text = v.ctx_text(f, new);
    let colours = v.ctx_colours(f, new);
    let half = |old: Option<u32>, new: Option<u32>| CodeLine { kind: LineKind::Context, old, new, code: text, colours: &colours, words: &[], no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: false, quiet: false };
    let (hits, here_col) = v.hits(i);
    let marks = hit_marks(l, &hits, here_col, None, Side::New);
    let (left, right) = (half(Some(old), None), half(None, Some(new)));
    halves(v, l, i, Some(&left), Some(&right), Parts { here, seen: false, credit: None, note: false, thread: None, quiet: false, label: format!("unchanged line {new}: {text}"), old_hits: marks.clone(), new_hits: marks })
}

/// The words that changed inside line `idx` of a row, which are marked on its half: the kit's, against the line it paired with. Where the
/// pair here is another (a whitespace-only one, which is untinted and has no marked words) they are not this pair's, and nothing is marked.
fn marked_words(lines: &[rune_kit::diff::Line], pair: Pair, quiet: bool, idx: u32, old_side: bool) -> &[Range<usize>] {
    let ln = &lines[idx as usize];
    let other = if pair.is_change() { Some(if old_side { pair.new } else { pair.old }.unwrap_or(idx)) } else { None };
    if !quiet && ln.pair.map(|p| p as u32) == other { &ln.changes } else { &[] }
}

/// The words marked on the old half and on the new half of the row of line `line` of hunk `h` of file `f`.
#[cfg(test)]
pub(super) fn words_of(v: &ChangeView, f: usize, h: usize, line: u32) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let lines = &v.diff.files()[f].hunks[h].lines;
    let pair = v.pair_at(f, h, line);
    let quiet = pair.lines().all(|x| v.quiet_class(f, h, x as usize) != Ws::No);
    let half = |idx: Option<u32>, old_side: bool| idx.map_or_else(Vec::new, |i| marked_words(lines, pair, quiet, i, old_side).to_vec());
    (half(pair.old, true), half(pair.new, false))
}

/// Line `line` of hunk `h` of file `f` and the line it shares its row with.
pub(super) fn line_row(v: &ChangeView, l: &Look, i: usize, f: usize, h: usize, line: usize, here: bool) -> El {
    let lines = &v.diff.files()[f].hunks[h].lines;
    let pair = v.pair_at(f, h, line as u32);
    // A whitespace-only pair (or blank line), while those are hidden: untinted, no marked words, a faint mark in column A.
    let quiet = pair.lines().all(|x| v.quiet_class(f, h, x as usize) != Ws::No);
    let colours: Vec<_> = pair.lines().map(|x| (x, v.line_colours(f, h, x as usize))).collect();
    let colours_of = |x: u32| colours.iter().find(|(y, _)| *y == x).map_or(&[][..], |(_, c)| c.as_slice());
    let change = pair.is_change();
    let half = |idx: u32, old_side: bool| {
        let ln = &lines[idx as usize];
        CodeLine {
            kind: if quiet { LineKind::Context } else { ln.kind },
            old: if old_side { ln.old } else { None },
            new: if old_side { None } else { ln.new },
            code: &ln.text,
            colours: colours_of(idx),
            words: marked_words(lines, pair, quiet, idx, old_side),
            no_newline: ln.no_newline,
            seen: false,
            note: false,
            selected: v.selected(f as u32, h as u32, idx),
            emphasised: v.emphasised(f as u32, h as u32, idx),
            selectable: true,
            buffer: false,
            quiet,
        }
    };
    let (left, right) = (pair.old.map(|x| half(x, true)), pair.new.map(|x| half(x, false)));
    let (hits, here_col) = v.hits(i);
    // The search looks through a changed pair as one text, the old half's and then the new half's (`ChangeView::text_of`).
    let joined = change.then(|| lines[pair.old.unwrap_or(0) as usize].text.len());
    let (seen, note) = pair.lines().fold((false, false), |(s, n), x| (s || v.line_seen(f, h, x as usize), n || v.has_note(f, h, x)));
    let label = match (&left, &right) {
        (Some(a), Some(b)) if change => format!("{}, lines {} to {}: {} to {}", if quiet { "whitespace-only change" } else { "changed" }, a.old.unwrap_or(0), b.new.unwrap_or(0), a.code, b.code),
        (Some(a), Some(b)) => format!("{} line {}: {}", kind_word(a.kind), b.new.or(a.old).unwrap_or(0), b.code),
        (Some(a), None) => format!("{} line {}: {}", if quiet { "whitespace-only change" } else { kind_word(a.kind) }, a.old.unwrap_or(0), a.code),
        (None, Some(b)) => format!("{} line {}: {}", if quiet { "whitespace-only change" } else { kind_word(b.kind) }, b.new.unwrap_or(0), b.code),
        (None, None) => String::new(),
    };
    let credit = pair.lines().find_map(|x| v.line_credit(f, h, x as usize));
    // A thread under either line of the pair: the one that waits for an answer wins.
    let thread = pair.lines().filter_map(|x| v.thread_mark(f, h, x)).min();
    let parts = Parts { here, seen, credit, note, thread, quiet, label, old_hits: hit_marks(l, &hits, here_col, joined, Side::Old), new_hits: hit_marks(l, &hits, here_col, joined, Side::New) };
    halves(v, l, i, left.as_ref(), right.as_ref(), parts)
}

/// The search hits that fall on one half of a row, as byte ranges of that half's text with the colour each is drawn in. `joined` is the old
/// half's length when the row's text is the old half and the new half with a line break between; without it the text is the one line both
/// halves show (or the one half there is).
fn hit_marks(l: &Look, hits: &[super::rows::Hit], here_col: Option<usize>, joined: Option<usize>, side: Side) -> Vec<(Range<usize>, Color)> {
    hits.iter()
        .filter_map(|h| {
            let colour = if here_col == Some(h.col) { l.hit_here } else { l.hit };
            match (joined, side) {
                (None, _) => Some((h.col..h.col + h.len, colour)),
                (Some(n), Side::Old) => (h.col + h.len <= n).then(|| (h.col..h.col + h.len, colour)),
                (Some(n), Side::New) => (h.col > n).then(|| (h.col - n - 1..h.col - n - 1 + h.len, colour)),
            }
        })
        .collect()
}

/// What a row is besides its halves.
struct Parts {
    here: bool,
    seen: bool,
    /// The commit (seven characters) whose reading made the line count as seen.
    credit: Option<String>,
    note: bool,
    /// A thread of the request's discussion is under a line of the row (see `ChangeView::thread_mark`).
    thread: Option<bool>,
    quiet: bool,
    label: String,
    old_hits: Vec<(Range<usize>, Color)>,
    new_hits: Vec<(Range<usize>, Color)>,
}

/// The row: old gutter, old text, the divider, new gutter, new text. A missing half is an empty cell in the surface colour (in the cursor's
/// colour on the cursor row, so the row reads as one).
fn halves(v: &ChangeView, l: &Look, i: usize, old: Option<&CodeLine>, new: Option<&CodeLine>, parts: Parts) -> El {
    let digits = v.gutter_digits();
    let empty = |here: bool| if here { (l.cursor, l.cursor_gutter) } else { (l.header_bg, l.header_bg) };
    let (old_fill, old_gutter_fill) = old.map_or_else(|| empty(parts.here), |c| wash(l, c, parts.here));
    let (new_fill, new_gutter_fill) = new.map_or_else(|| empty(parts.here), |c| wash(l, c, parts.here));
    // A line is pressed on its own half's number: the old line on the left, the new line on the right.
    let numbers = |c: Option<&CodeLine>, side: Side| {
        let n = c.and_then(|c| if side == Side::Old { c.old } else { c.new });
        let colour = c.map_or(l.faint, |c| number_color(l, c.kind));
        number(l, n, digits, colour, c.filter(|c| c.selectable).map(|_| (i, side)))
    };
    let bar = |c: Option<&CodeLine>| c.map_or_else(|| col().key("bar").w(l.bar).self_stretch().a11y_hidden(), |c| first_col(l, c.kind));
    let old_gutter = row()
        .key("gutter")
        .self_stretch()
        .items_stretch()
        .fill(old_gutter_fill)
        .child(bar(old))
        .child(mark_slot(l, parts.seen, parts.note, parts.thread, parts.quiet, None, parts.credit.as_deref()))
        .child(numbers(old, Side::Old).key("no"))
        .sticky_left(0.0);
    let new_gutter = row().key("gutter-new").self_stretch().items_stretch().fill(new_gutter_fill).child(bar(new).key("bar-new")).child(numbers(new, Side::New).key("nn"));
    // The old half's cell has a width of its own once the view is laid out (whole points, so the divider stands on a pixel); the new half's takes
    // what is left, which is the same or a point more.
    let cell = |c: Option<&CodeLine>, hits: Vec<(Range<usize>, Color)>, text_key: &'static str, key: &'static str, fill: Color, width: Option<f32>| {
        let cell = match (c, width) {
            (Some(c), width) => text_cell(l, c, hits, text_key, width),
            (None, Some(w)) => col().w(w).min_w(0.0).pl(layout::TEXT_PAD).pr(layout::TRAIL),
            (None, None) => col().grow(1.0).min_w(0.0).pl(layout::TEXT_PAD).pr(layout::TRAIL),
        };
        cell.self_stretch().fill(fill).key(key)
    };
    let half = Some(l.half).filter(|w| *w > 0.0);
    let mut r = row().w_full().min_h(LINE_H).items_start().hover(l.hover).role("listitem").label(parts.label.clone());
    if parts.seen {
        r = r.description("Seen");
    }
    let selected = [old.is_some_and(|c| c.selected), new.is_some_and(|c| c.selected)];
    if selected[0] || selected[1] {
        r = r.description("Selected");
    }
    let mut r = r
        .child(old_gutter)
        .child(cell(old, parts.old_hits, "text", "code", old_fill, half))
        .child(col().key("divider").w(DIVIDER).self_stretch().fill(l.border).a11y_hidden())
        .child(new_gutter)
        .child(cell(new, parts.new_hits, "text-new", "code-new", new_fill, None));
    // The tint is the look; these are the marks a script finds the selected rows and their halves by (a row with a selected line on both
    // halves is one row with one `selected`).
    if selected[0] || selected[1] {
        r = r.child(el().key("selected").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden());
    }
    if selected[0] {
        r = r.child(el().key("selected-old").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden());
    }
    if selected[1] {
        r = r.child(el().key("selected-new").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden());
    }
    if parts.here { r.child(cursor_mark(l)) } else { r }
}
