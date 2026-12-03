//! A folder's entries for the tree, what git says of them, and the list of files the filter searches. All of it is read-only and runs on a worker (the
//! caller is `files::load`): a folder is read when it is opened and never before, and nothing here walks more than the one folder it is asked for, except
//! [`index`], which is asked for only once the filter is used and is capped.
//!
//! - **Ignored files** are what `git check-ignore` says of the folder's own entries (one process for the folder, the names on its standard input), so
//!   every rule of every `.gitignore`, the exclude file and the global one count; a folder that is not in a repository has none ignored. They are left
//!   out of the list unless the person turned "Show ignored files" on, and then they are listed dim.
//! - **Hidden files** are the ones whose name starts with a dot. `.git` itself is never listed.
//! - **Links** are listed and never entered: a link to a folder is a row of its own that is not a folder, so a loop of links cannot make a tree without end.
//! - **Nothing is statted** per entry: the kind comes with the directory read (`DirEntry::file_type`), so a folder of ten thousand names costs one read.

use super::safe;
use rundr_explain::git::{GitErrorCode, RunOptions, run_git};
use rundr_explain::worktree::{self, Letter};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The most entries of one folder the tree keeps; the rest are counted and said.
pub const LIST_CAP: usize = 100_000;
/// The most files the filter's index holds, and the deepest folder its walk goes where there is no git to ask.
pub const INDEX_CAP: usize = 200_000;
const WALK_DEPTH: usize = 12;
/// What a git question may take.
const GIT_WAIT: Duration = Duration::from_secs(20);

/// A link in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// What the link says it points at.
    pub target: String,
    /// Its end is a folder.
    pub dir: bool,
    /// Its end is outside the space's folder (opened only after a question).
    pub outside: bool,
    pub broken: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Link(Link),
    /// A socket, a device or a named pipe: listed, never opened.
    Special(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub ignored: bool,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        matches!(self.kind, Kind::Dir)
    }
}

/// One folder as the tree shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// The folder's own time when it was read, to see whether it changed.
    pub stamp: Option<SystemTime>,
    /// More entries than [`LIST_CAP`]: how many there are.
    pub cut: Option<usize>,
}

/// `dir/name`, or `name` at the top.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") }
}

/// The folder a path is in: `a/b` of `a/b/c.txt`, nothing of `c.txt`.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The last name of a path.
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The kind of an entry whose directory read said it is a link: where it points, whether that is a folder, and whether that is in the folder.
fn link(root_real: &Path, full: &Path) -> Link {
    let target = fs::read_link(full).map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
    match full.canonicalize() {
        Ok(real) => Link { target, dir: real.is_dir(), outside: !real.starts_with(root_real), broken: false },
        Err(_) => Link { target, dir: false, outside: false, broken: true },
    }
}

/// The names of `entries` (of the folder `rel`) that git ignores.
fn ignored_among(root: &Path, rel: &str, entries: &[Entry]) -> HashSet<String> {
    if entries.is_empty() {
        return HashSet::new();
    }
    let mut input = Vec::new();
    for e in entries {
        input.extend_from_slice(join(rel, &e.name).as_bytes());
        if e.is_dir() {
            input.push(b'/');
        }
        input.push(0);
    }
    let asked = run_git(&["check-ignore", "-z", "--stdin"], RunOptions::new(root).input(input).max_bytes(32 * 1024 * 1024).timeout(GIT_WAIT));
    let out = match asked {
        Ok(out) => out.stdout,
        // Exit 1 is "none of them"; anything else (not a repository, no git) is no knowledge of any.
        Err(e) if matches!(e.code, GitErrorCode::Exit(1)) => return HashSet::new(),
        Err(_) => return HashSet::new(),
    };
    out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).trim_end_matches('/').to_owned()).collect()
}

/// The entries of the folder `rel` under `root`, sorted (folders first, then by name as people count: `file2` before `file10`), with the hidden and the
/// ignored ones left out unless asked for.
pub fn list(root: &Path, rel: &str, show_hidden: bool, show_ignored: bool) -> Result<Listing, String> {
    let place = safe::resolve(root, rel).map_err(|r| r.words())?;
    let dir = place.real();
    if !dir.is_dir() {
        return Err("This is not a folder".to_owned());
    }
    let root_real = root.canonicalize().map_err(|e| e.to_string())?;
    let stamp = fs::metadata(dir).and_then(|m| m.modified()).ok();
    let mut entries = Vec::new();
    let mut seen = 0usize;
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" || (!show_hidden && name.starts_with('.')) {
            continue;
        }
        seen += 1;
        if entries.len() >= LIST_CAP {
            continue;
        }
        let Ok(ty) = item.file_type() else {
            seen -= 1;
            continue;
        };
        let kind = if ty.is_symlink() {
            Kind::Link(link(&root_real, &item.path()))
        } else if ty.is_dir() {
            Kind::Dir
        } else if let Some(what) = safe::special(ty) {
            Kind::Special(what)
        } else {
            Kind::File
        };
        entries.push(Entry { name, kind, ignored: false });
    }
    let cut = (seen > entries.len()).then_some(seen);
    let ignored = ignored_among(root, rel, &entries);
    for e in &mut entries {
        e.ignored = ignored.contains(&join(rel, &e.name));
    }
    if !show_ignored {
        entries.retain(|e| !e.ignored);
    }
    entries.sort_by(|a, b| b.is_dir().cmp(&a.is_dir()).then_with(|| rune_kit::natural_cmp(&a.name, &b.name)));
    Ok(Listing { entries, stamp, cut })
}

/// Whether the folder `rel` has changed since `listing` was read: its own time moved.
pub fn changed_since(root: &Path, rel: &str, listing: &Listing) -> bool {
    let Ok(place) = safe::resolve(root, rel) else { return true };
    fs::metadata(place.real()).and_then(|m| m.modified()).ok() != listing.stamp
}

/// What git says of the folder's changes: a letter for each changed path, and every folder that has a change somewhere under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    letters: HashMap<String, Letter>,
    /// Folders git lists as one entry because everything in them is untracked.
    untracked_dirs: Vec<String>,
    under: HashSet<String>,
}

impl Status {
    pub fn from(changed: Vec<worktree::Changed>) -> Status {
        let mut status = Status::default();
        for c in changed {
            let path = c.path.trim_end_matches('/').to_owned();
            if c.path.ends_with('/') {
                status.untracked_dirs.push(path.clone());
            }
            let mut up = parent(&path);
            while !up.is_empty() {
                status.under.insert(up.to_owned());
                up = parent(up);
            }
            status.letters.insert(path, c.letter);
        }
        status
    }

    /// The letter of a path: its own, or the untracked folder it is in.
    pub fn letter(&self, path: &str) -> Option<Letter> {
        if let Some(l) = self.letters.get(path) {
            return Some(*l);
        }
        self.untracked_dirs.iter().any(|d| path.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with('/'))).then_some(Letter::Untracked)
    }

    /// Whether a folder has a change under it (what a folder's row says in place of a letter).
    pub fn under(&self, dir: &str) -> bool {
        self.under.contains(dir)
    }
}

/// What git says of the folder, or nothing where it is not in a repository (or git is missing).
pub fn status(root: &Path) -> Status {
    worktree::status(root).map(Status::from).unwrap_or_default()
}

/// The files the filter searches: what git lists of the folder (tracked and untracked, not ignored), or where there is no repository a walk of the folder
/// that stops at [`INDEX_CAP`] files and [`WALK_DEPTH`] folders. Hidden files are out unless asked for. Relative paths, sorted.
pub fn index(root: &Path, show_hidden: bool) -> Vec<String> {
    let mut files: Vec<String> = match worktree::list_files(root) {
        Ok(all) => all.iter().cloned().collect(),
        Err(_) => walk(root),
    };
    if !show_hidden {
        files.retain(|f| !f.split('/').any(|part| part.starts_with('.')));
    }
    files.truncate(INDEX_CAP);
    files
}

/// A breadth-first walk of `root` with no links followed, `.git` skipped.
fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut level = vec![String::new()];
    for _ in 0..WALK_DEPTH {
        let mut next = Vec::new();
        for rel in level {
            let Ok(read) = fs::read_dir(if rel.is_empty() { root.to_path_buf() } else { root.join(&rel) }) else { continue };
            for item in read.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                if name == ".git" {
                    continue;
                }
                let Ok(ty) = item.file_type() else { continue };
                let path = join(&rel, &name);
                if ty.is_dir() {
                    next.push(path);
                } else if ty.is_file() {
                    out.push(path);
                    if out.len() >= INDEX_CAP {
                        out.sort();
                        return out;
                    }
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_testkit::tmp::Tmp;
    use rundr_explain::worktree::Changed;

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git").args(args).current_dir(dir).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").output().expect("git").status.success();
        assert!(ok, "git {args:?}");
    }

    fn names(l: &Listing) -> Vec<&str> {
        l.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn a_folder_lists_folders_first_then_names_as_people_count_and_leaves_out_git_and_the_dotfiles() {
        let t = Tmp::new("files-list");
        for d in ["zeta", "alpha", ".hidden", ".git"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        for f in ["file10.txt", "file2.txt", "File1.txt", ".env", "b.md"] {
            fs::write(t.join(f), "x").unwrap();
        }
        let plain = list(&t, "", false, false).unwrap();
        assert_eq!(names(&plain), ["alpha", "zeta", "b.md", "File1.txt", "file2.txt", "file10.txt"]);
        let all = list(&t, "", true, false).unwrap();
        assert_eq!(names(&all), [".hidden", "alpha", "zeta", ".env", "b.md", "File1.txt", "file2.txt", "file10.txt"], ".git never");
        assert!(all.stamp.is_some() && !changed_since(&t, "", &all));
        assert_eq!(list(&t, "nope", false, false), Err("This file is gone".to_owned()));
        assert!(list(&t, "b.md", false, false).is_err(), "a file is not a folder");
    }

    #[test]
    fn ignored_entries_are_what_git_says_and_come_back_flagged_when_they_are_asked_for() {
        let t = Tmp::new("files-ignored");
        git(&t, &["init", "-q"]);
        fs::write(t.join(".gitignore"), "*.log\ntarget/\n/build\n").unwrap();
        fs::create_dir_all(t.join("target")).unwrap();
        fs::create_dir_all(t.join("src")).unwrap();
        fs::write(t.join("a.log"), "x").unwrap();
        fs::write(t.join("keep.txt"), "x").unwrap();
        fs::write(t.join("build"), "x").unwrap();
        fs::write(t.join("src/inner.log"), "x").unwrap();
        fs::write(t.join("src/inner.rs"), "x").unwrap();
        let shown = list(&t, "", true, false).unwrap();
        assert_eq!(names(&shown), ["src", ".gitignore", "keep.txt"]);
        let all = list(&t, "", true, true).unwrap();
        let flagged: Vec<(&str, bool)> = all.entries.iter().map(|e| (e.name.as_str(), e.ignored)).collect();
        assert_eq!(flagged, [("src", false), ("target", true), (".gitignore", false), ("a.log", true), ("build", true), ("keep.txt", false)]);
        // The rules apply inside folders too, with the folder's own path.
        assert_eq!(names(&list(&t, "src", true, false).unwrap()), ["inner.rs"]);
        // Not a repository: nothing is ignored.
        let plain = Tmp::new("files-not-a-repo");
        fs::write(plain.join("a.log"), "x").unwrap();
        assert_eq!(names(&list(&plain, "", true, false).unwrap()), ["a.log"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_listed_with_where_they_go_and_never_entered_and_a_socket_is_listed_as_what_it_is() {
        let t = Tmp::new("files-links");
        let root = t.join("root");
        fs::create_dir_all(root.join("dir")).unwrap();
        fs::create_dir_all(t.join("elsewhere")).unwrap();
        fs::write(t.join("elsewhere/x.txt"), "x").unwrap();
        fs::write(root.join("dir/in.txt"), "x").unwrap();
        std::os::unix::fs::symlink(root.join("dir"), root.join("to-dir")).unwrap();
        std::os::unix::fs::symlink(t.join("elsewhere/x.txt"), root.join("out.txt")).unwrap();
        std::os::unix::fs::symlink(root.join("missing"), root.join("broken")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("dir/loop")).unwrap();
        let _sock = std::os::unix::net::UnixListener::bind(root.join("s.sock")).unwrap();
        let l = list(&root, "", false, false).unwrap();
        let kind = |n: &str| l.entries.iter().find(|e| e.name == n).map(|e| e.kind.clone()).unwrap();
        assert!(matches!(kind("to-dir"), Kind::Link(Link { dir: true, outside: false, broken: false, .. })));
        assert!(matches!(kind("out.txt"), Kind::Link(Link { dir: false, outside: true, .. })));
        assert!(matches!(kind("broken"), Kind::Link(Link { broken: true, .. })));
        assert_eq!(kind("s.sock"), Kind::Special("a socket"));
        assert!(!l.entries.iter().find(|e| e.name == "to-dir").unwrap().is_dir(), "a link to a folder is not a folder: it is not entered");
        // The folder with a link to its own parent lists once.
        assert_eq!(names(&list(&root, "dir", false, false).unwrap()), ["in.txt", "loop"]);
    }

    #[test]
    fn status_says_a_letter_per_path_and_every_folder_with_a_change_under_it() {
        let status = Status::from(vec![
            Changed { path: "src/a/b.rs".into(), letter: Letter::Modified },
            Changed { path: "docs/".into(), letter: Letter::Untracked },
            Changed { path: "gone.txt".into(), letter: Letter::Deleted },
        ]);
        assert_eq!(status.letter("src/a/b.rs"), Some(Letter::Modified));
        assert_eq!(status.letter("gone.txt"), Some(Letter::Deleted));
        assert_eq!(status.letter("docs/readme.md"), Some(Letter::Untracked), "in an untracked folder");
        assert_eq!(status.letter("docs2/readme.md"), None, "a folder with the same start is another");
        assert!(status.under("src") && status.under("src/a") && !status.under("docs2") && !status.under("src/a/b.rs"));
    }

    #[test]
    fn the_index_is_what_git_lists_and_a_walk_where_there_is_no_git() {
        let t = Tmp::new("files-index");
        git(&t, &["init", "-q"]);
        fs::write(t.join(".gitignore"), "*.log\n").unwrap();
        fs::create_dir_all(t.join("a/b")).unwrap();
        fs::create_dir_all(t.join(".hid")).unwrap();
        for f in ["a/b/c.rs", "a/x.log", "top.md", ".hid/y.txt"] {
            fs::write(t.join(f), "x").unwrap();
        }
        assert_eq!(index(&t, false), ["a/b/c.rs", "top.md"]);
        assert_eq!(index(&t, true), [".gitignore", ".hid/y.txt", "a/b/c.rs", "top.md"]);
        let plain = Tmp::new("files-index-plain");
        fs::create_dir_all(plain.join("p/q")).unwrap();
        fs::create_dir_all(plain.join(".git")).unwrap();
        fs::write(plain.join("p/q/z.txt"), "x").unwrap();
        fs::write(plain.join(".git/config"), "x").unwrap();
        assert_eq!(index(&plain, true), ["p/q/z.txt"]);
    }
}
