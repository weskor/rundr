//! Scripted input on a scene: the real binary, headless, driven by a `--script` and read back
//! from the `--tree` dump.

use serde_json::Value;

mod common;

/// The elements of a tree dump.
fn elements(tree: &Value) -> &Vec<Value> {
    tree["elements"].as_array().expect("the dump lists its elements")
}

/// The pane whose terminal has the keyboard, if any (a scene starts with none: the keyboard
/// moves only when something is focused).
fn focused_pane(tree: &Value) -> Option<String> {
    let focused: Vec<&str> = elements(tree).iter().filter(|e| e["focused"] == true).filter_map(|e| e["path"].as_str()).filter(|p| p.contains("/pane-")).collect();
    assert!(focused.len() <= 1, "at most one terminal has the keyboard: {focused:?}");
    focused.first().and_then(|path| path.split('/').find(|part| part.starts_with("pane-"))).map(str::to_owned)
}

fn has(tree: &Value, key: &str) -> bool {
    elements(tree).iter().any(|e| e["key"] == key)
}

fn dump(script: Option<&str>) -> Value {
    let dir = std::env::temp_dir().join(format!("rundr-scripted-{}-{}", std::process::id(), script.is_some()));
    std::fs::create_dir_all(&dir).unwrap();
    let tree = dir.join("tree.json");
    let mut args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &tree];
    let events = dir.join("events.json");
    if let Some(script) = script {
        std::fs::write(&events, script).unwrap();
        args.extend([&"--script" as &dyn AsRef<std::ffi::OsStr>, &events]);
    }
    common::run("toast", "dark", &args);
    let tree = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    tree
}

/// Pressing a toast dismisses it and shows the agent it names (`agent.focus`).
#[test]
fn pressing_a_toast_dismisses_it_and_focuses_its_agent() {
    let before = dump(None);
    assert!(has(&before, "toast-1"), "the scene shows its toast");
    assert_ne!(focused_pane(&before).as_deref(), Some("pane-p2"));

    let after = dump(Some(r#"[{"t": 0.5, "type": "tap", "key": "toast-1"}]"#));
    assert!(!has(&after, "toast-1"), "the pressed toast is gone");
    assert_eq!(focused_pane(&after).as_deref(), Some("pane-p2"), "the toast named the agent in the second pane");
}
