//! The scenes of the Review sources and of the notes to the agent, drawn in process and read back from the elements: what a "Since" view says it is read against, the empty
//! state of "Nothing since …" and its way back to All changes, the capped snapshot's mark and the row of a file whose copy was not kept, and the generated blocks of a Read page and of the
//! Overview in the Changes view. The model behind them is in `since_tests`, `tellnotes_tests` and `richview_tests`.

use rundr_change::fixture_commits::BIG_WORDS;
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
    // The scene, the key the file's rows start with, and the key of the note row.
    let (sc, file, note) = ("since-capped", "df3", "df3.note");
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

