//! The scenes of the Review sources and of the notes to the agent, drawn in process and read back from the elements: what a "Since" view says it is read against, the empty
//! state of "Nothing since …" and its way back to All changes, the capped snapshot's mark and the row of a file whose copy was not kept, the preview of notes to the agent in
//! both views (typed into an agent, copied where there is none, sent before), and the generated blocks of a Read page and of the Overview in the `next` view. Each scene is the
//! classic view's and the `next` view's twin; the model behind them is in `since_tests`, `tellnotes_tests` and `richview_tests`.

use super::fixture_commits::BIG_WORDS;
use super::tests::{runtime, scene};
use crate::state::Rundr;
use rune::{ElementInfo, Runtime, Tx};
use serde_json::{Value, json};

fn frames(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
}

/// The scene in a 1280 by 800 window with the app's own poll (the view's layout is fitted there), after a few frames.
fn shown(name: &str, sc: &str) -> Runtime<Rundr> {
    let mut rt = runtime(scene(name, sc), (1280.0, 800.0));
    rt.poll = Some(crate::poll);
    frames(&mut rt);
    rt
}

fn live(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements().into_iter().filter(|e| !e.exiting).collect()
}

/// The text of the one live element keyed `key`.
fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    let found: Vec<String> = live(rt).into_iter().filter(|e| e.key.as_deref() == Some(key)).filter_map(|e| e.text).collect();
    assert_eq!(found.len(), 1, "{key}: {found:?}");
    found.into_iter().next().unwrap()
}

/// The texts of every live element keyed `key`, in the order they are laid out.
fn texts_of(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    live(rt).into_iter().filter(|e| e.key.as_deref() == Some(key)).filter_map(|e| e.text).collect()
}

fn keyed(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    live(rt).into_iter().find(|e| e.key.as_deref() == Some(key))
}

fn run(rt: &mut Runtime<Rundr>, command: &str, args: Value) {
    rt.update(|s, tx: &mut Tx| {
        s.run(command, args, tx);
    });
    frames(rt);
}

#[test]
fn a_capped_snapshot_says_so_in_the_header_and_a_file_over_its_cap_is_a_row_that_says_no_copy_was_kept() {
    // (scene, the file's rows are keyed from, the note's key)
    for (sc, file, note) in [("since-capped", "f3", "f3.note"), ("next-since-capped", "df3", "df3.note")] {
        let mut rt = shown("since-capped", sc);
        let caveat = keyed(&rt, "caveat-snapshot").unwrap_or_else(|| panic!("{sc}: no caveat mark"));
        let words = caveat.label.unwrap_or_default();
        assert!(words.starts_with("Caveat: The snapshot is capped: 3 changed files past the 2000 the snapshot records"), "{sc}: {words}");
        assert!(words.contains("1 file over 512 KB") && words.contains("kept without a copy of its text"), "{sc}: {words}");
        // The file starts folded (a file whose diff is only "differs" has no lines); opened, it says why it has none.
        assert!(keyed(&rt, note).is_none(), "{sc}: folded, it has no note row yet");
        run(&mut rt, "change.move", json!({ "to": "bottom" }));
        run(&mut rt, "change.expand", Value::Null);
        let row = keyed(&rt, note).unwrap_or_else(|| panic!("{sc}: no note row after opening the file"));
        assert_eq!(row.role, "note", "{sc}");
        assert_eq!(row.label.as_deref(), Some(BIG_WORDS), "{sc}");
        assert!(BIG_WORDS.ends_with("no copy was kept"));
        assert!(live(&rt).iter().any(|e| e.path.contains(&format!("/{note}/")) && e.text.as_deref() == Some(BIG_WORDS)), "{sc}: the row's words are drawn");
        assert!(!live(&rt).iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with(&format!("{file}.h")))), "{sc}: and it has no lines");
    }
}

const WHERE: &str = "[rundr] 2 review notes on all changes: 1) src/review/parse.rs:10 (in pub fn read_header(text: &str) -> Option<Header>): ";

fn preview_texts(rt: &Runtime<Rundr>) -> (String, String, String) {
    (text_of(rt, "tell-goes"), text_of(rt, "tell-text"), text_of(rt, "tell-counts"))
}

#[test]
fn the_preview_of_notes_to_the_agent_shows_the_exact_text_first_and_says_where_it_goes_in_both_views() {
    for sc in ["tell-notes", "next-tell-notes"] {
        let rt = shown("tell-goes", sc);
        let (goes, text, counts) = preview_texts(&rt);
        assert_eq!(goes, "Typed into Claude Code, in the main tab. No Enter is pressed: you press it.", "{sc}");
        assert!(text.starts_with(WHERE), "{sc}: {text}");
        assert_eq!(counts, "2 notes in this message.", "{sc}");
        assert!(texts_of(&rt, "title").contains(&"Send notes to the agent?".to_owned()), "{sc}: the dialog's title");
        assert!(rt.state.tell.last("sp1").is_none(), "{sc}: the preview types nothing");
    }
}

#[test]
fn with_no_agent_the_preview_says_the_text_is_copied_instead_in_both_views() {
    for sc in ["tell-notes-none", "next-tell-notes-none"] {
        let rt = shown("tell-none", sc);
        let (goes, text, counts) = preview_texts(&rt);
        assert_eq!(goes, "This space runs no agent, so the text is copied instead.", "{sc}");
        assert!(text.starts_with(WHERE), "{sc}: {text}");
        assert_eq!(counts, "2 notes in this message.", "{sc}");
        assert!(rt.state.tell.last("sp1").is_none(), "{sc}");
    }
}

