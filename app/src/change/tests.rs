//! The Change view: the parsers agree, a view over a big patch builds only what is on screen, and what a person does
//! to a view (open a bar, press a header, search, fold) does what the rows say.

use super::blobs::Blobs;
use super::fixture;
use super::rows::Row;
use super::*;
use super::note::Target;
use super::notes::Outcome;
use super::panels::summary_hunk_label;
use rundr_explain::coverage::Standing;
use crate::state::{Host, Rundr};
use rundr_explain::model::FileStatus;
use rune::{AppSpec, Env, Runtime};

// ---- the two parsers ---------------------------------------------------------------------------

/// The index (`rundr_explain`, which coverage and the walkthrough's hunk ids are computed from) and the kit's
/// parser (which draws) read one patch: the same files in the same order, each with the same paths, status and
/// binary flag, and the same hunks, header by header, with the same lines in them.
fn agree(patch: &str, raw_z: &[u8]) {
    let index = rundr_explain::diff::parse(patch, raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let kit = rune_kit::diff::parse(patch);
    assert_eq!(index.files.len(), kit.len(), "files");
    for (i, k) in index.files.iter().zip(&kit) {
        assert_eq!(i.path, k.path(), "path");
        assert_eq!(i.old_path.as_deref(), (i.status == FileStatus::Renamed).then(|| k.old_path.as_deref().unwrap()), "{}: old path", i.path);
        assert_eq!(i.binary, k.binary, "{}: binary", i.path);
        let status = match k.status {
            rune_kit::diff::FileStatus::Added => FileStatus::Added,
            rune_kit::diff::FileStatus::Deleted => FileStatus::Deleted,
            rune_kit::diff::FileStatus::Renamed | rune_kit::diff::FileStatus::Copied => FileStatus::Renamed,
            rune_kit::diff::FileStatus::Modified => FileStatus::Modified,
        };
        assert_eq!(i.status, status, "{}: status", i.path);
        assert_eq!(i.hunks.len(), k.hunks.len(), "{}: hunks", i.path);
        for (n, (ih, kh)) in i.hunks.iter().zip(&k.hunks).enumerate() {
            assert_eq!(ih.header, kh.header(), "{} hunk {n}: header", i.path);
            assert_eq!(ih.section, kh.section, "{} hunk {n}: section", i.path);
            assert_eq!(ih.lines.len(), kh.lines.len(), "{} hunk {n}: lines", i.path);
            let a: Vec<_> = ih.lines.iter().map(|l| (l.marker.as_char(), l.old_no, l.new_no, l.no_eol)).collect();
            let b: Vec<_> = kh
                .lines
                .iter()
                .map(|l| {
                    let c = match l.kind {
                        rune_kit::diff::LineKind::Context => ' ',
                        rune_kit::diff::LineKind::Added => '+',
                        rune_kit::diff::LineKind::Removed => '-',
                    };
                    (c, l.old, l.new, l.no_newline)
                })
                .collect();
            assert_eq!(a, b, "{} hunk {n}: markers, numbers and line endings", i.path);
            assert_eq!(ih.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), kh.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), "{} hunk {n}: text", i.path);
        }
    }
}

fn raw(entries: &[(&str, &[&str])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (status, paths) in entries {
        out.extend_from_slice(format!(":100644 100644 0000000 0000000 {status}\0").as_bytes());
        for p in *paths {
            out.extend_from_slice(format!("{p}\0").as_bytes());
        }
    }
    out
}

#[test]
fn the_scene_s_patch_reads_the_same_in_both_parsers() {
    agree(&fixture::patch(), &fixture::raw_z());
}

#[test]
fn a_rename_a_deletion_a_missing_final_line_break_binary_and_mode_only_agree() {
    let patch = concat!(
        "diff --git a/old name.rs b/new name.rs\n",
        "similarity index 91%\n",
        "rename from old name.rs\n",
        "rename to new name.rs\n",
        "index 1111111..2222222 100644\n",
        "--- a/old name.rs\n",
        "+++ b/new name.rs\n",
        "@@ -3,4 +3,5 @@ fn keep()\n",
        " a\n",
        "-b\n",
        "+B\n",
        "+extra\n",
        " c\n",
        " d\n",
        "diff --git a/gone.txt b/gone.txt\n",
        "deleted file mode 100644\n",
        "index 1111111..0000000\n",
        "--- a/gone.txt\n",
        "+++ /dev/null\n",
        "@@ -1,2 +0,0 @@\n",
        "-first\n",
        "-last\n",
        "\\ No newline at end of file\n",
        "diff --git a/tail.txt b/tail.txt\n",
        "index 1111111..2222222 100644\n",
        "--- a/tail.txt\n",
        "+++ b/tail.txt\n",
        "@@ -1,2 +1,2 @@\n",
        " same\n",
        "-end\n",
        "\\ No newline at end of file\n",
        "+END\n",
        "\\ No newline at end of file\n",
        "diff --git a/logo.png b/logo.png\n",
        "index 1111111..2222222 100644\n",
        "Binary files a/logo.png and b/logo.png differ\n",
        "diff --git a/run.sh b/run.sh\n",
        "old mode 100644\n",
        "new mode 100755\n",
        "diff --git a/added.rs b/added.rs\n",
        "new file mode 100644\n",
        "index 0000000..3333333\n",
        "--- /dev/null\n",
        "+++ b/added.rs\n",
        "@@ -0,0 +1 @@\n",
        "+fn main() {}\n",
    );
    let raw_z = raw(&[("R091", &["old name.rs", "new name.rs"]), ("D", &["gone.txt"]), ("M", &["tail.txt"]), ("M", &["logo.png"]), ("M", &["run.sh"]), ("A", &["added.rs"])]);
    agree(patch, &raw_z);
    // The headers the kit builds are the ones git printed, so the pair the two make is the pair a step links to.
    let kit = rune_kit::diff::parse(patch);
    assert_eq!(kit[0].hunks[0].header(), "@@ -3,4 +3,5 @@ fn keep()");
    assert!(kit[3].binary);
}

// ---- a view -----------------------------------------------------------------------------------------

pub(super) fn loaded() -> Loaded {
    Loaded { change: fixture::change(), patch: fixture::patch(), index: fixture::index(), blobs: fixture::blobs(), session: None, warning: None, extra: Default::default() }
}

fn view() -> ChangeView {
    ChangeView::ready(1, loaded(), None)
}

fn tx() -> Tx {
    Tx::default()
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

#[test]
fn lock_files_and_deleted_files_start_as_their_header_alone() {
    let v = view();
    assert_eq!(v.load, Load::Ready);
    let files: Vec<&str> = v.diff.files().iter().map(|f| f.path()).collect();
    assert_eq!(files, [fixture::PARSE, fixture::FOLD, fixture::LOCK, fixture::LEGACY]);
    assert!(!v.diff.collapsed(0) && !v.diff.collapsed(1));
    assert!(v.diff.collapsed(2) && v.diff.collapsed(3), "the lockfile and the deleted file");
    assert!(v.rows.contains(&Row::File(2)) && v.rows.contains(&Row::File(3)));
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Hunk { f: 2 | 3, .. } | Row::Line { f: 2 | 3, .. })));
}

#[test]
fn a_hunk_is_named_by_its_signature_and_by_path_and_line_where_git_found_none() {
    let v = view();
    assert_eq!(v.hunk_title(0, 0), fixture::PARSE_FIRST);
    assert_eq!(v.hunk_title(0, 1), fixture::PARSE_SECOND);
    assert_eq!(v.hunk_title(1, 0), fixture::FOLD_FIRST);
    assert_eq!(v.hunk_title(2, 0), "dependencies = [", "the section of a lock file's hunk is whatever git found");
    assert_eq!(v.hunk_title(3, 0), "src/review/legacy.rs:1", "no signature: the path and the line the hunk starts at (the old side of a deleted file)");
    assert!(!v.hunk_title(0, 0).contains("@@"));
}

#[test]
fn the_bar_says_how_many_lines_are_unchanged_and_which_and_opening_it_turns_them_into_rows() {
    let mut v = view();
    let bar = Row::Bar { f: 0, gap: 1 };
    let before = v.rows.len();
    assert_eq!(v.bar_text(0, 1), format!("{} unchanged lines", fixture::PARSE_GAP));
    assert_eq!(v.bar_text(0, 0), "6 unchanged lines");
    assert_eq!(v.bar_text(1, 0), format!("{} unchanged lines", fixture::FOLD_GAP));
    // The numbers of the lines it stands for: the new side's, from the line after the hunk above to the one before the next.
    assert_eq!((v.bar_range(0, 0).as_str(), v.bar_range(0, 1).as_str(), v.bar_range(1, 0).as_str()), ("1\u{2013}6", "17\u{2013}37", "1\u{2013}26"));
    v.cursor = at(&v, bar);
    assert_eq!(v.open_at_cursor(&mut tx()), Err(Want { file: 0, gap: 1, how: Open::All }), "the file has no texts until they are read");
    let want = Want { file: 0, gap: 1, how: Open::All };
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    v.texts_arrived(want, Ok((all[0].old.clone(), all[0].new.clone()))).unwrap();
    assert!(!v.rows.contains(&bar), "nothing is left collapsed there");
    assert_eq!(v.rows.len(), before + fixture::PARSE_GAP as usize - 1, "the lines are rows, and the bar is not");
    // The unchanged lines are the file's own, with their numbers on both sides.
    let ctx: Vec<(u32, u32)> = v.rows.iter().filter_map(|r| if let Row::Ctx { f: 0, gap: 1, old, new } = r { Some((*old, *new)) } else { None }).collect();
    assert_eq!(ctx.len(), fixture::PARSE_GAP as usize);
    assert_eq!(ctx[0], (17, 17));
    assert_eq!(v.ctx_text(0, 17), "fn split_range(range: &str) -> Option<(u32, u32)> {", "line 17 of the file");
    assert_eq!(v.ctx_text(0, 37), "    let marker = chars.next()?;", "the last of the lines that were collapsed");
}

/// A view whose file `file` has its texts, as if `how` had been pressed on the bar before hunk `gap`.
fn chunked(file: usize, gap: usize, how: Open) -> ChangeView {
    let mut v = view();
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    v.texts_arrived(Want { file, gap, how }, Ok((all[file].old.clone(), all[file].new.clone()))).unwrap();
    v
}

#[test]
fn a_chunk_press_opens_twenty_lines_next_to_the_hunk_and_leaves_the_rest_of_the_bar_with_its_new_range() {
    let rows = view().rows.len();
    // Up: the twenty lines against the second hunk (they follow its header); the bar keeps the first of the 21, and its
    // range is that one line.
    let mut v = chunked(0, 1, Open::Up);
    assert_eq!(v.rows.len(), rows + 20, "twenty rows more, the bar stays");
    assert_eq!((v.bar_text(0, 1).as_str(), v.bar_range(0, 1).as_str()), ("1 unchanged line", "17"));
    let numbers = |v: &ChangeView| -> Vec<u32> { v.rows.iter().filter_map(|r| if let Row::Ctx { f: 0, gap: 1, new, .. } = r { Some(*new) } else { None }).collect() };
    assert_eq!((numbers(&v).first(), numbers(&v).last()), (Some(&18), Some(&37)));
    let (bar, hunk) = (at(&v, Row::Bar { f: 0, gap: 1 }), at(&v, Row::Hunk { f: 0, h: 1 }));
    assert_eq!(hunk, bar + 1);
    assert!(v.rows[hunk + 1..hunk + 21].iter().all(|r| matches!(r, Row::Ctx { f: 0, gap: 1, .. })));
    // The last chunk removes the bar: the one line that was left opens too.
    v.cursor = bar;
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true));
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 1 })));
    assert_eq!(v.rows.len(), rows + 21 - 1);
    // Down: the twenty lines under the first hunk, above the bar, which keeps the last line.
    let v = chunked(0, 1, Open::Down);
    assert_eq!(v.rows.len(), rows + 20);
    assert_eq!((v.bar_text(0, 1).as_str(), v.bar_range(0, 1).as_str()), ("1 unchanged line", "37"));
    assert_eq!((numbers(&v).first(), numbers(&v).last()), (Some(&17), Some(&36)));
    let bar = at(&v, Row::Bar { f: 0, gap: 1 });
    assert!(v.rows[bar - 20..bar].iter().all(|r| matches!(r, Row::Ctx { f: 0, gap: 1, .. })), "they are above the bar");
}

#[test]
fn the_first_bar_grows_from_its_hunk_up_or_from_the_top_of_the_file_down_and_the_last_only_downward() {
    // fold.rs has 26 unchanged lines above its hunk. Up: the 20 against the hunk, then the 6 that are left.
    let mut v = chunked(1, 0, Open::Up);
    assert_eq!((v.bar_text(1, 0).as_str(), v.bar_range(1, 0).as_str()), ("6 unchanged lines", "1\u{2013}6"));
    v.cursor = at(&v, Row::Bar { f: 1, gap: 0 });
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true));
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })), "the second chunk was the last");
    // Down: lines 1 to 20 from the top of the file, and the bar is left with 21 to 26.
    let v = chunked(1, 0, Open::Down);
    assert_eq!(v.bar_range(1, 0), "21\u{2013}26");
    // The file's texts show how many lines follow its hunk: nine, a bar of their own that opens only downward.
    let mut v = chunked(1, 0, Open::All);
    assert_eq!((v.bar_text(1, 1).as_str(), v.bar_range(1, 1).as_str()), ("9 unchanged lines", "35\u{2013}43"));
    let (bar, rows) = (at(&v, Row::Bar { f: 1, gap: 1 }), v.rows.clone());
    v.cursor = bar;
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true), "on a bar, so the key is used");
    assert_eq!(v.rows, rows, "but there is no hunk below to grow from");
    assert_eq!(v.open_chunk_at_cursor(Open::Down), Ok(true));
    assert_eq!(v.rows.len(), rows.len() + 9 - 1, "nine lines fit in one chunk, and the bar goes");
    // Off a bar the keys do nothing.
    v.cursor = 0;
    assert_eq!(v.open_chunk_at_cursor(Open::Down), Ok(false));
}

#[test]
fn pressing_a_hunk_header_opens_twenty_lines_above_and_below_it() {
    let mut v = view();
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    let hunk = Row::Hunk { f: 0, h: 1 };
    v.cursor = at(&v, hunk);
    let want = v.open_at_cursor(&mut tx()).unwrap_err();
    assert_eq!(want, Want { file: 0, gap: 1, how: Open::Around });
    let before = v.rows.len();
    v.texts_arrived(want, Ok((all[0].old.clone(), all[0].new.clone()))).unwrap();
    // 20 of the 21 lines above it (a bar keeps the last one); nothing below it, the file ends there.
    assert_eq!(v.rows.len(), before + 20);
    assert_eq!(v.bar_text(0, 1), "1 unchanged line");
    assert_eq!(v.rows[v.cursor], hunk, "the cursor stays on the header it pressed");
    // Pressing again opens the rest.
    v.open_at_cursor(&mut tx()).unwrap();
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 1 })));
}

#[test]
fn opening_one_file_keeps_what_was_opened_in_another() {
    let mut v = view();
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    let first = Want { file: 1, gap: 0, how: Open::All };
    v.texts_arrived(first, Ok((all[1].old.clone(), all[1].new.clone()))).unwrap();
    let opened = v.rows.len();
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })));
    // The first file gaining its texts resets the kit's state for every file: the second one's open lines are replayed.
    v.texts_arrived(Want { file: 0, gap: 0, how: Open::All }, Ok((all[0].old.clone(), all[0].new.clone()))).unwrap();
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })), "still open");
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 0 })));
    assert_eq!(v.rows.len(), opened + 5, "and the first file's six lines (a bar less) are there");
    // A collapsed file stays collapsed.
    assert!(v.diff.collapsed(2) && v.diff.collapsed(3));
}

#[test]
fn texts_that_do_not_fit_leave_the_rows_alone_and_say_so() {
    let mut v = view();
    let before = v.rows.clone();
    let err = v.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Ok(("one\n".into(), "two\n".into()))).unwrap_err();
    assert!(err.contains("not the one the patch was made from"), "{err}");
    assert_eq!(v.rows, before);
    assert!(v.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Err("cannot read".into())).is_err());
}

#[test]
fn folding_a_file_leaves_the_cursor_on_its_header_and_unfolding_keeps_it_there() {
    let mut v = view();
    v.cursor = at(&v, Row::Line { f: 0, h: 1, i: 3 });
    v.toggle_file(&mut tx());
    assert_eq!(v.rows[v.cursor], Row::File(0));
    assert!(v.diff.collapsed(0));
    v.toggle_file(&mut tx());
    assert_eq!(v.rows[v.cursor], Row::File(0));
    assert!(!v.diff.collapsed(0));
    // A file with no hunks has nothing to fold.
    let mut moved = ChangeView::ready(1, Loaded { patch: "diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n".into(), index: rundr_explain::diff::parse("diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n", &raw(&[("M", &["x.png"])]), &fixture::BASE.to_owned(), &fixture::HEAD.to_owned()), ..loaded() }, None);
    let rows = moved.rows.clone();
    moved.toggle_file(&mut tx());
    assert_eq!(moved.rows, rows);
}

#[test]
fn the_cursor_survives_as_an_anchor_through_a_restart() {
    let mut v = view();
    v.cursor = at(&v, Row::Line { f: 1, h: 0, i: 4 });
    let anchor = v.anchor().unwrap();
    assert_eq!(anchor, Anchor { path: fixture::FOLD.into(), hunk: Some(0), line: Some(4) });
    let ui = ChangeUi { open: true, front: true, mode: Mode::Walkthrough, cursor: Some(anchor), ..ChangeUi::default() };
    let text = serde_json::to_string(&ui).unwrap();
    let back: ChangeUi = serde_json::from_str(&text).unwrap();
    assert_eq!(back, ui);
    let again = ChangeView::ready(2, loaded(), back.cursor.as_ref());
    assert_eq!(again.rows[again.cursor], Row::Line { f: 1, h: 0, i: 4 });
    // A hunk that is gone leaves the cursor on its file; a file that is gone, at the top.
    let gone = Anchor { path: fixture::FOLD.into(), hunk: Some(9), line: Some(1) };
    assert_eq!(ChangeView::ready(2, loaded(), Some(&gone)).cursor, at(&view(), Row::File(1)));
    let nowhere = Anchor { path: "nope.rs".into(), hunk: None, line: None };
    assert_eq!(ChangeView::ready(2, loaded(), Some(&nowhere)).cursor, 0);
    // What ui.json read before the view existed still loads: every field has a default.
    let old: ChangeUi = serde_json::from_str("{}").unwrap();
    assert_eq!(old, ChangeUi::default());
    assert_eq!(serde_json::to_value(Mode::Review).unwrap(), "review");
}

#[test]
fn search_keeps_a_query_and_escape_puts_the_cursor_back() {
    let mut v = view();
    v.cursor = at(&v, Row::Hunk { f: 0, h: 0 });
    let start = v.cursor;
    v.search_begin();
    assert!(v.search.open);
    v.search_preview("section", &mut tx());
    assert_ne!(v.cursor, start, "it lands on the first match at or after where it was");
    assert!(v.text_of(v.rows[v.cursor]).to_lowercase().contains("section"));
    v.search_cancel(&mut tx());
    assert_eq!((v.cursor, v.search.query.as_str(), v.search.open), (start, "", false), "Escape restores the cursor and the query");
    v.search_begin();
    v.search_preview("section", &mut tx());
    let found = v.cursor;
    assert_eq!(v.search_commit("section", &mut tx()), None);
    assert_eq!((v.cursor, v.search.query.as_str(), v.search.open), (found, "section", false));
    // `n` goes on, `N` goes back, both wrap.
    // Three matches: one on the first changed line, two on the second (`section: section.trim()`).
    let first = (v.cursor, v.search.at);
    let mut places = vec![first];
    for _ in 0..3 {
        assert_eq!(v.search_step(true, &mut tx()), None);
        places.push((v.cursor, v.search.at));
    }
    assert_eq!(places[1].0, places[2].0, "two matches in one row are two steps");
    assert_ne!(places[1].1, places[2].1);
    assert_eq!(places[3], first, "the third step wraps to the first");
    assert_eq!(v.search_step(false, &mut tx()), None);
    assert_eq!((v.cursor, v.search.at), places[2], "N wraps back to the last");
    // No match: said, and the cursor goes back to where `/` was pressed.
    let pressed_at = v.cursor;
    v.search_begin();
    v.search_preview("zzzzqq", &mut tx());
    assert_eq!(v.cursor, pressed_at, "typing a query that matches nothing leaves the cursor where it was");
    assert!(v.search_commit("zzzzqq", &mut tx()).unwrap().contains("No match"));
    assert_eq!(v.cursor, pressed_at, "no match puts it back");
    let mut fresh = view();
    assert!(fresh.search_step(true, &mut tx()).unwrap().contains("Nothing to repeat"));
}

#[test]
fn smart_case_decides_by_the_query_and_tints_only_what_is_shown() {
    let mut v = view();
    v.search.query = "Section".into();
    let i = at(&v, Row::Line { f: 0, h: 0, i: 4 });
    assert_eq!(v.hits(i).0.len(), 0, "an upper-case letter makes it exact");
    v.search.query = "section".into();
    assert_eq!(v.hits(i).0.len(), 1);
    assert_eq!(v.hits(at(&v, Row::File(1))).0.len(), 0);
}

// ---- a window ------------------------------------------------------------------------------------------

/// A window over its own folder, empty.
pub(super) fn state(name: &str) -> Rundr {
    let _ = std::fs::remove_dir_all(home(name));
    restart(name)
}

thread_local! {
    /// The folders `home` has made on this thread: each test runs on a thread of its own, and they go with it, whether the test passed or not.
    static HOMES: std::cell::RefCell<std::collections::HashMap<String, crate::tmp::Tmp>> = std::cell::RefCell::new(Default::default());
}

/// The folder of the window `name` of this test: made empty on first use, and the same one after, so a restart finds what was left.
pub(super) fn home(name: &str) -> std::path::PathBuf {
    HOMES.with(|homes| homes.borrow_mut().entry(name.to_owned()).or_insert_with(|| crate::tmp::Tmp::new(&format!("change-{name}"))).to_path_buf())
}

/// A window over a folder as it was left: what a restart is.
pub(super) fn restart(name: &str) -> Rundr {
    std::fs::create_dir_all(home(name)).unwrap();
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home(name)));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    Rundr::new(Host { handle: app.handle() })
}

pub(super) fn scene(name: &str, scene: &str) -> Rundr {
    let mut s = state(name);
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap();
    build(&mut s);
    s
}

#[test]
fn a_space_on_another_machine_has_no_view_and_says_so() {
    let mut s = scene("remote", "change-review");
    s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
    s.changes.clear();
    assert!(s.change_is_remote("sp1"));
    s.ensure_change("sp1");
    assert!(s.changes.is_empty(), "nothing is loaded for it");
    let mut rt = runtime(s, (1000.0, 640.0));
    rt.frame(1.0 / 60.0);
    let said: Vec<String> = rt.elements().iter().filter(|e| e.text.is_some() && e.path.contains("change-remote")).filter_map(|e| e.text.clone()).collect();
    assert!(said.iter().any(|t| t == "Changes are read on this computer only"), "{said:?}");
}

#[test]
fn opening_closing_and_leaving_move_the_two_flags_and_close_forgets_the_chip() {
    let mut s = scene("flags", "change-review");
    let mut tx = Tx::default();
    assert!(s.change_front().is_some() && s.change_open());
    s.leave_change(&mut tx);
    assert!(s.change_front().is_none() && s.change_open(), "a tab shown instead: the chip stays");
    s.open_change(None, &mut tx).unwrap();
    assert!(s.change_front().is_some(), "the chip returns to it");
    s.close_change(&mut tx);
    assert!(s.change_front().is_none() && !s.change_open());
    assert!(s.open_change(Some("nope".into()), &mut tx).is_err());
}

#[test]
fn a_tab_command_leaves_the_view_and_a_failed_one_does_not() {
    let mut s = scene("leave", "change-review");
    let mut tx = Tx::default();
    s.run_as("tab.select", serde_json::json!({ "id": "tab2" }), false, &mut tx);
    assert!(s.change_front().is_none() && s.change_open(), "tab.select shows that tab and leaves the view behind");
    s.run_as("change.open", serde_json::Value::Null, false, &mut tx);
    assert!(s.change_front().is_some());
    let answer = s.run_as("tab.select", serde_json::json!({ "id": "no-such-tab" }), false, &mut tx);
    assert!(answer["error"].is_string());
    assert!(s.change_front().is_some(), "a tab that is not there changes nothing");
    s.run_as("change.close", serde_json::Value::Null, false, &mut tx);
    assert!(!s.change_open());
}

#[test]
fn the_commands_drive_the_view_and_refuse_when_none_is_shown() {
    let mut s = scene("commands", "change-review");
    let mut tx = Tx::default();
    for (to, expect) in [("down", 1), ("down", 2), ("up", 1), ("bottom", 40), ("top", 0)] {
        assert_eq!(s.run_as("change.move", serde_json::json!({ "to": to }), false, &mut tx)["ok"], true);
        assert_eq!(s.changes["sp1"].cursor, expect, "{to}");
    }
    assert!(s.run_as("change.move", serde_json::json!({ "to": "sideways" }), false, &mut tx)["error"].is_string());
    s.run_as("change.mode", serde_json::json!({ "mode": "walkthrough" }), false, &mut tx);
    assert_eq!(s.changes["sp1"].mode, Mode::Walkthrough);
    s.run_as("change.mode", serde_json::json!({ "mode": "review" }), false, &mut tx);
    // The mode and the cursor are in ui.json's state, not the layout's.
    assert_eq!(s.ui.change["sp1"].mode, Mode::Review);
    s.close_change(&mut tx);
    assert!(s.run_as("change.move", serde_json::json!({ "to": "down" }), false, &mut tx)["error"].as_str().unwrap().contains("no Change view"));
}

pub(super) fn runtime(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text)
}

/// An element's text without the marks the kit puts around inline code: the thin spaces it padded the code with, and the bidi isolate marks
/// (U+2066 to U+2069) that make code a left-to-right unit since the isolate change (rune 2026-11-10 "inline code is a left-to-right isolate").
pub(super) fn without_code_marks(text: &str) -> String {
    text.replace(|c| matches!(c, '\u{202f}' | '\u{2066}'..='\u{2069}'), "")
}

// ---- a big diff ---------------------------------------------------------------------------------------------

/// 20 files of 8 hunks of 100 lines: 16 000 lines of patch (and 320 more of headers).
fn big() -> (String, Vec<u8>) {
    let (mut patch, mut raw_z) = (String::new(), Vec::new());
    for f in 0..20 {
        let path = format!("src/gen/file_{f:02}.rs");
        patch.push_str(&format!("diff --git a/{path} b/{path}\nindex 1111111..2222222 100644\n--- a/{path}\n+++ b/{path}\n"));
        for h in 0..8 {
            let start = 1 + h * 200;
            patch.push_str(&format!("@@ -{start},53 +{start},53 @@ fn generated_{f}_{h}() {{\n"));
            for i in 0..3 {
                patch.push_str(&format!("     let context_{i} = {h};\n"));
            }
            for i in 0..47 {
                patch.push_str(&format!("-    let old_{i} = {f} + {h} + {i};\n"));
            }
            for i in 0..47 {
                patch.push_str(&format!("+    let new_{i} = {f} * {h} * {i};\n"));
            }
            for i in 0..3 {
                patch.push_str(&format!("     let after_{i} = {h};\n"));
            }
        }
        raw_z.extend_from_slice(format!(":100644 100644 0000000 0000000 M\0{path}\0").as_bytes());
    }
    (patch, raw_z)
}

/// The rows a view builds are the ones in the viewport and a few around it, not the diff's: a view over 16 000 lines
/// builds a few dozen, and a frame over it does not take longer than a frame over a small one.
#[test]
fn a_view_over_sixteen_thousand_lines_builds_only_what_is_on_screen() {
    let (patch, raw_z) = big();
    let index = rundr_explain::diff::parse(&patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    assert_eq!(index.files.iter().flat_map(|f| &f.hunks).map(|h| h.lines.len()).sum::<usize>(), 16_000);
    let began = std::time::Instant::now();
    let v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    let parsed = began.elapsed();
    assert!(v.rows.len() > 16_000, "{} rows", v.rows.len());

    let mut s = scene("big", "change-review");
    s.changes.insert("sp1".into(), v);
    let mut rt = runtime(s, (1280.0, 800.0));
    let began = std::time::Instant::now();
    rt.frame(1.0 / 60.0);
    let first = began.elapsed();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    let rows = |rt: &Runtime<Rundr>| {
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with('f') && k[1..].starts_with(|c: char| c.is_ascii_digit()) && !k.contains("-"))).count()
    };
    let built = rows(&rt);
    let visible = rt.state.changes["sp1"].visible.len();
    // The cursor moves a long way: still a screenful.
    rt.state.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, &mut Tx::default());
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let after = rows(&rt);
    println!(
        "a view over {} rows: patch parsed and rows laid out in {parsed:?}; first frame {first:?}; rows in view: {visible}; rows built for an 800 pt viewport: {built}, after G: {after}",
        rt.state.changes["sp1"].rows.len()
    );
    // rune builds the viewport and a margin around it (about three screens): a few score rows, not sixteen thousand.
    assert!((10..60).contains(&visible), "{visible} rows in view");
    assert!((visible..=150).contains(&built), "{built} rows built for a window 800 points tall");
    assert!((10..=150).contains(&after), "{after} rows built after the cursor went to the bottom");
}

/// The same over the split layout: 47 removed lines paired with 47 added make half the rows, and still only the viewport and a margin are built.
#[test]
fn a_view_over_sixteen_thousand_lines_in_the_split_layout_builds_only_what_is_on_screen() {
    let (patch, raw_z) = big();
    let index = rundr_explain::diff::parse(&patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let began = std::time::Instant::now();
    let mut v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    assert!(v.fit_layout(crate::settings::ChangeLayout::Split, 0.0));
    let laid_out = began.elapsed();
    let rows = v.rows.len();
    assert!((8_000..9_000).contains(&rows), "{rows} rows: the 94 changed lines of each hunk are 47 rows, the 6 unchanged ones 6");
    let mut s = scene("big-split", "change-review");
    s.settings.change_layout = crate::settings::ChangeLayout::Split;
    s.changes.insert("sp1".into(), v);
    let mut rt = runtime(s, (1600.0, 1000.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.changes["sp1"].split, "a window this wide has room for two halves beside the tree");
    let built_rows = |rt: &Runtime<Rundr>| {
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with('f') && k[1..].starts_with(|c: char| c.is_ascii_digit()) && !k.contains("-"))).count()
    };
    let (built, visible) = (built_rows(&rt), rt.state.changes["sp1"].visible.len());
    println!("a split view over {rows} rows: patch parsed and both layouts' rows made in {laid_out:?}; rows in view: {visible}; rows built: {built}");
    assert!((10..80).contains(&visible), "{visible} rows in view");
    assert!((visible..=200).contains(&built), "{built} rows built for a window 1000 points tall");
    rt.state.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, &mut Tx::default());
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!((10..=200).contains(&built_rows(&rt)), "{} rows built after the cursor went to the bottom", built_rows(&rt));
}

/// The same with "wrap lines" on and a 400-character line in every hunk: rows of different heights still build only the viewport and a margin.
#[test]
fn a_view_over_sixteen_thousand_lines_with_wrapped_rows_builds_only_what_is_on_screen_and_a_wrapped_row_is_taller() {
    let (patch, raw_z) = big();
    let patch = patch.replace("+    let new_5 = ", &format!("+    let new_5 = {}", "word ".repeat(80)));
    let index = rundr_explain::diff::parse(&patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let mut v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    v.wrap = true;
    assert!(v.rows.len() > 16_000, "{} rows", v.rows.len());
    let mut s = scene("big-wrap", "change-review");
    s.settings.change_wrap = true;
    s.changes.insert("sp1".into(), v);
    let mut rt = runtime(s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let rows = |rt: &Runtime<Rundr>| {
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with('f') && k[1..].starts_with(|c: char| c.is_ascii_digit()) && !k.contains("-"))).count()
    };
    let (built, visible) = (rows(&rt), rt.state.changes["sp1"].visible.len());
    assert!((10..60).contains(&visible), "{visible} rows in view");
    assert!((visible..=150).contains(&built), "{built} rows built for an 800 point window");
    // The cursor goes to a line that wraps (the 400-character one of the first hunk, 59 rows down), and then a long way: still a screenful, and
    // the wrapped row is taller than a line of code.
    let at = rt.state.changes["sp1"].rows.iter().position(|r| *r == Row::Line { f: 0, h: 0, i: 3 + 47 + 5 }).unwrap();
    rt.state.changes.get_mut("sp1").unwrap().move_to(at, &mut Tx::default());
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    let long = rt.elements().into_iter().find(|e| e.path.ends_with("/f0.h0.l55")).expect("the long row is built once the cursor is there");
    assert!(long.rect[3] >= 3.0 * 20.0, "a 400-character line in a column of about 100 takes four lines: {:?}", long.rect);
    assert!((10..=150).contains(&rows(&rt)), "{} rows built", rows(&rt));
    rt.state.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, &mut Tx::default());
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!((10..=150).contains(&rows(&rt)), "{} rows built after the cursor went to the bottom", rows(&rt));
}

// ---- a real repository ----------------------------------------------------------------------------------------

pub(super) fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn numbered(n: u32) -> String {
    (1..=n).map(|i| format!("fn line_{i}() {{}}\n")).collect()
}

/// A worktree on a branch three commits ahead of `origin/main`, made with git in a temporary folder: no network.
pub(super) fn worktree(name: &str) -> (crate::tmp::Tmp, std::path::PathBuf) {
    let root = crate::tmp::Tmp::new(&format!("change-git-{name}"));
    let (origin, main, wt) = (root.join("origin.git"), root.join("main"), root.join("wt"));
    git(&root, &["init", "--bare", "-b", "main", origin.to_str().unwrap()]);
    git(&root, &["clone", origin.to_str().unwrap(), main.to_str().unwrap()]);
    std::fs::write(main.join("a.rs"), numbered(120)).unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-m", "start"]);
    git(&main, &["push", "origin", "HEAD:main"]);
    git(&main, &["fetch", "origin"]);
    git(&main, &["worktree", "add", "--track", "-b", "feature", wt.to_str().unwrap(), "origin/main"]);
    let a = numbered(120);
    std::fs::write(wt.join("a.rs"), a.replace("line_10()", "line_ten()")).unwrap();
    git(&wt, &["commit", "-am", "one"]);
    std::fs::write(wt.join("a.rs"), a.replace("line_10()", "line_ten()").replace("line_90()", "line_ninety()")).unwrap();
    std::fs::write(wt.join("b.rs"), "fn b() {}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "two"]);
    std::fs::write(wt.join("b.rs"), "fn b() {}\nfn c() {}\n").unwrap();
    git(&wt, &["commit", "-am", "three"]);
    (root, wt)
}

#[test]
fn a_pushed_worktree_branch_has_the_same_change_and_the_chip_probe_sees_its_work() {
    let (root, wt) = worktree("pushed");
    let folder = wt.to_str().unwrap();
    let explain = root.join("home").join("explain");
    let before = load(&wt, &explain).unwrap();
    assert_eq!(crate::git::local(folder).0.ahead, 3, "ahead of its tracking branch, which here is the target");
    // Pushed under its own name: nothing is ahead of the tracking branch any more, and the change is the same.
    git(&wt, &["push", "-u", "origin", "feature"]);
    assert_eq!(crate::git::local(folder).0.ahead, 0);
    let pushed = load(&wt, &explain).unwrap();
    assert_eq!((pushed.change.commits.len(), pushed.change.against.as_deref()), (3, Some("origin/main")));
    assert_eq!((&pushed.change.base, &pushed.change.head), (&before.change.base, &before.change.head));
    assert!(!pushed.patch.is_empty(), "the diff is there");
    // The sidebar's chip: the probe sees work to review (no session in this home yet) with the tracking branch at 0 ahead.
    assert_eq!(probe_session(&wt, &explain.join("other"), false), Some(Probe { session: false, figure: None }));
}

#[test]
fn a_worktree_with_nothing_to_review_has_no_probe() {
    let (root, wt) = worktree("nothing");
    git(&wt, &["reset", "--hard", "origin/main"]);
    assert_eq!(probe_session(&wt, &root.join("home").join("explain"), false), None, "no commits its target lacks");
}

#[test]
fn the_header_and_the_empty_state_name_what_the_change_was_compared_with() {
    use super::view::{commits_text, empty_copy};
    assert_eq!(commits_text(3, Some("origin/main")), "3 commits \u{b7} vs origin/main");
    assert_eq!(commits_text(1, Some("origin/develop")), "1 commit \u{b7} vs origin/develop");
    assert_eq!(commits_text(2, None), "2 commits", "a change not made from a worktree names nothing");
    let (title, detail) = empty_copy(Some("origin/main"));
    assert_eq!(title, "Nothing ahead of origin/main");
    assert!(!detail.to_lowercase().contains("upstream") && !detail.contains("wrong"), "{detail}");
    assert_eq!(empty_copy(None).0, "Nothing ahead yet");
}

#[test]
fn a_real_worktree_loads_with_the_commit_count_of_its_target() {
    let (root, wt) = worktree("ahead");
    let loaded = load(&wt, &root.join("home").join("explain")).unwrap();
    let count = git(&wt, &["rev-list", "--count", "origin/main..HEAD"]).trim().parse::<usize>().unwrap();
    assert_eq!((count, loaded.change.commits.len()), (3, 3), "the commit count is `git rev-list --count <target>..HEAD`");
    assert_eq!(loaded.change.against.as_deref(), Some("origin/main"));
    assert_eq!(loaded.index.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.rs", "b.rs"]);
    assert!(loaded.change.label.ends_with("feature"), "{}", loaded.change.label);

    // The kit's parser reads the patch git printed, and the file's texts come from the objects at both ends: the file
    // opens with git's own hunks.
    let mut v = ChangeView::ready(1, loaded, None);
    assert_eq!(v.diff.files().len(), 2);
    assert_eq!(v.diff.files()[0].hunks.len(), 2);
    v.cursor = at(&v, Row::Bar { f: 0, gap: 1 });
    let want = v.open_at_cursor(&mut tx()).unwrap_err();
    let blobs = v.blobs.clone().unwrap();
    assert!(!blobs.instant(), "a repository's texts are read off the UI thread");
    let texts = blobs.texts("a.rs", "a.rs");
    let before = v.rows.len();
    v.texts_arrived(want, texts).unwrap();
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 1 })));
    assert!(v.rows.len() > before + 70, "the lines between the two hunks are rows now: {} more", v.rows.len() - before);
    // Git's default pattern names a hunk by the last line above it that starts with a letter: the signature comes from git.
    assert_eq!((v.hunk_title(0, 0).as_str(), v.hunk_title(0, 1).as_str()), ("fn line_6() {}", "fn line_86() {}"));
    assert_eq!(v.hunk_title(1, 0), "b.rs:1", "a file added in the change has nothing above its first line: the path and the line");
}

#[test]
fn a_folder_that_is_no_repository_fails_with_git_s_words_and_the_view_says_so() {
    let dir = crate::tmp::Tmp::new("change-nogit");
    let message = load(&dir, &dir.join("home").join("explain")).err().expect("not a repository");
    assert!(!message.is_empty());
    let mut v = ChangeView::new(1);
    v.fail(message.clone());
    assert_eq!(v.load, Load::Failed(message));
}

// ---- a restart ----------------------------------------------------------------------------------------------------

#[test]
fn a_restart_reads_back_what_is_open_its_mode_and_its_cursor_and_the_layout_has_none_of_it() {
    let mut s = scene("restart", "change-review");
    let mut tx = Tx::default();
    s.run_as("change.move", serde_json::json!({ "to": "next-hunk" }), false, &mut tx);
    s.run_as("change.mode", serde_json::json!({ "mode": "walkthrough" }), false, &mut tx);
    s.change_dirty = Some(0.0);
    s.poll_change(&mut Tx::default());
    s.save_ui();
    // A second window over the same folder: the first thing it reads is ui.json.
    let again = restart("restart");
    let ui = &again.ui.change["sp1"];
    assert!(ui.open && ui.front);
    assert_eq!(ui.mode, Mode::Walkthrough);
    assert_eq!(ui.cursor, Some(Anchor { path: fixture::PARSE.into(), hunk: Some(0), line: None }));
    // Only the app's own state file has it: the layout the core keeps is the model's, which knows nothing of it.
    let layout = serde_json::to_string(&s.model.tabs().map(|t| t.name.clone()).collect::<Vec<_>>()).unwrap();
    assert!(!layout.contains("change") && !layout.contains("Change"), "{layout}");
    assert!(s.model.space("sp1").unwrap().tabs.iter().all(|t| t.name != "Change"), "it is not a tab of the space");
}

#[test]
fn a_load_answers_the_view_that_asked_and_an_older_answer_is_dropped() {
    let mut s = scene("answer", "change-loading");
    // What a restart left in ui.json for the space: its mode and where the cursor was.
    let ui = s.ui.change.get_mut("sp1").unwrap();
    ui.mode = Mode::Walkthrough;
    ui.cursor = Some(Anchor { path: fixture::FOLD.into(), hunk: Some(0), line: None });
    s.change_loaded("sp1", 99, Ok(loaded()));
    assert_eq!(s.changes["sp1"].load, Load::Loading, "an answer for another load is dropped");
    s.change_loaded("sp1", 1, Ok(loaded()));
    let v = &s.changes["sp1"];
    assert_eq!(v.load, Load::Ready);
    assert_eq!(v.mode, Mode::Walkthrough);
    assert_eq!(v.rows[v.cursor], Row::Hunk { f: 1, h: 0 }, "the cursor is back on the hunk it was on");
    s.change_loaded("sp1", 1, Err("git is not here".into()));
    assert_eq!(s.changes["sp1"].load, Load::Failed("git is not here".into()));
    // Opening it again reads the change again; one that is loading or ready is left alone (its range is pinned).
    let mut tx = Tx::default();
    s.open_change(None, &mut tx).unwrap();
    assert_eq!((s.changes["sp1"].load.clone(), s.change_loads), (Load::Loading, 1));
    s.open_change(None, &mut tx).unwrap();
    assert_eq!(s.change_loads, 1, "no second load while one is out");
}

#[test]
fn a_restart_that_left_a_view_open_starts_its_load_when_the_space_is_there() {
    let mut s = scene("poll", "change-review");
    s.changes.clear();
    assert!(s.poll_change(&mut Tx::default()), "the poll starts the load and says the view changed");
    assert_eq!((s.changes["sp1"].load.clone(), s.change_loads), (Load::Loading, 1));
    // Nothing is loaded for a space that is not in front, or that is closed.
    let mut closed = scene("poll-closed", "change-review");
    closed.changes.clear();
    closed.ui.change.get_mut("sp1").unwrap().front = false;
    assert!(!closed.poll_change(&mut Tx::default()));
    assert!(closed.changes.is_empty());
}

// ---- reading: coverage, its saving, the steps ------------------------------------------------------------------------

/// A key as the window hands it to the view.
pub(super) fn press(s: &mut Rundr, name: &str, tx: &mut Tx) -> bool {
    let key = match name {
        "Enter" => rune::Key::Enter,
        n => rune::Key::Text(n.to_owned()),
    };
    s.change_key(&rune::KeyEvent { key, mods: rune::Mods::default() }, tx)
}

/// `change-review` with the rows 0 to 8 in sight (the file's header, the bar, the first hunk's header and its first five
/// lines: the changed ones are the 4th and 5th of the hunk), as the list would report them.
pub(super) fn reading(name: &str) -> Rundr {
    let mut s = scene(name, "change-review");
    assert!(s.change_visible("sp1", 0..9));
    s
}

pub(super) fn seen(s: &Rundr) -> u32 {
    s.changes["sp1"].total().lines_seen
}

fn session_dir(s: &Rundr) -> std::path::PathBuf {
    paths::session_dir_in(&crate::settings::home_dir().join("explain"), s.changes["sp1"].change.as_ref().unwrap()).unwrap()
}

#[test]
fn nothing_is_read_before_a_key_has_been_handled_and_the_dwell_is_not_cut_short() {
    let dwell = dwell::line_secs();
    let mut s = reading("dwell-key");
    let mut tx = Tx::default();
    // Opened, not yet touched: a minute in view marks nothing.
    for t in [0.0, dwell, 60.0] {
        s.poll_change_at(t, &mut tx);
    }
    assert_eq!(seen(&s), 0);
    // A key the view uses starts it; the lines in view are due a dwell later, not before.
    assert!(press(&mut s, "j", &mut tx));
    s.poll_change_at(100.0, &mut tx);
    s.poll_change_at(100.0 + dwell - 0.001, &mut tx);
    assert_eq!(seen(&s), 0, "just short of the dwell");
    assert!(s.poll_change_at(100.0 + dwell, &mut tx), "the poll says the view changed");
    assert_eq!(seen(&s), 2, "the two changed lines of the rows in sight (the context ones never count)");
    assert!(!s.poll_change_at(200.0, &mut tx), "and nothing more once they are seen");
    // A key the view does not use (Tab) is not one that starts it.
    let mut s = reading("dwell-tab");
    assert!(!s.change_key(&rune::KeyEvent { key: rune::Key::Tab, mods: rune::Mods::default() }, &mut tx));
    s.poll_change_at(1.0, &mut tx);
    s.poll_change_at(9.0, &mut tx);
    assert_eq!(seen(&s), 0);
}

#[test]
fn every_condition_of_reading_gates_it_and_when_it_lifts_the_time_starts_afresh() {
    let dwell = dwell::line_secs();
    type Flip = fn(&mut Rundr);
    // Each gate with whether closing it ends the movement that opened the dwell: a window that loses focus does not (the person comes back to the place), the others do.
    let gates: [(&str, Flip, Flip, bool); 5] = [
        ("the window is not active", |s| s.window_active = false, |s| s.window_active = true, false),
        ("an overlay is open", |s| s.overlays.push(crate::state::Overlay::Help), |s| s.overlays.clear(), true),
        ("the search field is open", |s| s.changes.get_mut("sp1").unwrap().search.open = true, |s| s.changes.get_mut("sp1").unwrap().search.open = false, true),
        ("the view is in Walkthrough", |s| s.changes.get_mut("sp1").unwrap().mode = Mode::Walkthrough, |s| s.changes.get_mut("sp1").unwrap().mode = Mode::Review, true),
        ("the view is behind a tab", |s| s.ui.change.get_mut("sp1").unwrap().front = false, |s| s.ui.change.get_mut("sp1").unwrap().front = true, true),
    ];
    for (n, (what, close, lift, ends)) in gates.into_iter().enumerate() {
        let mut s = reading(&format!("gate-{n}"));
        let mut tx = Tx::default();
        assert!(press(&mut s, "j", &mut tx));
        // Watched for a while, then the gate closes: what was watched is forgotten.
        s.poll_change_at(10.0, &mut tx);
        close(&mut s);
        s.poll_change_at(10.0 + dwell / 2.0, &mut tx);
        s.poll_change_at(50.0, &mut tx);
        assert_eq!(seen(&s), 0, "{what}: nothing is read");
        lift(&mut s);
        if ends {
            // What closed the gate was not movement and ended the movement that was: the screen is read again only after the next one.
            s.poll_change_at(60.0, &mut tx);
            s.poll_change_at(70.0, &mut tx);
            assert_eq!(seen(&s), 0, "{what}: until the person moves again");
            assert!(press(&mut s, "j", &mut tx));
        }
        s.poll_change_at(100.0, &mut tx);
        s.poll_change_at(100.0 + dwell - 0.001, &mut tx);
        assert_eq!(seen(&s), 0, "{what}: the dwell starts when it lifts, not before");
        s.poll_change_at(100.0 + dwell, &mut tx);
        assert_eq!(seen(&s), 2, "{what}: read once it has lifted and a key has moved, for the dwell");
    }
}

#[test]
fn a_row_that_leaves_before_the_dwell_marks_nothing_and_one_that_returns_starts_afresh() {
    let dwell = dwell::line_secs();
    let mut s = reading("jump");
    let mut tx = Tx::default();
    assert!(press(&mut s, "j", &mut tx));
    s.poll_change_at(5.0, &mut tx);
    // A jump to the end: the rows scroll away before the dwell is over.
    assert!(s.change_visible("sp1", 30..41));
    s.poll_change_at(5.0 + dwell / 2.0, &mut tx);
    assert!(s.change_visible("sp1", 0..9));
    s.poll_change_at(5.0 + dwell + 0.1, &mut tx);
    assert_eq!(seen(&s), 0, "back in sight, but it started again when it came back");
    s.poll_change_at(5.0 + dwell + 0.1 + dwell, &mut tx);
    assert_eq!(seen(&s), 2);
}

#[test]
fn coverage_is_written_a_moment_after_the_last_change_and_when_the_view_is_left_or_the_app_quits() {
    let dwell = dwell::line_secs();
    let mut s = reading("save");
    let mut tx = Tx::default();
    let dir = session_dir(&s);
    assert!(dir.join(store::SESSION_FILE).is_file(), "session.json is written when the change is first loaded");
    assert!(!dir.join(store::COVERAGE_FILE).exists());
    press(&mut s, "j", &mut tx);
    s.poll_change_at(1.0, &mut tx);
    s.poll_change_at(1.0 + dwell, &mut tx);
    let on_disk = || store::load_coverage(&dir).unwrap().hunks.values().map(|h| h.seen.len()).sum::<usize>();
    assert_eq!((seen(&s), on_disk()), (2, 0), "marked in memory, not yet written");
    s.poll_change_at(1.0 + dwell + cover::SAVE_AFTER - 0.001, &mut tx);
    assert_eq!(on_disk(), 0, "the debounce is not over");
    s.poll_change_at(1.0 + dwell + cover::SAVE_AFTER, &mut tx);
    assert_eq!(on_disk(), 2, "150 ms after the last change");
    let marked = || store::load_coverage(&dir).unwrap().hunks.values().filter(|h| h.marked).count();
    // The view closing writes what is unsaved at once: `m` marks the first hunk (the cursor is on the bar above it).
    assert!(press(&mut s, "m", &mut tx));
    assert_eq!(marked(), 0, "marked in memory only");
    s.run_as("change.close", serde_json::Value::Null, false, &mut tx);
    assert_eq!(marked(), 1, "closing the view flushes");
    // Leaving the space for another one does too: `M` marks every hunk of the file.
    s.run_as("change.open", serde_json::Value::Null, false, &mut tx);
    s.change_act(keys::Act::MarkFile, &mut tx);
    assert_eq!(marked(), 1);
    s.run_as("space.select", serde_json::json!({ "id": "sp2" }), false, &mut tx);
    assert_eq!(marked(), 2, "both hunks of the file, written when the space was switched");
    // And quitting: `M` ticked the file, which folded it and took the cursor on to the next file's header. `gg` is back at the first file's: Enter unfolds
    // it, and `m` on the bar above its first hunk takes that hunk's mark off.
    s.run_as("space.select", serde_json::json!({ "id": "sp1" }), false, &mut tx);
    assert!(matches!(s.changes["sp1"].row(s.changes["sp1"].cursor), Some(Row::File(1))), "after M the cursor is on the next file's header");
    assert!(press(&mut s, "g", &mut tx));
    assert!(press(&mut s, "g", &mut tx));
    assert!(press(&mut s, "Enter", &mut tx));
    assert!(press(&mut s, "j", &mut tx));
    s.change_act(keys::Act::MarkHunk, &mut tx);
    assert_eq!(marked(), 2);
    s.change_flush(true);
    assert_eq!(marked(), 1, "what the app had not written when it quit");
}

#[test]
fn m_marks_the_hunk_under_the_cursor_and_shift_m_every_hunk_of_its_file_and_a_lock_file_cannot_be_marked() {
    let mut v = view();
    let mut tx = Tx::default();
    v.cursor = at(&v, Row::Line { f: 0, h: 1, i: 3 });
    assert_eq!(v.mark(false, 1.0, &mut tx), Ok(()));
    assert_eq!(v.total().hunks_viewed, 1);
    assert_eq!(v.hunk_figures(0, 1).map(|t| (t.viewed, t.tally.lines_seen)), Some((true, 3)), "all three changed lines of the marked hunk are seen");
    assert_eq!(v.hunk_figures(0, 0).map(|t| t.viewed), Some(false));
    // Again: the mark comes off.
    assert_eq!(v.mark(false, 2.0, &mut tx), Ok(()));
    assert_eq!(v.total().hunks_viewed, 0);
    // M: every hunk of the file.
    assert_eq!(v.mark(true, 3.0, &mut tx), Ok(()));
    assert_eq!((v.total().hunks_viewed, v.total().lines_seen), (2, 7));
    // The lock file: open its fold and put the cursor on its hunk; neither key counts or marks it.
    v.cursor = at(&v, Row::File(2));
    v.toggle_file(&mut tx);
    v.cursor = at(&v, Row::Line { f: 2, h: 0, i: 2 });
    let before = v.total();
    for whole in [false, true] {
        let said = v.mark(whole, 4.0, &mut tx).unwrap_err();
        assert!(said.contains("Cargo.lock") && said.contains("not counted"), "{said}");
    }
    assert_eq!(v.total(), before);
    assert_eq!(v.hunk_figures(2, 0), None, "a lock file's hunk has no figure");
    assert_eq!(v.file_figures(2), None);
    assert_eq!(v.file_figures(3), None, "nor a deleted file");
}

fn steps_view(name: &str) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, fixture::loaded(&root, fixture::Seed { walkthrough: true, ..Default::default() }), None)
}

#[test]
fn the_rail_lists_the_steps_and_each_one_is_checked_only_when_its_own_lines_are_read_by_hand() {
    let mut v = steps_view("rail-checks");
    let mut tx = Tx::default();
    assert!(v.has_rail());
    assert_eq!(v.steps().len(), 3);
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Open, Check::Open, Check::Context]);
    // Scrolling past the lines of the first step's excerpt (lines 3 and 4 of the first hunk) in Review sees them and checks nothing: a step is done by
    // a manual arrival at it that stayed, or by marking its hunk.
    v.cursor = at(&v, Row::Line { f: 0, h: 0, i: 3 });
    let index = v.index.clone().unwrap();
    let (file, hunk) = (&index.files[0], &index.files[0].hunks[0]);
    assert!(v.cover.mark_seen(&index, file, hunk, &[3, 4], 1.0));
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Open, Check::Open, Check::Context]);
    // The player's dwell on the first step counts its lines through the walkthrough: that step is done, and not the second.
    assert!(v.cover.mark_walkthrough(&index, file, hunk, &[3, 4], 1.5));
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Done, Check::Open, Check::Context]);
    // Marking the hunk checks the second as well; the step over unchanged lines stays a dash until its own hunk is marked.
    v.mark(false, 2.0, &mut tx).unwrap();
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Done, Check::Done, Check::Context]);
    v.cursor = at(&v, Row::Hunk { f: 1, h: 0 });
    v.mark(false, 3.0, &mut tx).unwrap();
    assert_eq!(v.check_of(2), Check::Done, "marking its hunk checks a context-only step");
    v.mark(false, 4.0, &mut tx).unwrap();
    assert_eq!(v.check_of(2), Check::Context, "and taking the mark off puts the dash back");
}

#[test]
fn the_step_above_the_diff_is_the_one_that_owns_the_hunk_under_the_cursor() {
    let mut v = steps_view("rail-owner");
    let on = |v: &mut ChangeView, row: Row| {
        v.cursor = at(v, row);
        v.step_at_cursor()
    };
    assert_eq!(on(&mut v, Row::File(0)), None, "a file's header belongs to no step");
    assert_eq!(on(&mut v, Row::Hunk { f: 0, h: 0 }), Some(0), "a header: the first step on the hunk");
    assert_eq!(on(&mut v, Row::Line { f: 0, h: 0, i: 4 }), Some(0), "lines 3 to 4 are the first step's");
    assert_eq!(on(&mut v, Row::Line { f: 0, h: 0, i: 8 }), Some(1), "lines 7 to 8 are the second's");
    assert_eq!(on(&mut v, Row::Line { f: 0, h: 0, i: 5 }), Some(0), "a line of the hunk neither step holds: the first on the hunk");
    assert_eq!(on(&mut v, Row::Line { f: 0, h: 1, i: 3 }), None, "the second hunk of parse.rs has no step");
    assert_eq!(on(&mut v, Row::Hunk { f: 1, h: 0 }), Some(2));
    assert_eq!(on(&mut v, Row::Bar { f: 1, gap: 0 }), Some(2), "a bar goes with the hunk after it");
    assert_eq!(on(&mut v, Row::Bar { f: 0, gap: 1 }), None);
}

#[test]
fn enter_on_a_rail_row_puts_the_cursor_on_its_first_line_and_space_s_moves_the_keys_between_rail_and_diff() {
    let mut v = steps_view("rail-keys");
    let mut tx = Tx::default();
    v.cursor = 0;
    v.toggle_rail();
    assert!(v.rail.focus && v.rail.cursor == 0);
    v.rail_move(true, &mut tx);
    v.rail_move(true, &mut tx);
    v.rail_move(true, &mut tx);
    assert_eq!(v.rail.cursor, 2, "j stops on the last step");
    // The third step is in fold.rs; fold the file first: showing the step opens it.
    v.diff.set_collapsed(1, true);
    v.rebuild_rows();
    assert!(v.show_step(2, &mut tx));
    assert!(!v.diff.collapsed(1));
    assert_eq!(v.rows[v.cursor], Row::Line { f: 1, h: 0, i: 0 });
    assert!(!v.rail.focus, "the keys are back in the diff");
    assert!(v.show_step(1, &mut tx));
    assert_eq!(v.rows[v.cursor], Row::Line { f: 0, h: 0, i: 7 });
    assert!(!v.show_step(9, &mut tx), "no such step");
    // Without a walkthrough there is no rail, and `space s` does nothing.
    let mut plain = view();
    assert!(!plain.has_rail());
    plain.toggle_rail();
    assert!(!plain.rail.focus);
}

#[test]
fn a_space_with_a_session_shows_what_was_read_of_it_without_its_view_being_open() {
    let (root, wt) = worktree("probe");
    let explain = root.join("home").join("explain");
    assert_eq!(probe_session(&wt, &explain, false), Some(Probe { session: false, figure: None }), "no session yet: the chip slot has the quiet Review, not a figure");
    // Loading the change writes its session; nothing is read yet, but there are lines to read: the chip says 0 of them.
    let loaded = load(&wt, &explain).unwrap();
    assert!(explain.join("sessions").is_dir());
    let total = probe_session(&wt, &explain, false).and_then(|p| p.figure).expect("a session with a diff to read");
    assert_eq!((total.lines_seen, total.lines_total > 0), (0, true));
    // Reading some and flushing (what the view's close does) moves it.
    let mut tx = Tx::default();
    let mut v = ChangeView::ready(1, loaded, None);
    v.cursor = at(&v, Row::Hunk { f: 0, h: 0 });
    v.mark(false, 1.0, &mut tx).unwrap();
    v.cover.flush().unwrap();
    let read = probe_session(&wt, &explain, false).and_then(|p| p.figure).unwrap();
    assert_eq!(read, v.total());
    assert!(read.lines_seen > 0 && read.lines_seen < read.lines_total);
}

// ---- selection, notes, the closing summary and the export --------------------------------------------------------

/// The fixture's change with the session under `name`'s own folder, seeded as `seed` says.
fn session_view(name: &str, seed: fixture::Seed) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, fixture::loaded(&root, seed), None)
}

#[test]
fn v_starts_a_selection_at_the_cursor_j_and_k_stretch_it_and_it_stays_in_its_hunk_and_a_second_v_lets_it_go() {
    let mut v = view();
    let mut tx = tx();
    assert!(v.select_start().is_err(), "the cursor is on a file's header: no line to start on");
    assert_eq!(v.selection, None);
    v.cursor = at(&v, Row::Line { f: 0, h: 0, i: 3 });
    v.select_start().unwrap();
    assert_eq!(v.selection, Some(Selection::at(0, 0, 3)));
    v.select_move(true, &mut tx);
    v.select_move(true, &mut tx);
    assert_eq!(v.selection.map(|s| s.range()), Some((3, 5)));
    assert_eq!(v.cursor, at(&v, Row::Line { f: 0, h: 0, i: 5 }), "the cursor goes with the end that moves");
    assert!((3..=5).all(|i| v.selected(0, 0, i)) && !v.selected(0, 0, 6) && !v.selected(0, 1, 4));
    for _ in 0..30 {
        v.select_move(true, &mut tx);
    }
    assert_eq!(v.selection.map(|s| s.range()), Some((3, 11)), "the hunk's last line is the end");
    assert_eq!(v.row(v.cursor), Some(Row::Line { f: 0, h: 0, i: 11 }));
    for _ in 0..30 {
        v.select_move(false, &mut tx);
    }
    assert_eq!(v.selection.map(|s| s.range()), Some((0, 3)), "k past the anchor stretches the other way");
    v.select_start().unwrap();
    assert_eq!(v.selection, None, "V again lets it go");
    // A press on a line's number selects it; Shift stretches it, in the same hunk only.
    let at_row = |v: &ChangeView, i| at(v, Row::Line { f: 0, h: 0, i });
    v.select_press(at_row(&v, 4), rune_kit::diff::Side::New, false, &mut tx);
    v.select_press(at_row(&v, 8), rune_kit::diff::Side::New, true, &mut tx);
    assert_eq!(v.selection.map(|s| s.range()), Some((4, 8)));
    let other = at(&v, Row::Line { f: 0, h: 1, i: 2 });
    v.select_press(other, rune_kit::diff::Side::New, true, &mut tx);
    assert_eq!(v.selection, Some(Selection::at(0, 1, 2)), "Shift into another hunk starts again there");
}

#[test]
fn c_writes_on_the_selection_or_the_line_a_line_with_a_note_is_edited_and_an_empty_save_deletes_it() {
    let mut v = view();
    let line = |i| Row::Line { f: 0, h: 0, i };
    v.cursor = at(&v, line(4));
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 4, end: 4 }, None));
    assert_eq!(v.compose_open(target, existing), "", "a new note starts empty");
    assert_eq!(v.rows[v.cursor + 1], Row::Compose { f: 0, h: 0 }, "the composer is the row under the line");
    assert_eq!(v.compose_save("  Why a clone?\n", 1.0), Some(Outcome::Created(0)));
    assert!(v.compose.is_none() && v.rows[at(&v, line(4)) + 1] == Row::Saved { f: 0, h: 0, n: 0 }, "the note's row is under its line");
    assert!(v.has_note(0, 0, 4) && !v.has_note(0, 0, 3), "the line carries the note mark");
    // c on that line again edits that note, with its words.
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!(existing, Some(0));
    assert_eq!(v.compose_open(target, existing), "Why a clone?");
    assert!(!v.rows.contains(&Row::Saved { f: 0, h: 0, n: 0 }), "the note being edited has no row of its own: the composer is in its place");
    assert_eq!(v.compose_save("Why a clone, and why here?", 2.0), Some(Outcome::Updated(0)));
    assert_eq!((v.notes.count(), v.notes.get(0).map(|n| n.body.clone())), (1, Some("Why a clone, and why here?".to_owned())));
    // A selection of lines is a note of its own (a different range from the line's), under its last line.
    v.selection = Some(Selection { f: 0, h: 0, anchor: 3, head: 5 });
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 3, end: 5 }, None));
    v.compose_open(target, existing);
    assert_eq!(v.rows[at(&v, line(5)) + 1], Row::Compose { f: 0, h: 0 }, "under the last line of the selection");
    assert_eq!(v.compose_save("These three.", 3.0), Some(Outcome::Created(1)));
    assert_eq!(v.selection, None, "the selection was what the note was for");
    assert_eq!(v.notes.get(1).map(|n| (n.line_idx, n.line_end)), Some((Some(3), Some(5))));
    // C writes on the hunk, under its header; on a header it is the same.
    v.cursor = at(&v, line(4));
    let (target, _) = v.note_target(true).unwrap();
    assert_eq!(target, Target::Hunk { f: 0, h: 0 });
    v.compose_open(target, None);
    assert_eq!(v.rows[at(&v, Row::Hunk { f: 0, h: 0 }) + 1], Row::Compose { f: 0, h: 0 });
    v.compose_cancel();
    assert!(v.compose.is_none() && v.notes.count() == 2, "Cancel saves nothing");
    // The cursor on a saved note: c edits that note, whichever line it is under.
    v.cursor = at(&v, Row::Saved { f: 0, h: 0, n: 1 });
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 3, end: 5 }, Some(1)));
    // Saved empty, it is deleted, and its row and its mark are gone.
    v.compose_open(target, existing);
    assert_eq!(v.compose_save("   ", 4.0), Some(Outcome::Deleted));
    assert_eq!(v.notes.count(), 1);
    assert!(!v.rows.contains(&Row::Saved { f: 0, h: 0, n: 1 }) && !v.has_note(0, 0, 3));
    // d d on the other one: the cursor goes to the row above it.
    v.cursor = at(&v, Row::Saved { f: 0, h: 0, n: 0 });
    let above = v.cursor - 1;
    assert!(v.note_delete(0, 5.0));
    assert_eq!((v.notes.count(), v.cursor), (0, above));
    assert!(!v.rows.iter().any(|r| matches!(r, Row::Saved { .. })));
}

#[test]
fn the_rows_follow_the_notes_a_note_on_a_range_sits_under_its_last_line() {
    let v = session_view("note-rows", fixture::Seed { notes: true, ..Default::default() });
    // The fixture's notes: one line of the first hunk (line 4), three lines of the second (3 to 5).
    assert_eq!(v.rows[at(&v, Row::Line { f: 0, h: 0, i: 4 }) + 1], Row::Saved { f: 0, h: 0, n: 0 });
    assert_eq!(v.rows[at(&v, Row::Line { f: 0, h: 1, i: 5 }) + 1], Row::Saved { f: 0, h: 1, n: 1 }, "under the last of its three lines");
    assert_eq!(v.rows[at(&v, Row::Line { f: 0, h: 1, i: 4 }) + 1], Row::Line { f: 0, h: 1, i: 5 }, "and not under the ones before it");
    assert!((3..=5).all(|i| v.has_note(0, 1, i)) && !v.has_note(0, 1, 6) && !v.has_note(0, 1, 2), "every line of it carries the mark");
    assert_eq!((v.notes_in_file(0), v.notes_in_file(1)), (2, 0));
    assert_eq!(v.listed_notes(), [0, 1], "by file, hunk and line");
}

#[test]
fn goto_unfolds_a_folded_file_and_lands_on_the_line_and_leaves_an_open_file_buffer() {
    let mut v = view();
    let mut tx = tx();
    assert!(v.diff.collapsed(3), "the deleted file starts folded");
    assert!(v.goto(3, 0, Some(1), &mut tx));
    assert!(!v.diff.collapsed(3));
    assert_eq!(v.row(v.cursor), Some(Row::Line { f: 3, h: 0, i: 1 }));
    assert!(v.goto(3, 0, None, &mut tx));
    assert_eq!(v.row(v.cursor), Some(Row::Hunk { f: 3, h: 0 }));
    assert!(!v.goto(9, 0, None, &mut tx), "a file the diff has not got");
}

#[test]
fn the_summary_counts_the_hunks_by_where_they_stand_and_lists_each_in_that_order() {
    let v = session_view("summary", fixture::Seed { reading: fixture::Reading::Marked, notes: true, ..Default::default() });
    let summary = v.summary().unwrap();
    let f = summary.figures;
    assert_eq!((f.hunks_viewed, f.hunks_seen, f.hunks_unseen, f.lines_seen, f.lines_total, f.notes), (1, 1, 1, 5, 10, 2));
    assert_eq!((f.files_viewed, f.files_total), (0, 2), "a file is viewed when every one of its hunks is: parse.rs has one of two marked");
    let listed: Vec<(Standing, usize, usize, &str)> = summary.hunks.iter().map(|h| (h.standing, h.f, h.h, h.title.as_str())).collect();
    assert_eq!(
        listed,
        [(Standing::Viewed, 0, 0, fixture::PARSE_FIRST), (Standing::Seen, 0, 1, fixture::PARSE_SECOND), (Standing::NotSeen, 1, 0, fixture::FOLD_FIRST)],
        "viewed (marked), seen but not viewed, not seen: each a place the cursor can go to"
    );
    assert_eq!(f.hunks_viewed + f.hunks_seen + f.hunks_unseen, v.total().hunks_total, "the three add up to the hunks that count");
    let untouched = session_view("summary-none", fixture::Seed::default()).summary().unwrap();
    assert_eq!((untouched.figures.hunks_unseen, untouched.figures.lines_seen, untouched.figures.notes), (3, 0, 0));
}

#[test]
fn the_summary_tiles_say_hunk_for_one_and_hunks_for_any_other_count() {
    for (standing, one, many) in [
        (Standing::Viewed, "Hunk viewed", "Hunks viewed"),
        (Standing::Seen, "Hunk seen, not viewed", "Hunks seen, not viewed"),
        (Standing::NotSeen, "Hunk not seen", "Hunks not seen"),
    ] {
        assert_eq!(summary_hunk_label(standing, 0), many);
        assert_eq!(summary_hunk_label(standing, 1), one);
        assert_eq!(summary_hunk_label(standing, 2), many);
    }
}

#[test]
fn the_footer_offers_the_summary_when_the_last_file_that_counts_becomes_viewed_and_not_for_a_change_already_viewed() {
    let mut v = session_view("offer", fixture::Seed::default());
    v.watch_offer();
    assert!(!v.offer && v.was_read == Some(false));
    for f in 0..2 {
        v.cursor = at(&v, Row::File(f));
        v.mark(true, 1.0, &mut Tx::default()).unwrap();
    }
    assert!(v.all_viewed());
    v.watch_offer();
    assert!(v.offer, "the last one was just viewed");
    // `M` ticked both files, which folded them: the first is opened to reach its first hunk.
    v.cursor = at(&v, Row::File(0));
    v.toggle_file(&mut Tx::default());
    v.cursor = at(&v, Row::Hunk { f: 0, h: 0 });
    v.mark(false, 2.0, &mut Tx::default()).unwrap();
    v.watch_offer();
    assert!(!v.offer, "a hunk unmarked: nothing to offer");
    // A change that is viewed already when its view opens offers nothing: its session has the marks, and the view starts from them.
    let root = home("offer-done").join("explain");
    let _ = std::fs::remove_dir_all(&root);
    let mut first = ChangeView::ready(1, fixture::loaded(&root, fixture::Seed::default()), None);
    for f in 0..2 {
        first.cursor = at(&first, Row::File(f));
        first.mark(true, 1.0, &mut Tx::default()).unwrap();
    }
    first.cover.flush().unwrap();
    let mut done = ChangeView::ready(2, fixture::loaded(&root, fixture::Seed::default()), None);
    assert!(done.all_viewed() && done.was_read == Some(true));
    done.watch_offer();
    assert!(!done.offer);
}

/// What the export of [`fixture::two_notes`] is: the golden file of the tests.
const EXPORT_GOLDEN: &str = include_str!("../../tests/golden/notes-export.md");

#[test]
fn export_notes_writes_notes_md_beside_the_session_and_it_is_the_golden_text() {
    let mut s = scene("export", "change-summary");
    let mut tx = tx();
    let dir = s.changes["sp1"].notes.dir().expect("a session folder").to_path_buf();
    assert!(!dir.join("notes.md").exists());
    s.change_export(&mut tx);
    let written = std::fs::read_to_string(dir.join("notes.md")).unwrap();
    assert_eq!(written, EXPORT_GOLDEN);
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert!(names.iter().all(|n| !n.contains("tmp")), "written atomically, nothing is left beside it: {names:?}");
}

#[test]
fn a_file_buffer_has_syntax_colours_marks_the_added_lines_parks_the_diff_and_never_touches_coverage() {
    let mut v = view();
    let mut tx = tx();
    v.cursor = at(&v, Row::Line { f: 0, h: 0, i: 2 });
    let (rows_before, cursor_before) = (v.rows.clone(), v.cursor);
    let file = fixture::blobs().read_file(fixture::PARSE).unwrap();
    v.open_buffer(fixture::PARSE, file, Some(13), &mut tx);
    assert!(v.rows.iter().all(|r| matches!(r, Row::Code { .. })) && v.rows.len() > 40, "the file's lines are the rows");
    assert_eq!(v.cursor, 12, "on the line asked for");
    assert!(!v.buffer_colours(6).is_empty(), "`pub fn read_header` has syntax colours");
    assert!(v.buffer_changed(10) && v.buffer_changed(13) && !v.buffer_changed(12), "the lines this change added, by their numbers");
    assert_eq!(v.buffer_in_diff(13), Some((0, 0, 8)), "line 13 is the ninth of the first hunk");
    assert_eq!(v.buffer_text(6), "pub fn read_header(text: &str) -> Option<Header> {");
    assert_eq!(v.buffer_position(), format!("{} \u{b7} line 13 of {}", fixture::PARSE, v.rows.len()));
    // Nothing in it is read: lines in view for any time count for nothing.
    v.visible = 0..v.rows.len();
    assert!(!v.watch(true, 0.0, 0.6) && !v.watch(true, 100.0, 0.6) && v.total().lines_seen == 0);
    // Opening another file keeps the diff's rows where the first one found them.
    let other = fixture::blobs().read_file(fixture::README).unwrap();
    v.open_buffer(fixture::README, other, None, &mut tx);
    assert_eq!((v.cursor, v.rows.len()), (0, 5));
    v.leave_buffer();
    assert!(v.buffer.is_none());
    assert_eq!((v.rows, v.cursor), (rows_before, cursor_before), "the diff and the cursor are as they were");
}

// ---- the walkthrough player ---------------------------------------------------------------------------------------------

use super::playback::{self, WalkAct};
use super::steps::Check;
use super::walk::{self, Arrival};

/// The scene with the player in front: three steps, the first two on the first hunk of `parse.rs`.
fn player(name: &str) -> Rundr {
    scene(name, "change-walk")
}

fn playing(s: &Rundr) -> &walk::Walk {
    &s.changes["sp1"].walk
}

/// Polls every sixtieth of a second from `from` until `until`, as the window's frames do.
fn run_polls(s: &mut Rundr, from: f64, until: f64) {
    let mut now = from;
    while now < until {
        now += 1.0 / 60.0;
        s.poll_change_at(now, &mut Tx::default());
    }
}

#[test]
fn a_step_arrived_at_by_hand_counts_its_changed_lines_as_seen_through_the_walkthrough_once_the_dwell_is_over_and_its_box_is_checked() {
    let mut s = player("walk-manual");
    let mut tx = Tx::default();
    let dwell = walk::dwell_secs();
    assert_eq!(s.changes["sp1"].check_of(1), Check::Open);
    s.walk_act("sp1", WalkAct::Next, 10.0, &mut tx);
    assert_eq!((playing(&s).step, playing(&s).arrival), (1, Arrival::Manual));
    s.poll_change_at(10.0, &mut tx);
    s.poll_change_at(10.0 + dwell - 0.001, &mut tx);
    assert_eq!(seen(&s), 0, "just short of the dwell");
    assert_eq!(s.changes["sp1"].check_of(1), Check::Open);
    assert!(s.poll_change_at(10.0 + dwell, &mut tx), "the poll says something changed");
    assert_eq!(seen(&s), 2, "the step's two changed lines (lines 7 and 8 of the hunk)");
    assert_eq!(s.changes["sp1"].check_of(1), Check::Done, "the rail's box is checked as it happens");
    assert_eq!(s.changes["sp1"].check_of(0), Check::Open, "the step before it is not");
    let v = &s.changes["sp1"];
    let hunk = &v.steps()[1].hunk_id;
    let entry = v.cover.file().hunks[hunk].clone();
    assert!(entry.via.walkthrough && !entry.via.review, "seen by the walkthrough, not by scrolling past: {entry:?}");
    assert_eq!(entry.seen, [7, 8]);
    s.poll_change_at(99.0, &mut tx);
    assert_eq!(seen(&s), 2, "once");
}

#[test]
fn the_step_the_mode_opened_on_and_a_step_the_player_moved_on_to_by_itself_never_count_however_long_they_are_shown() {
    let mut s = player("walk-auto");
    let mut tx = Tx::default();
    for t in [0.0, 1.0, 5.0, 60.0] {
        s.poll_change_at(t, &mut tx);
    }
    assert_eq!((seen(&s), playing(&s).arrival), (0, Arrival::Initial), "a minute on the initial step");
    // A fast reader: the first step is over long before its dwell, and the player moves on to the second by itself.
    let steps = s.changes["sp1"].steps().to_vec();
    s.changes.get_mut("sp1").unwrap().walk = walk::Walk::new(&steps, 6000.0);
    s.walk_act("sp1", WalkAct::Toggle, 100.0, &mut tx);
    assert_eq!(playing(&s).arrival, Arrival::Manual, "play on the initial step makes it a manual arrival");
    run_polls(&mut s, 100.0, 101.4);
    assert_eq!((playing(&s).step, playing(&s).arrival), (1, Arrival::Auto), "moved on by itself");
    run_polls(&mut s, 101.4, 130.0);
    assert_eq!(seen(&s), 0, "an auto arrival counts for nothing, and neither did the first step, left before its dwell");
    assert_eq!(s.changes["sp1"].check_of(1), Check::Open);
}

#[test]
fn the_step_dwell_runs_only_while_the_window_is_active_and_the_player_is_in_front() {
    let dwell = walk::dwell_secs();
    let mut s = player("walk-gates");
    let mut tx = Tx::default();
    s.window_active = false;
    s.walk_act("sp1", WalkAct::Next, 10.0, &mut tx);
    run_polls(&mut s, 10.0, 20.0);
    assert_eq!(seen(&s), 0, "the window is not active");
    s.window_active = true;
    s.poll_change_at(20.0, &mut tx);
    s.poll_change_at(20.0 + dwell - 0.01, &mut tx);
    assert_eq!(seen(&s), 0, "the time starts again when the window comes back");
    // Review is in front: the step is not being watched, and coming back is not a new arrival (the time starts again).
    s.change_mode(Mode::Review, &mut tx);
    s.poll_change_at(30.0, &mut tx);
    s.poll_change_at(40.0, &mut tx);
    assert_eq!(seen(&s), 0, "Review shows no step");
    s.change_mode(Mode::Walkthrough, &mut tx);
    assert_eq!((playing(&s).step, playing(&s).arrival), (1, Arrival::Manual), "still the same arrival");
    s.poll_change_at(50.0, &mut tx);
    s.poll_change_at(50.0 + dwell - 0.01, &mut tx);
    assert_eq!(seen(&s), 0);
    s.poll_change_at(50.0 + dwell, &mut tx);
    assert_eq!(seen(&s), 2);
}

#[test]
fn pausing_keeps_the_position_and_leaving_the_mode_pauses_and_the_clock_is_the_polls() {
    let mut s = player("walk-pause");
    let mut tx = Tx::default();
    s.walk_act("sp1", WalkAct::Toggle, 0.0, &mut tx);
    run_polls(&mut s, 0.0, 2.0);
    let t = playing(&s).head.t;
    assert!((t - 2.0).abs() < 0.05, "2 s of playing at 1x: {t}");
    s.walk_act("sp1", WalkAct::Toggle, 2.0, &mut tx);
    assert!(!playing(&s).playing);
    let held = playing(&s).head.t;
    run_polls(&mut s, 2.0, 10.0);
    assert_eq!(playing(&s).head.t, held, "paused: the position is kept");
    s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
    run_polls(&mut s, 10.0, 11.0);
    assert!((playing(&s).head.t - held - 1.0).abs() < 0.05, "the 8 s spent paused did not play");
    s.change_mode(Mode::Review, &mut tx);
    assert!(!playing(&s).playing, "leaving the mode pauses");
    let t = playing(&s).head.t;
    run_polls(&mut s, 11.0, 15.0);
    assert_eq!(playing(&s).head.t, t);
    // Leaving the view pauses too.
    s.change_mode(Mode::Walkthrough, &mut tx);
    s.walk_act("sp1", WalkAct::Toggle, 15.0, &mut tx);
    s.leave_change(&mut tx);
    run_polls(&mut s, 15.0, 16.0);
    assert!(!playing(&s).playing && (playing(&s).head.t - t).abs() < 0.05);
}

#[test]
fn open_in_review_lands_on_the_first_line_of_the_excerpt_washes_it_for_a_moment_and_w_comes_back_to_the_same_step_by_hand() {
    let mut s = player("walk-open");
    let mut tx = Tx::default();
    s.walk_act("sp1", WalkAct::Next, 5.0, &mut tx);
    s.walk_act("sp1", WalkAct::Toggle, 5.0, &mut tx);
    s.walk_act("sp1", WalkAct::Open, 6.0, &mut tx);
    let v = &s.changes["sp1"];
    assert_eq!(v.mode, Mode::Review);
    assert!(!v.walk.playing, "opening it in Review pauses the player");
    assert_eq!(v.row(v.cursor), Some(Row::Line { f: 0, h: 0, i: 7 }), "the first line of step 2's excerpt");
    assert!(v.emphasised(0, 0, 7) && v.emphasised(0, 0, 8) && !v.emphasised(0, 0, 6) && !v.emphasised(0, 0, 9));
    assert_eq!(v.step_at_cursor(), Some(1));
    s.poll_change_at(6.0 + playback::EMPHASIS - 0.01, &mut tx);
    assert!(s.changes["sp1"].emphasis.is_some());
    assert!(s.poll_change_at(6.0 + playback::EMPHASIS, &mut tx));
    assert!(s.changes["sp1"].emphasis.is_none(), "the wash is let go of");
    // The cursor moves on to another step's hunk; w asks for the step that owns the hunk it is on, and arrives at it by hand.
    let other = at(&s.changes["sp1"], Row::Line { f: 1, h: 0, i: 1 });
    s.changes.get_mut("sp1").unwrap().cursor = other;
    s.change_walk("here", &mut tx);
    let v = &s.changes["sp1"];
    assert_eq!((v.mode, v.walk.step, v.walk.arrival), (Mode::Walkthrough, 2, Arrival::Manual));
    // And from the line Open put the cursor on: the step it came from.
    s.walk_act("sp1", WalkAct::Previous, 7.0, &mut tx);
    s.walk_act("sp1", WalkAct::Open, 7.0, &mut tx);
    s.change_walk("here", &mut tx);
    assert_eq!(s.changes["sp1"].walk.step, 1, "open and back lands on the same step");
}

#[test]
fn review_8_a_step_whose_line_range_is_far_outside_its_hunk_marks_expands_and_scrolls_within_the_hunk() {
    let mut v = ChangeView::ready(1, fixture::loaded(&home("range").join("explain"), fixture::Seed { walkthrough: true, ..Default::default() }), None);
    let mut w = fixture::walkthrough();
    let hunk_id = w.steps[0].hunk_id.clone();
    let lines = v.index.as_ref().unwrap().files.iter().flat_map(|f| f.hunks.iter()).find(|h| h.id == hunk_id).unwrap().lines.len();
    // What a hand-edited or imported file can say; the store's read drops such a step, but whatever has one in hand must not trust it.
    (w.steps[0].line_start, w.steps[0].line_end) = (0, u32::MAX);
    v.install_walkthrough(Some(w));
    let mut tx = tx();
    // 16 GiB of line numbers if it were collected as written; the changed lines of the hunk and no more.
    assert!(v.mark_step(0, 1.0));
    let seen = v.cover.file().hunks[&hunk_id].seen.clone();
    assert!(!seen.is_empty() && seen.iter().all(|i| (*i as usize) < lines), "{seen:?} in a hunk of {lines} lines");
    // The code panel's height is the hunk's lines, and `u32::MAX - 0 + 1` does not happen.
    give_the_code_a_viewport(&v, 100.0);
    v.scroll_code(true, false, &mut tx);
    assert!(v.walk.code_y.is_finite() && v.walk.code_y <= lines as f32 * view::LINE_H, "{}", v.walk.code_y);
    // Opening it in Review picks out the lines the hunk has.
    v.walk.step = 0;
    v.open_in_review(2.0, &mut tx).unwrap();
    let e = v.emphasis.expect("the wash");
    assert_eq!((e.from, e.to as usize), (0, lines - 1));
}

#[test]
fn review_8_the_span_of_an_excerpt_is_held_to_its_hunk() {
    let span = |a, b, lines| {
        let mut s = fixture::walkthrough().steps.remove(0);
        (s.line_start, s.line_end) = (a, b);
        steps::span(&s.excerpt_at(0).expect("the step's excerpt"), lines)
    };
    assert_eq!(span(2, 5, 12), Some((2, 5)));
    assert_eq!(span(2, u32::MAX, 12), Some((2, 11)));
    assert_eq!(span(12, 13, 12), None, "wholly outside");
    assert_eq!(span(5, 2, 12), None, "backwards");
    assert_eq!(span(0, 0, 0), None, "a hunk with no lines");
}

#[test]
fn review_7_a_type_change_is_two_files_to_the_kit_and_one_file_outside_the_totals_to_the_index() {
    let patch = concat!(
        "diff --git a/link b/link\n",
        "deleted file mode 100644\n",
        "index 1111111..0000000\n",
        "--- a/link\n",
        "+++ /dev/null\n",
        "@@ -1,2 +0,0 @@\n",
        "-first\n",
        "-second\n",
        "diff --git a/link b/link\n",
        "new file mode 120000\n",
        "index 0000000..2222222\n",
        "--- /dev/null\n",
        "+++ b/link\n",
        "@@ -0,0 +1 @@\n",
        "+target\n",
        "\\ No newline at end of file\n",
        "diff --git a/tail.txt b/tail.txt\n",
        "index 1111111..2222222 100644\n",
        "--- a/tail.txt\n",
        "+++ b/tail.txt\n",
        "@@ -1,2 +1,2 @@\n",
        " same\n",
        "-end\n",
        "+END\n",
    );
    let raw_z = raw(&[("T", &["link"]), ("M", &["tail.txt"])]);
    let index = rundr_explain::diff::parse(patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let kit = rune_kit::diff::parse(patch);
    // The parsers differ here, and the index says so: the kit has the file as two (a deletion and a creation), the index as one with its flag.
    assert_eq!((kit.len(), index.files.len()), (3, 2));
    assert_eq!((kit[0].path(), kit[1].path(), kit[2].path()), ("link", "link", "tail.txt"));
    assert!(index.files[0].typechange && !index.files[1].typechange);
    // Everything else about the files that both can show is still the same.
    assert_eq!(index.files[1].hunks[0].header, kit[2].hunks[0].header());
    let v = ChangeView::ready(1, Loaded { change: fixture::change(), patch: patch.into(), index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    let total = v.total();
    assert_eq!((total.lines_total, total.hunks_total), (2, 1), "only tail.txt counts: the link's three lines can never be seen, so they are not asked for");
    assert!((0..3).all(|f| f == 2 || v.file_figures(f).is_none()), "the link's two halves show no figure");
    // Its lines are never marked as seen, whatever the dwell does.
    assert!(v.rows.iter().filter_map(|r| match *r { Row::Line { f, h, i } if f < 2 => Some((f, h, i)), _ => None }).all(|(f, h, i)| !v.line_seen(f as usize, h as usize, i as usize)));
}

#[test]
fn the_players_keys_are_bound_in_the_player_only_and_tab_is_nobody_s() {
    let mut s = player("walk-keys");
    let mut tx = Tx::default();
    assert!(press(&mut s, "l", &mut tx));
    assert_eq!(playing(&s).step, 1);
    assert!(press(&mut s, "h", &mut tx) && playing(&s).step == 0);
    assert!(press(&mut s, "l", &mut tx) && playing(&s).step == 1);
    assert!(press(&mut s, "n", &mut tx));
    assert_eq!(playing(&s).step, 1, "n is the next match, and the player has no search: it is not the next step");
    assert!(press(&mut s, ">", &mut tx) && playing(&s).speed == 1);
    assert!(press(&mut s, "<", &mut tx) && playing(&s).speed == 0);
    assert!(press(&mut s, "p", &mut tx) && playing(&s).playing, "p plays");
    assert!(press(&mut s, "p", &mut tx) && !playing(&s).playing, "and pauses");
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "x", &mut tx), "space is the leader: it takes the key after it");
    assert!(!playing(&s).playing, "and is never play or pause");
    let tab = rune::KeyEvent { key: rune::Key::Tab, mods: rune::Mods::default() };
    assert!(!s.change_key(&tab, &mut tx), "Tab is never taken");
    // In Review the same keys are not the player's: they are not taken (and w, which is how Review gets back, is).
    s.change_mode(Mode::Review, &mut tx);
    for key in ["l", "h", "p", "r", "o", "<", ">"] {
        assert!(!press(&mut s, key, &mut tx), "{key} is not bound in Review");
    }
    assert_eq!(playing(&s).step, 1);
}

#[test]
fn a_press_in_the_rail_arrives_at_the_step_by_hand_without_leaving_the_player_and_j_and_k_scroll_the_code() {
    let mut s = player("walk-rail");
    let mut tx = Tx::default();
    s.change_step(2, &mut tx);
    let v = &s.changes["sp1"];
    assert_eq!((v.mode, v.walk.step, v.walk.arrival), (Mode::Walkthrough, 2, Arrival::Manual));
    assert_eq!(v.cursor, 0, "the diff's cursor did not move");
    // The code panel's scroll: a line a press, held to the content (three lines of 20 points in a panel with room for two).
    let v = s.changes.get_mut("sp1").unwrap();
    give_the_code_a_viewport(v, 40.0);
    v.scroll_code(true, false, &mut tx);
    assert_eq!(v.walk.code_y, 20.0);
    v.scroll_code(true, false, &mut tx);
    assert_eq!(v.walk.code_y, 20.0, "held at the end of the excerpt");
    v.scroll_code(false, true, &mut tx);
    assert_eq!(v.walk.code_y, 0.0, "half a panel up is a line here, held at the top");
    v.scroll_code(true, false, &mut tx);
    v.walk.goto(0, Arrival::Manual, 0.0);
    assert_eq!(v.walk.code_y, 0.0, "every step starts at the top of its excerpt");
}

#[test]
fn the_narration_is_respanned_when_the_lit_word_changes_and_not_every_frame_and_the_diagram_is_placed_once_per_size() {
    let kit = rune_theme_opencode::kit(true);
    let mut s = player("walk-spans");
    let mut tx = Tx::default();
    s.walk_act("sp1", WalkAct::Toggle, 0.0, &mut tx);
    let build = |s: &Rundr| {
        let v = &s.changes["sp1"];
        super::player::narration(v, &v.steps()[v.walk.step], kit, 100.0, 2);
        v.spans.borrow().as_ref().map(|c| c.built).unwrap()
    };
    assert_eq!(build(&s), 1);
    run_polls(&mut s, 0.0, 0.2);
    assert_eq!(playing(&s).word(), 0, "still the first word");
    assert_eq!(build(&s), 1, "frames inside one word build nothing again");
    run_polls(&mut s, 0.2, 1.0);
    assert!(playing(&s).word() >= 1);
    assert_eq!(build(&s), 2, "a new word, a new set");
    assert_eq!(build(&s), 2);
    let v = &s.changes["sp1"];
    let a = v.placed([990.0, 400.0]).unwrap();
    assert!(std::rc::Rc::ptr_eq(&a, &v.placed([990.0, 400.0]).unwrap()), "placed once for a stage size");
    assert!(!std::rc::Rc::ptr_eq(&a, &v.placed([700.0, 400.0]).unwrap()), "and again when the stage changes size");
    assert!(v.placed([0.0, 0.0]).is_none(), "no stage laid out yet");
}

#[test]
fn the_caption_scrolls_to_the_word_being_spoken_by_whole_lines_and_the_diagram_is_needed_once_per_width_and_column() {
    let kit = rune_theme_opencode::kit(true);
    let mut v = view();
    let mut w = fixture::walkthrough();
    // Seven lines at 640 wide.
    w.steps[0].narration = "The parser used to drop what follows the second @@ on a hunk header, so a reviewer saw raw line numbers where the code around the hunk had a name. \
        Git prints that name there already; read_header now keeps it in the header it returns, and every caller that wants a title can ask the header for it. \
        Nothing is parsed twice, and a hunk with no name falls back to its path and line, as before, so no title is ever empty. \
        The next step shows where the section is carried, and the last shows who reads it."
        .to_owned();
    v.install_walkthrough(Some(w));
    v.main_w = 724.0;
    let step = v.steps()[0].clone();
    let words = v.walk.schedule().unwrap().words.clone();
    let mut tops = Vec::new();
    for word in &words {
        v.walk.head.t = word.start + 0.01;
        let top = super::player::narration_top(&v, &step, kit, 4);
        assert_eq!(top % 26.0, 0.0, "a whole number of lines: {top}");
        tops.push(top);
    }
    assert_eq!(tops[0], 0.0, "the text starts at its top");
    assert!(tops.windows(2).all(|p| p[0] <= p[1]), "and only goes forward while the words do");
    let total = {
        let (_, h) = rune::text::measure(&step.narration, &[], rune::TextStyle { size: 17.0, line_height: 26.0, ..kit.ty.body }, Some(640.0));
        (h / 26.0).round()
    };
    assert!(total >= 6.0, "a long narration: {total} lines");
    assert_eq!(*tops.last().unwrap(), (total - 4.0) * 26.0, "the last words are on the last four lines");
    // The diagram's need is worked out once for a width and a column and again when either changes.
    let a = v.need(724.0, 675.0);
    assert!(a.full > 0.0);
    assert_eq!(a, v.need(724.0, 675.0));
    assert_ne!(v.need(300.0, 675.0), a, "a narrower stage has another arrangement or scale");
    assert_eq!(v.need(0.0, 675.0), super::diagram::Need::default(), "no stage laid out yet");
}

#[test]
fn reviews_strip_names_the_step_the_player_is_on_when_two_steps_hold_the_cursors_line() {
    let mut v = view();
    let mut w = fixture::walkthrough();
    w.steps[1].line_start = 3;
    v.install_walkthrough(Some(w));
    v.cursor = at(&v, Row::Line { f: 0, h: 0, i: 4 });
    assert_eq!(v.step_at_cursor(), Some(0), "both hold line 4: the first owns it");
    v.walk.step = 1;
    assert_eq!(v.step_at_cursor(), Some(1), "the player is on the second: it is the step the cursor is in");
}

#[test]
fn a_summary_and_a_change_with_no_walkthrough_have_no_steps_and_no_player() {
    let s = scene("walk-summary", "change-walk-summary");
    let v = &s.changes["sp1"];
    assert!(v.steps().is_empty() && !v.walk_ready());
    assert!(v.walkthrough.as_ref().is_some_and(|w| w.kind == rundr_explain::model::WalkthroughKind::Summary));
    let none = scene("walk-none", "change-review");
    assert!(none.changes["sp1"].walkthrough.is_none() && !none.changes["sp1"].walk_ready());
}

// ---- the file tree -------------------------------------------------------------------------------------------------------

#[test]
fn the_tree_command_hides_and_shows_the_tree_and_the_choice_and_the_dragged_width_are_kept_in_ui_json() {
    use super::tree::Pref;
    let mut s = scene("tree-ui", "change-review");
    let mut tx = tx();
    let pref = |s: &Rundr| s.ui.change["sp1"].tree;
    assert_eq!(pref(&s), Pref::Auto, "nobody said anything yet");
    assert!(!serde_json::to_string(&s.ui).unwrap().contains("\"tree\""), "and nothing is saved for it");
    assert_eq!(s.run_as("change.tree", serde_json::Value::Null, false, &mut tx)["ok"], true);
    assert_eq!(pref(&s), Pref::Hidden, "shown by default, so the command hides it");
    assert!(serde_json::to_string(&s.ui).unwrap().contains("\"tree\":\"hidden\""));
    s.run_as("change.tree", serde_json::json!({ "to": "toggle" }), false, &mut tx);
    assert_eq!(pref(&s), Pref::Shown);
    // Another word is refused, and nothing changes.
    assert!(s.run_as("change.tree", serde_json::json!({ "to": "sideways" }), false, &mut tx)["error"].is_string());
    assert_eq!(pref(&s), Pref::Shown);
    // The width follows the pointer to the left, held between 200 and 420, and is saved with the rest of ui.json.
    s.change_tree_drag(super::tree::DEFAULT_W, -60.0);
    assert_eq!(s.ui.tree_width, super::tree::DEFAULT_W + 60.0);
    s.change_tree_drag(super::tree::DEFAULT_W, -9000.0);
    assert_eq!(s.ui.tree_width, 420.0);
    s.change_tree_drag(super::tree::DEFAULT_W, 9000.0);
    assert_eq!(s.ui.tree_width, 200.0);
    let saved: crate::state::Ui = serde_json::from_str(&serde_json::to_string(&s.ui).unwrap()).unwrap();
    assert_eq!((saved.tree_width, saved.change["sp1"].tree), (200.0, Pref::Shown));
    // A ui.json from before the tree has the default width.
    let old: crate::state::Ui = serde_json::from_str(r#"{ "sidebar_width": 300.0, "change": { "sp1": { "open": true } } }"#).unwrap();
    assert_eq!((old.tree_width, old.change["sp1"].tree), (super::tree::DEFAULT_W, Pref::Auto));
}

/// What the last build of the player would have left behind: a code panel whose viewport is `view` points.
fn give_the_code_a_viewport(v: &ChangeView, view: f32) {
    v.sized.set(Some(super::sizing::Sizes { column: 600.0, lead: 0.0, stage: 120.0, band: 103.0, band_lines: 3, code: view + super::sizing::HEAD_H, trail: 0.0, code_min: 96.0, code_max: 400.0, manual: false }));
}

#[test]
fn equals_minus_and_backslash_resize_the_code_by_three_rows_from_what_is_shown_hold_the_limits_and_give_it_back_to_auto() {
    use super::diagram::Need;
    use super::sizing::{Ask, sizes};
    let mut s = player("walk-code-keys");
    let ask = |share| Ask { column: 675.0, caption_lines: 3, need: Need { full: 140.0 }, rows: 60, share };
    let show = |s: &Rundr| s.changes["sp1"].sized.set(Some(sizes(ask(s.ui.walk_code))));
    let code = |s: &Rundr| s.changes["sp1"].sized.get().unwrap().code;
    let mut tx = tx();
    show(&s);
    assert_eq!((code(&s), s.ui.walk_code), (351.0, None), "auto: the code has the rest of the column (the strip is 36 and its rule)");
    assert!(press(&mut s, "=", &mut tx));
    show(&s);
    assert_eq!(code(&s), 411.0, "three rows of 20 more than what is shown, which was auto: a share from here on");
    press(&mut s, "=", &mut tx);
    show(&s);
    assert_eq!(code(&s), 423.0, "held where the stage keeps 120 and the caption a line");
    press(&mut s, "=", &mut tx);
    show(&s);
    assert_eq!(code(&s), 423.0);
    press(&mut s, "-", &mut tx);
    show(&s);
    assert_eq!(code(&s), 363.0, "three rows less than what is shown");
    for _ in 0..9 {
        press(&mut s, "-", &mut tx);
        show(&s);
    }
    assert_eq!(code(&s), 96.0, "and no less than 96");
    assert!(press(&mut s, "\\", &mut tx));
    show(&s);
    assert_eq!((code(&s), s.ui.walk_code), (351.0, None), "back to auto");
    // They are the player's keys: in Review nothing moves.
    s.change_mode(Mode::Review, &mut tx);
    press(&mut s, "=", &mut tx);
    press(&mut s, "-", &mut tx);
    assert_eq!(s.ui.walk_code, None);
}

#[test]
fn the_resize_keys_collide_with_no_other_binding_in_any_section_and_are_listed_in_the_keys_help_and_in_the_macos_file_too() {
    use crate::keys::{Keymap, Section, chord_of};
    let keymap = Keymap::defaults();
    let macos: serde_json::Value = serde_json::from_str(include_str!("../../assets/keys.macos.json")).unwrap();
    for (key, to) in [("=", "code-grow"), ("-", "code-shrink"), ("\\", "code-auto")] {
        let chord = chord_of(key).unwrap();
        let found: Vec<_> = keymap.bindings.iter().filter(|b| b.chord == chord).collect();
        assert_eq!(found.len(), 1, "{key} is bound once, in every section: {found:?}");
        assert_eq!((found[0].section, found[0].text.as_str()), (Section::Change, format!("change.walk:{to}").as_str()));
        assert_eq!(macos["change"][key], format!("change.walk:{to}"), "{key} in keys.macos.json");
        assert!(macos["global"].as_object().is_none_or(|g| !g.contains_key(key)) && macos["terminal"].as_object().is_none_or(|g| !g.contains_key(key)), "{key} is not bound elsewhere in keys.macos.json");
        assert!(keymap.listing().iter().any(|(s, _, what)| *s == Section::Change && *what == format!("change.walk:{to}")), "change.walk {to} is in the keys help");
    }
    // The modified keys that look alike (the app's zoom) are other chords.
    assert!(keymap.bindings.iter().any(|b| b.chord == chord_of("ctrl--").unwrap() || b.chord == chord_of("cmd--").unwrap()));
}

#[test]
fn a_dragged_share_is_written_to_ui_json_and_read_back_by_the_next_start_and_auto_is_written_as_nothing() {
    let mut s = scene("walk-code-restart", "change-walk");
    s.ui.walk_code = Some(0.42);
    s.walk_code_drag_done();
    let next: crate::state::Ui = crate::settings::load_json("ui.json").expect("the file the start reads");
    assert_eq!(next.walk_code, Some(0.42), "the share survives a restart");
    s.walk_code_press(2);
    let next: crate::state::Ui = crate::settings::load_json("ui.json").expect("the file the start reads");
    assert_eq!(next.walk_code, None, "and auto is what a double press leaves");
    assert!(!std::fs::read_to_string(crate::settings::file("ui.json")).unwrap().contains("walk_code"));
}

#[test]
fn the_players_code_share_is_auto_until_the_boundary_is_dragged_then_follows_the_pointer_holds_its_limits_and_is_kept_in_ui_json() {
    use super::diagram::Need;
    use super::sizing::{Ask, sizes};
    let mut s = scene("walk-code-ui", "change-walk");
    assert_eq!(s.ui.walk_code, None, "auto by default");
    let ask = |share| Ask { column: 800.0, caption_lines: 3, need: Need { full: 180.0 }, rows: 60, share };
    let auto = sizes(ask(None));
    let from = auto.code;
    // A press that did not move a point is not a drag: auto stays auto.
    s.walk_code_drag(from, 0.4, auto);
    assert_eq!(s.ui.walk_code, None);
    // The panel was `from` tall when pressed; the pointer 80 up makes it 80 taller, measured from the press whatever came between.
    s.walk_code_drag(from, -80.0, auto);
    assert_eq!(s.ui.walk_code, Some((from + 80.0) / 800.0));
    let manual = sizes(ask(s.ui.walk_code));
    assert!(manual.manual && manual.code == from + 80.0);
    // Far past the limits stores the limits, and the pointer coming back is on the boundary at once: the share is again a function of the pointer.
    s.walk_code_drag(from, -9000.0, manual);
    assert_eq!(s.ui.walk_code.map(|x| (x * 800.0).round()), Some(auto.code_max));
    s.walk_code_drag(from, 9000.0, manual);
    assert_eq!(s.ui.walk_code.map(|x| (x * 800.0).round()), Some(auto.code_min));
    s.walk_code_drag(from, -80.0, manual);
    assert_eq!(s.ui.walk_code, Some((from + 80.0) / 800.0), "back where it was, not where the limit left it");
    // Kept in ui.json with the rest, and read back; a double press gives it back to auto.
    let saved: crate::state::Ui = serde_json::from_str(&serde_json::to_string(&s.ui).unwrap()).unwrap();
    assert_eq!(saved.walk_code, s.ui.walk_code);
    assert!(!s.walk_code_press(2), "a double press is not the start of a drag");
    assert_eq!(s.ui.walk_code, None);
    assert!(!serde_json::to_string(&s.ui).unwrap().contains("walk_code"), "auto is not written");
    assert!(s.walk_code_press(1));
    // What older files say: nothing, null, a share, and the old default (a person who never dragged), which is auto.
    let read = |json: &str| serde_json::from_str::<crate::state::Ui>(json).unwrap().walk_code;
    assert_eq!(read(r#"{ "sidebar_width": 300.0 }"#), None, "a ui.json from before it");
    assert_eq!(read(r#"{ "walk_code": null }"#), None);
    assert_eq!(read(r#"{ "walk_code": 0.5 }"#), Some(0.5), "an old share keeps working");
    assert_eq!(read(r#"{ "walk_code": 0.35 }"#), None, "the default of the first versions is not a choice");
}

#[test]
fn the_tree_command_refuses_when_no_view_is_shown_and_a_narrow_view_says_there_is_no_room() {
    let mut s = scene("tree-room", "change-review");
    let mut tx = tx();
    // A view only 600 wide has no room for a tree beside a diff of 480, hand-opened or not.
    s.changes.get_mut("sp1").unwrap().tree.card_w = 600.0;
    s.run_as("change.tree", serde_json::Value::Null, false, &mut tx);
    assert_eq!(s.ui.change["sp1"].tree, super::tree::Pref::Shown, "the command opened it by hand");
    assert!(s.change_tree_width(&s.changes["sp1"], "sp1").is_none(), "and there is no room");
    s.pump_toasts(&mut tx);
    assert!(s.toasts.stack().entries().iter().any(|e| e.options.title == "File tree"), "which it says");
    s.close_change(&mut tx);
    assert!(s.run_as("change.tree", serde_json::Value::Null, false, &mut tx)["error"].is_string(), "no view in front: it says so");
}

#[test]
fn going_to_a_file_from_the_tree_unfolds_it_and_puts_the_cursor_on_its_header_and_leaves_an_open_file() {
    let mut v = view();
    let mut tx = tx();
    let lock = v.diff.file_index(fixture::LOCK).unwrap();
    assert!(v.diff.collapsed(lock), "the lock file starts folded");
    assert!(v.goto_file(lock, &mut tx));
    assert!(!v.diff.collapsed(lock));
    assert_eq!(v.rows[v.cursor], Row::File(lock as u32));
    assert_eq!(v.followed_path().as_deref(), Some(fixture::LOCK), "the tree follows what the cursor is on");
    assert!(!v.goto_file(99, &mut tx), "a file that is not in the diff is not gone to");
    // With a whole file open, the tree follows it; going to a changed file leaves it.
    v.open_buffer(fixture::MOD, super::blobs::FileText { text: "mod a;\n".into(), truncated: false }, None, &mut tx);
    assert_eq!(v.followed_path().as_deref(), Some(fixture::MOD));
    let first = v.diff.file_index(fixture::PARSE).unwrap();
    assert!(v.goto_file(first, &mut tx));
    assert!(v.buffer.is_none());
    assert_eq!(v.rows[v.cursor], Row::File(first as u32));
}

#[test]
fn the_tree_is_built_again_when_the_files_at_the_head_arrive_in_the_all_scope_only() {
    use super::tree::Scope;
    let mut v = view();
    let changed = v.tree.model.len();
    v.set_files(&[fixture::README.to_owned(), fixture::MOD.to_owned(), fixture::PARSE.to_owned()]);
    assert_eq!(v.tree.model.len(), changed, "the change's own tree does not take the others");
    v.tree.scope = Scope::All;
    v.set_files(&[fixture::README.to_owned(), fixture::MOD.to_owned(), fixture::PARSE.to_owned()]);
    assert!(v.tree.model.contains(fixture::README) && v.tree.model.contains(fixture::MOD));
    assert_eq!(v.files.paths.len(), 3, "the file jump and the tree read one list");
    // The filter is kept over the new tree.
    v.tree.query = "readme".into();
    v.tree_rebuild();
    assert_eq!((0..v.tree.model.visible_len()).filter_map(|r| v.tree.model.visible_id(r)).collect::<Vec<_>>(), [fixture::README]);
    assert_eq!(v.tree_matches(), 1);
}

// ---- the narration's voice ---------------------------------------------------------------------------------------------------

mod voice {
    use super::*;
    use crate::speech::{Engine, Event};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What the engine was asked, in order (serial and text for a new utterance).
    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        Speak(u64, String, f32),
        Pause,
        Resume,
        Stop,
    }

    struct Recorder(Rc<RefCell<Vec<Call>>>);

    impl Engine for Recorder {
        fn speak(&mut self, serial: u64, text: &str, rate: f32, _voice: &str, _language: &str) {
            self.0.borrow_mut().push(Call::Speak(serial, text.to_owned(), rate));
        }
        fn pause(&mut self) {
            self.0.borrow_mut().push(Call::Pause);
        }
        fn resume(&mut self) {
            self.0.borrow_mut().push(Call::Resume);
        }
        fn stop(&mut self) {
            self.0.borrow_mut().push(Call::Stop);
        }
    }

    fn talking(name: &str) -> (Rundr, Rc<RefCell<Vec<Call>>>) {
        let mut s = player(name);
        let calls = Rc::new(RefCell::new(Vec::new()));
        s.speech.install(Box::new(Recorder(calls.clone())));
        (s, calls)
    }

    /// Polls every sixtieth of a second, the voice synced after each, as the window's frames do.
    fn frames(s: &mut Rundr, from: f64, until: f64) -> f64 {
        let mut now = from;
        while now < until {
            now += 1.0 / 60.0;
            let mut tx = Tx::default();
            s.poll_change_at(now, &mut tx);
            s.speech_sync(&mut tx);
        }
        now
    }

    fn word(s: &Rundr) -> isize {
        playing(s).word()
    }

    fn last_serial(calls: &Rc<RefCell<Vec<Call>>>) -> u64 {
        calls.borrow().iter().rev().find_map(|c| if let Call::Speak(n, ..) = c { Some(*n) } else { None }).expect("something was spoken")
    }

    fn spoken(calls: &Rc<RefCell<Vec<Call>>>) -> usize {
        calls.borrow().iter().filter(|c| matches!(c, Call::Speak(..))).count()
    }

    #[test]
    fn playing_speaks_the_step_and_the_lit_word_is_the_voices_never_the_clocks_and_pausing_resuming_and_moving_on_follow_the_transport() {
        let (mut s, calls) = talking("voice-play");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        let narration = s.changes["sp1"].steps()[0].narration.clone();
        assert_eq!(calls.borrow().as_slice(), [Call::Speak(1, narration.clone(), crate::speech::rate_for(1.0, 0.5))], "the whole narration, at the default rate");
        assert!(playing(&s).voiced);
        // The clock runs for two seconds and the voice has said nothing: the first word is as far as it gets.
        let now = frames(&mut s, 10.0, 12.0);
        assert!(word(&s) <= 0, "the clock does not run ahead of a voice that is silent: word {}", word(&s));
        // The voice reaches the third word (it is UTF-16 units into the text).
        let third = s.changes["sp1"].walk.schedule().unwrap().words[2].range.start;
        let unit = narration[..third].encode_utf16().count();
        s.speech_event(1, Event::Started, &mut tx);
        s.speech_event(1, Event::Word { start: unit, len: 3 }, &mut tx);
        assert_eq!(word(&s), 2);
        let now = frames(&mut s, now, now + 1.5);
        assert_eq!(word(&s), 2, "a second and a half on, the clock still does not leave the word the voice is on");
        // Another voice's report, and an old one, change nothing.
        s.speech_event(99, Event::Word { start: 0, len: 1 }, &mut tx);
        assert_eq!(word(&s), 2);
        // Pause and play: the same utterance.
        s.walk_act("sp1", WalkAct::Toggle, now, &mut tx);
        assert_eq!(calls.borrow().last(), Some(&Call::Pause));
        s.walk_act("sp1", WalkAct::Toggle, now, &mut tx);
        assert_eq!(calls.borrow().last(), Some(&Call::Resume));
        assert_eq!(spoken(&calls), 1);
        // The voice finishes: the step rests, then the player moves on and speaks the next step from its start.
        s.speech_event(1, Event::Finished, &mut tx);
        assert!(playing(&s).head.t >= playing(&s).schedule().unwrap().total);
        frames(&mut s, now, now + 1.0);
        assert_eq!(playing(&s).step, 1);
        assert_eq!(spoken(&calls), 2);
        let second = s.changes["sp1"].steps()[1].narration.clone();
        assert!(matches!(calls.borrow().last(), Some(Call::Speak(2, text, _)) if *text == second));
    }

    #[test]
    fn next_replay_speed_mute_and_a_press_in_the_rail_stop_what_was_said_and_speak_the_new_state() {
        let (mut s, calls) = talking("voice-transport");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        s.speech_event(1, Event::Started, &mut tx);
        s.walk_act("sp1", WalkAct::Next, 11.0, &mut tx);
        assert_eq!((playing(&s).step, spoken(&calls)), (1, 2), "next: the new step from its start");
        s.walk_act("sp1", WalkAct::Replay, 12.0, &mut tx);
        assert_eq!(spoken(&calls), 3, "replay: the same step again");
        // Speed: the rest of the step goes on at the new rate, from the word the position is in.
        s.speech_event(3, Event::Started, &mut tx);
        let narration = s.changes["sp1"].steps()[1].narration.clone();
        let fourth = s.changes["sp1"].walk.schedule().unwrap().words[3].range.start;
        s.speech_event(3, Event::Word { start: narration[..fourth].encode_utf16().count(), len: 2 }, &mut tx);
        s.walk_act("sp1", WalkAct::Faster, 13.0, &mut tx);
        let Some(Call::Speak(4, text, rate)) = calls.borrow().last().cloned() else { panic!("{:?}", calls.borrow()) };
        assert_eq!(text, narration[fourth..], "from the word it was on");
        assert_eq!(rate, crate::speech::rate_for(1.25, 0.5));
        // A press in the rail starts that step over.
        s.walk_goto(0, &mut tx);
        assert_eq!(spoken(&calls), 5);
        // Paused, a step change stops the voice and nothing is spoken until play.
        s.speech_event(5, Event::Started, &mut tx);
        s.walk_act("sp1", WalkAct::Toggle, 14.0, &mut tx);
        s.walk_act("sp1", WalkAct::Next, 14.0, &mut tx);
        assert_eq!((calls.borrow().last(), spoken(&calls)), (Some(&Call::Stop), 5));
        assert!(!playing(&s).voiced);
        s.walk_act("sp1", WalkAct::Toggle, 15.0, &mut tx);
        assert_eq!(spoken(&calls), 6);
    }

    #[test]
    fn muting_stops_the_voice_and_hands_the_clock_back_and_unmuting_speaks_on_and_it_is_saved() {
        let (mut s, calls) = talking("voice-mute");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        s.speech_event(1, Event::Started, &mut tx);
        let now = frames(&mut s, 10.0, 12.0);
        let narration = s.changes["sp1"].steps()[0].narration.clone();
        let third = s.changes["sp1"].walk.schedule().unwrap().words[2].range.start;
        s.speech_event(1, Event::Word { start: narration[..third].encode_utf16().count(), len: 3 }, &mut tx);
        s.walk_act("sp1", WalkAct::Mute, now, &mut tx);
        assert!(!s.settings.speak_narration);
        assert_eq!(calls.borrow().last(), Some(&Call::Stop));
        assert!(!playing(&s).voiced);
        let saved = crate::settings::Settings::load(&crate::settings::file("settings.json")).unwrap();
        assert!(!saved.speak_narration, "written to settings.json");
        // The clock runs the step in silence again, past the word the voice had reached.
        frames(&mut s, now, now + 6.0);
        assert!(word(&s) > 2, "word {}", word(&s));
        assert_eq!(spoken(&calls), 1, "nothing more is spoken");
        // `space u` in the player is the same key as the mute button.
        assert!(press(&mut s, " ", &mut tx) && press(&mut s, "u", &mut tx));
        assert!(s.settings.speak_narration);
    }

    #[test]
    fn a_voice_that_starts_but_reports_no_words_is_given_the_step_back_after_two_seconds_and_a_word_gives_it_two_more() {
        let (mut s, calls) = talking("voice-silent");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        // Not started yet: the voice owns the clock for as long as the start limit lets it, whatever the time.
        let now = frames(&mut s, 10.0, 13.0);
        assert!(word(&s) <= 0 && playing(&s).voiced);
        s.speech_event(1, Event::Started, &mut tx);
        let now = frames(&mut s, now, now + 1.5);
        assert!(word(&s) <= 0 && !playing(&s).voice_released, "a started voice has two seconds: word {}", word(&s));
        // A word starts the two seconds again.
        s.speech_event(1, Event::Word { start: 0, len: 3 }, &mut tx);
        let now = frames(&mut s, now, now + 1.5);
        assert!(word(&s) <= 0 && !playing(&s).voice_released);
        // Then nothing for two seconds: released, and the schedule lights the words from here on.
        let now = frames(&mut s, now, now + 1.0);
        assert!(playing(&s).voice_released);
        let now = frames(&mut s, now, now + 3.0);
        assert!(word(&s) >= 2, "the clock runs on: word {}", word(&s));
        assert_eq!(spoken(&calls), 1, "the utterance is not restarted");
        // A pause is not silence: time with the player paused does not count.
        s.walk_act("sp1", WalkAct::Replay, now, &mut tx);
        assert_eq!(spoken(&calls), 2);
        assert!(!playing(&s).voice_released, "a new utterance starts afresh");
        s.speech_event(2, Event::Started, &mut tx);
        let now = frames(&mut s, now, now + 1.5);
        s.walk_act("sp1", WalkAct::Toggle, now, &mut tx);
        let now = now + 30.0;
        s.walk_act("sp1", WalkAct::Toggle, now, &mut tx);
        frames(&mut s, now, now + 0.4);
        assert!(!playing(&s).voice_released && word(&s) <= 0);
    }

    #[test]
    fn a_new_speed_or_an_unmute_while_a_step_rests_after_its_last_word_does_not_say_that_word_again() {
        let (mut s, calls) = talking("voice-rest");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        s.speech_event(1, Event::Started, &mut tx);
        s.speech_event(1, Event::Finished, &mut tx);
        assert!(playing(&s).at_end());
        s.walk_act("sp1", WalkAct::Faster, 10.1, &mut tx);
        assert_eq!((spoken(&calls), playing(&s).step), (1, 0), "a new speed during the rest: nothing is said");
        s.walk_act("sp1", WalkAct::Mute, 10.2, &mut tx);
        s.walk_act("sp1", WalkAct::Mute, 10.3, &mut tx);
        assert_eq!(spoken(&calls), 1, "mute and unmute during the rest");
        // The step moves on after its rest and the next one is spoken from its start, at the new speed.
        frames(&mut s, 10.3, 11.5);
        assert_eq!(playing(&s).step, 1);
        let rate = crate::speech::rate_for(1.25, 0.5);
        assert!(matches!(calls.borrow().last(), Some(Call::Speak(2, _, r)) if *r == rate), "{:?}", calls.borrow().last());
    }

    #[test]
    fn leaving_the_player_stops_the_voice_and_a_voice_the_system_cut_off_leaves_the_clock_to_the_step() {
        let (mut s, calls) = talking("voice-leave");
        let mut tx = Tx::default();
        s.walk_act("sp1", WalkAct::Toggle, 10.0, &mut tx);
        s.speech_event(1, Event::Started, &mut tx);
        s.change_mode(Mode::Review, &mut tx);
        s.speech_sync(&mut tx);
        assert_eq!(calls.borrow().last(), Some(&Call::Stop), "the mode left");
        // Back in the player and playing: a new utterance, which the system then cancels: the clock has the step, and it is not asked again.
        s.change_mode(Mode::Walkthrough, &mut tx);
        s.walk_act("sp1", WalkAct::Replay, 20.0, &mut tx);
        let n = spoken(&calls);
        s.speech_event(last_serial(&calls), Event::Cancelled, &mut tx);
        assert!(!playing(&s).voiced);
        let now = frames(&mut s, 20.0, 24.0);
        assert!(word(&s) >= 1, "silent playback goes on");
        assert_eq!(spoken(&calls), n);
        s.speech_stop();
        let _ = now;
        assert!(calls.borrow().last() == Some(&Call::Stop));
    }
}
