//! Reviewing one commit at a time, against real throwaway repositories: the commit list, blame origins and the credit between the
//! range and its commits. Lines are credited by where they came from (`git blame`), never by what they say.
use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use common::hunks::{file_at, hunk_at};
use common::{Temp, commit_all, git, lines, make_repo, write};
use rundr_git::blame::{Origin, OriginTable, blame_file, origin_table};
use rundr_git::change::{EMPTY_TREE, resolve};
use rundr_git::commits::{CommitInfo, PICKER_MAX, change_of, list};
use rundr_explain::coverage::{Excluded, SeenVia, mark_seen, summarize};
use rundr_explain::credit::{Credited, Links, credits, link, with_credits};
use rundr_git::diff;
use rundr_git::git::GitErrorCode;
use rundr_git::model::{ChangeSpec, DiffIndex, Marker, ResolvedChange, Sha, Target};
use rundr_explain::model::CoverageFile;

/// Everything the Change view holds for a range and for each of its commits.
struct View {
    /// Keeps the repository alive.
    _repo: Temp,
    range: DiffIndex,
    infos: Vec<CommitInfo>,
    diffs: BTreeMap<Sha, DiffIndex>,
    table: OriginTable,
}

fn range_change(repo: &Path, base: &str, head: &str) -> ResolvedChange {
    let spec = ChangeSpec { repo: repo.to_path_buf(), title: None, description: None, target: Target::Range(format!("{base}..{head}")) };
    resolve(&spec).expect("resolve the range")
}

fn view(repo: Temp, base: &str, head: &str) -> View {
    let change = range_change(&repo.path, base, head);
    let (_, range) = diff::load(&repo.path, &change.base, &change.head).expect("range diff");
    let infos = list(&repo.path, &change.base, &change.head).expect("list");
    let mut diffs = BTreeMap::new();
    for info in &infos {
        let own = change_of(&change, info);
        diffs.insert(info.sha.clone(), diff::load(&repo.path, &own.base, &own.head).expect("commit diff").1);
    }
    let table = origin_table(&repo.path, &range);
    let view = View { _repo: repo, range, infos, diffs, table };
    // Whatever the history, every added line of a countable file is owned by a commit, from before the range, or unmapped.
    let counts = view.table.counts(&view.range);
    let added: u32 = view.range.files.iter().filter(|f| !f.is_lock && !f.binary).map(|f| f.additions).sum();
    assert_eq!(counts.by_commit.values().sum::<u32>() + counts.boundary + counts.unmapped, added, "{counts:?}");
    view
}

impl View {
    fn links(&self) -> Links {
        let pairs: Vec<(Sha, &DiffIndex)> = self.diffs.iter().map(|(s, d)| (s.clone(), d)).collect();
        link(&self.range, &self.table, &pairs)
    }

    fn sha_of(&self, subject: &str) -> Sha {
        self.infos.iter().find(|c| c.subject == subject).unwrap_or_else(|| panic!("no commit {subject:?} in {:?}", self.infos)).sha.clone()
    }
}

/// (hunk id, index in the hunk) of the added line `text` of `path`.
fn added(diff: &DiffIndex, path: &str, text: &str) -> (String, u32) {
    for file in diff.files.iter().filter(|f| f.path == path) {
        for hunk in &file.hunks {
            for (i, line) in hunk.lines.iter().enumerate() {
                if line.marker == Marker::Add && line.text == text {
                    return (hunk.id.clone(), i as u32);
                }
            }
        }
    }
    panic!("no added line {text:?} in {path}");
}

/// Own coverage with exactly these added lines seen.
fn saw(diff: &DiffIndex, lines: &[(&str, &str)]) -> CoverageFile {
    let mut cov = CoverageFile::default();
    for (path, text) in lines {
        let (hunk_id, idx) = added(diff, path, text);
        let hunk = diff.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == hunk_id).expect("hunk");
        mark_seen(&mut cov, hunk, &[idx], SeenVia::Review);
    }
    cov
}

fn credit_of(links: &Links, range_cov: &CoverageFile, commit_covs: &BTreeMap<Sha, CoverageFile>) -> Credited {
    credits(links, range_cov, &commit_covs.iter().map(|(s, c)| (s.clone(), c)).collect())
}

fn range_lines(credited: &Credited) -> BTreeSet<(String, u32)> {
    credited.range.iter().flat_map(|(h, ls)| ls.iter().map(move |l| (h.clone(), *l))).collect()
}

#[test]
fn a_line_a_later_commit_rewrote_is_credited_to_that_commit_only() {
    let repo = make_repo();
    write(&repo.path, "f.txt", "alpha\nbeta\ngamma\n");
    let base = commit_all(&repo.path, "base");
    write(&repo.path, "f.txt", "alpha\none\nbeta\ngamma\ntail1\n");
    commit_all(&repo.path, "c1 adds one and tail1");
    write(&repo.path, "f.txt", "alpha\nONE\nbeta\ngamma\ntail1\n");
    commit_all(&repo.path, "c2 rewrites one");
    write(&repo.path, "f.txt", "alpha\nONE\nbeta\ngamma\ntail1\ntail3\n");
    let head = commit_all(&repo.path, "c3 adds tail3");
    let v = view(repo, &base, &head);
    let (c1, c2, c3) = (v.sha_of("c1 adds one and tail1"), v.sha_of("c2 rewrites one"), v.sha_of("c3 adds tail3"));

    let counts = v.table.counts(&v.range);
    assert_eq!(counts.by_commit, BTreeMap::from([(c1.clone(), 1), (c2.clone(), 1), (c3.clone(), 1)]));
    assert_eq!((counts.boundary, counts.unmapped), (0, 0));
    let links = v.links();
    assert_eq!(links.len(), 3, "ONE, tail1 and tail3 each trace to a line of an added line of their commit");

    let (r_one, r_tail1) = (added(&v.range, "f.txt", "ONE"), added(&v.range, "f.txt", "tail1"));
    // c1's reader saw both its lines, including `one`, which c2 rewrote: the range gets only tail1.
    let c1_cov = saw(&v.diffs[&c1], &[("f.txt", "one"), ("f.txt", "tail1")]);
    let out = credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(c1.clone(), c1_cov)]));
    assert_eq!(range_lines(&out), BTreeSet::from([r_tail1.clone()]));
    // The whole of c1's hunk marked read does the same.
    let mut c1_marked = CoverageFile::default();
    for hunk in v.diffs[&c1].files.iter().flat_map(|f| &f.hunks) {
        c1_marked.hunks.entry(hunk.id.clone()).or_default().marked = true;
    }
    assert_eq!(range_lines(&credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(c1.clone(), c1_marked)]))), BTreeSet::from([r_tail1.clone()]));

    // c2's reader saw ONE: the range's ONE is read.
    let c2_cov = saw(&v.diffs[&c2], &[("f.txt", "ONE")]);
    let out = credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(c2.clone(), c2_cov)]));
    assert_eq!(range_lines(&out), BTreeSet::from([r_one.clone()]));

    // The range's reader saw ONE: only c2's view gets it, and c1's `one` stays unread.
    let range_cov = saw(&v.range, &[("f.txt", "ONE")]);
    let out = credit_of(&links, &range_cov, &BTreeMap::new());
    assert_eq!(out.commits.keys().collect::<Vec<_>>(), vec![&c2]);
    let (c2_hunk, c2_idx) = added(&v.diffs[&c2], "f.txt", "ONE");
    assert_eq!(out.commits[&c2], BTreeMap::from([(c2_hunk, BTreeSet::from([c2_idx]))]));

    // The effective coverage of the range counts the credited line: one line more than before.
    let own = saw(&v.range, &[("f.txt", "tail3")]);
    let c2_cov = saw(&v.diffs[&c2], &[("f.txt", "ONE")]);
    let out = credit_of(&links, &own, &BTreeMap::from([(c2, c2_cov)]));
    let effective = with_credits(&own, &out.range);
    let none = Excluded::new();
    assert_eq!(summarize(&v.range, &own, &none).total.lines_seen, 1);
    assert_eq!(summarize(&v.range, &effective, &none).total.lines_seen, 2);
    assert!(effective.hunks[&r_one.0].via.commit);
}

#[test]
fn a_rename_in_the_middle_is_followed_to_the_path_each_commit_knew() {
    let repo = make_repo();
    // Quotes in the names: git quotes them in blame's `filename` header.
    let (old, new) = ("src/old \"name\".txt", "src/new \"name\".txt");
    write(&repo.path, old, lines("l", 10));
    let base = commit_all(&repo.path, "base");
    write(&repo.path, old, lines("l", 10) + "c1 line\n");
    commit_all(&repo.path, "c1 edits");
    git(&repo.path, &["mv", old, new]);
    write(&repo.path, new, lines("l", 10) + "c1 line\nc2 line\n");
    commit_all(&repo.path, "c2 moves and edits");
    write(&repo.path, new, lines("l", 10) + "c1 line\nc2 line\nc3 line\n");
    let head = commit_all(&repo.path, "c3 edits");
    let v = view(repo, &base, &head);
    let (c1, c2, c3) = (v.sha_of("c1 edits"), v.sha_of("c2 moves and edits"), v.sha_of("c3 edits"));

    assert_eq!(v.range.files.len(), 1);
    assert_eq!((v.range.files[0].path.as_str(), v.range.files[0].old_path.as_deref()), (new, Some(old)));
    assert_eq!(v.table.origin(new, 11), Some(&Origin { commit: c1.clone(), path: old.to_string(), line: 11 }), "c1 knew the file as its old name");
    assert_eq!(v.table.origin(new, 12), Some(&Origin { commit: c2.clone(), path: new.to_string(), line: 12 }));
    assert_eq!(v.table.origin(new, 13), Some(&Origin { commit: c3.clone(), path: new.to_string(), line: 13 }));
    assert_eq!(v.table.counts(&v.range).by_commit, BTreeMap::from([(c1.clone(), 1), (c2.clone(), 1), (c3.clone(), 1)]));

    let links = v.links();
    assert_eq!(links.len(), 3, "every line links to the commit's added line, under that commit's own path");
    let covs: BTreeMap<Sha, CoverageFile> = BTreeMap::from([
        (c1, saw(&v.diffs[&v.sha_of("c1 edits")], &[(old, "c1 line")])),
        (c2, saw(&v.diffs[&v.sha_of("c2 moves and edits")], &[(new, "c2 line")])),
        (c3, saw(&v.diffs[&v.sha_of("c3 edits")], &[(new, "c3 line")])),
    ]);
    let out = credit_of(&links, &CoverageFile::default(), &covs);
    let expected: BTreeSet<(String, u32)> = ["c1 line", "c2 line", "c3 line"].iter().map(|t| added(&v.range, new, t)).collect();
    assert_eq!(range_lines(&out), expected);
    // And back: the range's reader saw all three; each commit's view gets its own line.
    let range_cov = saw(&v.range, &[(new, "c1 line"), (new, "c2 line"), (new, "c3 line")]);
    let out = credit_of(&links, &range_cov, &BTreeMap::new());
    assert_eq!(out.commits.len(), 3);
    assert!(out.commits.values().all(|c| c.values().map(BTreeSet::len).sum::<usize>() == 1));
}

#[test]
fn a_merge_is_measured_against_its_first_parent_and_its_branch_lines_belong_to_the_branch_commits() {
    let repo = make_repo();
    write(&repo.path, "main.txt", lines("m", 5));
    let base = commit_all(&repo.path, "base");
    git(&repo.path, &["checkout", "-q", "-b", "feature"]);
    write(&repo.path, "feat.txt", "f1 a\nf1 b\n");
    commit_all(&repo.path, "f1 starts the feature");
    write(&repo.path, "feat.txt", "f1 a\nf1 b\nf2 c\n");
    commit_all(&repo.path, "f2 finishes the feature");
    git(&repo.path, &["checkout", "-q", "main"]);
    write(&repo.path, "main.txt", lines("m", 5) + "m6\n");
    let m1 = commit_all(&repo.path, "m1 on main");
    git(&repo.path, &["merge", "-q", "--no-ff", "-m", "Merge the feature", "feature"]);
    let head = git(&repo.path, &["rev-parse", "HEAD"]);

    // The list is the reverse of the change's own commit list, and holds the merge first.
    let resolved = range_change(&repo.path, &base, &head);
    let listed = list(&repo.path, &resolved.base, &resolved.head).expect("list");
    let mut forward: Vec<&str> = resolved.commits.iter().map(|c| c.sha.as_str()).collect();
    forward.reverse();
    assert_eq!(listed.iter().map(|c| c.sha.as_str()).collect::<Vec<_>>(), forward);
    assert_eq!(listed.len(), 4);
    let merge = &listed[0];
    assert_eq!((merge.sha.as_str(), merge.merge, merge.parent.as_deref(), merge.subject.as_str()), (head.as_str(), true, Some(m1.as_str()), "Merge the feature"));
    assert_eq!((merge.additions, merge.deletions), (3, 0), "feat.txt against the first parent, whichever way the walk goes");
    let ordinary: Vec<&CommitInfo> = listed.iter().filter(|c| !c.merge).collect();
    assert_eq!(ordinary.len(), 3);
    assert!(ordinary.iter().all(|c| c.parent.is_some()));

    let own = change_of(&resolved, merge);
    assert_eq!((own.base.as_str(), own.head.as_str()), (m1.as_str(), head.as_str()));
    assert_eq!(own.commits.len(), 1);
    let (_, merge_diff) = diff::load(&repo.path, &own.base, &own.head).expect("merge diff");
    assert_eq!(merge_diff.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["feat.txt"]);

    let v = view(repo, &base, &head);
    let (f1, f2, m1_sha) = (v.sha_of("f1 starts the feature"), v.sha_of("f2 finishes the feature"), v.sha_of("m1 on main"));
    assert_eq!(v.table.counts(&v.range).by_commit, BTreeMap::from([(f1.clone(), 2), (f2.clone(), 1), (m1_sha.clone(), 1)]));
    let links = v.links();
    assert_eq!(links.len(), 4);

    // Reading f1's own view credits the range; reading the merge's view (which shows the same lines) credits nothing, since
    // the lines are f1's and f2's.
    let f1_cov = saw(&v.diffs[&f1], &[("feat.txt", "f1 a")]);
    let out = credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(f1.clone(), f1_cov)]));
    assert_eq!(range_lines(&out), BTreeSet::from([added(&v.range, "feat.txt", "f1 a")]));
    let mut merge_cov = CoverageFile::default();
    for hunk in v.diffs[&head].files.iter().flat_map(|f| &f.hunks) {
        merge_cov.hunks.entry(hunk.id.clone()).or_default().marked = true;
    }
    let out = credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(head.clone(), merge_cov)]));
    assert_eq!(out, Credited::default());
    // And the range's reading of those lines goes to f1 and f2, not to the merge.
    let range_cov = saw(&v.range, &[("feat.txt", "f1 b"), ("feat.txt", "f2 c")]);
    let out = credit_of(&links, &range_cov, &BTreeMap::new());
    assert_eq!(out.commits.keys().cloned().collect::<BTreeSet<_>>(), BTreeSet::from([f1, f2]));
    assert!(!out.commits.contains_key(&head));
}

#[test]
fn crlf_lines_are_attributed_like_any_other() {
    let repo = make_repo();
    write(&repo.path, "win.txt", "a\r\nb\r\n");
    let base = commit_all(&repo.path, "base");
    write(&repo.path, "win.txt", "a\r\nb\r\nc\r\nd\r\n");
    commit_all(&repo.path, "c1 adds c and d");
    write(&repo.path, "win.txt", "a\r\nb\r\nC\r\nd\r\n");
    let head = commit_all(&repo.path, "c2 rewrites c");
    let v = view(repo, &base, &head);
    let (c1, c2) = (v.sha_of("c1 adds c and d"), v.sha_of("c2 rewrites c"));
    assert_eq!(v.table.origin("win.txt", 3).map(|o| (&o.commit, o.line)), Some((&c2, 3)));
    assert_eq!(v.table.origin("win.txt", 4).map(|o| (&o.commit, o.line)), Some((&c1, 4)));
    assert_eq!(v.table.counts(&v.range).by_commit, BTreeMap::from([(c1.clone(), 1), (c2.clone(), 1)]));
    let links = v.links();
    assert_eq!(links.len(), 2);
    let c1_cov = saw(&v.diffs[&c1], &[("win.txt", "c\r"), ("win.txt", "d\r")]);
    let out = credit_of(&links, &CoverageFile::default(), &BTreeMap::from([(c1, c1_cov)]));
    assert_eq!(range_lines(&out), BTreeSet::from([added(&v.range, "win.txt", "d\r")]), "c was rewritten by c2, d is c1's");
}

#[test]
fn many_files_are_blamed_together_and_each_line_lands_in_its_commit() {
    let repo = make_repo();
    for i in 0..9 {
        write(&repo.path, &format!("dir/f{i}.txt"), lines("base", 3));
    }
    let base = commit_all(&repo.path, "base");
    for i in 0..9 {
        write(&repo.path, &format!("dir/f{i}.txt"), lines("base", 3) + "from c1\n");
    }
    commit_all(&repo.path, "c1 touches all");
    for i in (1..9).step_by(2) {
        write(&repo.path, &format!("dir/f{i}.txt"), lines("base", 3) + "from c1\nfrom c2\n");
    }
    let head = commit_all(&repo.path, "c2 touches odd ones");
    let v = view(repo, &base, &head);
    let counts = v.table.counts(&v.range);
    assert_eq!(counts.by_commit, BTreeMap::from([(v.sha_of("c1 touches all"), 9), (v.sha_of("c2 touches odd ones"), 4)]));
    assert_eq!((counts.boundary, counts.unmapped), (0, 0));
    assert_eq!(v.links().len(), 13);
}

#[test]
fn a_range_from_the_empty_tree_lists_the_root_and_blames_without_a_boundary() {
    let repo = make_repo();
    write(&repo.path, "a.txt", lines("a", 4));
    let root = commit_all(&repo.path, "root");
    write(&repo.path, "a.txt", lines("a", 4) + "more\n");
    let head = commit_all(&repo.path, "second");
    let listed = list(&repo.path, &EMPTY_TREE.to_string(), &head).expect("list");
    assert_eq!(listed.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), vec!["second", "root"]);
    let root_info = &listed[1];
    assert_eq!((root_info.sha.as_str(), root_info.parent.clone(), root_info.merge), (root.as_str(), None, false));
    assert_eq!((root_info.additions, root_info.deletions), (4, 0), "a root commit is counted against nothing");
    assert_eq!((listed[0].additions, listed[0].deletions), (1, 0));

    let resolved = range_change(&repo.path, &root, &head);
    let own = change_of(&resolved, root_info);
    assert_eq!(own.base, EMPTY_TREE);
    let (_, root_diff) = diff::load(&repo.path, &own.base, &own.head).expect("diff of the root");
    assert_eq!(root_diff.files[0].additions, 4);

    let origins = blame_file(&repo.path, &EMPTY_TREE.to_string(), &head, "a.txt").expect("blame");
    let owners: Vec<&str> = origins.iter().map(|o| o.as_ref().map(|o| o.commit.as_str()).unwrap_or("boundary")).collect();
    assert_eq!(owners, vec![root.as_str(); 4].into_iter().chain([head.as_str()]).collect::<Vec<_>>());
    let (_, all) = diff::load(&repo.path, &EMPTY_TREE.to_string(), &head).expect("diff from nothing");
    let counts = origin_table(&repo.path, &all).counts(&all);
    assert_eq!(counts.by_commit, BTreeMap::from([(root, 4), (head, 1)]));
}

#[test]
fn the_list_is_the_newest_hundred_newest_first() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "a\n");
    let base = commit_all(&repo.path, "base");
    for i in 0..PICKER_MAX + 5 {
        git(&repo.path, &["commit", "-q", "--allow-empty", "-m", &format!("empty {i}")]);
    }
    let head = git(&repo.path, &["rev-parse", "HEAD"]);
    let listed = list(&repo.path, &base, &head).expect("list");
    assert_eq!(listed.len(), PICKER_MAX);
    let expected = git(&repo.path, &["rev-list", &format!("--max-count={PICKER_MAX}"), &format!("{base}..{head}")]);
    assert_eq!(listed.iter().map(|c| c.sha.as_str()).collect::<Vec<_>>(), expected.lines().collect::<Vec<_>>());
    assert_eq!(listed[0].sha, head);
    assert_eq!(listed[0].subject, format!("empty {}", PICKER_MAX + 4));
    assert!(listed.iter().all(|c| (c.additions, c.deletions) == (0, 0) && !c.merge && c.parent.is_some()));
    // The same walk as the change's own list, which is oldest first and holds them all.
    let resolved = range_change(&repo.path, &base, &head);
    assert_eq!(resolved.commits.len(), PICKER_MAX + 5);
    let newest: Vec<&str> = resolved.commits.iter().rev().take(PICKER_MAX).map(|c| c.sha.as_str()).collect();
    assert_eq!(listed.iter().map(|c| c.sha.as_str()).collect::<Vec<_>>(), newest);
}

#[test]
fn blame_is_cached_and_a_file_it_cannot_read_is_an_error_or_simply_unmapped() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "a\n");
    let base = commit_all(&repo.path, "base");
    write(&repo.path, "a.txt", "a\nb\n");
    let head = commit_all(&repo.path, "second");
    let first = blame_file(&repo.path, &base, &head, "a.txt").expect("blame");
    assert_eq!(first.len(), 2);
    assert!(first[0].is_none(), "line 1 is from the base: a boundary");
    assert_eq!(first[1].as_ref().map(|o| (o.commit.as_str(), o.path.as_str(), o.line)), Some((head.as_str(), "a.txt", 2)));
    let again = blame_file(&repo.path, &base, &head, "a.txt").expect("blame again");
    assert!(Arc::ptr_eq(&first, &again), "the second call is the cached one");

    let err = blame_file(&repo.path, &base, &head, "missing.txt").expect_err("no such file");
    assert!(matches!(err.code, GitErrorCode::Exit(_)), "{err}");
    assert_eq!(blame_file(&repo.path, &"main".to_string(), &head, "a.txt").expect_err("short names are refused").code, GitErrorCode::BadInput);

    // A file that is in the diff but cannot be blamed has no entry: all its lines are unmapped, and the rest is as usual.
    let (_, mut range) = diff::load(&repo.path, &base, &head).expect("diff");
    range.files.push(file_at("ghost.txt", vec![hunk_at("g", 1, &["+one", "+two", "+three"])]));
    let table = origin_table(&repo.path, &range);
    assert!(table.has_file("a.txt") && !table.has_file("ghost.txt"));
    let counts = table.counts(&range);
    assert_eq!((counts.by_commit.get(&head).copied(), counts.boundary, counts.unmapped), (Some(1), 0, 3));
}
