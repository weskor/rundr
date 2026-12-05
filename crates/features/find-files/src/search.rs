//! Search in files (`files.search`, the palette's "Search in files", Ctrl+Shift+G): a list dialog over one space's folder. Type, and every file of the folder that has the
//! words comes up grouped by file, each match with its line and the words lit; Return (or a press) opens the file at that line in the Files pane; a right press has the editor's
//! rows too.
//!
//! The engine is the Changes view's repository search's (`rundr_explain::find`): `rg` when there is one, else the built-in matcher; `.gitignore` honoured, the dotfiles and the
//! ignored files only as the Files pane's own two switches say; at most 2000 matches and 20 seconds; cancelled the moment the query changes or the dialog closes. It runs on a
//! thread of its own and its matches arrive in batches while it runs; the window is never waiting for it. A space on another machine has no folder here: the dialog says so
//! and searches nothing.
//!
//! Ranking: while it runs the files are in the order their first match came; when it ends they are ranked ([`rundr_explain::find::ranked`]: a file whose name holds the query, then
//! one whose folder does, then the most matches, the shallowest, the shortest name).

use crate::FindFilesHost;
use rundr_explain::find::{self, Backend, Cancel, Done, GrepMatch, GrepOptions, Group, Scope};
use rundr_ui::post::Post;
use rune::{Key, KeyEvent, TextEdit, Tx};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The most matches a search holds.
pub const MAX_MATCHES: usize = 2000;
/// The longest a search runs.
pub const LIMIT: Duration = Duration::from_secs(20);
/// What is typed has to be this long to search: one letter finds everything.
pub const MIN_CHARS: usize = 2;
/// A new query waits this long for the next keystroke before anything starts.
const DEBOUNCE: Duration = Duration::from_millis(120);

/// Where the search is.
#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    /// Nothing typed that can be searched for.
    Idle,
    Searching,
    Done(Done),
    /// The pattern or the program failed: its words.
    Failed(String),
    /// There is nothing to search: why (a space on another machine, a folder that is gone).
    Refused(String),
}

/// A row of the list: a file's head (its index in [`Find::groups`]) or one match (an index into [`Find::hits`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Head(usize),
    Hit(usize),
}

pub struct Find {
    pub query: TextEdit,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    /// The space it searches and the folder that is, and whether the files it lists are the working tree's.
    pub space: String,
    pub root: PathBuf,
    pub hits: Vec<GrepMatch>,
    pub groups: Vec<Group>,
    /// The match the keys are on: an index into the hits as they are listed.
    pub active: usize,
    pub run: Run,
    /// Which search the answers are for: an older one's are dropped.
    pub token: u64,
    /// The latest token, read by the thread that waits out the debounce.
    pub latest: Arc<AtomicU64>,
    pub cancel: Option<Cancel>,
}

impl Default for Find {
    fn default() -> Self {
        Find {
            query: TextEdit::new(""),
            case: false,
            word: false,
            regex: false,
            space: String::new(),
            root: PathBuf::new(),
            hits: Vec::new(),
            groups: Vec::new(),
            active: 0,
            run: Run::Idle,
            token: 0,
            latest: Arc::default(),
            cancel: None,
        }
    }
}

impl Find {
    /// A search that ended with `hits`, as a scene or a story shows one (no engine ran).
    pub fn ended(space: &str, root: PathBuf, query: &str, hits: Vec<GrepMatch>, run: Run) -> Find {
        let mut query = TextEdit::new(query);
        query.focused = true;
        let groups = if matches!(run, Run::Done(_)) { find::ranked(&hits, &query.text) } else { find::groups(&hits) };
        Find { query, space: space.to_owned(), root, hits, groups, run, ..Find::default() }
    }

    /// The rows as listed: each file's head over its matches.
    pub fn rows(&self) -> Vec<Row> {
        self.groups.iter().enumerate().flat_map(|(g, group)| std::iter::once(Row::Head(g)).chain(group.hits.iter().map(|h| Row::Hit(*h)))).collect()
    }

    /// The hits in the order they are listed.
    pub fn listed(&self) -> Vec<usize> {
        self.groups.iter().flat_map(|g| g.hits.iter().copied()).collect()
    }

    /// The match the keys are on.
    pub fn lit(&self) -> Option<&GrepMatch> {
        self.listed().get(self.active).and_then(|i| self.hits.get(*i))
    }

    /// The options the engine is given.
    pub fn options(&self) -> GrepOptions {
        GrepOptions { regex: self.regex, ignore_case: !self.case, word: self.word, max: MAX_MATCHES }
    }

    /// What the dialog says under the field.
    pub fn status(&self) -> String {
        let files = self.groups.len();
        let n = self.hits.len();
        let counts = |n: usize, files: usize| format!("{n} {} in {files} {}", if n == 1 { "match" } else { "matches" }, if files == 1 { "file" } else { "files" });
        match &self.run {
            Run::Refused(why) => why.clone(),
            Run::Failed(why) if self.regex => format!("Not a valid regular expression: {why}"),
            Run::Failed(why) => why.clone(),
            Run::Idle => format!("Type at least {MIN_CHARS} characters to search {}.", self.root.file_name().map_or_else(|| "the folder".to_owned(), |n| n.to_string_lossy().into_owned())),
            Run::Searching if n == 0 => "Searching\u{2026}".to_owned(),
            Run::Searching => format!("Searching\u{2026} {}", counts(n, files)),
            Run::Done(done) => {
                let head = if n == 0 {
                    let narrowed: Vec<&str> = [(self.case, "Match case"), (self.word, "Whole word"), (self.regex, "Regular expression")].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
                    let who = self.root.file_name().map_or_else(|| "the folder".to_owned(), |n| n.to_string_lossy().into_owned());
                    let said = format!("No match for \u{201c}{}\u{201d} in {who}", self.query.text.trim());
                    if narrowed.is_empty() { said } else { format!("{said} \u{b7} {} on", narrowed.join(", ")) }
                } else {
                    counts(n, files)
                };
                if done.timed_out {
                    format!("{head} \u{b7} stopped after {} seconds: narrow the query", LIMIT.as_secs())
                } else if done.truncated {
                    format!("The first {n} matches, in {files} {}: the search stopped there. Narrow the query.", if files == 1 { "file" } else { "files" })
                } else {
                    head
                }
            }
        }
    }

    /// What searched, for the status line's tooltip: the engine is not something the person acts on, so it is not a word of the line.
    pub fn engine(&self) -> Option<&'static str> {
        match &self.run {
            Run::Done(done) => Some(match done.backend {
                Backend::Rg => "Searched with ripgrep",
                Backend::Builtin => "Searched with the built-in search",
                Backend::GitGrep => "Searched with git grep",
            }),
            _ => None,
        }
    }

    /// The match lit moves by `step` (the arrows loop; the page keys and the ends stop).
    fn move_by(&mut self, step: isize, wrap: bool) -> bool {
        let n = self.listed().len();
        if n == 0 {
            return false;
        }
        let at = self.active.min(n - 1) as isize;
        self.active = if wrap { (at + step).rem_euclid(n as isize) } else { (at + step).clamp(0, n as isize - 1) } as usize;
        true
    }
}

/// The element key of a row, for scrolling it into view and for a script.
pub fn row_key(row: usize) -> String {
    format!("find-row-{row}")
}

/// `files.search`: the dialog for the selected space.
pub fn open(s: &mut dyn FindFilesHost, _tx: &mut Tx) -> Result<(), String> {
    let space = s.active_space().ok_or("no space to search in")?;
    let root = s.space_folder(&space);
    let keep = std::mem::take(&mut s.find_mut().query);
    let find = s.find_mut();
    cancel(find);
    // What was typed last comes back (and is searched again), as the repository search's does.
    *find = Find { query: keep, case: find.case, word: find.word, regex: find.regex, latest: Arc::clone(&find.latest), token: find.token, ..Find::default() };
    find.query.focused = true;
    find.space = space;
    match root {
        Ok(root) => find.root = root,
        Err(why) => find.run = Run::Refused(why),
    }
    s.find_overlay_open();
    restart(s);
    Ok(())
}

fn cancel(find: &mut Find) {
    if let Some(c) = find.cancel.take() {
        c.cancel();
    }
}

/// The dialog is closed: the search that runs is ended.
pub fn close(s: &mut dyn FindFilesHost) {
    cancel(s.find_mut());
    s.find_mut().token += 1;
    s.find().latest.store(s.find().token, Ordering::Relaxed);
    s.find_overlay_cancel();
}

/// The poll's look: a search that runs for a dialog that is no longer open (it was closed by its scrim, or by something that opened over it) is ended.
pub fn watch(s: &mut dyn FindFilesHost) {
    if s.find().cancel.is_some() && !s.find_is_open() {
        close(s);
    }
}

/// What is typed changed (or a switch): the search that runs is ended and a new one starts once the typing pauses.
pub fn restart(s: &mut dyn FindFilesHost) {
    let hidden = s.settings().files_show_hidden;
    let ignored = s.settings().files_show_ignored;
    let find = s.find_mut();
    cancel(find);
    find.token += 1;
    find.latest.store(find.token, Ordering::Relaxed);
    find.hits.clear();
    find.groups.clear();
    find.active = 0;
    if matches!(find.run, Run::Refused(_)) {
        return;
    }
    let pattern = find.query.text.trim_end_matches(['\r', '\n']).to_owned();
    if pattern.trim().chars().count() < MIN_CHARS {
        find.run = Run::Idle;
        return;
    }
    find.run = Run::Searching;
    let (token, latest, root, opts) = (find.token, Arc::clone(&find.latest), find.root.clone(), find.options());
    let cancel = Cancel::new();
    find.cancel = Some(cancel.clone());
    s.spawn(
        "rundr-find",
        Box::new(move |post: Post<dyn FindFilesHost>| {
            std::thread::sleep(DEBOUNCE);
            if latest.load(Ordering::Relaxed) != token || cancel.is_cancelled() {
                return;
            }
            let batches = post.clone();
            let done = find::search(&Scope::Folder { root: &root, hidden, ignored }, &pattern, opts, LIMIT, &cancel, &mut |batch| {
                batches(Box::new(move |s, _tx| batch_arrived(s, token, batch)));
            });
            post(Box::new(move |s, _tx| finished(s, token, done.map_err(|e| e.to_string()))));
        }),
    );
}

/// A batch of matches arrived: they are listed under their files, in the order they came.
pub fn batch_arrived(s: &mut dyn FindFilesHost, token: u64, batch: Vec<GrepMatch>) {
    let find = s.find_mut();
    if token != find.token || !matches!(find.run, Run::Searching) {
        return;
    }
    find.hits.extend(batch);
    find.groups = find::groups(&find.hits);
}

/// The search ended: the files are ranked, and the status says how it ended.
pub fn finished(s: &mut dyn FindFilesHost, token: u64, done: Result<Done, String>) {
    let find = s.find_mut();
    if token != find.token {
        return;
    }
    find.cancel = None;
    match done {
        Ok(done) if done.cancelled => {}
        Ok(done) => {
            find.groups = find::ranked(&find.hits, &find.query.text);
            find.active = 0;
            find.run = Run::Done(done);
        }
        Err(why) => {
            find.run = Run::Failed(why);
        }
    }
}

/// Opens the match `n` (an index into the hits) in the Files pane at its line, and closes the dialog.
pub fn open_hit(s: &mut dyn FindFilesHost, n: usize, tx: &mut Tx) {
    let Some(hit) = s.find().hits.get(n).cloned() else { return };
    let space = s.find().space.clone();
    close(s);
    if let Err(why) = s.open_file(&space, &hit.path, Some(hit.line), tx) {
        s.toast("Search in files", &why, false);
    }
}

/// A switch's chord: its letter with Ctrl and Alt, on macOS with Cmd and Option. Each has a modifier that types nothing (a bare Alt or Option and a letter types
/// one on many layouts: Option+C is "ç"), and none is a binding of either key file (`tests` reads both).
pub fn switch_chord(letter: char, mac: bool) -> String {
    format!("{}-alt-{letter}", if mac { "cmd" } else { "ctrl" })
}

/// The chord of a switch as a tooltip draws it on this platform ("Ctrl+Alt+C", "⌘⌥C").
pub fn switch_label(letter: char) -> String {
    rundr_settings::keys::chord_of(&switch_chord(letter, cfg!(target_os = "macos"))).map(|c| c.label()).unwrap_or_default()
}

/// The caps of a switch's chord on this platform.
pub fn switch_caps(letter: char) -> Vec<String> {
    rundr_settings::keys::chord_of(&switch_chord(letter, cfg!(target_os = "macos"))).map(rundr_ui::widgets::chord_caps).unwrap_or_default()
}

/// A key typed in the field: Escape closes, Return opens the lit match, the arrows (and Ctrl+N, Ctrl+P) move it, the page keys jump, and Ctrl+Alt+C, Ctrl+Alt+W and
/// Ctrl+Alt+R (Cmd+Option on macOS) are the case, whole-word and regular-expression switches. Whether it was taken.
pub fn key(s: &mut dyn FindFilesHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.find().query.is_composing() {
        return false;
    }
    if ev.key == Key::Escape {
        close(s);
        return true;
    }
    let primary = if cfg!(target_os = "macos") { ev.mods.cmd && !ev.mods.ctrl } else { ev.mods.ctrl && !ev.mods.cmd };
    if ev.mods.alt && primary && !ev.mods.shift {
        let letter = match &ev.key {
            Key::Text(c) => c.to_ascii_lowercase(),
            Key::Command(c) => c.to_string(),
            _ => return false,
        };
        let find = s.find_mut();
        match letter.as_str() {
            "c" => find.case = !find.case,
            "w" => find.word = !find.word,
            "r" => find.regex = !find.regex,
            _ => return false,
        }
        restart(s);
        return true;
    }
    if ev.mods.alt || ev.mods.cmd {
        return false;
    }
    if ev.key == Key::Enter {
        if !tx.key_repeat() {
            let n = s.find().listed().get(s.find().active).copied();
            if let Some(n) = n {
                open_hit(s, n, tx);
            }
        }
        return true;
    }
    let control = ev.mods.ctrl && !ev.mods.shift;
    let (step, wrap): (isize, bool) = match &ev.key {
        Key::Down if !ev.mods.ctrl => (1, true),
        Key::Up if !ev.mods.ctrl => (-1, true),
        Key::Text(c) if control && c == "n" => (1, true),
        Key::Text(c) if control && c == "p" => (-1, true),
        Key::Command('n') if control => (1, true),
        Key::Command('p') if control => (-1, true),
        Key::PageDown if !ev.mods.ctrl && !ev.mods.shift => (8, false),
        Key::PageUp if !ev.mods.ctrl && !ev.mods.shift => (-8, false),
        _ => return false,
    };
    if s.find_mut().move_by(step, wrap) {
        let row = s.find().rows().iter().position(|r| matches!(r, Row::Hit(h) if s.find().listed().get(s.find().active) == Some(h))).unwrap_or(0);
        tx.scroll_into_view(row_key(row));
    }
    true
}

