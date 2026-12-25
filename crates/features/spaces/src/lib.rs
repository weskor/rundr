//! The folders of the sidebar's Spaces list, and the fold of a checkout's worktrees: the commands ([`run`]), the rows of the menus ([`menu`]) and what the list draws for them ([`view`]).
//!
//! What a folder is and which rows a fold hides are `rundr_shell::space_folders`; the list itself, its drags and `ui.json` are the window's (`app/src/views/sidebar/spaces.rs`), which implements
//! [`SpacesHost`] and calls [`register`] once.

#![forbid(unsafe_code)]

pub mod menu;
mod poses;
pub mod scenes;
pub mod view;

use rundr_core::model::Model;
use rundr_shell::space_folders::{Folders, folder_key, trees_key};
use rundr_kernel::command::{Arg, arg, cmd, internal, opt, req};
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Registry;
use serde_json::{Value, json};

/// What this feature asks of the window.
pub trait SpacesHost {
    fn space_model(&self) -> &Model;

    fn folders(&self) -> &Folders;

    /// The folders and what is folded (`ui.json`'s `folders` and `folded`), to change; [`SpacesHost::folders_changed`] saves them.
    fn folders_mut(&mut self) -> (&mut Folders, &mut Vec<String>);

    fn folders_changed(&mut self);

    /// The spaces that go where `space` goes: its checkout first (itself, unless it is a worktree nested under one), then the worktrees nested under that.
    fn space_family(&self, space: &str) -> Vec<String>;
}

/// Lists what the feature adds to the window's tables. The window calls it once.
pub fn register<H: SpacesHost + SceneHost + 'static, S>(r: &mut Registry<H, S>) {
    const NEW: &[Arg] = &[opt("name"), opt("space"), opt("machine")];
    const RENAME: &[Arg] = &[req("id"), opt("name")];
    const ID: &[Arg] = &[req("id")];
    const PUT: &[Arg] = &[req("space"), opt("folder")];
    const MOVE: &[Arg] = &[req("id"), req("target"), opt("before")];
    const SHIFT: &[Arg] = &[req("id"), req("to")];
    const FOLD: &[Arg] = &[opt("id")];
    r.poses_from(poses::POSES);
    r.command(cmd("folder.new", NEW, "Make a folder in the Spaces list (asks when no name), with a space in it (space: its id; its worktrees go with it) or empty, on that space's machine, on machine, or on this computer."));
    r.command(internal("folder.rename", RENAME, "Rename a folder (asks when no name)."));
    r.command(internal("folder.remove", ID, "Take a folder out of the Spaces list. Its spaces stay, in no folder.").keeping());
    r.command(internal("folder.put", PUT, "Put a space, with its worktrees, in a folder (its id), or in none. What dropping a space's row on a folder does."));
    r.command(internal("folder.move", MOVE, "Move a folder before target, or after it with before: false. What dropping a folder between two folders does."));
    r.command(internal("folder.shift", SHIFT, "Move a folder one place \"up\" or \"down\" among the folders of its machine."));
    r.command(cmd("space.fold", FOLD, "Fold a repository's worktrees away in the Spaces list, or show them again (default: the selected space's repository)."));
    r.palette("New folder\u{2026}", "folder.new", Some("space.shift:down"));
    r.palette("Fold or show worktrees", "space.fold", Some("folder.new"));
    r.scene("avatars", scenes::avatars::<H>);
    r.scene("names", scenes::names::<H>);
    r.scene("trees", scenes::trees::<H>);
    r.scene("drag", scenes::drag::<H>);
    r.scene("spaces-nested", scenes::nested::<H>);
    r.scene("spaces-folders", scenes::folders::<H>);
    r.scene("spaces-folders-folded", scenes::folded::<H>);
    r.scene("spaces-folders-machines", scenes::machines::<H>);
}

/// What the window's name prompt says for `folder.new` and `folder.rename`: its title, the hint under the field, and the name it starts with.
pub fn prompt(s: &dyn SpacesHost, name: &str, args: &Value) -> Option<(&'static str, &'static str, String)> {
    match name {
        "folder.new" => Some(("New folder", "such as Work or Tools", String::new())),
        "folder.rename" => Some(("Rename folder", "what the folder is called", arg(args, "id").and_then(|id| s.folders().get(id)).map(|f| f.name.clone()).unwrap_or_default())),
        _ => None,
    }
}

/// The commands of this feature.
pub fn run(s: &mut dyn SpacesHost, name: &str, a: &Value) -> Result<Value, String> {
    let need = |key: &str| arg(a, key).map(str::to_owned).ok_or_else(|| format!("{name} needs {key}"));
    match name {
        "folder.new" => {
            let title = need("name")?;
            let space = arg(a, "space").map(|id| family(s, id)).transpose()?;
            let machine = match &space {
                Some((_, machine)) => machine.clone(),
                None => arg(a, "machine").filter(|m| !m.is_empty()).map(str::to_owned),
            };
            let folders = s.folders_mut().0;
            let id = folders.create(&title, machine.as_deref())?;
            if let Some((spaces, machine)) = &space {
                folders.put(spaces, machine.as_deref(), Some(&id))?;
            }
            s.folders_changed();
            return Ok(json!({ "folder": id }));
        }
        "folder.rename" => s.folders_mut().0.rename(&need("id")?, &need("name")?)?,
        "folder.remove" => {
            let id = need("id")?;
            let (folders, folded) = s.folders_mut();
            folders.remove(&id)?;
            folded.retain(|f| *f != folder_key(&id));
        }
        "folder.put" => {
            let (spaces, machine) = family(s, &need("space")?)?;
            s.folders_mut().0.put(&spaces, machine.as_deref(), arg(a, "folder"))?;
        }
        "folder.move" => s.folders_mut().0.relocate(&need("id")?, &need("target")?, a.get("before").and_then(Value::as_bool).unwrap_or(true))?,
        "folder.shift" => {
            let (id, up) = match (need("id")?, arg(a, "to")) {
                (id, Some("up")) => (id, true),
                (id, Some("down")) => (id, false),
                _ => return Err("folder.shift needs to: \"up\" or \"down\"".into()),
            };
            let folders = s.folders_mut().0;
            let target = folders.beside(&id, up).map(|f| f.id.clone()).ok_or_else(|| format!("it is already the {} folder", if up { "first" } else { "last" }))?;
            folders.relocate(&id, &target, up)?;
        }
        "space.fold" => {
            let id = arg(a, "id").map(str::to_owned).or_else(|| s.space_model().active.clone()).ok_or("no space to fold")?;
            let (spaces, _) = family(s, &id)?;
            if spaces.len() < 2 {
                return Err("this space has no worktrees under it".into());
            }
            let key = trees_key(&spaces[0]);
            let folded = s.folders_mut().1;
            match folded.iter().position(|f| *f == key) {
                Some(at) => drop(folded.remove(at)),
                None => folded.push(key),
            }
        }
        _ => return Err(format!("unknown command {name:?}")),
    }
    s.folders_changed();
    Ok(json!({ "ok": true }))
}

/// The spaces that move with `space`, and the machine they are on.
fn family(s: &dyn SpacesHost, space: &str) -> Result<(Vec<String>, Option<String>), String> {
    let machine = s.space_model().space(space).ok_or_else(|| format!("no space {space:?}"))?.machine.clone();
    Ok((s.space_family(space), machine))
}
