//! What `rundr automation why` reads of the window's layout document (`doc.get herdr-app`) and of its own command line: the spaces by the name the window shows, which terminals are in them, and the one
//! option (`--space NAME`). Pure over the JSON the host hands over.

use std::path::Path;

use serde_json::Value;

pub const USAGE: &str = "rundr automation why <terminal address>
rundr automation why --space NAME";

/// A space of the layout document as the window names it, and where its terminals are.
pub struct Space {
    pub id: String,
    pub shown: String,
    pub folder_name: String,
    pub terminals: Vec<String>,
}

/// Every space of the window's layout document: its id, the name the window shows for it (its own, else its folder's), and the addresses of its terminals.
pub fn spaces(layout: &Value) -> Vec<Space> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if let Some(t) = map.get("terminal").and_then(Value::as_str) {
                    out.push(t.to_owned());
                }
                map.values().for_each(|c| walk(c, out));
            }
            Value::Array(items) => items.iter().for_each(|c| walk(c, out)),
            _ => {}
        }
    }
    layout["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|space| {
            let folder_name = space["folder"].as_str().and_then(|f| Path::new(f).file_name()).and_then(|n| n.to_str()).unwrap_or_default().to_owned();
            let shown = space["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| folder_name.clone(), str::to_owned);
            let mut terminals = Vec::new();
            walk(&space["tabs"], &mut terminals);
            Space { id: space["id"].as_str().unwrap_or_default().to_owned(), shown, folder_name, terminals }
        })
        .collect()
}

/// The name of the space `address` is in, or none.
pub fn workspace_of(layout: &Value, address: &str) -> String {
    spaces(layout).into_iter().find(|s| s.terminals.iter().any(|t| t == address)).map(|s| s.shown).unwrap_or_default()
}

pub fn flags(args: &[String]) -> Result<(Vec<String>, std::collections::BTreeMap<String, String>), String> {
    let mut positional = Vec::new();
    let mut values = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if !["space"].contains(&name.split('=').next().unwrap_or_default()) {
                return Err(format!("unknown option: --{name}"));
            }
            if let Some((k, v)) = name.split_once('=') {
                values.insert(k.to_owned(), v.to_owned());
            } else {
                i += 1;
                values.insert(name.to_owned(), args.get(i).cloned().ok_or_else(|| format!("--{name} needs a value"))?);
            }
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    Ok((positional, values))
}
