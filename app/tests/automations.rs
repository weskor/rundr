//! The Automations page through the real binary, headless: every scene of the page and of its Settings section draws in both themes and at the sizes the page is made for (1280x800, 1000x700,
//! and a narrow 760x1000), each shows what it is a scene of, an idle page draws no frames, a scripted press opens and closes the editor, and the status dots are drawn in the colour of their
//! state. The rules of the page that are about what it does (nothing makes an automation press Enter in one step, a hand-edited file loads paused, the Test panel never types, a workspace's
//! data goes with it after a confirm, history and marks are always written) are proven in process, in `app/src/autopage/page_tests.rs`.

use serde_json::Value;

mod common;

/// Every scene of the page, with the keys its tree must have: what it is a scene of.
const SCENES: &[(&str, &[&str])] = &[
    ("automations-empty", &["autos-empty", "autos-add-defaults"]),
    ("automations-defaults", &["auto-list", "auto-detail-header"]),
    ("automations", &["auto-list", "auto-detail-header", "auto-dot"]),
    ("automations-paused", &["auto-banner-failed", "auto-resume-failed", "auto-show-output"]),
    ("automations-paused-all", &["autos-paused", "autos-resume-all"]),
    ("automations-outside", &["auto-banner-review", "auto-resume-review"]),
    ("automations-history", &["auto-section-history", "auto-history"]),
    ("automations-workspace", &["auto-switch", "auto-forget"]),
    ("automations-workspace-history", &["autos-ws-history", "auto-ws-hist"]),
    ("automations-editor-event", &["editor-kinds", "editor-save"]),
    ("automations-editor-idle", &["editor-idle", "editor-save"]),
    ("automations-editor-behind", &["editor-behind", "editor-save"]),
    ("automations-editor-at", &["editor-at", "editor-next-runs"]),
    ("automations-editor-every", &["editor-every", "editor-next-runs"]),
    ("automations-editor-cron", &["editor-cron", "editor-cron-words", "editor-next-runs"]),
    ("automations-editor-conditions", &["editor-conditions", "editor-generated"]),
    ("automations-editor-script", &["editor-script-input", "editor-script-problem"]),
    ("automations-editor-enter", &["editor-enter-warning", "editor-mode"]),
    ("automations-editor-test", &["editor-test", "test-result", "test-block", "test-typed-text"]),
    ("automations-editor-test-script", &["test-result", "test-typed-text", "test-state"]),
    ("automations-delete", &["delete-ok", "delete-cancel"]),
    ("automations-run", &["run-ok", "run-sample-0"]),
    ("automations-resume-enter", &["resume-ok", "resume-cancel"]),
    ("automations-forget", &["forget-ok", "forget-cancel"]),
    ("automations-discard", &["discard-ok", "discard-keep"]),
    ("automations-mark", &["header-auto-p2", "space-auto-sp2", "ag-auto-t2"]),
    ("automations-toast", &["space-auto-sp1", "ag-auto-t1"]),
    ("automations-waiting", &["auto-waiting-words"]),
    ("automations-fresh-tab", &["status-toast-1", "toast-show"]),
    ("automations-unavailable", &["auto-unavailable", "auto-waiting-words"]),
    ("automations-blocked", &["auto-waiting-words"]),
    ("automations-unknown", &["auto-waiting-words"]),
    ("automations-draft", &["auto-waiting-words"]),
    ("automations-busy", &["auto-waiting-words"]),
    ("automations-why", &["why-fact-0", "why-decision-0", "why-copy", "auto-waiting-words"]),
    ("automations-confirmed", &["space-auto-sp2", "ag-auto-t2"]),
    ("automations-unconfirmed", &["auto-section-history", "auto-history"]),
    ("automations-replayed", &["auto-history-0-replayed"]),
    ("settings-automations", &["automations-run", "automations-allowlist", "automations-limits"]),
];

fn tree(scene: &str, theme: &str, size: &str, extra: &[&dyn AsRef<std::ffi::OsStr>]) -> (Value, String) {
    let dir = common::tmp::Tmp::new(&format!("automations-{scene}-{theme}"));
    let file = dir.join("tree.json");
    let mut args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--tree", &file, &"--size", &size];
    args.extend_from_slice(extra);
    let stderr = common::run_with(scene, theme, &args, &[]);
    (serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap(), stderr)
}

fn has(tree: &Value, key: &str) -> bool {
    tree["elements"].as_array().unwrap().iter().any(|e| e["key"] == key)
}

fn listed() -> Vec<String> {
    let home = common::tmp::Tmp::new("automations-list");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rundr")).arg("--list-scenes").env("RUNDR_HOME", home.as_os_str()).output().unwrap();
    String::from_utf8_lossy(&out.stdout).split_whitespace().map(str::to_owned).collect()
}

#[test]
fn every_scene_of_the_page_is_listed_and_draws_what_it_is_a_scene_of_in_both_themes() {
    let all = listed();
    let ours: Vec<&String> = all.iter().filter(|s| s.starts_with("automations") || *s == "settings-automations").collect();
    assert_eq!(ours.len(), SCENES.len(), "the scenes of the page and the table of this test must be the same list: {ours:?}");
    for (scene, keys) in SCENES {
        assert!(all.iter().any(|s| s == scene), "{scene} is not a scene");
        for theme in ["dark", "light"] {
            let (t, _) = tree(scene, theme, "1000x700", &[]);
            for key in *keys {
                assert!(has(&t, key), "{scene} {theme}: no element {key:?}");
            }
        }
    }
}

#[test]
fn the_page_draws_at_the_sizes_it_is_made_for() {
    for (scene, keys) in [("automations", &["auto-list", "auto-dot"][..]), ("automations-paused", &["auto-banner-failed"][..]), ("automations-editor-event", &["editor-save"][..]), ("automations-workspace", &["auto-switch"][..]), ("automations-empty", &["autos-empty"][..])] {
        for size in ["1280x800", "760x1000"] {
            for theme in ["dark", "light"] {
                let (t, _) = tree(scene, theme, size, &[]);
                for key in keys {
                    // A narrow window shows the list alone, and the inspector only once a row is opened: what the list shows is there.
                    if size == "760x1000" && *key == "auto-banner-failed" {
                        assert!(has(&t, "auto-list"), "{scene} {theme} {size}");
                        continue;
                    }
                    assert!(has(&t, key), "{scene} {theme} {size}: no element {key:?}");
                }
                if size == "760x1000" && scene != "automations-editor-event" {
                    assert!(!has(&t, "autos-split"), "{scene} {theme} {size}: one column, not two");
                }
            }
        }
    }
}

#[test]
fn an_idle_page_and_an_open_editor_draw_no_frames_once_they_have_settled() {
    /// The number after "animating frames" in the run's output.
    fn animating(stderr: &str) -> u32 {
        let label = "animating frames";
        let at = stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{stderr}")) + label.len();
        stderr[at..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?}"))
    }
    for scene in ["automations", "automations-editor-event", "automations-workspace"] {
        let (_, soon) = tree(scene, "dark", "1280x800", &[&"--at", &"3"]);
        let (_, later) = tree(scene, "dark", "1280x800", &[&"--at", &"4"]);
        assert_eq!(animating(&soon), animating(&later), "{scene} still draws frames after 3 s:\n{soon}\n{later}");
    }
}

#[test]
fn a_scripted_press_opens_the_editor_and_cancel_closes_it_again() {
    let dir = common::tmp::Tmp::new("automations-script");
    let events = dir.join("events.json");
    std::fs::write(&events, r#"[{"t": 0.5, "type": "tap", "key": "automations-new"}]"#).unwrap();
    let (t, _) = tree("automations", "dark", "1280x800", &[&"--script", &events, &"--at", &"2"]);
    assert!(has(&t, "editor") && has(&t, "editor-save") && !has(&t, "auto-list"), "New automation opens the editor in place of the list");
    std::fs::write(&events, r#"[{"t": 0.5, "type": "tap", "key": "automations-new"}, {"t": 1.0, "type": "tap", "key": "editor-cancel"}]"#).unwrap();
    let (t, _) = tree("automations", "dark", "1280x800", &[&"--script", &events, &"--at", &"2.5"]);
    assert!(has(&t, "auto-list") && !has(&t, "editor"), "Cancel on an untouched form closes it without asking");
}

/// The colour each row's status dot is drawn in (the tree's `fill` of the dot inside `auto-dot`), by the row's state: the scene has active, paused by you, and paused after a failure.
fn dot_colours(t: &Value) -> Vec<String> {
    t["elements"].as_array().unwrap().iter().filter(|e| e["key"] == "status-dot" && e["path"].as_str().is_some_and(|p| p.contains("/auto-dot/"))).filter_map(|e| e["fill"].as_str().map(str::to_owned)).collect()
}

#[test]
fn the_status_dots_say_active_paused_and_failed_in_three_colours_in_either_theme() {
    for theme in ["dark", "light"] {
        let (t, _) = tree("automations", theme, "1280x800", &[]);
        let colours = dot_colours(&t);
        assert!(colours.len() >= 6, "{theme}: a dot for every row: {colours:?}");
        let mut distinct = colours.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 3, "{theme}: active, paused by you and paused after a failure are three colours: {distinct:?}");
        // The dot of a failure is in the red family, an active one in the green family, whichever the theme.
        let channels = |hex: &str| (u8::from_str_radix(&hex[1..3], 16).unwrap(), u8::from_str_radix(&hex[3..5], 16).unwrap());
        assert!(distinct.iter().any(|c| { let (r, g) = channels(c); r > g + 40 }), "{theme}: a red dot: {distinct:?}");
        assert!(distinct.iter().any(|c| { let (r, g) = channels(c); g > r + 40 }), "{theme}: a green dot: {distinct:?}");
    }
}
