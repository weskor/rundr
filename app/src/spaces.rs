//! What the sidebar's spaces list knows, ported from herdr-app's `defaults/mods/spaces/main.js`: worktree spaces nested
//! under their main checkout's space, the words after a space's name, machine groups (`rundr_shell::spaces`), and the request line some worktrees carry (the data of herdr-app's
//! `spaces-mr` mod), what holds a new space back, and the window's commands that move a space. Pure data in, rows out.

use crate::state::Rundr;
use rundr_shell::spaces::{Item, Placed, Shift, block_items, can_shift, head_of, machine_groups, ordered, relocate, shift};
use rundr_shell::space_folders::Folders;
use rundr_feature_spaces::SpacesHost;
use std::time::Instant;

impl rundr_feature_spaces::SpacesHost for Rundr {
    fn space_model(&self) -> &rundr_core::model::Model {
        &self.model
    }

    fn folders(&self) -> &Folders {
        &self.ui.folders
    }

    fn folders_mut(&mut self) -> (&mut Folders, &mut Vec<String>) {
        (&mut self.ui.folders, &mut self.ui.folded)
    }

    fn folders_changed(&mut self) {
        self.save_ui();
    }

    fn space_family(&self, space: &str) -> Vec<String> {
        let items = self.space_items();
        let head = self.space_at(space).map(|i| head_of(&ordered(&items), i));
        self.space_block(head.map_or(space, |i| self.model.spaces[i].id.as_str()))
    }
}

impl Rundr {
    /// The spaces as the list sees them, in the core's order.
    pub fn space_items(&self) -> Vec<Item<'_>> {
        self.model.spaces.iter().map(|sp| Item { machine: sp.machine.as_deref(), info: self.model.space_info(sp), shown: self.lists.held.shown(&sp.id), folder: self.ui.folders.place(&sp.id) }).collect()
    }

    /// Holds a new space back until git has said where it belongs (`rundr_shell::spaces::Held`), and wakes the window when the wait ends.
    pub fn hold_new_spaces(&mut self) {
        let spaces: Vec<(&str, bool)> = self.model.spaces.iter().map(|sp| (sp.id.as_str(), self.model.space_info(sp).is_some())).collect();
        let Some(wait) = self.lists.held.update(&spaces, Instant::now()) else {
            return;
        };
        if self.lists.held.armed {
            return;
        }
        self.lists.held.armed = true;
        self.host.spawn("rundr-hold", move |host| {
            std::thread::sleep(wait);
            host.post(|s, tx| {
                s.lists.held.armed = false;
                s.sync(tx);
            });
        });
    }

    /// The move `plan` makes of the list as it is now, done.
    fn space_plan(&mut self, plan: impl FnOnce(&[Item], &[Placed]) -> Result<Shift, String>) -> Result<(), String> {
        let items = self.space_items();
        let plan = plan(&items, &ordered(&items))?;
        let ids = |v: &[usize]| v.iter().map(|&i| self.model.spaces[i].id.clone()).collect::<Vec<_>>();
        self.model.move_block(&ids(&plan.moving), &ids(&plan.beside), plan.before)
    }

    fn space_at(&self, id: &str) -> Result<usize, String> {
        self.model.spaces.iter().position(|s| s.id == id).ok_or_else(|| format!("no space {id:?}"))
    }

    /// The space `id` moved to just before or after the block of `target` (`space.move`: what a drop of its row does).
    pub fn space_move(&mut self, id: &str, target: &str, before: bool) -> Result<(), String> {
        let (a, b) = (self.space_at(id)?, self.space_at(target)?);
        self.space_plan(|items, rows| relocate(items, rows, a, b, before))?;
        // Beside a checkout is in its folder; a worktree is where its checkout is.
        let family = self.space_family(id);
        if family[0] == id {
            let (machine, folder) = (self.model.spaces[self.space_at(id)?].machine.clone(), self.ui.folders.of(target).map(|f| f.id.clone()));
            self.ui.folders.put(&family, machine.as_deref(), folder.as_deref())?;
            self.save_ui();
        }
        Ok(())
    }

    /// The space `id` one place up or down among those it takes turns with (`space.shift`).
    pub fn space_shift(&mut self, id: &str, up: bool) -> Result<(), String> {
        let a = self.space_at(id)?;
        self.space_plan(|items, rows| shift(items, rows, a, up).ok_or_else(|| format!("it is already the {} of its level", if up { "first" } else { "last" })))
    }

    /// Whether the space can move up, and whether down, in the list (`space.shift`): the menu's two rows.
    pub fn space_shifts(&self, id: &str) -> (bool, bool) {
        let items = self.space_items();
        self.space_at(id).map_or((false, false), |i| can_shift(&items, &ordered(&items), i))
    }

    /// The ids of the rows that move with the row of `id`: itself first, then the worktrees nested under it.
    pub fn space_block(&self, id: &str) -> Vec<String> {
        let items = self.space_items();
        let rows = ordered(&items);
        let Some(at) = self.space_at(id).ok().and_then(|i| rows.iter().position(|r| r.item == i)) else { return vec![id.to_owned()] };
        block_items(&rows, at).into_iter().map(|i| self.model.spaces[i].id.clone()).collect()
    }

    /// The machines the core lists, by name.
    pub fn machine_names(&self) -> Vec<&str> {
        self.link.machines.iter().filter_map(|m| m["name"].as_str()).collect()
    }

    /// The spaces' ids in the order the sidebar shows them (worktrees under their main checkout, a group per machine):
    /// what the rail's numbers, `space.select` by number and `space.next` / `space.prev` walk.
    pub fn space_order(&self) -> Vec<String> {
        let items = self.space_items();
        let rows = ordered(&items);
        let order: Vec<usize> = match machine_groups(&items, rows.clone(), &self.machine_names()) {
            None => rows.iter().map(|r| r.item).collect(),
            Some(groups) => groups.iter().flat_map(|g| g.rows.iter().map(|r| r.item)).collect(),
        };
        order.into_iter().map(|i| self.model.spaces[i].id.clone()).collect()
    }
}

