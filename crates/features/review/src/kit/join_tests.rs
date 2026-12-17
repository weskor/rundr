//! The two halves of the kit's view held together: while the model hides a file and whitespace-only changes, the kit draws other files than the model's (`quiet`), and everything that names a file or a
//! line crosses the map. A wrong file or line here is a note on the wrong code, a selection that goes elsewhere, a press that opens another range than it was made on.

use super::quiet::{fold_of, kit_file, model_meta};
use super::{drawn, drawn_mut, ensure_if, gaps, notes};
use crate::codeview::CodeviewExt;
use crate::test_views::{ChangeView, home};
use crate::host::ReviewViews;
use rundr_change::fixture_split::{self, PAIR};
use rundr_change::fixture_ws::{self, Reading};
use rundr_change::note::Target;
use rundr_change::rows::Row;
use rundr_change::{Open, Want};
use rune_kit::diff::{DiffRowKind, Expand, LineKind, LineRange, LineRef, Side};

const TESTS: &str = "tests/layout.rs";

/// The whitespace fixture with its second file moved to the front and named as a test file: file 0 is `tests/layout.rs` (hidden when the model hides test files), file 1 is `src/render.rs` (a hunk of
/// whitespace changes and mixed ones, then a hunk with a new line after it), file 2 `src/table.rs`. With "hide whitespace changes" on and the test files hidden the kit draws two files, `render.rs` as
/// its file 0, with its second hunk as one row.
fn hidden_first(name: &str) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut loaded = fixture_ws::loaded(&root, Reading::Nothing);
    let patch = fixture_ws::patch().replace(fixture_ws::LAYOUT, TESTS);
    let mut parts: Vec<String> = patch.split("diff --git ").filter(|p| !p.is_empty()).map(|p| format!("diff --git {p}")).collect();
    parts.swap(0, 1);
    loaded.patch = parts.concat();
    let raw: Vec<u8> = [TESTS, fixture_ws::RENDER, fixture_ws::TABLE].iter().flat_map(|path| format!(":100644 100644 0000000 0000000 M\0{path}\0").into_bytes()).collect();
    loaded.index = rundr_explain::diff::parse(&loaded.patch, &raw, &fixture_ws::BASE.to_owned(), &fixture_ws::HEAD.to_owned());
    let mut v = ChangeView::ready(1, loaded, None);
    assert!(ensure_if(&mut v, true));
    assert!(v.set_hide_whitespace(true));
    assert!(v.set_hide_tests(true));
    v.code_sync();
    assert_eq!(v.hidden_files().into_iter().collect::<Vec<_>>(), vec![0], "the test file is hidden");
    assert!(v.body.rows.iter().any(|r| matches!(r, Row::Ws { f: 1, h: 1 })), "the second hunk of render.rs is one row");
    let kit = v.views.review().kit.as_deref().expect("the kit's");
    assert_eq!((kit_file(kit, 0), kit_file(kit, 1), kit_file(kit, 2)), (None, Some(0), Some(1)), "the kit's file numbers are not the model's");
    v
}

/// The new line of `render.rs` after the folded hunk: its hunk, its index there and its number.
fn after_the_fold(v: &ChangeView) -> (usize, usize, u32) {
    let hunk = &v.body.diff.files()[1].hunks[2];
    let i = hunk.lines.iter().position(|l| l.kind == LineKind::Added).expect("the long line is added");
    (i, 2, hunk.lines[i].new.expect("a number"))
}

/// A note on a line after a folded hunk, with a file hidden before it, hangs on that line of that file in the kit's state (not the model's, which numbers its files otherwise), and the id of its annotation
/// is the card it is.
#[test]
fn a_note_after_a_folded_hunk_hangs_on_its_line_of_its_kit_file() {
    let mut v = hidden_first("join-note");
    let (i, h, n) = after_the_fold(&v);
    notes::pick(&mut v, 1, Side::New, n);
    let (target, existing) = v.note_target(false).expect("a note can be written");
    assert!(matches!(target, Target::Lines { f: 1, h: 2, start, end } if start == i as u32 && end == i as u32), "{target:?}");
    v.compose_open(target, existing);
    v.compose_save("this line is too long", 1.0).expect("the note is saved");
    v.code_sync();
    v.code_sync();
    let note = v.body.rows.iter().copied().find(|r| matches!(r, Row::Saved { .. })).expect("the note is a row");
    let kit = v.views.review().kit.as_deref().expect("the kit's");
    let a = kit.cards.annotations.iter().find(|a| kit.cards.by_id.get(&a.id) == Some(&(1, note))).expect("the note has an annotation");
    assert_eq!((a.file, a.at), (0, LineRef::new(Side::New, n)), "render.rs is the kit's file 0, and the line is its number there");
    assert_eq!(drawn(&v).annotations().iter().filter(|b| b.id == a.id).count(), 1, "the kit draws it");
    assert!(v.body.diff.annotations().is_empty(), "and the model's own state is not what the kit was told");
    let (kit_text, model_text) = (drawn(&v).line_text(a.file, a.at).expect("the line is in the kit's file"), &v.body.diff.files()[1].hunks[h].lines[i].text);
    assert_eq!(kit_text, model_text, "the annotation is on the line the note was written on");
    assert_eq!(drawn(&v).files()[a.file].path(), fixture_ws::RENDER);
}

/// A note made through the plus on any line the kit draws lands on the model's file, hunk, line and side: the plus is given the kit's row, which `model_meta` puts in the model's numbers, and the line the
/// note lands on says the same words as the line the kit drew.
#[test]
fn a_note_made_through_the_plus_lands_on_the_models_file_line_and_side() {
    let mut v = hidden_first("join-plus");
    let mut met = 0;
    for r in 0..drawn(&v).row_count() {
        let kit_meta = drawn(&v).row_meta(r).expect("a row");
        let kit = v.views.review().kit.as_deref().expect("the kit's");
        let meta = model_meta(kit, kit_meta);
        if meta.kind != DiffRowKind::Line || fold_of(kit, &meta).is_some() {
            continue;
        }
        // The halves the plus is on in the unified layout: the new number, else the old one.
        let by = v.views.review();
        let side = match (meta.new_line, meta.old_line) {
            (Some(n), _) if by.by_new.contains_key(&(meta.file, n)) => (Side::New, n),
            (_, Some(o)) if by.by_old.contains_key(&(meta.file, o)) => (Side::Old, o),
            _ => continue,
        };
        v.writing.selection = None;
        notes::pick(&mut v, meta.file, side.0, side.1);
        let Ok((Target::Lines { f, h, start, end }, _)) = v.note_target(false) else { panic!("a note on {meta:?}") };
        assert_eq!((f as usize, start, end), (meta.file, start, start), "{meta:?}");
        let line = &v.body.diff.files()[f as usize].hunks[h as usize].lines[start as usize];
        assert_eq!(drawn(&v).line_text(kit_meta.file, LineRef::new(side.0, side.1)), Some(line.text.as_str()), "the kit's {side:?} of {kit_meta:?} is the model's line {h}:{start}");
        assert_eq!(drawn(&v).files()[kit_meta.file].path(), v.body.diff.files()[f as usize].path(), "the kit's file {} is the model's {f}", kit_meta.file);
        met += 1;
    }
    assert!(met > 10, "lines of both files, before and after the folded hunk: {met}");
}

/// A drag of the kit over the numbers is the model's selection in the model's file; the model's selection is what the kit shows, in the kit's file; a drag that reaches the one row a folded hunk is drawn as is
/// not taken, and the kit is told the model's selection again.
#[test]
fn a_drag_in_the_kits_file_is_the_selection_in_the_models_file_and_back() {
    let mut v = hidden_first("join-drag");
    let (_, _, n) = after_the_fold(&v);
    let hunk = v.body.diff.files()[1].hunks[2].clone();
    let (first, last) = (hunk.lines[0].new.unwrap(), hunk.lines.last().unwrap().new.unwrap());
    assert!(first < n && n <= last);
    let range = LineRange { file: 0, start: LineRef::new(Side::New, first), end: LineRef::new(Side::New, last) };
    assert!(notes::take(&mut v, Some(range)), "the model takes the range");
    let sel = v.writing.selection.expect("selected");
    assert_eq!((sel.f, sel.h, sel.range()), (1, 2, (0, hunk.lines.len() as u32 - 1)), "render.rs is the model's file 1");
    // The kit already holds what it made; what the model makes by itself it is told, in its own file.
    v.writing.selection = Some(rundr_change::select::Selection { f: 1, h: 2, anchor: 1, head: 2 });
    v.code_sync();
    let shown = drawn(&v).selection().expect("the kit shows the model's selection");
    assert_eq!(shown.file, 0, "in the kit's numbering of it");
    assert_eq!((shown.start.line, shown.end.line), (hunk.lines[1].new.unwrap(), hunk.lines[2].new.unwrap()));
    assert!(v.body.diff.selection().is_none(), "not in the model's own state");
    // The row of the folded hunk stands for lines the model has no rows of: the range is refused, the model's selection stays and the kit is told it again.
    let kit = v.views.review().kit.as_deref().expect("the kit's");
    let stand = kit.quiet.as_deref().expect("the shadow").folds.keys().copied().find(|&(f, _)| f == 1).map(|(_, n)| n).expect("a folded hunk of render.rs");
    let held = v.writing.selection;
    assert!(!notes::take(&mut v, Some(LineRange { file: 0, start: LineRef::new(Side::New, stand), end: LineRef::new(Side::New, last) })));
    assert_eq!(v.writing.selection, held, "the model's selection stays");
}

/// A press on two separators of a file whose texts are not there: both are remembered, and both open when the texts come, whole (the kit does not say how each was pressed, so nothing is guessed); a range
/// that was not pressed stays shut.
#[test]
fn two_separators_pressed_before_the_texts_came_both_open() {
    let root = home("join-press").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    assert!(ensure_if(&mut v, true));
    v.code_sync();
    assert!(drawn_mut(&mut v).request_expand(0, 1, Expand::Down), "the kit asks for the texts");
    assert!(drawn_mut(&mut v).request_expand_around(0, 2), "and again, for another range");
    let want = gaps::press(&mut v, 0).expect("a press");
    assert_eq!((want.file, want.gap, want.how), (0, 1, Open::All), "the first range that waits, whole");
    let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    gaps::texts_arrived(&mut v, want, Ok((old, new))).expect("the texts");
    assert_eq!((v.body.diff.hidden(0, 1), v.body.diff.hidden(0, 2)), (Some(0), Some(0)), "both pressed ranges are open");
    assert!(v.body.diff.hidden(0, 0).unwrap() > 0, "the one nobody pressed is not");
}

/// A press that waited for texts is forgotten when the files change: the texts of the old files that arrive later open nothing of the new ones.
#[test]
fn a_press_is_forgotten_when_the_files_change() {
    let root = home("join-press-reload").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    assert!(ensure_if(&mut v, true));
    v.code_sync();
    assert!(drawn_mut(&mut v).request_expand(0, 1, Expand::Down), "the kit asks for the texts");
    let _ = gaps::press(&mut v, 0).expect("a press; its answer never comes: the files changed");
    assert!(crate::kit::sync(&mut v, true), "the files changed");
    // The texts that come are the answer to another press, on the range above the first hunk.
    let (old, new) = fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    gaps::texts_arrived(&mut v, Want { file: 0, gap: 0, how: Open::All }, Ok((old, new))).expect("the texts");
    assert_eq!(v.body.diff.hidden(0, 0), Some(0), "the range of the press that was answered is open");
    assert!(v.body.diff.hidden(0, 1).unwrap() > 0, "nobody pressed this range of these files");
}

/// What the kit opened by itself since the last poll is read into the model before the texts of a file come, which make the files again and replay only what the model recorded.
#[test]
fn a_range_the_kit_opened_before_texts_arrived_is_not_lost_to_them() {
    let root = home("join-lost").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut v = ChangeView::ready(1, fixture_split::loaded(&root), None);
    assert!(ensure_if(&mut v, true));
    v.code_sync();
    let texts = || fixture_split::blobs().texts(PAIR, PAIR).unwrap();
    gaps::texts_arrived(&mut v, Want { file: 0, gap: 0, how: Open::Down }, Ok(texts())).expect("the texts");
    v.code_sync();
    assert!(v.fold_every());
    v.code_sync();
    assert!(v.body.diff.hidden(0, 1).unwrap() > 0);
    // The kit's own separator, and no poll before the next texts.
    drawn_mut(&mut v).expand(0, 1, Expand::Down);
    assert_eq!(v.body.diff.hidden(0, 1), Some(0));
    gaps::texts_arrived(&mut v, Want { file: 0, gap: 0, how: Open::Down }, Ok(texts())).expect("the texts, again");
    assert_eq!(v.body.diff.hidden(0, 1), Some(0), "the range the kit opened is still open");
    assert!(v.body.rows.iter().any(|r| matches!(r, Row::Ctx { gap: 1, .. })), "and its lines are rows of the model's");
}
