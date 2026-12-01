//! Open in, through the real binary headless: a scene, a script of right-clicks and presses, and what the launcher was asked to start read back from the file
//! `RUNDR_TEST_OPEN_IN_LOG` names (a scene run never starts an editor: it records). The editors that count as installed are `RUNDR_TEST_OPEN_IN_APPS`.

use serde_json::{Value, json};

mod common;

/// What a run of `scene` with `events` started, one `[program, args…]` for each launch, and the run's home.
fn launches(scene: &str, events: Value, apps: &str) -> (Vec<Vec<String>>, std::path::PathBuf) {
    let dir = common::tmp::Tmp::new("open-in");
    let (home, log, script) = (dir.join("home"), dir.join("launches.txt"), dir.join("events.json"));
    std::fs::write(&script, events.to_string()).unwrap();
    common::run_with(scene, "dark", &[&"--script", &script, &"--at", &"2.2", &"--size", &"1280x800"], &[("RUNDR_HOME", home.to_str().unwrap()), ("RUNDR_TEST_OPEN_IN_APPS", apps), ("RUNDR_TEST_OPEN_IN_LOG", log.to_str().unwrap())]);
    let seen = std::fs::read_to_string(&log).unwrap_or_default();
    (seen.lines().map(|l| serde_json::from_str(l).unwrap()).collect(), home)
}

fn right_click_then_tap(key: &str, item: &str) -> Value {
    json!([{ "t": 0.4, "type": "secondary-click", "key": key }, { "t": 1.2, "type": "tap", "key": format!("popup-item-{item}") }])
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn a_space_menu_press_starts_the_editor_on_the_spaces_folder_with_exactly_these_arguments() {
    let (started, home) = launches("openin-sidebar", right_click_then_tap("space-sp3", "open-preferred"), "vscode,cursor,zed");
    let folder = home.join("openin/sp3").to_string_lossy().into_owned();
    assert_eq!(started, [words(&["/usr/bin/code", "--", &folder])]);
    // Another editor from the list, and the file manager.
    let (started, home) = launches("openin-sidebar", json!([{ "t": 0.4, "type": "secondary-click", "key": "space-sp3" }, { "t": 1.0, "type": "move", "key": "popup-item-open-in" }, { "t": 1.8, "type": "tap", "key": "popup-item-open-app-cursor" }]), "vscode,cursor,zed");
    assert_eq!(started, [words(&["/usr/bin/cursor", "--", &home.join("openin/sp3").to_string_lossy()])]);
}

#[test]
fn the_changes_views_open_the_file_at_the_line_and_a_file_the_change_deleted_starts_nothing() {
    let (started, home) = launches("openin-review", right_click_then_tap("f0", "open-preferred"), "zed,vscode");
    let parse = home.join("openin/repo/src/review/parse.rs").to_string_lossy().into_owned();
    assert_eq!(started, [words(&["/usr/bin/code", "--goto", &format!("{parse}:10")])], "the classic view's header");
    let (started, home) = launches("openin-next", right_click_then_tap("df0.n43", "open-preferred"), "zed");
    let parse = home.join("openin/repo/src/review/parse.rs").to_string_lossy().into_owned();
    assert_eq!(started, [words(&["/usr/bin/zed", &format!("{parse}:43")])], "a line of the next view's diff, in Zed's own form");
    let (started, _) = launches("openin-next", right_click_then_tap("src/review/legacy.rs", "open-preferred"), "zed");
    assert!(started.is_empty(), "deleted in this change: {started:?}");
}

#[test]
fn a_launch_that_fails_is_a_toast_with_the_reason() {
    let dir = common::tmp::Tmp::new("open-in-fail");
    let (home, tree, script) = (dir.join("home"), dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&script, right_click_then_tap("space-sp3", "open-preferred").to_string()).unwrap();
    // A log that is a folder cannot be written: the launch fails, as a program that is gone does.
    let unwritable = dir.join("a-folder");
    std::fs::create_dir_all(&unwritable).unwrap();
    common::run_with("openin-sidebar", "dark", &[&"--script", &script, &"--tree", &tree, &"--at", &"2.4", &"--size", &"1280x800"], &[("RUNDR_HOME", home.to_str().unwrap()), ("RUNDR_TEST_OPEN_IN_APPS", "vscode"), ("RUNDR_TEST_OPEN_IN_LOG", unwritable.to_str().unwrap())]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let texts: Vec<&str> = tree["elements"].as_array().unwrap().iter().filter_map(|e| e["text"].as_str()).collect();
    assert!(texts.contains(&"Couldn't open in VS Code"), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("/usr/bin/code: ") && t.contains("Is a directory") && !t.contains("os error")), "{texts:?}");
    assert!(texts.contains(&"Copy details"), "a failure has Copy details: {texts:?}");
}

#[test]
fn nothing_is_started_by_a_scene_that_was_given_no_log() {
    // The program is not on this computer: a real launch of it would fail and show a toast; a scene run drops it.
    let dir = common::tmp::Tmp::new("open-in-dropped");
    let (home, tree, script) = (dir.join("home"), dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&script, right_click_then_tap("space-sp3", "open-preferred").to_string()).unwrap();
    common::run_with("openin-sidebar", "dark", &[&"--script", &script, &"--tree", &tree, &"--at", &"2.4", &"--size", &"1280x800"], &[("RUNDR_HOME", home.to_str().unwrap()), ("RUNDR_TEST_OPEN_IN_APPS", "vscode")]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    assert!(tree["elements"].as_array().unwrap().iter().all(|e| !e["text"].as_str().is_some_and(|t| t.starts_with("Couldn't open"))));
}
