//! The Change view: the parsers agree, a view over a big patch builds only what is on screen, and what a person does
//! to a view (open a bar, press a header, search, fold) does what the rows say.

use rundr_change::Want;
use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use rundr_change::blobs::Blobs;
use rundr_change::fixture;
use rundr_change::rows::Row;
use super::*;
use rundr_feature_review::files::FilesExt;
use rundr_change::{blobs, cover};
use rundr_change::steps;
use rundr_change::select::Selection;
use rundr_change::{Anchor, ChangeUi, Probe};
use rundr_explain::{paths, store};
use rundr_change::note::Target;
use rundr_change::notes::Outcome;
use rundr_explain::coverage::Standing;
use crate::state::{Host, Rundr};
use rundr_git::model::FileStatus;
use rune::{AppSpec, Env, Runtime};

pub(crate) use rundr_change::fixture::mark_hunk;

// ---- the two parsers ---------------------------------------------------------------------------

/// The index (`rundr_explain`, which coverage and the walkthrough's hunk ids are computed from) and the kit's
/// parser (which draws) read one patch: the same files in the same order, each with the same paths, status and
/// binary flag, and the same hunks, header by header, with the same lines in them.
fn agree(patch: &str, raw_z: &[u8]) {
    let index = rundr_git::diff::parse(patch, raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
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

pub(crate) use fixture::bare as loaded;

fn view() -> ChangeView {
    ChangeView::ready(1, loaded(), None)
}

fn tx() -> Tx {
    Tx::default()
}

fn at(v: &ChangeView, row: Row) -> usize {
    v.body.rows.iter().position(|r| *r == row).unwrap_or_else(|| panic!("no row {row:?}"))
}

#[test]
fn the_bar_says_how_many_lines_are_unchanged_and_which_and_opening_it_turns_them_into_rows() {
    let mut v = view();
    let bar = Row::Bar { f: 0, gap: 1 };
    let before = v.body.rows.len();
    assert_eq!(v.bar_text(0, 1), format!("{} unchanged lines", fixture::PARSE_GAP));
    assert_eq!(v.bar_text(0, 0), "6 unchanged lines");
    assert_eq!(v.bar_text(1, 0), format!("{} unchanged lines", fixture::FOLD_GAP));
    v.nav.cursor = at(&v, bar);
    assert_eq!(v.open_at_cursor(&mut tx()), Err(Want { file: 0, gap: 1, how: Open::All }), "the file has no texts until they are read");
    let want = Want { file: 0, gap: 1, how: Open::All };
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    v.texts_arrived(want, Ok((all[0].old.clone(), all[0].new.clone()))).unwrap();
    assert!(!v.body.rows.contains(&bar), "nothing is left collapsed there");
    assert_eq!(v.body.rows.len(), before + fixture::PARSE_GAP as usize - 1, "the lines are rows, and the bar is not");
    // The unchanged lines are the file's own, with their numbers on both sides.
    let ctx: Vec<(u32, u32)> = v.body.rows.iter().filter_map(|r| if let Row::Ctx { f: 0, gap: 1, old, new } = r { Some((*old, *new)) } else { None }).collect();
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
    let rows = view().body.rows.len();
    // Up: the twenty lines against the second hunk (they follow its header); the bar keeps the first of the 21, and its
    // range is that one line.
    let mut v = chunked(0, 1, Open::Up);
    assert_eq!(v.body.rows.len(), rows + 20, "twenty rows more, the bar stays");
    assert_eq!(v.bar_text(0, 1).as_str(), "1 unchanged line");
    let numbers = |v: &ChangeView| -> Vec<u32> { v.body.rows.iter().filter_map(|r| if let Row::Ctx { f: 0, gap: 1, new, .. } = r { Some(*new) } else { None }).collect() };
    assert_eq!((numbers(&v).first(), numbers(&v).last()), (Some(&18), Some(&37)));
    let bar = at(&v, Row::Bar { f: 0, gap: 1 });
    assert!(v.body.rows[bar + 1..bar + 21].iter().all(|r| matches!(r, Row::Ctx { f: 0, gap: 1, .. })), "they follow the bar, the hunk's first line after them");
    // The last chunk removes the bar: the one line that was left opens too.
    v.nav.cursor = bar;
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true));
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 1 })));
    assert_eq!(v.body.rows.len(), rows + 21 - 1);
    // Down: the twenty lines under the first hunk, above the bar, which keeps the last line.
    let v = chunked(0, 1, Open::Down);
    assert_eq!(v.body.rows.len(), rows + 20);
    assert_eq!(v.bar_text(0, 1).as_str(), "1 unchanged line");
    assert_eq!((numbers(&v).first(), numbers(&v).last()), (Some(&17), Some(&36)));
    let bar = at(&v, Row::Bar { f: 0, gap: 1 });
    assert!(v.body.rows[bar - 20..bar].iter().all(|r| matches!(r, Row::Ctx { f: 0, gap: 1, .. })), "they are above the bar");
}

#[test]
fn the_first_bar_grows_from_its_hunk_up_or_from_the_top_of_the_file_down_and_the_last_only_downward() {
    // fold.rs has 26 unchanged lines above its hunk. Up: the 20 against the hunk, then the 6 that are left.
    let mut v = chunked(1, 0, Open::Up);
    assert_eq!(v.bar_text(1, 0).as_str(), "6 unchanged lines");
    v.nav.cursor = at(&v, Row::Bar { f: 1, gap: 0 });
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true));
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })), "the second chunk was the last");
    // Down: lines 1 to 20 from the top of the file, and the bar is left with 21 to 26.
    let v = chunked(1, 0, Open::Down);
    assert_eq!(v.bar_text(1, 0), "6 unchanged lines");
    // The file's texts show how many lines follow its hunk: nine, a bar of their own that opens only downward.
    let mut v = chunked(1, 0, Open::All);
    assert_eq!(v.bar_text(1, 1).as_str(), "9 unchanged lines");
    let (bar, rows) = (at(&v, Row::Bar { f: 1, gap: 1 }), v.body.rows.clone());
    v.nav.cursor = bar;
    assert_eq!(v.open_chunk_at_cursor(Open::Up), Ok(true), "on a bar, so the key is used");
    assert_eq!(v.body.rows, rows, "but there is no hunk below to grow from");
    assert_eq!(v.open_chunk_at_cursor(Open::Down), Ok(true));
    assert_eq!(v.body.rows.len(), rows.len() + 9 - 1, "nine lines fit in one chunk, and the bar goes");
    // Off a bar the keys do nothing.
    v.nav.cursor = 0;
    assert_eq!(v.open_chunk_at_cursor(Open::Down), Ok(false));
}

#[test]
fn opening_one_file_keeps_what_was_opened_in_another() {
    let mut v = view();
    let Blobs::Fixed(blobs::Fixed { pairs: all, .. }) = fixture::blobs() else { unreachable!() };
    let first = Want { file: 1, gap: 0, how: Open::All };
    v.texts_arrived(first, Ok((all[1].old.clone(), all[1].new.clone()))).unwrap();
    let opened = v.body.rows.len();
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })));
    // The first file gaining its texts resets the kit's state for every file: the second one's open lines are replayed.
    v.texts_arrived(Want { file: 0, gap: 0, how: Open::All }, Ok((all[0].old.clone(), all[0].new.clone()))).unwrap();
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 1, gap: 0 })), "still open");
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 0 })));
    assert_eq!(v.body.rows.len(), opened + 5, "and the first file's six lines (a bar less) are there");
    // A collapsed file stays collapsed.
    assert!(v.body.diff.collapsed(2) && v.body.diff.collapsed(3));
}

#[test]
fn texts_that_do_not_fit_leave_the_rows_alone_and_say_so() {
    let mut v = view();
    let before = v.body.rows.clone();
    let err = v.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Ok(("one\n".into(), "two\n".into()))).unwrap_err();
    assert!(err.contains("not the one the patch was made from"), "{err}");
    assert_eq!(v.body.rows, before);
    assert!(v.texts_arrived(Want { file: 0, gap: 1, how: Open::All }, Err("cannot read".into())).is_err());
}

#[test]
fn the_cursor_survives_as_an_anchor_through_a_restart() {
    let mut v = view();
    v.nav.cursor = at(&v, Row::Line { f: 1, h: 0, i: 4 });
    let anchor = v.anchor().unwrap();
    assert_eq!(anchor, Anchor { path: fixture::FOLD.into(), hunk: Some(0), line: Some(4) });
    let ui = ChangeUi { mode: Mode::Walkthrough, cursor: Some(anchor), ..ChangeUi::default() };
    let text = serde_json::to_string(&ui).unwrap();
    let back: ChangeUi = serde_json::from_str(&text).unwrap();
    assert_eq!(back, ui);
    let again = ChangeView::ready(2, loaded(), back.cursor.as_ref());
    assert_eq!(again.body.rows[again.nav.cursor], Row::Line { f: 1, h: 0, i: 4 });
    // A hunk that is gone leaves the cursor on its file; a file that is gone, at the top.
    let gone = Anchor { path: fixture::FOLD.into(), hunk: Some(9), line: Some(1) };
    assert_eq!(ChangeView::ready(2, loaded(), Some(&gone)).nav.cursor, at(&view(), Row::File(1)));
    let nowhere = Anchor { path: "nope.rs".into(), hunk: None, line: None };
    assert_eq!(ChangeView::ready(2, loaded(), Some(&nowhere)).nav.cursor, 0);
    // What ui.json read before the view existed still loads: every field has a default.
    let old: ChangeUi = serde_json::from_str("{}").unwrap();
    assert_eq!(old, ChangeUi::default());
    assert_eq!(serde_json::to_value(Mode::Review).unwrap(), "review");
}

// ---- a window ------------------------------------------------------------------------------------------

/// A window over its own folder, empty.
pub(crate) fn state(name: &str) -> Rundr {
    let _ = std::fs::remove_dir_all(home(name));
    restart(name)
}

thread_local! {
    /// The folders `home` has made on this thread: each test runs on a thread of its own, and they go with it, whether the test passed or not.
    static HOMES: std::cell::RefCell<std::collections::HashMap<String, rundr_testkit::tmp::Tmp>> = std::cell::RefCell::new(Default::default());
}

/// The folder of the window `name` of this test: made empty on first use, and the same one after, so a restart finds what was left.
pub(crate) fn home(name: &str) -> std::path::PathBuf {
    HOMES.with(|homes| homes.borrow_mut().entry(name.to_owned()).or_insert_with(|| rundr_testkit::tmp::Tmp::new(&format!("change-{name}"))).to_path_buf())
}

/// A window over a folder as it was left: what a restart is.
pub(crate) fn restart(name: &str) -> Rundr {
    std::fs::create_dir_all(home(name)).unwrap();
    rundr_settings::set_test_home(home(name));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    Rundr::new(Host { handle: app.handle() })
}

pub(crate) fn scene(name: &str, scene: &str) -> Rundr {
    let mut s = state(name);
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap();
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

pub(crate) fn runtime(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    // The window's poll brings the code view up to date with the model each frame.
    rt.poll = Some(crate::poll);
    rt
}

/// An element's text without the marks the kit puts around inline code: the thin spaces it padded the code with, and the bidi isolate marks
/// (U+2066 to U+2069) that make code a left-to-right unit since the isolate change (rune 2026-11-10 "inline code is a left-to-right isolate").
pub(crate) fn without_code_marks(text: &str) -> String {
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
fn big_unified(patch: String, raw_z: &[u8]) {
    let index = rundr_git::diff::parse(&patch, raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    assert_eq!(index.files.iter().flat_map(|f| &f.hunks).map(|h| h.lines.len()).sum::<usize>(), 16_000);
    let began = std::time::Instant::now();
    let v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    let parsed = began.elapsed();
    assert!(v.body.rows.len() > 16_000, "{} rows", v.body.rows.len());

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
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("df") && k[2..].starts_with(|c: char| c.is_ascii_digit()) && k.contains('.') && !k.contains('-'))).count()
    };
    let built = rows(&rt);
    let visible = rt.state.changes["sp1"].nav.visible.len();
    // The cursor moves a long way: still a screenful.
    rt.update(|s, tx: &mut Tx| {
        s.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, tx);
    });
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let after = rows(&rt);
    println!(
        "a view over {} rows: patch parsed and rows laid out in {parsed:?}; first frame {first:?}; rows in view: {visible}; rows built for an 800 pt viewport: {built}, after G: {after}",
        rt.state.changes["sp1"].body.rows.len()
    );
    // rune builds the viewport and a margin around it (about three screens): a few score rows, not sixteen thousand.
    assert!((10..60).contains(&visible), "{visible} rows in view");
    assert!((visible..=150).contains(&built), "{built} rows built for a window 800 points tall");
    assert!((10..=150).contains(&after), "{after} rows built after the cursor went to the bottom");
}

/// The same over the split layout: 47 removed lines paired with 47 added make half the rows, and still only the viewport and a margin are built.
fn big_split(patch: String, raw_z: &[u8]) {
    let index = rundr_git::diff::parse(&patch, raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let began = std::time::Instant::now();
    let mut v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    assert!(v.fit_layout(rundr_settings::ChangeLayout::Split, 0.0));
    let laid_out = began.elapsed();
    let rows = v.body.rows.len();
    assert!((8_000..9_000).contains(&rows), "{rows} rows: the 94 changed lines of each hunk are 47 rows, the 6 unchanged ones 6");
    let mut s = scene("big-split", "change-review");
    s.settings.change_layout = rundr_settings::ChangeLayout::Split;
    s.changes.insert("sp1".into(), v);
    let mut rt = runtime(s, (1600.0, 1000.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.changes["sp1"].body.split, "a window this wide has room for two halves beside the tree");
    let built_rows = |rt: &Runtime<Rundr>| {
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("df") && k[2..].starts_with(|c: char| c.is_ascii_digit()) && k.contains('.') && !k.contains('-'))).count()
    };
    let (built, visible) = (built_rows(&rt), rt.state.changes["sp1"].nav.visible.len());
    println!("a split view over {rows} rows: patch parsed and both layouts' rows made in {laid_out:?}; rows in view: {visible}; rows built: {built}");
    assert!((10..80).contains(&visible), "{visible} rows in view");
    assert!((visible..=200).contains(&built), "{built} rows built for a window 1000 points tall");
    rt.update(|s, tx: &mut Tx| {
        s.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, tx);
    });
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!((10..=200).contains(&built_rows(&rt)), "{} rows built after the cursor went to the bottom", built_rows(&rt));
}

/// The same with "wrap lines" on and a 400-character line in every hunk: rows of different heights still build only the viewport and a margin.
fn big_wrapped(patch: String, raw_z: &[u8]) {
    let patch = patch.replace("+    let new_5 = ", &format!("+    let new_5 = {}", "word ".repeat(80)));
    let index = rundr_git::diff::parse(&patch, raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
    let mut v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
    v.body.wrap = true;
    assert!(v.body.rows.len() > 16_000, "{} rows", v.body.rows.len());
    let mut s = scene("big-wrap", "change-review");
    s.settings.change_wrap_lines = true;
    s.changes.insert("sp1".into(), v);
    let mut rt = runtime(s, (1280.0, 800.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let rows = |rt: &Runtime<Rundr>| {
        rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("df") && k[2..].starts_with(|c: char| c.is_ascii_digit()) && k.contains('.') && !k.contains('-'))).count()
    };
    let (built, visible) = (rows(&rt), rt.state.changes["sp1"].nav.visible.len());
    assert!((10..60).contains(&visible), "{visible} rows in view");
    assert!((visible..=150).contains(&built), "{built} rows built for an 800 point window");
    // The cursor goes to a line that wraps (the 400-character one of the first hunk, 59 rows down), and then a long way: still a screenful, and
    // the wrapped row is taller than a line of code.
    let at = rt.state.changes["sp1"].body.rows.iter().position(|r| *r == Row::Line { f: 0, h: 0, i: 3 + 47 + 5 }).unwrap();
    rt.update(|s, tx: &mut Tx| {
        s.changes.get_mut("sp1").unwrap().move_to(at, tx);
    });
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    let number = rt.state.changes["sp1"].body.diff.files()[0].hunks[0].lines[55].new.expect("an added line");
    let long = rt.elements().into_iter().find(|e| e.path.ends_with(&format!("/df0.n{number}"))).expect("the long row is built once the cursor is there");
    assert!(long.rect[3] >= 3.0 * opencode_code_view::LINE_H, "a 400-character line in a column of about 100 takes four lines: {:?}", long.rect);
    assert!((10..=150).contains(&rows(&rt)), "{} rows built", rows(&rt));
    rt.update(|s, tx: &mut Tx| {
        s.run_as("change.move", serde_json::json!({ "to": "bottom" }), false, tx);
    });
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!((10..=150).contains(&rows(&rt)), "{} rows built after the cursor went to the bottom", rows(&rt));
}

/// One 16 000-line patch, parsed once, read by the three layouts (the unified, the split and the wrapped rows): in each a frame builds the viewport and a margin, not the diff.
#[test]
fn a_view_over_sixteen_thousand_lines_builds_only_what_is_on_screen_in_the_unified_the_split_and_the_wrapped_layout() {
    let (patch, raw_z) = big();
    big_unified(patch.clone(), &raw_z);
    big_split(patch.clone(), &raw_z);
    big_wrapped(patch, &raw_z);
}

// ---- a real repository ----------------------------------------------------------------------------------------

pub(crate) fn git(dir: &std::path::Path, args: &[&str]) -> String {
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
pub(crate) fn worktree(name: &str) -> (rundr_testkit::tmp::Tmp, std::path::PathBuf) {
    let root = rundr_testkit::tmp::Tmp::new(&format!("change-git-{name}"));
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
    assert_eq!(rundr_core::git::local(folder).0.ahead, 3, "ahead of its tracking branch, which here is the target");
    // Pushed under its own name: nothing is ahead of the tracking branch any more, and the change is the same.
    git(&wt, &["push", "-u", "origin", "feature"]);
    assert_eq!(rundr_core::git::local(folder).0.ahead, 0);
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
    assert_eq!(v.body.diff.files().len(), 2);
    assert_eq!(v.body.diff.files()[0].hunks.len(), 2);
    v.nav.cursor = at(&v, Row::Bar { f: 0, gap: 1 });
    let want = v.open_at_cursor(&mut tx()).unwrap_err();
    let blobs = v.subject.blobs.clone().unwrap();
    assert!(!blobs.instant(), "a repository's texts are read off the UI thread");
    let texts = blobs.texts("a.rs", "a.rs");
    let before = v.body.rows.len();
    v.texts_arrived(want, texts).unwrap();
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Bar { f: 0, gap: 1 })));
    assert!(v.body.rows.len() > before + 70, "the lines between the two hunks are rows now: {} more", v.body.rows.len() - before);
    // Git's default pattern names a hunk by the last line above it that starts with a letter: the signature comes from git.
    assert_eq!((v.hunk_title(0, 0).as_str(), v.hunk_title(0, 1).as_str()), ("fn line_6() {}", "fn line_86() {}"));
    assert_eq!(v.hunk_title(1, 0), "b.rs:1", "a file added in the change has nothing above its first line: the path and the line");
}

#[test]
fn a_folder_that_is_no_repository_fails_with_git_s_words_and_the_view_says_so() {
    let dir = rundr_testkit::tmp::Tmp::new("change-nogit");
    let message = load(&dir, &dir.join("home").join("explain")).err().expect("not a repository");
    assert!(!message.is_empty());
    let mut v = ChangeView::new(1);
    v.fail(message.clone());
    assert_eq!(v.subject.load, Load::Failed(message));
}

// ---- a restart ----------------------------------------------------------------------------------------------------

#[test]
fn a_restart_reads_back_what_is_open_its_mode_and_its_cursor_and_the_layout_has_none_of_it() {
    let mut s = scene("restart", "change-review");
    let mut tx = Tx::default();
    s.run_as("change.move", serde_json::json!({ "to": "next-hunk" }), false, &mut tx);
    s.run_as("change.mode", serde_json::json!({ "mode": "walkthrough" }), false, &mut tx);
    s.changes.dirty = Some(0.0);
    s.poll_change(&mut Tx::default());
    s.save_ui();
    // A second window over the same folder: the first thing it reads is ui.json.
    let again = restart("restart");
    let ui = &again.ui.change["sp1"];
    assert_eq!(again.ui.side["sp1"].state.front(), Some(rundr_ui::window::Panel::Changes), "the panel is where it was left");
    assert_eq!(ui.mode, Mode::Walkthrough);
    assert_eq!(ui.cursor, Some(Anchor { path: fixture::PARSE.into(), hunk: Some(0), line: Some(0) }));
    // Only the app's own state file has it: the layout the core keeps is the model's, which knows nothing of it.
    let layout = serde_json::to_string(&s.model.tabs().map(|t| t.name()).collect::<Vec<_>>()).unwrap();
    assert!(!layout.contains("change") && !layout.contains("Change"), "{layout}");
    assert!(s.model.space("sp1").unwrap().tabs.iter().all(|t| t.name() != "Change"), "it is not a tab of the space");
}

#[test]
fn a_load_answers_the_view_that_asked_and_an_older_answer_is_dropped() {
    let mut s = scene("answer", "change-loading");
    // What a restart left in ui.json for the space: its mode and where the cursor was.
    let ui = s.ui.change.get_mut("sp1").unwrap();
    ui.mode = Mode::Walkthrough;
    ui.cursor = Some(Anchor { path: fixture::FOLD.into(), hunk: Some(0), line: None });
    s.change_loaded("sp1", 99, Ok(loaded()));
    assert_eq!(s.changes["sp1"].subject.load, Load::Loading, "an answer for another load is dropped");
    s.change_loaded("sp1", 1, Ok(loaded()));
    let v = &s.changes["sp1"];
    assert_eq!(v.subject.load, Load::Ready);
    assert_eq!(v.mode, Mode::Walkthrough);
    assert_eq!(v.body.rows[v.nav.cursor], Row::Line { f: 1, h: 0, i: 0 }, "the cursor is back on the hunk it was on");
    s.change_loaded("sp1", 1, Err("git is not here".into()));
    assert_eq!(s.changes["sp1"].subject.load, Load::Failed("git is not here".into()));
    // Opening it again reads the change again; one that is loading or ready is left alone (its range is pinned).
    let mut tx = Tx::default();
    s.open_change(None, &mut tx).unwrap();
    assert_eq!((s.changes["sp1"].subject.load.clone(), s.changes.loads), (Load::Loading, 1));
    s.open_change(None, &mut tx).unwrap();
    assert_eq!(s.changes.loads, 1, "no second load while one is out");
}

// ---- reading: coverage, its saving, the steps ------------------------------------------------------------------------

/// A key as the window hands it to the view.
pub(crate) fn press(s: &mut Rundr, name: &str, tx: &mut Tx) -> bool {
    let key = match name {
        "Enter" => rune::Key::Enter,
        n => rune::Key::Text(n.to_owned()),
    };
    s.change_key(&rune::KeyEvent { key, mods: rune::Mods::default() }, tx)
}

/// `change-review` with the rows 0 to 8 in sight (the file's header, the bar, the first hunk's header and its first five
/// lines: the changed ones are the 4th and 5th of the hunk), as the list would report them.
pub(crate) fn reading(name: &str) -> Rundr {
    let mut s = scene(name, "change-review");
    s.change_visible("sp1", 0..9);
    s
}

pub(crate) fn seen(s: &Rundr) -> u32 {
    s.changes["sp1"].total().lines_seen
}

fn session_dir(s: &Rundr) -> std::path::PathBuf {
    paths::session_dir_in(&rundr_settings::home_dir().join("explain"), s.changes["sp1"].subject.change.as_ref().unwrap()).unwrap()
}

/// The region of `sp1`: the Changes view in front, or (`files_over`) the Files pane in front of it, the view open behind.
fn behind(files_over: bool) -> rundr_feature_side::State {
    use rundr_feature_side::{By, State, Tabs};
    use rundr_ui::window::Panel::{Changes, Files};
    State::Maximised { tabs: if files_over { Tabs { front: Files, behind: Some(Changes), last: None } } else { Tabs::one(Changes) }, by: By::Person }
}

#[test]
fn every_condition_of_reading_gates_it_and_when_it_lifts_the_time_starts_afresh() {
    let dwell = super::seams::line_secs();
    type Flip = fn(&mut Rundr);
    // Each gate with whether closing it ends the movement that opened the dwell: a window that loses focus does not (the person comes back to the place), the others do.
    let gates: [(&str, Flip, Flip, bool); 5] = [
        ("the window is not active", |s| s.look.window_active = false, |s| s.look.window_active = true, false),
        ("an overlay is open", |s| s.open_overlay(crate::state::Overlay::Help), |s| s.over.overlays.clear(), true),
        ("the search field is open", |s| s.changes.get_mut("sp1").unwrap().nav.search.open = true, |s| s.changes.get_mut("sp1").unwrap().nav.search.open = false, true),
        ("the view is in Walkthrough", |s| s.changes.get_mut("sp1").unwrap().mode = Mode::Walkthrough, |s| s.changes.get_mut("sp1").unwrap().mode = Mode::Review, true),
        ("the view is behind the Files panel", |s| s.side_put("sp1", behind(true)), |s| s.side_put("sp1", behind(false)), true),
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
fn coverage_is_written_a_moment_after_the_last_change_and_when_the_view_is_left_or_the_app_quits() {
    let dwell = super::seams::line_secs();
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
    // The view closing writes what is unsaved at once: the first hunk is marked (the cursor is on the bar above it).
    mark_hunk(s.changes.get_mut("sp1").unwrap(), 5.0).unwrap();
    assert_eq!(marked(), 0, "marked in memory only");
    s.run_as("change.close", serde_json::Value::Null, false, &mut tx);
    assert_eq!(marked(), 1, "closing the view flushes");
    // Leaving the space for another one does too: `M` marks every hunk of the file.
    s.run_as("change.open", serde_json::Value::Null, false, &mut tx);
    s.change_act(rundr_settings::seq::Act::MarkFile, &mut tx);
    assert_eq!(marked(), 1);
    s.run_as("space.select", serde_json::json!({ "id": "sp2" }), false, &mut tx);
    assert_eq!(marked(), 2, "both hunks of the file, written when the space was switched");
    // And quitting: `M` ticked the file, which folded it and took the cursor on to the next file's header. `gg` is back at the first file's: Enter unfolds
    // it, and `m` on the bar above its first hunk takes that hunk's mark off.
    s.run_as("space.select", serde_json::json!({ "id": "sp1" }), false, &mut tx);
    assert!(matches!(s.changes["sp1"].row(s.changes["sp1"].nav.cursor), Some(Row::File(1))), "after M the cursor is on the next file's header");
    assert!(press(&mut s, "g", &mut tx));
    assert!(press(&mut s, "g", &mut tx));
    assert!(press(&mut s, "Enter", &mut tx));
    assert!(press(&mut s, "j", &mut tx));
    mark_hunk(s.changes.get_mut("sp1").unwrap(), 5.0).unwrap();
    assert_eq!(marked(), 2);
    s.change_flush(true);
    assert_eq!(marked(), 1, "what the app had not written when it quit");
}

#[test]
fn shift_m_marks_every_hunk_of_its_file_and_a_lock_file_cannot_be_marked() {
    let mut v = view();
    let mut tx = Tx::default();
    v.nav.cursor = at(&v, Row::Line { f: 0, h: 1, i: 3 });
    // M: every hunk of the file.
    assert_eq!(v.mark(3.0, &mut tx), Ok(()));
    assert_eq!((v.total().hunks_viewed, v.total().lines_seen), (2, 7));
    // The lock file: open its fold and put the cursor on its hunk; the key neither counts nor marks it.
    v.nav.cursor = at(&v, Row::File(2));
    v.toggle_file(&mut tx);
    v.nav.cursor = at(&v, Row::Line { f: 2, h: 0, i: 2 });
    let before = v.total();
    let said = v.mark(4.0, &mut tx).unwrap_err();
    assert!(said.contains("Cargo.lock") && said.contains("not counted"), "{said}");
    assert_eq!(v.total(), before);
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
    let _tx = Tx::default();
    assert!(v.has_rail());
    assert_eq!(v.steps().len(), 3);
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Open, Check::Open, Check::Context]);
    // Scrolling past the lines of the first step's excerpt (lines 3 and 4 of the first hunk) in Review sees them and checks nothing: a step is done by
    // a manual arrival at it that stayed, or by marking its hunk.
    v.nav.cursor = at(&v, Row::Line { f: 0, h: 0, i: 3 });
    let index = v.subject.index.clone().unwrap();
    let (file, hunk) = (&index.files[0], &index.files[0].hunks[0]);
    assert!(v.reading.cover.mark_seen(&index, file, hunk, &[3, 4], 1.0));
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Open, Check::Open, Check::Context]);
    // The player's dwell on the first step counts its lines through the walkthrough: that step is done, and not the second.
    assert!(v.reading.cover.mark_walkthrough(&index, file, hunk, &[3, 4], 1.5));
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Done, Check::Open, Check::Context]);
    // Marking the hunk checks the second as well; the step over unchanged lines stays a dash until its own hunk is marked.
    mark_hunk(&mut v, 2.0).unwrap();
    assert_eq!((0..3).map(|n| v.check_of(n)).collect::<Vec<_>>(), [Check::Done, Check::Done, Check::Context]);
    v.nav.cursor = at(&v, Row::Line { f: 1, h: 0, i: 0 });
    mark_hunk(&mut v, 3.0).unwrap();
    assert_eq!(v.check_of(2), Check::Done, "marking its hunk checks a context-only step");
    mark_hunk(&mut v, 4.0).unwrap();
    assert_eq!(v.check_of(2), Check::Context, "and taking the mark off puts the dash back");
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
    let _tx = Tx::default();
    let mut v = ChangeView::ready(1, loaded, None);
    v.nav.cursor = at(&v, Row::Line { f: 0, h: 0, i: 0 });
    mark_hunk(&mut v, 1.0).unwrap();
    v.reading.cover.flush().unwrap();
    let read = probe_session(&wt, &explain, false).and_then(|p| p.figure).unwrap();
    assert_eq!(read, v.total());
    assert!(read.lines_seen > 0 && read.lines_seen < read.lines_total);
}

// ---- selection, notes, the closing summary --------------------------------------------------------

/// The fixture's change with the session under `name`'s own folder, seeded as `seed` says.
fn session_view(name: &str, seed: fixture::Seed) -> ChangeView {
    let root = home(name).join("explain");
    let _ = std::fs::remove_dir_all(&root);
    ChangeView::ready(1, fixture::loaded(&root, seed), None)
}

#[test]
fn c_writes_on_the_selection_or_the_line_a_line_with_a_note_is_edited_and_an_empty_save_deletes_it() {
    let mut v = view();
    let line = |i| Row::Line { f: 0, h: 0, i };
    v.nav.cursor = at(&v, line(4));
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 4, end: 4 }, None));
    assert_eq!(v.compose_open(target, existing), "", "a new note starts empty");
    assert_eq!(v.body.rows[v.nav.cursor + 1], Row::Compose { f: 0, h: 0 }, "the composer is the row under the line");
    assert_eq!(v.compose_save("  Why a clone?\n", 1.0), Some(Outcome::Created(0)));
    assert!(v.writing.compose.is_none() && v.body.rows[at(&v, line(4)) + 1] == Row::Saved { f: 0, h: 0, n: 0 }, "the note's row is under its line");
    assert!(v.has_note(0, 0, 4) && !v.has_note(0, 0, 3), "the line carries the note mark");
    // c on that line again edits that note, with its words.
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!(existing, Some(0));
    assert_eq!(v.compose_open(target, existing), "Why a clone?");
    assert!(!v.body.rows.contains(&Row::Saved { f: 0, h: 0, n: 0 }), "the note being edited has no row of its own: the composer is in its place");
    assert_eq!(v.compose_save("Why a clone, and why here?", 2.0), Some(Outcome::Updated(0)));
    assert_eq!((v.writing.notes.count(), v.writing.notes.get(0).map(|n| n.body.clone())), (1, Some("Why a clone, and why here?".to_owned())));
    // A selection of lines is a note of its own (a different range from the line's), under its last line.
    v.writing.selection = Some(Selection { f: 0, h: 0, anchor: 3, head: 5 });
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 3, end: 5 }, None));
    v.compose_open(target, existing);
    assert_eq!(v.body.rows[at(&v, line(5)) + 1], Row::Compose { f: 0, h: 0 }, "under the last line of the selection");
    assert_eq!(v.compose_save("These three.", 3.0), Some(Outcome::Created(1)));
    assert_eq!(v.writing.selection, None, "the selection was what the note was for");
    assert_eq!(v.writing.notes.get(1).map(|n| (n.line_idx, n.line_end)), Some((Some(3), Some(5))));
    // C writes on the hunk, before its first line (where its header was); on any line of it it is the same.
    v.nav.cursor = at(&v, line(4));
    let (target, _) = v.note_target(true).unwrap();
    assert_eq!(target, Target::Hunk { f: 0, h: 0 });
    v.compose_open(target, None);
    assert_eq!(v.body.rows[at(&v, Row::Line { f: 0, h: 0, i: 0 }) - 1], Row::Compose { f: 0, h: 0 });
    v.compose_cancel();
    assert!(v.writing.compose.is_none() && v.writing.notes.count() == 2, "Cancel saves nothing");
    // The cursor on a saved note: c edits that note, whichever line it is under.
    v.nav.cursor = at(&v, Row::Saved { f: 0, h: 0, n: 1 });
    let (target, existing) = v.note_target(false).unwrap();
    assert_eq!((target, existing), (Target::Lines { f: 0, h: 0, start: 3, end: 5 }, Some(1)));
    // Saved empty, it is deleted, and its row and its mark are gone.
    v.compose_open(target, existing);
    assert_eq!(v.compose_save("   ", 4.0), Some(Outcome::Deleted));
    assert_eq!(v.writing.notes.count(), 1);
    assert!(!v.body.rows.contains(&Row::Saved { f: 0, h: 0, n: 1 }) && !v.has_note(0, 0, 3));
    // d d on the other one: the cursor goes to the row above it.
    v.nav.cursor = at(&v, Row::Saved { f: 0, h: 0, n: 0 });
    let above = v.nav.cursor - 1;
    assert!(v.note_delete(0, 5.0));
    assert_eq!((v.writing.notes.count(), v.nav.cursor), (0, above));
    assert!(!v.body.rows.iter().any(|r| matches!(r, Row::Saved { .. })));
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
fn a_file_buffer_marks_the_added_lines_parks_the_diff_and_never_touches_coverage() {
    let mut v = view();
    let mut tx = tx();
    v.nav.cursor = at(&v, Row::Line { f: 0, h: 0, i: 2 });
    let (rows_before, cursor_before) = (v.body.rows.clone(), v.nav.cursor);
    let file = fixture::blobs().read_file(fixture::PARSE).unwrap();
    v.open_buffer(fixture::PARSE, file, Some(13), &mut tx);
    assert!(v.body.rows.iter().all(|r| matches!(r, Row::Code { .. })) && v.body.rows.len() > 40, "the file's lines are the rows");
    assert_eq!(v.nav.cursor, 12, "on the line asked for");
    assert!(v.buffer_in_diff(10).is_some() && v.buffer_in_diff(13).is_some() && v.buffer_in_diff(12).is_none(), "the lines this change added, by their numbers");
    assert_eq!(v.buffer_in_diff(13), Some((0, 0, 8)), "line 13 is the ninth of the first hunk");
    assert_eq!(v.buffer_text(6), "pub fn read_header(text: &str) -> Option<Header> {");
    // Nothing in it is read: lines in view for any time count for nothing.
    v.nav.visible = 0..v.body.rows.len();
    assert!(!v.watch(true, 0.0, 0.6) && !v.watch(true, 100.0, 0.6) && v.total().lines_seen == 0);
    // Opening another file keeps the diff's rows where the first one found them.
    let other = fixture::blobs().read_file(fixture::README).unwrap();
    v.open_buffer(fixture::README, other, None, &mut tx);
    assert_eq!((v.nav.cursor, v.body.rows.len()), (0, 5));
    v.leave_buffer();
    assert!(v.browse.buffer.is_none());
    assert_eq!((v.body.rows, v.nav.cursor), (rows_before, cursor_before), "the diff and the cursor are as they were");
}

// ---- the walkthrough player ---------------------------------------------------------------------------------------------

use rundr_feature_walkthrough::playback::WalkAct;
use rundr_change::steps::Check;
use rundr_change::walk::{self, Arrival};

/// The scene with the player in front: three steps, the first two on the first hunk of `parse.rs`.
fn player(name: &str) -> Rundr {
    scene(name, "change-walk")
}

fn playing(s: &Rundr) -> &walk::Walk {
    &s.changes["sp1"].lesson.walk
}

#[test]
fn a_step_arrived_at_by_hand_counts_its_changed_lines_as_seen_through_the_walkthrough_once_the_dwell_is_over_and_its_box_is_checked() {
    let mut s = player("walk-manual");
    let mut tx = Tx::default();
    let dwell = super::seams::dwell_secs();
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
    let entry = v.reading.cover.file().hunks[hunk].clone();
    assert!(entry.via.walkthrough && !entry.via.review, "seen by the walkthrough, not by scrolling past: {entry:?}");
    assert_eq!(entry.seen, [7, 8]);
    s.poll_change_at(99.0, &mut tx);
    assert_eq!(seen(&s), 2, "once");
}

#[test]
fn review_8_a_step_whose_line_range_is_far_outside_its_hunk_marks_expands_and_scrolls_within_the_hunk() {
    let mut v = ChangeView::ready(1, fixture::loaded(&home("range").join("explain"), fixture::Seed { walkthrough: true, ..Default::default() }), None);
    let mut w = fixture::walkthrough();
    let hunk_id = w.steps[0].hunk_id.clone();
    let lines = v.subject.index.as_ref().unwrap().files.iter().flat_map(|f| f.hunks.iter()).find(|h| h.id == hunk_id).unwrap().lines.len();
    // What a hand-edited or imported file can say; the store's read drops such a step, but whatever has one in hand must not trust it.
    (w.steps[0].line_start, w.steps[0].line_end) = (0, u32::MAX);
    v.install_walkthrough(Some(w));
    let mut tx = tx();
    // 16 GiB of line numbers if it were collected as written; the changed lines of the hunk and no more.
    assert!(v.mark_step(0, 1.0));
    let seen = v.reading.cover.file().hunks[&hunk_id].seen.clone();
    assert!(!seen.is_empty() && seen.iter().all(|i| (*i as usize) < lines), "{seen:?} in a hunk of {lines} lines");
    // The code panel's height is the hunk's lines, and `u32::MAX - 0 + 1` does not happen.
    v.views.walk.play.scroll.set([0.0, lines as f32 * opencode_code_view::LINE_H, 100.0]);
    v.scroll_code(true, false, &mut tx);
    assert!(v.lesson.walk.code_y.is_finite() && v.lesson.walk.code_y <= lines as f32 * opencode_code_view::LINE_H, "{}", v.lesson.walk.code_y);
    // Opening it in Review is held to the hunk too.
    v.lesson.walk.step = 0;
    v.open_in_review(2.0, &mut tx).unwrap();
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
    let index = rundr_git::diff::parse(patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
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
    assert!(v.body.rows.iter().filter_map(|r| match *r { Row::Line { f, h, i } if f < 2 => Some((f, h, i)), _ => None }).all(|(f, h, i)| !v.line_seen(f as usize, h as usize, i as usize)));
}

// ---- the file tree -------------------------------------------------------------------------------------------------------

// ---- the note composer, in a window --------------------------------------------------------------------------------------------------------------

mod composer {
    use super::*;
    use rundr_feature_walkthrough::WalkViews as _;
    use rune::{Key, KeyEvent, Mods};

    fn frames(rt: &mut Runtime<Rundr>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    fn key(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        frames(rt, 4);
    }

    /// The platform's add chord: Ctrl+Enter here, Command+Enter on a Mac.
    fn add_chord() -> Mods {
        if cfg!(target_os = "macos") { Mods { cmd: true, logo: true, ..Mods::default() } } else { Mods { cmd: true, ctrl: true, ..Mods::default() } }
    }

    fn type_text(rt: &mut Runtime<Rundr>, text: &str) {
        for c in text.chars() {
            key(rt, Key::Text(c.to_string()), Mods::default());
        }
    }

    fn focused_path(rt: &Runtime<Rundr>) -> Option<String> {
        rt.elements().into_iter().find(|e| e.focused).map(|e| e.path)
    }

    fn notes_file(rt: &Runtime<Rundr>) -> std::path::PathBuf {
        session_dir(&rt.state).join("notes.json")
    }

    /// `change-review` in a window with the app's own key handler; no control has the keyboard, so a key goes to the view as it does on opening.
    fn review(name: &str) -> Runtime<Rundr> {
        let mut rt = runtime(scene(name, "change-review"), (1000.0, 640.0));
        rt.on_key = Some(crate::on_key);
        frames(&mut rt, 6);
        rt
    }

    #[test]
    fn c_opens_the_composer_under_the_last_selected_line_and_only_the_add_chord_saves_the_note_with_the_range() {
        let mut rt = review("composer-save");
        rt.update(|s, _| {
            let v = s.changes.get_mut("sp1").unwrap();
            v.writing.selection = Some(Selection { f: 0, h: 0, anchor: 7, head: 8 });
            v.nav.cursor = at(v, Row::Line { f: 0, h: 0, i: 8 });
        });
        frames(&mut rt, 4);
        key(&mut rt, Key::Text("c".into()), Mods::default());
        assert!(rt.state.changes["sp1"].writing.compose.is_some(), "c opens the composer");
        assert!(focused_path(&rt).is_some_and(|p| p.contains("/change-note-input/")), "typing goes to the field: {:?}", focused_path(&rt));
        let rows = &rt.state.changes["sp1"].body.rows;
        let (last, compose) = (rows.iter().position(|r| *r == Row::Line { f: 0, h: 0, i: 8 }).unwrap(), rows.iter().position(|r| *r == Row::Compose { f: 0, h: 0 }).unwrap());
        assert_eq!(compose, last + 1, "the composer is the row under the last selected line");
        type_text(&mut rt, "Name the field after the section.");
        // Plain Enter is a newline: nothing is saved before the add chord.
        key(&mut rt, Key::Enter, Mods::default());
        type_text(&mut rt, "A second line.");
        assert!(rt.state.changes["sp1"].writing.compose.is_some(), "still open");
        rt.state.changes["sp1"].writing.notes.flush().unwrap();
        assert!(!notes_file(&rt).exists() && rt.state.changes["sp1"].writing.notes.count() == 0, "nothing is saved before Add note");
        key(&mut rt, Key::Enter, add_chord());
        assert!(rt.state.changes["sp1"].writing.compose.is_none(), "the composer is gone");
        let v = &rt.state.changes["sp1"];
        assert_eq!(v.writing.notes.count(), 1);
        v.writing.notes.flush().unwrap();
        let stored: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(notes_file(&rt)).unwrap()).unwrap();
        let notes = stored["notes"].as_array().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!((&notes[0]["path"], &notes[0]["scope"], &notes[0]["lineIdx"], &notes[0]["lineEnd"]), (&serde_json::json!("src/review/parse.rs"), &serde_json::json!("line"), &serde_json::json!(7), &serde_json::json!(8)));
        assert_eq!(notes[0]["body"], "Name the field after the section.\nA second line.");
    }

    /// With the diff drawn by the kit (its own key handling is off: rundr's keys and cursor stay), the composer is a field in a row the kit builds: it has the keyboard when it opens, every letter of
    /// the diff's keys is text there and reaches no key of the diff (the cursor stays), and Escape closes it and gives the keys back to the view.
    #[test]
    fn with_the_kit_s_diff_the_composer_takes_the_typing_and_the_diff_gets_none_of_it() {
        let s = scene("composer-kit", "change-review");
        let mut rt = runtime(s, (1000.0, 640.0));
        rt.on_key = Some(crate::on_key);
        frames(&mut rt, 6);
        rt.update(|s, _| {
            let v = s.changes.get_mut("sp1").unwrap();
            v.nav.cursor = at(v, Row::Line { f: 0, h: 0, i: 8 });
        });
        frames(&mut rt, 4);
        let cursor = rt.state.changes["sp1"].nav.cursor;
        key(&mut rt, Key::Text("c".into()), Mods::default());
        assert!(rt.state.changes["sp1"].writing.compose.is_some(), "c opens the composer");
        assert!(focused_path(&rt).is_some_and(|p| p.contains("/change-note-input/")), "the field has the keyboard: {:?}", focused_path(&rt));
        assert!(rt.elements().iter().any(|e| e.path.contains("/a.f0.h0.compose/")), "the composer is the kit's annotation row of its card");
        // The diff's own keys, as text.
        type_text(&mut rt, "jkcnGq a d");
        assert_eq!(rt.state.changes["sp1"].nav.cursor, cursor, "no key of the diff moved the cursor");
        assert!(rt.state.changes["sp1"].writing.compose.is_some(), "no key of the diff closed the composer");
        assert_eq!(rt.state.changes.review.note_edit.text, "jkcnGq a d", "the field has every one of them");
        key(&mut rt, Key::Escape, Mods::default());
        assert!(rt.state.changes["sp1"].writing.compose.is_none(), "Escape closes the composer");
        assert!(!focused_path(&rt).is_some_and(|p| p.contains("/change-note-input/")), "the field gave the keyboard back");
        key(&mut rt, Key::Text("j".into()), Mods::default());
        assert_ne!(rt.state.changes["sp1"].nav.cursor, cursor, "and the diff's keys work again");
    }

    /// A scroll to a file's header reveals its row by a key the kit does not tell. A key that names no row would make it do nothing, and say nothing: the key of each header in view is a row the kit builds,
    /// of an open file and of a folded one, and each file has a key of its own.
    #[test]
    fn the_key_a_jump_to_a_file_s_header_reveals_names_the_row_the_kit_builds_for_it() {
        let s = scene("header-key-kit", "change-review");
        let mut rt = runtime(s, (1000.0, 640.0));
        frames(&mut rt, 6);
        let keys = |rt: &Runtime<Rundr>| {
            let v = &rt.state.changes["sp1"];
            (0..v.body.diff.files().len()).map(|f| rundr_feature_review::kit::header_key(v, f).expect("the kit draws every file of the scene")).collect::<Vec<_>>()
        };
        let built = |rt: &Runtime<Rundr>, key: &str| rt.elements().iter().any(|e| e.path.ends_with(&format!("/rows/{key}")));
        let open = keys(&rt);
        assert!(open.len() > 1, "more than one file: {open:?}");
        assert!(built(&rt, &open[0]), "no row of the kit's list is keyed {}", open[0]);
        rt.update(|s, _| {
            let v = s.changes.get_mut("sp1").unwrap();
            for f in 0..v.body.diff.files().len() {
                v.body.diff.set_collapsed(f, true);
            }
            v.rebuild_rows();
        });
        frames(&mut rt, 30);
        let folded = keys(&rt);
        for key in &folded {
            assert!(built(&rt, key), "no row of the kit's list is keyed {key}, a folded file's");
        }
        let distinct: std::collections::HashSet<&String> = folded.iter().collect();
        assert_eq!(distinct.len(), folded.len(), "a key of its own for each file: {folded:?}");
    }

    /// A jump to a file's header puts the header at the top of the list. `kit::scroll_to` reveals a header above the rows in view by one reveal of its row, and decides by the rows the kit reported for the frame
    /// before: a jump asked after another in the same frame, or right after the wheel, reads a report older than the list's place. Every such jump must still land on the header at the top: the list is
    /// far down, and in one frame the jumps go up past a header and then back down to it, or the wheel moves the list and a jump follows at once.
    #[test]
    fn a_jump_to_a_header_lands_it_at_the_top_whatever_the_last_report_of_the_rows_in_view_said() {
        let (patch, raw_z) = big();
        let index = rundr_git::diff::parse(&patch, &raw_z, &fixture::BASE.to_owned(), &fixture::HEAD.to_owned());
        let v = ChangeView::ready(1, Loaded { change: fixture::change(), patch, index, blobs: Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() }, None);
        let mut s = scene("jumps-kit", "change-review");
        s.changes.insert("sp1".into(), v);
        let mut rt = runtime(s, (1280.0, 800.0));
        frames(&mut rt, 8);
        // Where header `f` is from the top of the list, once the jumps have settled; `None` where the list has not built it.
        let from_top = |rt: &Runtime<Rundr>, f: u32| {
            let els = rt.elements();
            let list = els.iter().find(|e| e.path.ends_with("/chg-diff/scroll-scroll-area"))?;
            let head = els.iter().find(|e| e.path.ends_with(&format!("/rows/df{f}")))?;
            Some(head.rect[1] - list.rect[1])
        };
        let jump = |rt: &mut Runtime<Rundr>, files: &[u32]| {
            rt.update(|s, tx| {
                for &f in files {
                    let v = s.changes.get_mut("sp1").unwrap();
                    let at = v.body.rows.iter().position(|r| *r == Row::File(f)).unwrap();
                    rundr_feature_review::kit::scroll_to(v, at, true, tx);
                }
            });
            frames(rt, 120);
        };
        let mut said = Vec::new();
        for (name, steps) in [("down", vec![vec![15]]), ("up past, then down to it, in one frame", vec![vec![15], vec![3, 8]]), ("up", vec![vec![15], vec![8]]), ("down past, then up to it, in one frame", vec![vec![3], vec![15, 10]]), ("a jump that moves nothing, then one up", vec![vec![15], vec![15], vec![8]])] {
            for files in &steps {
                jump(&mut rt, files);
            }
            let last = *steps.last().unwrap().last().unwrap();
            said.push((name, last, from_top(&rt, last)));
        }
        // After the wheel: the list is moved up by it, and the jump comes with no frame between.
        jump(&mut rt, &[15]);
        rt.wheel(640.0, 400.0, -4000.0);
        rt.update(|s, tx| {
            let v = s.changes.get_mut("sp1").unwrap();
            let at = v.body.rows.iter().position(|r| *r == Row::File(9)).unwrap();
            rundr_feature_review::kit::scroll_to(v, at, true, tx);
        });
        frames(&mut rt, 120);
        said.push(("after the wheel", 9, from_top(&rt, 9)));
        // A jump is out, the wheel's report comes between it and the next jump, and the next one is for a header above the rows the wheel left in view.
        jump(&mut rt, &[15]);
        rt.update(|s, tx| {
            let v = s.changes.get_mut("sp1").unwrap();
            let at = v.body.rows.iter().position(|r| *r == Row::File(3)).unwrap();
            rundr_feature_review::kit::scroll_to(v, at, true, tx);
        });
        rt.wheel(640.0, 400.0, 1500.0);
        rt.update(|s, tx| {
            let v = s.changes.get_mut("sp1").unwrap();
            let at = v.body.rows.iter().position(|r| *r == Row::File(5)).unwrap();
            rundr_feature_review::kit::scroll_to(v, at, true, tx);
        });
        frames(&mut rt, 120);
        said.push(("the wheel between two jumps", 5, from_top(&rt, 5)));
        for (name, f, at) in said {
            assert!(at.is_some_and(|y| (-1.0..=2.0).contains(&y)), "{name}: header {f} is {at:?} from the top of the list");
        }
    }

    #[test]
    fn c_on_a_focused_line_of_the_read_page_writes_a_note_in_the_same_store_with_the_right_path_and_line() {
        let mut s = scene("composer-read", "change-read");
        let mut tx = Tx::default();
        s.read_cursor_to(rundr_feature_walkthrough::read::Stop::Line(0, 0));
        s.read_note("sp1", &mut tx);
        assert!(s.changes["sp1"].writing.compose.is_some(), "the composer opens under the line");
        s.changes.review.note_edit = rune::TextEdit::new("Is the tilde only for removals?");
        s.change_compose_add(&mut tx);
        let v = &s.changes["sp1"];
        assert!(v.writing.compose.is_none() && v.writing.notes.count() == 1);
        v.writing.notes.flush().unwrap();
        let stored = rundr_explain::store::load_notes(&session_dir(&s)).unwrap().notes;
        assert_eq!(stored.len(), 1);
        assert_eq!((stored[0].path.as_str(), stored[0].body.as_str()), ("src/review/parse.rs", "Is the tilde only for removals?"));
        assert!(stored[0].line_idx.is_some(), "on a line, not on the hunk");
        // With no line focused `c` says why and opens nothing.
        let mut none = scene("composer-read-none", "change-read");
        none.read_note("sp1", &mut tx);
        assert!(none.changes["sp1"].writing.compose.is_none());
    }

    /// A scene of the Read layout whose excerpts are drawn by the kit's diff view, with their state built.
    fn kit_read(name: &str) -> Rundr {
        let mut s = scene(name, "change-read");
        s.changes.get_mut("sp1").unwrap().walk_sync(false);
        s
    }

    /// The plus of the kit's excerpt names its line by the side and number the kit draws it with. The note it makes is on that line of that file of the change: a removed line by its old number, an
    /// added one by its new number, an unchanged one by either, whichever of the excerpt's lines it is.
    #[test]
    fn with_the_kit_s_excerpts_a_note_made_on_a_line_lands_on_that_line_of_the_change() {
        let probe = kit_read("kit-excerpt-probe");
        let ex = &probe.changes["sp1"].views.walk().ex.list[0];
        let (at, kinds, first, place) = (ex.at.clone(), ex.kinds.clone(), ex.first, ex.place.expect("the excerpt is in the change"));
        assert!(kinds.contains(&rune_kit::diff::LineKind::Removed) && kinds.contains(&rune_kit::diff::LineKind::Added), "the excerpt has a removed and an added line: {kinds:?}");
        let mut tx = Tx::default();
        for (k, &(side, n)) in at.iter().enumerate() {
            let mut s = kit_read(&format!("kit-excerpt-{k}"));
            rundr_feature_walkthrough::excerpt_kit::plus(&mut s, "sp1", 0, side, n, &mut tx);
            assert!(s.changes["sp1"].writing.compose.is_some(), "line {k}: the composer opens under it");
            s.changes.review.note_edit = rune::TextEdit::new("here");
            s.change_compose_add(&mut tx);
            let v = &s.changes["sp1"];
            v.writing.notes.flush().unwrap();
            let stored = rundr_explain::store::load_notes(&session_dir(&s)).unwrap().notes;
            assert_eq!(stored.len(), 1, "line {k}");
            let file = &v.body.diff.files()[place.0 as usize];
            assert_eq!((stored[0].path.as_str(), stored[0].line_idx), (file.path(), Some(first + k as u32)), "line {k}: the note is on the excerpt's line of the change's file");
            let line = &file.hunks[place.1 as usize].lines[(first as usize) + k];
            assert_eq!(line.kind, kinds[k], "line {k}");
            let number = if side == rune_kit::diff::Side::Old { line.old } else { line.new };
            assert_eq!(number, Some(n), "line {k}: the side and number the kit drew it with are the line's own");
        }
    }

    /// The seen bar is on the changed lines of an excerpt the reading has counted, and on no other line: not before it was counted, not an unchanged line, not a line of another excerpt.
    #[test]
    fn with_the_kit_s_excerpts_only_the_lines_counted_as_seen_have_the_seen_bar() {
        let mut s = kit_read("kit-excerpt-seen");
        let step = s.changes["sp1"].lesson.walk.step;
        assert!(s.changes["sp1"].views.walk().ex.list.iter().all(|ex| ex.kit.as_ref().unwrap().seen().is_empty()), "nothing is seen yet");
        let v = s.changes.get_mut("sp1").unwrap();
        assert!(v.mark_excerpt(step, 0, 10.0), "the first excerpt is counted");
        assert!(v.walk_sync(false));
        let list = &v.views.walk().ex.list;
        let expect: std::collections::HashSet<_> = list[0].at.iter().zip(&list[0].kinds).filter(|(_, k)| **k != rune_kit::diff::LineKind::Context).map(|(a, _)| *a).collect();
        assert!(!expect.is_empty());
        assert_eq!(list[0].kit.as_ref().unwrap().seen(), &expect);
        assert!(list[1..].iter().all(|ex| ex.kit.as_ref().unwrap().seen().is_empty()), "the other excerpts were not counted");
    }
}
