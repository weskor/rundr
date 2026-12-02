//! Open in, where it appears: the rows a menu has for a [`Place`] (the folder of a space, the working directory of a pane, a file of the Changes view at a
//! line), what a pick of one does, and the command `app.open_in` that acts on whatever the window is on.
//!
//! A menu of the space, the terminal or the tab has three rows added to it: "Open in <the editor you prefer>", "Open in" with every editor found (and your own
//! command) and "Show in the file manager". The Changes view's file headers, tree rows and whole-file buffer open a menu of just these (`changes`), titled by
//! what it would open (`parse.rs:42`). Where nothing can be opened the rows are there and off, saying why on the first: a space on another machine ("Only
//! for spaces on this computer"), a file the change deleted ("Deleted in this change"), a file that is not in the working tree. Where nothing is known
//! (a terminal whose folder is not known) they are not there at all.
//!
//! The file opened is always the one in the working tree, never the revision the view shows: in a commit's view, or while the working tree has changes of
//! its own that may have moved the lines, the line is left out and the menu's title says it is the working tree's copy.

use super::{Choice, Found, Platform, Target, installed, name_of, plan, preferred};
use crate::change::commits::Source;
use crate::change::rows::Row;
use crate::change::ChangeView;
use crate::state::Rundr;
use opencode_ui::popup::{Item, Menu};
use rune::Tx;
use rune_kit::diff::{FileDiff, FileStatus, Hunk, LineKind};
use rune_theme_opencode::icons as ic;
use std::path::Path;

/// Why a space on another machine has nothing to open: its folders are not on this computer.
pub const ONLY_HERE: &str = "Only for spaces on this computer";
/// Why a file the change deleted has nothing to open.
pub const DELETED: &str = "Deleted in this change";
/// Why a file or folder that is not on this computer's disk has nothing to open.
pub const NOT_THERE: &str = "Not in the working tree";
/// Why a folder that is gone has nothing to open.
pub const FOLDER_GONE: &str = "The folder is gone";
/// What the menu's title says of a file whose line is not known to be right.
pub const COPY: &str = "working tree copy";

/// The ids of the rows.
pub const PREFERRED: &str = "open-preferred";
pub const SUBMENU: &str = "open-in";
pub const FILES: &str = "open-files";
pub const CUSTOM: &str = "open-custom";
pub const NONE: &str = "open-none";
/// "Open in rundr": the Files pane (the file at a line), beside the editors.
pub const RUNDR: &str = "open-rundr";
const APP_PREFIX: &str = "open-app-";

/// Where a file is in the Files pane of a space: what "Open in rundr" opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InPane {
    pub space: String,
    /// Relative to the space's folder, `/`-separated.
    pub path: String,
    pub line: Option<u32>,
}

/// What the rows of a menu are about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub target: Target,
    /// What a Changes menu is titled: `parse.rs:42`, `parse.rs · working tree copy`, `src`.
    pub shown: Option<String>,
    /// Why nothing can be opened here, if so: the rows are off and the first says it.
    pub off: Option<String>,
    /// Where the Files pane would open it, for a file of a space on this computer: the menu has "Open in rundr" first.
    pub pane: Option<InPane>,
}

impl Place {
    pub fn folder(path: &str) -> Place {
        let off = (!Path::new(path).is_dir()).then(|| FOLDER_GONE.to_owned());
        Place { target: Target::Folder(path.to_owned()), shown: None, off, pane: None }
    }

    /// What a place on another machine is: something to say why nothing can be done with it.
    fn remote() -> Place {
        Place { target: Target::Folder(String::new()), shown: None, off: Some(ONLY_HERE.to_owned()), pane: None }
    }

    /// A file of the working tree of `space` (the Files pane's own, a terminal's link): the file at `line`, in the editor or in the pane.
    pub fn file(path: &str, line: Option<u32>, pane: Option<InPane>) -> Place {
        let off = (!Path::new(path).is_file()).then(|| NOT_THERE.to_owned());
        let name = path.rsplit('/').next().unwrap_or(path);
        let shown = Some(match line {
            Some(line) => format!("{name}:{line}"),
            None => name.to_owned(),
        });
        Place { target: Target::File { path: path.to_owned(), line }, shown, off, pane }
    }
}

/// Where a press in the Changes view is: a row of the diff or the buffer, or a file or folder of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// A row of the `next` view's code view, by its key (`df3.n12`: line 12 of the new text of the fourth file).
    Key(String),
    /// A row of the view (a file's header, a hunk, a line, a line of the buffer), by its index.
    Row(usize),
    /// A file or folder of the tree, by its path in the repository.
    Path(String),
    /// A file's header in the `next` view, by its number in the diff.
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
            && let Some(rel) = self.files_rel_of(space, Path::new(path))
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
            && let Some(place) = v.open_in_place(&Spot::Row(v.cursor))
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

impl ChangeView {
    /// The place at `spot`: the file or folder in the working tree, at the line the row is on where that is the line in the working tree's copy.
    pub fn open_in_place(&self, spot: &Spot) -> Option<Place> {
        let root = self.all_ref().change.as_ref().map(|c| c.repo_root.clone()).filter(|r| !r.is_empty())?;
        let (path, line, dir, deleted) = match spot {
            Spot::Path(path) => {
                let node = self.tree.model.get(path)?;
                let deleted = !node.dir && node.data.as_ref().is_some_and(|e| e.mark == Some(crate::change::tree::Mark::Deleted));
                (path.clone(), None, node.dir, deleted)
            }
            Spot::File(f) => {
                let file = self.diff.files().get(*f)?;
                (file.path().to_owned(), file_line(file), false, file.status == FileStatus::Deleted)
            }
            Spot::Key(key) => {
                let (f, tail) = diff_key(key)?;
                let file = self.diff.files().get(f)?;
                (file.path().to_owned(), line_of(file, tail), false, file.status == FileStatus::Deleted)
            }
            Spot::Row(i) => match self.row(*i)? {
                Row::Code { no } => (self.buffer.as_ref()?.path.clone(), Some(no), false, false),
                Row::HiddenTests { .. } => return None,
                row => {
                    let file = self.diff.files().get(row.file())?;
                    let line = match row {
                        Row::File(_) | Row::Note(_) | Row::Bar { .. } => file_line(file),
                        Row::Hunk { h, .. } | Row::Ws { h, .. } | Row::Saved { h, .. } | Row::Thread { h, .. } | Row::Compose { h, .. } => file.hunks.get(h as usize).map(hunk_line),
                        Row::Line { h, i, .. } => file.hunks.get(h as usize).map(|hunk| new_line(hunk, i as usize)),
                        Row::Ctx { new, .. } => Some(new),
                        Row::Code { .. } | Row::HiddenTests { .. } => None,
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
        let exact = match self.source {
            Source::Worktree | Source::Since(_) => true,
            Source::All => self.all_ref().worktree.dirty().is_none(),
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

// ---- the rows -----------------------------------------------------------------------------------------------------------------------------------

/// The editors installed, and what the setting comes to for them.
pub(crate) fn state(s: &Rundr) -> (Vec<Found>, Choice, bool) {
    let found = installed();
    let custom_ok = super::parse_custom(&s.settings.open_in_custom).is_ok();
    let choice = preferred(&s.settings.open_in, &s.settings.open_in_custom, &found);
    (found, choice, custom_ok)
}

fn app_row(id: &'static str) -> Item {
    let app = super::app(id);
    Item::new(format!("{APP_PREFIX}{id}"), app.map_or(id, |a| a.label)).app_icon(app.map_or("", |a| a.icon))
}

/// Adds the rows of Open in for `place` to `menu`: "Open in <editor>", "Open in" with the choices, "Show in the file manager".
pub fn add(s: &Rundr, menu: Menu, place: &Place) -> Menu {
    let (found, choice, custom_ok) = state(s);
    let on = place.off.is_none();
    let choices = found.len() + usize::from(custom_ok);
    // The reason nothing can be opened is said once, on the first row of the three.
    let mut why = place.off.clone();
    let mut say = |item: Item| match why.take() {
        Some(reason) => item.hint(reason),
        None => item,
    };
    let mut menu = menu;
    if place.pane.is_some() {
        menu = menu.item(say(Item::new(RUNDR, "Open in rundr").icon(&ic::FILETREE).enabled(on)));
    }
    if choices == 0 {
        let none = Item::new(NONE, "Open in an editor").icon(&ic::CODE).enabled(false).hint("None found: add one in Settings");
        menu = menu.item(say(none));
    } else {
        let first = Item::new(PREFERRED, format!("Open in {}", name_of(choice, Platform::current()))).enabled(on);
        let first = match choice {
            Choice::App(id) => first.app_icon(super::app(id).map_or("", |a| a.icon)),
            _ => first.icon(&ic::CODE),
        };
        menu = menu.item(say(first));
        if choices >= 2 {
            let mut sub = Menu::new("Open in").min_width(200.0);
            for f in &found {
                sub = sub.item(app_row(f.id).checked(choice == Choice::App(f.id)));
            }
            if custom_ok {
                sub = sub.item(Item::new(CUSTOM, "Custom command").icon(&ic::CODE).checked(choice == Choice::Custom));
            }
            menu = if on { menu.submenu_icon(SUBMENU, "Open in", &ic::OPEN_FILE, sub) } else { menu.submenu_enabled(SUBMENU, "Open in", false, sub) };
        }
    }
    let files = Item::new(FILES, format!("Show in {}", Platform::current().file_manager())).app_icon(super::FILE_MANAGER_ICON).enabled(on);
    menu.item(say(files))
}

/// A menu's own pick: whether `id` was one of the rows added by [`add`], and what it did.
pub fn pick(s: &mut Rundr, id: &str, place: &Place, tx: &mut Tx) -> bool {
    if id == RUNDR {
        if let Some(at) = &place.pane
            && let Err(why) = s.files_open_path(&at.space, &at.path, at.line, false, false, tx)
        {
            s.toast("Files", why, false, None);
        }
        return true;
    }
    let (found, choice, _) = state(s);
    let choice = match id {
        PREFERRED => choice,
        FILES => Choice::Files,
        CUSTOM => Choice::Custom,
        _ => match id.strip_prefix(APP_PREFIX).and_then(|a| found.iter().find(|f| f.id == a)) {
            Some(f) => Choice::App(f.id),
            None => return false,
        },
    };
    s.open_in_run(choice, &place.target);
    true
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

/// [`changes`] for what is under a right-click on the `next` view's code (the diff's lines and the buffer's): the line it is on, by the key of the row the
/// code view gave it; a press on nothing that has a line is on the cursor's.
pub fn at_pointer(at: [f32; 2], tx: &mut Tx) {
    tx.element_at(at[0], at[1], move |s: &mut Rundr, picked: Option<rune::Picked>, tx: &mut Tx| {
        let under = picked.as_ref().and_then(|p| spot_in(p.path()));
        let Some(spot) = under.or_else(|| s.change_front().and_then(|id| s.changes.get(id)).map(|v| Spot::Row(v.cursor))) else { return };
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

// ---- doing it ------------------------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// Opens `target` with `choice`, through the launcher. A program that cannot be started is a toast with the reason (and "Copy details"); nothing waits.
    pub fn open_in_run(&mut self, choice: Choice, target: &Target) {
        let found = installed();
        let launched = plan(choice, target, &found, &self.settings.open_in_custom, Platform::current()).and_then(|l| super::launch(&l).map_err(|why| format!("{}: {why}", l.program)));
        if let Err(why) = launched {
            self.toast(format!("Couldn't open in {}", name_of(choice, Platform::current())), why, true, None);
        }
    }

    /// The command `app.open_in`: opens what the window is on in `with` (an editor's id, `custom`, `files`, or the preferred editor). The error says why not.
    pub fn open_in_command(&mut self, with: Option<&str>) -> Result<(), String> {
        let place = self.open_in_here().ok_or("There is nothing to open: select a space first")?;
        if let Some(why) = &place.off {
            return Err(why.clone());
        }
        let (found, choice, _) = state(self);
        let choice = match with.map(str::trim).filter(|w| !w.is_empty()) {
            None | Some("editor") => match choice {
                Choice::Files => return Err("No editor was found: choose one in Settings, or give your own command".to_owned()),
                other => other,
            },
            Some("files") => Choice::Files,
            Some(super::CUSTOM) => Choice::Custom,
            Some(id) => match found.iter().find(|f| f.id == id) {
                Some(f) => Choice::App(f.id),
                None => return Err(format!("{id} is not installed")),
            },
        };
        self.open_in_run(choice, &place.target);
        Ok(())
    }
}
