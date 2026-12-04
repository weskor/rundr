//! Open in, in the window: the feature's host (`rundr_feature_open_in::OpenInHost`) on the state, the places a menu opens from what the window knows (a space's folder, a
//! terminal's working directory, a tab's, a file or line of the Changes view: [`Spot`]) and the Changes view's own menu.
//!
//! The rows, the pick and the editors are the feature's (`crates/features/open-in`); only what needs the window's state is here.

use crate::change::ChangeView;
use rundr_change::commits::Source;
use rundr_change::rows::Row;
use rundr_feature_open_in::menu::{COPY, DELETED, InPane, NOT_THERE, Place, add, pick};
use rundr_feature_open_in::{Choice, OpenInHost, Target};
use crate::state::Rundr;
use opencode_ui::popup::Menu;
use rune::Tx;
use rune_kit::diff::{FileDiff, FileStatus, Hunk, LineKind};
use std::path::Path;

impl OpenInHost for Rundr {
    fn open_in_pane(&mut self, at: &InPane, tx: &mut Tx) -> Result<(), String> {
        rundr_feature_files::files_open_path(self, &at.space, &at.path, at.line, false, false, tx)
    }
}

impl Rundr {
    /// Opens `target` with `choice`, through the launcher. A program that cannot be started is a toast with the reason (and "Copy details"); nothing waits.
    pub fn open_in_run(&mut self, choice: Choice, target: &Target) {
        rundr_feature_open_in::menu::run(self, choice, target);
    }

    /// The command `app.open_in`: opens what the window is on in `with` (an editor's id, `custom`, `files`, or the preferred editor). The error says why not.
    pub fn open_in_command(&mut self, with: Option<&str>) -> Result<(), String> {
        let place = self.open_in_here();
        rundr_feature_open_in::menu::command(self, place, with)
    }
}

/// Where a press in the Changes view is: a row of the diff or the buffer, or a file or folder of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// A row of the Changes view's code view, by its key (`df3.n12`: line 12 of the new text of the fourth file).
    Key(String),
    /// A row of the view (a file's header, a hunk, a line, a line of the buffer), by its index.
    Row(usize),
    /// A file or folder of the tree, by its path in the repository.
    Path(String),
    /// A file's header in the Changes view, by its number in the diff.
    File(usize),
}

// ---- the places -------------------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// A space's folder: what its menu opens. Nothing for a space the model has no folder for.
    pub fn open_in_space(&self, space: &str) -> Option<Place> {
        let sp = self.model.space(space)?;
        if self.change_is_remote(space) {
            return Some(Place::remote());
        }
        (!sp.folder.is_empty()).then(|| Place::folder(&sp.folder))
    }

    /// The working directory of the terminal at `address`, where it is known and the terminal is on this computer.
    pub fn open_in_terminal(&self, address: &str) -> Option<Place> {
        if address.contains('/') {
            return Some(Place::remote());
        }
        self.cwds.get(address).filter(|c| !c.is_empty()).map(|cwd| Place::folder(cwd))
    }

    /// A tab's: the folder of its focused pane, else the space's.
    pub fn open_in_tab(&self, tab: &str) -> Option<Place> {
        let space = self.model.space_of(tab)?;
        if self.change_is_remote(&space.id) {
            return Some(Place::remote());
        }
        let pane_cwd = space.tabs.iter().find(|t| t.id == tab).and_then(|t| t.focused_pane()).and_then(|p| self.model.address_of(&p)).filter(|a| !a.contains('/')).and_then(|a| self.cwds.get(&a)).filter(|c| !c.is_empty());
        match pane_cwd {
            Some(cwd) => Some(Place::folder(cwd)),
            None => self.open_in_space(&space.id),
        }
    }

    /// A file, a folder or a place in a file of the Changes view of `space`.
    pub fn open_in_change(&self, space: &str, spot: &Spot) -> Option<Place> {
        let mut place = self.changes.get(space)?.open_in_place(spot)?;
        // A file of this space's folder can also be opened in the Files pane.
        if let Target::File { path, line } = &place.target
            && let Some(rel) = rundr_feature_files::files_rel_of(self, space, Path::new(path))
        {
            place.pane = Some(InPane { space: space.to_owned(), path: rel, line: *line });
        }
        Some(place)
    }

    /// What the window is on, for the command: the Changes view's file and line where it is in front and has one under the cursor, else the working directory
    /// of the focused terminal, else the selected space's folder.
    pub fn open_in_here(&self) -> Option<Place> {
        let space = self.model.active.clone()?;
        if let Some(front) = self.change_front().map(str::to_owned)
            && let Some(v) = self.changes.get(&front)
            && let Some(place) = v.open_in_place(&Spot::Row(v.nav.cursor))
        {
            return Some(place);
        }
        if self.change_is_remote(&space) {
            return Some(Place::remote());
        }
        let focused = self.model.space(&space).and_then(|p| p.active_tab()).and_then(|t| t.focused_pane()).and_then(|p| self.model.address_of(&p));
        focused.and_then(|a| self.open_in_terminal(&a)).or_else(|| self.open_in_space(&space))
    }
}

/// The lines of `file`'s hunk `h`, the new line number of line `i`: its own, or where the lines after it start (a removed line is between two of the new text).
fn new_line(hunk: &Hunk, i: usize) -> u32 {
    hunk.lines.iter().skip(i).find_map(|l| l.new).or_else(|| hunk.lines.iter().take(i).rev().find_map(|l| l.new).map(|n| n + 1)).unwrap_or(hunk.new_start.max(1))
}

/// The line of the first change in `hunk`, in the new text.
fn hunk_line(hunk: &Hunk) -> u32 {
    hunk.lines.iter().position(|l| l.kind != LineKind::Context).map_or(hunk.new_start.max(1), |i| new_line(hunk, i))
}

/// The first change of `file`, in the new text.
fn file_line(file: &FileDiff) -> Option<u32> {
    file.hunks.first().map(hunk_line)
}

/// A row's key of the diff in the code view (`df3.n12`) as the file's number and what follows it (`.n12`).
fn diff_key(key: &str) -> Option<(usize, &str)> {
    let rest = key.strip_prefix("df")?;
    let end = rest.find('.').unwrap_or(rest.len());
    Some((rest[..end].parse().ok()?, &rest[end..]))
}

/// The new line number a line of the old text has, where the lines in between are neither added nor removed: the old number moved by what the hunks before it
/// added and removed.
fn new_of_old(file: &FileDiff, old: u32) -> u32 {
    let mut shift: i64 = 0;
    for hunk in &file.hunks {
        if old < hunk.old_start {
            break;
        }
        if old < hunk.old_start + hunk.old_count {
            return hunk.lines.iter().find(|l| l.old == Some(old)).and_then(|l| l.new).unwrap_or(hunk.new_start.max(1));
        }
        shift = i64::from(hunk.new_start + hunk.new_count) - i64::from(hunk.old_start + hunk.old_count);
    }
    u32::try_from(i64::from(old) + shift).unwrap_or(1).max(1)
}

/// The line in the new text a row of the diff with key `tail` (what follows `df<file>`) is on: a line's own, the first change of a hunk or a bar's hunk, the
/// file's first change for its header.
fn line_of(file: &FileDiff, tail: &str) -> Option<u32> {
    let number = |rest: &str| rest.parse::<u32>().ok();
    let hunk = |n: &str| number(n).and_then(|n| file.hunks.get(n as usize)).map(hunk_line);
    if let Some(n) = tail.strip_prefix(".n") {
        return number(n);
    }
    if let Some(n) = tail.strip_prefix(".c") {
        return number(n).map(|old| new_of_old(file, old));
    }
    if let Some(n) = tail.strip_prefix(".o") {
        let old = number(n)?;
        return file.hunks.iter().find_map(|h| h.lines.iter().position(|l| l.kind == LineKind::Removed && l.old == Some(old)).map(|i| new_line(h, i)));
    }
    match tail.get(..2) {
        Some(".g" | ".s" | ".w") => hunk(&tail[2..]).or_else(|| file_line(file)),
        _ => file_line(file),
    }
}

/// Where an Open in menu's row on the Changes view opens (the model's `Change` is a foreign type here, so this is a trait on it).
pub trait OpenInPlace {
    /// The place at `spot`: the file or folder in the working tree, at the line the row is on where that is the line in the working tree's copy.
    fn open_in_place(&self, spot: &Spot) -> Option<Place>;
}

impl OpenInPlace for ChangeView {
    /// The place at `spot`: the file or folder in the working tree, at the line the row is on where that is the line in the working tree's copy.
    fn open_in_place(&self, spot: &Spot) -> Option<Place> {
        let root = self.all_ref().subject.change.as_ref().map(|c| c.repo_root.clone()).filter(|r| !r.is_empty())?;
        let (path, line, dir, deleted) = match spot {
            Spot::Path(path) => {
                let node = self.browse.tree.model.get(path)?;
                let deleted = !node.dir && node.data.as_ref().is_some_and(|e| e.mark == Some(rundr_change::tree::Mark::Deleted));
                (path.clone(), None, node.dir, deleted)
            }
            Spot::File(f) => {
                let file = self.body.diff.files().get(*f)?;
                (file.path().to_owned(), file_line(file), false, file.status == FileStatus::Deleted)
            }
            Spot::Key(key) => {
                let (f, tail) = diff_key(key)?;
                let file = self.body.diff.files().get(f)?;
                (file.path().to_owned(), line_of(file, tail), false, file.status == FileStatus::Deleted)
            }
            Spot::Row(i) => match self.row(*i)? {
                Row::Code { no } => (self.browse.buffer.as_ref()?.path.clone(), Some(no), false, false),
                row => {
                    let file = self.body.diff.files().get(row.file())?;
                    let line = match row {
                        Row::File(_) | Row::Note(_) | Row::Bar { .. } => file_line(file),
                        Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => file.hunks.get(h as usize).map(hunk_line),
                        Row::Line { h, i, .. } => file.hunks.get(h as usize).map(|hunk| new_line(hunk, i as usize)),
                        Row::Ctx { new, .. } => Some(new),
                        Row::Code { .. } => None,
                    };
                    (file.path().to_owned(), line, false, file.status == FileStatus::Deleted)
                }
            },
        };
        let full = Path::new(&root).join(&path);
        let full_text = full.to_string_lossy().into_owned();
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        if dir {
            let off = (!full.is_dir()).then(|| NOT_THERE.to_owned());
            return Some(Place { target: Target::Folder(full_text), shown: Some(name), off, pane: None });
        }
        let off = if deleted {
            Some(DELETED.to_owned())
        } else if !full.is_file() {
            Some(NOT_THERE.to_owned())
        } else {
            None
        };
        // The line is the working tree's own where the view is the working tree, and where the view is the change and the working tree has nothing of its own on
        // top of it (none is known); a commit's view is of a revision that is not what is on disk.
        let exact = match self.subject.source {
            Source::Worktree | Source::Since(_) => true,
            Source::All => self.all_ref().subject.worktree.dirty().is_none(),
            Source::Commit(_) => false,
        };
        let line = line.filter(|_| exact);
        let shown = match line {
            Some(line) => format!("{name}:{line}"),
            None if line_wanted(spot) => format!("{name} \u{b7} {COPY}"),
            None => name,
        };
        Some(Place { target: Target::File { path: full_text, line }, shown: Some(shown), off, pane: None })
    }
}

/// Whether the spot is one that has a line (a tree row has none, so its menu says nothing of the working tree's copy).
fn line_wanted(spot: &Spot) -> bool {
    !matches!(spot, Spot::Path(_))
}

/// A menu of the Changes view for `spot`, at the press: the rows titled by what they would open.
pub fn changes(s: &mut Rundr, spot: Spot, at: [f32; 2], tx: &mut Tx) {
    let Some(space) = s.change_front().map(str::to_owned) else { return };
    let Some(place) = s.open_in_change(&space, &spot) else { return };
    let mut menu = Menu::new("Open in").min_width(260.0);
    if let Some(shown) = &place.shown {
        menu = menu.group(shown.clone());
    }
    let menu = add(s, menu, &place);
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let Some(id) = picked {
            pick(s, id, &place, tx);
        }
    });
}

/// [`changes`] for what is under a right-click on the Changes view's code (the diff's lines and the buffer's): the line it is on, by the key of the row the
/// code view gave it; a press on nothing that has a line is on the cursor's.
pub fn at_pointer(at: [f32; 2], tx: &mut Tx) {
    // Within the view's own content: the card's keyboard ring, an overlay over all of it, is not what is under the pointer.
    tx.element_at_in("change-card", at[0], at[1], move |s: &mut Rundr, picked: Option<rune::Picked>, tx: &mut Tx| {
        let under = picked.as_ref().and_then(|p| spot_in(p.path()));
        let Some(spot) = under.or_else(|| s.change_front().and_then(|id| s.changes.get(id)).map(|v| Spot::Row(v.nav.cursor))) else { return };
        changes(s, spot, at, tx);
    });
}

/// The row of the code view an element's path goes through: the diff's (`df<file>` and what follows) or the buffer's line (`cl<n>`).
fn spot_in(path: &str) -> Option<Spot> {
    path.split('/').rev().find_map(|segment| {
        if segment.strip_prefix("df").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) {
            return Some(Spot::Key(segment.to_owned()));
        }
        segment.strip_prefix("cl").and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).map(|n| Spot::Row(n - 1))
    })
}

