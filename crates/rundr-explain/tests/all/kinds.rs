//! What kind of file each changed file is: the table of rules, the person's own rules before them, and the breakdown by kind.
use crate::common;

use std::collections::BTreeSet;

use common::{commit_all, git, make_repo, write};
use rundr_explain::coverage::{Excluded, summarize};
use rundr_explain::kinds::{Breakdown, Kind, KindRule, KindTally, breakdown, builtin, classify, kinds_of};
use rundr_explain::model::{CoverageFile, HunkCoverage};
use rundr_git::model::{DiffFile, DiffIndex, DiffLine, FileStatus, Hunk, Marker};

use Kind::{Config, Docs, Generated, Source, Tests};

const TABLE: &[(&str, Kind)] = &[
    // Source, in many languages and places.
    ("src/main.rs", Source),
    ("crates/rundr-explain/src/kinds.rs", Source),
    ("app/src/change/mod.rs", Source),
    ("lib/parser.py", Source),
    ("pkg/server/handler.go", Source),
    ("src/components/Button.tsx", Source),
    ("src/index.js", Source),
    ("Sources/App/main.swift", Source),
    ("app/models/user.rb", Source),
    ("include/vec.h", Source),
    ("src/Main.java", Source),
    ("lib/main.dart", Source),
    ("scripts/deploy.sh", Source),
    ("src/locales/deep/en.json", Source),
    ("requirements.txt", Source),
    ("src/testing_utils.rs", Source),
    ("src/contest.py", Source),
    ("src/protocol.rs", Source),
    ("src/specification.md.rs", Source),
    // Tests: folders, at any depth.
    ("tests/change.rs", Tests),
    ("test/helper.js", Tests),
    ("src/__tests__/button.js", Tests),
    ("spec/models/user_spec.rb", Tests),
    ("e2e/login.ts", Tests),
    ("app/tests/fixtures/data.txt", Tests),
    ("pkg/testdata/golden.json", Tests),
    ("crates/x/tests/common/mod.rs", Tests),
    ("src/snapshots/view.txt", Tests),
    // Tests: names.
    ("pkg/server/handler_test.go", Tests),
    ("src/parser_tests.rs", Tests),
    ("src/button.test.tsx", Tests),
    ("src/button.spec.ts", Tests),
    ("lib/test_parser.py", Tests),
    ("app/models/user_spec.rb", Tests),
    ("conftest.py", Tests),
    ("pkg/conftest.py", Tests),
    ("src/a.b_test.c", Tests),
    // Generated: lockfiles, names, folders.
    ("Cargo.lock", Generated),
    ("crates/x/Cargo.lock", Generated),
    ("package-lock.json", Generated),
    ("yarn.lock", Generated),
    ("go.sum", Generated),
    ("src/__snapshots__/a.test.js.snap", Generated),
    ("tests/view.snap", Generated),
    ("public/app.min.js", Generated),
    ("public/app.min.css", Generated),
    ("api/service.pb.go", Generated),
    ("api/service_pb2.py", Generated),
    ("lib/model.g.dart", Generated),
    ("src/schema.generated.ts", Generated),
    ("dist/bundle.js", Generated),
    ("packages/a/dist/index.js", Generated),
    ("build/out.o", Generated),
    ("vendor/github.com/x/y.go", Generated),
    ("node_modules/left-pad/index.js", Generated),
    ("target/debug/app", Generated),
    ("crates/x/target/release/x", Generated),
    ("vendor/lib/tests/a_test.go", Generated),
    // Docs.
    ("README.md", Docs),
    ("docs/design-system.md", Docs),
    ("docs/diagram.png", Docs),
    ("doc/guide.html", Docs),
    ("CHANGELOG", Docs),
    ("CHANGELOG.md", Docs),
    ("LICENSE", Docs),
    ("LICENSE-MIT", Docs),
    ("notes/ideas.mdx", Docs),
    ("manual/intro.rst", Docs),
    ("wiki/home.txt", Docs),
    ("guides/start.txt", Docs),
    (".github/PULL_REQUEST_TEMPLATE.md", Docs),
    // Config.
    (".gitignore", Config),
    (".eslintrc.js", Config),
    ("Cargo.toml", Config),
    ("crates/x/Cargo.toml", Config),
    ("config.yml", Config),
    ("deploy/stack.yaml", Config),
    ("package.json", Config),
    ("packages/a/package.json", Config),
    (".vscode/settings.json", Config),
    (".github/workflows/ci.yml", Config),
    (".gitlab/ci/build.sh", Config),
    ("Dockerfile", Config),
    ("Dockerfile.dev", Config),
    ("Makefile", Config),
    (".circleci/config.yml", Config),
    // Case does not matter for the built-in rules.
    ("Tests/Foo.PY", Tests),
    ("SRC/__TESTS__/A.JS", Tests),
    ("src/Button.TEST.tsx", Tests),
    ("SRC/Button.SPEC.TS", Tests),
    ("DOCS/Guide.TXT", Docs),
    ("Readme.MD", Docs),
    ("README", Docs),
    ("makefile", Config),
    ("DOCKERFILE", Config),
    ("Dist/App.JS", Generated),
    ("PUBLIC/APP.MIN.JS", Generated),
    // Where two rules could apply, the earlier wins: generated, then tests, then docs, then config.
    ("tests/README.md", Tests),
    ("docs/tests/howto.md", Tests),
    ("tests/.gitignore", Tests),
    ("docs/config.yml", Docs),
    ("tests/fixtures/data.min.js", Generated),
    ("build/test/a_test.rs", Generated),
    ("a/b/c/d/e/f.json", Source),
];

#[test]
fn every_path_of_the_table_is_of_one_kind() {
    assert!(TABLE.len() >= 60, "{} paths", TABLE.len());
    let wrong: Vec<String> = TABLE.iter().filter(|(path, kind)| builtin(path, false) != *kind).map(|(path, kind)| format!("{path}: wanted {kind:?}, got {:?}", builtin(path, false))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let every: BTreeSet<Kind> = TABLE.iter().map(|(_, kind)| *kind).collect();
    assert_eq!(every.len(), Kind::ALL.len(), "the table has every kind");
}

#[test]
fn a_file_git_marks_linguist_generated_is_generated_whatever_its_name() {
    assert_eq!(builtin("src/a.rs", true), Generated);
    assert_eq!(builtin("tests/a.rs", true), Generated);
    assert_eq!(classify("src/a.rs", &[], true), Generated);
    assert_eq!(classify("src/a.rs", &[], false), Source);
}

fn rule(glob: &str, kind: Kind) -> KindRule {
    KindRule { glob: glob.into(), kind }
}

#[test]
fn the_persons_own_rules_come_first_and_the_first_that_matches_wins() {
    let rules = vec![rule("src/legacy/**", Generated), rule("*.snap", Source), rule("**/fixtures/*.md", Docs), rule("tests/", Source), rule("*.md", Tests), rule("/Makefile", Source)];
    // Before every built-in rule: a test folder, a snapshot and a README are what the person said.
    assert_eq!(classify("src/legacy/a/b.rs", &rules, false), Generated);
    assert_eq!(classify("tests/a.snap", &rules, false), Source, "the person's `*.snap` is before the generated rule");
    assert_eq!(classify("tests/fixtures/a.md", &rules, false), Docs, "first match wins over the later `tests/`");
    assert_eq!(classify("tests/a/b.rs", &rules, false), Source, "a folder from the root");
    assert_eq!(classify("README.md", &rules, false), Tests);
    assert_eq!(classify("Makefile", &rules, false), Source);
    assert_eq!(classify("sub/Makefile", &rules, false), Config, "`/Makefile` is the root's only");
    // A path no rule names falls to the built-in rules; a person's glob is case-sensitive.
    assert_eq!(classify("src/a.rs", &rules, false), Source);
    // The built-in rules ignore case; a person's glob does not.
    assert_eq!(classify("a/b.SNAP", &rules, false), Generated, "`*.snap` of the person's is case-sensitive, so the built-in rule decides");
    assert_eq!(classify("a/b.snap", &[rule("*.snap", Docs)], false), Docs);
    assert_eq!(classify("Cargo.lock", &[rule("Cargo.lock", Tests)], false), Tests, "even a lockfile");
    // A rule with no glob matches nothing.
    assert_eq!(classify("src/a.rs", &[rule("", Tests)], false), Source);
}

#[test]
fn the_rules_are_a_setting_the_words_of_which_are_the_kinds() {
    let text = r#"[{"glob": "gen/**", "kind": "generated"}, {"glob": "*.md", "kind": "docs"}]"#;
    let rules: Vec<KindRule> = serde_json::from_str(text).expect("rules");
    assert_eq!(rules, vec![rule("gen/**", Generated), rule("*.md", Docs)]);
    assert!(serde_json::from_str::<Vec<KindRule>>(r#"[{"glob": "a", "kind": "other"}]"#).is_err(), "a kind that is not one is refused");
    for kind in Kind::ALL {
        assert_eq!(Kind::parse(kind.word()), Some(kind));
    }
    assert_eq!(Kind::parse("Tests"), None);
}

#[test]
fn git_check_attr_says_which_files_are_linguist_generated_and_writes_nothing() {
    let repo = make_repo();
    write(&repo.path, ".gitattributes", "*.gen linguist-generated\nkeep.gen -linguist-generated\nsrc/** linguist-generated=false\n");
    write(&repo.path, "a.gen", "a\n");
    write(&repo.path, "keep.gen", "k\n");
    write(&repo.path, "src/b.gen", "b\n");
    write(&repo.path, "plain.rs", "p\n");
    commit_all(&repo.path, "base");
    let before = git(&repo.path, &["--no-optional-locks", "status", "--porcelain=v2"]);
    let found = rundr_git::attrs::generated(&repo.path, &["a.gen", "keep.gen", "src/b.gen", "plain.rs", "a\nb"]);
    assert_eq!(found.into_iter().collect::<Vec<_>>(), vec!["a.gen".to_owned()]);
    assert!(rundr_git::attrs::generated(&repo.path, &[]).is_empty());
    assert_eq!(git(&repo.path, &["--no-optional-locks", "status", "--porcelain=v2"]), before);
    assert!(rundr_git::attrs::generated(&repo.path.join("missing"), &["a.gen"]).is_empty(), "git cannot say: none");
}

fn hunk(id: &str, lines: &[(Marker, u32)]) -> Hunk {
    let lines: Vec<DiffLine> = lines.iter().map(|(marker, no)| DiffLine { marker: *marker, text: format!("l{no}"), old_no: (*marker != Marker::Add).then_some(*no), new_no: (*marker != Marker::Del).then_some(*no), no_eol: false }).collect();
    Hunk { id: id.into(), ref_: "H1".into(), header: "@@".into(), old_start: 1, old_lines: 1, new_start: 1, new_lines: 1, section: String::new(), lines }
}

fn file(path: &str, status: FileStatus, hunks: Vec<Hunk>) -> DiffFile {
    let count = |m: Marker| hunks.iter().flat_map(|h| &h.lines).filter(|l| l.marker == m).count() as u32;
    DiffFile { path: path.into(), old_path: None, status, binary: false, is_lock: rundr_git::lockfiles::is_lockfile(path), typechange: false, additions: count(Marker::Add), deletions: count(Marker::Del), hunks }
}

#[test]
fn the_breakdown_counts_files_lines_and_the_lines_seen_by_kind_and_a_lockfile_has_none_that_count() {
    use Marker::{Add, Del};
    let diff = DiffIndex {
        base: "a".repeat(40),
        head: "b".repeat(40),
        files: vec![
            file("src/a.rs", FileStatus::Modified, vec![hunk("s1", &[(Add, 1), (Add, 2), (Del, 3)])]),
            file("src/b.rs", FileStatus::Modified, vec![hunk("s2", &[(Add, 1)])]),
            file("tests/a.rs", FileStatus::Added, vec![hunk("t1", &[(Add, 1), (Add, 2), (Add, 3), (Add, 4)])]),
            file("Cargo.lock", FileStatus::Modified, vec![hunk("g1", &[(Add, 1), (Add, 2), (Del, 3)])]),
            file("dist/app.min.js", FileStatus::Added, vec![hunk("g2", &[(Add, 1), (Add, 2)])]),
            file("README.md", FileStatus::Modified, vec![hunk("d1", &[(Del, 1)])]),
        ],
    };
    let kinds = kinds_of(&diff, &[], &BTreeSet::new());
    assert_eq!(kinds, vec![Source, Source, Tests, Generated, Generated, Docs]);
    let mut coverage = CoverageFile::default();
    coverage.hunks.insert("s1".into(), HunkCoverage { seen: vec![0, 1], ..Default::default() });
    coverage.hunks.insert("t1".into(), HunkCoverage { marked: true, ..Default::default() });
    coverage.hunks.insert("g2".into(), HunkCoverage { seen: vec![0], ..Default::default() });
    let summary = summarize(&diff, &coverage, &Excluded::new());
    let by = breakdown(&diff, &kinds, &summary);
    let tally = |files, additions, deletions, seen, total| KindTally { files, additions, deletions, seen, total };
    assert_eq!(
        by,
        Breakdown {
            rows: vec![
                (Source, tally(2, 3, 1, 2, 4)),
                (Tests, tally(1, 4, 0, 4, 4)),
                // The lockfile's 3 changed lines are in the files' figures and in no total; the other generated file counts.
                (Generated, tally(2, 4, 1, 1, 2)),
                (Docs, tally(1, 0, 1, 0, 1)),
            ],
            total: tally(6, 11, 3, 7, 11),
        }
    );
    // The total row is what the header's figure says.
    assert_eq!((by.total.seen, by.total.total), (summary.total.lines_seen, summary.total.lines_total));
    // A kind with no file has no row.
    assert!(!by.rows.iter().any(|(k, _)| *k == Config));
    assert_eq!(breakdown(&DiffIndex { base: String::new(), head: String::new(), files: vec![] }, &[], &summarize(&diff, &coverage, &Excluded::new())), Breakdown::default());
}

#[test]
fn the_kinds_of_a_diff_take_the_rules_and_the_generated_files_git_named() {
    let diff = DiffIndex { base: String::new(), head: String::new(), files: vec![file("a.gen", FileStatus::Added, vec![]), file("src/x.rs", FileStatus::Added, vec![]), file("docs/y.rs", FileStatus::Added, vec![])] };
    let generated: BTreeSet<String> = ["a.gen".to_owned()].into_iter().collect();
    assert_eq!(kinds_of(&diff, &[rule("docs/", Source)], &generated), vec![Generated, Source, Source]);
}
