//! The ranges of unchanged lines ("N unchanged lines"): one fact, two readers. The kit owns what is hidden: its own separator opens a range on a press (`bind_expand`: the buttons, the words), and the
//! model's own commands (`z o`, expand all, a jump to a line) open ranges through the same `DiffState` (`Change::expand`). The model's rows are laid out from `Reveals` (how many lines are open at the
//! top and at the bottom of each range), which the kit keeps private and tells only as `hidden`. So after the kit moved, the model reads back what the kit shows (`read_back`) and lays its rows out again.
//!
//! What cannot be done without a hook upstream: the kit tells nothing when it opens a range, so the model learns it from `rev()` and `hidden()` and finds which lines are open by asking for the row of each
//! (`row_of_line`). The hook that would say it is `DiffView::on_expand(f: impl Fn(&mut S, usize /*file*/, usize /*gap*/, Expand /*Up, Down, All*/, bool /*around*/, &mut Tx))`, called after the kit opened;
//! and `on_fetch_text` would need to say which gap and how (`Fn(&mut S, file, gap, how, &mut Tx)`), since it says the file only and the kit's pending state is private.

use super::KitDoc;
use crate::cursor::CursorActs;
use crate::codeview::CodeviewExt;
use crate::prelude::*;
use rundr_change::rows::{self, Row};
use rundr_change::{Open, Want};
use rune::Tx;
use rune_kit::diff::{DiffState, EXPAND_STEP, Expand};

/// The signature over a hunk in the room of `chars` characters: whole where it fits, else up to its arguments ("pub fn read_header"), which says what it is without a cut in the middle of a type.
pub fn signature_in(signature: &str, chars: usize) -> &str {
    if signature.chars().count() <= chars {
        return signature;
    }
    match signature.find(['(', '{', '<']) {
        Some(at) if at > 0 => signature[..at].trim_end(),
        _ => signature,
    }
}

/// The lines the kit shows at the top and at the bottom of the range before hunk `gap` of file `f`: what `Reveals` records of what was opened.
pub fn opened(diff: &DiffState, f: usize, gap: usize) -> (u32, u32) {
    let Some(file) = diff.files().get(f) else { return (0, 0) };
    let (side, first, below) = rows::gap_range(file, gap);
    let shown = |n: u32| diff.row_of_line(f, side, n).is_some();
    let mut top = 0;
    while below.is_none_or(|b| first + top < b) && shown(first + top) {
        top += 1;
    }
    let mut bottom = 0;
    if let Some(b) = below {
        while first + top + bottom < b && shown(b - 1 - bottom) {
            bottom += 1;
        }
    }
    (top, bottom)
}

/// Whether two records of what is open say the same: equal, or, for a range open to its last line, the same number of lines (the kit counts them all from the top, the model's `Up` from the bottom).
fn same(a: (u32, u32), b: (u32, u32), hidden: Option<u32>) -> bool {
    a == b || (hidden == Some(0) && a.0 + a.1 == b.0 + b.1)
}

/// The steps that open the same lines again, for the history the model replays when a file's texts arrive and the kit's folds are made again: the whole range, or as many steps from each end.
pub(super) fn steps(f: usize, gap: usize, was: (u32, u32), now: (u32, u32), all: bool) -> Vec<(usize, usize, Expand)> {
    if all {
        return vec![(f, gap, Expand::All)];
    }
    let n = |from: u32, to: u32| to.saturating_sub(from).div_ceil(EXPAND_STEP) as usize;
    let mut out = vec![(f, gap, Expand::Down); n(was.0, now.0)];
    out.extend(vec![(f, gap, Expand::Up); n(was.1, now.1)]);
    out
}

/// Brings the model's record of the open lines up to what the kit shows, when the kit's view moved. The cursor goes to the bar the lines opened from, as a press on one of its buttons puts it. True when
/// the model's rows were laid out again. While the kit draws a shadow of the files (`quiet`), what it opened is also opened in the model's own state, and what the model opened by its own commands
/// is opened in the shadow.
pub fn read_back<V: ReviewViews>(v: &mut Change<V>, kit: &mut KitDoc, files_changed: bool) -> bool {
    let shadow = kit.quiet.is_some();
    let mut moved = Vec::new();
    {
        let diff = match kit.quiet.as_deref() {
            Some(q) => &q.state,
            None => super::model(v),
        };
        let rev = diff.rev();
        if kit.gaps_rev != rev || files_changed {
            kit.gaps_rev = rev;
            let known = !files_changed && kit.hidden.len() == diff.files().len();
            let mut hidden: Vec<Vec<Option<u32>>> = Vec::with_capacity(diff.files().len());
            for (k, file) in diff.files().iter().enumerate() {
                let f = super::quiet::model_file(kit, k);
                let now: Vec<Option<u32>> = (0..=file.hunks.len()).map(|gap| diff.hidden(k, gap)).collect();
                // A folded file has no rows of its lines to ask about: what it shows is read when it opens.
                if known && !diff.collapsed(k) {
                    for (gap, &h) in now.iter().enumerate() {
                        if kit.hidden[k].get(gap) == Some(&h) {
                            continue;
                        }
                        let shown = opened(diff, k, gap);
                        let was = v.body.reveals.get(f, gap);
                        if !same(shown, was, h) {
                            moved.push((f, gap, was, shown, h == Some(0)));
                        }
                    }
                }
                hidden.push(if known && diff.collapsed(k) { kit.hidden[k].clone() } else { now });
            }
            kit.hidden = hidden;
        }
    }
    let first = moved.first().map(|&(f, gap, ..)| (f, gap));
    for (f, gap, was, now, all) in moved {
        v.body.reveals.set(f, gap, now);
        let opening = steps(f, gap, was, now, all);
        if shadow {
            for &(f, gap, how) in &opening {
                // The model's own state, which is not what is drawn here: what the kit opened in the shadow is opened in it too.
                v.body.diff.expand(f, gap, how);
            }
        }
        v.body.history.extend(opening);
    }
    if let Some((f, gap)) = first {
        if let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) {
            v.nav.cursor = i;
        }
        v.lesson.rail.focus = false;
        v.rebuild_rows();
    }
    let mirrored = super::quiet::mirror(v, kit, files_changed);
    if let (true, Some(q)) = (mirrored, kit.quiet.as_deref()) {
        // What the shadow now shows is what the model shows: the next read starts from that.
        kit.gaps_rev = q.state.rev();
        kit.hidden = q.state.files().iter().enumerate().map(|(k, file)| (0..=file.hunks.len()).map(|gap| q.state.hidden(k, gap)).collect()).collect();
    }
    first.is_some() || mirrored
}

/// A press on a separator of a file whose texts are not there yet. The kit says only the file (`on_fetch_text`), and keeps which range was pressed and how (`GapFold::Pending { how }`) to itself, so
/// the press cannot be answered as it was made: asked what would open, the model would guess. What is done instead is the same for every press: the ranges of the file that wait in the kit
/// (`gap_pending`; with two pressed before the texts came, both) are remembered and, when the texts arrive, opened whole ([`texts_arrived`]). Upstream, `on_fetch_text(file, gap, how)` would let
/// the model open exactly what was pressed.
pub fn fetch<H: ReviewHost>(s: &mut H, space: &str, kit_file: usize, tx: &mut Tx) {
    let Some(want) = s.view_mut(space).and_then(|v| press(v, kit_file)) else { return };
    s.fetch_texts(space, want, tx);
}

/// What a press on a separator of the kit's file `kit_file` asks for: the pending ranges are remembered, the cursor goes to the first one's bar, and the first is what to fetch for.
pub(super) fn press<V: ReviewViews>(v: &mut Change<V>, kit_file: usize) -> Option<Want> {
    let f = super::quiet::model_file_of(v, kit_file);
    let hunks = super::model(v).files().get(f).map_or(0, |file| file.hunks.len());
    let waiting: Vec<usize> = (0..=hunks).filter(|&g| super::drawn(v).gap_pending(kit_file, g)).collect();
    let &gap = waiting.first()?;
    let kit = &mut v.views.review_mut().kit;
    for &g in &waiting {
        if !kit.pressed.contains(&(f, g)) {
            kit.pressed.push((f, g));
        }
    }
    if let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) {
        v.nav.cursor = i;
    }
    Some(Want { file: f, gap, how: Open::All })
}

/// The texts of a file arrived (`CursorActs::texts_arrived`): the model's own `Change::texts_arrived`, with two things the kit needs around it. Before it, what the kit opened since the last poll is read
/// into the model: the files are made again by it, with the model's own record of the open ranges replayed over them, and a range that is only in the kit would be lost. After it, every range of the
/// file that was pressed while the texts were on their way ([`fetch`]) is opened whole.
pub fn texts_arrived<V: ReviewViews>(v: &mut Change<V>, want: Want, texts: Result<(String, String), String>) -> Result<(), String> {
    v.code_sync();
    let pressed = std::mem::take(&mut v.views.review_mut().kit.pressed);
    let (mine, others): (Vec<_>, Vec<_>) = pressed.into_iter().partition(|&(f, _)| f == want.file);
    v.views.review_mut().kit.pressed = others;
    let arrived = v.texts_arrived(want, texts);
    if arrived.is_ok() {
        for (file, gap) in mine {
            let _ = v.open(Want { file, gap, how: Open::All });
        }
    }
    arrived
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_change::rows::{Reveals, build_rows};
    use rune_kit::diff::FileDiff;
    use std::collections::HashSet;

    fn diff() -> DiffState {
        let old: String = (1..=100).map(|n| format!("line {n}\n")).collect();
        let new = old.replace("line 10\n", "line ten\n").replace("line 60\n", "line sixty\n");
        DiffState::new(vec![FileDiff::from_texts("big.txt", &old, &new)])
    }

    /// The kit opens ranges by itself (a press on its separator, `Around`, a shift press, `scroll_to_line`): what is read back is what the model's own opening would have recorded for the same
    /// lines, and the rows laid out from it are the lines the kit has.
    #[test]
    fn what_the_kit_opened_by_itself_is_read_back_as_what_the_model_records() {
        let mut kit = diff();
        let mut model = diff();
        let mut reveals = Reveals::new(model.files());
        let gaps = kit.files()[0].hunks.len() + 1;
        assert_eq!(gaps, 3, "the file has a range above its first hunk, one between and one after");
        for (gap, how) in [(0, Expand::Up), (1, Expand::Down), (1, Expand::Up), (2, Expand::Down)] {
            kit.expand(0, gap, how);
            assert!(reveals.expand(&mut model, 0, gap, how), "the model's opening moves too");
            assert!(same(opened(&kit, 0, gap), reveals.get(0, gap), kit.hidden(0, gap)), "gap {gap} after {how:?}: {:?} against {:?}", opened(&kit, 0, gap), reveals.get(0, gap));
        }
        // The same by the words, on a range of its own: both ends at once. The model's own opening knows no such step: two of its own make the same.
        let (mut around, mut other) = (diff(), diff());
        let mut other_reveals = Reveals::new(other.files());
        around.request_expand_around(0, 1);
        assert!(other_reveals.expand(&mut other, 0, 1, Expand::Down) && other_reveals.expand(&mut other, 0, 1, Expand::Up));
        assert_eq!(opened(&around, 0, 1), other_reveals.get(0, 1));
        assert_eq!(opened(&around, 0, 1), (20, 20));
        // A range the kit opened whole is all at the top, as the model records it.
        kit.expand(0, 2, Expand::All);
        assert!(reveals.expand(&mut model, 0, 2, Expand::All));
        assert!(same(opened(&kit, 0, 2), reveals.get(0, 2), kit.hidden(0, 2)));
        // And the model laid out from what was read back has the kit's rows: the same lines, the same bars.
        let mut read = Reveals::new(kit.files());
        (0..gaps).for_each(|g| read.set(0, g, opened(&kit, 0, g)));
        let rows = build_rows(&kit, &read, &Default::default(), None, None, &HashSet::new());
        let ctx = rows.iter().filter(|r| matches!(r, Row::Ctx { .. })).count();
        let bars = rows.iter().filter(|r| matches!(r, Row::Bar { .. })).count();
        let kit_lines = (0..kit.row_count()).filter_map(|r| kit.row_meta(r)).filter(|m| m.kind == rune_kit::diff::DiffRowKind::Line).count();
        let hunk_lines: usize = kit.files()[0].hunks.iter().map(|h| h.lines.len()).sum();
        assert_eq!(ctx + hunk_lines, kit_lines, "every line the kit draws is a row of the model's");
        let kit_gaps = (0..kit.row_count()).filter_map(|r| kit.row_meta(r)).filter(|m| matches!(m.kind, rune_kit::diff::DiffRowKind::Gap(_))).count();
        assert_eq!(bars, kit_gaps, "and a bar for each separator the kit draws");
    }

    #[test]
    fn the_steps_that_open_the_same_lines_again() {
        assert_eq!(steps(0, 1, (0, 0), (20, 20), false), vec![(0, 1, Expand::Down), (0, 1, Expand::Up)]);
        assert_eq!(steps(0, 1, (20, 0), (40, 0), false), vec![(0, 1, Expand::Down)]);
        assert_eq!(steps(2, 0, (0, 5), (0, 100), true), vec![(2, 0, Expand::All)]);
    }
}
