//! Changing the store from a process that is not the engine: the window with no engine running, and the command line. **The engine owns `automations.json`, `state/`, `history/` and `engine/`**
//! (`docs/automations.md`, "Who writes what"); while one runs, a change is asked of it ([`crate::ipc`]). With none running, a change is made here, under [`crate::lease::Edit`]: the lease's lock, held
//! while a writer engine reads the files, does the command and writes them. An engine that starts meanwhile waits for the lock and loads the result; two editors take turns. Nothing is written without it.

use crate::engine::Engine;
use crate::lease::{self, Busy, Edit};
use crate::model::Ms;
use crate::store::Store;
use crate::workspace::Workspace;

/// What a caller says when an engine took the lease between its look and its change.
pub const STARTING: &str = "The automation engine has just started and owns the automations now: try again in a moment";

/// Opens a writer engine over `store` (with `list`, the workspaces the caller has, so that a per-workspace change finds its state) under the lease's lock and runs `change` on it.
pub fn edit_store<T>(store: &Store, now: Ms, tz: Option<String>, list: Vec<Workspace>, change: impl FnOnce(&mut Engine) -> Result<T, String>) -> Result<T, String> {
    let _edit = Edit::begin(&lease::dir_of(store.root()), now, &lease::pid_alive).map_err(|busy| match busy {
        Busy::Engine(_) => STARTING.to_owned(),
        Busy::Io(why) => why,
    })?;
    let mut writer = Engine::open_editor(store.clone(), now, tz);
    writer.with_workspaces(list, now);
    change(&mut writer)
}
