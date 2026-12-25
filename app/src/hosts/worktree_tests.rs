//! The New worktree dialog in process: the ways into it (the command, the palette, the shortcut editor, the space menu) and who they refuse, what the form shows and
//! says as it is filled, the buttons and keys, what a run does to the dialog (the ring, a close that waits, git's words, success), and that nothing runs without
//! the person pressing Create. Git is `worktree::Git`: here the feature's fixture for what it says and a recorder for what it is asked to make; the real git is
//! `crates/rundr-shell/src/worktree_tests.rs`'s.

use rundr_feature_worktree::scenes as scene;
use crate::state::{Host, Overlay, Rundr};
use rundr_testkit::tmp::Tmp;
use rundr_feature_worktree::dialog::{Phase, State};
use rundr_feature_worktree::fixture::{self, HOME, ROOT};
use rundr_feature_worktree::model::{self as worktree, Failed, Kind, Plan, Refusal};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime, Tx};
use serde_json::{Value, json};
use std::sync::Mutex;

/// The verbs only these tests call the dialog by.
impl Rundr {
}

thread_local! {
    static HOMES: Tmp = Tmp::new("worktree-dialog");
}

fn state() -> Rundr {
    rundr_settings::set_test_home(HOMES.with(|t| t.to_path_buf()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    Rundr::new(Host { handle: app.handle() })
}

/// The scene's window (`sp1` in `folder`, a worktree nested under it, a folder with no repository, a space on another machine) with the fixture for git.
fn world(folder: &str) -> Rundr {
    let mut s = state();
    scene::world(&mut s, folder);
    s.over.worktree.git = fixture::git();
    s
}

/// What git was asked to make, by the branch (each test has its own).
static ADDS: Mutex<Vec<Plan>> = Mutex::new(Vec::new());

fn recording(plan: &Plan) -> Result<(), Failed> {
    ADDS.lock().unwrap().push(plan.clone());
    Ok(())
}

fn made(branch: &str) -> Vec<Plan> {
    ADDS.lock().unwrap().iter().filter(|p| p.branch() == branch).cloned().collect()
}

/// `worktree.new` run for `space`, and git's answer taken (it comes off the UI thread in a window; there is none to post it here).
fn open(s: &mut Rundr, space: &str) {
    let answer = s.run_as("worktree.new", json!({ "space": space }), true, &mut Tx::default());
    assert_eq!(answer["ok"], true, "{answer}");
    read(s);
}

fn read(s: &mut Rundr) {
    let (folder, token) = (s.over.worktree.folder.clone(), s.over.worktree.token);
    let answer = (s.over.worktree.git.inspect)(&folder, ROOT, HOME);
    rundr_feature_worktree::dialog::read(s, token, answer);
}

fn type_name(s: &mut Rundr, name: &str) {
    s.over.worktree.name = State::name_field(name);
}

fn runtime(s: Rundr) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 6);
}

// ---- the ways in ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_command_opens_one_dialog_for_a_space_on_this_computer_and_reads_the_repository_before_it_has_a_form() {
    let mut s = world("/work/rundr");
    let token = s.over.worktree.token;
    // No space named: the selected one. It has no form until git has answered.
    assert_eq!(s.run_as("worktree.new", Value::Null, true, &mut Tx::default())["ok"], true);
    assert!(matches!(s.over.overlays.last(), Some(Overlay::NewWorktree)));
    assert!(matches!(s.over.worktree.phase, Phase::Reading));
    assert_eq!(s.over.worktree.token, token + 1);
    let old = s.over.worktree.token;
    read(&mut s);
    assert!(matches!(&s.over.worktree.phase, Phase::Ready(f) if f.name == "rundr" && f.branch.as_deref() == Some("design-system-kit")));
    // A second opening is the same dialog again, from the start; an answer to the first one is not taken for the second.
    assert_eq!(s.run_as("worktree.new", json!({ "space": "sp1" }), true, &mut Tx::default())["ok"], true);
    assert_eq!(s.over.overlays.iter().filter(|o| matches!(o, Overlay::NewWorktree)).count(), 1);
    assert!(matches!(s.over.worktree.phase, Phase::Reading));
    rundr_feature_worktree::dialog::read(&mut s, old, Err(Refusal::Bare));
    assert!(matches!(s.over.worktree.phase, Phase::Reading), "an answer for an older opening is dropped");
    // An answer after the dialog was closed is dropped too.
    s.worktree_close();
    let token = s.over.worktree.token;
    rundr_feature_worktree::dialog::read(&mut s, token, Err(Refusal::Bare));
    assert!(matches!(s.over.worktree.phase, Phase::Reading));
}

#[test]
fn a_space_on_another_machine_is_refused_with_its_reason_and_a_folder_outside_git_says_so_in_a_toast() {
    let mut s = world("/work/rundr");
    let remote = s.run_as("worktree.new", json!({ "space": "vps/sp4" }), true, &mut Tx::default());
    assert_eq!(remote["error"], "Only for spaces on this computer");
    assert!(s.over.overlays.is_empty(), "nothing opened, nothing ran");
    let none = s.run_as("worktree.new", json!({ "space": "nope" }), true, &mut Tx::default());
    assert!(none["error"].as_str().unwrap().contains("no space"));
    assert!(s.over.overlays.is_empty());
    // A folder that is no repository: git answers, the dialog goes and a toast says why, with the folder named. There is no form and nothing in it to do.
    open(&mut s, "sp3");
    assert!(s.over.overlays.is_empty(), "the refusal is not a dialog");
    let toasts = s.toasts.take_queue();
    assert_eq!(toasts.len(), 1);
    assert!(toasts[0].body.contains("/work/scratch is not in a git repository"), "{:?}", toasts[0].body);
}

// ---- the form ------------------------------------------------------------------------------------------------------------------------

// ---- running it ----------------------------------------------------------------------------------------------------------------------

/// The dialog with a valid form and git replaced by the recorder, for the branch `name`.
fn ready(name: &str) -> Runtime<Rundr> {
    let mut s = world("/work/rundr");
    s.over.worktree.git.add = recording;
    open(&mut s, "sp1");
    type_name(&mut s, name);
    runtime(s)
}

fn wait_for_add(branch: &str) -> Plan {
    for _ in 0..200 {
        if let Some(plan) = made(branch).pop() {
            return plan;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("git was never asked for {branch}");
}

#[test]
fn nothing_is_made_until_create_is_pressed_and_enter_creates_only_a_valid_form() {
    let mut rt = ready("run/enter");
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(made("run/enter").is_empty(), "opening, reading and typing make nothing");
    // Enter in the name field with a name git refuses does nothing.
    rt.update(|s, _| type_name(s, "run/en ter"));
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    assert!(!rt.state.over.worktree.creating());
    // The name made valid: Enter creates.
    rt.update(|s, _| type_name(s, "run/enter"));
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    assert!(rt.state.over.worktree.creating());
    let plan = wait_for_add("run/enter");
    assert_eq!(plan, Plan { top: "/work/rundr".into(), path: "/home/dev/.herdr/worktrees/rundr/run-enter".into(), kind: Kind::New { branch: "run/enter".into(), base: "HEAD".into() } });
    // A second Enter while it runs asks for nothing more.
    press(&mut rt, Key::Enter);
    assert_eq!(made("run/enter").len(), 1);
}

#[test]
fn the_row_of_the_new_space_is_nested_before_git_has_been_asked_where_it_belongs() {
    // What `worktree_made` seeds for the sidebar: the repository, its folder, the branch, linked.
    let mut s = world("/work/rundr");
    open(&mut s, "sp1");
    let facts = s.over.worktree.facts().unwrap().clone();
    let plan = Plan { top: facts.top.clone(), path: format!("{ROOT}/rundr/feature-login"), kind: Kind::New { branch: "feature/login".into(), base: "HEAD".into() } };
    let info = worktree::folder_info(&facts, &plan);
    assert_eq!((info.top.as_str(), info.branch.as_deref(), info.repo.as_str(), info.name.as_str(), info.linked), ("/home/dev/.herdr/worktrees/rundr/feature-login", Some("feature/login"), "/work/rundr/.git", "rundr", true));
    assert_ne!(info.git_dir, info.repo, "a linked checkout's own git directory is not the repository's");
    let main = s.model.folder_info.get("t1").unwrap().clone();
    assert_eq!((info.repo.as_str(), info.name.as_str()), (main.repo.as_str(), main.name.as_str()), "the same repository as its main checkout's space");
}
