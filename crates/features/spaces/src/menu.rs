//! The menu rows about folders: the ones a space's menu gets, and a folder's own menu. Which row was picked is a command and its arguments; the window opens the menus and runs them.

use crate::SpacesHost;
use opencode_ui::popup::{Item, Menu};
use rune_theme_opencode::icons as ic;
use rundr_ui::icons::ARROW_DOWN;
use rundr_shell::space_folders::trees_key;
use serde_json::{Value, json};

const NEW: &str = "folder-new";
const OUT: &str = "folder-out";
const PUT: &str = "folder-put:";

/// Where `space` can go in the list, the menu its "Move" opens: a place `up` or `down` (the window's rows, with their keys), and the folders of its machine. A worktree nested under its checkout has no folders:
/// it is where its checkout is.
pub fn moves(s: &dyn SpacesHost, space: &str, up: Item, down: Item) -> Menu {
    let menu = Menu::new("Move").min_width(220.0).item(up.icon(&ic::ARROW_UP)).item(down.icon(&ARROW_DOWN));
    if s.space_family(space).first().is_none_or(|head| head != space) {
        return menu;
    }
    let machine = s.space_model().space(space).and_then(|sp| sp.machine.as_deref());
    let now = s.folders().of(space).map(|f| f.id.as_str());
    let menu = s.folders().on(machine).fold(menu.separator(), |menu, f| menu.item(Item::new(format!("{PUT}{}", f.id), f.name.clone()).icon(&ic::FOLDER).checked(now == Some(f.id.as_str()))));
    let menu = menu.item(Item::new(NEW, "New folder\u{2026}").icon(&ic::FOLDER_ADD_LEFT));
    if now.is_some() { menu.item(Item::new(OUT, "Take out of folder").icon(&ic::OUTLINE_UNDO)) } else { menu }
}

/// Whether `space` has worktrees nested under it, which its menu folds and shows.
pub fn has_trees(s: &dyn SpacesHost, space: &str) -> bool {
    let family = s.space_family(space);
    family.len() > 1 && family.first().is_some_and(|head| head == space)
}

/// The command of a row of [`moves`], for `space`.
pub fn pick(id: &str, space: &str) -> Option<(&'static str, Value)> {
    Some(match id {
        NEW => ("folder.new", json!({ "space": space })),
        OUT => ("folder.put", json!({ "space": space })),
        _ => ("folder.put", json!({ "space": space, "folder": id.strip_prefix(PUT)? })),
    })
}

/// A folder's own menu.
pub fn of_folder(s: &dyn SpacesHost, id: &str) -> Menu {
    let can = |up| s.folders().beside(id, up).is_some();
    Menu::new("Folder")
        .item(Item::new("up", "Move up").icon(&ic::ARROW_UP).enabled(can(true)))
        .item(Item::new("down", "Move down").icon(&ARROW_DOWN).enabled(can(false)))
        .separator()
        .item(Item::new("rename", "Rename\u{2026}").icon(&ic::EDIT))
        .separator()
        .item(Item::new("remove", "Remove folder, keep its spaces").icon(&ic::XMARK_SMALL))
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
