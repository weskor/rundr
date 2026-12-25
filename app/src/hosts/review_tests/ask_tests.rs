//! Asking the agent about lines, in process: what the message says (path, lines, side, source, the question, cleaned and cut), which agent it goes to
//! (one, several, none), what is typed (plain text, never an Enter unless the setting says so and there is a question, never held to the watcher's
//! minute, never over what the person is typing), the toast and its button, the picker's keys, the prompt's keyboard (it has it while open, the view has
//! it again after), the composer's button, the Read layout's lines and its step questions under the same rule.

use rundr_change::Mode;
use rune::Tx;
use crate::state::Rundr;
use rundr_feature_walkthrough::traits::*;
use rundr_feature_review::traits::*;
use rundr_automations::ask::Ask;
use rundr_change::commits::Source;
use rundr_change::note::Target;
use rundr_change::rows::Row;
use rundr_change::select::Selection;
use crate::change::tests::{press, runtime, scene};
use crate::change::ChangeView;
use rundr_automations::ask::{About, Agent, Choice, Side, choose};
use crate::requests::send_support::{idle_agent, typed_text};
use crate::toasts::ToastView;
use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime, TextEdit};
use rundr_core::layout::{Axis, Node};
use rundr_core::model::{Tab, pane};

fn review(name: &str) -> Rundr {
    scene(name, "change-review")
}

/// Terminal `address` runs `program` ("Claude Code", "Codex"), as the core's listing says: a known agent program.
fn agent(s: &mut Rundr, address: &str, program: &str) {
    idle_agent(s, address, program);
}

fn shell(s: &mut Rundr, address: &str) {
    s.known.live.insert(address.to_owned(), rundr_core::terminal::TerminalRecord { title: address.into(), program: rundr_core::programs::Program { name: "zsh".into(), key: "zsh".into(), shell: true, ..Default::default() }, ..Default::default() });
}

fn view(s: &Rundr) -> &ChangeView {
    &s.changes["sp1"]
}

fn view_mut(s: &mut Rundr) -> &mut ChangeView {
    s.changes.get_mut("sp1").unwrap()
}

/// The cursor on line `i` of the first hunk of `parse.rs`.
fn cursor_on(s: &mut Rundr, i: u32) {
    let v = view_mut(s);
    v.nav.cursor = v.body.rows.iter().position(|r| *r == Row::Line { f: 0, h: 0, i }).unwrap();
}

/// Lines `from` to `to` of the first hunk of `parse.rs` selected, the cursor on the last.
fn select(s: &mut Rundr, from: u32, to: u32) {
    cursor_on(s, to);
    view_mut(s).writing.selection = Some(Selection { f: 0, h: 0, anchor: from, head: to });
}

/// What was last typed for the space, as text, once the sends have settled (a send is typed after its second look at the screen).
fn typed(s: &mut Rundr) -> Option<String> {
    typed_text(s, "sp1")
}

fn toasts(s: &mut Rundr) -> Vec<ToastView> {
    s.pump_toasts(&mut Tx::default());
    s.shown_toasts()
}

fn titles(s: &mut Rundr) -> Vec<String> {
    toasts(s).into_iter().map(|t| t.title).collect()
}

fn about(path: &str, start: u32, end: u32, side: Side, source: &str) -> About {
    About { path: path.to_owned(), start, end, side, source: source.to_owned() }
}

const FIRST: &str = "[rundr] src/review/parse.rs:10-11 (new side, all changes): ";

// ---- the message -------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_message_names_the_lines_the_side_and_the_source_and_is_a_reference_with_no_code() {
    let all = about("src/a.rs", 12, 14, Side::New, "all changes");
    assert_eq!(all.message("Why?"), "[rundr] src/a.rs:12-14 (new side, all changes): Why?");
    assert_eq!(about("src/a.rs", 12, 12, Side::New, "all changes").message("Why?"), "[rundr] src/a.rs:12 (new side, all changes): Why?", "one line is `path:n`, not `path:n-n`");
    assert_eq!(about("src/a.rs", 7, 9, Side::Old, "commit 1a2b3c4").message("Why?"), "[rundr] src/a.rs:7-9 (old side, commit 1a2b3c4): Why?");
    assert_eq!(about("src/a.rs", 3, 3, Side::Old, "uncommitted").message("Why?"), "[rundr] src/a.rs:3 (old side, uncommitted): Why?");
    // No question, or one with nothing in it: the message ends in `: ` for the person to go on from.
    assert_eq!(all.message(""), "[rundr] src/a.rs:12-14 (new side, all changes): ");
    assert_eq!(all.message("  \u{1b}[31m \n"), "[rundr] src/a.rs:12-14 (new side, all changes): ");
    assert_eq!(all.place(), "src/a.rs:12-14");
}

#[test]
fn a_message_is_one_line_of_plain_text_whatever_the_path_and_the_question_hold_and_is_cut_at_the_cap() {
    let hostile = about("src/\u{1b}[31ma.rs\r\n\u{7}", 1, 1, Side::New, "all changes");
    let text = hostile.message("ask\r\nme\u{1b}]0;x\u{7} \u{200b}now\t\u{1b}[2J!");
    assert_eq!(text, "[rundr] src/a.rs:1 (new side, all changes): ask me now !");
    assert!(!text.chars().any(char::is_control), "no escape, no control character, no newline: {text:?}");
    // A long question and a long path: at most the cap, one ellipsis, the reference first.
    let long = about(&format!("{}/a.rs", "d".repeat(400)), 1, 2, Side::New, "all changes").message(&"why ".repeat(200));
    assert!(long.chars().count() <= rundr_automations::text::MESSAGE_MAX, "{}", long.chars().count());
    assert!(long.starts_with("[rundr] "), "{long}");
    let cut = about("src/a.rs", 1, 2, Side::New, "all changes").message(&"why ".repeat(200));
    assert!(cut.chars().count() <= rundr_automations::text::MESSAGE_MAX && cut.starts_with("[rundr] src/a.rs:1-2 (new side, all changes): why why") && cut.ends_with('\u{2026}'), "{cut}");
}

// ---- which lines, which side ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_range_has_the_numbers_of_its_side_the_old_side_where_it_starts_on_a_removed_line_and_a_line_is_one_number() {
    let s = review("ask-lines");
    let v = view(&s);
    // The first hunk of parse.rs: lines 3 and 7 are removed (old 10 and 13), 4 and 8 are added (new 10 and 13), the rest is unchanged.
    let place = |from, to| v.ask_about(0, 0, from, to).map(|a| (a.place(), a.side));
    assert_eq!(place(4, 5), Some(("src/review/parse.rs:10-11".into(), Side::New)), "an added line and the unchanged one after it: the new side's numbers");
    assert_eq!(place(0, 2), Some(("src/review/parse.rs:7-9".into(), Side::New)));
    assert_eq!(place(8, 8), Some(("src/review/parse.rs:13".into(), Side::New)), "an added line");
    assert_eq!(place(3, 3), Some(("src/review/parse.rs:10".into(), Side::Old)), "a removed line is on the old side");
    assert_eq!(place(3, 5), Some(("src/review/parse.rs:10-11".into(), Side::Old)), "starting on a removed line: the old numbers, the added line having none");
    assert_eq!(place(5, 3), place(3, 5), "either way round");
    assert_eq!(place(2, 4), Some(("src/review/parse.rs:9-10".into(), Side::New)), "starting on an unchanged line: the new side, the removed line having no number there");
    assert_eq!(v.ask_about(0, 0, 40, 41).map(|a| a.place()), None, "lines the hunk does not have");
    assert_eq!(v.ask_about(9, 0, 0, 0), None, "a file the diff does not have");
}

#[test]
fn the_source_of_the_view_is_what_the_message_says_all_changes_a_commit_by_its_short_id_or_uncommitted() {
    let mut s = review("ask-source");
    assert_eq!(view(&s).ask_about(0, 0, 4, 5).unwrap().message("?"), format!("{FIRST}?"));
    view_mut(&mut s).subject.source = Source::Worktree;
    assert_eq!(view(&s).ask_about(0, 0, 4, 5).unwrap().message("?"), "[rundr] src/review/parse.rs:10-11 (new side, uncommitted): ?");
    // A commit's view: its diff's numbers, and the commit's short id.
    let mut s = scene("ask-commit", "change-commits");
    s.change_pick_source("sp1", rundr_change::commits::Pick::Commit(rundr_change::fixture_commits::B.to_owned()), &mut Tx::default()).unwrap();
    let v = view(&s);
    let file = &v.body.diff.files()[0];
    let line = &file.hunks[0].lines[0];
    let number = line.new.or(line.old).unwrap();
    let said = v.ask_about(0, 0, 0, 0).unwrap();
    assert_eq!(said.source, "commit b2b2b2b");
    assert_eq!((said.path.as_str(), said.start), (file.path(), number), "the lines of this commit's diff");
    assert!(said.message("?").contains("(new side, commit b2b2b2b)") || said.message("?").contains("(old side, commit b2b2b2b)"));
}

#[test]
fn review_asks_about_the_selection_else_the_cursors_line_and_a_row_that_is_no_line_says_so() {
    let mut s = review("ask-review");
    // The cursor starts on the first file's header: no line.
    assert!(view(&s).ask_review().unwrap_err().contains("Put the cursor on a line"));
    cursor_on(&mut s, 8);
    assert_eq!(view(&s).ask_review().unwrap().place(), "src/review/parse.rs:13");
    select(&mut s, 4, 5);
    assert_eq!(view(&s).ask_review().unwrap().place(), "src/review/parse.rs:10-11", "the selection wins over the cursor");
}

// ---- which agent -------------------------------------------------------------------------------------------------------------------------

fn tab(id: &str, panes: &[(&str, &str)], focused: &str, before: &[&str]) -> Tab {
    let mut tab = Tab::new(id, id, "unused", "unused");
    tab.root = Node::container(id, Axis::Row, panes.iter().map(|(p, a)| pane(p, a)).collect());
    tab.focused = Some(focused.into());
    tab.before = before.iter().map(|b| (*b).to_owned()).collect();
    tab
}

/// `sp1` with three tabs: `tabA` (`pa` on `ta`, `pb` on `tb`, `pc` on `tc`: focused `pb`, `pa` before it, `pc` before that, and a pane that is gone), `tabB` (`pd`
/// on `td`, `pe` on `te`: focused `pe`, `pd` before it) and `tabC` (a shell). `ta`, `tc`, `td` and `te` run agents, `tb` a shell.
fn three_tabs(s: &mut Rundr) {
    let space = s.model.space_mut("sp1").unwrap();
    space.tabs = vec![tab("tabA", &[("pa", "ta"), ("pb", "tb"), ("pc", "tc")], "pb", &["pc", "gone", "pa"]), tab("tabB", &[("pd", "td"), ("pe", "te")], "pe", &["pd"]), tab("tabC", &[("pf", "tf")], "pf", &[])];
    space.active = Some("tabA".into());
    for (address, program) in [("ta", "Claude Code"), ("tc", "Codex"), ("td", "Codex"), ("te", "Claude Code")] {
        agent(s, address, program);
    }
    shell(s, "tb");
    shell(s, "tf");
}

#[test]
fn a_tabs_panes_are_ordered_by_when_they_were_focused_the_focused_one_the_ones_it_left_newest_first_then_the_rest() {
    let t = tab("t", &[("p1", "a"), ("p2", "b"), ("p3", "c"), ("p4", "d")], "p3", &["p1", "gone", "p2"]);
    assert_eq!(t.pane_order(), ["p3", "p2", "p1", "p4"], "p2 was left last, a closed pane is not one, p4 was never focused");
    let lone = tab("t", &[("p1", "a")], "missing", &[]);
    assert_eq!(lone.pane_order(), ["p1"], "a focus on a pane that is gone is the first one");
}

#[test]
fn the_agents_are_the_terminals_running_an_agent_the_tab_in_front_first_most_recently_focused_first() {
    let mut s = review("ask-order");
    three_tabs(&mut s);
    let order = |s: &Rundr| s.ask_agents("sp1").into_iter().map(|a| (a.address, a.tab)).collect::<Vec<_>>();
    // tabA is in front: its focused pane (a shell), the pane it left last (pa, ta), the one before (pc, tc); then tabB: pe, then pd. The shells are none.
    assert_eq!(order(&s), [("ta".into(), "tabA".into()), ("tc".into(), "tabA".into()), ("te".into(), "tabB".into()), ("td".into(), "tabB".into())]);
    s.model.select_tab("tabB");
    assert_eq!(order(&s), [("te".into(), "tabB".into()), ("td".into(), "tabB".into()), ("ta".into(), "tabA".into()), ("tc".into(), "tabA".into())], "the shown tab first");
    let first = &s.ask_agents("sp1")[0];
    assert_eq!((first.name.as_str(), first.key.as_str(), first.tab_title.as_str(), first.main), ("Claude Code", "pe", "tabB", false));
    // Another space's agents are not this space's; a terminal with no record is none.
    agent(&mut s, "t3", "Claude Code");
    assert!(s.ask_agents("sp1").iter().all(|a| a.address != "t3"));
    s.known.live.remove("te");
    assert_eq!(s.ask_agents("sp1").iter().filter(|a| a.tab == "tabB").count(), 1);
    assert!(s.ask_agents("nope").is_empty());
}

fn candidate(address: &str, main: bool) -> Agent {
    Agent { key: format!("p-{address}"), address: address.into(), name: "Claude Code".into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), main, queueable: false }
}

#[test]
fn one_agent_is_the_target_several_are_a_choice_in_their_order_none_is_a_copy_and_the_one_the_person_made_the_workspaces_own_is_chosen_without_asking() {
    assert_eq!(choose(vec![]), Choice::None);
    assert_eq!(choose(vec![candidate("a", false)]), Choice::One(candidate("a", false)));
    assert_eq!(choose(vec![candidate("a", false), candidate("b", false), candidate("c", false)]), Choice::Many(vec![candidate("a", false), candidate("b", false), candidate("c", false)]), "the most recent first, as given");
    // herdr-core sends to a terminal whether or not a tab shows it: every agent counts.
    assert_eq!(choose(vec![candidate("a", false), candidate("b", true), candidate("c", false)]), Choice::One(candidate("b", true)), "\"Always use this agent for this workspace\"");
}

// ---- what is typed -----------------------------------------------------------------------------------------------------------------------

fn ask(s: &mut Rundr, question: &str) {
    let text = about("src/a.rs", 1, 2, Side::New, "all changes").message(question);
    s.ask_the_agent("sp1", text, !question.is_empty(), &mut Tx::default());
}

const ASKED: &str = "[rundr] src/a.rs:1-2 (new side, all changes): ";

/// A question asked as a person does: `a` over lines 4 and 5 of the first hunk, the question typed in the prompt, Enter.
fn prompt(s: &mut Rundr, question: &str) {
    select(s, 4, 5);
    let mut tx = Tx::default();
    assert!(press(s, "a", &mut tx));
    s.changes.review.ask_edit = TextEdit::new(question);
    s.change_ask_send(&mut tx);
}

#[test]
fn with_one_agent_the_question_is_sent_as_one_plain_line_and_a_toast_shows_the_terminal() {
    let mut s = review("ask-one");
    agent(&mut s, "t2", "Claude Code");
    ask(&mut s, "Why?");
    assert_eq!(typed(&mut s), Some(format!("{ASKED}Why?")), "sent, the reference first");
    assert!(!typed(&mut s).unwrap().bytes().any(|b| b < 0x20), "no control character: one plain line");
    let shown = toasts(&mut s);
    assert_eq!((shown[0].title.as_str(), shown[0].show.as_deref(), shown[0].error), ("Sent to Claude Code in another tab", Some("t2"), false), "{shown:?}");
    // The person's own press is not held to the automations' minute, and the core takes it whatever is on the input line: a second question goes too.
    ask(&mut s, "And this?");
    assert_eq!(typed(&mut s), Some(format!("{ASKED}And this?")));
    assert!(s.sends.asked.is_none());
}

/// An agent whose report says it asks something: **nothing is sent** and a dialog says what rundr sees, with Copy instead and never "Type anyway" (the core would refuse it as well).
#[test]
fn a_question_is_not_sent_to_an_agent_that_asks_something_the_dialog_says_what_rundr_sees() {
    use rundr_automations::gate::{Ask as Asks, Cause};
    let asked = |s: &Rundr| s.sends.asked.as_ref().map(|a| (a.why.cause, a.options.anyway, s.sends.asked_send().map(|send| send.text.clone())));
    let mut s = review("ask-blocked");
    agent(&mut s, "t2", "Claude Code");
    s.known.live.get_mut("t2").expect("a record for t2").status = Some("blocked".into());
    ask(&mut s, "Why?");
    assert_eq!(typed(&mut s), None, "nothing is sent");
    assert_eq!(asked(&s), Some((Cause::Asks(Asks::Answer), false, Some(format!("{ASKED}Why?")))));
    assert!(s.over.overlays.iter().any(|o| matches!(o, crate::state::Overlay::SendRefused)));
    assert!(titles(&mut s).iter().all(|t| !t.starts_with("Sent to")), "and no toast says it was");
}

#[test]
fn a_question_never_carries_an_enter_of_rundrs_own_and_an_empty_one_is_only_the_start_of_one() {
    let mut s = review("ask-enter");
    agent(&mut s, "t2", "Claude Code");
    ask(&mut s, "Why?");
    assert_eq!(typed(&mut s), Some(format!("{ASKED}Why?")), "the text handed to the core has no control character: the core presses Enter, rundr never types one");
    // No question: the text is only the start of one.
    let mut s = review("ask-enter-empty");
    agent(&mut s, "t2", "Claude Code");
    ask(&mut s, "");
    assert_eq!(typed(&mut s), Some(ASKED.to_owned()));
    prompt(&mut s, "  \u{1b}[0m ");
    assert_eq!(typed(&mut s), Some(FIRST.to_owned()), "a question that was only an escape is no question, asked through the prompt as a person does");
    prompt(&mut s, "Why?");
    assert_eq!(typed(&mut s), Some(format!("{FIRST}Why?")));
}

#[test]
fn with_no_agent_the_question_is_copied_and_the_toast_says_there_is_none() {
    let mut s = review("ask-none");
    shell(&mut s, "t2");
    ask(&mut s, "Why?");
    assert_eq!(typed(&mut s), None);
    assert_eq!(titles(&mut s), ["No agent in this space \u{b7} question copied"]);
    assert!(view(&s).ask.is_none(), "no picker");
}

#[test]
fn asking_never_starts_a_generation_and_sends_nothing_to_a_model() {
    let mut s = review("ask-no-generation");
    agent(&mut s, "t2", "Claude Code");
    select(&mut s, 4, 5);
    assert!(press(&mut s, "a", &mut Tx::default()));
    s.changes.review.ask_edit = TextEdit::new("Why?");
    s.change_ask_send(&mut Tx::default());
    assert!(typed(&mut s).is_some());
    assert!(!view(&s).lesson.generation.running(), "no walkthrough is made by asking");
}

// ---- the prompt and the keyboard ---------------------------------------------------------------------------------------------------------

#[test]
fn escape_cancels_the_prompt_sends_nothing_and_gives_the_keys_back_and_a_cursor_on_a_header_opens_nothing() {
    let mut s = review("ask-cancel");
    agent(&mut s, "t2", "Claude Code");
    let mut tx = Tx::default();
    // On the file's header: a toast says why, and no prompt opens.
    assert!(press(&mut s, "a", &mut tx));
    assert!(view(&s).ask.is_none() && s.change_has_keys());
    let said = toasts(&mut s);
    assert_eq!(said[0].title, "Ask the agent");
    assert!(said[0].body.contains("Put the cursor on a line of a hunk"), "{said:?}");
    // On a line, with `a` (the keymap's key for the same thing).
    cursor_on(&mut s, 8);
    assert!(press(&mut s, "a", &mut tx));
    assert_eq!(view(&s).ask, Some(Ask::Prompt(about("src/review/parse.rs", 13, 13, Side::New, "all changes"))), "the cursor's line, no selection");
    s.changes.review.ask_edit = TextEdit::new("never sent");
    assert!(s.change_peel(&mut tx), "Escape takes the prompt off first");
    assert_eq!(typed(&mut s), None);
    assert!(view(&s).ask.is_none() && s.change_has_keys());
    let at = view(&s).nav.cursor;
    assert!(press(&mut s, "k", &mut tx));
    assert_ne!(view(&s).nav.cursor, at, "k moves");
}

#[test]
fn the_composers_button_asks_about_the_lines_the_note_is_on_and_the_composer_stays_open() {
    let mut s = review("ask-composer");
    agent(&mut s, "t2", "Claude Code");
    let mut tx = Tx::default();
    view_mut(&mut s).compose_open(Target::Lines { f: 0, h: 0, start: 4, end: 5 }, None);
    assert_eq!(view(&s).ask_composer().map(|a| a.place()).as_deref(), Some("src/review/parse.rs:10-11"));
    s.change_ask_composer(&mut tx);
    assert!(matches!(view(&s).ask, Some(Ask::Prompt(_))) && view(&s).writing.compose.is_some());
    s.changes.review.ask_edit = TextEdit::new("Is this right?");
    s.change_ask_send(&mut tx);
    assert_eq!(typed(&mut s), Some(format!("{FIRST}Is this right?")));
    assert!(view(&s).writing.compose.is_some(), "the note being written is still there");
    // A note on a whole hunk has no lines to ask about.
    let mut hunk = review("ask-composer-hunk");
    view_mut(&mut hunk).compose_open(Target::Hunk { f: 0, h: 0 }, None);
    assert!(view(&hunk).ask_composer().is_none());
}

/// The window over the scene, settled.
fn window(s: Rundr) -> Runtime<Rundr> {
    let mut rt = runtime(s, (1280.0, 800.0));
    rt.invalidate();
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn key(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 3);
}

fn element(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

#[test]
fn in_a_window_escape_in_the_prompt_closes_it_and_sends_nothing() {
    let mut rt = window(scene("ask-window-escape", "change-ask"));
    key(&mut rt, Key::Escape);
    assert!(element(&rt, "change-ask-input").is_none() && rt.state.change_has_keys());
    assert_eq!(typed(&mut rt.state), None);
}

// ---- several agents ----------------------------------------------------------------------------------------------------------------------

fn two_agents(name: &str) -> Rundr {
    let mut s = review(name);
    agent(&mut s, "t1", "Claude Code");
    agent(&mut s, "t2", "Codex");
    s
}

#[test]
fn with_several_agents_a_list_asks_which_the_most_recent_first_and_j_k_and_enter_choose_with_nothing_typed_before() {
    let mut s = two_agents("ask-pick");
    let mut tx = Tx::default();
    ask(&mut s, "Why?");
    assert_eq!(typed(&mut s), None, "nothing is sent until one is chosen");
    let Some(Ask::Pick(pending)) = view(&s).ask.clone() else { panic!("the list is open: {:?}", view(&s).ask) };
    assert_eq!(pending.agents.iter().map(|a| a.address.as_str()).collect::<Vec<_>>(), ["t1", "t2"], "the focused pane of the tab in front first");
    assert_eq!(pending.active, 0, "the most recent is the one the keys are on");
    assert!(s.change_has_keys(), "the keys are the view's, which hands them to the list");
    assert!(press(&mut s, "j", &mut tx));
    assert!(matches!(&view(&s).ask, Some(Ask::Pick(p)) if p.active == 1));
    assert!(press(&mut s, "j", &mut tx), "it stops at the end");
    assert!(matches!(&view(&s).ask, Some(Ask::Pick(p)) if p.active == 1));
    assert!(press(&mut s, "k", &mut tx));
    assert!(matches!(&view(&s).ask, Some(Ask::Pick(p)) if p.active == 0));
    // Nothing behind the list takes a key: `c` would open a composer.
    assert!(press(&mut s, "c", &mut tx) && view(&s).writing.compose.is_none());
    assert!(press(&mut s, "j", &mut tx) && press(&mut s, "Enter", &mut tx));
    assert_eq!(typed(&mut s), Some(format!("{ASKED}Why?")), "Enter types the text into the one the keys are on");
    assert!(view(&s).ask.is_none() && s.change_has_keys());
    let shown = toasts(&mut s);
    assert_eq!((shown[0].title.as_str(), shown[0].show.as_deref()), ("Sent to Codex in another tab", Some("t2")));
    let at = view(&s).nav.cursor;
    assert!(press(&mut s, "j", &mut tx));
    assert_ne!(view(&s).nav.cursor, at, "the view's j again");
}

#[test]
fn escape_closes_the_list_of_agents_and_sends_nothing_and_a_press_on_a_row_chooses_it() {
    let mut s = two_agents("ask-pick-escape");
    let mut tx = Tx::default();
    ask(&mut s, "Why?");
    assert!(s.change_peel(&mut tx));
    assert!(view(&s).ask.is_none() && typed(&mut s).is_none() && s.change_has_keys());
    ask(&mut s, "Why?");
    s.change_ask_choose(1, &mut tx);
    assert_eq!(typed(&mut s), Some(format!("{ASKED}Why?")));
    assert_eq!(toasts(&mut s)[0].show.as_deref(), Some("t2"));
}

/// Ticking "Always use this agent" with the pointer leaves the keyboard in the list of agents beside it, so Enter still picks the one the list is on (the box is a Tab stop all the same).
#[test]
fn ticking_always_use_this_agent_leaves_enter_with_the_list_that_picks_the_highlighted_agent() {
    let mut s = two_agents("ask-pick-always");
    ask(&mut s, "Why?");
    let mut rt = window(s);
    let at = element(&rt, "ask-agents-always").expect("the box is in the dialog").rect;
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    _ = (rt.pointer_move(x, y), rt.pointer_down(x, y), rt.pointer_up(x, y));
    frames(&mut rt, 3);
    assert!(matches!(&view(&rt.state).ask, Some(Ask::Pick(p)) if p.always), "the box is ticked");
    assert_eq!(typed(&mut rt.state), None, "ticking it sent nothing");
    key(&mut rt, Key::Enter);
    assert_eq!(typed(&mut rt.state), Some(format!("{ASKED}Why?")), "Enter picked the highlighted agent");
}

// ---- the Read layout ---------------------------------------------------------------------------------------------------------------------

fn read(name: &str) -> Rundr {
    scene(name, "change-read")
}

#[test]
fn in_the_read_layout_the_prompt_opens_for_the_excerpts_line_on_its_side_and_with_no_line_says_so() {
    use rundr_feature_walkthrough::read::Stop;
    let mut s = read("ask-read");
    assert_eq!(view(&s).mode, Mode::Walkthrough);
    let mut tx = Tx::default();
    s.change_act(rundr_settings::seq::Act::Ask, &mut tx);
    assert!(view(&s).ask.is_none(), "no line has the cursor");
    assert!(toasts(&mut s)[0].body.contains("Move to a line of an excerpt"));
    // The fourth step's first excerpt is the tilde arm: its first line is the removed one, its second the added one.
    s.read_cursor_to(Stop::Line(0, 0));
    assert!(press(&mut s, "a", &mut tx), "`a` is the key in the Read layout, as it is in Review");
    assert_eq!(view(&s).ask, Some(Ask::Prompt(about("src/review/parse.rs", 41, 41, Side::Old, "all changes"))));
    assert!(s.change_peel(&mut tx));
    s.read_cursor_to(Stop::Line(0, 1));
    assert!(press(&mut s, "a", &mut tx));
    assert_eq!(view(&s).ask, Some(Ask::Prompt(about("src/review/parse.rs", 41, 41, Side::New, "all changes"))));
    s.changes.review.ask_edit = TextEdit::new("Is the tilde only for removals?");
    agent(&mut s, "t2", "Claude Code");
    s.change_ask_send(&mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] src/review/parse.rs:41 (new side, all changes): Is the tilde only for removals?"));
    assert!(s.change_has_keys(), "the view has the keys again");
}

#[test]
fn a_step_question_follows_the_same_rule_it_types_picks_among_several_and_copies_where_none() {
    let mut s = read("ask-step");
    let mut tx = Tx::default();
    agent(&mut s, "t1", "Claude Code");
    s.read_ask("sp1", Some(0), &mut tx);
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Does anything else print a tilde in a patch?"));
    assert_eq!(toasts(&mut s)[0].title, "Sent to Claude Code");
    // Two agents: the list, then the choice types it.
    let mut s = read("ask-step-two");
    agent(&mut s, "t1", "Claude Code");
    agent(&mut s, "t2", "Codex");
    s.read_ask("sp1", None, &mut tx);
    assert!(matches!(view(&s).ask, Some(Ask::Pick(_))) && typed(&mut s).is_none());
    assert!(press(&mut s, "Enter", &mut tx));
    assert_eq!(typed(&mut s).as_deref(), Some("[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): "), "the button asks nothing: no Enter");
    // None.
    let mut s = read("ask-step-none");
    s.read_ask("sp1", Some(1), &mut tx);
    assert_eq!(titles(&mut s), ["No agent in this space \u{b7} question copied"]);
    assert_eq!(typed(&mut s), None);
}

// ---- the keys ----------------------------------------------------------------------------------------------------------------------------

