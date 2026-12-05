use crate::state::{Host, Rundr};
use rundr_explain::find::{self, Backend, Done, GrepMatch};
use rundr_feature_find_files::search::*;
use rune::{AppSpec, TextEdit, Tx};
use serde_json::Value;

thread_local! {
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("find-files");
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn state(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    rundr_settings::set_test_home(home);
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s
}

fn run(s: &mut Rundr, name: &str) -> Value {
    s.run_as(name, Value::Null, false, &mut Tx::default())
}

fn hit(path: &str, line: u32) -> GrepMatch {
    let word = 0..4;
    GrepMatch { path: path.to_owned(), line, col: 1, text: format!("line {line}"), spans: vec![word] }
}

#[test]
fn a_space_on_another_machine_is_refused_with_the_reason_and_nothing_runs() {
    let mut s = state("files-remote");
    assert!(run(&mut s, "files.search").get("error").is_none());
    assert_eq!(s.toolbox.find.run, Run::Refused(rundr_feature_files::REMOTE.to_owned()));
    s.toolbox.find.query = TextEdit::new("needle");
    restart(&mut s);
    assert_eq!(s.toolbox.find.run, Run::Refused(rundr_feature_files::REMOTE.to_owned()), "typing does not start a search");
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
    assert_eq!(s.toolbox.find.status(), "6 matches in 3 files");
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
    assert!(s.toolbox.find.status().starts_with("No match for \u{201c}zq\u{201d} in "), "{}", s.toolbox.find.status());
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
fn the_switch_chords_have_a_modifier_that_types_nothing_and_are_bound_to_nothing_in_either_key_file() {
    let files: [(&str, &str); 2] = [("keys.json", include_str!("../../assets/keys.json")), ("keys.macos.json", include_str!("../../assets/keys.macos.json"))];
    for mac in [false, true] {
        for letter in ['c', 'w', 'r'] {
            let text = switch_chord(letter, mac);
            assert!(text.starts_with(if mac { "cmd-alt-" } else { "ctrl-alt-" }), "{text}: Ctrl or Cmd with Alt, never Alt or Option alone");
            let ours = rundr_settings::keys::chord_of(&text).unwrap().label();
            for (name, file) in files {
                let bound: Value = serde_json::from_str(file).unwrap();
                for (section, keys) in bound.as_object().unwrap() {
                    for key in keys.as_object().unwrap().keys() {
                        assert!(rundr_settings::keys::chord_of(key).map(|c| c.label()).as_ref() != Ok(&ours), "{text} is bound in {name} ({section}: {key})");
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

