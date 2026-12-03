//! The scenes of the tools (`tools-*`), drawn in process at 1280 by 800 with the app's own poll and read back from the elements: the frame recorder and its scrubber, the two
//! kinds of tip card, every state of the "Search in files" dialog (its preset's width, what its status line says, its rows) and every state of the dictation mic. The tools'
//! models are in their own tests (`rewind`, `tips`, `find_files`, `dictation`); these hold what a person sees in each state.

use crate::settings;
use crate::state::{Host, Rundr};
use rune::{AppSpec, ElementInfo, Env, Runtime, Tx};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// The scene drawn with the app's own poll, over a folder of its own for what the window writes.
fn window(scene: &str) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("tools-scene-{scene}"));
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    rt.poll = Some(crate::poll);
    frames(&mut rt, 8);
    (rt, home)
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    rt.invalidate();
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn live(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements().into_iter().filter(|e| !e.exiting).collect()
}

fn keyed(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    live(rt).into_iter().find(|e| e.key.as_deref() == Some(key))
}

/// The text of the one live element keyed `key`.
fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    let found: Vec<String> = live(rt).into_iter().filter(|e| e.key.as_deref() == Some(key)).filter_map(|e| e.text).collect();
    assert_eq!(found.len(), 1, "{key}: {found:?}");
    found.into_iter().next().unwrap()
}

fn texts_of(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    live(rt).into_iter().filter(|e| e.key.as_deref() == Some(key)).filter_map(|e| e.text).collect()
}

#[test]
fn the_rewind_scene_is_recording_from_its_first_frames_and_its_chord_freezes_the_window_under_the_scrubber() {
    let (mut rt, _home) = window("tools-rewind");
    assert!(rt.state.settings.dev_rewind, "the scene turns Frame rewind on");
    assert!(rt.rewind().is_some(), "the poll attached the recorder");
    frames(&mut rt, 30);
    assert!(rt.state.toolbox.rewind.frames() > 10, "{} frames held", rt.state.toolbox.rewind.frames());
    assert!(!rt.state.toolbox.rewind.scrubbing() && keyed(&rt, "rewind-bar").is_none(), "nothing is over the window until the chord");
    rt.update(|s, tx: &mut Tx| {
        s.run("app.rewind", serde_json::Value::Null, tx);
    });
    frames(&mut rt, 8);
    assert!(rt.state.toolbox.rewind.scrubbing());
    for key in ["rewind-bar", "rewind-save"] {
        assert!(keyed(&rt, key).is_some(), "{key} is over the frozen window");
    }
}

#[test]
fn a_tip_card_names_its_feature_the_key_as_bound_and_a_button_where_it_has_one_and_always_the_way_to_turn_tips_off() {
    let (rt, _home) = window("tools-tip");
    assert_eq!(text_of(&rt, "toast-title"), "Search in files");
    assert_eq!(text_of(&rt, "toast-description"), "Ctrl+Shift+G searches every file of the space: results by file, with the line, case, whole-word and regular-expression switches.");
    let words = |rt: &Runtime<Rundr>| live(rt).into_iter().filter_map(|e| e.text).collect::<Vec<_>>();
    assert!(words(&rt).contains(&"Search".to_owned()), "the tip's own button");
    assert!(words(&rt).contains(&"Don't show tips".to_owned()));
    let (plain, _home) = window("tools-tip-plain");
    assert_eq!(text_of(&plain, "toast-title"), "Right-click a space");
    assert_eq!(text_of(&plain, "toast-description"), "Its menu opens the folder in your editor or the Files pane, makes a worktree, renames or closes the space.");
    assert!(!words(&plain).contains(&"Search".to_owned()), "this tip has no button of its own");
    assert!(words(&plain).contains(&"Don't show tips".to_owned()));
}

/// The dialog's rows: (heads, matches): the keys `find-head-<n>` and `find-row-<n>`.
fn rows(rt: &Runtime<Rundr>) -> (usize, usize) {
    let numbered = |prefix: &str| live(rt).iter().filter(|e| e.key.as_deref().and_then(|k| k.strip_prefix(prefix)).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).count();
    (numbered("find-head-"), numbered("find-row-"))
}

#[test]
fn the_search_dialog_is_a_large_dialog_with_the_three_switches_each_naming_its_chord() {
    let (rt, _home) = window("tools-find");
    let dialog = keyed(&rt, "find-dialog").expect("the dialog");
    assert_eq!((dialog.role, dialog.label.as_deref()), ("dialog", Some("Search in files")));
    assert_eq!(dialog.rect[2], opencode_ui::dialog::DialogSize::Large.width(1280.0), "the preset's width, not its own");
    for (key, name) in [("find-case", "Match case"), ("find-word", "Whole words"), ("find-regex", "Regular expression")] {
        let switch = keyed(&rt, key).unwrap_or_else(|| panic!("no switch {key}"));
        assert_eq!((switch.role, switch.label.as_deref()), ("button", Some(name)));
    }
    assert!(!rt.state.toolbox.find.case && !rt.state.toolbox.find.word && !rt.state.toolbox.find.regex, "none is on");
}

#[test]
fn finished_matches_are_grouped_by_file_ranked_and_say_which_engine_found_them() {
    for (sc, engine) in [("tools-find", "ripgrep"), ("tools-find-builtin", "built-in search")] {
        let (rt, _home) = window(sc);
        assert_eq!(text_of(&rt, "find-status-text"), format!("6 matches in 5 files \u{b7} {engine}"), "{sc}");
        assert_eq!(rows(&rt), (5, 6), "{sc}: five files, six matches");
        let names: Vec<String> = live(&rt).into_iter().filter(|e| e.key.as_deref() == Some("name") && e.path.contains("/find-dialog/")).filter_map(|e| e.text).collect();
        assert_eq!(names[0], "notes.md", "{sc}: the file named for the query is first (the dialog's own names: the sidebar's rows have a `name` too)");
        assert!(keyed(&rt, "find-empty").is_none() && keyed(&rt, "find-searching").is_none(), "{sc}");
    }
    let (rt, _home) = window("tools-find-builtin");
    let find = &rt.state.toolbox.find;
    assert!(find.case && find.word && !find.regex, "this scene has two switches on");
}

#[test]
fn an_empty_query_says_how_much_to_type_and_lists_nothing() {
    let (rt, _home) = window("tools-find-empty");
    assert_eq!(text_of(&rt, "find-status-text"), "Type at least 2 characters to search rundr-demo.");
    assert_eq!(rows(&rt), (0, 0));
    assert!(keyed(&rt, "find-list").is_none() && keyed(&rt, "find-empty").is_none(), "no list and no 'nothing found' yet");
}

#[test]
fn a_search_that_runs_shows_the_matches_so_far_and_a_spinner_and_cuts_a_far_match_at_the_front() {
    let (rt, _home) = window("tools-find-searching");
    assert_eq!(text_of(&rt, "find-status-text"), "Searching\u{2026} 2 matches in 2 files");
    assert_eq!(rows(&rt), (2, 2));
    assert!(texts_of(&rt, "text")[0].starts_with('\u{2026}'), "{:?}: a match far along its line is brought into view", texts_of(&rt, "text"));
    assert!(keyed(&rt, "find-searching").is_none(), "with matches in, the spinner row is not needed");
}

#[test]
fn a_search_that_found_nothing_says_so_and_one_that_hit_its_limit_says_to_narrow_the_query() {
    let (none, _home) = window("tools-find-none");
    assert_eq!(text_of(&none, "find-status-text"), "No match \u{b7} ripgrep");
    assert_eq!(text_of(&none, "empty-text"), "Nothing found.");
    assert_eq!(rows(&none), (0, 0));
    let (cut, _home) = window("tools-find-cut");
    assert_eq!(text_of(&cut, "find-status-text"), "The first 6 matches, in 5 files: the search stopped there. Narrow the query. \u{b7} ripgrep");
    assert_eq!(rows(&cut), (5, 6), "what it found is still listed");
}

#[test]
fn a_pattern_that_is_no_regular_expression_fails_in_the_engines_words_and_a_remote_space_says_why_it_has_no_search() {
    let (failed, _home) = window("tools-find-failed");
    assert_eq!(text_of(&failed, "find-status-text"), "unclosed group");
    assert!(failed.state.toolbox.find.regex, "with the regular-expression switch on");
    assert_eq!(rows(&failed), (0, 0));
    let (remote, _home) = window("tools-find-remote");
    assert_eq!(text_of(&remote, "find-status-text"), "Files are read on this computer only");
    assert_eq!(rows(&remote), (0, 0));
}

#[test]
fn the_mic_says_what_dictation_is_doing_in_each_state_and_is_not_there_where_hex_is_missing() {
    let (idle, _home) = window("tools-dictation-idle");
    let mic = keyed(&idle, "dictate-mic").expect("the mic");
    assert_eq!((mic.role, mic.label.as_deref()), ("button", Some("Dictate")));
    assert!(keyed(&idle, "dictate-status").is_none(), "nothing to say while idle");
    let (listening, _home) = window("tools-dictation-listening");
    assert_eq!(text_of(&listening, "dictate-status"), "Listening\u{2026}");
    assert_eq!(keyed(&listening, "dictate-mic").and_then(|e| e.label), Some("Stop dictating".to_owned()), "the same button stops it");
    let (working, _home) = window("tools-dictation-transcribing");
    assert_eq!(text_of(&working, "dictate-status"), "Transcribing\u{2026}");
    assert_eq!(keyed(&working, "dictate-mic").map(|e| e.role), Some("group"), "a spinner stands where the button was: there is nothing to press");
    let (failed, _home) = window("tools-dictation-failed");
    assert_eq!(text_of(&failed, "dictate-status"), "Hex isn't running");
    assert_eq!(keyed(&failed, "dictate-mic").and_then(|e| e.label), Some("Dictate".to_owned()), "and it can be tried again");
    let (missing, _home) = window("tools-dictation-missing");
    assert!(missing.state.settings.dictation, "dictation is on");
    assert!(keyed(&missing, "dictate").is_none() && keyed(&missing, "dictate-mic").is_none(), "but with no Hex on this computer there is no mic");
}

#[test]
fn every_hit_of_a_find_scene_has_the_query_in_it_where_the_span_says() {
    // The fixture showed the query "notes" over lines that said "comments" and "path".
    for scene in ["tools-find", "tools-find-builtin", "tools-find-searching", "tools-find-cut"] {
        let (rt, _home) = window(scene);
        let find = &rt.state.toolbox.find;
        assert!(!find.hits.is_empty(), "{scene}");
        for m in &find.hits {
            let lit: Vec<&str> = m.spans.iter().map(|r| &m.text[r.clone()]).collect();
            assert!(!lit.is_empty() && lit.iter().all(|w| w.eq_ignore_ascii_case(&find.query.text)), "{scene}: {}:{} lights {lit:?} for {:?}", m.path, m.line, find.query.text);
        }
    }
}
