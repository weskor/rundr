//! Open in, in the window: a scene drawn by rune's runtime, right-clicked and pressed, with the launcher and the editors that are installed put in place by the seam
//! (`Seam`): what was started is read back as the exact program and arguments. Nothing is started, and no editor is needed.

use crate::open_in::menu::{DELETED, FOLDER_GONE, ONLY_HERE};
use crate::open_in::{Launcher, Seam, fixed, set_seam};
use crate::settings;
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Runtime, Tx};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

thread_local! {
    /// The folder the window of this test keeps its files (and the scenes' folders and repository) in, for the life of the test's thread.
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("open-in-ui");
}

type Launches = Rc<RefCell<Vec<(String, Vec<String>)>>>;

/// What the seam's launcher was asked to start, and what it says when it is asked while `fail` is set.
struct Rec {
    seen: Launches,
    fail: Option<&'static str>,
}

impl Launcher for Rec {
    fn spawn(&self, program: &str, args: &[String]) -> Result<(), String> {
        if let Some(why) = self.fail {
            return Err(why.to_owned());
        }
        self.seen.borrow_mut().push((program.to_owned(), args.to_vec()));
        Ok(())
    }
}

struct Window {
    rt: Runtime<Rundr>,
    seen: Launches,
}

/// A window over `scene` at 1280x800 with VS Code, Cursor and Zed installed and a launcher that records.
fn window(scene: &str) -> Window {
    window_with(scene, &["vscode", "cursor", "zed"], None)
}

fn window_with(scene: &str, installed: &[&str], fail: Option<&'static str>) -> Window {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
    let seen: Launches = Rc::default();
    set_seam(Some(Seam { launcher: Some(Rc::new(Rec { seen: seen.clone(), fail })), installed: Some(fixed(installed.iter().copied())) }));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    // What the window does each frame of its clock: brings the `next` view's code view up to date with the model.
    s.poll_change_at(1.0, &mut Tx::default());
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 900.0), Env::new(true, 1.0), text);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    Window { rt, seen }
}

impl Window {
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn find(&self, key: &str) -> rune::ElementInfo {
        let hit = |k: &str| match key.strip_suffix('*') {
            Some(prefix) => k.starts_with(prefix),
            None => k == key,
        };
        self.rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(hit) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}"))
    }

    fn has(&self, key: &str) -> bool {
        self.rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
    }

    fn centre(&self, key: &str) -> (f32, f32) {
        let r = self.find(key).rect;
        (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
    }

    fn right_click(&mut self, key: &str) {
        let (x, y) = self.centre(key);
        self.rt.pointer_move(x, y);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.frames(30);
    }

    fn tap(&mut self, key: &str) {
        let (x, y) = self.centre(key);
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frames(30);
    }

    /// The pointer over a row, long enough for a submenu to open beside it.
    fn hover(&mut self, key: &str) {
        let (x, y) = self.centre(key);
        self.rt.pointer_move(x, y);
        self.frames(30);
    }

    /// The ids of the rows the open menu has, top to bottom.
    fn rows(&self) -> Vec<String> {
        let mut rows: Vec<_> = self.rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| Some((e.rect[0], e.rect[1], e.key?.strip_prefix("popup-item-")?.to_owned()))).collect();
        rows.sort_by(|a, b| (a.0 as i32, a.1).partial_cmp(&(b.0 as i32, b.1)).unwrap());
        rows.into_iter().map(|(.., id)| id).collect()
    }

    fn open_rows(&self) -> Vec<String> {
        self.rows().into_iter().filter(|r| r.starts_with("open-")).collect()
    }

    /// Every text drawn inside the element with `key` (a menu row's title and its hint).
    fn words_in(&self, key: &str) -> String {
        let marker = format!("/{key}/");
        self.rt.elements().iter().filter(|e| e.path.contains(&marker) || e.key.as_deref() == Some(key)).filter_map(|e| e.text.clone()).collect::<Vec<_>>().join(" ")
    }

    fn menu_open(&self) -> bool {
        self.has("popup-menu")
    }

    fn launches(&self) -> Vec<(String, Vec<String>)> {
        self.seen.borrow().clone()
    }

    fn state(&mut self) -> &mut Rundr {
        &mut self.rt.state
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        set_seam(None);
    }
}

fn scene_dir(name: &str) -> String {
    settings::home_dir().join("openin").join(name).to_string_lossy().into_owned()
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

fn started(program: &str, args: &[&str]) -> Vec<(String, Vec<String>)> {
    vec![(program.to_owned(), strings(args))]
}

fn repo_file(path: &str) -> String {
    scene_dir("repo") + "/" + path
}

// ---- the menus ----------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_space_menu_has_open_in_the_editor_the_list_and_the_file_manager_before_rename_and_a_press_starts_the_editor_on_its_folder() {
    let mut w = window("openin-sidebar");
    w.right_click("space-sp3");
    let rows = w.rows();
    let at = |id: &str| rows.iter().position(|r| r == id).unwrap_or_else(|| panic!("{id} in {rows:?}"));
    assert!(at("change") < at("open-preferred") && at("open-preferred") < at("open-in") && at("open-in") < at("open-files") && at("open-files") < at("rename") && at("rename") < at("close"), "{rows:?}");
    assert_eq!(w.words_in("popup-item-open-preferred"), "Open in VS Code");
    assert_eq!(w.words_in("popup-item-open-files"), "Show in file manager");
    w.tap("popup-item-open-preferred");
    assert!(!w.menu_open(), "a pick closes the menu");
    assert_eq!(w.launches(), started("/usr/bin/code", &["--", &scene_dir("sp3")]));
}

#[test]
fn the_list_has_every_editor_found_with_the_preferred_one_checked_and_a_pick_there_starts_that_editor() {
    let mut w = window("openin-sidebar");
    w.right_click("space-sp3");
    assert!(!w.has("popup-item-open-app-zed"), "the list is a submenu, closed");
    w.hover("popup-item-open-in");
    let rows = w.open_rows();
    assert_eq!(&rows[rows.len() - 3..], ["open-app-vscode", "open-app-cursor", "open-app-zed"], "{rows:?}");
    w.tap("popup-item-open-app-zed");
    assert_eq!(w.launches(), started("/usr/bin/zed", &["--", &scene_dir("sp3")]));
}

#[cfg(target_os = "linux")]
#[test]
fn show_in_the_file_manager_opens_the_folder_with_xdg_open() {
    let mut w = window("openin-sidebar");
    w.right_click("space-sp3");
    w.tap("popup-item-open-files");
    assert_eq!(w.launches(), started("xdg-open", &[&scene_dir("sp3")]));
}

#[test]
fn the_setting_changes_what_comes_first_and_an_editor_that_is_gone_is_the_first_one_found() {
    let mut w = window("openin-sidebar");
    w.state().settings.open_in = "zed".to_owned();
    w.right_click("space-sp3");
    assert_eq!(w.words_in("popup-item-open-preferred"), "Open in Zed");
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("/usr/bin/zed", &["--", &scene_dir("sp3")]));
    let mut gone = window_with("openin-sidebar", &["cursor"], None);
    gone.state().settings.open_in = "zed".to_owned();
    gone.right_click("space-sp3");
    assert_eq!(gone.words_in("popup-item-open-preferred"), "Open in Cursor", "Zed is not installed (any more)");
}

#[test]
fn a_command_of_the_persons_own_is_in_the_list_and_runs_with_the_path_as_one_argument() {
    let mut w = window("openin-sidebar");
    w.state().settings.open_in = "custom".to_owned();
    w.state().settings.open_in_custom = "my-editor --at {path} --line {line}".to_owned();
    w.right_click("space-sp3");
    assert_eq!(w.words_in("popup-item-open-preferred"), "Open in Custom command");
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("my-editor", &["--at", &scene_dir("sp3"), "--line", "1"]));
}

#[test]
fn with_no_editor_found_the_menu_says_so_and_the_file_manager_still_opens_the_folder() {
    let mut w = window_with("openin-sidebar", &[], None);
    w.right_click("space-sp3");
    assert_eq!(w.open_rows(), ["open-none", "open-files"]);
    assert!(w.words_in("popup-item-open-none").contains("None found: add one in Settings"), "{}", w.words_in("popup-item-open-none"));
    w.tap("popup-item-open-none");
    assert!(w.launches().is_empty(), "a row that is off does nothing");
    let again = w.menu_open();
    assert!(again, "and the menu stays");
}

#[test]
fn a_space_on_another_machine_has_the_rows_off_and_says_why_and_nothing_is_started() {
    let mut w = window("openin-remote");
    w.right_click("space-sp1");
    let rows = w.open_rows();
    assert!(rows.contains(&"open-preferred".to_owned()) && rows.contains(&"open-files".to_owned()), "{rows:?}");
    assert!(w.words_in("popup-item-open-preferred").contains(ONLY_HERE), "{}", w.words_in("popup-item-open-preferred"));
    w.tap("popup-item-open-preferred");
    w.tap("popup-item-open-files");
    assert!(w.launches().is_empty());
}

#[test]
fn a_space_whose_folder_is_gone_says_so() {
    let mut w = window("openin-sidebar");
    let _ = std::fs::remove_dir_all(scene_dir("sp3"));
    w.right_click("space-sp3");
    assert!(w.words_in("popup-item-open-preferred").contains(FOLDER_GONE));
    w.tap("popup-item-open-preferred");
    assert!(w.launches().is_empty());
}

#[test]
fn a_terminal_menu_opens_its_working_directory_and_has_nothing_where_that_is_not_known() {
    let mut w = window("openin-terminal");
    w.right_click("rundr-term-*");
    assert_eq!(w.open_rows().first().map(String::as_str), Some("open-preferred"));
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("/usr/bin/code", &["--", &scene_dir("sp1")]));
    let mut unknown = window("openin-terminal-unknown");
    unknown.right_click("rundr-term-*");
    assert!(unknown.menu_open(), "the menu is there");
    assert!(unknown.open_rows().is_empty(), "with none of Open in: {:?}", unknown.rows());
}

#[test]
fn a_tab_menu_opens_its_focused_panes_folder_and_a_remote_tab_says_why_not() {
    let mut w = window("openin-sidebar");
    let space = w.state().model.space_of("tab6").map(|p| p.id.clone()).unwrap();
    w.right_click("t-tab6");
    assert!(w.open_rows().contains(&"open-preferred".to_owned()), "{:?}", w.rows());
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("/usr/bin/code", &["--", &scene_dir(&space)]));
    // A tab of the space on another machine.
    let mut remote = window("openin-remote");
    remote.right_click("t-tab1");
    assert!(remote.words_in("popup-item-open-preferred").contains(ONLY_HERE), "{}", remote.words_in("popup-item-open-preferred"));
    remote.tap("popup-item-open-preferred");
    assert!(remote.launches().is_empty());
}

// ---- the Changes view ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_classic_file_header_opens_the_file_at_its_first_changed_line_and_a_line_opens_that_line() {
    let mut w = window("openin-review");
    w.right_click("f0");
    assert_eq!(w.words_in("popup-item-open-preferred"), "Open in VS Code");
    assert!(w.rt.elements().iter().any(|e| e.text.as_deref() == Some("parse.rs:10")), "the menu is titled by what it opens");
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("/usr/bin/code", &["--goto", &(repo_file("src/review/parse.rs") + ":10")]));
    // A removed line is where the lines after it start, an added line is its own, a line of context is its new number.
    for (key, line) in [("f0.h0.l3", 10), ("f0.h0.l4", 10), ("f0.h0.l5", 11)] {
        let mut w = window("openin-review");
        w.right_click(key);
        w.tap("popup-item-open-preferred");
        assert_eq!(w.launches(), started("/usr/bin/code", &["--goto", &format!("{}:{line}", repo_file("src/review/parse.rs"))]), "{key}");
    }
}

#[test]
fn a_file_the_change_deleted_has_every_row_off_with_the_reason_and_nothing_is_started() {
    for scene in ["openin-review", "openin-next"] {
        let mut w = window(scene);
        w.right_click("src/review/legacy.rs");
        assert!(w.words_in("popup-item-open-preferred").contains(DELETED), "{scene}: {}", w.words_in("popup-item-open-preferred"));
        w.tap("popup-item-open-preferred");
        w.tap("popup-item-open-files");
        assert!(w.launches().is_empty(), "{scene}");
    }
    // The header of the deleted file, from the model: the rows that are off say why.
    let w = window("openin-review");
    let v = w.rt.state.changes.get("sp1").unwrap();
    let header = v.rows.iter().position(|r| *r == crate::change::rows::Row::File(3)).unwrap();
    assert_eq!(v.open_in_place(&super::open_in::Spot::Row(header)).and_then(|p| p.off), Some(DELETED.to_owned()));
}

#[test]
fn a_tree_row_opens_its_file_or_its_folder_in_both_views() {
    for scene in ["openin-review", "openin-next"] {
        let mut w = window(scene);
        w.right_click("src/review/parse.rs");
        w.tap("popup-item-open-preferred");
        assert_eq!(w.launches(), started("/usr/bin/code", &["--", &repo_file("src/review/parse.rs")]), "{scene}: a file");
        let mut folder = window(scene);
        folder.right_click("src/review");
        folder.tap("popup-item-open-preferred");
        assert_eq!(folder.launches(), started("/usr/bin/code", &["--", &repo_file("src/review")]), "{scene}: a folder");
    }
}

#[test]
fn a_file_that_is_not_in_the_working_tree_says_so_rather_than_opening_nothing() {
    let mut w = window("openin-review");
    std::fs::remove_file(repo_file("src/review/fold.rs")).unwrap();
    w.right_click("f1");
    assert!(w.words_in("popup-item-open-preferred").contains("Not in the working tree"), "{}", w.words_in("popup-item-open-preferred"));
    w.tap("popup-item-open-preferred");
    assert!(w.launches().is_empty());
}

#[test]
fn the_next_view_opens_the_line_under_the_pointer_a_header_its_first_change_and_a_line_of_context_its_new_number() {
    for (key, line) in [("df0", 10), ("df0.n10", 10), ("df0.o10", 10), ("df0.c11", 11), ("df0.n43", 43), ("df0.o41", 41)] {
        let mut w = window("openin-next");
        w.right_click(key);
        w.tap("popup-item-open-preferred");
        assert_eq!(w.launches(), started("/usr/bin/code", &["--goto", &format!("{}:{line}", repo_file("src/review/parse.rs"))]), "{key}");
    }
}

#[test]
fn a_line_of_the_whole_file_buffer_is_its_own_line_in_both_views() {
    let mut classic = window("openin-buffer");
    classic.right_click("code12");
    classic.tap("popup-item-open-preferred");
    assert_eq!(classic.launches(), started("/usr/bin/code", &["--goto", &(repo_file("src/review/parse.rs") + ":12")]));
    let mut next = window("openin-next-buffer");
    next.right_click("cl12");
    next.tap("popup-item-open-preferred");
    assert_eq!(next.launches(), started("/usr/bin/code", &["--goto", &(repo_file("src/review/parse.rs") + ":12")]));
}

#[test]
fn the_uncommitted_view_opens_the_line_on_disk_and_a_commit_view_opens_the_working_tree_copy_without_one_and_says_so() {
    let mut w = window("openin-worktree");
    w.right_click("f0");
    w.tap("popup-item-open-preferred");
    let launches = w.launches();
    assert_eq!(launches.len(), 1);
    assert_eq!(launches[0].1[0], "--goto", "the working tree is the view: its lines are the file's: {launches:?}");

    let mut c = window("openin-commit");
    c.state().run("change.commit", json!({ "to": "next" }), &mut Tx::default());
    c.frames(12);
    assert!(matches!(c.state().changes.get("sp1").map(|v| &v.source), Some(crate::change::commits::Source::Commit(_))), "a commit is shown");
    c.right_click("f0");
    assert!(c.rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.ends_with("working tree copy"))), "the title says it is the working tree's copy");
    c.tap("popup-item-open-preferred");
    let launches = c.launches();
    assert_eq!(launches.len(), 1);
    assert_eq!(launches[0].1[0], "--", "no line: the revision on screen is not the file on disk: {launches:?}");
}

// ---- failures and the command -------------------------------------------------------------------------------------------------------------------

#[test]
fn an_editor_that_cannot_be_started_is_a_toast_with_the_reason_and_copy_details() {
    let mut w = window_with("openin-sidebar", &["zed"], Some("No such file or directory"));
    w.right_click("space-sp3");
    w.tap("popup-item-open-preferred");
    w.state().pump_toasts(&mut Tx::default());
    let toasts = w.state().shown_toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(toasts[0].title, "Couldn't open in Zed");
    assert_eq!(toasts[0].body, "/usr/bin/zed: No such file or directory");
    assert!(toasts[0].error, "a failure: it has Copy details");
}

#[test]
fn the_real_launcher_says_why_a_program_that_is_gone_cannot_start_in_the_scene() {
    let mut w = window("openin-failed");
    let toasts = w.state().shown_toasts();
    assert_eq!(toasts.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Couldn't open in Zed"]);
    assert_eq!(toasts[0].body, "/var/tmp/rundr-open-in-gone/zed: No such file or directory");
}

#[test]
fn the_command_opens_what_the_window_is_on_and_says_why_when_it_cannot() {
    let mut w = window("openin-sidebar");
    let folder = {
        let id = w.state().model.active.clone().unwrap();
        scene_dir(&id)
    };
    let run = |w: &mut Window, args: Value| w.state().run_as("app.open_in", args, true, &mut Tx::default());
    assert_eq!(run(&mut w, Value::Null)["ok"], true);
    assert_eq!(w.launches(), started("/usr/bin/code", &["--", &folder]));
    assert_eq!(run(&mut w, json!({ "with": "zed" }))["ok"], true);
    assert_eq!(w.launches()[1], ("/usr/bin/zed".to_owned(), strings(&["--", &folder])));
    assert_eq!(run(&mut w, json!({ "with": "sublime-text" }))["error"], "sublime-text is not installed");
    // The space on another machine.
    w.state().model.active = Some("vps/sp20".to_owned());
    assert_eq!(run(&mut w, Value::Null)["error"], ONLY_HERE);
    assert_eq!(w.launches().len(), 2, "nothing more was started");
    let mut none = window_with("openin-sidebar", &[], None);
    assert!(run(&mut none, Value::Null)["error"].as_str().unwrap().starts_with("No editor was found"));
    assert!(run(&mut none, json!({ "with": "files" }))["ok"] == true, "the file manager needs no editor");
}

#[test]
fn the_command_in_the_changes_view_opens_the_cursors_file_and_line() {
    let mut w = window("openin-review");
    let row = {
        let v = w.state().changes.get("sp1").unwrap();
        v.rows.iter().position(|r| *r == crate::change::rows::Row::Line { f: 0, h: 0, i: 5 }).unwrap()
    };
    w.state().changes.get_mut("sp1").unwrap().cursor = row;
    w.state().run_as("app.open_in", Value::Null, true, &mut Tx::default());
    assert_eq!(w.launches(), started("/usr/bin/code", &["--goto", &(repo_file("src/review/parse.rs") + ":11")]));
}

#[test]
fn the_command_is_in_the_palette_with_its_own_words_and_in_the_shortcut_editor_unbound_and_bindable() {
    let entries = crate::commands::palette_entries();
    for (title, action) in [("Open in editor", "app.open_in"), ("Show in file manager", "app.open_in:files")] {
        assert!(entries.iter().any(|(t, a)| t == title && a == action), "{title}");
    }
    let about = crate::commands::find("app.open_in").unwrap().about;
    assert!(!about.contains("--") && !about.contains('`') && about.len() < 120, "{about}");
    let mut editor = crate::keyedit::Editor::new("").unwrap();
    for id in ["app.open_in", "app.open_in:files"] {
        let row = editor.row(id).unwrap_or_else(|| panic!("{id} has no row in the shortcut editor"));
        assert!(row.keys.is_empty(), "no key is bound by default: {row:?}");
    }
    let stroke = {
        let ev = if cfg!(target_os = "macos") {
            rune::KeyEvent { key: rune::Key::Text("y".into()), mods: rune::Mods { ctrl: true, shift: true, ..Default::default() } }
        } else {
            rune::KeyEvent { key: rune::Key::Command('y'), mods: rune::Mods { cmd: true, ctrl: true, shift: true, ..Default::default() } }
        };
        crate::keyedit::stroke_of(&ev, &Tx::default()).unwrap()
    };
    editor.set("app.open_in", None, &[stroke], false).unwrap();
    let (map, problems) = crate::keys::Keymap::with_overrides(&editor.text());
    assert!(problems.is_empty(), "{problems:?}");
    assert!(map.bindings.iter().any(|b| b.text == "app.open_in"));
}

// ---- Settings -----------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_row_lists_auto_every_editor_found_and_your_own_and_choosing_one_writes_the_setting_and_changes_the_menu() {
    let mut w = window("openin-settings");
    w.state().settings.open_in = "auto".to_owned();
    w.state().settings.open_in_custom = String::new();
    // Opening the chooser draws the page again with what was set.
    // The Terminal section has one more row (Line height) than it had: its open-in card is under 800 pt, so the window is taller.
    w.tap("open-in-box-trigger");
    assert!(w.words_in("open-in-runs-text").contains("A file at a line opens in VS Code as: /usr/bin/code --goto /path/to/file:42"), "{}", w.words_in("open-in-runs-text"));
    let options: Vec<String> = w.rt.elements().iter().filter(|e| e.role == "option").filter_map(|e| e.label.clone()).collect();
    assert_eq!(options, ["Auto", "VS Code", "Cursor", "Zed", "Custom command"]);
    w.tap("open-in-box-option-zed");
    assert_eq!(w.state().settings.open_in, "zed");
    assert!(w.words_in("open-in-runs-text").contains("opens in Zed as: /usr/bin/zed /path/to/file:42"), "{}", w.words_in("open-in-runs-text"));
    // The setting is what the menus use now.
    let settings = w.state().settings.clone();
    assert_eq!(crate::open_in::preferred(&settings.open_in, &settings.open_in_custom, &crate::open_in::installed(&*w.state())), crate::open_in::Choice::App("zed"));
}

#[test]
fn a_custom_command_that_is_wrong_says_what_is_wrong_on_its_row_and_one_that_is_fine_shows_what_it_runs() {
    let bad = window("openin-settings-bad");
    let said = bad.words_in("open-in-custom-said-text");
    assert!(said.starts_with("Put {path} where the file or folder goes"), "{said}");
    assert!(said.contains("Until it is fixed Open in uses the first editor found"), "{said}");
    let good = window("openin-settings");
    assert!(good.words_in("open-in-runs-text").contains("with your command as: zed --new /path/to/file:42"), "{}", good.words_in("open-in-runs-text"));
    assert!(!good.has("open-in-custom-said-text"), "nothing is wrong, and the chosen command's is said above");
}
