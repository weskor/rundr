//! Search in files: the one engine behind the Changes view's repository search and the window's "Search in files".
//!
//! A [`Scope`] says where to look, a pattern and [`GrepOptions`] what for, and [`search`] runs it: bounded in matches and in time, cancellable from another
//! thread ([`Cancel`]), streaming (matches reach `emit` in batches while the search runs), never a shell (every child is an argument array through
//! [`run_git`] and [`run_tool`], the crate's process seam).
//!
//! - **A folder** ([`Scope::Folder`]): `rg` when there is one (`--json`, the folder's `.gitignore`, hidden and ignored files as the Files pane's two switches say), else the
//!   built-in matcher: the files git lists (`git ls-files`, so `.gitignore` is honoured; a folder outside git is walked, `.git` and dotfiles left out) read one by one and
//!   matched with the `regex` crate. Both give the same [`GrepMatch`] with the matched spans of its line; the built-in one is also what runs where `rg` goes missing.
//!   `opencode-search`'s `SlabFind` does not fit: it is a case-folded substring finder, with no case switch, no whole words and no regular expressions.
//! - **A commit** ([`Scope::Revision`]) and **the working tree of a repository** ([`Scope::WorkTree`]): `git grep` (the Changes view's search reads what the
//!   change's head holds, which no tool can read from a folder). Its patterns are POSIX extended regular expressions; its matches have no spans.
//!
//! `rg` is found on `PATH` once; [`set_rg`] is the seam tests and scenes put another program, or none, in its place.

use std::collections::HashSet;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::git::{Flow, GitErrorCode, MB, Overflow, RunOptions, run_git, run_tool};
use crate::model::Sha;
use crate::search::SearchError;

/// A match's line is cut at this many characters (with an ellipsis).
pub const TEXT_CAP: usize = 400;
/// Files over this are not searched (`rg --max-filesize` says the same).
pub const FILE_CAP: usize = 2 * MB;
/// What `git grep` may print before it is stopped.
const GREP_CAP: usize = 8 * MB;
/// What `rg --json` may print before it is stopped: a JSON line is several times its text.
const RG_CAP: usize = 32 * MB;
/// A batch of matches goes to `emit` once it has this many, or has waited [`BATCH_WAIT`].
const BATCH: usize = 40;
const BATCH_WAIT: Duration = Duration::from_millis(60);
/// A file with a NUL byte in its first 8000 bytes is binary.
const BINARY_PROBE: usize = 8000;
/// The most files a walk of a folder outside git lists.
const WALK_CAP: usize = 200_000;

// ---- what was asked ---------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrepOptions {
    /// The pattern is a regular expression, else a fixed string.
    pub regex: bool,
    pub ignore_case: bool,
    /// Whole words only.
    pub word: bool,
    /// Stop after this many matches.
    pub max: usize,
}

impl Default for GrepOptions {
    fn default() -> Self {
        GrepOptions { regex: false, ignore_case: false, word: false, max: 2000 }
    }
}

/// One matching line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrepMatch {
    pub path: String,
    pub line: u32,
    /// The first match's column, 1-based, in bytes.
    pub col: u32,
    pub text: String,
    /// Where in `text` it matched (byte ranges on character boundaries). Empty for `git grep`'s.
    pub spans: Vec<Range<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrepResult {
    pub matches: Vec<GrepMatch>,
    pub truncated: bool,
}

/// What a person typed in the grep panel as a pattern and its options: a fixed string, or an extended regular expression
/// after the prefix `re:`. Smart case: a pattern with no capital letter ignores case, one with a capital is exact (in a
/// regular expression a letter after a backslash is an escape, `\S` or `\W`, not a capital). `None` when there is
/// nothing to look for.
pub fn parse_query(typed: &str) -> Option<(String, GrepOptions)> {
    let (regex, pattern) = match typed.strip_prefix("re:") {
        Some(rest) => (true, rest.trim_start()),
        None => (false, typed),
    };
    let pattern = pattern.trim_end_matches(['\r', '\n']);
    if pattern.trim().is_empty() {
        return None;
    }
    let mut capital = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if regex && c == '\\' {
            chars.next();
        } else if c.is_uppercase() {
            capital = true;
        }
    }
    Some((pattern.to_string(), GrepOptions { regex, ignore_case: !capital, ..GrepOptions::default() }))
}

/// Where to look.
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// Every text file of the commit `rev` of the repository `repo`.
    Revision { repo: &'a Path, rev: &'a Sha },
    /// The tracked files of the repository as they are on disk and the untracked ones that are not ignored (`git grep --untracked`).
    WorkTree { repo: &'a Path },
    /// The files of a folder as the Files pane lists them: `hidden` includes the dotfiles, `ignored` the files `.gitignore` leaves out.
    Folder { root: &'a Path, hidden: bool, ignored: bool },
}

/// Which program found the matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    GitGrep,
    Rg,
    Builtin,
}

/// Ends a search from another thread: clone it into the worker, call [`Cancel::cancel`] from anywhere.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }
}

/// How a search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub backend: Backend,
    /// It stopped at the match limit (or the byte limit of its program's output), so there may be more.
    pub truncated: bool,
    /// It stopped at the time limit.
    pub timed_out: bool,
    /// It was cancelled.
    pub cancelled: bool,
}

// ---- the seam for rg --------------------------------------------------------------------------------------------------

/// Which `rg` the folder search uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RgSeam {
    /// None: the built-in matcher.
    Off,
    /// This program, by name or path.
    At(String),
}

static SEAM: Mutex<Option<RgSeam>> = Mutex::new(None);

/// Puts `seam` in place of looking for `rg` on `PATH` (`None`: look); gives back what was there. For tests and scenes.
pub fn set_rg(seam: Option<RgSeam>) -> Option<RgSeam> {
    std::mem::replace(&mut *SEAM.lock().unwrap_or_else(|e| e.into_inner()), seam)
}

/// The program that searches a folder, if there is one: the seam's, else `rg` on `PATH` (looked for once).
pub fn rg() -> Option<String> {
    match SEAM.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        Some(RgSeam::Off) => return None,
        Some(RgSeam::At(program)) => return Some(program),
        None => {}
    }
    static FOUND: LazyLock<Option<String>> = LazyLock::new(|| find_on_path("rg"));
    FOUND.clone()
}

fn find_on_path(name: &str) -> Option<String> {
    let dirs = std::env::var_os("PATH")?;
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    std::env::split_paths(&dirs).filter(|d| d.is_absolute()).map(|d| d.join(&file)).find(|p| runs(p)).map(|p| p.to_string_lossy().into_owned())
}

#[cfg(unix)]
fn runs(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runs(path: &Path) -> bool {
    path.is_file()
}

// ---- matching a line --------------------------------------------------------------------------------------------------

/// A pattern compiled to find where it matches in a line (the built-in backend's matcher, and the check that a regular expression is one before a search starts).
pub struct Matcher {
    re: regex::Regex,
}

impl Matcher {
    pub fn new(pattern: &str, opts: &GrepOptions) -> Result<Matcher, String> {
        let body = if opts.regex { pattern.to_owned() } else { regex::escape(pattern) };
        let body = if opts.word { format!(r"\b(?:{body})\b") } else { body };
        regex::RegexBuilder::new(&body)
            .case_insensitive(opts.ignore_case)
            .size_limit(8 * MB)
            .build()
            .map(|re| Matcher { re })
            .map_err(|e| {
                let text = e.to_string();
                // The engine's own words end in a line "error: <what>"; the lines before it show the pattern.
                text.lines().rev().find_map(|l| l.trim().strip_prefix("error: ")).map_or_else(|| text.lines().next().unwrap_or("not a regular expression").to_owned(), str::to_owned)
            })
    }

    /// The byte ranges of `line` the pattern matches (never empty ones).
    pub fn spans(&self, line: &str) -> Vec<Range<usize>> {
        self.re.find_iter(line).filter(|m| !m.is_empty()).map(|m| m.range()).collect()
    }
}

/// `line` as a match: the text cut at [`TEXT_CAP`] characters, the spans cut with it.
fn matched(path: &str, number: u32, line: &str, spans: Vec<Range<usize>>) -> GrepMatch {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let col = spans.first().map_or(1, |s| s.start as u32 + 1);
    let (text, spans) = match line.char_indices().nth(TEXT_CAP) {
        Some((cut, _)) => {
            let spans = spans.into_iter().filter(|s| s.start < cut).map(|s| s.start..s.end.min(cut)).collect();
            (format!("{}\u{2026}", &line[..cut]), spans)
        }
        None => (line.to_owned(), spans),
    };
    GrepMatch { path: path.to_owned(), line: number, col, text, spans }
}

// ---- running a search -------------------------------------------------------------------------------------------------

/// Matches reach `emit` as the search finds them, in batches; the end says how it ended. A pattern the engine cannot read is an error before anything runs (for
/// `git grep` it is git's own message, as it always was).
pub fn search(scope: &Scope<'_>, pattern: &str, opts: GrepOptions, limit: Duration, cancel: &Cancel, emit: &mut dyn FnMut(Vec<GrepMatch>)) -> Result<Done, SearchError> {
    if pattern.is_empty() || pattern.contains('\0') || opts.max == 0 {
        return Ok(Done { backend: Backend::Builtin, truncated: false, timed_out: false, cancelled: cancel.is_cancelled() });
    }
    match *scope {
        Scope::Revision { repo, rev } => {
            if !crate::change::is_sha(rev) {
                return Err(SearchError::BadArgument("A full commit id is needed.".to_string()));
            }
            git_grep(repo, Some(rev), pattern, opts, limit, cancel, emit)
        }
        Scope::WorkTree { repo } => git_grep(repo, None, pattern, opts, limit, cancel, emit),
        Scope::Folder { root, hidden, ignored } => {
            // Both programs would say it in their own words: this one says it first, in the engine's.
            let matcher = Matcher::new(pattern, &opts).map_err(SearchError::BadArgument)?;
            if let Some(program) = rg() {
                match rg_search(&program, root, hidden, ignored, pattern, opts, limit, cancel, emit) {
                    Err(SearchError::Git(e)) if e.code == GitErrorCode::NotFound => {}
                    done => return done,
                }
            }
            builtin_search(root, hidden, ignored, &matcher, opts, limit, cancel, emit)
        }
    }
}

/// [`search`] for a caller that waits for all of it (the Changes view's, on its own thread): what it found, and whether it stopped at the limit.
pub fn collect(scope: &Scope<'_>, pattern: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    let mut matches = Vec::new();
    let done = search(scope, pattern, opts, Duration::from_secs(120), &Cancel::new(), &mut |batch| matches.extend(batch))?;
    Ok(GrepResult { matches, truncated: done.truncated || done.timed_out })
}

/// Every text file of the commit `head`: a fixed string, or an extended regular expression with `opts.regex`. Stops the child once `opts.max` matches have arrived
/// and says so in `truncated`. A pattern git refuses fails with a [`crate::git::GitError`] whose message is git's own.
pub fn grep(repo: &Path, head: &Sha, query: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    collect(&Scope::Revision { repo, rev: head }, query, opts)
}

/// [`grep`] in the working tree: the tracked files as they are on disk and the untracked files that are not ignored (`git grep --untracked`, which
/// takes no index lock, does not follow a symbolic link out of the repository and does not enter a submodule). Only for the uncommitted changes of
/// a worktree (see [`crate::worktree`]).
pub fn grep_worktree(repo: &Path, query: &str, opts: GrepOptions) -> Result<GrepResult, SearchError> {
    collect(&Scope::WorkTree { repo }, query, opts)
}

/// A batch under construction: goes to `emit` when it is big enough or has waited long enough.
struct Batch<'a> {
    emit: &'a mut dyn FnMut(Vec<GrepMatch>),
    held: Vec<GrepMatch>,
    since: Instant,
    total: usize,
}

impl<'a> Batch<'a> {
    fn new(emit: &'a mut dyn FnMut(Vec<GrepMatch>)) -> Self {
        Batch { emit, held: Vec::new(), since: Instant::now(), total: 0 }
    }

    fn push(&mut self, m: GrepMatch) {
        self.total += 1;
        self.held.push(m);
        if self.held.len() >= BATCH || self.since.elapsed() >= BATCH_WAIT {
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.since = Instant::now();
        if !self.held.is_empty() {
            (self.emit)(std::mem::take(&mut self.held));
        }
    }
}

// ---- git grep ---------------------------------------------------------------------------------------------------------

fn index_of(haystack: &[u8], byte: u8, from: usize) -> Option<usize> {
    haystack.get(from..)?.iter().position(|b| *b == byte).map(|p| p + from)
}

fn git_grep(repo: &Path, head: Option<&Sha>, query: &str, opts: GrepOptions, limit: Duration, cancel: &Cancel, emit: &mut dyn FnMut(Vec<GrepMatch>)) -> Result<Done, SearchError> {
    let max = opts.max;
    let mut args = vec!["--no-optional-locks", "grep", "--no-color", "-n", "-I", "--column", "-z", "--no-recurse-submodules", if opts.regex { "-E" } else { "-F" }];
    if opts.ignore_case {
        args.push("-i");
    }
    if opts.word {
        args.push("-w");
    }
    match head {
        Some(head) => args.extend(["-e", query, head, "--"]),
        None => args.extend(["--untracked", "-e", query, "--"]),
    }
    // One record per line: "<head>:<path> NUL <line> NUL <column> NUL <text> LF" (no "<head>:" in the working tree).
    let mut newlines = 0usize;
    let run = RunOptions::new(repo).max_bytes(GREP_CAP).timeout(limit).cancel(cancel.flag()).overflow(Overflow::Truncate).on_data(|chunk| {
        newlines += chunk.iter().filter(|b| **b == b'\n').count();
        if newlines > max { Flow::Stop } else { Flow::Continue }
    });
    let out = match run_git(&args, run) {
        Ok(out) => out,
        // Exit 1 with nothing printed is "no match".
        Err(err) if err.code == GitErrorCode::Exit(1) && err.stderr.trim().is_empty() => {
            return Ok(Done { backend: Backend::GitGrep, truncated: false, timed_out: false, cancelled: cancel.is_cancelled() });
        }
        Err(err) if err.code == GitErrorCode::Timeout => {
            // What came before the limit is the answer.
            let found = parse_git_grep(&err.stdout, head, max);
            emit(found.matches);
            return Ok(Done { backend: Backend::GitGrep, truncated: true, timed_out: true, cancelled: false });
        }
        Err(err) => return Err(err.into()),
    };
    let found = parse_git_grep(&out.stdout, head, max);
    emit(found.matches);
    Ok(Done { backend: Backend::GitGrep, truncated: out.truncated && !cancel.is_cancelled() || found.truncated, timed_out: false, cancelled: cancel.is_cancelled() })
}

fn parse_git_grep(stdout: &[u8], head: Option<&Sha>, max: usize) -> GrepResult {
    let prefix = head.map(|head| format!("{head}:")).unwrap_or_default();
    let mut matches = Vec::new();
    let mut truncated = false;
    let mut at = 0;
    while at < stdout.len() {
        let path_end = index_of(stdout, 0, at);
        let line_end = path_end.and_then(|p| index_of(stdout, 0, p + 1));
        let col_end = line_end.and_then(|p| index_of(stdout, 0, p + 1));
        let text_end = col_end.and_then(|p| index_of(stdout, b'\n', p + 1));
        let (Some(path_end), Some(line_end), Some(col_end), Some(text_end)) = (path_end, line_end, col_end, text_end) else {
            break; // the record the kill cut in half
        };
        if matches.len() == max {
            truncated = true;
            break;
        }
        let name = String::from_utf8_lossy(&stdout[at..path_end]);
        let line = std::str::from_utf8(&stdout[path_end + 1..line_end]).ok().and_then(|s| s.parse::<u32>().ok());
        let col = std::str::from_utf8(&stdout[line_end + 1..col_end]).ok().and_then(|s| s.parse::<u32>().ok());
        let text = String::from_utf8_lossy(&stdout[col_end + 1..text_end]);
        at = text_end + 1;
        let (Some(line), Some(col)) = (line, col) else { continue };
        let mut m = matched(name.strip_prefix(prefix.as_str()).unwrap_or(&name), line, &text, Vec::new());
        m.col = col;
        matches.push(m);
    }
    GrepResult { matches, truncated }
}

// ---- rg ---------------------------------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn rg_search(program: &str, root: &Path, hidden: bool, ignored: bool, pattern: &str, opts: GrepOptions, limit: Duration, cancel: &Cancel, emit: &mut dyn FnMut(Vec<GrepMatch>)) -> Result<Done, SearchError> {
    // `--no-config`: a person's own rc file must not change what comes out. `--no-require-git`: a folder outside git honours its `.gitignore` too.
    let mut args: Vec<String> = ["--json", "--no-config", "--no-require-git", "--max-filesize", "2M", "--glob", "!.git"].map(str::to_owned).into();
    if !opts.regex {
        args.push("--fixed-strings".into());
    }
    args.push(if opts.ignore_case { "--ignore-case" } else { "--case-sensitive" }.into());
    if opts.word {
        args.push("--word-regexp".into());
    }
    if hidden {
        args.push("--hidden".into());
    }
    if ignored {
        args.push("--no-ignore".into());
    }
    args.extend(["--regexp".into(), pattern.to_owned(), "--".into(), ".".into()]);
    let mut batch = Batch::new(emit);
    let mut carry: Vec<u8> = Vec::new();
    let max = opts.max;
    let mut stopped_at_max = false;
    let run = RunOptions::new(root).max_bytes(RG_CAP).timeout(limit).cancel(cancel.flag()).overflow(Overflow::Truncate).on_data(|chunk| {
        carry.extend_from_slice(chunk);
        while let Some(end) = carry.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = carry.drain(..=end).collect();
            if let Some(m) = rg_match(&line) {
                if batch.total == max {
                    stopped_at_max = true;
                    return Flow::Stop;
                }
                batch.push(m);
            }
        }
        Flow::Continue
    });
    let ended = run_tool(program, &args, run);
    // The last batch goes out whatever ended the run.
    batch.flush();
    let cancelled = cancel.is_cancelled();
    match ended {
        Ok(out) => Ok(Done { backend: Backend::Rg, truncated: stopped_at_max || (out.truncated && !cancelled), timed_out: false, cancelled }),
        // Exit 1 and nothing on stderr: no match.
        Err(e) if e.code == GitErrorCode::Exit(1) => Ok(Done { backend: Backend::Rg, truncated: false, timed_out: false, cancelled }),
        // Exit 2 is "an error happened": a file that could not be read does not take the matches away; a pattern that could not be read does.
        Err(e) if e.code == GitErrorCode::Exit(2) && batch.total > 0 => Ok(Done { backend: Backend::Rg, truncated: stopped_at_max, timed_out: false, cancelled }),
        Err(e) if e.code == GitErrorCode::Timeout => Ok(Done { backend: Backend::Rg, truncated: true, timed_out: true, cancelled: false }),
        Err(e) => Err(e.into()),
    }
}

/// A `match` line of `rg --json` as a match: its path (a path that is not text is left out), line number, line and the submatches.
fn rg_match(line: &[u8]) -> Option<GrepMatch> {
    let v: serde_json::Value = serde_json::from_slice(line).ok()?;
    if v["type"] != "match" {
        return None;
    }
    let data = &v["data"];
    let path = data["path"]["text"].as_str()?;
    let path = path.strip_prefix("./").unwrap_or(path);
    let text = data["lines"]["text"].as_str()?;
    let number = u32::try_from(data["line_number"].as_u64()?).ok()?;
    let spans = data["submatches"]
        .as_array()?
        .iter()
        .filter_map(|m| {
            let (a, b) = (usize::try_from(m["start"].as_u64()?).ok()?, usize::try_from(m["end"].as_u64()?).ok()?);
            (a < b && b <= text.len() && text.is_char_boundary(a) && text.is_char_boundary(b)).then_some(a..b)
        })
        .collect();
    Some(matched(path, number, text, spans))
}

// ---- the built-in matcher ---------------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn builtin_search(root: &Path, hidden: bool, ignored: bool, matcher: &Matcher, opts: GrepOptions, limit: Duration, cancel: &Cancel, emit: &mut dyn FnMut(Vec<GrepMatch>)) -> Result<Done, SearchError> {
    let started = Instant::now();
    let done = |truncated, timed_out| Done { backend: Backend::Builtin, truncated, timed_out, cancelled: cancel.is_cancelled() };
    let files = folder_files(root, hidden, ignored, started + limit, cancel);
    let mut batch = Batch::new(emit);
    for rel in files {
        if cancel.is_cancelled() {
            break;
        }
        if started.elapsed() >= limit {
            batch.flush();
            return Ok(done(true, true));
        }
        let Some(text) = read_text(&root.join(&rel)) else { continue };
        for (i, line) in text.split('\n').enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let spans = matcher.spans(line);
            if spans.is_empty() {
                continue;
            }
            if batch.total == opts.max {
                batch.flush();
                return Ok(done(true, false));
            }
            batch.push(matched(&rel, i as u32 + 1, line, spans));
        }
    }
    batch.flush();
    Ok(done(false, false))
}

/// A regular, small, text file of the folder, read whole; `None` for anything else (a link, a pipe, a binary, a file that is too big or gone).
fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > FILE_CAP as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    std::fs::File::open(path).ok()?.take(FILE_CAP as u64 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > FILE_CAP || bytes.iter().take(BINARY_PROBE).any(|b| *b == 0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The files of `root` to search, `/`-separated and relative to it, in path order: what git lists (tracked files, and untracked ones unless `.gitignore` leaves
/// them out, unless `ignored`) or, outside git, a walk. Dotfiles only with `hidden`; `.git` never.
pub fn folder_files(root: &Path, hidden: bool, ignored: bool, deadline: Instant, cancel: &Cancel) -> Vec<String> {
    let mut files = listed_by_git(root, ignored, deadline, cancel).unwrap_or_else(|| walked(root, hidden, cancel));
    files.retain(|p| {
        let mut parts = p.split('/');
        !p.ends_with('/') && parts.all(|c| c != ".git" && (hidden || !c.starts_with('.')))
    });
    files.sort();
    files.dedup();
    files
}

fn listed_by_git(root: &Path, ignored: bool, deadline: Instant, cancel: &Cancel) -> Option<Vec<String>> {
    let mut args = vec!["--no-optional-locks", "ls-files", "-z", "--cached", "--others"];
    if !ignored {
        args.push("--exclude-standard");
    }
    let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_secs(1));
    let out = run_git(&args, RunOptions::new(root).max_bytes(64 * MB).timeout(left).cancel(cancel.flag())).ok()?;
    Some(out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
}

fn walked(root: &Path, hidden: bool, cancel: &Cancel) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        if cancel.is_cancelled() || out.len() >= WALK_CAP {
            break;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" || (!hidden && name.starts_with('.')) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let rel = format!("{prefix}{name}");
            if kind.is_dir() {
                stack.push((entry.path(), format!("{rel}/")));
            } else if kind.is_file() {
                out.push(rel);
            }
        }
    }
    out
}

// ---- grouping and ranking ---------------------------------------------------------------------------------------------

/// The matches of one file, in the order they were found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub path: String,
    /// Indices into the matches the groups were made of.
    pub hits: Vec<usize>,
}

/// `matches` grouped by file, the files in the order their first match came.
pub fn groups(matches: &[GrepMatch]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut at: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (i, m) in matches.iter().enumerate() {
        match at.get(m.path.as_str()) {
            Some(&g) => out[g].hits.push(i),
            None => {
                at.insert(&m.path, out.len());
                out.push(Group { path: m.path.clone(), hits: vec![i] });
            }
        }
    }
    out
}

/// The groups of `matches` best first, for what was typed: a file whose name holds the query comes before one that only has its folder in its path, which comes before
/// the rest; then the more matches a file has, the shallower its path, the shorter its name; then by path. The matches within a file stay in line order.
pub fn ranked(matches: &[GrepMatch], query: &str) -> Vec<Group> {
    let needle = query.trim().to_lowercase();
    let mut out = groups(matches);
    for g in &mut out {
        g.hits.sort_by_key(|i| matches[*i].line);
    }
    let name_of = |p: &str| p.rsplit('/').next().unwrap_or(p).to_lowercase();
    out.sort_by_cached_key(|g| {
        let tier = if needle.is_empty() {
            2
        } else if name_of(&g.path).contains(&needle) {
            0
        } else if g.path.to_lowercase().contains(&needle) {
            1
        } else {
            2
        };
        (tier, std::cmp::Reverse(g.hits.len()), g.path.matches('/').count(), name_of(&g.path).len(), g.path.clone())
    });
    out
}
