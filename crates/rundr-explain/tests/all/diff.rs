//! Port of `tests/unit/core/diff.test.ts`.
use crate::common;

use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;

use common::{commit_all, lines, make_repo, write};
use rundr_explain::diff::{load, parse};
use rundr_explain::model::{DiffFile, DiffIndex, DiffLine, FileStatus, Marker};
use sha1::{Digest, Sha1};

fn base() -> String {
    "a".repeat(40)
}
fn head() -> String {
    "b".repeat(40)
}

const HEADER: &str = "@@ -1,3 +1,3 @@ function f() {";

fn patch_for(path: &str, body: &[&str], header: &str) -> String {
    let mut out = vec![
        format!("diff --git a/{path} b/{path}"),
        "index 1111111..2222222 100644".to_string(),
        format!("--- a/{path}"),
        format!("+++ b/{path}"),
        header.to_string(),
    ];
    out.extend(body.iter().map(|s| s.to_string()));
    out.push(String::new());
    out.join("\n")
}

fn raw_for(path: &str) -> Vec<u8> {
    format!(":100644 100644 1111111 2222222 M\0{path}\0").into_bytes()
}

fn line(marker: Marker, text: &str, old_no: Option<u32>, new_no: Option<u32>) -> DiffLine {
    DiffLine { marker, text: text.to_string(), old_no, new_no, no_eol: false }
}

const BODY: [&str; 4] = [" one", "-two", "+TWO", " three"];

#[test]
fn reads_a_hunk_header_numbers_section_markers_and_line_numbers() {
    let index = parse(&patch_for("src/a b.ts", &BODY, HEADER), &raw_for("src/a b.ts"), &base(), &head());
    assert_eq!(index.base, base());
    assert_eq!(index.head, head());
    assert_eq!(index.files.len(), 1);
    let file = &index.files[0];
    assert_eq!(file.path, "src/a b.ts");
    assert_eq!(file.old_path, None);
    assert_eq!(file.status, FileStatus::Modified);
    assert!(!file.binary && !file.is_lock);
    assert_eq!((file.additions, file.deletions), (1, 1));
    let hunk = &file.hunks[0];
    assert_eq!(hunk.ref_, "H1");
    assert_eq!(hunk.header, HEADER);
    assert_eq!((hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines), (1, 3, 1, 3));
    assert_eq!(hunk.section, "function f() {");
    assert_eq!(
        hunk.lines,
        vec![
            line(Marker::Context, "one", Some(1), Some(1)),
            line(Marker::Del, "two", Some(2), None),
            line(Marker::Add, "TWO", None, Some(2)),
            line(Marker::Context, "three", Some(3), Some(3)),
        ]
    );
}

#[test]
fn hashes_the_path_the_header_and_the_raw_body_lines_into_a_12_hex_id() {
    let index = parse(&patch_for("src/a b.ts", &BODY, HEADER), &raw_for("src/a b.ts"), &base(), &head());
    let digest = Sha1::digest(b"src/a b.ts\n@@ -1,3 +1,3 @@ function f() {\n one\n-two\n+TWO\n three");
    let expected: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    assert_eq!(index.files[0].hunks[0].id, expected);
}

#[test]
fn the_id_is_stable_and_changes_with_content_path_or_header() {
    let id = |path: &str, body: &[&str], header: &str| {
        parse(&patch_for(path, body, header), &raw_for(path), &base(), &head()).files[0].hunks[0].id.clone()
    };
    let first = id("x.ts", &BODY, HEADER);
    assert_eq!(id("x.ts", &BODY, HEADER), first);
    assert_ne!(id("x.ts", &[" one", "-two", "+2", " three"], HEADER), first);
    assert_ne!(id("y.ts", &BODY, HEADER), first);
    assert_ne!(id("x.ts", &BODY, "@@ -5,3 +5,3 @@ function f() {"), first);
}

#[test]
fn reads_the_body_by_the_header_counts_so_a_changed_line_that_looks_like_a_header_stays_a_line() {
    let tricky = ["-diff --git a/x b/x", "+@@ -1,2 +1,2 @@", " keep"];
    let index = parse(&patch_for("t.txt", &tricky, "@@ -1,2 +1,2 @@"), &raw_for("t.txt"), &base(), &head());
    assert_eq!(index.files.len(), 1);
    assert_eq!(index.files[0].hunks.len(), 1);
    let seen: Vec<String> = index.files[0].hunks[0].lines.iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect();
    assert_eq!(seen, tricky);
}

#[test]
fn a_missing_count_in_the_header_is_one_line() {
    let index = parse(&patch_for("one.txt", &["-a", "+b"], "@@ -1 +1 @@"), &raw_for("one.txt"), &base(), &head());
    let h = &index.files[0].hunks[0];
    assert_eq!((h.old_start, h.old_lines, h.new_start, h.new_lines), (1, 1, 1, 1));
    assert_eq!(h.section, "");
}

#[test]
fn the_section_is_the_text_after_the_second_at_signs() {
    let index = parse(&patch_for("s.rs", &["-a", "+b"], "@@ -7 +7 @@ impl Foo { fn bar() @@ x"), &raw_for("s.rs"), &base(), &head());
    assert_eq!(index.files[0].hunks[0].section, "impl Foo { fn bar() @@ x");
}

#[test]
fn joins_the_two_sections_git_prints_for_a_type_change_into_one_file() {
    let patch = [
        "diff --git a/link b/link", "deleted file mode 100644", "--- a/link", "+++ /dev/null", "@@ -1 +0,0 @@", "-text",
        "diff --git a/link b/link", "new file mode 120000", "--- /dev/null", "+++ b/link", "@@ -0,0 +1 @@", "+target",
        "\\ No newline at end of file",
    ]
    .join("\n")
        + "\n"
        + &patch_for("next.txt", &BODY, HEADER);
    let raw = b":100644 120000 1111111 2222222 T\0link\0:100644 100644 1111111 2222222 M\0next.txt\0";
    let index = parse(&patch, raw, &base(), &head());
    let shape: Vec<(String, FileStatus, Vec<String>)> = index
        .files
        .iter()
        .map(|f| (f.path.clone(), f.status, f.hunks.iter().map(|h| h.ref_.clone()).collect()))
        .collect();
    assert_eq!(
        shape,
        vec![
            ("link".to_string(), FileStatus::Modified, vec!["H1".to_string(), "H2".to_string()]),
            ("next.txt".to_string(), FileStatus::Modified, vec!["H3".to_string()]),
        ]
    );
    let mut target = line(Marker::Add, "target", None, Some(1));
    target.no_eol = true;
    assert_eq!(index.files[0].hunks[1].lines, vec![target]);
}

#[test]
fn review_7_a_type_change_is_flagged_from_the_raw_status_and_is_outside_the_coverage_totals() {
    let patch = [
        "diff --git a/link b/link", "deleted file mode 100644", "--- a/link", "+++ /dev/null", "@@ -1 +0,0 @@", "-text",
        "diff --git a/link b/link", "new file mode 120000", "--- /dev/null", "+++ b/link", "@@ -0,0 +1 @@", "+target",
    ]
    .join("\n")
        + "\n"
        + &patch_for("next.txt", &BODY, HEADER);
    let raw = b":100644 120000 1111111 2222222 T\0link\0:100644 100644 1111111 2222222 M\0next.txt\0";
    let index = parse(&patch, raw, &base(), &head());
    assert!(index.files[0].typechange && !index.files[1].typechange);
    assert!(!rundr_explain::coverage::is_countable(&index.files[0]));
    let total = rundr_explain::coverage::summarize(&index, &rundr_explain::model::CoverageFile::default(), &rundr_explain::coverage::Excluded::new()).total;
    assert_eq!((total.lines_total, total.hunks_total), (2, 1), "only next.txt's two changed lines and one hunk count");
}

#[test]
fn an_empty_diff_has_no_files() {
    assert_eq!(parse("", b"", &base(), &head()), DiffIndex { base: base(), head: head(), files: vec![] });
}

#[test]
fn a_blank_context_line_printed_as_an_empty_line_is_a_context_line() {
    let index = parse(&patch_for("b.txt", &[" a", "", "-b", "+c"], "@@ -1,3 +1,3 @@"), &raw_for("b.txt"), &base(), &head());
    let lines = &index.files[0].hunks[0].lines;
    assert_eq!(lines[1], line(Marker::Context, "", Some(2), Some(2)));
    assert_eq!(lines.len(), 4);
}

#[test]
fn rename_and_copy_entries_carry_two_paths() {
    let raw = b":100644 100644 1111111 2222222 R100\0old.txt\0new.txt\0:100644 100644 1111111 2222222 C075\0src.txt\0copy.txt\0";
    let patch = "diff --git a/old.txt b/new.txt\nsimilarity index 100%\nrename from old.txt\nrename to new.txt\ndiff --git a/src.txt b/copy.txt\n";
    let index = parse(patch, raw, &base(), &head());
    assert_eq!(index.files[0].status, FileStatus::Renamed);
    assert_eq!(index.files[0].old_path.as_deref(), Some("old.txt"));
    assert_eq!(index.files[0].path, "new.txt");
    assert_eq!(index.files[1].status, FileStatus::Added);
    assert_eq!(index.files[1].path, "copy.txt");
    assert_eq!(index.files[1].old_path, None);
}

// ---- a real repository ----

struct Loaded {
    _repo: common::Temp,
    repo_path: std::path::PathBuf,
    base: String,
    head: String,
    patch: String,
    index: DiffIndex,
}

fn loaded() -> Loaded {
    let repo = make_repo();
    let r = &repo.path;
    write(r, "mod.txt", lines("line", 30));
    write(r, "gone.txt", "bye\nfor now\n");
    write(r, "old name.txt", lines("moved", 10));
    write(r, "ren-old.ts", lines("const v", 10));
    write(r, "bin.dat", [0u8, 1, 2, 0, 255, 0, 7]);
    write(r, "mode.sh", "echo hi\n");
    write(r, "noeol.txt", "a\nb");
    write(r, "dir with space/file name.txt", "x\n");
    write(r, "package-lock.json", "{}\n");
    let base = commit_all(r, "base");

    write(r, "mod.txt", lines("line", 30).replace("line 2\n", "line 2 changed\n").replace("line 28\n", "line 28 changed\n"));
    std::fs::remove_file(r.join("gone.txt")).expect("remove");
    std::fs::rename(r.join("old name.txt"), r.join("new name.txt")).expect("rename");
    std::fs::rename(r.join("ren-old.ts"), r.join("ren-new.ts")).expect("rename");
    write(r, "ren-new.ts", lines("const v", 10).replace("const v 5\n", "const v five\n"));
    write(r, "bin.dat", [0u8, 9, 9, 0, 255, 0, 8, 0]);
    write(r, "noeol.txt", "a\nc");
    write(r, "dir with space/file name.txt", "y\n");
    write(r, "package-lock.json", "{ \"lockfileVersion\": 3 }\n");
    write(r, "added.txt", "new one\nnew two\n");
    std::fs::set_permissions(r.join("mode.sh"), std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let head = commit_all(r, "head");
    let (patch, index) = load(r, &base, &head).expect("load");
    Loaded { repo_path: r.clone(), _repo: repo, base, head, patch, index }
}

fn file<'a>(l: &'a Loaded, path: &str) -> &'a DiffFile {
    l.index.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path} in the diff"))
}

fn marks(file: &DiffFile, hunk: usize) -> Vec<String> {
    file.hunks[hunk].lines.iter().filter(|l| l.is_changed()).map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect()
}

#[test]
fn load_on_a_real_repository() {
    let l = loaded();
    assert_eq!(l.index.base, l.base);
    assert_eq!(l.index.head, l.head);

    // every changed file once
    let mut paths: Vec<&str> = l.index.files.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "added.txt", "bin.dat", "dir with space/file name.txt", "gone.txt", "mod.txt", "mode.sh", "new name.txt",
            "noeol.txt", "package-lock.json", "ren-new.ts"
        ]
    );

    // the patch text is returned and parses to the same index
    assert!(l.patch.starts_with("diff --git "));
    assert!(l.patch.contains("@@ -25,6 +25,6 @@"));

    // modified: two hunks, old and new line numbers
    let m = file(&l, "mod.txt");
    assert_eq!((m.status, m.old_path.as_deref(), m.binary, m.additions, m.deletions), (FileStatus::Modified, None, false, 2, 2));
    assert_eq!(m.hunks.len(), 2);
    assert_eq!((m.hunks[0].old_start, m.hunks[0].old_lines, m.hunks[0].new_start, m.hunks[0].new_lines), (1, 5, 1, 5));
    assert_eq!((m.hunks[1].old_start, m.hunks[1].old_lines, m.hunks[1].new_start, m.hunks[1].new_lines), (25, 6, 25, 6));
    assert!(m.hunks[1].header.starts_with("@@ -25,6 +25,6 @@"));
    assert_eq!(
        m.hunks[0].lines,
        vec![
            line(Marker::Context, "line 1", Some(1), Some(1)),
            line(Marker::Del, "line 2", Some(2), None),
            line(Marker::Add, "line 2 changed", None, Some(2)),
            line(Marker::Context, "line 3", Some(3), Some(3)),
            line(Marker::Context, "line 4", Some(4), Some(4)),
            line(Marker::Context, "line 5", Some(5), Some(5)),
        ]
    );
    let added_28 = m.hunks[1].lines.iter().find(|x| x.marker == Marker::Add).expect("an added line");
    assert_eq!(*added_28, line(Marker::Add, "line 28 changed", None, Some(28)));

    // added
    let a = file(&l, "added.txt");
    assert_eq!((a.status, a.old_path.as_deref(), a.additions, a.deletions), (FileStatus::Added, None, 2, 0));
    assert_eq!(a.hunks[0].lines, vec![line(Marker::Add, "new one", None, Some(1)), line(Marker::Add, "new two", None, Some(2))]);

    // deleted
    let d = file(&l, "gone.txt");
    assert_eq!((d.status, d.additions, d.deletions), (FileStatus::Deleted, 0, 2));
    let shape: Vec<_> = d.hunks[0].lines.iter().map(|x| (x.marker, x.old_no, x.new_no)).collect();
    assert_eq!(shape, [(Marker::Del, Some(1), None), (Marker::Del, Some(2), None)]);

    // renamed without edits: both paths, no hunks
    let r = file(&l, "new name.txt");
    assert_eq!((r.status, r.old_path.as_deref(), r.binary, r.hunks.len(), r.additions, r.deletions), (FileStatus::Renamed, Some("old name.txt"), false, 0, 0, 0));

    // renamed with edits
    let re = file(&l, "ren-new.ts");
    assert_eq!((re.status, re.old_path.as_deref(), re.additions, re.deletions), (FileStatus::Renamed, Some("ren-old.ts"), 1, 1));
    assert_eq!(re.hunks.len(), 1);
    assert_eq!(marks(re, 0), ["-const v 5", "+const v five"]);

    // binary: flagged, no hunks
    let b = file(&l, "bin.dat");
    assert_eq!((b.status, b.binary, b.hunks.len(), b.additions, b.deletions), (FileStatus::Modified, true, 0, 0, 0));

    // mode-only change: no hunks, not binary
    let mode = file(&l, "mode.sh");
    assert_eq!((mode.status, mode.binary, mode.hunks.len()), (FileStatus::Modified, false, 0));

    // no newline at end of file: noEol on the line before the marker, and the marker is not a line
    let n = file(&l, "noeol.txt");
    let mut del = line(Marker::Del, "b", Some(2), None);
    del.no_eol = true;
    let mut add = line(Marker::Add, "c", None, Some(2));
    add.no_eol = true;
    assert_eq!(n.hunks[0].lines, vec![line(Marker::Context, "a", Some(1), Some(1)), del, add]);

    // a path with spaces stays whole
    let sp = file(&l, "dir with space/file name.txt");
    assert_eq!(sp.status, FileStatus::Modified);
    assert_eq!(marks(sp, 0), ["-x", "+y"]);

    // lockfiles
    assert!(file(&l, "package-lock.json").is_lock);
    assert!(!file(&l, "mod.txt").is_lock);

    // refs H1..Hn over the whole diff in order
    let refs: Vec<String> = l.index.files.iter().flat_map(|f| f.hunks.iter().map(|h| h.ref_.clone())).collect();
    assert!(refs.len() >= 8);
    let expected: Vec<String> = (1..=refs.len()).map(|i| format!("H{i}")).collect();
    assert_eq!(refs, expected);

    // ids: 12 hex, unique, and the same on a second load
    let ids: Vec<String> = l.index.files.iter().flat_map(|f| f.hunks.iter().map(|h| h.id.clone())).collect();
    for id in &ids {
        assert!(id.len() == 12 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{id}");
    }
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    let (again_patch, again) = load(&l.repo_path, &l.base, &l.head).expect("load again");
    assert_eq!(again, l.index);
    assert_eq!(again_patch, l.patch);
    assert_eq!(parse(&l.patch, b"", &l.base, &l.head).files.len(), 0, "without the raw listing there are no files to attach hunks to");
}

#[test]
fn load_refuses_anything_but_full_commit_ids() {
    let l = loaded();
    assert!(load(&l.repo_path, &"HEAD~1".to_string(), &l.head).is_err());
    assert!(load(&l.repo_path, &l.base, &"--output=/tmp/x".to_string()).is_err());
}
