//! What a screen reader meets of a key hint (`rundr_ui::widgets::key_hint`), read from the palette scene's accessibility tree: one thing with a name a person can say, and none of its caps a node
//! of its own (read as "C T R L", or as the name of a glyph).

use crate::common;
use serde_json::Value;

/// Every node of the tree under `node`, `node` first.
fn walk<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(node);
    for child in node["children"].as_array().into_iter().flatten() {
        walk(child, out);
    }
}

#[test]
fn every_key_hint_of_the_palette_is_one_group_with_a_spoken_name_and_its_caps_are_not_nodes() {
    let dir = common::tmp::Tmp::new("keys-tree");
    let path = dir.join("tree.json");
    common::run("palette", "dark", &[&"--tree", &path]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut nodes = Vec::new();
    walk(&tree["accessibility"], &mut nodes);
    let rows: Vec<&&Value> = nodes.iter().filter(|n| n["key"].as_str().is_some_and(|k| k.starts_with("palette-row-"))).collect();
    assert!(rows.len() > 3, "the scene lists commands: {}", rows.len());
    let mut hints = Vec::new();
    for row in &rows {
        let mut under = Vec::new();
        walk(row, &mut under);
        hints.extend(under.into_iter().filter(|n| n["key"] == "keys"));
    }
    assert!(!hints.is_empty(), "some command of the scene has a key");
    for hint in &hints {
        assert_eq!(hint["role"], "group", "{hint}");
        let name = hint["name"].as_str().unwrap_or_default();
        assert!(!name.is_empty(), "a hint has a name: {hint}");
        assert!(hint["children"].as_array().is_none_or(|c| c.is_empty()), "no cap is a node of its own: {hint}");
    }
    let names: Vec<&str> = hints.iter().filter_map(|h| h["name"].as_str()).collect();
    if !cfg!(target_os = "macos") {
        assert!(names.contains(&"Control Shift N"), "New space: {names:?}");
    }
    // No node of the tree is a cap's capitals: the keys are said once, by the group.
    for node in &nodes {
        assert!(!matches!(node["name"].as_str(), Some("CTRL" | "SHIFT" | "PAGE DOWN" | "ENTER")), "a cap read on its own: {node}");
    }
}
