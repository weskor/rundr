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

use super::machine::Intent;
use crate::state::Rundr;
use rundr_core::layout::Edge;
use rundr_core::model::Model;
use serde_json::{Value, json};

/// The command a release runs, with its arguments.
pub fn command_of(model: &Model, intent: &Intent) -> Option<(&'static str, Value)> {
    Some(match intent {
        Intent::PlaceTab { tab, anchor, before } => ("tab.move", json!({ "id": tab, "index": model.place_beside(tab, anchor, *before)? + 1 })),
        Intent::JoinSpace { tab, space } => ("tab.to_space", json!({ "id": tab, "space": space })),
        Intent::CombineTabs { source, target } => ("tab.merge", json!({ "id": source, "into": target })),
        Intent::SplitInto { tab, pane, edge } => ("tab.merge", json!({ "id": tab, "into": model.tab_of(pane)?.id, "pane": pane, "edge": edge_word(*edge) })),
        Intent::MovePane { pane, target, edge } => {
            let mut args = json!({ "pane": pane, "target": target });
            if let Some(edge) = edge {
                args["edge"] = json!(edge_word(*edge));
            }
            ("pane.move", args)
        }
        Intent::PaneToTab { pane, anchor, before } => {
            let space = model.space_of(pane)?;
            let at = space.tabs.iter().position(|t| t.id == *anchor)?;
            ("pane.to_tab", json!({ "pane": pane, "index": at + usize::from(!*before) + 1 }))
        }
        Intent::MoveSpace { space, target, before } => ("space.move", json!({ "id": space, "target": target, "before": before })),
    })
}

fn edge_word(edge: Edge) -> &'static str {
    match edge {
        Edge::Left => "left",
        Edge::Right => "right",
        Edge::Top => "up",
        Edge::Bottom => "down",
    }
}

fn edge_of(word: &str) -> Option<Edge> {
    match word {
        "left" => Some(Edge::Left),
        "right" => Some(Edge::Right),
        "up" | "top" => Some(Edge::Top),
        "down" | "bottom" => Some(Edge::Bottom),
        _ => None,
    }
}

fn arg<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str)
}

fn place_arg(a: &Value) -> Option<usize> {
    a.get("index").and_then(Value::as_u64).map(|i| (i as usize).saturating_sub(1))
}

impl Rundr {
    /// The commands of this file. What they answer is `Rundr::reply` (read by `run_as`).
    pub(crate) fn arrange(&mut self, name: &str, a: &Value) {
        let result = match name {
            "tab.shift" => self.arrange_shift(a),
            "tab.to_space" => self.arrange_to_space(a),
            "tab.merge" => self.arrange_merge(a),
            "pane.move" => self.arrange_move(a),
            "pane.to_tab" => self.arrange_to_tab(a),
            "pane.dock" => self.arrange_dock(a),
            _ => Err(format!("unknown command {name:?}")),
        };
        self.reply = Some(match result {
            Ok(v) => v,
            Err(error) => json!({ "error": error }),
        });
    }

    fn shown_tab(&self, a: &Value) -> Result<String, String> {
        arg(a, "id").map(str::to_owned).or_else(|| self.model.active_tab().map(|t| t.id.clone())).ok_or_else(|| "no tab".to_owned())
    }

    fn pane_arg(&self, a: &Value) -> Result<String, String> {
        arg(a, "pane").map(str::to_owned).or_else(|| self.model.focused_pane()).ok_or_else(|| "no pane".to_owned())
    }

    /// Tells the core where terminals are now (its labels are how they are found again after a restart): `tab` of `space`.
    fn relabel(&self, addresses: Vec<String>, space: &str, tab: &str) {
        let Some(core) = self.core.clone() else { return };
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

    fn arrange_shift(&mut self, a: &Value) -> Result<Value, String> {
        let id = self.shown_tab(a)?;
        let to = arg(a, "to").ok_or("tab.shift needs to")?;
        let space = self.model.space_of(&id).ok_or_else(|| format!("no tab {id:?}"))?;
        let at = space.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        let last = space.tabs.len().saturating_sub(1);
        let target = match to {
            "left" => at.saturating_sub(1),
            "right" => (at + 1).min(last),
            "first" => 0,
            "last" => last,
            other => return Err(format!("tab.shift to is \"left\", \"right\", \"first\" or \"last\", not {other:?}")),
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

    fn arrange_to_space(&mut self, a: &Value) -> Result<Value, String> {
        let id = self.shown_tab(a)?;
        let from = self.model.space_of(&id).map(|s| s.id.clone()).ok_or_else(|| format!("no tab {id:?}"))?;
        let to = self.space_for(arg(a, "space").ok_or("tab.to_space needs space")?, &from)?;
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

    fn arrange_merge(&mut self, a: &Value) -> Result<Value, String> {
        let id = self.shown_tab(a)?;
        let into = self.tab_for(arg(a, "into").ok_or("tab.merge needs into")?, &id)?;
        let edge = match arg(a, "edge") {
            None => Edge::Right,
            Some(word) => edge_of(word).ok_or_else(|| format!("edge is left, right, up or down, not {word:?}"))?,
        };
        let space = self.model.space_of(&id).map(|s| s.id.clone()).ok_or_else(|| format!("no tab {id:?}"))?;
        let machine = self.machine_of(&space);
        let container = self.model.fresh_id_on("s", machine.as_deref());
        let addresses = self.addresses_of_tab(&id);
        self.model.merge_tab(&id, &into, arg(a, "pane"), edge, &container)?;
        self.relabel(addresses, &space, &into);
        Ok(json!({ "tab": into }))
    }

    fn arrange_move(&mut self, a: &Value) -> Result<Value, String> {
        let pane = self.pane_arg(a)?;
        let target = arg(a, "target").ok_or("pane.move needs target")?.to_owned();
        let edge = match arg(a, "edge") {
            None => None,
            Some(word) => Some(edge_of(word).ok_or_else(|| format!("edge is left, right, up or down, not {word:?}"))?),
        };
        if self.model.move_pane(&pane, &target, edge) { Ok(json!({ "pane": pane })) } else { Err(format!("{pane:?} cannot go there: both must be panes of one tab")) }
    }

    fn arrange_to_tab(&mut self, a: &Value) -> Result<Value, String> {
        let pane = self.pane_arg(a)?;
        let space = self.model.space_of(&pane).map(|s| s.id.clone()).ok_or_else(|| format!("no pane {pane:?}"))?;
        let machine = self.machine_of(&space);
        let tab = self.model.fresh_id_on("tb", machine.as_deref());
        let address = self.model.address_of(&pane);
        self.model.pane_to_tab(&pane, &tab, place_arg(a))?;
        if let Some(address) = address {
            self.relabel(vec![address], &space, &tab);
        }
        Ok(json!({ "tab": tab, "pane": pane }))
    }

    fn arrange_dock(&mut self, a: &Value) -> Result<Value, String> {
        let pane = self.pane_arg(a)?;
        let word = arg(a, "direction").ok_or("pane.dock needs direction")?;
        let edge = edge_of(word).ok_or_else(|| format!("pane.dock direction is left, right, up or down, not {word:?}"))?;
        let target = self.model.dock_target(&pane, edge).ok_or("there is no other pane to dock beside")?;
        if self.model.move_pane(&pane, &target, Some(edge)) { Ok(json!({ "pane": pane })) } else { Err("the pane could not be docked".into()) }
    }
}
