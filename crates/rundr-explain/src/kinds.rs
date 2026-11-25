//! What kind of file a changed file is, for hiding test files, for the breakdown of a change by kind and for the walkthrough prompt's file
//! table. Every path is in exactly one [`Kind`]; the rules are pure, in this order, and the first that matches wins:
//!
//! 1. the person's own rules (`settings.json`'s `change_kinds`, [`KindRule`], first match wins);
//! 2. `generated`: lockfiles, `*.snap`, `*.min.js`, `*.min.css`, `*.pb.go`, `*_pb2.py`, `*.g.dart`, `*.generated.*`, anything under a `dist`, `build`,
//!    `vendor`, `node_modules` or `target` folder (at any depth), and the files git marks `linguist-generated` (`git check-attr`, see
//!    [`generated_by_attrs`], handed to [`classify`] as a flag);
//! 3. `tests`: a folder named `test`, `tests`, `__tests__`, `spec`, `e2e`, `fixtures`, `testdata` or `snapshots` anywhere above the file, or a file
//!    named `*_test.*`, `*_tests.*`, `*.test.*`, `*.spec.*`, `test_*.py`, `*_spec.rb` or `conftest.py`;
//! 4. `docs`: `*.md`, `*.mdx`, `*.rst`, `README*`, `LICENSE*`, `CHANGELOG*`, anything under `docs`, `doc` or `documentation`, and `*.txt` under a
//!    folder that is about documents (`guide`, `guides`, `wiki`, `manual`, `manuals`);
//! 5. `config`: dotfiles, `*.toml`, `*.yml`, `*.yaml`, `*.json` at most two folders deep, anything under a CI folder (`.github`, `.gitlab`,
//!    `.circleci`, `.buildkite`, `.woodpecker`, `.azure-pipelines`), `Dockerfile*` and `Makefile`;
//! 6. otherwise `source`.
//!
//! Names and folders are compared without regard to case (`Tests/Foo.TEST.ts` is a test); the person's own globs are case-sensitive. Generated comes
//! before tests because a snapshot or a vendored test is written by a tool, not by a person; nothing here changes what counts toward coverage (that is
//! `coverage::is_countable`: lockfiles out, other generated files in).

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::coverage::Summary;
use crate::git::{RunOptions, run_git};
use crate::lockfiles::is_lockfile;
use crate::model::DiffIndex;

/// What a changed file is. One per file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Source,
    Tests,
    Generated,
    Docs,
    Config,
}

impl Kind {
    /// The order rows and chips are listed in.
    pub const ALL: [Kind; 5] = [Kind::Source, Kind::Tests, Kind::Generated, Kind::Docs, Kind::Config];

    /// The word of the setting and of the prompt (`tests`).
    pub fn word(self) -> &'static str {
        match self {
            Kind::Source => "source",
            Kind::Tests => "tests",
            Kind::Generated => "generated",
            Kind::Docs => "docs",
            Kind::Config => "config",
        }
    }

    /// The label a person reads (`Tests`).
    pub fn label(self) -> &'static str {
        match self {
            Kind::Source => "Source",
            Kind::Tests => "Tests",
            Kind::Generated => "Generated",
            Kind::Docs => "Docs",
            Kind::Config => "Config",
        }
    }

    pub fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word() == word)
    }
}

/// One of the person's own rules: files whose path matches `glob` are of `kind`. A glob with no `/` matches a file's name at any depth
/// (`*.snap`), one with a `/` matches the whole path from the repository's root (`docs/**/*.txt`); `*` is any run of characters inside one name,
/// `**` any run across folders (`**/` also no folder at all), `?` one character; a glob that ends in `/` is every file under that folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindRule {
    pub glob: String,
    pub kind: Kind,
}

/// Whether `glob` matches the whole of `text` (`*` and `?` stop at `/`, `**` does not). Pure.
pub fn glob_match(glob: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (glob.chars().collect(), text.chars().collect());
    matches_from(&p, &t)
}

fn matches_from(p: &[char], t: &[char]) -> bool {
    match p.first() {
        None => t.is_empty(),
        Some('*') if p.get(1) == Some(&'*') => {
            let rest = &p[2..];
            if rest.first() == Some(&'/') {
                let rest = &rest[1..];
                matches_from(rest, t) || t.iter().enumerate().any(|(i, c)| *c == '/' && matches_from(rest, &t[i + 1..]))
            } else {
                (0..=t.len()).any(|i| matches_from(rest, &t[i..]))
            }
        }
        Some('*') => {
            let rest = &p[1..];
            for i in 0..=t.len() {
                if matches_from(rest, &t[i..]) {
                    return true;
                }
                if t.get(i) == Some(&'/') || i == t.len() {
                    break;
                }
            }
            false
        }
        Some('?') => t.first().is_some_and(|c| *c != '/') && matches_from(&p[1..], &t[1..]),
        Some(c) => t.first() == Some(c) && matches_from(&p[1..], &t[1..]),
    }
}

/// Whether one of the person's rules' globs names `path` (see [`KindRule`]).
fn rule_matches(glob: &str, path: &str) -> bool {
    let glob = glob.trim();
    if glob.is_empty() {
        return false;
    }
    let rooted = glob.strip_prefix('/');
    let glob = rooted.unwrap_or(glob);
    let glob = match glob.strip_suffix('/') {
        Some(dir) => format!("{dir}/**"),
        None => glob.to_owned(),
    };
    if rooted.is_some() || glob.contains('/') { glob_match(&glob, path) } else { glob_match(&glob, path.rsplit('/').next().unwrap_or(path)) }
}

const GENERATED_DIRS: [&str; 5] = ["dist", "build", "vendor", "node_modules", "target"];
const GENERATED_NAMES: [&str; 7] = ["*.snap", "*.min.js", "*.min.css", "*.pb.go", "*_pb2.py", "*.g.dart", "*.generated.*"];
const TEST_DIRS: [&str; 8] = ["test", "tests", "__tests__", "spec", "e2e", "fixtures", "testdata", "snapshots"];
const TEST_NAMES: [&str; 7] = ["*_test.*", "*_tests.*", "*.test.*", "*.spec.*", "test_*.py", "*_spec.rb", "conftest.py"];
const DOC_DIRS: [&str; 3] = ["docs", "doc", "documentation"];
const DOC_TEXT_DIRS: [&str; 5] = ["guide", "guides", "wiki", "manual", "manuals"];
const DOC_NAMES: [&str; 3] = ["*.md", "*.mdx", "*.rst"];
const CI_DIRS: [&str; 6] = [".github", ".gitlab", ".circleci", ".buildkite", ".woodpecker", ".azure-pipelines"];
/// A `*.json` file this many folders deep or less is configuration.
const JSON_DEPTH: usize = 2;

/// The built-in rules. `generated_attr`: git marks the file `linguist-generated`.
pub fn builtin(path: &str, generated_attr: bool) -> Kind {
    let lower = path.to_lowercase();
    let mut parts: Vec<&str> = lower.split('/').collect();
    let name = parts.pop().unwrap_or("");
    let in_dir = |dirs: &[&str]| parts.iter().any(|d| dirs.contains(d));
    let named = |globs: &[&str]| globs.iter().any(|g| glob_match(g, name));
    if generated_attr || is_lockfile(path) || named(&GENERATED_NAMES) || in_dir(&GENERATED_DIRS) {
        return Kind::Generated;
    }
    if in_dir(&TEST_DIRS) || named(&TEST_NAMES) {
        return Kind::Tests;
    }
    if in_dir(&DOC_DIRS) || named(&DOC_NAMES) || name.starts_with("readme") || name.starts_with("license") || name.starts_with("changelog") || (name.ends_with(".txt") && in_dir(&DOC_TEXT_DIRS)) {
        return Kind::Docs;
    }
    if name.starts_with('.') || named(&["*.toml", "*.yml", "*.yaml"]) || (name.ends_with(".json") && parts.len() <= JSON_DEPTH) || in_dir(&CI_DIRS) || name.starts_with("dockerfile") || name == "makefile" {
        return Kind::Config;
    }
    Kind::Source
}

/// The kind of `path`: the first of `rules` that matches, else the built-in rules. `generated_attr`: git marks the file `linguist-generated`.
pub fn classify(path: &str, rules: &[KindRule], generated_attr: bool) -> Kind {
    rules.iter().find(|r| rule_matches(&r.glob, path)).map_or_else(|| builtin(path, generated_attr), |r| r.kind)
}

/// The kind of each file of `diff`, in its order.
pub fn kinds_of(diff: &DiffIndex, rules: &[KindRule], generated: &BTreeSet<String>) -> Vec<Kind> {
    diff.files.iter().map(|f| classify(&f.path, rules, generated.contains(&f.path))).collect()
}

/// The paths of `paths` that git marks `linguist-generated` (`git check-attr`, which reads the attribute files and writes nothing); none when git
/// cannot say. The working tree's `.gitattributes` files are the ones consulted, for a commit's files too.
pub fn generated_by_attrs(repo: &Path, paths: &[&str]) -> BTreeSet<String> {
    if paths.is_empty() {
        return BTreeSet::new();
    }
    let mut input = Vec::new();
    for p in paths.iter().filter(|p| !p.contains('\0')) {
        input.extend_from_slice(p.as_bytes());
        input.push(0);
    }
    let Ok(out) = run_git(&["check-attr", "-z", "--stdin", "linguist-generated"], RunOptions::new(repo).input(input)) else { return BTreeSet::new() };
    // `<path> NUL <attribute> NUL <value> NUL` per path; the value is `set` or `true` for a file that is generated.
    let fields: Vec<&[u8]> = out.stdout.split(|b| *b == 0).collect();
    fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|c| matches!(c[2], b"set" | b"true"))
        .map(|c| String::from_utf8_lossy(c[0]).into_owned())
        .collect()
}

/// A row of [`breakdown`]: the files of a kind, their lines, and how many of the lines that count are seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindTally {
    pub files: u32,
    pub additions: u32,
    pub deletions: u32,
    pub seen: u32,
    pub total: u32,
}

impl KindTally {
    fn add(&mut self, other: &KindTally) {
        self.files += other.files;
        self.additions += other.additions;
        self.deletions += other.deletions;
        self.seen += other.seen;
        self.total += other.total;
    }
}

/// The change by kind: a row for each kind that has a file (in [`Kind::ALL`] order) and the total.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub rows: Vec<(Kind, KindTally)>,
    pub total: KindTally,
}

/// The files and changed lines of each kind, and the lines of each that count and are seen (`summary`, the coverage's own: a lockfile, a deleted file
/// and a binary file have no line that counts, whatever their kind). `kinds` is [`kinds_of`] of `diff`. Hiding test files changes none of it.
pub fn breakdown(diff: &DiffIndex, kinds: &[Kind], summary: &Summary) -> Breakdown {
    let mut by: Vec<KindTally> = vec![KindTally::default(); Kind::ALL.len()];
    for (file, kind) in diff.files.iter().zip(kinds) {
        let at = Kind::ALL.iter().position(|k| k == kind).unwrap_or(0);
        let lines = summary.files.get(&file.path).copied().unwrap_or_default();
        by[at].add(&KindTally { files: 1, additions: file.additions, deletions: file.deletions, seen: lines.lines_seen, total: lines.lines_total });
    }
    let mut out = Breakdown::default();
    for (kind, tally) in Kind::ALL.into_iter().zip(by) {
        if tally.files > 0 {
            out.total.add(&tally);
            out.rows.push((kind, tally));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_stop_at_slashes_except_for_double_stars() {
        assert!(glob_match("*.rs", "a.rs"));
        assert!(!glob_match("*.rs", "src/a.rs"));
        assert!(glob_match("**/*.rs", "src/a.rs"));
        assert!(glob_match("**/*.rs", "a.rs"));
        assert!(glob_match("src/**", "src/a/b.rs"));
        assert!(glob_match("src/**/b.rs", "src/b.rs"));
        assert!(glob_match("src/**/b.rs", "src/x/y/b.rs"));
        assert!(!glob_match("src/*/b.rs", "src/x/y/b.rs"));
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "a/c"));
        assert!(glob_match("", ""));
        assert!(!glob_match("", "a"));
    }

    #[test]
    fn a_rule_without_a_slash_names_a_file_at_any_depth_and_one_with_a_slash_the_whole_path() {
        assert!(rule_matches("*.snap", "a/b/c.snap"));
        assert!(rule_matches("docs/**/*.txt", "docs/a/b.txt"));
        assert!(!rule_matches("docs/*.txt", "docs/a/b.txt"));
        assert!(rule_matches("/Makefile", "Makefile"));
        assert!(!rule_matches("/Makefile", "sub/Makefile"));
        assert!(rule_matches("legacy/", "legacy/a/b.c"));
        assert!(!rule_matches("legacy/", "src/legacy/a.c"), "a folder named from the root");
        assert!(!rule_matches("  ", "a"));
    }
}
