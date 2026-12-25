//! What a release is as a command: the drop and the keyboard's command are the same, so the machine's [`Intent`] names the command and its arguments.

use super::Intent;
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
        Intent::JoinFolder { space, folder } => ("folder.put", json!({ "space": space, "folder": folder })),
        Intent::MoveFolder { folder, target, before } => ("folder.move", json!({ "id": folder, "target": target, "before": before })),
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
