//! The menu rows about folders: the ones a space's menu gets, and a folder's own menu. Which row was picked is a command and its arguments; the window opens the menus and runs them.

use crate::SpacesHost;
use opencode_ui::popup::{Item, Menu};
use rune_theme_opencode::icons as ic;
use rundr_core::space_folders::trees_key;
use serde_json::{Value, json};

const NEW: &str = "folder-new";
const OUT: &str = "folder-out";
const FOLD: &str = "space-fold";
const PUT: &str = "folder-put:";

/// Adds to the menu of `space`: "Move to folder" with the folders of its machine, and the fold of its worktrees where it has some. A worktree nested under its checkout has neither: it is where its
/// checkout is.
pub fn add(s: &dyn SpacesHost, menu: Menu, space: &str, folded: bool) -> Menu {
    let family = s.space_family(space);
    if family.first().is_none_or(|head| head != space) {
        return menu;
    }
    let machine = s.space_model().space(space).and_then(|sp| sp.machine.as_deref());
    let now = s.folders().of(space).map(|f| f.id.as_str());
    let mut sub = Menu::new("Move to folder").min_width(200.0);
    let mut any = false;
    for f in s.folders().on(machine) {
        sub = sub.item(Item::new(format!("{PUT}{}", f.id), f.name.clone()).checked(now == Some(f.id.as_str())));
        any = true;
    }
    if any {
        sub = sub.separator();
    }
    sub = sub.item(Item::new(NEW, "New folder\u{2026}"));
    if now.is_some() {
        sub = sub.item(Item::new(OUT, "Take out of folder"));
    }
    let menu = menu.submenu_icon("folder", "Move to folder", &ic::FOLDER, sub);
    if family.len() > 1 { menu.item(Item::new(FOLD, if folded { "Show worktrees" } else { "Fold worktrees" })) } else { menu }
}

/// The command of a row [`add`] added, for `space`.
pub fn pick(id: &str, space: &str) -> Option<(&'static str, Value)> {
    Some(match id {
        NEW => ("folder.new", json!({ "space": space })),
        OUT => ("folder.put", json!({ "space": space })),
        FOLD => ("space.fold", json!({ "id": space })),
        _ => ("folder.put", json!({ "space": space, "folder": id.strip_prefix(PUT)? })),
    })
}

/// A folder's own menu.
pub fn of_folder(s: &dyn SpacesHost, id: &str) -> Menu {
    let can = |up| s.folders().beside(id, up).is_some();
    Menu::new("Folder")
        .item(Item::new("rename", "Rename"))
        .separator()
        .item(Item::new("up", "Move folder up").enabled(can(true)))
        .item(Item::new("down", "Move folder down").enabled(can(false)))
        .separator()
        .item(Item::new("remove", "Remove folder, keep its spaces"))
}

/// The command of a row of [`of_folder`].
pub fn pick_of_folder(id: &str, folder: &str) -> Option<(&'static str, Value)> {
    Some(match id {
        "rename" => ("folder.rename", json!({ "id": folder })),
        "up" | "down" => ("folder.shift", json!({ "id": folder, "to": id })),
        "remove" => ("folder.remove", json!({ "id": folder })),
        _ => return None,
    })
}

/// What `ui.json` calls the fold of `space`'s worktrees.
pub fn fold_key(space: &str) -> String {
    trees_key(space)
}
