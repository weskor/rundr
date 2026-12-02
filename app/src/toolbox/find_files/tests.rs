use super::*;
use crate::state::Host;
use rune::{AppSpec, Mods};
use serde_json::Value;

thread_local! {
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("find-files");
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
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s
}

fn run(s: &mut Rundr, name: &str) -> Value {
    s.run_as(name, Value::Null, false, &mut Tx::default())
}

fn key(k: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key: k, mods }
}

fn hit(path: &str, line: u32) -> GrepMatch {
    let word = 0..4;
    GrepMatch { path: path.to_owned(), line, col: 1, text: format!("line {line}"), spans: vec![word] }
}

/// What the engine's thread would post, put in by hand: a batch, then the end.
fn feed(s: &mut Rundr, hits: Vec<GrepMatch>, backend: Backend) {
    let token = s.toolbox.find.token;
    s.toolbox.find.run = Run::Searching;
    batch_arrived(s, token, hits);
    finished(s, token, Ok(Done { backend, truncated: false, timed_out: false, cancelled: false }));
}

#[test]
fn the_command_opens_the_dialog_on_the_selected_spaces_folder_and_searches_nothing_for_less_than_two_characters() {
    let mut s = state("files-tree");
    assert!(run(&mut s, "files.search").get("error").is_none());
    assert!(matches!(s.overlays.last(), Some(Overlay::FindFiles)));
    let space = s.model.active.clone().unwrap();
    assert_eq!(s.toolbox.find.root, s.files_folder(&space).unwrap());
    assert_eq!(s.toolbox.find.run, Run::Idle);
    assert!(s.toolbox.find.status().starts_with("Type at least 2 characters"));
    s.toolbox.find.query = TextEdit::new("a");
    restart(&mut s);
    assert_eq!(s.toolbox.find.run, Run::Idle, "one letter finds everything: it does not search");
    s.toolbox.find.query = TextEdit::new("ab");
    restart(&mut s);
    assert_eq!(s.toolbox.find.run, Run::Searching);
    close(&mut s);
    assert!(s.overlays.is_empty());
}

#[test]
fn a_space_on_another_machine_is_refused_with_the_reason_and_nothing_runs() {
    let mut s = state("files-remote");
    assert!(run(&mut s, "files.search").get("error").is_none());
    assert_eq!(s.toolbox.find.run, Run::Refused(crate::files::REMOTE.to_owned()));
    s.toolbox.find.query = TextEdit::new("needle");
    restart(&mut s);
    assert_eq!(s.toolbox.find.run, Run::Refused(crate::files::REMOTE.to_owned()), "typing does not start a search");
    assert_eq!(s.toolbox.find.status(), "Files are read on this computer only");
}

#[test]
fn matches_list_under_their_files_in_arrival_order_and_are_ranked_when_the_search_ends() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    s.toolbox.find.query = TextEdit::new("parse");
    let token = s.toolbox.find.token;
    s.toolbox.find.run = Run::Searching;
    batch_arrived(&mut s, token, vec![hit("docs/notes.md", 3), hit("src/lib.rs", 8)]);
    batch_arrived(&mut s, token, vec![hit("docs/notes.md", 9), hit("src/parse.rs", 1), hit("src/lib.rs", 2), hit("docs/notes.md", 14)]);
    let order: Vec<&str> = s.toolbox.find.groups.iter().map(|g| g.path.as_str()).collect();
    assert_eq!(order, ["docs/notes.md", "src/lib.rs", "src/parse.rs"], "while it runs: the order the files were first met in");
    assert!(s.toolbox.find.status().starts_with("Searching\u{2026} 6 matches in 3 files"), "{}", s.toolbox.find.status());
    finished(&mut s, token, Ok(Done { backend: Backend::Builtin, truncated: false, timed_out: false, cancelled: false }));
    let order: Vec<&str> = s.toolbox.find.groups.iter().map(|g| g.path.as_str()).collect();
    assert_eq!(order, ["src/parse.rs", "docs/notes.md", "src/lib.rs"], "ended: the file named for the query first, then the one with the most matches");
    assert_eq!(s.toolbox.find.status(), "6 matches in 3 files \u{b7} built-in search");
    let rows = s.toolbox.find.rows();
    assert!(matches!(rows[0], Row::Head(0)) && matches!(rows[1], Row::Hit(_)));
    // The lit match is the first listed; an older search's answer is dropped.
    assert_eq!(s.toolbox.find.lit().unwrap().path, "src/parse.rs");
    batch_arrived(&mut s, token + 7, vec![hit("stale.rs", 1)]);
    assert_eq!(s.toolbox.find.hits.len(), 6);
}

#[test]
fn the_limit_and_the_time_say_so_and_no_match_says_no_match() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    s.toolbox.find.query = TextEdit::new("zq");
    let token = s.toolbox.find.token;
    s.toolbox.find.run = Run::Searching;
    finished(&mut s, token, Ok(Done { backend: Backend::Rg, truncated: false, timed_out: false, cancelled: false }));
    assert_eq!(s.toolbox.find.status(), "No match \u{b7} ripgrep");
    s.toolbox.find.hits = vec![hit("a.rs", 1)];
    s.toolbox.find.groups = find::groups(&s.toolbox.find.hits);
    s.toolbox.find.run = Run::Done(Done { backend: Backend::Rg, truncated: true, timed_out: false, cancelled: false });
    assert!(s.toolbox.find.status().starts_with("The first 1 matches, in 1 file: the search stopped there. Narrow the query."));
    s.toolbox.find.run = Run::Done(Done { backend: Backend::Rg, truncated: true, timed_out: true, cancelled: false });
    assert!(s.toolbox.find.status().contains("stopped after 20 seconds"));
    finished(&mut s, token, Err("unclosed group".into()));
    assert_eq!(s.toolbox.find.run, Run::Failed("unclosed group".into()));
}

#[test]
fn the_arrows_move_the_lit_match_return_opens_it_in_the_files_pane_at_its_line_and_escape_closes() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    let space = s.model.active.clone().unwrap();
    s.toolbox.find.query = TextEdit::new("line");
    feed(&mut s, vec![hit("src/lib.rs", 8), hit("src/lib.rs", 12), hit("README.md", 3)], Backend::Rg);
    let tx = &mut Tx::default();
    assert!(key_down(&mut s, tx));
    assert_eq!(s.toolbox.find.active, 1);
    assert!(super::key(&mut s, &key(Key::Up, Mods::default()), tx) && super::key(&mut s, &key(Key::Up, Mods::default()), tx));
    assert_eq!(s.toolbox.find.active, 2, "the arrows go round");
    let lit = s.toolbox.find.lit().cloned().unwrap();
    assert!(super::key(&mut s, &key(Key::Enter, Mods::default()), tx));
    assert!(s.overlays.is_empty(), "it closed");
    let pane = s.files.panes.get(&space).expect("the Files pane is open");
    let tab = pane.tabs.list.iter().find(|t| t.path == lit.path).unwrap_or_else(|| panic!("a tab for {}", lit.path));
    assert_eq!(tab.goto, Some(lit.line), "at the line of the match");
    run(&mut s, "files.search");
    assert!(super::key(&mut s, &key(Key::Escape, Mods::default()), tx));
    assert!(s.overlays.is_empty());
}

fn key_down(s: &mut Rundr, tx: &mut Tx) -> bool {
    super::key(s, &key(Key::Down, Mods::default()), tx)
}

#[test]
fn ctrl_alt_c_w_and_r_are_the_three_switches_and_each_starts_the_search_again() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    s.toolbox.find.query = TextEdit::new("needle");
    let tx = &mut Tx::default();
    let mac = cfg!(target_os = "macos");
    let chord = Mods { alt: true, ctrl: !mac, cmd: mac, ..Mods::default() };
    // A bare Alt (Option) and a letter types a character on many layouts: it is no switch, and is left to the field.
    for letter in ["c", "w", "r"] {
        assert!(!super::key(&mut s, &key(Key::Text(letter.into()), Mods { alt: true, ..Mods::default() }), tx), "{letter}");
    }
    assert_eq!(s.toolbox.find.run, Run::Idle, "nothing asked for a new search");
    assert!(!s.toolbox.find.case && !s.toolbox.find.word && !s.toolbox.find.regex);
    for (letter, get) in [("c", (|f: &Find| f.case) as fn(&Find) -> bool), ("w", |f| f.word), ("r", |f| f.regex)] {
        assert!(!get(&s.toolbox.find));
        assert!(super::key(&mut s, &key(Key::Text(letter.into()), chord), tx));
        assert!(get(&s.toolbox.find), "{letter}");
        assert_eq!(s.toolbox.find.run, Run::Searching, "{letter} searched again");
    }
    let o = s.toolbox.find.options();
    assert_eq!((o.ignore_case, o.word, o.regex, o.max), (false, true, true, MAX_MATCHES), "case on means ignore_case off");
    close(&mut s);
}

#[test]
fn the_switch_chords_have_a_modifier_that_types_nothing_and_are_bound_to_nothing_in_either_key_file() {
    let files: [(&str, &str); 2] = [("keys.json", include_str!("../../../assets/keys.json")), ("keys.macos.json", include_str!("../../../assets/keys.macos.json"))];
    for mac in [false, true] {
        for letter in ['c', 'w', 'r'] {
            let text = switch_chord(letter, mac);
            assert!(text.starts_with(if mac { "cmd-alt-" } else { "ctrl-alt-" }), "{text}: Ctrl or Cmd with Alt, never Alt or Option alone");
            let ours = crate::keys::chord_of(&text).unwrap().label();
            for (name, file) in files {
                let bound: Value = serde_json::from_str(file).unwrap();
                for (section, keys) in bound.as_object().unwrap() {
                    for key in keys.as_object().unwrap().keys() {
                        assert!(crate::keys::chord_of(key).map(|c| c.label()).as_ref() != Ok(&ours), "{text} is bound in {name} ({section}: {key})");
                    }
                }
            }
        }
    }
    assert!(["c", "w", "r"].iter().all(|l| !switch_label(l.chars().next().unwrap()).is_empty()), "every switch has a label for its tooltip");
}

#[test]
fn closing_ends_the_search_that_runs_even_when_the_dialog_was_closed_some_other_way() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    s.toolbox.find.query = TextEdit::new("needle");
    restart(&mut s);
    assert!(s.toolbox.find.cancel.is_some());
    let token = s.toolbox.find.token;
    // A press on the scrim pops the overlay without this module knowing: the poll's look ends the search.
    s.close_overlay();
    watch(&mut s);
    assert!(s.toolbox.find.cancel.is_none() && s.toolbox.find.token > token);
}

#[test]
fn the_dialog_draws_its_rows_and_a_match_has_the_words_lit() {
    let mut s = state("files-tree");
    run(&mut s, "files.search");
    s.toolbox.find.query = TextEdit::new("line");
    feed(&mut s, vec![hit("src/lib.rs", 8), hit("README.md", 3)], Backend::Rg);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = rune::Runtime::with_text(s, crate::views::view, (1280.0, 800.0), rune::Env::new(true, 1.0), text);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let has = |key: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting);
    for key in ["find-dialog", "find-input", "find-case", "find-word", "find-regex", "find-status", "find-head-0", "find-row-1", "find-row-3"] {
        assert!(has(key), "{key}");
    }
}
