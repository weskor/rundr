//! Open in, in the window: a scene drawn by rune's runtime, right-clicked and pressed, with the launcher and the editors that are installed put in place by the seam
//! (`Seam`): what was started is read back as the exact program and arguments. Nothing is started, and no editor is needed.

use crate::open_in::menu::ONLY_HERE;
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

    /// Every text drawn inside the element with `key` (a menu row's title and its hint).
    fn words_in(&self, key: &str) -> String {
        let marker = format!("/{key}/");
        self.rt.elements().iter().filter(|e| e.path.contains(&marker) || e.key.as_deref() == Some(key)).filter_map(|e| e.text.clone()).collect::<Vec<_>>().join(" ")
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
fn a_command_of_the_persons_own_is_in_the_list_and_runs_with_the_path_as_one_argument() {
    let mut w = window("openin-sidebar");
    w.state().settings.open_in = "custom".to_owned();
    w.state().settings.open_in_custom = "my-editor --at {path} --line {line}".to_owned();
    w.right_click("space-sp3");
    assert_eq!(w.words_in("popup-item-open-preferred"), "Open in Custom command");
    w.tap("popup-item-open-preferred");
    assert_eq!(w.launches(), started("my-editor", &["--at", &scene_dir("sp3"), "--line", "1"]));
}

// ---- the Changes view ---------------------------------------------------------------------------------------------------------------------------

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

// ---- Settings -----------------------------------------------------------------------------------------------------------------------------------

