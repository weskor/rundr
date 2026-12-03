//! The whole text of a changed file on each side, which opening the unchanged lines between hunks needs and a patch
//! does not carry, and the file the kit's [`DiffState`](rune_kit::diff::DiffState) expands once it has them.
//!
//! The kit can expand a file only when it holds both texts, and it takes them from two places: a diff it computed
//! from the texts (whose hunks are its own Myers ones, not git's), or [`FileDiff::fold`] over a patch whose one hunk
//! holds the whole file. [`opened`] makes the second: it writes the file's hunks into the unchanged lines between them
//! (taken from the new text), parses that as one hunk, folds it again with three lines of context, and checks that
//! git's hunks came back exactly. So the file keeps git's hunks, their signatures and ids (the index and coverage
//! stay true to what is on screen) and only gains its texts.

use rundr_explain::model::Sha;
use rundr_explain::find::{self, GrepMatch, GrepOptions, GrepResult};
use rundr_explain::search;
use rundr_explain::{snapshot, worktree};
use rune_kit::diff::{FileDiff, LineKind, Side, parse};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Lines of context a patch from `git diff` keeps around a change (`diff::load` asks for three).
const CONTEXT: u32 = 3;

/// Both texts of one file of a fixture.
#[derive(Clone, Debug)]
pub struct Pair {
    pub path: String,
    pub old: String,
    pub new: String,
}

/// What a fixture holds besides the texts of the changed files: the repository's other files at the head.
#[derive(Clone, Debug, Default)]
pub struct Fixed {
    pub pairs: Vec<Pair>,
    pub others: Vec<(String, String)>,
    /// Paths whose text is only the start of a longer file, as `read_file` reports one that git read up to its cap.
    pub cut: Vec<String>,
    /// The most matches a search gives before it stops and says so (git's own limit is 2000, more than a fixture has lines): none, the options'.
    pub grep_max: Option<usize>,
}

/// What the repository says about one file at the change's head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileText {
    pub text: String,
    /// Only the start of a very long file was read.
    pub truncated: bool,
}

/// Where the texts come from: the one seam between the view and the repository. The Change view asks it for a changed file's
/// two texts (to open its unchanged lines), the list of every file at the head, one file's text and a grep.
#[derive(Clone, Debug)]
pub enum Blobs {
    /// The repository's object database at the change's two ends (`rundr_explain::search`): runs git.
    Git { repo: PathBuf, base: Sha, head: Sha },
    /// The commit HEAD is at and the working tree (`rundr_explain::worktree`, the uncommitted changes): the old text from the object database and the
    /// new from the disk, which is read and never written, and never through a symbolic link. Runs git and reads files.
    Worktree { repo: PathBuf, head: Sha },
    /// The working tree and a snapshot of it (`rundr_explain::snapshot`, see `since`): the old text is the copy the snapshot kept (or the commit's, for a file
    /// that was not changed when it was taken), the new from the disk. Runs git and reads files; writes nothing.
    Since { repo: PathBuf, dir: PathBuf, manifest: Arc<snapshot::Manifest> },
    /// Files given up front, for a scene and for tests: no git.
    Fixed(Fixed),
}

impl Blobs {
    /// A fixture with the texts of the changed files and no other file.
    pub fn fixed(pairs: Vec<Pair>) -> Blobs {
        Blobs::Fixed(Fixed { pairs, ..Fixed::default() })
    }

    /// A fixture that also holds `others`, the repository's files that the change does not touch: (path, text).
    pub fn with_others(self, others: Vec<(String, String)>) -> Blobs {
        match self {
            Blobs::Fixed(f) => Blobs::Fixed(Fixed { others, ..f }),
            git => git,
        }
    }

    /// Whether the answers come without waiting (a fixture), so the UI thread may ask.
    pub fn instant(&self) -> bool {
        matches!(self, Blobs::Fixed(_))
    }

    /// The old and the new text of a file: `old_path` at the base and `path` at the head.
    pub fn texts(&self, old_path: &str, path: &str) -> Result<(String, String), String> {
        match self {
            Blobs::Fixed(f) => f.pairs.iter().find(|p| p.path == path).map(|p| (p.old.clone(), p.new.clone())).ok_or_else(|| format!("{path} has no text to open")),
            Blobs::Git { repo, base, head } => {
                let read = |rev: &Sha, path: &str| {
                    let c = search::read_at(repo, rev, path).map_err(|e| format!("{path}: {e}"))?;
                    if c.binary {
                        return Err(format!("{path} is a binary file"));
                    }
                    if c.truncated {
                        return Err(format!("{path} is too large to open"));
                    }
                    Ok(c.text)
                };
                Ok((read(base, old_path)?, read(head, path)?))
            }
            Blobs::Worktree { repo, head } => {
                let old = search::read_at(repo, head, old_path).map_err(|e| format!("{old_path}: {e}"))?;
                if old.binary || old.truncated {
                    return Err(format!("{old_path} is not a text that can be opened"));
                }
                let new = read_disk(repo, path)?;
                if new.truncated {
                    return Err(format!("{path} is too large to open"));
                }
                Ok((old.text, new.text))
            }
            Blobs::Since { repo, dir, manifest } => {
                // The old side is the snapshot's: the copy it kept, or the commit's text; the new side is the disk.
                let old = match snapshot::old_side(repo, dir, manifest, old_path, true) {
                    snapshot::Side::Text(bytes) if bytes.iter().take(8000).any(|b| *b == 0) => return Err(format!("{old_path} is a binary file")),
                    snapshot::Side::Text(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    snapshot::Side::Absent => String::new(),
                    snapshot::Side::Unknown(why) => return Err(format!("{old_path}: {why}")),
                };
                let new = read_disk(repo, path)?;
                if new.truncated {
                    return Err(format!("{path} is too large to open"));
                }
                Ok((old, new.text))
            }
        }
    }

    /// Every file of the repository at the head, in path order.
    pub fn list_files(&self) -> Result<Arc<Vec<String>>, String> {
        match self {
            Blobs::Fixed(f) => {
                let mut paths: Vec<String> = f.pairs.iter().map(|p| p.path.clone()).chain(f.others.iter().map(|(p, _)| p.clone())).collect();
                paths.sort();
                paths.dedup();
                Ok(Arc::new(paths))
            }
            Blobs::Git { repo, head, .. } => search::list_files(repo, head).map_err(|e| e.to_string()),
            Blobs::Worktree { repo, .. } | Blobs::Since { repo, .. } => worktree::list_files(repo).map_err(|e| e.to_string()),
        }
    }

    /// One file at the head, whole (up to what git reads of a very long one).
    pub fn read_file(&self, path: &str) -> Result<FileText, String> {
        match self {
            Blobs::Fixed(f) => f
                .pairs
                .iter()
                .find(|p| p.path == path)
                .map(|p| p.new.clone())
                .or_else(|| f.others.iter().find(|(p, _)| p == path).map(|(_, t)| t.clone()))
                .map(|text| FileText { text, truncated: f.cut.iter().any(|p| p == path) })
                .ok_or_else(|| format!("{path} is not a file at the head")),
            Blobs::Git { repo, head, .. } => {
                let c = search::read_at(repo, head, path).map_err(|e| e.to_string())?;
                if c.binary {
                    return Err(format!("{path} is a binary file"));
                }
                Ok(FileText { text: c.text, truncated: c.truncated })
            }
            Blobs::Worktree { repo, .. } | Blobs::Since { repo, .. } => read_disk(repo, path),
        }
    }

    /// What a person typed in the grep panel (see [`find::parse_query`]) looked for in every file at the head: the shared engine (`rundr_explain::find`), `git grep` over the
    /// commit or the working tree.
    pub fn grep(&self, typed: &str) -> Result<GrepResult, String> {
        let Some((pattern, opts)) = find::parse_query(typed) else { return Ok(GrepResult::default()) };
        match self {
            Blobs::Git { repo, head, .. } => find::grep(repo, head, &pattern, opts).map_err(|e| e.to_string()),
            Blobs::Worktree { repo, .. } | Blobs::Since { repo, .. } => find::grep_worktree(repo, &pattern, opts).map_err(|e| e.to_string()),
            Blobs::Fixed(f) => f.grep(&pattern, opts),
        }
    }
}

impl Fixed {
    /// The pattern in each file, in path order: what `git grep -n --column` finds, with the engine's own matcher (a scene has no git to ask).
    fn grep(&self, pattern: &str, opts: GrepOptions) -> Result<GrepResult, String> {
        let matcher = find::Matcher::new(pattern, &opts)?;
        let mut files: Vec<(&str, &str)> = self.pairs.iter().map(|p| (p.path.as_str(), p.new.as_str())).chain(self.others.iter().map(|(p, t)| (p.as_str(), t.as_str()))).collect();
        files.sort_by_key(|(path, _)| *path);
        let mut out = GrepResult::default();
        for (path, text) in files {
            for (i, line) in lines(text).into_iter().enumerate() {
                let spans = matcher.spans(line);
                let Some(first) = spans.first() else { continue };
                if out.matches.len() == self.grep_max.unwrap_or(opts.max) {
                    out.truncated = true;
                    return Ok(out);
                }
                out.matches.push(GrepMatch { path: path.to_owned(), line: i as u32 + 1, col: first.start as u32 + 1, text: line.to_owned(), spans });
            }
        }
        Ok(out)
    }
}

/// A file of the working tree, whole up to the cap (the uncommitted changes' reader): never through a symbolic link, never written.
fn read_disk(repo: &Path, path: &str) -> Result<FileText, String> {
    let bytes = worktree::read_inside(repo, path, worktree::FILE_CAP).map_err(|e| format!("{path}: {e}"))?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err(format!("{path} is a binary file"));
    }
    let end = bytes.len().min(worktree::FILE_CAP);
    Ok(FileText { text: String::from_utf8_lossy(&bytes[..end]).into_owned(), truncated: bytes.len() > worktree::FILE_CAP })
}

fn push(body: &mut String, marker: char, text: &str, no_newline: bool) {
    body.push(marker);
    body.push_str(text);
    body.push('\n');
    if no_newline {
        body.push_str("\\ No newline at end of file\n");
    }
}

/// A text's lines as the kit splits them: at each `\n`, without a `\r` before it; the last one without a break counts.
pub fn lines(text: &str) -> Vec<&str> {
    let mut out: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    if text.ends_with('\n') || text.is_empty() {
        out.pop();
    }
    out
}

/// `file` (a file of a patch, no texts) with both texts, expandable, and the same hunks. `Err` says why not: a text
/// that is not the one the patch was made from (a different line count, a gap that differs), or a file that has
/// nothing above its first hunk to open (a file that was empty before, or is added).
pub fn opened(file: &FileDiff, old: &str, new: &str) -> Result<FileDiff, String> {
    if file.binary || file.hunks.is_empty() {
        return Err("nothing to open".into());
    }
    let (old_lines, new_lines) = (lines(old), lines(new));
    let mut body = String::new();
    let (mut old_count, mut new_count) = (0u32, 0u32);
    let (mut next_old, mut next_new) = (1u32, 1u32);
    let mismatch = || "the file is not the one the patch was made from".to_owned();
    for h in &file.hunks {
        let first = |start: u32, count: u32| if count == 0 { start + 1 } else { start.max(1) };
        let (old_first, new_first) = (first(h.old_start, h.old_count), first(h.new_start, h.new_count));
        let gap = old_first.checked_sub(next_old).ok_or_else(mismatch)?;
        if new_first.checked_sub(next_new) != Some(gap) {
            return Err(mismatch());
        }
        for k in 0..gap {
            let text = new_lines.get((next_new + k - 1) as usize).ok_or_else(mismatch)?;
            push(&mut body, ' ', text, false);
        }
        old_count += gap;
        new_count += gap;
        for l in &h.lines {
            let marker = match l.kind {
                LineKind::Context => ' ',
                LineKind::Added => '+',
                LineKind::Removed => '-',
            };
            push(&mut body, marker, &l.text, l.no_newline);
            old_count += u32::from(l.kind != LineKind::Added);
            new_count += u32::from(l.kind != LineKind::Removed);
        }
        next_old = old_first + h.old_count;
        next_new = new_first + h.new_count;
    }
    // What follows the last hunk, to the end of the file.
    let tail = (new_lines.len() as u32 + 1).checked_sub(next_new).ok_or_else(mismatch)?;
    if (old_lines.len() as u32 + 1).checked_sub(next_old) != Some(tail) {
        return Err(mismatch());
    }
    for k in 0..tail {
        let text = new_lines.get((next_new + k - 1) as usize).ok_or_else(mismatch)?;
        // Both files end without a line break here, or the last line would be a change.
        push(&mut body, ' ', text, k + 1 == tail && !new.ends_with('\n'));
    }
    old_count += tail;
    new_count += tail;
    if old_count == 0 {
        return Err("nothing to open".into());
    }
    let patch = format!("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,{old_count} +1,{new_count} @@\n{body}");
    let mut whole = parse(&patch);
    let folded = (whole.len() == 1).then(|| whole.remove(0).fold(CONTEXT)).ok_or_else(|| "the file could not be read again".to_owned())?;
    let same = folded.hunks.len() == file.hunks.len() && folded.hunks.iter().zip(&file.hunks).all(|(a, b)| (a.old_start, a.old_count, a.new_start, a.new_count) == (b.old_start, b.old_count, b.new_start, b.new_count));
    // The texts it now holds are the ones given (a different blob would have shifted a line somewhere).
    let holds = folded.text(Side::Old).is_some_and(|t| lines(t) == old_lines) && folded.text(Side::New).is_some_and(|t| lines(t) == new_lines);
    if !same || !holds {
        return Err(mismatch());
    }
    let mut out = folded;
    for (h, original) in out.hunks.iter_mut().zip(&file.hunks) {
        h.section.clone_from(&original.section);
    }
    out.old_path.clone_from(&file.old_path);
    out.new_path.clone_from(&file.new_path);
    out.status = file.status;
    out.similarity = file.similarity;
    out.old_mode.clone_from(&file.old_mode);
    out.new_mode.clone_from(&file.new_mode);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::diff::{DiffState, Expand};

    fn numbered(n: u32) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    /// A patch made the way `diff::load` asks git for it, from two texts, with a signature on the second hunk.
    fn patch(old: &str, new: &str) -> String {
        let made = FileDiff::from_texts("a.txt", old, new);
        let mut out = String::from("diff --git a/a.txt b/a.txt\nindex 1111111..2222222 100644\n--- a/a.txt\n+++ b/a.txt\n");
        for h in &made.hunks {
            out.push_str(&h.header());
            out.push('\n');
            for l in &h.lines {
                out.push(match l.kind {
                    LineKind::Context => ' ',
                    LineKind::Added => '+',
                    LineKind::Removed => '-',
                });
                out.push_str(&l.text);
                out.push('\n');
                if l.no_newline {
                    out.push_str("\\ No newline at end of file\n");
                }
            }
        }
        out
    }

    #[test]
    fn a_file_gains_its_texts_and_keeps_git_s_hunks_and_signatures() {
        let old = numbered(100);
        let new = old.replace("line 10\n", "line ten\n").replace("line 60\n", "line sixty\nextra\n");
        let mut text = patch(&old, &new);
        // Git names the second hunk by the function above it; the kit would have guessed a line of text.
        let at = text.rfind("@@ -").unwrap();
        let end = at + text[at..].find(" @@").unwrap() + 3;
        let line_end = at + text[at..].find('\n').unwrap();
        text.replace_range(end..line_end, " fn sixty()");
        let files = parse(&text);
        assert_eq!(files[0].hunks.len(), 2);
        assert!(!files[0].expandable(), "a parsed patch has no texts");
        let open = opened(&files[0], &old, &new).unwrap();
        assert!(open.expandable());
        assert_eq!(open.hunks.len(), 2);
        assert_eq!(open.hunks[1].section, "fn sixty()", "git's signature, not the kit's own guess");
        assert_eq!(open.hunks.iter().map(|h| h.lines.len()).collect::<Vec<_>>(), files[0].hunks.iter().map(|h| h.lines.len()).collect::<Vec<_>>());
        let mut diff = DiffState::new(vec![open]);
        assert_eq!(diff.hidden(0, 0), Some(6), "six lines above the first hunk");
        assert_eq!(diff.hidden(0, 1), Some(43));
        assert_eq!(diff.hidden(0, 2), Some(37), "and the tail is known now");
        diff.expand(0, 1, Expand::All);
        assert_eq!(diff.hidden(0, 1), Some(0));
    }

    #[test]
    fn a_text_that_is_not_the_one_the_patch_was_made_from_is_refused() {
        let old = numbered(100);
        let new = old.replace("line 10\n", "line ten\n");
        let files = parse(&patch(&old, &new));
        assert!(opened(&files[0], &numbered(90), &new).is_err(), "a shorter old text");
        assert!(opened(&files[0], &old, &numbered(30)).is_err(), "a text that ends before the hunk");
        assert!(opened(&files[0], &old, &new.replace("line 50\n", "line fifty\n")).is_err(), "a line that differs in a gap");
    }

    #[test]
    fn a_missing_final_line_break_and_crlf_survive() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj";
        let new = "a\nb\nc\nd\ne\nf\ng\nh\ni\nJ";
        let files = parse(&patch(old, new));
        let open = opened(&files[0], old, new).unwrap();
        assert_eq!(open.text(Side::New), Some("a\nb\nc\nd\ne\nf\ng\nh\ni\nJ"));
        let crlf_old = "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\r\nseven\r\neight\r\nnine\r\nten\r\n";
        let crlf_new = crlf_old.replace("ten", "TEN");
        let files = parse(&patch(&crlf_old.replace("\r\n", "\n"), &crlf_new.replace("\r\n", "\n")));
        assert!(opened(&files[0], crlf_old, &crlf_new).is_ok(), "the kit reads the lines without their \\r on both sides");
    }

    #[test]
    fn nothing_opens_in_an_added_file_or_a_binary_one() {
        let files = parse("diff --git a/n.rs b/n.rs\nnew file mode 100644\n--- /dev/null\n+++ b/n.rs\n@@ -0,0 +1,2 @@\n+one\n+two\n");
        assert!(opened(&files[0], "", "one\ntwo\n").is_err());
        let bin = parse("diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n");
        assert!(opened(&bin[0], "", "").is_err());
    }

    #[test]
    fn fixed_texts_answer_by_path_and_a_missing_one_says_so() {
        let blobs = Blobs::fixed(vec![Pair { path: "a.rs".into(), old: "x\n".into(), new: "y\n".into() }]);
        assert!(blobs.instant());
        assert_eq!(blobs.texts("a.rs", "a.rs"), Ok(("x\n".into(), "y\n".into())));
        assert!(blobs.texts("b.rs", "b.rs").unwrap_err().contains("b.rs"));
        assert_eq!(lines("a\r\nb\n"), ["a", "b"]);
        assert_eq!(lines("a\nb"), ["a", "b"]);
        assert!(lines("").is_empty());
    }

    fn repo() -> Blobs {
        Blobs::fixed(vec![Pair { path: "src/a.rs".into(), old: "old\n".into(), new: "Alpha one\nbeta\nalpha two\n".into() }]).with_others(vec![("README.md".into(), "alpha in the readme\n".into()), ("src/b.rs".into(), "nothing\n".into())])
    }

    #[test]
    fn a_fixture_lists_every_file_reads_any_of_them_and_says_which_is_missing() {
        let blobs = repo();
        assert_eq!(*blobs.list_files().unwrap(), ["README.md", "src/a.rs", "src/b.rs"], "changed and unchanged files, in path order");
        assert_eq!(blobs.read_file("src/a.rs").unwrap().text, "Alpha one\nbeta\nalpha two\n", "a changed file is read as it is at the head");
        assert_eq!(blobs.read_file("README.md").unwrap(), FileText { text: "alpha in the readme\n".into(), truncated: false });
        assert!(blobs.read_file("src/gone.rs").unwrap_err().contains("src/gone.rs"));
    }

    #[test]
    fn a_fixture_greps_as_git_does_in_path_order_with_smart_case_and_one_based_lines_and_columns() {
        let blobs = repo();
        let found = |q: &str| blobs.grep(q).unwrap().matches.into_iter().map(|m| (m.path, m.line, m.col)).collect::<Vec<_>>();
        assert_eq!(found("alpha"), [("README.md".to_owned(), 1, 1), ("src/a.rs".to_owned(), 1, 1), ("src/a.rs".to_owned(), 3, 1)], "no capital: any case");
        assert_eq!(found("Alpha"), [("src/a.rs".to_owned(), 1, 1)], "a capital: exactly");
        assert_eq!(found("one"), [("src/a.rs".to_owned(), 1, 7)]);
        assert!(found("zzz").is_empty() && found("").is_empty() && found("re:").is_empty());
        assert_eq!(found("re:al+pha"), found("alpha"), "a scene runs a regular expression with the engine's own matcher");
        assert_eq!(blobs.grep("re:(").unwrap_err(), "unclosed group", "a pattern that is not one fails in the engine's words");
        assert!(!blobs.grep("a").unwrap().truncated);
    }
}
