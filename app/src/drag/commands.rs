//! What each result of a drag is as a command, and the commands that have no drag form on their own: the keyboard (and the palette, and a script) reach
//! every drop through these.
//!
//! | drag | command |
//! | --- | --- |
//! | a tab between two tabs | `tab.move` (by place) and `tab.shift` (one place, or the first or last) |
//! | a tab on a space's row | `tab.to_space` |
//! | a tab held over a tab; a tab on a pane's edge | `tab.merge` |
//! | a pane on a pane's edge or middle | `pane.move` (`pane.swap` for the middle, by direction) and `pane.dock` (a side of the whole tab) |
//! | a pane header on the strip | `pane.to_tab` |
//! | a space's row between two rows (a checkout with its worktrees, or a worktree among its checkout's) | `space.move` (`space.shift`, one place) |
//!
//! Every one is the model's move (`rundr_core::model::moves`), which makes it whole or refuses and changes nothing, and none ends a terminal.

use crate::state::Rundr;
use rundr_core::layout::Edge;
use rundr_kernel::window_command::{Arrange, Shift};
use serde_json::{Value, json};

impl Rundr {
    /// The commands of this file. What they answer is `Rundr::reply` (read by `run_as`).
    pub(crate) fn arrange(&mut self, arrange: Arrange) {
        let result = match arrange {
            Arrange::TabShift { id, to } => self.arrange_shift(id, to),
            Arrange::TabToSpace { id, space } => self.arrange_to_space(id, &space),
            Arrange::TabMerge { id, into, pane, edge } => self.arrange_merge(id, &into, pane.as_deref(), edge.unwrap_or(Edge::Right)),
            Arrange::PaneMove { pane, target, edge } => self.arrange_move(pane, &target, edge),
            Arrange::PaneToTab { pane, at } => self.arrange_to_tab(pane, at),
            Arrange::PaneDock { pane, edge } => self.arrange_dock(pane, edge),
        };
        self.reply = Some(match result {
            Ok(v) => v,
            Err(error) => json!({ "error": error }),
        });
    }

    fn shown_tab(&self, id: Option<String>) -> Result<String, String> {
        id.or_else(|| self.model.active_tab().map(|t| t.id.clone())).ok_or_else(|| "no tab".to_owned())
    }

    fn pane_or_focused(&self, pane: Option<String>) -> Result<String, String> {
        pane.or_else(|| self.model.focused_pane()).ok_or_else(|| "no pane".to_owned())
    }

    /// Tells the core where terminals are now (its labels are how they are found again after a restart): `tab` of `space`.
    fn relabel(&self, addresses: Vec<String>, space: &str, tab: &str) {
        let Some(core) = self.link.core.clone() else { return };
        let (space, tab) = (space.to_owned(), tab.to_owned());
        self.host.spawn("rundr-relabel", move |_| {
            for address in addresses {
                let machine = address.split_once('/').map(|(m, _)| m);
                let labels = json!({ "herdr.space": rundr_core::mirror::local(&space, machine), "herdr.tab": rundr_core::mirror::local(&tab, machine) });
                if let Err(e) = core.call("terminal.label", json!({ "terminal": address, "labels": labels })) {
                    tracing::warn!("labelling {address}: {e:#}");
                }
            }
        });
    }

    fn addresses_of_tab(&self, tab: &str) -> Vec<String> {
        self.model.tab(tab).map(|t| rundr_core::model::addresses(&t.root)).unwrap_or_default()
    }

    fn arrange_shift(&mut self, id: Option<String>, to: Shift) -> Result<Value, String> {
        let id = self.shown_tab(id)?;
        let space = self.model.space_of(&id).ok_or_else(|| format!("no tab {id:?}"))?;
        let at = space.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        let last = space.tabs.len().saturating_sub(1);
        let target = match to {
            Shift::Left => at.saturating_sub(1),
            Shift::Right => (at + 1).min(last),
            Shift::First => 0,
            Shift::Last => last,
        };
        self.model.place_tab(&id, target);
        Ok(json!({ "tab": id, "index": target + 1 }))
    }

    /// The space `which` names for a tab of `from`: an id, or the next or previous one of the same machine in the sidebar's order.
    fn space_for(&self, which: &str, from: &str) -> Result<String, String> {
        if self.model.space(which).is_some() {
            return Ok(which.to_owned());
        }
        let machine = self.model.space(from).and_then(|s| s.machine.clone());
        let order: Vec<String> = self.space_order().into_iter().filter(|id| self.model.space(id).is_some_and(|s| s.machine == machine)).collect();
        let at = order.iter().position(|id| id == from).ok_or_else(|| format!("no space {from:?}"))?;
        let n = order.len();
        match which {
            "next" if n > 1 => Ok(order[(at + 1) % n].clone()),
            "previous" | "prev" if n > 1 => Ok(order[(at + n - 1) % n].clone()),
            "next" | "previous" | "prev" => Err("there is no other space on this machine".into()),
            other => Err(format!("no space {other:?}")),
        }
    }

    fn arrange_to_space(&mut self, id: Option<String>, space: &str) -> Result<Value, String> {
        let id = self.shown_tab(id)?;
        let from = self.model.space_of(&id).map(|s| s.id.clone()).ok_or_else(|| format!("no tab {id:?}"))?;
        let to = self.space_for(space, &from)?;
        let addresses = self.addresses_of_tab(&id);
        self.model.move_tab_to_space(&id, &to, None)?;
        self.relabel(addresses, &to, &id);
        Ok(json!({ "tab": id, "space": to }))
    }

    /// The tab `which` names next to `id`: an id, or the next or previous of the tabs the strip shows.
    fn tab_for(&self, which: &str, id: &str) -> Result<String, String> {
        if self.model.tab(which).is_some() {
            return Ok(which.to_owned());
        }
        let space = self.model.space_of(id).ok_or_else(|| format!("no tab {id:?}"))?;
        let shown = self.model.active_tab().map(|t| t.id.as_str());
        let order: Vec<&str> = space.tabs.iter().filter(|t| t.settled.is_none() || Some(t.id.as_str()) == shown || t.id == id).map(|t| t.id.as_str()).collect();
        let at = order.iter().position(|t| *t == id).ok_or_else(|| format!("no tab {id:?}"))?;
        match which {
            "next" => order.get(at + 1).map(|t| (*t).to_owned()).ok_or_else(|| "there is no next tab".to_owned()),
            "previous" | "prev" => at.checked_sub(1).map(|i| order[i].to_owned()).ok_or_else(|| "there is no previous tab".to_owned()),
            other => Err(format!("no tab {other:?}")),
        }
    }

    fn arrange_merge(&mut self, id: Option<String>, into: &str, beside: Option<&str>, edge: Edge) -> Result<Value, String> {
        let id = self.shown_tab(id)?;
        let into = self.tab_for(into, &id)?;
        let space = self.model.space_of(&id).map(|s| s.id.clone()).ok_or_else(|| format!("no tab {id:?}"))?;
        let machine = self.machine_of(&space);
        let container = self.model.fresh_id_on("s", machine.as_deref());
        let addresses = self.addresses_of_tab(&id);
        self.model.merge_tab(&id, &into, beside, edge, &container)?;
        self.relabel(addresses, &space, &into);
        Ok(json!({ "tab": into }))
    }

    fn arrange_move(&mut self, pane: Option<String>, target: &str, edge: Option<Edge>) -> Result<Value, String> {
        let pane = self.pane_or_focused(pane)?;
        if self.model.move_pane(&pane, target, edge) { Ok(json!({ "pane": pane })) } else { Err(format!("{pane:?} cannot go there: both must be panes of one tab")) }
    }

    fn arrange_to_tab(&mut self, pane: Option<String>, at: Option<usize>) -> Result<Value, String> {
        let pane = self.pane_or_focused(pane)?;
        let space = self.model.space_of(&pane).map(|s| s.id.clone()).ok_or_else(|| format!("no pane {pane:?}"))?;
        let machine = self.machine_of(&space);
        let tab = self.model.fresh_id_on("tb", machine.as_deref());
        let address = self.model.address_of(&pane);
        self.model.pane_to_tab(&pane, &tab, at)?;
        if let Some(address) = address {
            self.relabel(vec![address], &space, &tab);
        }
        Ok(json!({ "tab": tab, "pane": pane }))
    }

    fn arrange_dock(&mut self, pane: Option<String>, edge: Edge) -> Result<Value, String> {
        let pane = self.pane_or_focused(pane)?;
        let target = self.model.dock_target(&pane, edge).ok_or("there is no other pane to dock beside")?;
        if self.model.move_pane(&pane, &target, Some(edge)) { Ok(json!({ "pane": pane })) } else { Err("the pane could not be docked".into()) }
    }
}
