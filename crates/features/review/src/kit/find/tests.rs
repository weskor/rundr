//! The two finds agree: over the same change, the same query and the same layout, the kit's matches are the vendored viewer's (a count that lies, a "next" that skips a match, a match lit on a line
//! that is not shown, are what the person sees wrong). The fixture is `fixture_split`: two files, `pair.rs` with two hunks and fifteen unchanged lines between them, and the added `hatch.rs`.

use super::*;
use crate::kit::ensure_if;
use crate::test_views::{ChangeView, home};
use rundr_change::fixture_split::{self, HATCH, PAIR};
use rundr_explain::kinds::Kind;
use rundr_change::{Open, Want};
use rundr_settings::ChangeLayout;
use rune::TextEdit;

type Hit = (usize, Side, u32);

/// The change, drawn by the kit or by the vendored viewer, in the layout asked for; with `open`, the first lines of the range between the hunks of `pair.rs` open too; with `fold`, `hatch.rs` is folded.
fn view(name: &str, kit: bool, split: bool, open: bool, fold: bool) -> ChangeView {
    view_hiding(name, kit, split, open, fold, Hide::Nothing)
}

/// What the model hides from the view: nothing; whitespace-only changes and `hatch.rs` (a file after the one with lines); whitespace-only changes and `pair.rs` (the file the lines are in: `hatch.rs` is
/// the kit's file 0 and the model's file 1, so a match's file is told in both numberings).
#[derive(Clone, Copy, Debug)]
enum Hide {
    Nothing,
    AfterTheLines,
    BeforeTheLines,
}

fn view_hiding(name: &str, kit: bool, split: bool, open: bool, fold: bool, hide: Hide) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    if split {
        assert!(v.fit_layout(ChangeLayout::Split, 2000.0), "room for two halves");
    }
    if let Some(path) = match hide {
        Hide::Nothing => None,
        Hide::AfterTheLines => Some(HATCH),
        Hide::BeforeTheLines => Some(PAIR),
    } {
        assert!(v.set_hide_whitespace(true));
        v.kinds.kind_map.insert(path.to_owned(), Kind::Tests);
        assert!(v.set_hide_tests(true));
        assert_eq!(v.hidden_files().len(), 1);
    }
    if kit {
        assert!(ensure_if(&mut v, true));
    }
    crate::codeview::sync_with(&mut v, kit);
    if open {
        let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
        v.texts_arrived(Want { file: 0, gap: 1, how: Open::Down }, Ok((old, new))).expect("the file's texts");
    }
    if fold {
        let hatch = v.body.diff.file_index(HATCH).expect("the added file");
        v.body.diff.set_collapsed(hatch, true);
        v.rebuild_rows();
    }
    crate::codeview::sync_with(&mut v, kit);
    v
}

/// What the vendored viewer finds for `query`: the line of each match in order, walking `step_find` once round (the walk ends on the first match again, the wrapping).
fn old_hits(v: &mut ChangeView, query: &str) -> Vec<Hit> {
    let doc = &mut v.views.review_mut().doc;
    doc.set_find_open(true);
    doc.find.input = TextEdit::new(query);
    doc.sync_find_query();
    let (count, mut tx, mut hits) = (doc.find_count(), Tx::default(), Vec::new());
    for _ in 0..count {
        hits.push(doc.find_active().expect("a lit match"));
        doc.step_find(true, &mut tx);
    }
    assert_eq!(doc.find_active().filter(|_| count > 0), hits.first().copied(), "a round of steps ends where it began");
    hits
}

/// What the kit's find finds for `query`, walked the same way, and the bytes each match covers, read back from the line.
fn kit_hits(v: &mut ChangeView, query: &str) -> Vec<Hit> {
    crate::kit::find::open(v, "");
    assert!(crate::kit::find::query(v, query) || query.is_empty());
    let (count, _) = counts(v);
    let mut hits = Vec::new();
    for _ in 0..count {
        hits.push(active(v).expect("a lit match"));
        assert!(step(v, true));
    }
    assert_eq!(active(v).filter(|_| count > 0), hits.first().copied(), "a round of steps ends where it began");
    let kit = v.views.review().kit.as_deref().unwrap();
    for (((f, side, n), _), range) in &kit.find.hits {
        let text = crate::kit::drawn(v).line_text(*f as usize, LineRef::new(*side, *n)).expect("the line is shown");
        assert!(text[range.clone()].eq_ignore_ascii_case(query), "{query:?} is at {range:?} of {text:?}");
    }
    hits
}

const QUERIES: [&str; 8] = ["out", "let", "e", "hatch", "Line::", "unchanged", "OUT.", "no such text"];

/// With whitespace-only changes hidden and a file hidden (before the lines, so the kit's file numbers are not the model's, or after them) the kit searches the lines it draws, and they are the lines the
/// vendored viewer draws: the same matches in the same order, each in the model's file, none on the one row a folded hunk is drawn as.
#[test]
fn the_kits_matches_are_the_vendored_viewers_in_both_layouts_with_ranges_hidden_open_and_a_file_folded() {
    let mut total = 0;
    for (n, (split, open, fold, hide)) in (0..24).map(|n| (n & 1 == 1, n & 2 == 2, n & 4 == 4, [Hide::Nothing, Hide::AfterTheLines, Hide::BeforeTheLines][n / 8usize])).enumerate() {
        let mut old = view_hiding(&format!("find-old-{n}"), false, split, open, fold, hide);
        let mut kit = view_hiding(&format!("find-kit-{n}"), true, split, open, fold, hide);
        for query in QUERIES {
            let (want, got) = (old_hits(&mut old, query), kit_hits(&mut kit, query));
            assert_eq!(got, want, "query {query:?}, split {split}, range opened {open}, hatch.rs folded {fold}, hiding {hide:?}");
            assert_eq!(counts(&kit).0, want.len(), "the bar's count");
            let doc = kit.views.review().kit.as_deref().unwrap();
            for (((f, side, n), _), _) in &doc.find.hits {
                let shadow = doc.quiet.as_deref();
                assert!(!crate::kit::quiet::is_placeholder(shadow, crate::kit::quiet::model_idx(shadow, *f as usize), *side, *n), "a placeholder line is no match");
            }
            total += want.len();
        }
    }
    assert!(total > 100, "the fixture has matches to compare: {total}");
}

/// Matches on added, removed and unchanged lines, in both files, all there: `e` is on lines of all three kinds and in both files.
#[test]
fn the_matches_are_on_added_removed_and_unchanged_lines_of_both_files() {
    let mut kit = view("find-kinds", true, false, true, false);
    let hits = kit_hits(&mut kit, "e");
    let files = |side| hits.iter().filter(|h| h.1 == side).map(|h| h.0).collect::<std::collections::BTreeSet<_>>();
    assert!(!files(Side::Old).is_empty() && files(Side::New).len() == 2, "removed lines of one file, the new side of both: {hits:?}");
    let mut old = view("find-kinds-old", false, false, true, false);
    assert_eq!(hits, old_hits(&mut old, "e"));
    // Lines a gap hides are not matches until they are open (as the vendored viewer: it searches what it shows).
    let closed = view("find-closed", true, false, false, false);
    let mut closed = closed;
    assert!(kit_hits(&mut closed, "unchanged").is_empty());
    assert!(!kit_hits(&mut kit, "unchanged").is_empty());
}

/// "Next" from the last match is the first (the wrapping), "previous" from the first is the last, and a step with no match moves nothing: as the vendored viewer.
#[test]
fn next_from_the_last_match_goes_to_the_first_and_previous_from_the_first_to_the_last() {
    for split in [false, true] {
        let (mut old, mut kit) = (view(&format!("find-wrap-old-{split}"), false, split, false, false), view(&format!("find-wrap-kit-{split}"), true, split, false, false));
        let hits = old_hits(&mut old, "out");
        assert_eq!(kit_hits(&mut kit, "out"), hits);
        let mut tx = Tx::default();
        let doc = &mut old.views.review_mut().doc;
        // The kit is on its first match after a round; the old one too.
        assert_eq!(active(&kit), hits.first().copied());
        assert!(step(&mut kit, false));
        doc.step_find(false, &mut tx);
        assert_eq!(active(&kit), hits.last().copied(), "previous from the first");
        assert_eq!(doc.find_active(), hits.last().copied(), "the vendored one agrees");
        assert!(step(&mut kit, true));
        doc.step_find(true, &mut tx);
        assert_eq!((active(&kit), counts(&kit).1), (hits.first().copied(), 0), "next from the last");
        assert_eq!(doc.find_active(), hits.first().copied());
        // No match: nothing to step to, and the count is zero.
        assert!(query(&mut kit, "no such text"));
        assert!(!step(&mut kit, true) && active(&kit).is_none() && counts(&kit) == (0, 0));
    }
}

/// An unchanged line drawn on both sides of a split row is one match (the count), and both of its sides are marked; a changed line is marked on its own side only.
#[test]
fn a_context_line_is_one_match_marked_on_both_sides_of_a_split_row() {
    let mut kit = view("find-sides", true, true, false, false);
    let hits = kit_hits(&mut kit, "matches!");
    // `matches!(line, Line::Added(_))` is unchanged, `matches!(line, Line::Removed(_))` too.
    assert_eq!(hits.len(), 2, "{hits:?}");
    let find = &kit.views.review().kit.as_deref().unwrap().find;
    for &(f, side, n) in &hits {
        assert_eq!(side, Side::New);
        let old = find.hits.iter().find_map(|(((hf, s, hn), old), _)| (*hf as usize == f && *s == side && *hn == n).then_some(*old)).flatten().expect("the old number of an unchanged line");
        assert_eq!(find.marks(f, LineRef::new(Side::New, n)).len(), 1);
        assert_eq!(find.marks(f, LineRef::new(Side::Old, old)).len(), 1, "the old half of the row is marked too");
    }
    // Exactly one match is the current one.
    let current = |side, f: usize, n| find.marks(f, LineRef::new(side, n)).iter().filter(|m| m.1 == Mark::Active).count();
    assert_eq!(hits.iter().map(|&(f, s, n)| current(s, f, n)).sum::<usize>(), 1);
}

/// A folded whitespace hunk is one placeholder line, known by its number on the new side. A removed line of the same file whose OLD number is that number is another line, and is searched: the fixture's
/// first hunk is moved to start at old line 35, so its removed `truncate` line is old line 42, and the folded hunk starts at new line 42.
#[test]
fn a_removed_line_numbered_like_the_placeholder_is_still_found() {
    use rundr_change::fixture_ws::{self, Reading};
    use rundr_change::rows::Row;
    let root = home("find-placeholder").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut loaded = fixture_ws::loaded(&root, Reading::Nothing);
    loaded.patch = fixture_ws::patch().replace("@@ -10,9 +10,11 @@", "@@ -35,9 +10,11 @@").replace("@@ -40,5 +42,5 @@", "@@ -50,5 +42,5 @@");
    let raw: Vec<u8> = [fixture_ws::RENDER, fixture_ws::LAYOUT, fixture_ws::TABLE].iter().flat_map(|path| format!(":100644 100644 0000000 0000000 M\0{path}\0").into_bytes()).collect();
    loaded.index = rundr_explain::diff::parse(&loaded.patch, &raw, &fixture_ws::BASE.to_owned(), &fixture_ws::HEAD.to_owned());
    let mut v = ChangeView::ready(1, loaded, None);
    assert!(ensure_if(&mut v, true));
    assert!(v.set_hide_whitespace(true));
    v.code_sync();
    assert!(v.body.rows.iter().any(|r| matches!(r, Row::Ws { f: 0, h: 1 })), "the second hunk of render.rs is one row");
    let shadow = v.views.review().kit.as_deref().and_then(|k| k.quiet.as_deref()).expect("the shadow");
    assert!(shadow.folds.contains_key(&(0, 42)), "the placeholder is new line 42");
    let hits = kit_hits(&mut v, "truncate");
    assert!(hits.contains(&(0, Side::Old, 42)), "the removed line numbered 42 is found: {hits:?}");
}
