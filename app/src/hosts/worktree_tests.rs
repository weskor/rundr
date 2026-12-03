//! The New worktree dialog in process: the ways into it (the command, the palette, the shortcut editor, the space menu) and who they refuse, what the form shows and
//! says as it is filled, the buttons and keys, what a run does to the dialog (the ring, a close that waits, git's words, success), and that nothing runs without
//! the person pressing Create. Git is `worktree::Git`: here the feature's fixture for what it says and a recorder for what it is asked to make; the real git is
//! `crates/features/worktree/src/model_tests.rs`'s.

use crate::hosts::worktree_scene as scene;
use crate::state::{Host, Overlay, Rundr};
use crate::tmp::Tmp;
use rundr_feature_worktree::WorktreeHost;
use rundr_feature_worktree::dialog::{self, Phase, Run, State};
use rundr_feature_worktree::fixture::{self, HOME, ROOT};
use rundr_feature_worktree::model::{self as worktree, Failed, Kind, Mode, Plan, Refusal};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime, TextEdit, Tx};
use serde_json::{Value, json};
use std::sync::Mutex;

/// The verbs only these tests call the dialog by.
impl Rundr {
    fn worktree_open(&self) -> bool { self.worktree_is_open() }
    fn worktree_edited(&mut self) { dialog::edited(self) }
    fn worktree_picker_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool { dialog::picker_key(self, ev, tx) }
    fn worktree_made(&mut self, token: u64, plan: Plan, result: Result<(), Failed>, tx: &mut Tx) { dialog::made(self, token, plan, result, tx) }
}

thread_local! {
    static HOMES: Tmp = Tmp::new("worktree-dialog");
}

fn state() -> Rundr {
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(HOMES.with(|t| t.to_path_buf())));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    Rundr::new(Host { handle: app.handle() })
}

/// The scene's window (`sp1` in `folder`, a worktree nested under it, a folder with no repository, a space on another machine) with the fixture for git.
fn world(folder: &str) -> Rundr {
    let mut s = state();
    scene::world(&mut s, folder);
    s.worktree.git = fixture::git();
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
    let (folder, token) = (s.worktree.folder.clone(), s.worktree.token);
    let answer = (s.worktree.git.inspect)(&folder, ROOT, HOME);
    s.worktree_read(token, answer);
}

fn type_name(s: &mut Rundr, name: &str) {
    s.worktree.name = State::name_field(name);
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

fn find(rt: &Runtime<Rundr>, key: &str) -> Option<rune::ElementInfo> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    find(rt, key).is_some()
}

fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    find(rt, key).unwrap_or_else(|| panic!("no element {key:?}")).text.unwrap_or_default()
}

fn click(rt: &mut Runtime<Rundr>, key: &str) {
    let at = find(rt, key).unwrap_or_else(|| panic!("no element {key:?}")).rect;
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 6);
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 6);
}

/// Whether the text of the element is drawn red (the danger token as the theme mixes it).
fn danger(rt: &Runtime<Rundr>, key: &str) -> bool {
    find(rt, key).unwrap().text_color.is_some_and(|c| c.r > 2.0 * c.g && c.r > 2.0 * c.b)
}

/// Whether the element is drawn off (a disabled button is faded).
fn off(rt: &Runtime<Rundr>, key: &str) -> bool {
    find(rt, key).unwrap().opacity < 0.9
}

// ---- the ways in ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_command_opens_one_dialog_for_a_space_on_this_computer_and_reads_the_repository_before_it_has_a_form() {
    let mut s = world("/work/rundr");
    let token = s.worktree.token;
    // No space named: the selected one. It has no form until git has answered.
    assert_eq!(s.run_as("worktree.new", Value::Null, true, &mut Tx::default())["ok"], true);
    assert!(matches!(s.overlays.last(), Some(Overlay::NewWorktree)));
    assert!(matches!(s.worktree.phase, Phase::Reading));
    assert_eq!(s.worktree.token, token + 1);
    let old = s.worktree.token;
    read(&mut s);
    assert!(matches!(&s.worktree.phase, Phase::Ready(f) if f.name == "rundr" && f.branch.as_deref() == Some("design-system-kit")));
    // A second opening is the same dialog again, from the start; an answer to the first one is not taken for the second.
    assert_eq!(s.run_as("worktree.new", json!({ "space": "sp1" }), true, &mut Tx::default())["ok"], true);
    assert_eq!(s.overlays.iter().filter(|o| matches!(o, Overlay::NewWorktree)).count(), 1);
    assert!(matches!(s.worktree.phase, Phase::Reading));
    s.worktree_read(old, Err(Refusal::Bare));
    assert!(matches!(s.worktree.phase, Phase::Reading), "an answer for an older opening is dropped");
    // An answer after the dialog was closed is dropped too.
    s.worktree_close();
    let token = s.worktree.token;
    s.worktree_read(token, Err(Refusal::Bare));
    assert!(matches!(s.worktree.phase, Phase::Reading));
}

#[test]
fn a_space_on_another_machine_is_refused_with_its_reason_and_a_folder_outside_git_says_so() {
    let mut s = world("/work/rundr");
    let remote = s.run_as("worktree.new", json!({ "space": "vps/sp4" }), true, &mut Tx::default());
    assert_eq!(remote["error"], "Only for spaces on this computer");
    assert!(s.overlays.is_empty(), "nothing opened, nothing ran");
    let none = s.run_as("worktree.new", json!({ "space": "nope" }), true, &mut Tx::default());
    assert!(none["error"].as_str().unwrap().contains("no space"));
    assert!(s.overlays.is_empty());
    // A folder that is no repository opens the dialog, which says so and has no form.
    open(&mut s, "sp3");
    assert!(matches!(&s.worktree.phase, Phase::Refused(Refusal::NotARepository)));
    let rt = runtime(s);
    assert!(text_of(&rt, "worktree-refusal").contains("is not in a git repository"));
    assert!(!has(&rt, "worktree-name") && !has(&rt, "worktree-create") && has(&rt, "worktree-cancel"));
}

#[test]
fn a_bare_repository_and_one_without_commits_are_refused_in_words() {
    for (folder, words) in [("/work/bare.git", "is a bare repository"), ("/work/fresh", "no commits yet")] {
        let mut s = world(folder);
        open(&mut s, "sp1");
        let rt = runtime(s);
        assert!(text_of(&rt, "worktree-refusal").contains(words), "{folder}");
        assert!(!has(&rt, "worktree-create"));
    }
}

#[test]
fn the_palette_lists_it_and_the_shortcut_editor_can_bind_it_though_no_key_is_bound() {
    assert!(crate::commands::palette_entries().contains(&("New worktree\u{2026}".to_owned(), "worktree.new".to_owned())));
    let defaults = crate::keys::Keymap::defaults();
    assert!(defaults.listing().iter().all(|(_, _, action)| action != "worktree.new"), "no key is taken for it");
    let rows = crate::keyedit::rows_of(&defaults, &defaults);
    let row = rows.iter().find(|r| r.id == "worktree.new").expect("a row in the shortcut editor");
    assert_eq!(row.title, "New worktree\u{2026}");
    assert!(row.keys.is_empty() && !row.changed);
    // Bound by the person it runs the command, like any other.
    let (keymap, problems) = crate::keys::Keymap::with_overrides(r#"{"global": {"ctrl+alt+w": "worktree.new"}}"#);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(keymap.label_for("worktree.new").is_some(), "a key the person gives it runs it");
    let about = crate::commands::find("worktree.new").unwrap().about;
    assert!(about.len() < 200 && !about.contains('`'), "a short, plain description: {about}");
}

fn right_click(rt: &mut Runtime<Rundr>, key: &str) {
    let at = find(rt, key).unwrap().rect;
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frames(rt, 30);
}

#[test]
fn the_space_menu_offers_it_for_a_repository_here_shows_it_off_with_its_reason_for_another_machine_and_has_none_outside_git() {
    let mut s = world("/work/rundr");
    s.overlays.clear();
    let mut rt = runtime(s);
    right_click(&mut rt, "space-sp1");
    let row = find(&rt, "popup-item-worktree").expect("a space of a repository on this computer has the row");
    assert!(row.opacity > 0.0, "and it is on");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("New worktree\u{2026}") && !e.exiting));
    // Picking it runs the command for that space.
    click(&mut rt, "popup-item-worktree");
    assert!(matches!(rt.state.overlays.last(), Some(Overlay::NewWorktree)));
    rt.state.worktree_close();
}

#[test]
fn the_space_menu_shows_the_row_off_with_its_reason_for_a_space_on_another_machine() {
    let mut s = world("/work/rundr");
    s.overlays.clear();
    let mut rt = runtime(s);
    right_click(&mut rt, "space-vps/sp4");
    assert!(has(&rt, "popup-item-worktree"), "the row is shown");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Only for spaces on this computer") && !e.exiting), "with the reason");
    click(&mut rt, "popup-item-worktree");
    assert!(rt.state.overlays.is_empty(), "pressing it does nothing");
}

#[test]
fn a_space_outside_git_has_no_row_in_its_menu() {
    let mut s = world("/work/rundr");
    s.overlays.clear();
    let mut rt = runtime(s);
    right_click(&mut rt, "space-sp3");
    assert!(has(&rt, "popup-item-tab") && !has(&rt, "popup-item-worktree"));
}

// ---- the form ------------------------------------------------------------------------------------------------------------------------

fn form(folder: &str) -> Runtime<Rundr> {
    let mut s = world(folder);
    open(&mut s, "sp1");
    runtime(s)
}

#[test]
fn the_form_is_what_the_brief_names_and_waits_for_a_branch() {
    let rt = form("/work/rundr");
    assert_eq!(find(&rt, "worktree-dialog").unwrap().label.as_deref(), Some("New worktree"));
    let segments: Vec<String> = ["segment0", "segment1"].iter().filter_map(|k| find(&rt, k)).filter_map(|e| e.label).collect();
    assert_eq!(segments, ["New branch", "Existing branch"]);
    for key in ["worktree-name", "worktree-base", "worktree-folder", "worktree-open-space", "worktree-cancel", "worktree-create"] {
        assert!(has(&rt, key), "{key}");
    }
    assert_eq!(text_of(&rt, "worktree-base-text"), "Current branch (design-system-kit)", "the branch the checkout is on is the base");
    // Nothing typed: no complaint, the folder waits, the button is off and says what for.
    assert_eq!(text_of(&rt, "worktree-name-hint"), "Made with the worktree, from the branch below");
    assert!(!danger(&rt, "worktree-name-hint"), "no danger before anything was typed");
    assert_eq!(text_of(&rt, "worktree-folder"), "Where it goes shows once a branch is named");
    assert!(off(&rt, "worktree-create"));
    assert_eq!(text_of(&rt, "worktree-reason"), "Enter a branch name");
    assert!(rt.state.worktree.open_space, "open as a new space is on");
    // The name field has the keyboard, so typing goes to it.
    assert!(find(&rt, "worktree-name").unwrap().focused || rt.elements().iter().any(|e| e.focused && e.path.contains("worktree-name")));
}

#[test]
fn the_rule_a_name_breaks_is_said_in_danger_only_after_it_was_typed_and_a_good_name_turns_the_button_on() {
    let mut rt = form("/work/rundr");
    for (name, words) in [
        ("my feature", "A branch name can\u{2019}t contain spaces"),
        ("a..b", "A branch name can\u{2019}t contain \u{201c}..\u{201d}"),
        ("-x", "A branch name can\u{2019}t start with \u{201c}-\u{201d}"),
        ("x.lock", "A part of a branch name can\u{2019}t end with \u{201c}.lock\u{201d}"),
        ("main", "A branch called \u{201c}main\u{201d} already exists: use Existing branch to check it out"),
    ] {
        rt.update(|s, _| type_name(s, name));
        frames(&mut rt, 3);
        assert_eq!(text_of(&rt, "worktree-name-hint"), words, "{name}");
        assert!(danger(&rt, "worktree-name-hint"), "{name}");
        assert!(off(&rt, "worktree-create"), "{name}: the button stays off");
        assert!(!has(&rt, "worktree-reason"), "{name}: said once, under the field");
    }
    rt.update(|s, _| type_name(s, "feature/login"));
    frames(&mut rt, 3);
    assert_eq!(text_of(&rt, "worktree-folder"), "/home/dev/.herdr/worktrees/rundr/feature-login", "the folder the convention gives");
    frames(&mut rt, 30);
    assert!(!off(&rt, "worktree-create") && !has(&rt, "worktree-reason"));
    assert!(!danger(&rt, "worktree-name-hint"));
    // A folder that is taken, and one inside the repository: said under the folder, the button off.
    rt.update(|s, _| type_name(s, "feature/palette"));
    frames(&mut rt, 3);
    assert_eq!(text_of(&rt, "worktree-place-hint"), "This folder already exists and is not empty");
    assert!(off(&rt, "worktree-create"));
    let inside = {
        let mut s = world("/work/rundr-inside");
        open(&mut s, "sp1");
        type_name(&mut s, "feature/login");
        runtime(s)
    };
    assert!(text_of(&inside, "worktree-place-hint").starts_with("This folder is inside the checkout at /work/rundr"));
    assert!(off(&inside, "worktree-create"));
}

#[test]
fn a_dirty_checkout_gets_the_quiet_note_and_the_button_stays_on() {
    let mut s = world("/work/rundr-dirty");
    open(&mut s, "sp1");
    type_name(&mut s, "feature/login");
    let rt = runtime(s);
    assert_eq!(text_of(&rt, "worktree-note"), "Uncommitted changes in this checkout stay here; the new worktree starts from design-system-kit");
    assert!(!danger(&rt, "worktree-note"), "a note, not a refusal");
    assert!(!off(&rt, "worktree-create"));
    assert!(!has(&form("/work/rundr"), "worktree-note"));
}

#[test]
fn the_base_list_searches_lights_a_row_with_the_keys_and_chooses_one() {
    let mut rt = form("/work/rundr");
    rt.update(|s, _| type_name(s, "feature/login"));
    click(&mut rt, "worktree-base");
    assert!(rt.state.worktree.picker && has(&rt, "worktree-search") && has(&rt, "worktree-list"));
    assert!(!has(&rt, "worktree-folder"), "the list has the room: what follows it waits");
    let rows = |rt: &Runtime<Rundr>| rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.key?.strip_prefix("worktree-option-").map(str::to_owned)).collect::<Vec<_>>();
    assert_eq!(rows(&rt)[0], "HEAD");
    assert!(rows(&rt).contains(&"origin/main".to_owned()) && rows(&rt).contains(&"main".to_owned()));
    // Typing narrows them.
    rt.update(|s, _| s.worktree.search = TextEdit::new("palette"));
    frames(&mut rt, 3);
    assert_eq!(rows(&rt), ["feature/palette-recents"]);
    rt.update(|s, _| s.worktree.search = TextEdit::new("zzzz"));
    frames(&mut rt, 3);
    assert!(rows(&rt).is_empty() && has(&rt, "worktree-empty"));
    // The arrows move the lit row, Enter takes it.
    rt.update(|s, _| s.worktree.search = TextEdit::new("o"));
    frames(&mut rt, 3);
    let first = rows(&rt);
    rt.update(|s, tx| {
        let ev = KeyEvent { key: Key::Down, mods: Mods::default() };
        assert!(s.worktree_picker_key(&ev, tx));
    });
    assert_eq!(rt.state.worktree.highlight.as_deref(), Some(first[1].as_str()));
    rt.update(|s, tx| {
        let ev = KeyEvent { key: Key::Enter, mods: Mods::default() };
        assert!(s.worktree_picker_key(&ev, tx));
    });
    frames(&mut rt, 3);
    assert_eq!(rt.state.worktree.base, first[1]);
    assert!(!rt.state.worktree.picker);
    assert_eq!(text_of(&rt, "worktree-base-text"), first[1]);
    // A press on a row takes that one; the plan starts from it.
    click(&mut rt, "worktree-base");
    click(&mut rt, "worktree-option-origin/main");
    assert_eq!(rt.state.worktree.base, "origin/main");
    let plan = rt.state.worktree.verdict().unwrap().plan.unwrap();
    assert_eq!(plan.kind, Kind::New { branch: "feature/login".into(), base: "origin/main".into() });
    // Escape in the list closes the list, not the dialog.
    click(&mut rt, "worktree-base");
    press(&mut rt, Key::Escape);
    assert!(!rt.state.worktree.picker && rt.state.worktree_open());
}

#[test]
fn existing_branch_lists_the_branches_and_those_taken_elsewhere_are_off_and_say_where() {
    let mut rt = form("/work/rundr");
    click(&mut rt, "segment1");
    assert_eq!(rt.state.worktree.mode, Mode::Existing);
    assert!(rt.state.worktree.picker, "choosing is the first thing: the list is open");
    assert!(!has(&rt, "worktree-name"), "no name to type");
    // The list holds all of them, the checkouts' own last.
    frames(&mut rt, 4);
    let taken = find(&rt, "worktree-option-explain-mr").expect("a branch another worktree has is listed");
    assert!(taken.opacity < 1.0, "it is faded, and cannot be taken");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Checked out in explain-mr") && !e.exiting));
    // Pressing it takes nothing.
    rt.update(|s, _| s.worktree_choose("explain-mr"));
    assert_eq!(rt.state.worktree.existing, None);
    // A free one is chosen; the folder follows it and the button is on.
    rt.update(|s, _| s.worktree_choose("release/0.9"));
    frames(&mut rt, 4);
    frames(&mut rt, 30);
    assert_eq!(text_of(&rt, "worktree-base-text"), "release/0.9");
    assert_eq!(text_of(&rt, "worktree-folder"), "/home/dev/.herdr/worktrees/rundr/release-0.9");
    assert!(!off(&rt, "worktree-create"));
    // Back to New branch: nothing chosen there is lost.
    click(&mut rt, "segment0");
    assert!(has(&rt, "worktree-name") && rt.state.worktree.existing.as_deref() == Some("release/0.9"));
}

// ---- running it ----------------------------------------------------------------------------------------------------------------------

/// The dialog with a valid form and git replaced by the recorder, for the branch `name`.
fn ready(name: &str) -> Runtime<Rundr> {
    let mut s = world("/work/rundr");
    s.worktree.git.add = recording;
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
    assert!(!rt.state.worktree.creating());
    // The name made valid: Enter creates.
    rt.update(|s, _| type_name(s, "run/enter"));
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    assert!(rt.state.worktree.creating());
    let plan = wait_for_add("run/enter");
    assert_eq!(plan, Plan { top: "/work/rundr".into(), path: "/home/dev/.herdr/worktrees/rundr/run-enter".into(), kind: Kind::New { branch: "run/enter".into(), base: "HEAD".into() } });
    // A second Enter while it runs asks for nothing more.
    press(&mut rt, Key::Enter);
    assert_eq!(made("run/enter").len(), 1);
}

#[test]
fn while_git_runs_the_button_shows_the_ring_and_creating_and_the_dialog_cannot_be_closed() {
    let mut rt = ready("run/busy");
    click(&mut rt, "worktree-create");
    assert!(rt.state.worktree.creating());
    wait_for_add("run/busy");
    frames(&mut rt, 6);
    let button = find(&rt, "worktree-create").unwrap();
    assert_eq!(button.label.as_deref(), Some("Creating\u{2026}"));
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("ring") && e.path.contains("worktree-create")), "the one ring spinner is in the button");
    assert!(button.inert || button.opacity < 1.0, "and it presses no more");
    // Escape, Cancel, the cross and a press outside do nothing: git is not interrupted halfway.
    press(&mut rt, Key::Escape);
    assert!(rt.state.worktree_open());
    click(&mut rt, "worktree-cancel");
    assert!(rt.state.worktree_open());
    click(&mut rt, "close");
    assert!(rt.state.worktree_open());
    rt.pointer_down(5.0, 5.0);
    rt.pointer_up(5.0, 5.0);
    frames(&mut rt, 6);
    assert!(rt.state.worktree_open());
    assert!(rt.state.worktree.creating());
}

#[test]
fn when_git_says_no_the_dialog_stays_with_its_words_and_copy_details_and_editing_clears_them() {
    let mut rt = ready("run/fails");
    click(&mut rt, "worktree-create");
    let plan = wait_for_add("run/fails");
    let token = rt.state.worktree.token;
    let message = "Preparing worktree (new branch 'run/fails')\nfatal: line two\nthree\nfour\nfive\nsix\nseven\neight";
    rt.update(|s, tx| s.worktree_made(token, plan.clone(), Err(Failed { message: message.into(), left: true, branch: Some("run/fails".into()) }), tx));
    frames(&mut rt, 6);
    assert!(rt.state.worktree_open(), "the dialog stays");
    assert!(!rt.state.worktree.creating());
    assert_eq!(text_of(&rt, "worktree-error-title"), "Git could not make the worktree");
    let said = text_of(&rt, "worktree-error-text");
    assert_eq!(said.lines().count(), 6, "the first lines");
    assert!(said.starts_with("Preparing worktree") && !said.contains("seven"));
    assert!(has(&rt, "worktree-error-copy") && has(&rt, "worktree-error-left") && has(&rt, "worktree-error-branch"));
    assert_eq!(text_of(&rt, "worktree-error-left"), "The folder ~/.herdr/worktrees/rundr/run-fails is there. Nothing was removed.");
    assert_eq!(text_of(&rt, "worktree-error-branch"), "Git made the branch run/fails before it stopped. It stays.");
    assert_eq!(find(&rt, "worktree-create").unwrap().label.as_deref(), Some("Create worktree"), "it can be tried again");
    assert!(!off(&rt, "worktree-create"));
    // Editing the name is a new try: the old words go.
    rt.update(|s, _| s.worktree_edited());
    frames(&mut rt, 3);
    assert!(!has(&rt, "worktree-error"));
    // An answer for another opening is not taken for this one.
    rt.update(|s, _| s.worktree.run = Run::Creating);
    rt.update(|s, tx| s.worktree_made(token + 7, plan, Err(Failed::default()), tx));
    assert!(rt.state.worktree.creating());
}

#[test]
fn success_closes_the_dialog_and_a_toast_names_the_folder() {
    let mut rt = ready("run/works");
    rt.update(|s, _| s.worktree.open_space = false);
    click(&mut rt, "worktree-create");
    let plan = wait_for_add("run/works");
    let (token, spaces) = (rt.state.worktree.token, rt.state.model.spaces.len());
    rt.update(|s, tx| s.worktree_made(token, plan, Ok(()), tx));
    assert!(!rt.state.worktree_open());
    rt.state.pump_toasts(&mut Tx::default());
    let toasts = rt.state.shown_toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!((toasts[0].title.as_str(), toasts[0].body.as_str(), toasts[0].error), ("Worktree created", "~/.herdr/worktrees/rundr/run-works", false));
    assert_eq!(rt.state.model.spaces.len(), spaces, "with the switch off no space is made");
}

#[test]
fn the_row_of_the_new_space_is_nested_before_git_has_been_asked_where_it_belongs() {
    // What `worktree_made` seeds for the sidebar: the repository, its folder, the branch, linked.
    let mut s = world("/work/rundr");
    open(&mut s, "sp1");
    let facts = s.worktree.facts().unwrap().clone();
    let plan = Plan { top: facts.top.clone(), path: format!("{ROOT}/rundr/feature-login"), kind: Kind::New { branch: "feature/login".into(), base: "HEAD".into() } };
    let info = worktree::folder_info(&facts, &plan);
    assert_eq!((info.top.as_str(), info.branch.as_deref(), info.repo.as_str(), info.name.as_str(), info.linked), ("/home/dev/.herdr/worktrees/rundr/feature-login", Some("feature/login"), "/work/rundr/.git", "rundr", true));
    assert_ne!(info.git_dir, info.repo, "a linked checkout's own git directory is not the repository's");
    let main = s.model.folder_info.get("t1").unwrap().clone();
    assert_eq!((info.repo.as_str(), info.name.as_str()), (main.repo.as_str(), main.name.as_str()), "the same repository as its main checkout's space");
}
