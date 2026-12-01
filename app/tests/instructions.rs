//! The walkthrough instructions through the real binary headless: scene `change-instructions` (the player over a walkthrough written with the repository's
//! own instructions, the dialog not open) with scripts on top. A scene has no git and no core; the repository's key is the fixture's `rundr-5c1e9a3f`, and
//! the repository's own text is the file `$RUNDR_HOME/explain/instructions/rundr-5c1e9a3f.md` in a home of the test's own.
//!
//! One run draws one frame at a time, so a step is a run: the same events up to that step, stopped a moment after it. A run that is to leave its files for
//! the next one keeps its home (`Run::home`).

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

mod common;

const SCENE: &str = "change-instructions";
const KEY: &str = "rundr-5c1e9a3f";
const SCENE_TEXT: &str = "Start with the behaviour changes.\nPut the tests in the rest.\nKeep each narration short.";

struct Tree(Value);

impl Tree {
    fn elements(&self) -> &Vec<Value> {
        self.0["elements"].as_array().expect("a tree with elements")
    }

    fn with_key(&self, key: &str) -> Vec<&Value> {
        self.elements().iter().filter(|e| e["key"] == key && e["exiting"] != true).collect()
    }

    fn has(&self, key: &str) -> bool {
        !self.with_key(key).is_empty()
    }

    fn text(&self, key: &str) -> String {
        let found = self.with_key(key);
        assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }

    /// What is typed in the dialog's field.
    fn field(&self) -> String {
        let found: Vec<&Value> = self.with_key("input").into_iter().filter(|e| e["path"].as_str().is_some_and(|p| p.contains("/instructions-input/"))).collect();
        assert_eq!(found.len(), 1, "one dialog field");
        found[0]["text"].as_str().unwrap_or_default().to_owned()
    }

    /// The ids of the drawn menu that is open, in order (empty with none).
    fn menu(&self) -> Vec<String> {
        self.menu_rows().into_iter().map(|(id, _)| id).collect()
    }

    fn menu_titles(&self) -> Vec<String> {
        self.menu_rows().into_iter().map(|(_, title)| title).collect()
    }

    /// The rows of the open menu (`popup-item-<id>`), top to bottom: the id and the words.
    fn menu_rows(&self) -> Vec<(String, String)> {
        let mut rows: Vec<(f64, String, String)> = self.0["elements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| Some((e["rect"][1].as_f64()?, e["key"].as_str()?.strip_prefix("popup-item-")?.to_owned(), e["label"].as_str().or(e["text"].as_str()).unwrap_or_default().to_owned())))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, id, title)| (id, title)).collect()
    }
}

#[derive(Default)]
struct Script {
    events: Vec<Value>,
    t: f64,
}

const STEP: f64 = 0.4;

impl Script {
    fn new() -> Script {
        Script { events: Vec::new(), t: 0.3 }
    }

    fn push(&mut self, event: Value) -> &mut Script {
        self.events.push(event);
        self.t += STEP;
        self
    }

    fn key(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name }))
    }

    fn tap(&mut self, key: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "key": key }))
    }

    fn type_text(&mut self, text: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "type", "text": text, "every": 0.03 }));
        self.t += 0.03 * text.chars().count() as f64;
        self
    }

    /// A right-press on the element, which opens its drawn menu, and a press on its row `id` once it has opened.
    fn menu(&mut self, key: &str, id: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "secondary-click", "key": key }));
        self.t += 0.4;
        let t = self.t;
        self.push(json!({ "t": t, "type": "tap", "key": format!("popup-item-{id}") }))
    }

    /// The right-press alone: the menu is open in the tree.
    fn right_press(&mut self, key: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "secondary-click", "key": key }))
    }

    /// The palette's "Walkthrough instructions for this repository…".
    fn palette(&mut self) -> &mut Script {
        self.primary_shift("p").type_text("walkthrough instr").key("Enter")
    }

    fn primary_shift(&mut self, name: &str) -> &mut Script {
        let t = self.t;
        self.push(json!({ "t": t, "type": "key", "name": name, "cmd": true, "shift": true }))
    }

    fn tree(&self, scene: &str, home: &Path) -> Tree {
        let dir = common::tmp::Tmp::new("instructions");
        let (tree, events) = (dir.join("tree.json"), dir.join("events.json"));
        std::fs::write(&events, serde_json::to_string(&self.events).unwrap()).unwrap();
        let at = (self.t + 0.4).to_string();
        let env = [("RUNDR_HOME", home.to_str().unwrap())];
        common::run_with(scene, "dark", &[&"--tree", &tree, &"--script", &events, &"--at", &at, &"--size", &"1280x800"], &env);
        Tree(serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap())
    }
}

fn file(home: &Path) -> PathBuf {
    home.join("explain").join("instructions").join(format!("{KEY}.md"))
}

#[test]
fn the_scene_is_listed_and_its_walkthrough_header_has_the_mark_with_the_dialog_closed() {
    let home = common::tmp::Tmp::new("instructions-home");
    let tree = Script::new().tree(SCENE, &home);
    assert!(tree.has("instructions-mark"), "the walkthrough was written with the repository's instructions");
    let mark = tree.with_key("instructions-mark")[0];
    assert_eq!(mark["role"], "img");
    assert_eq!(mark["label"], "Custom instructions: repository");
    assert_eq!(mark["help"], "Written with your repository instructions");
    assert!(!tree.has("instructions-dialog") && !tree.has("instructions-applies"), "the dialog is not open");
    // The scene is on rundr's own list.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rundr")).arg("--list-scenes").env("RUNDR_HOME", home.as_os_str()).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).lines().any(|l| l == SCENE), "{}", String::from_utf8_lossy(&out.stdout));
    // Another walkthrough of the fixture has none.
    let plain = Script::new().tree("change-walk", &home);
    assert!(!plain.has("instructions-mark"));
}

#[test]
fn the_space_menu_has_the_item_only_for_a_space_whose_repository_is_known_and_it_opens_the_dialog() {
    let home = common::tmp::Tmp::new("instructions-home");
    // `sp1` has its view (its repository is known from it); `sp2` has been read by nothing in a scene, so it has no repository the app knows.
    let with = Script::new().right_press("space-sp1").tree(SCENE, &home);
    // The rows of Open in (`open-*`: which editors there are depends on the computer) are not what this is about.
    let without_open_in = |rows: Vec<String>| rows.into_iter().filter(|r| !r.starts_with("open-")).collect::<Vec<_>>();
    // The repository is on this computer, so the New worktree row is there too (`worktree_dialog`).
    assert_eq!(without_open_in(with.menu()), ["tab", "change", "files", "instructions", "worktree", "rename", "close"], "{:?}", with.menu_titles());
    assert_eq!(with.menu_titles()[3], "Walkthrough instructions for this repository\u{2026}");
    let without = Script::new().right_press("space-sp2").tree(SCENE, &home);
    // Git has said its folder is in a repository (so it can have a worktree) but nothing read it for instructions: no instructions item.
    assert_eq!(without_open_in(without.menu()), ["tab", "change", "files", "worktree", "rename", "close"], "no instructions item: {:?}", without.menu_titles());
    // Picking it opens the dialog: which applies, the repository, the text in the field, the counter.
    let opened = Script::new().menu("space-sp1", "instructions").tree(SCENE, &home);
    assert!(opened.has("instructions-dialog"));
    assert_eq!(opened.text("instructions-applies"), "Applies to this repository: its own instructions");
    assert_eq!(opened.text("instructions-repo"), "Repository: rundr");
    assert_eq!(opened.field(), SCENE_TEXT);
    assert_eq!(opened.text("instructions-count"), format!("{} of 2000", SCENE_TEXT.chars().count()));
    assert!(!opened.has("instructions-global"));
    assert!(opened.text("instructions-help").contains("not the layout or which files are covered"));
    // Opening it generated nothing.
    assert!(!opened.has("change-generate-cancel"));
}

/// The Overview's "⋯" button and its "Walkthrough instructions…" item (the menu of a page with a request has the watcher's two items above it).
fn open_from_the_overview(s: &mut Script) -> &mut Script {
    s.tap("overview-more").tap("overview-more-menu-item4")
}

#[test]
fn the_palette_and_the_overview_open_it_too_and_a_plain_key_in_it_does_not_make_a_walkthrough() {
    let home = common::tmp::Tmp::new("instructions-home");
    let palette = Script::new().palette().tree(SCENE, &home);
    assert!(palette.has("instructions-dialog"), "the palette's command opens it");
    // The Overview's "⋯" menu, in the fixture whose Overview is for a request.
    let other = common::tmp::Tmp::new("instructions-home-overview");
    let mut open = Script::new();
    let overview = open_from_the_overview(&mut open).tree("change-overview", &other);
    assert!(overview.has("instructions-dialog"), "the Overview's menu opens it");
    assert_eq!(overview.text("instructions-applies"), "Applies to this repository: none", "this home has no text yet");
    // Keys typed into the field are text, not commands of the view: `g`, `w` and `r` neither move nor start anything.
    let typed = Script::new().menu("space-sp1", "instructions").type_text("grw").tree(SCENE, &home);
    assert_eq!(typed.field(), format!("{SCENE_TEXT}grw"));
    assert!(!typed.has("change-generate-cancel"));
}

#[test]
fn typing_a_line_break_and_saving_writes_the_repositorys_file_and_clear_removes_it() {
    let home = common::tmp::Tmp::new("instructions-home");
    assert!(!file(&home).exists());
    // Open from the Overview's button (this home has no text), type two lines and save.
    let mut s = Script::new();
    open_from_the_overview(&mut s).type_text("Tests last.").key("Enter").type_text("Be brief.").tap("instructions-save");
    let saved = s.tree("change-overview", &home);
    assert!(!saved.has("instructions-dialog"), "saving closes it");
    assert_eq!(std::fs::read_to_string(file(&home)).unwrap(), "Tests last.\nBe brief.", "Return is a line break in the field, and the text is the repository's own file");
    // Over the same home the dialog says it applies, and holds the text.
    let mut reopen = Script::new();
    let again = open_from_the_overview(&mut reopen).tree("change-overview", &home);
    assert_eq!(again.text("instructions-applies"), "Applies to this repository: its own instructions");
    assert_eq!(again.field(), "Tests last.\nBe brief.");
    // Clear removes the file.
    let mut clear = Script::new();
    let cleared = open_from_the_overview(&mut clear).tap("instructions-clear").tree("change-overview", &home);
    assert!(!cleared.has("instructions-dialog"));
    assert!(!file(&home).exists(), "Clear removed it");
}

#[test]
fn cancel_and_escape_write_nothing() {
    let home = common::tmp::Tmp::new("instructions-home");
    let mut s = Script::new();
    open_from_the_overview(&mut s).type_text("never saved").tap("instructions-cancel");
    let cancelled = s.tree("change-overview", &home);
    assert!(!cancelled.has("instructions-dialog"));
    assert!(!file(&home).exists(), "Cancel wrote nothing");
    let mut s = Script::new();
    open_from_the_overview(&mut s).type_text("never saved").key("Escape");
    let escaped = s.tree("change-overview", &home);
    assert!(!escaped.has("instructions-dialog"), "Escape closes it");
    assert!(!file(&home).exists(), "Escape wrote nothing");
    // With text already saved, Escape leaves it as it was.
    std::fs::create_dir_all(file(&home).parent().unwrap()).unwrap();
    std::fs::write(file(&home), "kept").unwrap();
    let mut s = Script::new();
    open_from_the_overview(&mut s).type_text(" and more").key("Escape");
    s.tree("change-overview", &home);
    assert_eq!(std::fs::read_to_string(file(&home)).unwrap(), "kept");
}
