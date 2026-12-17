//! What the model keeps out of its rows (whitespace-only pairs, a hunk folded to one row, hidden files) and so out of the kit's: that the rows cross both ways, that a file is the file the kit's header says,
//! and that the ranges of unchanged lines stay one fact between the model and the kit's shadow of its files.

use super::super::{drawn, ensure_if, rows_in_view};
use super::*;
use crate::codeview::CodeviewExt;
use crate::test_views::{ChangeView, home};
use rundr_change::fixture_commits;
use rundr_change::fixture_split::{self, PAIR};
use rundr_change::fixture_ws::{self, Reading};
use rundr_change::rows::Row;
use rundr_change::{Open, Want};
use rune_kit::diff::{DiffRowKind, Expand};
use std::collections::HashSet;

fn fresh(name: &str, loaded: impl FnOnce(&std::path::Path) -> rundr_change::Loaded) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, loaded(&root), None)
}

/// The whitespace fixture with "hide whitespace changes" on, drawn by the kit, in the layout asked for.
fn quiet_view(name: &str, split: bool) -> ChangeView {
    let mut v = fresh(name, |root| fixture_ws::loaded(root, Reading::Nothing));
    assert!(ensure_if(&mut v, true));
    v.set_hide_whitespace(true);
    if split {
        v.body.split = true;
        v.rebuild_rows();
        assert!(v.drawn_split(), "the layout the model draws is the split one");
    }
    v.code_sync();
    v
}

/// Every row of the kit is one row of the model, no two of the same, and every row of the model that is a line, a bar, a header or a note is a row of the kit: nothing that is not drawn is counted as
/// in view, and nothing that is drawn is lost to the dwell. And every row of the model that is a line is the line the kit marks for it, which is on the row that maps back to it.
fn assert_rows_cross(v: &mut ChangeView) {
    let mut seen = HashSet::new();
    let mut by: std::collections::HashMap<usize, rune_kit::diff::DiffRowMeta> = Default::default();
    for r in 0..drawn(v).row_count() {
        let meta = drawn(v).row_meta(r).expect("a row");
        let span = rows_in_view(v, r..r + 1);
        assert!(!span.is_empty(), "the kit's row {r} ({meta:?}) is a row of the model's");
        let at = span.start;
        assert!(seen.insert(at), "row {at} ({:?}) of the model is the kit's row {r} ({meta:?}) and no other ({:?})", v.body.rows[at], by[&at]);
        by.insert(at, meta);
        let file = v.views.review().kit.as_deref().map_or(meta.file, |kit| model_file(kit, meta.file));
        assert_eq!(v.body.rows[at].file(), file, "row {at} is in the file of the kit's row {r}");
        if meta.kind == DiffRowKind::FileHeader {
            assert_eq!(v.body.rows[at], Row::File(file as u32));
        }
    }
    let drawn_rows: HashSet<usize> = v.body.rows.iter().enumerate().filter(|(_, r)| !matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. } | Row::Code { .. })).map(|(i, _)| i).collect();
    assert_eq!(seen, drawn_rows, "the kit draws every row of the model that is a row of a diff");
    for (at, row) in v.body.rows.clone().into_iter().enumerate() {
        let Some(line) = super::super::map::cursor_line(row, v.body.diff.files()) else { continue };
        let kit = v.views.review().kit.as_deref().expect("the kit's");
        let line = kit_line(kit, line).unwrap_or_else(|| panic!("row {at} ({row:?}) is in a file the kit draws"));
        let r = drawn(v).row_of_line(line.file, line.at.side, line.at.line).unwrap_or_else(|| panic!("the kit has a row for {row:?} ({line:?})"));
        assert_eq!(rows_in_view(v, r..r + 1).start, at, "the kit's row of {row:?} is the model's row {at}");
    }
}

/// The rows of the whitespace fixture (a pair, a blank line, a hunk of nothing else) cross in both layouts, and the kit's lines are the lines of the model that are shown: the removed half of a pair is not
/// among them.
#[test]
fn rows_cross_with_whitespace_hidden_in_both_layouts() {
    for split in [false, true] {
        let mut v = quiet_view(if split { "quiet-split" } else { "quiet-unified" }, split);
        assert!(v.body.rows.iter().any(|r| matches!(r, Row::Ws { .. })), "a hunk is folded to one row");
        let shadow = v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()).expect("the kit draws a shadow of the files");
        assert!(!shadow.folds.is_empty());
        let removed_halves = (0..v.body.diff.files().len()).flat_map(|f| (0..v.body.diff.files()[f].hunks.len()).map(move |h| (f, h))).flat_map(|(f, h)| (0..v.body.diff.files()[f].hunks[h].lines.len()).map(move |i| (f, h, i))).filter(|&(f, h, i)| v.line_hidden(f, h, i)).count();
        assert!(removed_halves > 0, "the fixture has a pair drawn as one row");
        let kit_removed: usize = drawn(&v).files().iter().flat_map(|file| file.hunks.iter()).flat_map(|h| h.lines.iter()).filter(|l| l.kind == rune_kit::diff::LineKind::Removed).count();
        let model_removed: usize = v.body.diff.files().iter().flat_map(|file| file.hunks.iter()).flat_map(|h| h.lines.iter()).filter(|l| l.kind == rune_kit::diff::LineKind::Removed).count();
        assert!(kit_removed + removed_halves <= model_removed, "the removed halves of pairs are not in the kit's files ({kit_removed} + {removed_halves} of {model_removed})");
        assert_rows_cross(&mut v);
    }
}

/// Opening the folded hunk (its row's press) leaves the model and the kit with the same lines for it, and the rows still cross.
#[test]
fn opening_a_folded_hunk_changes_both_sides_to_the_same_lines() {
    let mut v = quiet_view("quiet-open", false);
    let Some((f, h)) = v.body.rows.iter().find_map(|r| if let Row::Ws { f, h } = *r { Some((f, h)) } else { None }) else { panic!("a folded hunk") };
    let lines_of = |v: &ChangeView| v.body.rows.iter().filter(|r| matches!(r, Row::Line { f: rf, h: rh, .. } if (*rf, *rh) == (f, h))).count();
    assert_eq!(lines_of(&v), 0, "a folded hunk has no row of its lines");
    v.open_quiet(f, h);
    assert!(v.code_sync());
    assert!(lines_of(&v) > 0 && !v.body.rows.contains(&Row::Ws { f, h }), "the model's rows are the hunk's lines");
    let shadow = v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()).expect("the shadow, still: pairs are hidden");
    assert!(!shadow.folds.values().any(|&(fh, _)| fh == h) || shadow.folds.keys().all(|&(ff, _)| ff != f as usize), "the kit has no row for the hunk now");
    assert_rows_cross(&mut v);
    // The kit draws the hunk's lines as the model has them as rows: a line of the hunk that has a row is a row of the kit.
    let kit_lines = (0..drawn(&v).row_count()).filter(|&r| rows_in_view(&v, r..r + 1).start < v.body.rows.len() && matches!(v.body.rows[rows_in_view(&v, r..r + 1).start], Row::Line { f: rf, h: rh, .. } if (rf, rh) == (f, h))).count();
    assert_eq!(kit_lines, lines_of(&v));
}

/// A hidden file has no row of the kit's; the files the kit draws are the model's that are listed, each with its own path (a header made for another file is a silent wrong answer), and a jump to a hidden
/// file lists it for the visit.
#[test]
fn hidden_files_are_not_in_the_kits_files_and_the_rest_keep_their_paths() {
    let mut v = fresh("quiet-hidden", fixture_commits::loaded_kinds);
    assert!(ensure_if(&mut v, true));
    v.set_hide_tests(true);
    v.code_sync();
    let hidden = v.hidden_files();
    assert!(!hidden.is_empty(), "the fixture has test files");
    let shadow = v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()).expect("the kit draws a shadow of the files");
    assert_eq!(shadow.state.files().len(), v.body.diff.files().len() - hidden.len());
    for (k, file) in shadow.state.files().iter().enumerate() {
        assert_eq!(file.path(), v.body.diff.files()[shadow.to_model[k]].path(), "the kit's file {k}");
        assert!(!hidden.contains(&(shadow.to_model[k] as u32)));
    }
    assert_rows_cross(&mut v);
    let first = *hidden.iter().min().expect("one") as usize;
    assert!(v.show_hidden(first));
    v.code_sync();
    assert!(drawn(&v).files().iter().any(|file| file.path() == v.body.diff.files()[first].path()), "the visited file is listed");
    assert_rows_cross(&mut v);
}

/// The ranges of unchanged lines are one fact: what the kit opens by its own separator in the shadow is the model's after a poll (its rows and its own state), and what the model opens by its commands is
/// open in the shadow.
#[test]
fn ranges_opened_in_the_shadow_and_in_the_model_are_the_same_ranges() {
    let mut v = fresh("quiet-gaps", fixture_split::loaded);
    assert!(ensure_if(&mut v, true));
    v.set_hide_whitespace(true);
    v.code_sync();
    assert!(v.views.review().kit.as_deref().is_some_and(|k| k.quiet.is_some()), "the split fixture has whitespace-only changes: the kit draws a shadow of the files");
    let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    v.texts_arrived(Want { file: 0, gap: 1, how: Open::Down }, Ok((old, new))).expect("the file's texts");
    v.code_sync();
    assert!(v.fold_every());
    v.code_sync();
    let same = |v: &ChangeView| {
        let kit = v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()).expect("a shadow");
        kit.to_model.iter().enumerate().all(|(k, &f)| (0..=v.body.diff.files()[f].hunks.len()).all(|gap| kit.state.hidden(k, gap) == v.body.diff.hidden(f, gap)))
    };
    assert!(same(&v), "after the texts and a fold of every range");
    let (model_gap, kit_gap) = (0, 1);
    // The model's own command.
    assert!(v.expand(0, model_gap, Expand::Up));
    v.rebuild_rows();
    v.code_sync();
    assert!(same(&v), "the shadow follows what the model opened");
    // The kit's own separator.
    let before = v.body.diff.hidden(0, kit_gap);
    let k = kit_file(v.views.review().kit.as_deref().unwrap(), 0).unwrap();
    drawn_mut_for_test(&mut v).expand(k, kit_gap, Expand::Down);
    assert!(v.code_sync());
    assert!(v.body.diff.hidden(0, kit_gap) < before, "what the kit opened is open in the model's own state");
    assert!(same(&v), "and the ranges are the same");
    assert!(v.body.rows.iter().any(|r| matches!(r, Row::Ctx { gap, .. } if *gap == kit_gap as u32)), "and a row of the model's for each line");
    // The model's own list of rows is looked up by the next poll after the one that read the kit's lines back.
    v.code_sync();
    assert_rows_cross(&mut v);
}

fn drawn_mut_for_test(v: &mut ChangeView) -> &mut rune_kit::diff::DiffState {
    super::super::drawn_mut(v)
}
