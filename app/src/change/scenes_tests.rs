//! The scenes of the Review sources and of the notes to the agent, drawn in process and read back from the elements: what a "Since" view says it is read against, the empty
//! state of "Nothing since …" and its way back to All changes, the capped snapshot's mark and the row of a file whose copy was not kept, the preview of notes to the agent in
//! both views (typed into an agent, copied where there is none, sent before), and the generated blocks of a Read page and of the Overview in the `next` view. Each scene is the
//! classic view's and the `next` view's twin; the model behind them is in `since_tests`, `tellnotes_tests` and `richview_tests`.

use super::commits::Source;
use super::fixture_commits::BIG_WORDS;
use super::richview::{COULD_NOT, MAX_BLOCKS};
use super::tests::{runtime, scene};
use super::{Load, Panel};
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

/// A press in the middle of the element keyed `key`.
fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let r = keyed(rt, key).unwrap_or_else(|| panic!("no element {key:?}")).rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt);
}

fn run(rt: &mut Runtime<Rundr>, command: &str, args: Value) {
    rt.update(|s, tx: &mut Tx| {
        s.run(command, args, tx);
    });
    frames(rt);
}

#[test]
fn the_next_view_says_which_snapshot_a_since_view_is_read_against_and_when_it_was_taken() {
    for (sc, source, since) in [("next-since-stopped", "Since agent stopped", "since 14:02, when the agent stopped"), ("next-since-look", "Since my last look", "since 12:02, when you last looked")] {
        let rt = shown("since-says", sc);
        assert!(matches!(rt.state.changes["sp1"].source, Source::Since(_)), "{sc}");
        assert_eq!(text_of(&rt, "source-text"), source, "{sc}: the source control");
        assert_eq!(text_of(&rt, "change-since-text"), since, "{sc}: the sub-bar");
        assert!(keyed(&rt, "caveat-snapshot").is_none(), "{sc}: a snapshot that was not capped has no caveat");
    }
}

#[test]
fn the_source_of_a_since_view_is_whole_at_both_window_widths_and_clear_of_the_totals() {
    // "Since agent stopped" was cut to "Since agent s…" and its chevron sat on the totals: the control overflowed the 240 pt column it shared with them.
    for (sc, source) in [("next-since-stopped", "Since agent stopped"), ("next-since-look", "Since my last look")] {
        for size in [(1280.0, 800.0), (1000.0, 700.0)] {
            let mut rt = runtime(scene("since-whole", sc), size);
            rt.poll = Some(crate::poll);
            frames(&mut rt);
            let text = keyed(&rt, "source-text").unwrap_or_else(|| panic!("{sc} {size:?}: no source text"));
            let said = rune::text::measure(source, &[], opencode_ui::style::UI_MED, None).0;
            assert_eq!(text.text.as_deref(), Some(source));
            assert!(text.rect[2] >= said - 0.5, "{sc} {size:?}: the words are given {} pt and need {said}", text.rect[2]);
            let chevron = keyed(&rt, "source-chevron").expect("the chevron").rect;
            let totals = keyed(&rt, "chg-totals").expect("the totals").rect;
            assert!(chevron[0] + chevron[2] <= totals[0] && text.rect[0] + text.rect[2] <= chevron[0] + 0.5, "{sc} {size:?}: the chevron {chevron:?} is clear of the words and of the totals {totals:?}");
            let index = keyed(&rt, "chg-index").expect("the index").rect;
            assert!(index[0] + index[2] <= totals[0], "{sc} {size:?}: the totals follow the index in the diff's half");
        }
    }
}

#[test]
fn nothing_since_the_snapshot_says_since_when_and_its_action_goes_back_to_all_changes_in_both_views() {
    // (scene, the title's key, the detail's key, the action's key)
    for (sc, title, detail, action) in [("since-nothing", "title", "detail", "change-empty-all"), ("next-since-nothing", "state-title", "state-detail", "change-all")] {
        let mut rt = shown("since-nothing", sc);
        assert_eq!(rt.state.changes["sp1"].load, Load::Empty, "{sc}");
        let inside = |key: &str| -> String {
            let found: Vec<String> = live(&rt).into_iter().filter(|e| e.key.as_deref() == Some(key) && e.path.contains("/change-empty/")).filter_map(|e| e.text).collect();
            assert_eq!(found.len(), 1, "{sc}: {key}: {found:?}");
            found[0].clone()
        };
        assert_eq!(inside(title), "Nothing since 14:02, when the agent stopped", "{sc}");
        assert_eq!(inside(detail), "No file changed since the agent stopped. Edits show here as they are made.", "{sc}");
        if sc == "since-nothing" {
            assert_eq!(text_of(&rt, "change-since-text"), "since 14:02, when the agent stopped", "{sc}: the sub-bar says it too");
        }
        let button = keyed(&rt, action).unwrap_or_else(|| panic!("{sc}: no action {action:?}"));
        assert_eq!(button.role, "button", "{sc}");
        assert!(live(&rt).iter().any(|e| e.path.contains(&format!("/{action}/")) && e.text.as_deref() == Some("Show all changes")) || button.label.as_deref() == Some("Show all changes"), "{sc}: the action is named");
        // The action is the way back: All changes, with its rows, in place of the empty state.
        tap(&mut rt, action);
        let v = &rt.state.changes["sp1"];
        assert!(matches!(v.source, Source::All), "{sc}: back to All changes");
        assert_ne!(v.load, Load::Empty, "{sc}");
        assert!(keyed(&rt, action).is_none(), "{sc}: the empty state is gone");
    }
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

/// The agent each note of the view was sent to (`None`: not sent), in the order the notes list has them.
fn told(rt: &Runtime<Rundr>) -> Vec<Option<String>> {
    let v = &rt.state.changes["sp1"];
    v.listed_notes().into_iter().map(|n| v.notes.get(n).and_then(|note| note.told.as_ref().map(|t| t.agent.clone()))).collect()
}

#[test]
fn a_note_that_was_sent_says_when_and_to_which_agent_on_its_card_and_in_the_notes_list() {
    // Classic: the card and the open list both say it; next: the card says it in full, the list in two words.
    for (sc, marks) in [("tell-notes-sent", ["Sent to Claude Code <1m ago", "Sent to Claude Code <1m ago"]), ("next-tell-notes-sent", ["Sent to Claude Code <1m ago", "sent to agent"])] {
        let rt = shown("told-marks", sc);
        assert_eq!(told(&rt), [Some("Claude Code".to_owned()), None], "{sc}: only the first note was sent");
        assert_eq!(texts_of(&rt, "told"), marks, "{sc}");
        assert!(matches!(rt.state.changes["sp1"].panel, Panel::Notes { .. }), "{sc}: the list is open");
    }
    let rt = shown("told-card", "next-tell-notes-card");
    assert_eq!(told(&rt), [Some("Claude Code".to_owned()), None]);
    assert_eq!(texts_of(&rt, "told"), ["Sent to Claude Code <1m ago"], "the list is closed: only the sent note's card has the mark");
    assert!(matches!(rt.state.changes["sp1"].panel, Panel::None));
}

#[test]
fn when_every_note_was_sent_the_preview_offers_to_include_them_again_and_says_how_many() {
    let rt = shown("tell-again", "next-tell-notes-again");
    assert_eq!(told(&rt), [Some("Claude Code".to_owned()), Some("Claude Code".to_owned())]);
    assert!(texts_of(&rt, "title").contains(&"Send notes to the agent?".to_owned()), "the dialog's title");
    let (_, text, counts) = preview_texts(&rt);
    assert!(text.starts_with(WHERE), "{text}");
    assert_eq!(counts, "2 notes in this message.");
    assert!(keyed(&rt, "tell-again-box").is_some(), "the box that includes the sent ones is there");
    assert!(live(&rt).iter().any(|e| e.label.as_deref() == Some("Include the 2 notes already sent")), "and says how many are in it");
    assert_eq!(texts_of(&rt, "told"), ["Sent to Claude Code <1m ago", "Sent to Claude Code <1m ago"], "both cards under the preview carry their mark");
}

/// How many blocks of each kind the page holds: (drawn, notes saying one could not be, code blocks of those).
fn blocks(rt: &Runtime<Rundr>) -> (usize, usize, usize) {
    let els = live(rt);
    let key = |e: &ElementInfo| e.key.clone().unwrap_or_default();
    let drawn = els.iter().filter(|e| key(e).starts_with("ui-block-") && !key(e).ends_with("-note") && !key(e).ends_with("-source") && e.role == "group" && e.label.as_deref() == Some("Generated block")).count();
    let notes = els.iter().filter(|e| key(e).starts_with("ui-block-") && key(e).ends_with("-note")).count();
    let sources = els.iter().filter(|e| key(e).starts_with("ui-block-") && key(e).ends_with("-source")).count();
    (drawn, notes, sources)
}

#[test]
fn the_next_view_draws_a_pages_generated_blocks_as_cards_and_refuses_the_others_with_one_muted_line() {
    assert_eq!(blocks(&shown("next-rich-card", "next-read-rich-card")), (2, 0, 0), "a card of risks and a before and after");
    assert_eq!(blocks(&shown("next-rich-facts", "next-read-rich-facts")), (1, 0, 0));
    let bad = shown("next-rich-bad", "next-read-rich-bad");
    assert_eq!(blocks(&bad), (1, 2, 2), "two refused (the line and their code each), one drawn");
    let notes = texts_of(&bad, "ui-block-read-2-ui-0-note").into_iter().chain(texts_of(&bad, "ui-block-read-2-ui-1-note")).collect::<Vec<_>>();
    assert_eq!(notes, [COULD_NOT, COULD_NOT]);
    let many = shown("next-rich-many", "next-read-rich-many");
    assert_eq!(blocks(&many), (MAX_BLOCKS, 1, 1), "only the first four are drawn; the fifth is code under the line");
    assert_eq!(texts_of(&many, "ui-block-read-3-ui-4-note"), [COULD_NOT]);
    assert_eq!(blocks(&shown("next-rich-overview", "next-overview-rich")), (1, 0, 0), "the Overview's description draws a block too");
}

#[test]
fn the_next_views_source_picker_lists_both_since_sources_after_the_uncommitted_changes_each_with_the_time_of_its_snapshot() {
    let rt = shown("since-picker", "next-since-menu");
    let mut rows: Vec<(f32, String)> = live(&rt).into_iter().filter_map(|e| Some((e.rect[1], e.key?.strip_prefix("change-commits-option-")?.to_owned()))).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ids: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(ids, ["all", "worktree", "since-stopped", "since-look", "c3c3c3c", "b2b2b2b", "a1a1a1a"], "the two snapshot sources come before the commits");
    for (id, name, when) in [("since-stopped", "Since the agent last stopped", "since 14:02, when the agent stopped"), ("since-look", "Since my last look", "since 12:02, when you last looked")] {
        let inside = |key: &str| -> String {
            let found: Vec<String> = live(&rt).into_iter().filter(|e| e.key.as_deref() == Some(key) && e.path.contains(&format!("/change-commits-option-{id}/"))).filter_map(|e| e.text).collect();
            assert_eq!(found.len(), 1, "{id}: {key}: {found:?}");
            found[0].clone()
        };
        assert_eq!(inside("label"), name);
        assert_eq!(inside("detail"), when);
    }
}
