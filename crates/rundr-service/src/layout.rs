//! Which workspaces there are, with no window: the layout document the window keeps in the core (`doc.get`, name `herdr-app`: the spaces, their folders and the terminals in their tabs) and what git says of each
//! space's folder. A space is a **workspace** (its automations' memory is kept under its checkout's folder, so two spaces on one folder are one workspace, as in the window).
//!
//! The terminals a space has are the document's, plus the ones the core labels `herdr.space` with the space's id and the document does not (an agent an automation started before a window adopted it).
//! Remote machines are not a goal of the engine: only this machine's document is read.

use std::collections::BTreeMap;

use rundr_automations::workspace::Workspace;
use rundr_core::hc::Core;
use rundr_core::mirror::Document;
use rundr_core::model::{Model, folder_name};
use serde_json::{Value, json};

use crate::Probes;
use crate::reach::{Records, Space};

/// A space and the workspace it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub space: Space,
    pub ws: Workspace,
    /// The commit the checkout is at (empty: not known, as for a workspace the previous engine kept): not part of the workspace, so that a commit is no change of the layout.
    pub head: String,
}

/// The folder a space's first terminal works in now (the core's record says: the program's own working folder, else where it was started), else the space's own.
fn folder_of(space: &rundr_core::model::Space, records: &Records) -> String {
    let first = space.tabs.iter().flat_map(|t| t.root.terminals()).filter_map(|n| n.terminal()).find(|a| records.live.contains_key(*a));
    first
        .and_then(|a| records.live.get(a))
        .and_then(|r| r.pointer("/foreground/cwd").and_then(Value::as_str).or_else(|| r.get("cwd").and_then(Value::as_str)))
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| space.folder.clone())
}

/// The workspaces of a layout document, from what the core says of its terminals and what git says of the folders. `home`: the person's home folder (a space there is called `~`).
pub fn found(document: &Document, records: &Records, probes: &Probes, home: &str) -> Vec<Found> {
    let mut model = Model::default();
    document.replace(&mut model, None);
    let mut cache: BTreeMap<String, rundr_core::model::FolderInfo> = BTreeMap::new();
    let mut out: Vec<Found> = Vec::new();
    for space in &model.spaces {
        let folder = folder_of(space, records);
        let info = cache.entry(folder.clone()).or_insert_with(|| (probes.folder)(&folder)).clone();
        let directory = if info.top.is_empty() { folder.clone() } else { info.top.clone() };
        let shown = space.name();
        let name = if shown.is_empty() { folder_name(&directory, home) } else { shown };
        let terminals: Vec<String> = space.tabs.iter().flat_map(|t| t.root.terminals()).filter_map(|n| n.terminal().map(str::to_owned)).collect();
        let ws = Workspace { key: Workspace::key_of(None, &directory), name, directory, repo: info.repo.clone(), branch: info.branch.clone().unwrap_or_default(), machine: None, front: false };
        // Two spaces on one folder are one workspace: the first stands for both, and it has the terminals of both.
        match out.iter_mut().find(|f| f.ws.key == ws.key) {
            Some(same) => same.space.terminals.extend(terminals),
            None => out.push(Found { space: Space { id: space.id.clone(), terminals }, ws, head: info.head.clone() }),
        }
    }
    out
}

/// Reads the layout document of this machine. `None` when the core has none (nothing has made a space yet).
pub fn read(core: &Core) -> Result<Document, String> {
    let result = core.call("doc.get", json!({ "name": "herdr-app" })).map_err(|e| format!("{e:#}"))?;
    if result["value"].is_null() {
        return Ok(Document::default());
    }
    serde_json::from_value(result["value"].clone()).map_err(|e| format!("the layout document does not read: {e}"))
}
