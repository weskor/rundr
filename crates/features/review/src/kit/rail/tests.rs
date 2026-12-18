//! What the rail shows and where a click lands, as pure arithmetic over the kit's own rows. A rail that is wrong sends a click to the wrong place or shows a change where there is none: so the bands
//! are compared with the lines the rows carry (an oracle that reads the rows and the hunks, never the summary's own code), through every change of the rows (a fold, the layout, one file alone,
//! what the model hides).

use super::index::{BUCKETS, Hit, Index, Kind, Key, TICKS, row_to_bucket, row_to_tick, scrub_row};
use super::jump::{nearest, to_row};
use super::thumb::{aim, rows_rect, scroll_rect, top_row};
use super::{WIDTH, notes};
use crate::host::ReviewViews;
use crate::kit::drawn;
use crate::traits::*;
use crate::kit::find;
use crate::test_views::{ChangeView, home};
use rundr_change::fixture_split::{self, HATCH};
use rundr_explain::kinds::Kind as FileKind;
use rundr_change::fixture_ws::{self, Reading};
use rundr_change::rows::Row;
use rune_kit::diff::{DiffMode, DiffRowKind, DiffState, FileDiff, LineKind, LineRef, Side};
use std::collections::BTreeSet;

fn lines(prefix: &str, n: usize) -> String {
    (1..=n).map(|i| format!("{prefix} {i}\n")).collect()
}

/// Three files: `a` has two changes far apart (a line rewritten at 10 and at 60 of 100), `b` has lines added (after 30 of 40), `c` has lines removed (20 and 21 of 40).
fn files() -> Vec<FileDiff> {
    let a = lines("a", 100);
    let a2 = a.replace("a 10\n", "a ten\n").replace("a 60\n", "a sixty\n");
    let b = lines("b", 40);
    let b2 = b.replace("b 30\n", "b 30\nb new 1\nb new 2\nb new 3\n");
    let c = lines("c", 40);
    let c2 = c.replace("c 20\nc 21\n", "");
    vec![FileDiff::from_texts("a.txt", &a, &a2), FileDiff::from_texts("b.txt", &b, &b2), FileDiff::from_texts("c.txt", &c, &c2)]
}

fn key(st: &DiffState) -> Key {
    Key::new(st, 0, 0, 0, 0)
}

fn index(st: &DiffState) -> Index {
    Index::build(st, &[], &[], key(st))
}

/// The rows of the kit that carry a changed line, by what the rows and hunks say, with whether each is an added line, a removed one or (a split row) both.
fn changed(st: &DiffState) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    for r in 0..st.row_count() {
        let m = st.row_meta(r).expect("a row");
        if m.kind != DiffRowKind::Line {
            continue;
        }
        let file = &st.files()[m.file];
        let kind_on = |side: Side, n: Option<u32>| {
            let n = n?;
            file.hunks.iter().flat_map(|h| &h.lines).find(|l| if side == Side::New { l.new == Some(n) && l.kind != LineKind::Removed } else { l.old == Some(n) && l.kind == LineKind::Removed }).map(|l| l.kind)
        };
        let mut mask = 0;
        for kind in [kind_on(Side::Old, m.old_line), kind_on(Side::New, m.new_line)].into_iter().flatten() {
            match kind {
                LineKind::Added => mask |= 1,
                LineKind::Removed => mask |= 2,
                LineKind::Context => {}
            }
        }
        if mask != 0 {
            out.push((r, mask));
        }
    }
    out
}

/// What the bands must cover: the buckets of each run of changed rows (consecutive rows are one run), and the kind each is: the oracle for the bands.
fn expected(st: &DiffState) -> Vec<(usize, u8)> {
    let total = st.row_count();
    let rows = changed(st);
    let mut buckets: std::collections::BTreeMap<usize, u8> = Default::default();
    let mut i = 0;
    while i < rows.len() {
        let mut j = i;
        let mut mask = rows[i].1;
        while j + 1 < rows.len() && rows[j + 1].0 == rows[j].0 + 1 {
            j += 1;
            mask |= rows[j].1;
        }
        for b in row_to_bucket(rows[i].0, total)..=row_to_bucket(rows[j].0, total) {
            *buckets.entry(b).or_default() |= mask;
        }
        i = j + 1;
    }
    buckets.into_iter().collect()
}

/// The buckets the bands cover, with the kind of each as a mask.
fn covered(idx: &Index) -> Vec<(usize, u8)> {
    idx.bands.iter().flat_map(|b| (usize::from(b.start)..usize::from(b.end)).map(move |k| (k, match b.kind { Kind::Added => 1, Kind::Removed => 2, Kind::Mixed => 3 }))).collect()
}

/// The bands are where the changed lines are, as the rows have them: and each band's anchor is a row that carries a change.
fn assert_bands_are_the_changes(st: &DiffState, what: &str) {
    let idx = index(st);
    assert_eq!(idx.rows, st.row_count(), "{what}: the rows it was made of");
    // A bucket holds several rows when the diff is long: the kind a band has is the union of its rows'. Compared as the oracle's, bucket by bucket.
    assert_eq!(covered(&idx), expected(st), "{what}: the bands are the changed lines' buckets, by kind");
    let rows: BTreeSet<usize> = changed(st).into_iter().map(|(r, _)| r).collect();
    for b in &idx.bands {
        assert!(rows.contains(&(b.anchor as usize)), "{what}: the band at {}..{} anchors at row {}, which carries no change", b.start, b.end, b.anchor);
    }
    assert_eq!(idx.is_empty(), rows.is_empty(), "{what}");
}

#[test]
fn the_bands_of_a_change_are_where_its_added_and_removed_lines_are() {
    let st = DiffState::new(files());
    assert!(changed(&st).iter().any(|&(_, m)| m == 1) && changed(&st).iter().any(|&(_, m)| m == 2), "the fixture has added lines and removed ones");
    assert_bands_are_the_changes(&st, "unified");
    let kinds: BTreeSet<Kind> = index(&st).bands.iter().map(|b| b.kind).collect();
    assert!(kinds.contains(&Kind::Added) && kinds.contains(&Kind::Removed), "a pure addition is an added band and a pure removal a removed one: {kinds:?}");
}

#[test]
fn the_split_layout_moves_the_bands_as_it_moved_the_rows() {
    let mut st = DiffState::new(files());
    let unified = (st.row_count(), covered(&index(&st)));
    st.set_mode(DiffMode::Split);
    assert_bands_are_the_changes(&st, "split");
    assert_ne!((st.row_count(), covered(&index(&st))), unified, "a rewritten line is two rows in unified and one in split: the rows moved, and the bands with them");
    // A pair of a removed and an added line is a mixed band in split, and a mixed one in unified too.
    assert!(index(&st).bands.iter().any(|b| b.kind == Kind::Mixed), "the rewritten lines");
}

#[test]
fn folding_a_file_takes_its_bands_away_and_moves_the_others() {
    let mut st = DiffState::new(files());
    let whole = index(&st);
    st.set_collapsed(0, true);
    assert_bands_are_the_changes(&st, "a folded");
    let folded = index(&st);
    assert!(folded.rows < whole.rows);
    // The folded file's two changes are gone: what is left are the other files' (their rows are all after the folded file's header).
    let header = (0..st.row_count()).find(|&r| st.row_meta(r).is_some_and(|m| m.kind == DiffRowKind::FileHeader && m.file == 0)).unwrap();
    assert!(folded.bands.iter().all(|b| b.anchor as usize > header), "no band is in the folded file");
    assert_ne!(key(&st), Key::new(&DiffState::new(files()), 0, 0, 0, 0), "and the summary is made again");
    st.set_collapsed(0, false);
    assert_eq!(covered(&index(&st)), covered(&whole), "unfolded, the bands are back where they were");
}

#[test]
fn one_file_shown_alone_has_only_its_own_bands() {
    let mut st = DiffState::new(files());
    st.show_only(Some(1));
    assert_bands_are_the_changes(&st, "one file alone");
    let alone = index(&st);
    assert_eq!(alone.bands.iter().map(|b| b.kind).collect::<BTreeSet<_>>(), BTreeSet::from([Kind::Added]), "file b only adds");
    assert!(alone.bands.iter().map(|b| u32::from(b.adds)).sum::<u32>() == 3, "its three added lines");
    // The marks of the other files are not on it: a note and a match in file a (kit file 0) have no row.
    let at = LineRef::new(Side::New, 10);
    let found = Hit { file: 0, side: Side::New, line: 10, active: true };
    let idx = Index::build(&st, &[(0, at)], &[found], key(&st));
    assert!(idx.notes.is_empty() && idx.finds.is_empty(), "a line of a file that is not shown has no tick");
}

#[test]
fn what_the_model_hides_moves_the_bands_with_the_rows_the_kit_draws() {
    let root = home("rail-quiet").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_ws::loaded(&root, Reading::Nothing), None);
    v.code_sync();
    let shown = (drawn(&v).row_count(), changed(drawn(&v)).len());
    assert_bands_are_the_changes(drawn(&v), "everything shown");
    assert!(v.set_hide_whitespace(true));
    v.code_sync();
    // The state the kit draws is another one now: its whitespace-only pairs are unchanged lines.
    let hidden = (drawn(&v).row_count(), changed(drawn(&v)).len());
    assert!(hidden.1 < shown.1, "whitespace-only changes are no change in the rows: {hidden:?} against {shown:?}");
    assert_bands_are_the_changes(drawn(&v), "whitespace hidden");
}

#[test]
fn a_hidden_file_has_no_band() {
    let root = home("rail-hidden").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    v.code_sync();
    let files = drawn(&v).files().len();
    assert_bands_are_the_changes(drawn(&v), "everything shown");
    assert!(v.set_hide_whitespace(true));
    v.kinds.kind_map.insert(HATCH.to_owned(), FileKind::Tests);
    assert!(v.set_hide_tests(true));
    v.code_sync();
    assert_eq!(drawn(&v).files().len(), files - 1, "the kit does not draw the hidden file");
    assert_bands_are_the_changes(drawn(&v), "a file hidden");
}

/// A fraction of the track maps to the row a click lands on: the first row at the top, the last at the bottom, and every row's own fraction lands on that row (a folded file's one row among them).
#[test]
fn a_fraction_of_the_track_is_the_row_a_click_there_lands_on() {
    let mut st = DiffState::new(files());
    st.set_collapsed(1, true);
    let total = st.row_count();
    assert_eq!(scrub_row(total, 0.0), 0);
    assert_eq!(scrub_row(total, 1.0), total - 1, "the bottom of the track is the last row");
    assert_eq!(scrub_row(total, -3.0), 0);
    assert_eq!(scrub_row(total, 9.0), total - 1);
    assert_eq!(scrub_row(total, f32::NAN), 0);
    assert_eq!(scrub_row(1, 0.7), 0);
    assert_eq!(scrub_row(0, 0.7), 0);
    let folded = (0..total).find(|&r| st.row_meta(r).is_some_and(|m| m.kind == DiffRowKind::FileHeader && m.file == 1)).expect("the folded file's header");
    for r in 0..total {
        assert_eq!(scrub_row(total, r as f32 / (total - 1) as f32), r, "the fraction of row {r} lands on it");
    }
    // In the folded stretch (a header's one row) a click lands on the header, whichever part of its slice it is on.
    let slice = (folded as f32 - 0.49) / (total - 1) as f32..=(folded as f32 + 0.49) / (total - 1) as f32;
    for f in [*slice.start(), (slice.start() + slice.end()) / 2.0, *slice.end()] {
        assert_eq!(scrub_row(total, f), folded, "{f} is the folded file's row");
    }
    // The rail's own click: no marker, so the proportional row.
    assert_eq!(Index::build(&st, &[], &[], key(&st)).click_row(0.5), scrub_row(total, 0.5));
}

#[test]
fn a_click_near_a_marker_lands_on_the_marker_and_elsewhere_on_the_row_that_far_down() {
    let st = DiffState::new(files());
    let total = st.row_count();
    let idx = index(&st);
    // A narrow band is a marker: a click on it lands on its first row, which carries the change.
    let narrow = idx.bands.iter().find(|b| b.end - b.start <= 4).expect("a narrow band");
    let on = (f32::from(narrow.start) + 0.5) / BUCKETS as f32;
    assert_eq!(idx.click_row(on), narrow.anchor as usize);
    assert!(changed(&st).iter().any(|&(r, _)| r == narrow.anchor as usize));
    // A note's tick wins over the band under it, and is at the row of its line.
    let line = LineRef::new(Side::New, 61);
    let row = st.row_of_line(0, Side::New, 61).expect("a row");
    let with = Index::build(&st, &[(0, line)], &[], key(&st));
    assert_eq!(with.notes.len(), 1);
    assert_eq!((with.notes[0].anchor as usize, usize::from(with.notes[0].bucket)), (row, row_to_tick(row, total)), "the tick is at its line's row");
    assert_eq!(with.click_row((row_to_tick(row, total) as f32 + 0.5) / TICKS as f32), row);
    // Far from anything marked the row is the proportional one.
    let bare = Index::build(&st, &[], &[], key(&st));
    let far = (0..BUCKETS as u8).find(|&b| bare.bands.iter().all(|x| b.abs_diff(x.start) > 1 && b.abs_diff(x.end - 1) > 1)).expect("an empty stretch");
    let at = (f32::from(far) + 0.5) / BUCKETS as f32;
    assert_eq!(bare.click_row(at), scrub_row(total, at));
}

#[test]
fn a_note_and_a_match_are_ticks_at_their_rows() {
    let st = DiffState::new(files());
    let total = st.row_count();
    let note = (0, LineRef::new(Side::New, 61));
    let row_of = |f: usize, side, n| st.row_of_line(f, side, n).expect("a row");
    let hits = [Hit { file: 1, side: Side::New, line: 31, active: false }, Hit { file: 2, side: Side::Old, line: 20, active: true }, Hit { file: 2, side: Side::Old, line: 20, active: false }];
    let idx = Index::build(&st, &[note], &hits, key(&st));
    assert_eq!(idx.notes.iter().map(|t| t.anchor as usize).collect::<Vec<_>>(), vec![row_of(0, Side::New, 61)]);
    let mut finds: Vec<_> = idx.finds.iter().map(|t| (t.anchor as usize, usize::from(t.bucket), t.active)).collect();
    finds.sort_unstable();
    let mut want = vec![(row_of(1, Side::New, 31), row_to_tick(row_of(1, Side::New, 31), total), false), (row_of(2, Side::Old, 20), row_to_tick(row_of(2, Side::Old, 20), total), true)];
    want.sort_unstable();
    assert_eq!(finds, want, "a tick for each line matched, the lit one lit, a line with several matches one tick");
    // A file folded has no row for its lines, so none of its marks.
    let mut folded = DiffState::new(files());
    folded.set_collapsed(1, true);
    assert!(Index::build(&folded, &[], &hits[..1], key(&folded)).finds.is_empty());
}

#[test]
fn the_summary_is_made_again_when_something_it_reads_moved() {
    let st = DiffState::new(files());
    let base = Key::new(&st, 1, 1, 1, 1);
    let mut folded = DiffState::new(files());
    folded.set_collapsed(0, true);
    let mut split = DiffState::new(files());
    split.set_mode(DiffMode::Split);
    let mut alone = DiffState::new(files());
    alone.show_only(Some(2));
    for (what, other) in [("a fold", Key::new(&folded, 1, 1, 1, 1)), ("the layout", Key::new(&split, 1, 1, 1, 1)), ("one file alone", Key::new(&alone, 1, 1, 1, 1)), ("files made afresh", Key::new(&st, 2, 1, 1, 1)), ("a new diff", Key::new(&st, 1, 2, 1, 1)), ("the cards", Key::new(&st, 1, 1, 2, 1)), ("find", Key::new(&st, 1, 1, 1, 2))] {
        assert_ne!(base, other, "{what} moves the key");
    }
    assert_eq!(base, Key::new(&st, 1, 1, 1, 1), "and nothing else does");
}

/// Through a real view: the cards under lines are the notes, the composer is not one, and find's matches are the ticks of the lines matched.
#[test]
fn the_ticks_of_a_view_are_its_notes_and_its_matches() {
    let root = home("rail-ticks").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    v.code_sync();
    assert!(notes(&v.views.review().kit).is_empty());
    v.views.review_mut().under.insert((0, 0, 0), vec![Row::Saved { f: 0, h: 0, n: 0 }]);
    v.views.review_mut().under.insert((0, 1, 0), vec![Row::Compose { f: 0, h: 1 }]);
    v.views.review_mut().kit.cards_seen = u64::MAX;
    crate::kit::sync(&mut v, false);
    let marked = notes(&v.views.review().kit);
    assert_eq!(marked.len(), 1, "the saved note is ticked and the composer is not: {marked:?}");
    let st = drawn(&v);
    let idx = Index::build(st, &marked, &[], key(st));
    let (file, at) = marked[0];
    assert_eq!(idx.notes.iter().map(|t| t.anchor as usize).collect::<Vec<_>>(), vec![st.row_of_line(file, at.side, at.line).expect("the note's line has a row")]);
    find::open(&mut v, "a");
    let hits = find::hits(&v.views.review().kit.find);
    assert!(!hits.is_empty(), "the query matched");
    let st = drawn(&v);
    let idx = Index::build(st, &[], &hits, key(st));
    let rows: BTreeSet<usize> = hits.iter().filter_map(|h| st.row_of_line(h.file, h.side, h.line)).collect();
    assert!(idx.finds.iter().all(|t| rows.contains(&(t.anchor as usize))), "every find tick is on a row a match is on");
    assert_eq!(idx.finds.iter().filter(|t| t.active).count(), 1, "the lit match is lit");
    let before = v.views.review().kit.find.rev();
    assert!(find::step(&mut v, true));
    assert_ne!(v.views.review().kit.find.rev(), before, "a step to the next match moves what find holds");
    find::close(&mut v);
    assert!(find::hits(&v.views.review().kit.find).is_empty());
    assert!(v.views.review().kit.find.rev() > before, "and a later search is never taken for this one");
}

/// Where a click goes when the row it lands on is none of the model's (a gap with nothing hidden): the nearest row that is, the one after before the one before, and none beyond the reach.
#[test]
fn a_click_on_a_row_the_model_has_none_of_goes_to_the_nearest() {
    let rows = |has: &'static [usize]| move |r: usize| has.contains(&r).then_some(r * 10);
    assert_eq!(nearest(5, 100, rows(&[5])), Some(50));
    assert_eq!(nearest(5, 100, rows(&[6, 4])), Some(60), "the next row before the one before");
    assert_eq!(nearest(5, 100, rows(&[2, 8])), Some(80), "as near before as after: the one after");
    assert_eq!(nearest(5, 100, rows(&[3, 9])), Some(30), "the nearer, whichever side");
    assert_eq!(nearest(0, 100, rows(&[1])), Some(10), "no row before the first");
    assert_eq!(nearest(99, 100, rows(&[98])), Some(980), "no row after the last");
    assert_eq!(nearest(50, 100, rows(&[50 + 33])), None, "out of reach");
    assert_eq!(nearest(5, 100, rows(&[])), None);
}

/// The thumb: at the top of the scroll it is at the top of the track, at the bottom at the bottom, and a very long diff does not shrink it past a handle. A pointer maps to the row that puts the view there.
#[test]
fn the_thumb_and_the_pointer_agree_at_both_ends() {
    let track = 300.0;
    let top = scroll_rect(0.0, 1000.0, 500.0, track);
    let bottom = scroll_rect(1000.0, 1000.0, 500.0, track);
    assert_eq!((top[1], bottom[1] + bottom[3]), (0.0, track), "the thumb spans the track at the ends of the scroll");
    assert_eq!(top[2], WIDTH - 2.0);
    assert!(scroll_rect(0.0, 1.0e6, 500.0, track)[3] >= 16.0, "a handle on a very long diff");
    assert_eq!(scroll_rect(0.0, 0.0, 500.0, track)[3], track, "a diff that fits is all thumb");
    let rows = rows_rect(10, 30, 100, track);
    assert_eq!(rows[3], (0.2 * track).max(16.0).round(), "rows in view are their share of the track");
    // The pointer carries the thumb where it is held: the thumb's own top at the press, the far ends clamped.
    let h = top[3];
    assert_eq!(aim(0.0, 3.0, h, track), 0.0, "above the top");
    assert_eq!(aim(track, 3.0, h, track), 1.0, "below the bottom");
    assert_eq!(aim(3.0 + (track - h) / 2.0, 3.0, h, track), 0.5);
    assert_eq!(aim(5.0, 3.0, track, track), 0.0, "no room to move");
    // The first row in view for a scroll fraction: row 0 at the top, and at the bottom the one that leaves the view full.
    assert_eq!(top_row(100, 20, 0.0), 0);
    assert_eq!(top_row(100, 20, 1.0), 80);
    assert_eq!(top_row(100, 20, 0.5), 40);
    assert_eq!(top_row(10, 20, 1.0), 0, "a view longer than the diff");
    assert_eq!(top_row(100, 20, f32::NAN), 0);
    // The thumb at a row and the row at a thumb agree: the view `start..start + span` is `start / (total - span)` of the way down.
    for start in [0usize, 7, 40, 80] {
        let frac = rows_rect(start, start + 20, 100, track)[1] / (track - rows_rect(start, start + 20, 100, track)[3]);
        assert!((top_row(100, 20, frac) as i64 - start as i64).abs() <= 1, "row {start} comes back as {}", top_row(100, 20, frac));
    }
}

/// A click on a band lands on a changed line of the model's: the cursor goes to the row the kit's row is (the road every jump takes), whatever the layout, and a click on a file's header goes to its header.
#[test]
fn a_jump_from_the_rail_puts_the_models_cursor_on_the_row_it_was_aimed_at() {
    for split in [false, true] {
        let root = home("rail-jump").join("explain");
        let _ = std::fs::remove_dir_all(&root);
        let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
        if split {
            assert!(v.fit_layout(rundr_settings::ChangeLayout::Split, 2000.0), "room for two halves");
        }
        v.code_sync();
        let st = drawn(&v);
        let idx = index(st);
        assert!(!idx.bands.is_empty());
        let mut tx = rune::Tx::default();
        for band in &idx.bands {
            to_row(&mut v, band.anchor as usize, false, &mut tx);
            let at = v.nav.cursor;
            let Some(Row::Line { f, h, i }) = v.body.rows.get(at).copied() else { panic!("a band's anchor is a line of a hunk, not {:?} (split {split})", v.body.rows.get(at)) };
            let line = &v.body.diff.files()[f as usize].hunks[h as usize].lines[i as usize];
            assert_ne!(line.kind, LineKind::Context, "the band at {}..{} lands on a changed line (split {split})", band.start, band.end);
        }
        let header = (0..drawn(&v).row_count()).rev().find(|&r| drawn(&v).row_meta(r).is_some_and(|m| m.kind == DiffRowKind::FileHeader)).expect("a file header");
        to_row(&mut v, header, false, &mut tx);
        assert!(matches!(v.body.rows[v.nav.cursor], Row::File(_)), "a file's header is a jump to the file");
        to_row(&mut v, 0, false, &mut tx);
        assert_eq!(v.nav.cursor, 0, "the first row of the diff is the model's first");
    }
}
