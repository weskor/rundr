//! The Change view's keys that are more than one key: `gg`, `]c`, `[c`, `]g`, `[g`, `z o`, `z a`, `d d`, the bare `]` and `[`, and the
//! `space` keys (`space s` the steps, `space n` the notes, `space f` files, `space c` the commit picker, `space g` the repository, `space e` the summary, `space t` the file tree, `space o` the keys into it, `space u` mute, `space m` the Map, `space p` the Read | Play layout, `space r` the notices). A `rune::Chord` is one key, so these live here, with fixed defaults
//! (they are not remappable; the single keys are, in the `change` section of keys.json). Port of the sequencer in
//! `tools/explain-mr/src/renderer/keys.ts`, which decides the rules:
//!
//! - A key that is also the start of a longer sequence (`]` next to `] c`) waits [`HELD`] for the next key. When
//!   that key does not continue the sequence, the short one fires at once and the key is then handled on its own:
//!   `] j` is next file, then down; `] ]` is next file twice.
//! - A prefix with nothing bound on its own (`g`, `z`, `space`) waits [`PREFIX`] and then lapses.
//! - The time is the window's clock in seconds (`Tx::clock`, which a headless run steps virtually), so a script
//!   and a person see the same waits.
//!
//! One rule differs from the reference: Escape with keys pending drops them and does nothing else (the reference
//! drops them and then also acts as Escape, which here would take a selection or a panel off the view on the way out of a half-typed `g`).

use rune::{Key, KeyEvent};

/// How long a complete sequence that is also a prefix waits for its continuation, in seconds.
pub const HELD: f64 = 0.250;
/// How long a prefix with no binding of its own waits before it lapses, in seconds.
pub const PREFIX: f64 = 2.0;

/// What a key (or sequence) asks of the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Down,
    Up,
    Top,
    Bottom,
    HalfDown,
    HalfUp,
    NextHunk,
    PrevHunk,
    NextFile,
    PrevFile,
    /// `] l` and `[ l`: the next and the previous step of the walkthrough that asks for a close look (`look`), in the diff's order.
    NextLook,
    PrevLook,
    SearchBegin,
    SearchNext,
    SearchPrev,
    /// `z o`: open all of what is under the cursor (a bar, a header, a folded file).
    Open,
    /// `z k` and `z j` on a bar: open a chunk of its lines, the ones next to the hunk below (up) or above (down).
    OpenUp,
    OpenDown,
    /// `Enter`: the same, and fold or unfold on a file's header.
    Activate,
    /// `z a`: fold the file under the cursor, or unfold it.
    FoldFile,
    /// `z R` and `z M` (the `next` view's expand-all and collapse-all pair): open every range of unchanged lines of every file, or fold them all again.
    ExpandAll,
    CollapseAll,
    /// `m`: mark the cursor's hunk as read, or take the mark off.
    MarkHunk,
    /// `M`: the same for every hunk of the cursor's file.
    MarkFile,
    /// `space s`: the keys go to the rail of steps, or back to the diff.
    Rail,
    /// `V`: starts a selection at the cursor (again: clears it); `j` and `k` then extend it.
    SelectStart,
    /// `Escape` with a selection.
    SelectClear,
    /// `c`: a note on the cursor's line, or on the selection (edits the note that is there).
    NoteLine,
    /// `C`: a note on the cursor's hunk.
    NoteHunk,
    /// `e`: edit the note under the cursor, or the list's.
    NoteEdit,
    /// `d d`: delete the note under the cursor, or the list's.
    NoteDelete,
    /// `space n`: the list of notes.
    OpenNotes,
    /// `space f` and `ctrl-p`: jump to any file of the repository.
    OpenFiles,
    /// `space g`: search the repository.
    OpenGrep,
    /// `space e` and `change.summary`: the closing summary.
    OpenSummary,
    /// `space t` and `change.tree`: show the file tree beside the diff, or hide it.
    TreeToggle,
    /// `space o` and `change.tree:focus`: the keys go into the file tree (showing it first), or back to the diff.
    TreeFocus,
    /// `space w` and `change.option:whitespace`: hide the changes that are only whitespace, or show them again.
    ToggleWhitespace,
    /// `space h` and `change.option:tests`: hide the files of kind tests (their lines stay in every total), or list them again.
    ToggleTests,
    /// `space l` and `change.option:wrap`: wrap long lines inside the text column, or scroll them sideways again.
    ToggleWrap,
    /// `space y` and `change.option:style`: the next change style (fill, bars, classic).
    CycleStyle,
    /// `space v` and `change.option:layout`: the other layout, unified or split.
    ToggleLayout,
    /// `z l` and `z h`: scroll the code sideways by eight columns (both halves of a split row together).
    ScrollRight,
    ScrollLeft,
    /// `space c` and `change.commits`: the source picker, All changes or one commit.
    OpenCommits,
    /// `] g` and `[ g`: the next (newer) and the previous (older) commit, and from the newest or the oldest back to All changes.
    NextCommit,
    PrevCommit,
    /// `] d` and `[ d`: the next and the previous thread of the request's discussion among the rows (see `discuss`).
    NextThread,
    PrevThread,
    /// `space d` and `change.option:discussion`: show the request's discussion under the lines, or hide it (Diff options).
    ToggleDiscussion,
    /// `a` and `change.ask`: ask the agent about the selection, the cursor's line, or in the Read layout the line of an excerpt (see `ask`).
    Ask,
    /// `space u`: the narration is spoken or not (Walkthrough).
    Mute,
    /// `space m`: the Read layout's Map opens or folds (Walkthrough).
    Map,
    /// `space p`: the other layout of Walkthrough mode, Read or Play.
    WalkLayout,
    /// `space r`: the sub-bar's notices (every mode).
    Notices,
}

impl Act {
    /// The motion a `change.move` command names.
    pub fn motion(name: &str) -> Option<Act> {
        Some(match name {
            "down" => Act::Down,
            "up" => Act::Up,
            "top" => Act::Top,
            "bottom" => Act::Bottom,
            "half-down" => Act::HalfDown,
            "half-up" => Act::HalfUp,
            "next-hunk" => Act::NextHunk,
            "prev-hunk" => Act::PrevHunk,
            "next-file" => Act::NextFile,
            "prev-file" => Act::PrevFile,
            _ => return None,
        })
    }

    /// What a `change.search` command names.
    pub fn search(name: &str) -> Option<Act> {
        Some(match name {
            "begin" => Act::SearchBegin,
            "next" => Act::SearchNext,
            "prev" => Act::SearchPrev,
            _ => return None,
        })
    }

    /// What a `change.mark` command names.
    pub fn mark(name: &str) -> Option<Act> {
        Some(match name {
            "hunk" => Act::MarkHunk,
            "file" => Act::MarkFile,
            _ => return None,
        })
    }

    /// What a `change.note` command names.
    pub fn note(name: &str) -> Option<Act> {
        Some(match name {
            "line" => Act::NoteLine,
            "hunk" => Act::NoteHunk,
            "edit" => Act::NoteEdit,
            "delete" => Act::NoteDelete,
            _ => return None,
        })
    }

    /// What a `change.select` command names.
    pub fn select(name: &str) -> Option<Act> {
        Some(match name {
            "start" => Act::SelectStart,
            "clear" => Act::SelectClear,
            _ => return None,
        })
    }
}

/// Every act a sequence can be bound to, with the name the keys file writes it by (`seq:<name>`), what it is called in the shortcut editor, and the
/// command that does the same where there is one (a key of the `change` section can run that command; the editor shows both as one row).
pub const ACTS: &[(Act, &str, &str, Option<&str>)] = &[
    (Act::Top, "top", "Go to the top", Some("change.move:top")),
    (Act::NextHunk, "next-hunk", "Next hunk", Some("change.move:next-hunk")),
    (Act::PrevHunk, "prev-hunk", "Previous hunk", Some("change.move:prev-hunk")),
    (Act::NextFile, "next-file", "Next file", Some("change.move:next-file")),
    (Act::PrevFile, "prev-file", "Previous file", Some("change.move:prev-file")),
    (Act::NextLook, "next-look", "Next step that asks for a close look", None),
    (Act::PrevLook, "prev-look", "Previous step that asks for a close look", None),
    (Act::NextCommit, "next-commit", "Next source (commit or all changes)", Some("change.commit:next")),
    (Act::PrevCommit, "prev-commit", "Previous source (commit or all changes)", Some("change.commit:prev")),
    (Act::NextThread, "next-thread", "Next thread of the discussion", None),
    (Act::PrevThread, "prev-thread", "Previous thread of the discussion", None),
    (Act::Open, "open", "Show unchanged lines or the code around a hunk", None),
    (Act::OpenUp, "open-up", "Show 20 more lines up", None),
    (Act::OpenDown, "open-down", "Show 20 more lines down", None),
    (Act::FoldFile, "fold-file", "Collapse or expand the file", Some("change.toggle_file")),
    (Act::ExpandAll, "expand-all", "Expand all unchanged lines", None),
    (Act::CollapseAll, "collapse-all", "Fold all unchanged lines", None),
    (Act::NoteDelete, "delete-note", "Delete the note under the cursor", Some("change.note:delete")),
    (Act::Rail, "steps", "Steps: keys into the list of steps", Some("change.walk:steps")),
    (Act::OpenNotes, "notes", "List the notes", Some("change.notes")),
    (Act::OpenFiles, "files", "Jump to any file of the repository", Some("change.files")),
    (Act::OpenCommits, "commits", "Choose what to read", Some("change.commits")),
    (Act::OpenGrep, "grep", "Search the whole repository", Some("change.grep")),
    (Act::OpenSummary, "summary", "The summary, and exporting the notes", Some("change.summary")),
    (Act::TreeToggle, "tree", "Show or hide the file tree", Some("change.tree")),
    (Act::TreeFocus, "tree-focus", "Move the keys into the file tree", Some("change.tree:focus")),
    (Act::ToggleWhitespace, "whitespace", "Hide whitespace-only changes", Some("change.option:whitespace")),
    (Act::ToggleTests, "tests", "Hide test files", Some("change.option:tests")),
    (Act::ToggleWrap, "wrap", "Wrap long lines", Some("change.option:wrap")),
    (Act::CycleStyle, "style", "Next diff style", Some("change.option:style")),
    (Act::ToggleLayout, "layout", "Unified or split layout", Some("change.option:layout")),
    (Act::ToggleDiscussion, "discussion", "Show or hide the request's discussion", Some("change.option:discussion")),
    (Act::ScrollRight, "scroll-right", "Scroll the code to the right", None),
    (Act::ScrollLeft, "scroll-left", "Scroll the code to the left", None),
    (Act::Mute, "mute", "Mute or speak the narration", Some("change.walk:mute")),
    (Act::Map, "map", "Show or fold the Map of the Read layout", Some("change.walk:map")),
    (Act::WalkLayout, "walk-layout", "The other Walkthrough layout", Some("change.walk:layout")),
    (Act::Notices, "notices", "Open the notices", None),
];

impl Act {
    /// The name the keys file writes a sequence's act by: `seq:<name>`.
    pub fn name(self) -> Option<&'static str> {
        ACTS.iter().find(|(a, ..)| *a == self).map(|(_, name, ..)| *name)
    }

    pub fn from_name(name: &str) -> Option<Act> {
        ACTS.iter().find(|(_, n, ..)| *n == name).map(|(a, ..)| *a)
    }

    /// What the shortcut editor calls it.
    pub fn title(self) -> &'static str {
        ACTS.iter().find(|(a, ..)| *a == self).map_or("", |(_, _, title, _)| *title)
    }

    /// The command that does what the act does, as a key of the `change` section writes it, where there is one.
    pub fn command(self) -> Option<&'static str> {
        ACTS.iter().find(|(a, ..)| *a == self).and_then(|(.., command)| *command)
    }

    /// The act a command stands for in a sequence, where it has the form of one.
    pub fn of_command(action: &str) -> Option<Act> {
        ACTS.iter().find(|(.., command)| *command == Some(action)).map(|(a, ..)| *a)
    }
}

/// The sequences, as the tokens of their keys.
pub const BINDINGS: &[(&[&str], Act)] = &[
    (&["g", "g"], Act::Top),
    (&["]", "c"], Act::NextHunk),
    (&["[", "c"], Act::PrevHunk),
    (&["]"], Act::NextFile),
    (&["["], Act::PrevFile),
    (&["]", "l"], Act::NextLook),
    (&["[", "l"], Act::PrevLook),
    (&["]", "g"], Act::NextCommit),
    (&["[", "g"], Act::PrevCommit),
    (&["]", "d"], Act::NextThread),
    (&["[", "d"], Act::PrevThread),
    (&["z", "o"], Act::Open),
    (&["z", "k"], Act::OpenUp),
    (&["z", "j"], Act::OpenDown),
    (&["z", "a"], Act::FoldFile),
    (&["z", "R"], Act::ExpandAll),
    (&["z", "M"], Act::CollapseAll),
    (&["d", "d"], Act::NoteDelete),
    (&["space", "s"], Act::Rail),
    (&["space", "n"], Act::OpenNotes),
    (&["space", "f"], Act::OpenFiles),
    (&["space", "c"], Act::OpenCommits),
    (&["space", "g"], Act::OpenGrep),
    (&["space", "e"], Act::OpenSummary),
    (&["space", "t"], Act::TreeToggle),
    (&["space", "o"], Act::TreeFocus),
    (&["space", "w"], Act::ToggleWhitespace),
    (&["space", "h"], Act::ToggleTests),
    (&["space", "l"], Act::ToggleWrap),
    (&["space", "y"], Act::CycleStyle),
    (&["space", "v"], Act::ToggleLayout),
    (&["space", "d"], Act::ToggleDiscussion),
    (&["z", "l"], Act::ScrollRight),
    (&["z", "h"], Act::ScrollLeft),
    (&["space", "u"], Act::Mute),
    (&["space", "m"], Act::Map),
    (&["space", "p"], Act::WalkLayout),
    (&["space", "r"], Act::Notices),
];

/// One sequence of the table the sequencer reads: the tokens of its keys and what it does.
pub type Seq = (Vec<String>, Act);

/// The shipped sequences, as a table.
pub fn default_table() -> Vec<Seq> {
    BINDINGS.iter().map(|(keys, act)| (keys.iter().map(|k| (*k).to_owned()).collect(), *act)).collect()
}

thread_local! {
    /// The sequences this thread's window answers to: the shipped ones with the person's keys file over them (`Keymap::sequences`, handed here by
    /// `use_table` whenever a keymap is made current). Per thread, as the colour theme's is: a test's window is its own.
    static TABLE: std::cell::RefCell<std::rc::Rc<Vec<Seq>>> = std::cell::RefCell::new(std::rc::Rc::new(default_table()));
}

/// The table in force on this thread.
pub fn table() -> std::rc::Rc<Vec<Seq>> {
    TABLE.with(|t| t.borrow().clone())
}

/// Makes `table` the sequences this thread's views answer to.
pub fn use_table(table: Vec<Seq>) {
    TABLE.with(|t| *t.borrow_mut() = std::rc::Rc::new(table));
}

/// Prefixes with nothing bound on their own to fire. After `space` the next key is swallowed even when it starts nothing (a
/// stray `space` never turns the next key into a motion).
const RESERVED: &[&str] = &["space"];

/// The key as the sequencer names it (`j`, `G`, `]`, `space`, `ctrl-d`, `escape`, `enter`), or `None` for keys that
/// are never part of a sequence: Tab, bare modifiers, a platform shortcut (`cmd-`), function keys.
pub fn token_of(ev: &KeyEvent) -> Option<String> {
    let m = ev.mods;
    match &ev.key {
        Key::Escape => Some("escape".into()),
        Key::Enter => Some("enter".into()),
        Key::Text(t) if t.chars().count() == 1 => {
            let c = t.chars().next()?;
            // Ctrl+Alt is AltGr off macOS: what it types is plain text (`]` on many layouts).
            if m.ctrl && !m.alt {
                Some(format!("ctrl-{}", c.to_ascii_lowercase()))
            } else if m.logo && !m.ctrl {
                None
            } else if c == ' ' {
                Some("space".into())
            } else {
                Some(t.clone())
            }
        }
        // Ctrl-d off macOS arrives as the platform shortcut `d`; on macOS the platform shortcut is ⌘, not a key here.
        Key::Command(c) if m.ctrl => Some(format!("ctrl-{c}")),
        _ => None,
    }
}

/// What one key did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fed {
    /// Acts to run, in order.
    pub fired: Vec<Act>,
    /// The key was used (held as the start of a sequence, completed one, or swallowed): the caller does not handle
    /// it again. Not set when it did not continue a sequence: `] j` fires `]` and leaves `j` to the caller.
    pub taken: bool,
}

#[derive(Debug, Default)]
pub struct Sequencer {
    keys: Vec<String>,
    /// A complete binding waiting to see whether the next key continues it.
    held: Option<Act>,
    due: Option<f64>,
}

impl Sequencer {
    /// The keys typed so far in an unfinished sequence, as the footer shows them (`g`, `]`, `space`).
    pub fn pending(&self) -> String {
        self.keys.join(" ")
    }

    /// When [`Sequencer::lapse`] has something to do, on the clock `feed` was given.
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    /// Drops the keys without firing anything (the view changed mode, lost the keyboard, or closed).
    pub fn reset(&mut self) {
        *self = Sequencer::default();
    }

    /// Fires the held binding when its wait is over, and drops a prefix whose wait is.
    pub fn lapse(&mut self, now: f64) -> Option<Act> {
        if self.due.is_none_or(|due| now < due) {
            return None;
        }
        let held = self.held.take();
        self.reset();
        held
    }

    /// One key at `now` (seconds).
    pub fn feed(&mut self, token: &str, now: f64) -> Fed {
        let mut fired = Vec::new();
        if !self.keys.is_empty() {
            let mut sequence = self.keys.clone();
            sequence.push(token.to_owned());
            if self.step(sequence, now, &mut fired) {
                return Fed { fired, taken: true };
            }
            let (waiting, reserved) = (self.held.take(), RESERVED.contains(&self.keys[0].as_str()));
            self.reset();
            if token == "escape" {
                return Fed { fired, taken: true };
            }
            if reserved {
                return Fed { fired, taken: true };
            }
            fired.extend(waiting);
        }
        let taken = self.step(vec![token.to_owned()], now, &mut fired);
        Fed { fired, taken }
    }

    /// Whether `sequence` is held, or completed and fired.
    fn step(&mut self, sequence: Vec<String>, now: f64, fired: &mut Vec<Act>) -> bool {
        let table = table();
        let is = |keys: &[String]| keys.len() == sequence.len() && keys.iter().zip(&sequence).all(|(a, b)| a == b);
        let exact = table.iter().find(|(keys, _)| is(keys)).map(|(_, act)| *act);
        let longer = table.iter().any(|(keys, _)| keys.len() > sequence.len() && keys.iter().zip(&sequence).all(|(a, b)| a == b));
        let reserved = sequence.len() == 1 && RESERVED.contains(&sequence[0].as_str());
        if longer || reserved {
            self.due = Some(now + if exact.is_some() { HELD } else { PREFIX });
            self.held = exact;
            self.keys = sequence;
            return true;
        }
        match exact {
            Some(act) => {
                self.reset();
                fired.push(act);
                true
            }
            None => false,
        }
    }
}

/// The sequences for the keys help: the keys as typed, and what they do.
pub fn listing() -> Vec<(String, &'static str)> {
    let rows: &[(&str, &str)] = &[
        ("g g", "Go to the top"),
        ("] c", "Next hunk (the next block of a page in the Read layout, the next section in the Overview)"),
        ("[ c", "Previous hunk (the previous block of a page, the previous section)"),
        ("]", "Next file"),
        ("[", "Previous file"),
        ("] l", "Next step that asks for a close look (Look closely), in the diff's order"),
        ("[ l", "Previous step that asks for a close look"),
        ("] g", "Next source: the commits of the change from the oldest to the newest, then the uncommitted changes while the tree is dirty, then All changes"),
        ("[ g", "Previous source, the other way round: from All changes to the uncommitted changes, then the newest commit and so back"),
        ("] d", "Next thread of the request's discussion under a line (read-only: it is the forge's, and nothing you do to a thread is sent to it)"),
        ("[ d", "Previous thread of the request's discussion"),
        ("z o", "Show the unchanged lines or the code around a hunk"),
        ("z k", "On a bar of unchanged lines: show 20 more lines, up"),
        ("z j", "On a bar of unchanged lines: show 20 more lines, down"),
        ("z a", "Collapse or expand the file"),
        ("z R", "Show every line of every file: all the ranges of unchanged lines open (the next view's Expand all)"),
        ("z M", "Fold every range of unchanged lines again (the next view's Collapse all)"),
        ("d d", "Delete the note under the cursor"),
        ("space s", "Steps: move the keys into the list of steps, and back (there: j k move, Enter opens a step or a group of The rest, h closes a group, Enter on a file jumps to it)"),
        ("space n", "List the notes: j k move, Enter jumps to one, e edits it, d d deletes it"),
        ("space c", "Choose what to read: All changes, the uncommitted changes (HEAD against what is on disk, while the tree is dirty) or one commit of the change, by subject or id (the picker's footer: removed lines count in All changes only)"),
        ("space f", "Jump to any file of the repository (ctrl-p too)"),
        ("space g", "Search the whole repository"),
        ("space e", "The summary, and exporting the notes"),
        ("space t", "Show or hide the file tree beside the diff"),
        ("space w", "Hide the changes that are only whitespace, or show them (Diff options)"),
        ("space h", "Hide the test files (their lines stay in every total), or list them again (Diff options)"),
        ("space l", "Wrap long lines in the text column, or scroll them sideways (Diff options)"),
        ("space y", "Diff style: fill, bars, classic, in turn (Diff options)"),
        ("space v", "Layout: unified, or split with the old text left and the new right where the diff has room (Diff options)"),
        ("space d", "Show the request's discussion under the lines it is on, or hide it (Diff options)"),
        ("z l", "Scroll the code sideways to the right (both halves of a split row move together)"),
        ("z h", "Scroll the code sideways to the left"),
        ("space o", "Move the keys into the file tree and back: j k move, h l close or open a folder, Enter jumps to the file, / filters, Escape gives the keys back"),
        ("space u", "Mute the narration, or speak it (Walkthrough)"),
        ("space m", "Show or fold the Map of the Read layout (Walkthrough)"),
        ("space p", "The other Walkthrough layout: Read or Play (Walkthrough)"),
        ("space r", "Open the notices: newer commits, changed on disk, an old walkthrough, another target branch, each with its button"),
    ];
    rows.iter().map(|(k, a)| ((*k).to_owned(), *a)).collect()
}

/// The `space` keys of the Walkthrough's commands that have no single key in the keymap, as typed (`space u`): what tooltips and the palette draw for them.
pub fn sequence_label(action: &str, table: &[Seq]) -> Option<String> {
    let act = match action {
        "change.walk:mute" => Act::Mute,
        "change.walk:map" => Act::Map,
        "change.walk:layout" => Act::WalkLayout,
        "change.walk:steps" => Act::Rail,
        _ => return None,
    };
    table.iter().find(|(_, a)| *a == act).map(|(keys, _)| keys.join(" "))
}

/// `l` and `right` are `true`, `h` and `left` are `false`, with no modifier: what opens and closes a group of the rest in the rail.
pub(super) fn rail_expand_key(ev: &KeyEvent) -> Option<bool> {
    let m = ev.mods;
    if m.ctrl || m.alt || m.logo || m.shift {
        return None;
    }
    match &ev.key {
        Key::Right => Some(true),
        Key::Left => Some(false),
        Key::Text(t) if t == "l" => Some(true),
        Key::Text(t) if t == "h" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn feed(s: &mut Sequencer, token: &str, now: f64) -> Vec<Act> {
        let fed = s.feed(token, now);
        assert!(fed.taken || fed.fired.len() <= 1, "{fed:?}");
        fed.fired
    }

    #[test]
    fn g_g_fires_on_the_second_g_and_a_lone_g_fires_nothing() {
        let mut s = Sequencer::default();
        assert_eq!(s.feed("g", 0.0), Fed { fired: vec![], taken: true });
        assert_eq!(s.pending(), "g");
        assert_eq!(s.feed("g", 0.1), Fed { fired: vec![Act::Top], taken: true });
        assert_eq!(s.pending(), "");
        s.feed("g", 1.0);
        assert_eq!(s.lapse(2.999), None, "a prefix with nothing of its own waits two seconds");
        assert_eq!(s.lapse(3.0), None, "and then lapses without firing");
        assert_eq!(s.pending(), "");
    }

    #[test]
    fn bracket_l_fires_the_look_jump_and_does_not_take_the_bracket_s_own_meaning_with_it() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(s.feed("l", 0.1), Fed { fired: vec![Act::NextLook], taken: true });
        assert_eq!(s.pending(), "");
        s.feed("[", 1.0);
        assert_eq!(s.feed("l", 1.1), Fed { fired: vec![Act::PrevLook], taken: true });
        // A bare bracket still waits and fires the file jump; `] c` is still the hunk jump.
        s.feed("]", 2.0);
        assert_eq!(s.lapse(2.25), Some(Act::NextFile));
        s.feed("]", 3.0);
        assert_eq!(s.feed("c", 3.1), Fed { fired: vec![Act::NextHunk], taken: true });
        // Every sequence is listed in the keys help, `] l` and `[ l` included.
        let help: Vec<String> = listing().into_iter().map(|(k, _)| k).collect();
        assert!(help.contains(&"] l".to_owned()) && help.contains(&"[ l".to_owned()));
    }

    #[test]
    fn a_bare_bracket_fires_after_the_wait_and_not_before() {
        let mut s = Sequencer::default();
        assert!(s.feed("]", 10.0).taken);
        assert_eq!(s.due(), Some(10.25));
        assert_eq!(s.lapse(10.249), None);
        assert_eq!(s.pending(), "]");
        assert_eq!(s.lapse(10.25), Some(Act::NextFile));
        assert_eq!(s.lapse(12.0), None, "once");
        assert_eq!(s.pending(), "");
    }

    #[test]
    fn bracket_c_is_the_hunk_jump_only() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(s.feed("c", 0.1), Fed { fired: vec![Act::NextHunk], taken: true });
        assert_eq!(s.lapse(5.0), None, "the held ] does not fire afterwards");
        s.feed("[", 1.0);
        assert_eq!(feed(&mut s, "c", 1.1), [Act::PrevHunk]);
    }

    #[test]
    fn bracket_then_j_is_the_file_jump_at_once_and_then_j_for_the_caller() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(s.feed("j", 0.1), Fed { fired: vec![Act::NextFile], taken: false });
        assert_eq!(s.lapse(5.0), None);
        // The same for an unbound key: it is left alone.
        s.feed("[", 1.0);
        assert_eq!(s.feed("x", 1.05), Fed { fired: vec![Act::PrevFile], taken: false });
    }

    #[test]
    fn bracket_bracket_fires_the_first_at_once_and_the_second_when_its_own_wait_ends() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(s.feed("]", 0.1), Fed { fired: vec![Act::NextFile], taken: true });
        assert_eq!(s.pending(), "]", "the second is held now");
        assert_eq!(s.lapse(0.34), None);
        assert_eq!(s.lapse(0.35), Some(Act::NextFile));
    }

    #[test]
    fn z_o_and_z_a_and_a_z_that_goes_nowhere() {
        let mut s = Sequencer::default();
        s.feed("z", 0.0);
        assert_eq!(feed(&mut s, "o", 0.1), [Act::Open]);
        s.feed("z", 1.0);
        assert_eq!(feed(&mut s, "a", 1.1), [Act::FoldFile]);
        // z k and z j open a chunk of a bar up and down.
        s.feed("z", 1.5);
        assert_eq!(feed(&mut s, "k", 1.6), [Act::OpenUp]);
        s.feed("z", 1.7);
        assert_eq!(feed(&mut s, "j", 1.8), [Act::OpenDown]);
        // z then q: nothing fires, and q is handled on its own.
        s.feed("z", 2.0);
        assert_eq!(s.feed("q", 2.1), Fed { fired: vec![], taken: false });
        assert_eq!(s.pending(), "");
        // g then G: the G is a motion of its own.
        s.feed("g", 3.0);
        assert_eq!(s.feed("G", 3.1), Fed { fired: vec![], taken: false });
    }

    #[test]
    fn escape_drops_the_pending_keys_without_firing_them_and_is_not_a_close() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(s.feed("escape", 0.1), Fed { fired: vec![], taken: true });
        assert_eq!(s.lapse(5.0), None);
        assert_eq!(s.pending(), "");
        // With nothing pending it is not the sequencer's.
        assert_eq!(s.feed("escape", 6.0), Fed { fired: vec![], taken: false });
    }

    #[test]
    fn space_is_reserved_and_swallows_the_key_after_it() {
        let mut s = Sequencer::default();
        assert!(s.feed("space", 0.0).taken);
        assert_eq!(s.pending(), "space");
        assert_eq!(s.feed("j", 1.999), Fed { fired: vec![], taken: true }, "inside the wait the next key is part of the reserved prefix");
        assert_eq!(s.pending(), "");
        s.feed("space", 5.0);
        assert_eq!(s.lapse(7.0), None, "after two seconds it lapses");
        assert_eq!(s.feed("j", 7.1), Fed { fired: vec![], taken: false }, "and the next key is a motion again");
    }

    #[test]
    fn space_keys_open_the_panels_and_any_other_key_after_space_is_swallowed() {
        let mut s = Sequencer::default();
        s.feed("space", 0.0);
        assert_eq!(s.feed("s", 0.5), Fed { fired: vec![Act::Rail], taken: true });
        assert_eq!(s.pending(), "");
        for (key, act) in [("n", Act::OpenNotes), ("f", Act::OpenFiles), ("c", Act::OpenCommits), ("g", Act::OpenGrep), ("e", Act::OpenSummary), ("t", Act::TreeToggle), ("o", Act::TreeFocus), ("w", Act::ToggleWhitespace), ("h", Act::ToggleTests), ("l", Act::ToggleWrap), ("y", Act::CycleStyle), ("v", Act::ToggleLayout)] {
            s.feed("space", 1.0);
            assert_eq!(s.feed(key, 1.1), Fed { fired: vec![act], taken: true }, "space {key}");
            assert_eq!(s.pending(), "");
        }
        // A bare `s` is nothing, and `space` then another key still does nothing but swallow it.
        assert_eq!(s.feed("s", 2.0), Fed::default());
        s.feed("space", 3.0);
        assert_eq!(s.feed("x", 3.1), Fed { fired: vec![], taken: true });
    }

    #[test]
    fn d_d_deletes_a_note_and_a_d_that_goes_nowhere_leaves_the_next_key_to_the_caller() {
        let mut s = Sequencer::default();
        assert_eq!(s.feed("d", 0.0), Fed { fired: vec![], taken: true });
        assert_eq!(s.pending(), "d");
        assert_eq!(s.feed("d", 0.1), Fed { fired: vec![Act::NoteDelete], taken: true });
        s.feed("d", 1.0);
        assert_eq!(s.feed("j", 1.1), Fed { fired: vec![], taken: false }, "d then j: the j is a motion");
        s.feed("d", 2.0);
        assert_eq!(s.lapse(4.0), None, "a lone d lapses after two seconds and does nothing");
        assert_eq!(s.pending(), "");
    }

    #[test]
    fn the_mark_commands_name_a_hunk_or_a_file() {
        assert_eq!(Act::mark("hunk"), Some(Act::MarkHunk));
        assert_eq!(Act::mark("file"), Some(Act::MarkFile));
        assert_eq!(Act::mark("all"), None);
    }

    #[test]
    fn keys_outside_every_sequence_are_not_taken() {
        let mut s = Sequencer::default();
        for token in ["j", "k", "G", "n", "N", "/", "q", "ctrl-d", "enter", "1"] {
            assert_eq!(s.feed(token, 0.0), Fed::default(), "{token}");
        }
    }

    fn ev(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn keys_become_tokens_and_tab_and_platform_shortcuts_never_do() {
        let none = Mods::default();
        let shift = Mods { shift: true, ..none };
        let ctrl = Mods { ctrl: true, cmd: !cfg!(target_os = "macos"), ..none };
        let altgr = Mods { ctrl: true, alt: true, cmd: !cfg!(target_os = "macos"), ..none };
        let mac_cmd = Mods { cmd: true, logo: true, ..none };
        assert_eq!(token_of(&ev(Key::Text("j".into()), none)).as_deref(), Some("j"));
        assert_eq!(token_of(&ev(Key::Text("G".into()), shift)).as_deref(), Some("G"));
        assert_eq!(token_of(&ev(Key::Text(" ".into()), none)).as_deref(), Some("space"));
        assert_eq!(token_of(&ev(Key::Text("d".into()), ctrl)).as_deref(), Some("ctrl-d"));
        assert_eq!(token_of(&ev(Key::Command('d'), ctrl)).as_deref(), Some("ctrl-d"));
        assert_eq!(token_of(&ev(Key::Text("]".into()), altgr)).as_deref(), Some("]"), "AltGr types a character");
        assert_eq!(token_of(&ev(Key::Escape, none)).as_deref(), Some("escape"));
        assert_eq!(token_of(&ev(Key::Enter, none)).as_deref(), Some("enter"));
        assert_eq!(token_of(&ev(Key::Tab, none)), None, "Tab is never bound");
        assert_eq!(token_of(&ev(Key::Tab, shift)), None);
        assert_eq!(token_of(&ev(Key::Command('t'), mac_cmd)), None, "a platform shortcut stays the global keymap's");
        assert_eq!(token_of(&ev(Key::Function(2), none)), None);
    }

    #[test]
    fn the_listing_names_every_sequence() {
        let all: String = listing().iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join("|");
        for keys in ["g g", "] c", "[ c", "z o", "z a", "space"] {
            assert!(all.contains(keys), "{keys} in {all}");
        }
    }

    #[test]
    fn bracket_g_goes_to_a_commit_and_the_keys_it_used_to_be_are_still_what_they_were() {
        let mut s = Sequencer::default();
        s.feed("]", 0.0);
        assert_eq!(feed(&mut s, "g", 0.1), [Act::NextCommit]);
        s.feed("[", 1.0);
        assert_eq!(feed(&mut s, "g", 1.1), [Act::PrevCommit]);
        // A bare `]` still waits and is the next file; `] j` is the next file and then down, as before.
        s.feed("]", 2.0);
        assert_eq!(s.lapse(2.3), Some(Act::NextFile));
        s.feed("]", 3.0);
        assert_eq!(s.feed("j", 3.1), Fed { fired: vec![Act::NextFile], taken: false });
        // A `g` after nothing is the start of `g g`, not a commit.
        assert_eq!(s.feed("g", 4.0), Fed { fired: vec![], taken: true });
        assert_eq!(feed(&mut s, "g", 4.1), [Act::Top]);
    }

    #[test]
    fn no_sequence_is_bound_twice_and_each_one_is_in_the_keys_help() {
        let help = listing();
        for (i, (keys, act)) in BINDINGS.iter().enumerate() {
            assert!(BINDINGS[i + 1..].iter().all(|(other, _)| other != keys), "{keys:?} is bound twice");
            assert!(BINDINGS[..i].iter().all(|(_, other)| other != act), "{act:?} is bound to two sequences");
            let said = keys.join(" ");
            assert!(help.iter().any(|(k, _)| *k == said), "{said} is not in the keys help: {help:?}");
        }
        assert_eq!(help.len(), BINDINGS.len(), "the help has a row for every sequence and no other");
    }
}
