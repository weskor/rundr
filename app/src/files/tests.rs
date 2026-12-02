//! The Files pane in its window: scenes over a real folder, drawn by rune's runtime and pressed; the pane's state read back where it is the answer, the element
//! tree where it is what a person sees. What is only in the pixels (the ink of a letter, the checkerboard) is `app/tests/files.rs`.

use super::tabs::{Body, Notice};
use super::{Focus, REMOTE};
use crate::change::keys::Act;
use crate::state::{Host, Overlay, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime, Tx};
use serde_json::{Value, json};
use std::time::Instant;

thread_local! {
    /// The folder this test's window keeps its files in (and the scenes' folders and repository), for the life of the test's thread.
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("files-ui");
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn state(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s
}

fn window_of(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn window(scene: &str) -> Runtime<Rundr> {
    window_of(state(scene), (1280.0, 800.0))
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    rt.invalidate();
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn find(rt: &Runtime<Rundr>, key: &str) -> rune::ElementInfo {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}"))
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn run(s: &mut Rundr, name: &str, args: Value) -> Value {
    s.run_as(name, args, false, &mut Tx::default())
}

fn key(name: &str) -> KeyEvent {
    let key = match name {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "space" => Key::Text(" ".to_owned()),
        n => Key::Text(n.to_owned()),
    };
    // A capital letter and `?` are typed with Shift, as the window hands them.
    let shift = name.chars().count() == 1 && name.chars().all(|c| c.is_uppercase() || c == '?');
    KeyEvent { key, mods: Mods { shift, ..Mods::default() } }
}

fn pane(s: &mut Rundr) -> &mut super::FilesPane {
    s.files.panes.get_mut("sp1").expect("the pane is open")
}

fn paths(s: &mut Rundr) -> Vec<String> {
    pane(s).tabs.list.iter().map(|t| t.path.clone()).collect()
}

fn open(s: &mut Rundr, path: &str, pin: bool) {
    s.files_open_path("sp1", path, None, pin, false, &mut Tx::default()).unwrap();
}

// ---- it reads and never writes ---------------------------------------------------------------------------------------------------------------

/// What no source of the pane may contain: a call that opens a file for writing, makes, renames, removes or links one, changes its permissions, or runs git with a
/// command that could change a repository.
const WRITES: &[&str] = &[
    "File::create",
    "File::create_new",
    ".write(true)",
    ".append(true)",
    ".create(true)",
    ".create_new(true)",
    ".truncate(true)",
    "fs::write",
    "fs::copy",
    "fs::rename",
    "fs::remove_file",
    "fs::remove_dir",
    "fs::create_dir",
    "fs::hard_link",
    "fs::set_permissions",
    "fs::set_times",
    "fs::symlink",
    "write_all",
    "O_WRONLY",
    "O_RDWR",
    "O_CREAT",
    "O_TRUNC",
    "O_APPEND",
    "libc::unlink",
    "libc::rename",
    "libc::mkdir",
    "libc::write",
    "libc::chmod",
    "io::Write",
    "tempfile",
];

/// The only git commands the pane asks: the folder's ignored names, its status (through `rundr_explain::worktree`, which only reads) and the files git lists.
const GIT_READS: &[&str] = &["check-ignore", "ls-files"];

#[test]
fn the_pane_reaches_no_write_api() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/files");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "tests.rs") {
            continue;
        }
        seen += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        // The code, not what a file's own unit tests make their folders with, and not its comments.
        let code = text.split("\n#[cfg(test)]").next().unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            for bad in WRITES {
                assert!(!line.contains(bad), "{}:{}: `{bad}` in `{line}`: the Files pane never writes", path.display(), n + 1);
            }
            // A git command is one of the reads, or comes from `worktree::status`.
            if line.contains("run_git(") || line.contains("Command::new(\"git\")") {
                assert!(GIT_READS.iter().any(|ok| code.contains(&format!("\"{ok}\""))), "{}:{}: git run without a read-only command: {line}", path.display(), n + 1);
            }
            assert!(!line.contains("Command::new(") || line.contains("\"git\""), "{}:{}: a program is started: {line}", path.display(), n + 1);
        }
    }
    assert!(seen >= 14, "the pane's sources were read: {seen}");
    // The commands the window offers for the pane are all reads or window state: none names a write.
    for c in crate::commands::COMMANDS.iter().filter(|c| c.name.starts_with("files.")) {
        for word in ["save", "write", "delete", "remove", "rename", "create", "edit"] {
            assert!(!c.name.contains(word), "{} names a write", c.name);
        }
    }
}

#[test]
fn nothing_the_pane_does_changes_the_folder() {
    // Every file of the scene's folder, read into a list with its bytes; the pane opens, looks, finds, refreshes and closes; the list is the same.
    fn snapshot(root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = e.path();
                if e.file_name() == ".git" {
                    continue;
                }
                let ty = e.file_type().unwrap();
                if ty.is_dir() {
                    stack.push(path);
                } else if ty.is_file() {
                    out.push((path.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
    let mut s = state("files-tabs");
    let root = std::path::PathBuf::from(&s.model.space("sp1").unwrap().folder);
    let before = snapshot(&root);
    let mut tx = Tx::default();
    open(&mut s, "docs/notes.md", false);
    s.files_find_open("sp1", &mut tx);
    s.files_refresh_now("sp1", 1.0, &mut tx);
    s.files_expand_all("sp1", &mut tx);
    let _ = run(&mut s, "files.copy_path", json!({ "line": "true" }));
    let _ = run(&mut s, "files.reload", Value::Null);
    s.close_files(&mut tx);
    assert_eq!(snapshot(&root), before, "no file of the folder changed");
}

// ---- the tree ----------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_tree_has_git_s_letters_and_a_dot_on_the_folders_that_hold_changes() {
    let mut rt = window("files-tree");
    let status = &pane(&mut rt.state).status;
    use rundr_explain::worktree::Letter::*;
    assert_eq!(status.letter("src/main.rs"), Some(Modified));
    assert_eq!(status.letter("docs/changelog.md"), Some(Added));
    assert_eq!(status.letter("scratch.txt"), Some(Untracked));
    assert_eq!(status.letter("src/parse.rs"), None, "a file that did not change has no letter");
    assert!(status.under("src") && status.under("docs") && !status.under("assets"));
    // What is drawn: the letters beside their rows, the dots on the folders.
    let said: Vec<(String, String)> = rt.elements().into_iter().filter(|e| e.text.as_deref().is_some_and(|t| matches!(t, "M" | "A" | "?"))).map(|e| (e.text.unwrap(), e.path)).collect();
    assert!(said.iter().any(|(t, p)| t == "M" && p.contains("src%2Fmain.rs")), "{said:?}");
    assert!(said.iter().any(|(t, p)| t == "A" && p.contains("docs%2Fchangelog.md")));
    assert!(said.iter().any(|(t, p)| t == "?" && p.contains("scratch.txt")));
    let dots = rt.elements().iter().filter(|e| e.key.as_deref() == Some("files-dirty")).count();
    assert_eq!(dots, 3, "docs, src and src/ui hold changes");
    frames(&mut rt, 2);
}

#[test]
fn the_tree_is_measured_as_opencode_s_is() {
    // OpenCode's measures (its Files tree): a row is 28 pt, a level of the tree is 21.5 pt further in, the filter is 28 pt high.
    let rt = window("files-tree");
    assert_eq!(find(&rt, "docs").rect[3], 28.0);
    assert_eq!(find(&rt, "docs/notes.md").rect[3], 28.0);
    assert_eq!(find(&rt, "files-filter-field").rect[3], 28.0);
    // A row is keyed by its path, a path with a slash in it escaped as the element tree escapes it.
    let chevron_x = |row: &str| {
        let key = if row.contains('/') { format!("#!{}", row.replace('/', "%2F")) } else { row.to_owned() };
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some("chevron") && e.path.ends_with(&format!("/{key}/chevron"))).map(|e| e.rect[0]).unwrap_or_else(|| panic!("no chevron in {row}"))
    };
    assert!((chevron_x("src/ui") - chevron_x("src") - 21.5).abs() < 0.01, "{} {}", chevron_x("src/ui"), chevron_x("src"));
}

#[test]
fn the_tree_reads_one_folder_at_a_time_and_shows_only_what_is_asked_for() {
    let mut rt = window("files-tree");
    let pane = pane(&mut rt.state);
    // Open: the root, docs and src. Not read: assets, data, src/ui (it is a closed folder inside an open one).
    for read in ["", "docs", "src"] {
        assert!(matches!(pane.tree.dirs.get(read), Some(super::tree::Dir::Ready(_))), "{read:?} is read");
    }
    for unread in ["assets", "data", "src/ui", "target"] {
        assert!(!pane.tree.dirs.contains_key(unread), "{unread:?} is not read until it is opened");
    }
    assert!(pane.tree.model.get("target").is_none() && pane.tree.model.get(".env").is_none(), "ignored files and dotfiles are left out");
    assert!(pane.tree.model.get(".git").is_none());
    let ignored = window("files-ignored");
    let model = &ignored.state.files.panes["sp1"].tree.model;
    assert!(model.get("target").is_some() && model.get(".env").is_some() && model.get("run.log").is_some(), "shown when the settings say so");
    assert!(model.get(".git").is_none(), ".git is never listed");
}

// ---- tabs --------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_next_press_replaces_the_preview_tab_until_it_is_kept() {
    let mut s = state("files-tree");
    open(&mut s, "README.md", false);
    open(&mut s, "docs/notes.md", false);
    assert_eq!(paths(&mut s), ["docs/notes.md"], "a second preview open replaces the first");
    assert!(!pane(&mut s).tabs.list[0].pinned);
    // Keeping it (a double press) makes the next open a tab of its own.
    let at = pane(&mut s).tabs.find("docs/notes.md").unwrap();
    pane(&mut s).tabs.pin(at);
    open(&mut s, "src/lib.rs", false);
    assert_eq!(paths(&mut s), ["docs/notes.md", "src/lib.rs"]);
    open(&mut s, "src/main.rs", false);
    assert_eq!(paths(&mut s), ["docs/notes.md", "src/main.rs"], "the preview tab is the one that was replaced");
    // A file that is open is shown, not opened twice.
    open(&mut s, "docs/notes.md", false);
    assert_eq!(paths(&mut s).len(), 2);
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "docs/notes.md");
    // Doing something to the file keeps it too: going to a line.
    open(&mut s, "src/main.rs", false);
    s.files_goto_open("sp1", &mut Tx::default());
    pane(&mut s).goto = rune::TextEdit::new("3");
    s.files_goto_go("sp1", &mut Tx::default());
    assert!(pane(&mut s).tabs.shown().unwrap().pinned);
}

#[test]
fn with_the_setting_off_every_file_has_its_own_tab_and_a_closed_tab_can_be_reopened() {
    let mut s = state("files-tree");
    s.settings.files_preview = false;
    open(&mut s, "README.md", false);
    open(&mut s, "docs/notes.md", false);
    assert_eq!(paths(&mut s).len(), 2);
    let path = pane(&mut s).tabs.shown().unwrap().path.clone();
    s.files_close_tab("sp1", &path, &mut Tx::default());
    assert_eq!(paths(&mut s), ["README.md"]);
    s.files_reopen("sp1", &mut Tx::default());
    assert_eq!(paths(&mut s).len(), 2, "the tab that was closed last is back");
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, path);
}

#[test]
fn a_file_with_a_second_look_opens_on_it_and_json_has_one_look_only() {
    let mut s = state("files-tree");
    open(&mut s, "README.md", true);
    assert!(pane(&mut s).tabs.shown().unwrap().previewing(), "Markdown opens as the page");
    open(&mut s, "data/package.json", true);
    let json = pane(&mut s).tabs.shown().unwrap();
    assert!(json.is_source() && !json.kind.has_preview(), "JSON is its source only");
    open(&mut s, "data/results.csv", true);
    assert!(matches!(pane(&mut s).tabs.shown().unwrap().body, Body::Table(_)));
    assert!(run(&mut s, "files.preview", json!({ "mode": "source" })).get("error").is_none());
    assert!(pane(&mut s).tabs.shown().unwrap().is_source());
    assert!(run(&mut s, "files.preview", Value::Null).get("error").is_none(), "no mode: the other one");
    assert!(pane(&mut s).tabs.shown().unwrap().previewing());
    open(&mut s, "data/package.json", true);
    assert!(run(&mut s, "files.preview", Value::Null)["error"].as_str().unwrap().contains("one look only"));
}

// ---- freshness ---------------------------------------------------------------------------------------------------------------------------------

fn disk_len(root: &str, rel: &str) -> u64 {
    std::fs::metadata(std::path::Path::new(root).join(rel)).unwrap().len()
}

#[test]
fn a_file_changed_on_disk_under_a_reader_far_down_it_waits_for_reload_and_one_near_the_top_is_read_again() {
    let mut rt = window("files-changed");
    let root = rt.state.model.space("sp1").unwrap().folder.clone();
    let tab = pane(&mut rt.state).tabs.shown().unwrap();
    assert_eq!(tab.notice, Some(Notice::Changed), "the reader was 300 pt down: the text stays, the chip says so");
    assert_ne!(tab.stamp.unwrap().len, disk_len(&root, "src/parse.rs"), "what is shown is what was read");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Changed on disk") && !e.exiting), "the chip is drawn");
    assert!(has(&rt, "files-reload"), "with a Reload button");
    // Reload reads it again and the chip goes.
    assert!(run(&mut rt.state, "files.reload", Value::Null).get("error").is_none());
    frames(&mut rt, 10);
    let tab = pane(&mut rt.state).tabs.shown().unwrap();
    assert_eq!(tab.notice, None);
    assert_eq!(tab.stamp.unwrap().len, disk_len(&root, "src/parse.rs"));
    assert!(!has(&rt, "files-reload"));
    // A reader at the top is not asked: the new text comes by itself.
    let mut s = state("files-tabs");
    let root = s.model.space("sp1").unwrap().folder.clone();
    open(&mut s, "docs/notes.md", true);
    let long = format!("{}\n- another line\n", std::fs::read_to_string(std::path::Path::new(&root).join("docs/notes.md")).unwrap());
    std::fs::write(std::path::Path::new(&root).join("docs/notes.md"), long).unwrap();
    s.files_refresh_now("sp1", 5.0, &mut Tx::default());
    let tab = pane(&mut s).tabs.shown().unwrap();
    assert_eq!(tab.notice, None);
    assert_eq!(tab.stamp.unwrap().len, disk_len(&root, "docs/notes.md"), "read again without a question");
}

#[test]
fn a_file_that_goes_while_it_is_open_keeps_what_was_read_and_says_so() {
    let rt = window("files-gone");
    let tab = rt.state.files.panes["sp1"].tabs.shown().unwrap();
    assert_eq!(tab.notice, Some(Notice::Gone));
    assert!(matches!(tab.body, Body::Text), "the text is still there");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Deleted on disk")));
    // One that was never there says only that, in one line.
    let rt = window("files-deleted");
    assert!(matches!(rt.state.files.panes["sp1"].tabs.shown().unwrap().body, Body::Missing));
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Deleted on disk \u{b7} old.rs")));
}

#[test]
fn the_states_of_a_file_that_is_not_shown_are_one_line_each() {
    let cases = [("files-binary", "Binary file \u{b7} 2.0 kB"), ("files-loading", "Reading the file\u{2026}"), ("files-large", "Too large to show \u{b7} 3.0 MiB (the limit is 2 MiB)")];
    for (scene, line) in cases {
        let rt = window(scene);
        let said: Vec<String> = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("files-") && e.text.is_some())).filter_map(|e| e.text).collect();
        assert!(said.iter().any(|t| t == line), "{scene}: {said:?}");
    }
}

#[test]
fn the_code_view_reports_how_far_it_is_scrolled_and_that_decides_between_a_silent_reload_and_the_chip() {
    let mut rt = window("files-code");
    let root = rt.state.model.space("sp1").unwrap().folder.clone();
    let content = find(&rt, "files-content").rect;
    let (x, y) = (content[0] + content[2] / 2.0, content[1] + content[3] / 2.0);
    assert_eq!(pane(&mut rt.state).tabs.shown().unwrap().scroll.get()[0], 0.0, "at the top");
    // Scrolled by the wheel, the view says so: this is the vendored `CodeViewer::on_scroll`.
    rt.pointer_move(x, y);
    rt.wheel(x, y, -500.0);
    frames(&mut rt, 30);
    let [offset, most] = pane(&mut rt.state).tabs.shown().unwrap().scroll.get();
    assert!(offset > super::fresh::RELOAD_KEEP && most >= offset, "scrolled {offset} of {most}");
    // The file changes on disk while the reader is down it: the chip, not a new text under them.
    let path = std::path::Path::new(&root).join("src/main.rs");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}// one more line\n")).unwrap();
    rt.state.files_refresh_now("sp1", 9.0, &mut Tx::default());
    assert_eq!(pane(&mut rt.state).tabs.shown().unwrap().notice, Some(Notice::Changed));
    // Back at the top the same kind of change is read at once.
    pane(&mut rt.state).tabs.shown_mut().unwrap().scroll.set([0.0, most]);
    rt.state.files_reload("sp1", "src/main.rs", &mut Tx::default());
    std::fs::write(&path, format!("{text}// two more lines\n// two\n")).unwrap();
    rt.state.files_refresh_now("sp1", 12.0, &mut Tx::default());
    let tab = pane(&mut rt.state).tabs.shown().unwrap();
    assert_eq!((tab.notice, tab.stamp.unwrap().len), (None, disk_len(&root, "src/main.rs")));
}

// ---- a quiet window ----------------------------------------------------------------------------------------------------------------------------

/// `secs` seconds of a window on its virtual clock, as the app runs it (`crate::poll` before every frame, and the half-second timer of `watch_files` due every
/// 30th frame): how many times the view was built again (a frame a real window draws) and how many frames were animating.
fn quiet(rt: &mut Runtime<Rundr>, secs: usize) -> (u64, usize) {
    let commits = rt.stats.commits;
    let mut animating = 0;
    for n in 0..secs * 60 {
        if n % 30 == 0 {
            rt.state.next_poll = Instant::now();
        }
        animating += usize::from(rt.frame(1.0 / 60.0));
    }
    (rt.stats.commits - commits, animating)
}

/// A settled window draws nothing. Here a Files tab is open (its pass over the disk runs every two seconds, and finds nothing) and an agent's row is unfolded under
/// its name with the time it has run: the one thing that is allowed to draw is that time's text changing, once for each time it reads differently (here each second;
/// the odometer rolls the digit that changed, a fraction of a second of frames, and then nothing). A tick that reads the same words (the clock moved half a second) draws
/// nothing, and a change on the disk is seen at once and settles again.
#[test]
fn a_quiet_window_with_a_files_tab_and_an_unfolded_agent_draws_only_when_a_visible_time_reads_differently() {
    use crate::scenes::activity_scenes::NOW;
    let mut s = state("files-code");
    crate::scenes::listing(
        &mut s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "Add the activity rows", "state": "live", "status": { "state": "working", "app": "claude-code" }, "status_ms": NOW - 185_000, "created_ms": NOW - 785_000 },
            { "address": "t11", "argv": ["/bin/zsh"], "title": "Reading sidebar.rs", "state": "live", "status": { "state": "working", "app": "claude-code" }, "parent": "t1", "name": "explorer", "status_ms": NOW - 2_000, "created_ms": NOW - 125_000 },
            { "address": "t3", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    s.model.set_word("t1", Some("working".into()), Some("claude-code".into()), true);
    s.ui.agents_open.push("t1".into());
    s.activity_clock.pin(NOW);
    let mut rt = window_of(s, (1280.0, 800.0));
    rt.poll = Some(crate::poll);
    frames(&mut rt, 60);
    let text = |rt: &Runtime<Rundr>, key: &str| find(rt, key).text.unwrap_or_default();
    assert_eq!(text(&rt, "sub-time-t11"), "2m 05s", "the sub-agent's run time is on the screen");
    assert_eq!(text(&rt, "act-time-t1"), "3m 05s", "and the agent's line says how long ago it changed");
    assert!(has(&rt, "files-content"), "with the Files tab in front");
    // What starting up needed settles first.
    quiet(&mut rt, 3);

    // Five seconds of nothing: the pass over the disk runs twice and finds the same, the clock reads the same.
    let passed = pane(&mut rt.state).refresh.last();
    assert_eq!(quiet(&mut rt, 5), (0, 0), "no frame is built or animated");
    assert!(pane(&mut rt.state).refresh.last() >= passed + 2.0, "the Files pass did run in those seconds");

    // The clock moves half a second: the same words, nothing to draw. A whole second makes new words: one frame built, a digit rolling, then nothing.
    rt.state.activity_clock.pin(NOW + 500);
    assert_eq!(quiet(&mut rt, 1), (0, 0), "the same second reads the same");
    rt.state.activity_clock.pin(NOW + 1_000);
    let (built, rolling) = quiet(&mut rt, 1);
    assert_eq!(built, 1, "one frame built for the new words");
    assert!((1..60).contains(&rolling), "the digit rolls and settles within the second: {rolling} frames");
    assert_eq!(text(&rt, "sub-time-t11"), "2m 06s");
    assert_eq!(quiet(&mut rt, 3), (0, 0), "and nothing after");

    // A change on the disk is seen by the next pass, and is quiet again once shown.
    let path = std::path::Path::new(&rt.state.model.space("sp1").unwrap().folder).join("src/main.rs");
    let text_now = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text_now}// one more line\n")).unwrap();
    assert!(quiet(&mut rt, 3).0 >= 1, "the pass saw the file change");
    assert_eq!(quiet(&mut rt, 5), (0, 0), "and then there is nothing to draw again");
}

// ---- safety ------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_link_that_leaves_the_folder_is_asked_about_and_nothing_of_it_is_read_first() {
    let mut s = state("files-outside");
    assert!(paths(&mut s).is_empty(), "no tab holds the outside file: {:?}", paths(&mut s));
    let confirm = s.overlays.iter().find_map(|o| match o {
        Overlay::Confirm { command, args, detail, .. } => Some((command.clone(), args.clone(), detail.clone())),
        _ => None,
    });
    let (command, args, detail) = confirm.expect("the question is open");
    assert_eq!(command, "files.open");
    assert_eq!(args["confirmed"], json!(true));
    assert!(detail.contains("notes-link.txt") && detail.contains("outside"), "{detail}");
    // Yes: it opens, from where it really is.
    s.close_overlay();
    assert!(run(&mut s, &command, args).get("error").is_none());
    let tab = pane(&mut s).tabs.shown().unwrap();
    assert!(matches!(tab.body, Body::Text) && tab.real.is_some());
    // Without the yes it is asked again, never read.
    let mut s = state("files-outside");
    s.close_overlay();
    let again = s.files_open_path("sp1", "notes-link.txt", None, false, false, &mut Tx::default());
    assert!(again.is_ok());
    assert!(paths(&mut s).is_empty() && s.overlays.iter().any(|o| matches!(o, Overlay::Confirm { .. })));
}

#[test]
fn a_named_pipe_is_listed_and_refused_with_its_reason_and_is_never_opened() {
    let mut rt = window("files-special");
    let tab = pane(&mut rt.state).tabs.shown().unwrap();
    let Body::Refused(why) = &tab.body else { panic!("a pipe is refused") };
    assert!(why.contains("named pipe"), "{why}");
    // Asked again by the person it is refused again (and the test ends: a pipe that was opened would have blocked it).
    assert!(rt.state.files_open_path("sp1", "pipe", None, true, false, &mut Tx::default()).is_ok());
}

#[test]
fn a_path_that_leaves_the_folder_is_refused_before_anything_is_looked_at() {
    let mut s = state("files-tree");
    for bad in ["../outside.txt", "/etc/passwd", "src/../../x", ""] {
        assert!(s.files_open_path("sp1", bad, None, false, false, &mut Tx::default()).is_err(), "{bad:?}");
    }
    assert!(paths(&mut s).is_empty());
    let answer = run(&mut s, "files.open", json!({ "path": "/etc/hostname" }));
    assert!(answer.get("error").is_some(), "an absolute path outside the folder: {answer}");
}

// ---- other machines ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_pane_is_off_for_a_space_on_another_machine_and_says_why() {
    let mut rt = window("files-remote");
    assert!(rt.state.open_files(Some("sp2".into()), &mut Tx::default()).is_err_and(|e| e == REMOTE));
    let answer = run(&mut rt.state, "files.open", json!({ "space": "sp2" }));
    assert_eq!(answer["error"], REMOTE);
    assert!(!rt.state.files.panes.contains_key("sp2"));
    let button = find(&rt, "titlebar-files");
    assert!(button.label.as_deref().is_some_and(|l| l.contains("not available")), "{:?}", button.label);
    // The space's menu has the row, off, with the reason beside it.
    let mut rt = window("files-remote-menu");
    frames(&mut rt, 30);
    let marker = "/popup-item-files/";
    let words: Vec<String> = rt.elements().iter().filter(|e| e.path.contains(marker) || e.key.as_deref() == Some("popup-item-files")).filter_map(|e| e.text.clone()).collect();
    assert!(words.iter().any(|w| w == "Open files") && words.iter().any(|w| w == REMOTE), "{words:?}");
}

// ---- keys --------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn j_and_k_move_the_cursor_of_the_tree_and_enter_opens_and_l_and_h_open_and_close() {
    let mut s = state("files-tree");
    let mut tx = Tx::default();
    pane(&mut s).focus = Focus::Tree;
    let cursor = |s: &mut Rundr| pane(s).tree.model.cursor().map(str::to_owned);
    s.files_key(&key("j"), &mut tx, true);
    let first = cursor(&mut s);
    s.files_key(&key("j"), &mut tx, true);
    let second = cursor(&mut s);
    assert_ne!(first, second, "j moves down");
    s.files_key(&key("k"), &mut tx, true);
    assert_eq!(cursor(&mut s), first, "k moves up");
    // `l` on a closed folder opens it; `h` on an open one closes it.
    let folder = pane(&mut s).tree.model.cursor().map(str::to_owned).unwrap();
    s.files_key(&key("g"), &mut tx, true);
    s.files_key(&key("g"), &mut tx, true);
    assert_eq!(cursor(&mut s).as_deref(), Some("assets"), "gg goes to the top");
    s.files_key(&key("l"), &mut tx, true);
    assert!(pane(&mut s).tree.expanded.contains("assets"), "l opens the folder (was {folder})");
    s.files_key(&key("h"), &mut tx, true);
    assert!(!pane(&mut s).tree.expanded.contains("assets"), "h closes it");
    // Enter on a file opens it, in the preview tab, and the keys are the file's.
    pane(&mut s).tree.model.select("src/lib.rs");
    s.files_key(&key("Enter"), &mut tx, true);
    assert_eq!(paths(&mut s), ["src/lib.rs"]);
    assert_eq!(pane(&mut s).focus, Focus::Viewer);
    assert!(!pane(&mut s).tabs.list[0].pinned);
}

#[test]
fn the_same_keys_work_in_the_file_find_goto_tabs_and_the_ends() {
    let mut s = state("files-tabs");
    let mut tx = Tx::default();
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "src/lib.rs");
    pane(&mut s).focus = Focus::Viewer;
    // `[` and `]` step the tabs (a lone `]` waits for the key that would make it a sequence: the poll fires it).
    s.files_key(&key("["), &mut tx, false);
    s.poll_files_at(10.0, &mut tx);
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "src/parse.rs");
    s.files_key(&key("]"), &mut tx, false);
    s.poll_files_at(20.0, &mut tx);
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "src/lib.rs");
    // `G` and `gg`: the last line and the first; `j` moves the marked line.
    s.files_key(&key("G"), &mut tx, false);
    let last = pane(&mut s).tabs.shown().unwrap().doc.mark();
    assert_eq!(last, Some(pane(&mut s).tabs.shown().unwrap().doc.line_count() as u32));
    s.files_key(&key("g"), &mut tx, false);
    s.files_key(&key("g"), &mut tx, false);
    assert_eq!(pane(&mut s).tabs.shown().unwrap().doc.mark(), Some(1));
    s.files_key(&key("j"), &mut tx, false);
    assert_eq!(pane(&mut s).tabs.shown().unwrap().doc.mark(), Some(2));
    // `/` finds in the file; Escape closes the find bar and does not close the tab.
    s.files_key(&key("/"), &mut tx, false);
    assert!(pane(&mut s).tabs.shown().unwrap().doc.find_open());
    s.files_back(false, &mut tx);
    assert!(!pane(&mut s).tabs.shown().unwrap().doc.find_open());
    assert_eq!(paths(&mut s).len(), 4, "Escape never closes the tab");
    // `V` selects, and Escape lets it go.
    s.files_key(&key("V"), &mut tx, false);
    assert!(pane(&mut s).tabs.shown().unwrap().doc.selection().is_some());
    s.files_back(false, &mut tx);
    assert!(pane(&mut s).tabs.shown().unwrap().doc.selection().is_none());
    // `space f` is the file jump; Escape closes it.
    s.files_key(&key("space"), &mut tx, false);
    s.files_key(&key("f"), &mut tx, false);
    assert!(pane(&mut s).jump.is_some(), "space f jumps to a file");
    s.files_back(false, &mut tx);
    assert!(pane(&mut s).jump.is_none());
}

#[test]
fn keys_that_mean_nothing_here_are_left_to_the_window() {
    let mut s = state("files-code");
    let mut tx = Tx::default();
    pane(&mut s).focus = Focus::Viewer;
    // `m` marks a hunk and `1` is the Changes view's mode: the pane has neither.
    assert!(!s.files_key(&key("m"), &mut tx, false));
    assert!(!s.files_key(&key("1"), &mut tx, false));
    assert!(!s.files_key(&key("p"), &mut tx, false), "p plays the Walkthrough");
    // `q` and `?` are everywhere's.
    assert!(s.files_key(&key("?"), &mut tx, false));
}

#[test]
fn q_lets_go_of_what_is_open_first_and_then_closes_the_tab_of_the_pane_and_escape_never_does() {
    let mut s = state("files-code");
    let mut tx = Tx::default();
    assert!(pane(&mut s).tabs.shown().unwrap().doc.selection().is_some(), "the scene selected lines 12 to 14");
    s.files_back(false, &mut tx);
    assert!(pane(&mut s).tabs.shown().unwrap().doc.selection().is_none());
    s.files_back(false, &mut tx);
    assert!(s.files_front().is_some(), "Escape with nothing to let go of closes nothing");
    s.files_act(Act::SelectStart, &mut tx);
    s.files_back(true, &mut tx);
    assert!(s.files_front().is_some(), "q lets go of the selection first");
    s.files_back(true, &mut tx);
    assert!(s.files_front().is_none(), "q at last closes the Files tab");
    assert!(!s.files_open());
}

#[test]
fn every_command_the_pane_adds_runs_and_is_in_the_palette() {
    let mut s = state("files-code");
    let palette: Vec<String> = crate::commands::palette_entries().into_iter().map(|(_, a)| a).collect();
    for c in crate::commands::COMMANDS.iter().filter(|c| c.name.starts_with("files.")) {
        assert!(palette.iter().any(|a| a == c.name || a.starts_with(&format!("{}:", c.name))), "{} is in the palette", c.name);
    }
    for (name, args) in [
        ("files.refresh", Value::Null),
        ("files.reload", Value::Null),
        ("files.wrap", Value::Null),
        ("files.open_all_folders", Value::Null),
        ("files.close_all_folders", Value::Null),
        ("files.copy_path", json!({ "line": true })),
        ("files.goto", json!({ "line": 4 })),
        ("files.find", Value::Null),
        ("files.focus", Value::Null),
        ("files.jump", Value::Null),
    ] {
        let answer = run(&mut s, name, args);
        assert!(answer.get("error").is_none(), "{name}: {answer}");
        // A command of the pane that opened something put it away again.
        s.files_back(false, &mut Tx::default());
        s.files_back(false, &mut Tx::default());
    }
    assert_eq!(pane(&mut s).tabs.shown().unwrap().doc.mark(), Some(4));
    assert!(run(&mut s, "files.nonsense", Value::Null).get("error").is_some());
    // Closed, and opened again with a path: the file is in a tab.
    assert!(run(&mut s, "files.close", Value::Null).get("error").is_none());
    assert!(run(&mut s, "files.reload", Value::Null).get("error").is_some(), "no pane is shown");
    assert!(run(&mut s, "files.open", json!({ "path": "LICENSE", "line": 2 })).get("error").is_none());
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "LICENSE");
}

// ---- asking the agent ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_ask_is_about_the_selected_lines_of_the_working_tree_and_never_carries_code() {
    let mut s = state("files-code");
    let about = super::ask::about(pane(&mut s)).unwrap();
    assert_eq!((about.path.as_str(), about.start, about.end), ("src/main.rs", 12, 14));
    let message = about.message("why is this a match?");
    assert!(message.contains("src/main.rs:12-14") && message.contains("working tree") && message.ends_with("why is this a match?"), "{message}");
    assert!(!message.contains("match parse"), "no code is pasted");
    // The prompt opens for it, and Escape puts it away without sending.
    s.files_ask_open("sp1", &mut Tx::default());
    assert!(pane(&mut s).ask.is_some());
    s.files_ask_cancel(&mut Tx::default());
    assert!(pane(&mut s).ask.is_none());
    // A preview has no lines to ask about.
    open(&mut s, "README.md", true);
    assert!(super::ask::about(pane(&mut s)).is_err());
}

// ---- Open in rundr ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn open_in_rundr_opens_the_file_at_its_line_in_the_pane() {
    use crate::open_in::menu::{InPane, Place, RUNDR, pick};
    let mut s = state("files-tree");
    let root = s.model.space("sp1").unwrap().folder.clone();
    let abs = std::path::Path::new(&root).join("src/parse.rs");
    assert_eq!(s.files_rel_of("sp1", &abs).as_deref(), Some("src/parse.rs"));
    assert_eq!(s.files_rel_of("sp1", std::path::Path::new("/etc/hostname")), None, "a file outside the folder has no such row");
    let place = Place::file(&abs.to_string_lossy(), Some(7), Some(InPane { space: "sp1".into(), path: "src/parse.rs".into(), line: Some(7) }));
    assert!(pick(&mut s, RUNDR, &place, &mut Tx::default()));
    assert_eq!(pane(&mut s).tabs.shown().unwrap().path, "src/parse.rs");
    assert_eq!(pane(&mut s).tabs.shown().unwrap().goto, Some(7));
}

#[test]
fn a_file_link_in_a_terminal_has_open_in_rundr_only_where_the_file_is_in_the_space_s_folder() {
    use rundr_term::LinkTarget;
    use rundr_term::links::Target;
    let mut rt = window("files-tree");
    let root = std::path::PathBuf::from(rt.state.model.space("sp1").unwrap().folder.clone());
    let outside = root.parent().unwrap().join("outside-link.txt");
    std::fs::write(&outside, "elsewhere\n").unwrap();
    // A file of the folder: the row is there, and pressing it shows the file in the pane.
    crate::menus::terminal(&mut rt.state, "t1", [300.0, 200.0], Some(LinkTarget::External(Target::File(root.join("src/lib.rs")))), &mut Tx::default());
    frames(&mut rt, 30);
    assert!(has(&rt, "popup-item-open-rundr"), "a file of the folder can be opened in rundr");
    let r = find(&rt, "popup-item-open-rundr").rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt, 30);
    assert_eq!(pane(&mut rt.state).tabs.shown().unwrap().path, "src/lib.rs");
    // A file that is somewhere else is offered to the editors, not to the pane.
    crate::menus::terminal(&mut rt.state, "t1", [300.0, 200.0], Some(LinkTarget::External(Target::File(outside))), &mut Tx::default());
    frames(&mut rt, 30);
    assert!(has(&rt, "popup-item-open-files") && !has(&rt, "popup-item-open-rundr"), "the file manager row is there, the pane's is not");
}

// ---- big folders -------------------------------------------------------------------------------------------------------------------------------

#[test]
fn twenty_thousand_files_and_a_folder_of_twelve_thousand_names_stay_responsive() {
    let tmp = crate::tmp::Tmp::new("files-20k");
    let root: &std::path::Path = &tmp;
    // 200 folders of 100 files, and one folder of 12 000 names.
    for d in 0..200 {
        let dir = root.join(format!("pkg{d:03}"));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..100 {
            std::fs::write(dir.join(format!("file{f:03}.txt")), "x").unwrap();
        }
    }
    std::fs::create_dir_all(root.join("flat")).unwrap();
    for f in 0..12_000 {
        std::fs::write(root.join("flat").join(format!("n{f:05}")), "").unwrap();
    }
    let bound = std::time::Duration::from_secs(10);
    let t = Instant::now();
    let listing = super::list::list(root, "flat", false, false).unwrap();
    assert_eq!(listing.entries.len(), 12_000);
    assert!(t.elapsed() < bound, "listing 12 000 names took {:?}", t.elapsed());
    let t = Instant::now();
    let index = super::list::index(root, false);
    assert!(index.len() >= 32_000, "the index holds every file: {}", index.len());
    assert!(t.elapsed() < bound, "indexing 32 000 files took {:?}", t.elapsed());
    // The window: its pane over that folder, the flat folder open, a frame drawn and the filter used over the whole index.
    let mut s = state("files-tree");
    let mut tx = Tx::default();
    s.close_files(&mut tx);
    s.model.space_mut("sp1").unwrap().folder = root.to_string_lossy().into_owned();
    s.ui.files.insert("sp1".into(), super::FilesUi { open: true, front: true, expanded: vec!["flat".into()], ..Default::default() });
    let t = Instant::now();
    s.open_files(None, &mut tx).unwrap();
    assert!(t.elapsed() < bound, "opening the pane took {:?}", t.elapsed());
    let mut rt = window_of(s, (1280.0, 800.0));
    let t = Instant::now();
    frames(&mut rt, 5);
    assert!(t.elapsed() < bound, "five frames of a tree of 12 200 rows took {:?}", t.elapsed());
    let drawn = rt.elements().iter().filter(|e| e.role == "treeitem" && !e.exiting).count();
    assert!(drawn < 120, "only the rows in sight are made: {drawn}");
    let t = Instant::now();
    pane(&mut rt.state).filter = rune::TextEdit::new("file099");
    rt.state.files_filter_changed("sp1", &mut Tx::default());
    frames(&mut rt, 5);
    let shown = pane(&mut rt.state).tree.model.visible_len();
    assert!(shown > 0 && shown <= super::tree::FILTER_SHOWN + 400, "the filter narrows it: {shown}");
    assert!(t.elapsed() < bound, "filtering 32 000 files took {:?}", t.elapsed());
    // Opening and closing a file in it does not wait for the rest of the folder.
    let t = Instant::now();
    open(&mut rt.state, "pkg007/file042.txt", true);
    frames(&mut rt, 5);
    assert!(matches!(pane(&mut rt.state).tabs.shown().unwrap().body, Body::Text));
    assert!(t.elapsed() < bound, "{:?}", t.elapsed());
}
