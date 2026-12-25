//! The diff between two commits as a [`DiffIndex`]. Paths and statuses come from `git diff --raw -z` (never
//! unquoted from the patch text); hunks come from the patch, matched to the raw entries in order.

use std::fmt::Write as _;
use std::path::Path;
use std::thread;

use sha1::{Digest, Sha1};

use crate::change::is_sha;
use crate::git::{GitError, MB, RunOptions, run_git};
use crate::lockfiles::is_lockfile;
use crate::model::{DiffFile, DiffIndex, DiffLine, FileStatus, Hunk, Marker, Sha};

struct RawEntry {
    status: FileStatus,
    path: String,
    old_path: Option<String>,
    /// Raw status `T`: a file became a symlink or the reverse.
    typechange: bool,
}

struct PatchHunk<'a> {
    header: &'a str,
    old_start: u32,
    old_lines: u32,
    new_start: u32,
    new_lines: u32,
    section: &'a str,
    lines: Vec<DiffLine>,
    /// The body exactly as printed, `\ No newline at end of file` lines included.
    body: Vec<&'a str>,
}

struct PatchSection<'a> {
    header: &'a str,
    binary: bool,
    hunks: Vec<PatchHunk<'a>>,
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse_raw(raw_z: &[u8]) -> Vec<RawEntry> {
    let parts: Vec<&[u8]> = raw_z.split(|b| *b == 0).collect();
    let mut entries = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let meta = parts[i];
        if !meta.starts_with(b":") {
            i += 1;
            continue;
        }
        // ":100644 100644 <old> <new> M" or "... R100"; renames and copies carry two paths.
        let tail = meta.rsplit(|b| *b == b' ').next().unwrap_or(&[]);
        let letter = tail.first().copied().unwrap_or(0);
        let two_paths = letter == b'R' || letter == b'C';
        let first = parts.get(i + 1).copied();
        let second = if two_paths { parts.get(i + 2).copied() } else { None };
        i += if two_paths { 3 } else { 2 };
        let path = if two_paths { second } else { first };
        let (Some(path), Some(first)) = (path, first) else { break };
        let path = lossy(path);
        entries.push(match letter {
            b'R' => RawEntry { status: FileStatus::Renamed, path, old_path: Some(lossy(first)), typechange: false },
            b'A' | b'C' => RawEntry { status: FileStatus::Added, path, old_path: None, typechange: false },
            b'D' => RawEntry { status: FileStatus::Deleted, path, old_path: None, typechange: false },
            b'T' => RawEntry { status: FileStatus::Modified, path, old_path: None, typechange: true },
            _ => RawEntry { status: FileStatus::Modified, path, old_path: None, typechange: false },
        });
    }
    entries
}

/// A cursor over the header text, for `@@ -a[,b] +c[,d] @@[ section]`.
struct Cursor<'a>(&'a str);

impl<'a> Cursor<'a> {
    fn eat(&mut self, text: &str) -> Option<()> {
        self.0 = self.0.strip_prefix(text)?;
        Some(())
    }

    fn number(&mut self) -> Option<u32> {
        let end = self.0.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(self.0.len());
        let n = self.0[..end].parse().ok()?;
        self.0 = &self.0[end..];
        Some(n)
    }

    /// `a` or `a,b`; a missing count is one line.
    fn range(&mut self) -> Option<(u32, u32)> {
        let start = self.number()?;
        let count = if self.eat(",").is_some() { self.number()? } else { 1 };
        Some((start, count))
    }
}

struct Header<'a> {
    old: (u32, u32),
    new: (u32, u32),
    section: &'a str,
}

fn parse_hunk_header(line: &str) -> Option<Header<'_>> {
    let mut c = Cursor(line);
    c.eat("@@ -")?;
    let old = c.range()?;
    c.eat(" +")?;
    let new = c.range()?;
    c.eat(" @@")?;
    let section = if c.0.is_empty() { "" } else { c.0.strip_prefix(' ')? };
    Some(Header { old, new, section })
}

fn parse_patch(patch: &str) -> Vec<PatchSection<'_>> {
    let lines: Vec<&str> = patch.split('\n').collect();
    let mut sections: Vec<PatchSection<'_>> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("diff --git ") {
            sections.push(PatchSection { header: line, binary: false, hunks: Vec::new() });
            i += 1;
            continue;
        }
        let header = if line.starts_with("@@ ") && !sections.is_empty() { parse_hunk_header(line) } else { None };
        let (Some(header), Some(current)) = (header, sections.last_mut()) else {
            if let Some(current) = sections.last_mut()
                && (line.starts_with("Binary files ") || line == "GIT binary patch")
            {
                current.binary = true;
            }
            i += 1;
            continue;
        };

        let mut hunk = PatchHunk {
            header: line,
            old_start: header.old.0,
            old_lines: header.old.1,
            new_start: header.new.0,
            new_lines: header.new.1,
            section: header.section,
            lines: Vec::new(),
            body: Vec::new(),
        };
        // The body is read by the counts in the header, so a changed line whose text looks like a header
        // ("-diff --git …", "+@@ …") can never end the hunk early.
        let (mut old_left, mut new_left) = (i64::from(header.old.1), i64::from(header.new.1));
        let (mut old_no, mut new_no) = (header.old.0, header.new.0);
        i += 1;
        while i < lines.len() {
            let raw = lines[i];
            let marker = raw.as_bytes().first().copied();
            if marker == Some(b'\\') {
                if let Some(last) = hunk.lines.last_mut() {
                    last.no_eol = true;
                }
            } else if old_left <= 0 && new_left <= 0 {
                break;
            } else if marker == Some(b'+') {
                hunk.lines.push(DiffLine { marker: Marker::Add, text: raw[1..].to_string(), old_no: None, new_no: Some(new_no), no_eol: false });
                new_no += 1;
                new_left -= 1;
            } else if marker == Some(b'-') {
                hunk.lines.push(DiffLine { marker: Marker::Del, text: raw[1..].to_string(), old_no: Some(old_no), new_no: None, no_eol: false });
                old_no += 1;
                old_left -= 1;
            } else if marker == Some(b' ') || (raw.is_empty() && i < lines.len() - 1) {
                // An empty line is a blank context line printed under diff.suppressBlankEmpty.
                let text = raw.get(1..).unwrap_or("").to_string();
                hunk.lines.push(DiffLine { marker: Marker::Context, text, old_no: Some(old_no), new_no: Some(new_no), no_eol: false });
                old_no += 1;
                new_no += 1;
                old_left -= 1;
                new_left -= 1;
            } else {
                break;
            }
            hunk.body.push(raw);
            i += 1;
        }
        current.hunks.push(hunk);
    }
    sections
}

fn hunk_id(path: &str, header: &str, body: &[&str]) -> String {
    let mut sha = Sha1::new();
    sha.update(path.as_bytes());
    sha.update(b"\n");
    sha.update(header.as_bytes());
    sha.update(b"\n");
    for (n, line) in body.iter().enumerate() {
        if n > 0 {
            sha.update(b"\n");
        }
        sha.update(line.as_bytes());
    }
    let digest = sha.finalize();
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Builds the index from the output of the two commands in [`load`]. Pure. `patch` is the unified diff, `raw_z` the
/// `--raw -z` listing of the same comparison.
pub fn parse(patch: &str, raw_z: &[u8], base: &Sha, head: &Sha) -> DiffIndex {
    let entries = parse_raw(raw_z);
    let sections = parse_patch(patch);
    let mut files = Vec::with_capacity(entries.len());
    let mut next = 0;
    let mut ref_no = 0u32;
    for entry in entries {
        // One section per entry, in the same order. A type change (file to symlink) is the one case git prints as
        // two sections, a delete and a create, under the same "diff --git" line.
        let start = next;
        if next < sections.len() {
            next += 1;
            while next < sections.len() && sections[next].header == sections[start].header {
                next += 1;
            }
        }
        let own = &sections[start..next];
        let mut hunks = Vec::new();
        let (mut additions, mut deletions) = (0u32, 0u32);
        for section in own {
            for h in &section.hunks {
                ref_no += 1;
                for l in &h.lines {
                    match l.marker {
                        Marker::Add => additions += 1,
                        Marker::Del => deletions += 1,
                        Marker::Context => {}
                    }
                }
                hunks.push(Hunk {
                    id: hunk_id(&entry.path, h.header, &h.body),
                    ref_: format!("H{ref_no}"),
                    header: h.header.to_string(),
                    old_start: h.old_start,
                    old_lines: h.old_lines,
                    new_start: h.new_start,
                    new_lines: h.new_lines,
                    section: h.section.to_string(),
                    lines: h.lines.clone(),
                });
            }
        }
        files.push(DiffFile {
            is_lock: is_lockfile(&entry.path),
            binary: own.iter().any(|s| s.binary),
            typechange: entry.typechange,
            path: entry.path,
            old_path: entry.old_path,
            status: entry.status,
            additions,
            deletions,
            hunks,
        });
    }
    DiffIndex { base: base.clone(), head: head.clone(), files }
}

/// The arguments both `git diff` calls share, so the patch and the raw listing describe the same comparison.
const DIFF_COMMON: [&str; 4] = ["--no-color", "--no-ext-diff", "--no-textconv", "-M"];

/// The patch text of `base..head` and its [`DiffIndex`]. The text is returned so a second parser (the UI's) can be
/// fed exactly what this one saw. Needs two full commit ids.
pub fn load(repo: &Path, base: &Sha, head: &Sha) -> Result<(String, DiffIndex), GitError> {
    if !is_sha(base) || !is_sha(head) {
        return Err(GitError::bad_input("load needs two full commit ids"));
    }
    let mut patch_args: Vec<&str> = vec!["diff"];
    patch_args.extend(DIFF_COMMON);
    patch_args.extend(["--unified=3", "--inter-hunk-context=0", "--full-index", "--src-prefix=a/", "--dst-prefix=b/", "--no-relative", base, head, "--"]);
    let mut raw_args: Vec<&str> = vec!["diff", "--raw", "-z"];
    raw_args.extend(DIFF_COMMON);
    raw_args.extend(["--no-relative", base, head, "--"]);

    let (patch, raw) = thread::scope(|scope| {
        let patch = scope.spawn(|| run_git(&patch_args, RunOptions::new(repo).max_bytes(64 * MB)));
        let raw = run_git(&raw_args, RunOptions::new(repo).max_bytes(32 * MB));
        let patch = patch.join().unwrap_or_else(|_| Err(GitError::bad_input("the git diff thread panicked")));
        (patch, raw)
    });
    let (patch, raw) = (patch?, raw?);
    let patch = String::from_utf8_lossy(&patch.stdout).into_owned();
    let index = parse(&patch, &raw.stdout, base, head);
    Ok((patch, index))
}

/// Files whose hunks count toward coverage: not lock files, deleted files, binary files or files whose type changed.
pub fn is_countable(file: &DiffFile) -> bool {
    !file.is_lock && file.status != FileStatus::Deleted && !file.binary && !file.typechange
}
