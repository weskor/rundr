//! What kind of file each changed file is, in the Change view: hiding test files (by key, menu, command and the setting, the bar at the end, search and motions that
//! skip what is hidden, jumps that show it for a visit, totals that do not move and the mark that says so), the breakdown by kind in the Overview and the closing
//! summary, the tree's kind chips and the person's own rules. The change is the kinds fixture (`fixture_commits::loaded_kinds`): two source files, two test
//! files, a lockfile and a minified file (generated), a doc, two config files.

use super::fixture_commits;
use super::keys::Act;
use super::options::Opt;
use super::rows::Row;
use super::tests::{press, restart, runtime, scene};
use super::tree::Scope;
use super::*;
use crate::settings::Settings;
use crate::state::Rundr;
use rune::{Runtime, Tx};
use rundr_explain::kinds::{Kind, KindRule};
use serde_json::json;

fn explain() -> std::path::PathBuf {
    crate::settings::home_dir().join("explain")
}

/// A window over the kinds fixture, with test files hidden or not as the setting says.
fn window(name: &str, hide: bool) -> Rundr {
    let mut s = scene(name, "change-review");
    s.settings.change_hide_tests = hide;
    let mut v = s.change_fresh_view(1);
    v.fill(fixture_commits::loaded_kinds(&explain()), None);
    v.commits = fixture_commits::kinds_commits();
    s.changes.insert("sp1".into(), v);
    s
}

fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

fn files_in_rows(v: &ChangeView) -> Vec<String> {
    v.rows.iter().filter(|r| matches!(r, Row::File(_))).map(|r| v.diff.files()[r.file()].path().to_owned()).collect()
}

const TESTS: [&str; 2] = ["tests/head_test.rs", "tests/util_test.rs"];

fn frames(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn every_changed_file_has_one_kind_and_the_counts_by_kind_are_the_fixture_s() {
    let s = window("kinds-counts", false);
    let v = view(&s);
    let kind = |p: &str| v.kind_of(p);
    assert_eq!((kind("src/head.rs"), kind("src/util.rs")), (Kind::Source, Kind::Source));
    assert_eq!((kind(TESTS[0]), kind(TESTS[1])), (Kind::Tests, Kind::Tests));
    assert_eq!((kind("Cargo.lock"), kind("dist/app.min.js")), (Kind::Generated, Kind::Generated));
    assert_eq!(kind("docs/header.md"), Kind::Docs);
    assert_eq!((kind("Cargo.toml"), kind(".github/workflows/ci.yml")), (Kind::Config, Kind::Config));
    assert_eq!(v.kind_counts(), [2, 2, 2, 1, 2]);
    assert_eq!(v.kinds().len(), 9);
}

#[test]
fn the_persons_own_rules_come_first_and_a_change_of_them_works_the_kinds_out_again() {
    let mut s = window("kinds-rules", false);
    s.settings.change_kinds = vec![KindRule { glob: "docs/".into(), kind: Kind::Tests }, KindRule { glob: "*.toml".into(), kind: Kind::Source }];
    s.change_apply_options();
    let v = view(&s);
    assert_eq!((v.kind_of("docs/header.md"), v.kind_of("Cargo.toml")), (Kind::Tests, Kind::Source));
    assert_eq!(v.kind_counts(), [3, 3, 2, 0, 1]);
    // The rule is in settings.json's words, and a new view has it.
    let text = Settings { change_kinds: s.settings.change_kinds.clone(), ..Default::default() }.text();
    assert!(text.contains(r#""glob": "docs/""#) && text.contains(r#""kind": "tests""#), "{text}");
    assert_eq!(Settings::parse(&text).unwrap().change_kinds, s.settings.change_kinds);
    assert_eq!(*s.change_fresh_view(9).kind_rules, s.settings.change_kinds);
    // A kind that is not one is an error in the file, not a silent source.
    assert!(Settings::parse(r#"{"change_kinds": [{"glob": "a", "kind": "other"}]}"#).is_err());
    assert!(Settings::parse(r#"{"change_kinds": [{"glob": "  ", "kind": "docs"}]}"#).unwrap().change_kinds.is_empty());
}

#[test]
fn space_h_the_menu_item_and_the_command_hide_test_files_and_the_setting_is_remembered() {
    let mut s = window("kinds-toggle", false);
    let mut tx = Tx::default();
    assert_eq!(files_in_rows(view(&s)).len(), 9);
    // The key.
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "h", &mut tx));
    assert!(s.settings.change_hide_tests && view(&s).hide_tests);
    assert!(!files_in_rows(view(&s)).iter().any(|p| TESTS.contains(&p.as_str())), "{:?}", files_in_rows(view(&s)));
    // Remembered: the file says so, and a restarted window reads it.
    let path = crate::settings::file("settings.json");
    assert!(Settings::load(&path).unwrap().change_hide_tests);
    assert!(restart("kinds-toggle").settings.change_hide_tests);
    // The menu's pick is the same path (and the item says the key).
    s.change_pick_option(Opt::HideTests, None, &mut tx);
    assert!(!s.settings.change_hide_tests && files_in_rows(view(&s)).len() == 9);
    // The command, with its values.
    assert_eq!(s.run_as("change.option", json!({ "name": "tests", "value": "on" }), false, &mut tx)["ok"], true);
    assert!(s.settings.change_hide_tests);
    assert!(s.run_as("change.option", json!({ "name": "tests", "value": "sideways" }), false, &mut tx)["error"].is_string());
    s.run_as("change.option", json!({ "name": "tests" }), false, &mut tx);
    assert!(!s.settings.change_hide_tests, "toggle is the default");
    // The palette lists it, and the keys help.
    assert!(crate::commands::palette_entries().iter().any(|(name, command)| name == "Toggle hide test files" && command == "change.option:tests"));
    assert!(super::keys::listing().iter().any(|(keys, about)| keys == "space h" && about.starts_with("Hide the test files")));
}

#[test]
fn the_diff_options_menu_lists_hide_test_files_with_its_key_and_its_state() {
    let mut s = window("kinds-menu", true);
    s.change_options_open = true;
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    let item = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("change-options-menu-item1")).expect("the item");
    assert_eq!(item.label.as_deref(), Some("Hide test files"), "second, after Hide whitespace changes");
    assert!(rt.elements().iter().any(|e| e.path.contains("change-options-menu-item1") && e.text.as_deref() == Some("space h")), "its key is the item's shortcut");
}

#[test]
fn hidden_test_files_have_no_rows_and_a_bar_at_the_end_says_how_many_and_enter_on_it_shows_them() {
    let mut s = window("kinds-bar", true);
    let mut tx = Tx::default();
    let v = view(&s);
    assert_eq!(files_in_rows(v).len(), 7);
    assert_eq!(v.rows.last().copied(), Some(Row::HiddenTests { n: 2 }));
    assert_eq!(v.text_of(Row::HiddenTests { n: 2 }), "2 test files hidden \u{b7} show");
    assert_eq!(super::kinds::bar_text(1), "1 test file hidden \u{b7} show");
    // `G` goes to it (the last row) and Enter turns the option off.
    let last = v.rows.len() - 1;
    s.changes.get_mut("sp1").unwrap().cursor = last;
    assert!(s.change_key(&rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() }, &mut tx));
    assert!(!s.settings.change_hide_tests && !view(&s).hide_tests, "the setting is the way back");
    assert_eq!(files_in_rows(view(&s)).len(), 9);
    assert!(!view(&s).rows.iter().any(|r| matches!(r, Row::HiddenTests { .. })), "no bar while none are hidden");
    // A press on it does the same.
    s.change_pick_option(Opt::HideTests, Some("on"), &mut tx);
    let at = view(&s).rows.len() - 1;
    s.change_press(at, &mut tx);
    assert!(!s.settings.change_hide_tests);
    // The bar is drawn, with its words, at the end of the buffer.
    s.change_pick_option(Opt::HideTests, Some("on"), &mut tx);
    let mut rt = runtime(s, (1280.0, 800.0));
    s_scroll_to_end(&mut rt);
    let words: Vec<String> = rt.elements().iter().filter(|e| e.path.contains("hidden-tests")).filter_map(|e| e.text.clone()).collect();
    assert!(words.iter().any(|t| t == "2 test files hidden \u{b7} show"), "{words:?}");
}

/// The rows to the end of the list are built.
fn s_scroll_to_end(rt: &mut Runtime<Rundr>) {
    let mut tx = Tx::default();
    rt.state.run_as("change.move", json!({ "to": "bottom" }), false, &mut tx);
    frames(rt);
}

#[test]
fn search_and_the_motions_skip_the_hidden_files_and_a_search_for_their_text_finds_nothing() {
    let mut s = window("kinds-search", false);
    let mut tx = Tx::default();
    // The text of a test only: found while they are listed, not while they are hidden.
    assert!(s.changes.get_mut("sp1").unwrap().search_commit("it_shouts_again", &mut tx).is_none());
    s.change_pick_option(Opt::HideTests, Some("on"), &mut tx);
    let said = s.changes.get_mut("sp1").unwrap().search_commit("it_shouts_again", &mut tx);
    assert_eq!(said.as_deref(), Some("No match for \u{201c}it_shouts_again\u{201d}"));
    // `]` visits the files in rows and never one that is hidden.
    let v = s.changes.get_mut("sp1").unwrap();
    v.cursor = 0;
    let mut seen = vec![v.diff.files()[v.rows[0].file()].path().to_owned()];
    for _ in 0..12 {
        let Some(to) = v.motion(Act::NextFile) else { break };
        if to == v.cursor {
            break;
        }
        v.cursor = to;
        seen.push(v.diff.files()[v.rows[to].file()].path().to_owned());
    }
    assert_eq!(seen, files_in_rows(view(&s)));
    assert!(!seen.iter().any(|p| TESTS.contains(&p.as_str())));
}

#[test]
fn a_jump_that_targets_a_hidden_file_shows_it_for_that_visit_and_it_hides_again_when_the_cursor_leaves() {
    let mut s = window("kinds-jump", true);
    let mut tx = Tx::default();
    let f = view(&s).diff.file_index(TESTS[1]).unwrap();
    // The tree's All scope, a note, a step and the file jump all end in `goto_file` or `goto`; both show the file.
    assert!(s.changes.get_mut("sp1").unwrap().goto_file(f, &mut tx));
    let v = view(&s);
    assert!(files_in_rows(v).contains(&TESTS[1].to_owned()), "listed for the visit");
    assert!(!files_in_rows(v).contains(&TESTS[0].to_owned()), "the other is still hidden");
    assert_eq!(v.rows.last().copied(), Some(Row::HiddenTests { n: 1 }), "and the bar counts what is still hidden");
    assert_eq!(v.rows[v.cursor], Row::File(f as u32));
    // Walking down through its lines is still in the file; past its last line the bar is next, and the file goes.
    let v = s.changes.get_mut("sp1").unwrap();
    for _ in 0..40 {
        let to = v.motion(Act::Down).unwrap();
        v.move_to(to, &mut tx);
        if !files_in_rows(v).contains(&TESTS[1].to_owned()) {
            break;
        }
    }
    assert!(!files_in_rows(v).contains(&TESTS[1].to_owned()), "hidden again once the cursor left it");
    assert_eq!(v.rows.last().copied(), Some(Row::HiddenTests { n: 2 }));
    // A line of it (a note's jump) shows it too.
    let (f, h) = (view(&s).diff.file_index(TESTS[0]).unwrap(), 0);
    assert!(s.changes.get_mut("sp1").unwrap().goto(f, h, Some(2), &mut tx));
    let v = view(&s);
    assert!(files_in_rows(v).contains(&TESTS[0].to_owned()) && matches!(v.rows[v.cursor], Row::Line { .. }));
}

#[test]
fn hiding_is_not_reading_so_every_total_is_what_it_was_and_the_figure_says_how_many_are_still_counted() {
    let mut s = window("kinds-totals", false);
    let before = (view(&s).total(), view(&s).cover.summary().clone(), view(&s).breakdown());
    let mut tx = Tx::default();
    s.change_pick_option(Opt::HideTests, Some("on"), &mut tx);
    let v = view(&s);
    assert_eq!((v.total(), v.cover.summary().clone(), v.breakdown()), before, "the figures, the files' and the breakdown are the same");
    assert_eq!(v.hidden_count(), 2);
    // The header's figure carries the shared caveat mark.
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    let mark = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("caveat-hidden-tests")).expect("the mark");
    assert_eq!(mark.help.as_deref(), Some("2 test files hidden, still counted"));
    assert_eq!(mark.label.as_deref(), Some("Caveat: 2 test files hidden, still counted"));
    // Nothing hidden is ever read by looking: only what is in the rows can be.
    let mut s = rt.state;
    s.change_pick_option(Opt::HideTests, Some("off"), &mut tx);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("caveat-hidden-tests")), "no mark while none are hidden");
}

#[test]
fn the_breakdown_counts_files_lines_and_lines_seen_by_kind_with_a_total_that_is_the_headers_figure() {
    let mut s = window("kinds-grid", false);
    // The first hunks of head.rs, head_test.rs and app.min.js are read by the scene's rule; do the same here.
    let (index, kinds) = {
        let v = view(&s);
        (v.index.clone().unwrap(), v.kinds())
    };
    assert_eq!(kinds.len(), index.files.len());
    for path in ["src/head.rs", "tests/head_test.rs", "dist/app.min.js"] {
        let file = index.files.iter().find(|f| f.path == path).unwrap();
        let lines: Vec<u32> = file.hunks[0].lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect();
        view(&s).cover.mark_seen(&index, file, &file.hunks[0], &lines, 1.0);
    }
    let b = view(&s).breakdown();
    let row = |k: Kind| b.rows.iter().find(|(kind, _)| *kind == k).map(|(_, t)| (t.files, t.additions, t.deletions, t.seen, t.total)).unwrap();
    assert_eq!(row(Kind::Source), (2, 6, 2, 6, 8));
    assert_eq!(row(Kind::Tests), (2, 17, 0, 6, 17));
    assert_eq!(row(Kind::Generated), (2, 3, 1, 2, 2), "the lockfile has 2 changed lines that are in no total; the minified file's are");
    assert_eq!(row(Kind::Docs), (1, 3, 0, 0, 3));
    assert_eq!(row(Kind::Config), (2, 9, 1, 0, 10));
    let t = view(&s).total();
    assert_eq!((b.total.seen, b.total.total), (t.lines_seen, t.lines_total));
    assert_eq!((b.total.files, b.total.additions, b.total.deletions), (9, 38, 4));
    // In the Overview, under the commits.
    s.changes.get_mut("sp1").unwrap().mode = Mode::Overview;
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    let texts = |rt: &Runtime<Rundr>, row: &str| -> Vec<String> {
        let prefix = format!("overview-kinds-grid-{row}");
        ["files", "adds", "dels", "seen"].iter().map(|cell| rt.elements().iter().find(|e| e.path.contains(&prefix) && e.path.contains(&format!("{cell}/")) && e.text.is_some()).and_then(|e| e.text.clone()).unwrap_or_default()).collect()
    };
    assert_eq!(texts(&rt, "tests"), ["2", "+17", "\u{2212}0", "6 of 17"]);
    assert_eq!(texts(&rt, "total"), ["9", "+38", "\u{2212}4", "14 of 40"]);
    assert_eq!(texts(&rt, "generated"), ["2", "+3", "\u{2212}1", "2 of 2"]);
    let help = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("overview-kinds-grid")).and_then(|e| e.help);
    assert!(help.as_deref().is_some_and(|h| h.contains("Lockfiles are outside every total") && h.contains("every other generated file counts")), "the tooltip tells what is counted: {help:?}");
}

#[test]
fn the_closing_summary_has_the_same_grid() {
    let mut s = window("kinds-summary", false);
    let mut tx = Tx::default();
    s.change_open_summary("sp1", &mut tx);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("summary-kinds-grid")), "the grid is in the summary");
    assert!(rt.elements().iter().any(|e| e.path.contains("summary-kinds-grid-total")));
}

#[test]
fn the_trees_chips_count_the_kinds_filter_the_tree_only_and_tests_are_dimmed_while_they_are_hidden() {
    let mut s = window("kinds-chips", false);
    let mut tx = Tx::default();
    s.ui.tree_width = 264.0;
    let rows_before = view(&s).rows.clone();
    // The tree has the chips with their counts.
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    let chip = |rt: &Runtime<Rundr>, k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.label.unwrap_or_default());
    assert_eq!(chip(&rt, "kind-chip-all").as_deref(), Some("All, 9"));
    assert_eq!(chip(&rt, "kind-chip-tests").as_deref(), Some("Tests, 2"));
    assert_eq!(chip(&rt, "kind-chip-generated").as_deref(), Some("Generated, 2"));
    assert_eq!(chip(&rt, "kind-chip-docs").as_deref(), Some("Docs, 1"));
    let mut s = rt.state;
    // Choosing a kind narrows the tree, not the diff.
    s.change_tree_kind(Some(Kind::Generated), &mut tx);
    let v = view(&s);
    assert_eq!(v.tree_matches(), 2);
    assert_eq!(v.rows, rows_before, "the diff keeps every file");
    // A press on the chosen chip lets go of it.
    s.change_tree_kind(None, &mut tx);
    assert_eq!(view(&s).tree_matches(), 9);
    // Hidden, the files are not in the tree and the Tests chip is off.
    s.change_pick_option(Opt::HideTests, Some("on"), &mut tx);
    assert_eq!(view(&s).tree_matches(), 7);
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt);
    let tests = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("kind-chip-tests")).expect("the chip");
    assert!(!tests.focusable, "and does nothing");
    assert_eq!(tests.help.as_deref(), Some("Test files are hidden: turn off Hide test files (space h) to list them"));
    // The All scope lists the repository, test files included, so a jump can target one.
    let mut s = rt.state;
    s.change_tree_scope(Scope::All, &mut tx);
    assert!(view(&s).tree.model.contains(TESTS[0]));
}

#[test]
fn generated_files_are_dimmed_in_the_tree_like_lockfiles_and_only_lockfiles_are_out_of_the_totals() {
    let s = window("kinds-dim", false);
    let v = view(&s);
    let dim = |p: &str| v.tree.model.get(p).and_then(|n| n.data.as_ref()).map(|e| e.dimmed);
    assert_eq!(dim("dist/app.min.js"), Some(true), "generated: dimmed");
    assert_eq!(dim("Cargo.lock"), Some(true));
    assert_eq!(dim("src/head.rs"), Some(false));
    // The totals: the lockfile has no line that counts, the minified file has its two.
    let sum = v.cover.summary();
    assert_eq!(sum.files.get("Cargo.lock").map_or(0, |t| t.lines_total), 0);
    assert_eq!(sum.files["dist/app.min.js"].lines_total, 2);
}
