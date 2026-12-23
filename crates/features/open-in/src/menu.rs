//! Open in, where it appears: the rows a menu has for a [`Place`] (the folder of a space, the working directory of a pane, a file of the Changes view at a
//! line), what a pick of one does, and the command `app.open_in` that acts on whatever the window is on.
//!
//! A menu of the space, the terminal or the tab has three rows added to it: "Open in <the editor you prefer>", "Open in" with every editor found (and your own
//! command) and "Show in the file manager". The Changes view's file headers, tree rows and whole-file buffer open a menu of just these (the window's own `changes`,
//! `app/src/hosts/open_in.rs`: the places come from its state), titled by what it would open (`parse.rs:42`). Where nothing can be opened the rows are there and
//! off, saying why on the first: a space on another machine ("Only for spaces on this computer"), a file the change deleted ("Deleted in this change"), a file
//! that is not in the working tree. Where nothing is known (a terminal whose folder is not known) they are not there at all.
//!
//! The file opened is always the one in the working tree, never the revision the view shows: in a commit's view, or while the working tree has changes of
//! its own that may have moved the lines, the line is left out and the menu's title says it is the working tree's copy.

use crate::{Choice, FILE_MANAGER_ICON, Found, OpenInHost, Platform, Target, app, installed, name_of, parse_custom, plan, preferred};
use opencode_ui::popup::{Item, Menu};
use rune::Tx;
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
    pub fn remote() -> Place {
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

// ---- the rows -----------------------------------------------------------------------------------------------------------------------------------

/// The editors installed, and what the setting comes to for them.
pub fn state(host: &dyn OpenInHost) -> (Vec<Found>, Choice, bool) {
    let found = installed(host);
    let (setting, custom) = (host.settings().open_in.as_str(), host.settings().open_in_custom.as_str());
    let custom_ok = parse_custom(custom).is_ok();
    let choice = preferred(setting, custom, &found);
    (found, choice, custom_ok)
}

fn app_row(id: &'static str) -> Item {
    let app = app(id);
    Item::new(format!("{APP_PREFIX}{id}"), app.map_or(id, |a| a.label)).app_icon(app.map_or("", |a| a.icon))
}

/// Adds the rows of Open in for `place` to `menu`: "Open in <editor>", "Open in" with the choices, "Show in the file manager".
pub fn add(s: &dyn OpenInHost, menu: Menu, place: &Place) -> Menu {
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
            Choice::App(id) => first.app_icon(app(id).map_or("", |a| a.icon)),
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
            menu = if on { menu.submenu_icon(SUBMENU, "Open in", &ic::OUTLINE_SQUARE_ARROW, sub) } else { menu.item(Item::new(SUBMENU, "Open in").icon(&ic::OUTLINE_SQUARE_ARROW).enabled(false)) };
        }
    }
    let files = Item::new(FILES, format!("Show in {}", Platform::current().file_manager())).app_icon(FILE_MANAGER_ICON).enabled(on);
    menu.item(say(files))
}

/// A menu's own pick: whether `id` was one of the rows added by [`add`], and what it did.
pub fn pick(s: &mut dyn OpenInHost, id: &str, place: &Place, tx: &mut Tx) -> bool {
    if id == RUNDR {
        if let Some(at) = &place.pane
            && let Err(why) = s.open_in_pane(at, tx)
        {
            s.toast("Files", &why, false);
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
    run(s, choice, &place.target);
    true
}

// ---- doing it ------------------------------------------------------------------------------------------------------------------------------------

/// Opens `target` with `choice`, through the launcher. A program that cannot be started is a toast with the reason (and "Copy details"); nothing waits.
pub fn run(host: &mut dyn OpenInHost, choice: Choice, target: &Target) {
    let found = installed(host);
    let launched = plan(choice, target, &found, host.settings().open_in_custom.as_str(), Platform::current()).and_then(|l| crate::launch(&*host, &l).map_err(|why| format!("{}: {why}", l.program)));
    if let Err(why) = launched {
        host.toast(&format!("Couldn't open in {}", name_of(choice, Platform::current())), &why, true);
    }
}

/// Opens the file at `path` (or the folder, with `dir`), at `line`, in the preferred editor: a terminal's path with Shift. A toast says why not.
pub fn open_path(host: &mut dyn OpenInHost, path: &str, dir: bool, line: Option<u32>) {
    let place = if dir { Place::folder(path) } else { Place::file(path, line, None) };
    if let Err(why) = command(host, Some(place), None) {
        host.toast("Open in editor", &why, false);
    }
}

/// What the question asks before the editor is started on a terminal's path outside the space's folder (what a terminal prints is not the person's word), and the
/// arguments of `app.open_in` its Open runs.
pub fn outside_question(real: &Path, dir: bool, line: Option<u32>) -> (String, serde_json::Value) {
    (format!("{} is outside this space\u{2019}s folder. Opening it sends it to your editor.", rundr_settings::shown(real)), serde_json::json!({ "path": real.to_string_lossy(), "dir": dir, "line": line }))
}

/// The command `app.open_in` with a `path` argument: that file (`dir`: folder) at `line` in the preferred editor. False when it has no path: the command is the other one.
pub fn open_given(host: &mut dyn OpenInHost, args: &serde_json::Value) -> bool {
    let Some(path) = args.get("path").and_then(|p| p.as_str()) else { return false };
    open_path(host, path, args.get("dir").and_then(|d| d.as_bool()) == Some(true), args.get("line").and_then(|l| l.as_u64()).and_then(|n| u32::try_from(n).ok()));
    true
}

/// The command `app.open_in`: opens `place` (what the window is on; `None` where it is on nothing) in `with` (an editor's id, `custom`, `files`, or the preferred
/// editor). The error says why not.
pub fn command(host: &mut dyn OpenInHost, place: Option<Place>, with: Option<&str>) -> Result<(), String> {
    let place = place.ok_or("There is nothing to open: select a space first")?;
    if let Some(why) = &place.off {
        return Err(why.clone());
    }
    let (found, choice, _) = state(host);
    let choice = match with.map(str::trim).filter(|w| !w.is_empty()) {
        None | Some("editor") => match choice {
            Choice::Files => return Err("No editor was found: choose one in Settings, or give your own command".to_owned()),
            other => other,
        },
        Some("files") => Choice::Files,
        Some(crate::CUSTOM) => Choice::Custom,
        Some(id) => match found.iter().find(|f| f.id == id) {
            Some(f) => Choice::App(f.id),
            None => return Err(format!("{id} is not installed")),
        },
    };
    run(host, choice, &place.target);
    Ok(())
}
