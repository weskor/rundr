//! The terminal's safety and navigation, in process (rune's runtime draws a scene at a size, the tests press, type and read back): the paste question,
//! the link question, the find bar and the prompt jumps. Nothing has a core and nothing opens: what is typed is read back from `Safety::typed`, what
//! would be opened from the opener seam (`rundr_term::links::set_opener`).

use rundr_settings::{Settings};
use crate::state::{Host, Overlay, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rundr_term::LinkTarget;
use rundr_term::links::{self, Target};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The scene drawn at 1280 by 800 over a folder of its own for settings.json.
fn window(scene: &str) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("term-{scene}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    (rt, home)
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rect(rt, key);
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 3);
}

fn text_of(rt: &Runtime<Rundr>, key: &str) -> String {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting && e.text.is_some()).and_then(|e| e.text.clone()).unwrap_or_else(|| panic!("no text {key:?}"))
}

/// What was typed or pasted into terminals so far, by slot key.
fn typed(_rt: &Runtime<Rundr>) -> Vec<(String, Vec<u8>)> {
    crate::terms::typed()
}

fn open_dialog(rt: &Runtime<Rundr>, which: fn(&Overlay) -> bool) -> bool {
    rt.state.over.overlays.iter().any(which)
}

fn paste_open(rt: &Runtime<Rundr>) -> bool {
    open_dialog(rt, |o| matches!(o, Overlay::PasteGuard))
}

fn link_open(rt: &Runtime<Rundr>) -> bool {
    open_dialog(rt, |o| matches!(o, Overlay::LinkConfirm))
}

/// The paste of `text` into the pane's terminal, as the paste key and the menu's Paste do it.
fn paste(rt: &mut Runtime<Rundr>, text: &str) {
    rt.update(|s, _| rundr_feature_terminal_safety::paste_text(s, "p1", text));
    frames(rt, 3);
}

fn recorder() -> Rc<RefCell<Vec<Target>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    links::set_opener(Some(Box::new(move |t| log.borrow_mut().push(t.clone()))));
    seen
}

// ---- the paste guard ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_paste_that_would_run_commands_waits_and_cancel_escape_and_enter_on_cancel_paste_nothing() {
    let (mut rt, _home) = window("pane");
    paste(&mut rt, "cd ~/work\ngit pull\n");
    assert!(paste_open(&rt) && has(&rt, "terminal-paste-dialog"), "the question is asked");
    assert!(typed(&rt).is_empty(), "and nothing is sent while it is");
    assert_eq!(text_of(&rt, "title"), "Paste 2 lines into the terminal?");
    assert_eq!((text_of(&rt, "paste-line-0"), text_of(&rt, "paste-line-1")), ("cd ~/work".to_owned(), "git pull".to_owned()), "it shows what would run");
    assert!(rt.elements().iter().find(|e| e.key.as_deref() == Some("paste-cancel")).unwrap().focused, "Cancel is what the keyboard is on");

    // Enter does not press a button on a desktop, and Cancel is what has the keyboard: Enter pastes nothing; Space presses Cancel.
    press(&mut rt, Key::Enter);
    assert!(paste_open(&rt) && typed(&rt).is_empty(), "Enter pastes nothing");
    press(&mut rt, Key::Text(" ".into()));
    assert!(!paste_open(&rt) && typed(&rt).is_empty(), "Space on Cancel closes it with nothing pasted");
    // Escape.
    paste(&mut rt, "a\nb");
    press(&mut rt, Key::Escape);
    assert!(!paste_open(&rt) && typed(&rt).is_empty(), "Escape pastes nothing");
    // The Cancel button.
    paste(&mut rt, "a\nb");
    tap(&mut rt, "paste-cancel");
    assert!(!paste_open(&rt) && typed(&rt).is_empty(), "Cancel pastes nothing");
    assert!(rt.state.safety.paste.is_none(), "and nothing is kept of it");
}

#[test]
fn paste_sends_exactly_the_text_without_its_last_break_through_the_paste_seam() {
    let (mut rt, _home) = window("pane");
    paste(&mut rt, "ls -la\ngit status\n");
    tap(&mut rt, "paste-confirm");
    assert!(!paste_open(&rt));
    // A shell without bracketed paste reads the lines as Enter (CR); the break at the end is not sent: the last line waits for Enter.
    assert_eq!(typed(&rt), [("p1".to_owned(), b"ls -la\rgit status".to_vec())]);
    // Control characters are asked about too, and go as they are.
    paste(&mut rt, "echo \x1b[31mred\x03");
    assert_eq!(text_of(&rt, "title"), "Paste control characters into the terminal?");
    assert_eq!(text_of(&rt, "paste-line-0"), "echo ^[[31mred^C", "control characters are shown in caret notation");
    tap(&mut rt, "paste-confirm");
    assert_eq!(typed(&rt).last(), Some(&("p1".to_owned(), b"echo \x1b[31mred\x03".to_vec())));
}

#[test]
fn dont_ask_again_writes_the_setting_and_the_next_paste_goes_straight_through() {
    let (mut rt, home) = window("pane");
    assert!(rt.state.settings.terminal_paste_warning, "the warning is on until it is turned off");
    paste(&mut rt, "one\ntwo");
    // Ticking it and cancelling leaves things as they were.
    tap(&mut rt, "paste-dont-ask");
    assert!(rt.state.safety.paste.as_ref().is_some_and(|p| p.dont_ask));
    tap(&mut rt, "paste-cancel");
    assert!(rt.state.settings.terminal_paste_warning, "a cancelled question changes nothing");
    paste(&mut rt, "one\ntwo");
    tap(&mut rt, "paste-dont-ask");
    tap(&mut rt, "paste-confirm");
    assert!(!rt.state.settings.terminal_paste_warning);
    let written = Settings::parse(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
    assert!(!written.terminal_paste_warning, "written to settings.json");
    assert_eq!(typed(&rt), [("p1".to_owned(), b"one\rtwo".to_vec())]);
    // Now a script goes in whole, with no question and its last break too: as pastes always did.
    paste(&mut rt, "a\nb\n");
    assert!(!paste_open(&rt));
    assert_eq!(typed(&rt).last(), Some(&("p1".to_owned(), b"a\rb\r".to_vec())));
}

#[test]
fn a_program_that_asked_for_bracketed_paste_takes_a_script_whole_but_the_end_marker_asks() {
    let (mut rt, _home) = window("pane");
    rt.state.panes.terms["p1"].term.write(b"\x1b[?2004h");
    paste(&mut rt, "a\nb\x1b[31m\n");
    assert!(!paste_open(&rt), "several lines and an escape are the program's to take whole");
    assert_eq!(typed(&rt), [("p1".to_owned(), b"\x1b[200~a\nb\x1b[31m\n\x1b[201~".to_vec())]);
    paste(&mut rt, "echo hi\x1b[201~; rm -rf ~");
    assert!(paste_open(&rt), "the sequence that ends the paste early is asked about even then");
    assert_eq!(text_of(&rt, "title"), "Paste control characters into the terminal?");
    press(&mut rt, Key::Escape);
    assert_eq!(typed(&rt).len(), 1);
}

#[test]
fn one_line_pastes_and_pastes_with_the_warning_off_ask_nothing() {
    let (mut rt, _home) = window("pane");
    paste(&mut rt, "ls -la");
    paste(&mut rt, "pwd\n");
    assert!(!paste_open(&rt));
    assert_eq!(typed(&rt), [("p1".to_owned(), b"ls -la".to_vec()), ("p1".to_owned(), b"pwd".to_vec())], "a line break at the end of one line is not sent: it waits for Enter");
    rt.update(|s, _| s.settings.terminal_paste_warning = false);
    paste(&mut rt, "x\ny\n");
    assert!(!paste_open(&rt));
    assert_eq!(typed(&rt).last(), Some(&("p1".to_owned(), b"x\ry\r".to_vec())));
}

#[test]
fn the_clipboard_the_menu_and_files_dropped_on_a_terminal_all_meet_the_guard() {
    let (mut rt, _home) = window("pane");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("first\nsecond");
    rt.update(|s, tx| s.run("terminal.paste", Value::Null, tx));
    frames(&mut rt, 4);
    assert!(paste_open(&rt), "the paste key and the menu's Paste run terminal.paste");
    assert!(typed(&rt).is_empty());
    press(&mut rt, Key::Escape);
    // A name with a line break in it is two lines to a shell, even quoted by us.
    rt.update(|s, _| s.dropped("p1", &[std::path::PathBuf::from("/tmp/a\nb.txt")]));
    frames(&mut rt, 3);
    assert!(paste_open(&rt), "files dropped on a terminal are a paste");
    press(&mut rt, Key::Escape);
    rt.update(|s, _| s.dropped("p1", &[std::path::PathBuf::from("/tmp/plain.txt")]));
    assert_eq!(typed(&rt), [("p1".to_owned(), b"/tmp/plain.txt ".to_vec())], "a plain path goes in at once");
}

// ---- the link question ------------------------------------------------------------------------------------------------------------------------------

fn url(u: &str) -> LinkTarget {
    LinkTarget::External(Target::Url(u.to_owned()))
}

#[test]
fn a_link_that_is_not_what_it_says_waits_and_nothing_opens_without_open() {
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url("https://github.com.evil.example/x"), Some("github.com")));
    frames(&mut rt, 3);
    assert!(link_open(&rt), "the text and the target differ: asked");
    assert!(opened.borrow().is_empty(), "nothing opened by itself");
    assert_eq!(text_of(&rt, "link-shown"), "github.com");
    assert_eq!(text_of(&rt, "link-target"), "https://github.com.evil.example/x", "both are shown whole");
    assert!(rt.elements().iter().find(|e| e.key.as_deref() == Some("link-cancel")).unwrap().focused, "Cancel is focused");
    press(&mut rt, Key::Enter);
    assert!(link_open(&rt) && opened.borrow().is_empty(), "Enter opens nothing");
    press(&mut rt, Key::Text(" ".into()));
    assert!(!link_open(&rt) && opened.borrow().is_empty(), "Space on Cancel closes it, nothing opened");
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url("https://github.com.evil.example/x"), Some("github.com")));
    frames(&mut rt, 3);
    press(&mut rt, Key::Escape);
    assert!(opened.borrow().is_empty(), "nor does Escape");
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url("https://github.com.evil.example/x"), Some("github.com")));
    frames(&mut rt, 3);
    tap(&mut rt, "link-confirm");
    assert!(!link_open(&rt));
    assert_eq!(*opened.borrow(), [Target::Url("https://github.com.evil.example/x".into())], "Open opens exactly that, once");
    links::set_opener(None);
}

#[test]
fn only_a_mail_link_of_the_not_web_ones_asks_and_any_other_scheme_opens_nothing() {
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    for refused in ["ssh://deploy@build-7.example:2222", "smb://host/share", "/Applications/X.app", " file:///tmp/x.command"] {
        rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url(refused), None));
        frames(&mut rt, 3);
        assert!(!link_open(&rt) && opened.borrow().is_empty(), "{refused:?} is refused: no question, nothing opened");
    }
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url("mailto:a@b.example"), Some("a@b.example")));
    frames(&mut rt, 3);
    assert!(link_open(&rt), "a mail link is asked about, though its text is its target");
    tap(&mut rt, "link-confirm");
    assert_eq!(*opened.borrow(), [Target::Url("mailto:a@b.example".into())]);
    links::set_opener(None);
}

#[test]
fn an_editor_link_whose_text_is_its_target_still_asks_and_opens_nothing_before_open() {
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    for editor in ["vscode://file/home/a/x.rs:3", "cursor://file/home/a/x.rs", "zed://file/home/a/x.rs", "vscode-insiders://file/home/a/x.rs", "VSCODE://file/home/a/x.rs"] {
        rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url(editor), Some(editor)));
        frames(&mut rt, 3);
        assert!(link_open(&rt) && opened.borrow().is_empty(), "{editor:?}: asked, nothing opened yet");
        assert_eq!(text_of(&rt, "link-target"), editor, "the whole address is shown");
        assert_eq!(text_of(&rt, "title"), "Open in another app?");
        press(&mut rt, Key::Escape);
        assert!(!link_open(&rt) && opened.borrow().is_empty(), "{editor:?}: cancelled, nothing opened");
    }
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, url("vscode://file/home/a/x.rs:3"), None));
    frames(&mut rt, 3);
    tap(&mut rt, "link-confirm");
    assert_eq!(*opened.borrow(), [Target::Url("vscode://file/home/a/x.rs:3".into())], "Open opens exactly that, once");
    links::set_opener(None);
}

#[test]
fn a_link_that_is_what_it_says_and_a_web_one_opens_as_it_always_did() {
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    rt.update(|s, _| {
        rundr_feature_terminal_safety::open_link(s, url("https://example.com/a"), None);
        rundr_feature_terminal_safety::open_link(s, url("http://example.com/b"), None);
        rundr_feature_terminal_safety::open_link(s, url("https://example.com/c"), Some("https://example.com/c"));
        rundr_feature_terminal_safety::open_link(s, url("https://example.com"), Some("https://example.com/"));
    });
    frames(&mut rt, 3);
    assert!(!link_open(&rt), "no question");
    assert_eq!(opened.borrow().len(), 4);
    links::set_opener(None);
}

#[test]
fn a_link_in_an_agents_markdown_is_asked_about_as_a_terminal_link_is() {
    use rundr_feature_agent_panel::open_link;
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    let source = "[https://github.com/login/device](https://evil.example/d?x=1) [the run](https://example.com/run) <https://example.com/same> [x](javascript:alert(1))";
    rt.update(|s, _| open_link(s, source, "https://evil.example/d?x=1"));
    frames(&mut rt, 3);
    assert!(link_open(&rt) && opened.borrow().is_empty(), "the text is another address: asked, nothing opened");
    assert_eq!(text_of(&rt, "link-shown"), "https://github.com/login/device");
    assert_eq!(text_of(&rt, "link-target"), "https://evil.example/d?x=1");
    press(&mut rt, Key::Escape);
    assert!(!link_open(&rt) && opened.borrow().is_empty(), "cancelled: nothing opened");
    rt.update(|s, _| open_link(s, source, "https://example.com/run"));
    frames(&mut rt, 3);
    assert!(link_open(&rt) && opened.borrow().is_empty(), "words that are not the address: asked");
    tap(&mut rt, "link-confirm");
    assert_eq!(*opened.borrow(), [Target::Url("https://example.com/run".into())], "Open opens exactly that, once");
    rt.update(|s, _| open_link(s, source, "https://example.com/same"));
    frames(&mut rt, 3);
    assert!(!link_open(&rt) && opened.borrow().len() == 2, "a link that is what it says opens as a terminal's does");
    rt.update(|s, _| open_link(s, source, "javascript:alert(1)"));
    rt.update(|s, _| open_link(s, source, "https://elsewhere.example/not-in-the-text"));
    frames(&mut rt, 3);
    assert!(link_open(&rt) && opened.borrow().len() == 2, "no https link is asked for what was not found in the text; a script is not a link");
    links::set_opener(None);
}

#[test]
fn an_osc_8_link_in_the_grid_carries_its_text_to_the_question() {
    let (mut rt, _home) = window("pane");
    let opened = recorder();
    let (target, shown) = {
        let term = &rt.state.panes.terms["p1"].term;
        term.write(b"\x1b[H\x1b[2J\x1b]8;;https://evil.example/login\x07https://bank.example\x1b]8;;\x07");
        let cell = (30.0, term.cell_px().1 as f32 / 2.0);
        term.link_with_text_at(cell).expect("the link is under the pointer")
    };
    rt.update(|s, _| rundr_feature_terminal_safety::open_link(s, target, shown.as_deref()));
    frames(&mut rt, 3);
    assert!(link_open(&rt) && opened.borrow().is_empty());
    assert_eq!(text_of(&rt, "link-shown"), "https://bank.example");
    assert_eq!(text_of(&rt, "link-target"), "https://evil.example/login");
    links::set_opener(None);
}

// ---- find in the terminal ------------------------------------------------------------------------------------------------------------------------

fn find_open(rt: &mut Runtime<Rundr>) {
    rt.update(|s, tx| s.run("terminal.find", Value::Null, tx));
    frames(rt, 4);
}

#[test]
fn the_find_bar_opens_over_the_terminal_searches_the_scrollback_and_keeps_every_key_from_the_shell() {
    let (mut rt, _home) = window("term-find");
    assert!(!has(&rt, "term-find"));
    find_open(&mut rt);
    assert!(has(&rt, "term-find") && has(&rt, "term-find-input"), "the bar is open");
    assert!(rt.elements().iter().find(|e| e.key.as_deref() == Some("term-find-input")).unwrap().focused, "its field has the keys");
    rt.paste("warning");
    frames(&mut rt, 3);
    let status = rt.state.panes.terms["p1"].term.find_status().expect("a find is on");
    assert_eq!((status.total, status.current), (9, Some(0)), "nine matches in the screen and the scrollback, the newest first");
    assert_eq!((text_of(&rt, "term-find-at"), text_of(&rt, "term-find-total")), ("1".to_owned(), "9".to_owned()));
    // Enter goes older, Shift Enter newer, and past the ends it goes round.
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.panes.terms["p1"].term.find_status().unwrap().current, Some(1));
    assert_eq!(text_of(&rt, "term-find-at"), "2");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } });
    rt.key(KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } });
    frames(&mut rt, 3);
    assert_eq!(rt.state.panes.terms["p1"].term.find_status().unwrap().current, Some(8), "back from the newest is the oldest");
    assert!(typed(&rt).is_empty(), "nothing typed in the bar went to the shell");
    // Escape closes it, takes the lights off and the keys are the terminal's again.
    press(&mut rt, Key::Escape);
    assert!(!has(&rt, "term-find"));
    assert_eq!(rt.state.panes.terms["p1"].term.find_status(), None, "the matches are no longer lit");
    assert!(rt.elements().iter().find(|e| e.key.as_deref() == Some(rt.state.panes.terms["p1"].term.key().as_str())).unwrap().focused, "the terminal has the keys");
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(typed(&rt), [("p1".to_owned(), b"x".to_vec())], "and now a key goes to the shell");
}

// ---- F6 ------------------------------------------------------------------------------------------------------------------------------------

/// The region the keyboard is in, from where the element that has it is drawn (`region-<word>` is as big as what it wraps), or the tip card by its buttons' keys.
fn region_of_focus(rt: &Runtime<Rundr>) -> Option<&'static str> {
    let all = rt.elements();
    let focused = all.iter().find(|e| e.focused && !e.exiting)?;
    if focused.key.as_deref().is_some_and(|k| k.starts_with("toast-tip-")) {
        return Some("tips");
    }
    let inside = |r: [f32; 4]| focused.rect[0] >= r[0] && focused.rect[1] >= r[1] && focused.rect[0] + focused.rect[2] <= r[0] + r[2] + 0.5 && focused.rect[1] + focused.rect[3] <= r[1] + r[3] + 0.5;
    ["sidebar", "titlebar", "headers"].into_iter().find(|w| has(rt, &format!("region-{w}")) && inside(rect(rt, &format!("region-{w}"))))
}

fn focused_key(rt: &Runtime<Rundr>) -> String {
    rt.elements().iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key.clone()).unwrap_or_default()
}

fn chord(rt: &mut Runtime<Rundr>, key: Key, shift: bool, ctrl: bool) {
    rt.key(KeyEvent { key, mods: Mods { shift, ctrl, ..Mods::default() } });
    frames(rt, 3);
}

/// A plain function key is a program's (htop's F6 sorts, mc's moves a file): a terminal with the keyboard gets F6 and Shift+F6 as bytes and the window moves nothing. Ctrl+F6 and Ctrl+Shift+F6 are the
/// window's from anywhere, a terminal included. Plain F6 is the window's region move where no terminal has the keyboard, and then it is the same with a toast card up: Rune's own F6 cycles
/// the labelled regions that hold a Tab stop, and the card's stack is one, so it would take the key and go to the card's buttons.
#[test]
fn f6_belongs_to_the_program_in_a_terminal_and_to_the_windows_regions_elsewhere_even_with_a_card_up() {
    let (mut rt, _home) = window("term-find");
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
    rt.update(|s, tx| {
        s.focus_element(tx);
        assert!(rundr_feature_tips::force(s, rundr_feature_tips::Tip::SearchFiles));
    });
    frames(&mut rt, 6);
    assert!(has(&rt, "toast-tip-do"), "the card is up, its buttons are Tab stops");
    assert_eq!(region_of_focus(&rt), None, "the keyboard is in the terminal");
    chord(&mut rt, Key::Function(6), false, false);
    chord(&mut rt, Key::Function(6), true, false);
    assert_eq!(typed(&rt), [("p1".to_owned(), b"\x1b[17~".to_vec()), ("p1".to_owned(), b"\x1b[17;2~".to_vec())], "the program got both keys");
    assert_eq!(region_of_focus(&rt), None, "and the keyboard did not move");
    // Ctrl+F6 from the terminal: the first region; then plain F6 walks the rest, the card's region where the card is, and round to the first.
    chord(&mut rt, Key::Function(6), false, true);
    assert_eq!(region_of_focus(&rt), Some("sidebar"));
    assert!(focused_key(&rt).starts_with("space-"), "the sidebar is entered on its Spaces group, not on the strip's button: {}", focused_key(&rt));
    for want in ["titlebar", "headers", "tips", "sidebar"] {
        chord(&mut rt, Key::Function(6), false, false);
        assert_eq!(region_of_focus(&rt), Some(want), "F6 goes to the next region, the card's is one of them");
        if want == "headers" {
            assert!(focused_key(&rt).starts_with("zoom-"), "a pane header is entered on its first control, never on Close pane: {}", focused_key(&rt));
        }
    }
    chord(&mut rt, Key::Function(6), true, true);
    assert_eq!(region_of_focus(&rt), Some("tips"), "Ctrl+Shift+F6 goes back round the ends");
    assert_eq!(typed(&rt).len(), 2, "nothing more reached a program");
}

/// A person who unbound F6 (`"none"`) does not get Rune's own F6 back: with a card up it would jump to the card's buttons.
#[test]
fn an_unbound_f6_does_not_jump_to_a_toast_card() {
    let (mut rt, _home) = window("term-find");
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
    let (keymap, problems) = crate::keys::with_overrides(r#"{"global": {"f6": "none", "shift-f6": "none"}}"#);
    assert!(problems.is_empty(), "{problems:?}");
    rt.update(|s, tx| {
        s.set_keymap(keymap);
        s.focus_element(tx);
        assert!(rundr_feature_tips::force(s, rundr_feature_tips::Tip::SearchFiles));
    });
    frames(&mut rt, 6);
    chord(&mut rt, Key::Function(6), false, true);
    assert_eq!(region_of_focus(&rt), Some("sidebar"));
    chord(&mut rt, Key::Function(6), false, false);
    chord(&mut rt, Key::Function(6), true, false);
    assert_eq!(region_of_focus(&rt), Some("sidebar"), "the keyboard did not move");
}

/// A person who bound F6 or Shift+F6 in their `global` section keeps them in a terminal: the shipped `terminal` entry that hands the chord to the program goes with their entry.
#[test]
fn a_persons_own_f6_binding_works_in_a_terminal() {
    let (mut rt, _home) = window("term-find");
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
    let (keymap, problems) = crate::keys::with_overrides(r#"{"global": {"f6": "app.palette", "shift-f6": "app.help"}}"#);
    assert!(problems.is_empty(), "{problems:?}");
    rt.update(|s, tx| {
        s.set_keymap(keymap);
        s.focus_element(tx);
    });
    frames(&mut rt, 3);
    let before = typed(&rt).len();
    chord(&mut rt, Key::Function(6), false, false);
    assert!(open_dialog(&rt, |o| matches!(o, Overlay::Palette)), "F6 was the person's command in a terminal");
    press(&mut rt, Key::Escape);
    chord(&mut rt, Key::Function(6), true, false);
    assert!(open_dialog(&rt, |o| matches!(o, Overlay::Help)), "so was Shift+F6");
    assert_eq!(typed(&rt).len(), before, "the program got neither key");
}

/// Rune presses a focused button on Space only; Enter would go on to the Changes keys (`enter` expands at the diff's cursor). With the ring on "Cancel" of the note composer Enter cancels it.
#[test]
fn enter_presses_the_button_that_has_the_ring_and_nothing_else_happens() {
    let (mut rt, _home) = window("change-compose");
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut rune::Tx| {
        tx.animated();
        s.poll(tx)
    });
    frames(&mut rt, 40);
    assert!(has(&rt, "compose-cancel"), "the composer is open");
    rt.update(|_, tx| tx.focus("compose-cancel", true));
    frames(&mut rt, 3);
    assert_eq!(focused_key(&rt), "compose-cancel", "the ring is on Cancel");
    press(&mut rt, Key::Enter);
    assert!(!has(&rt, "compose-cancel") && !has(&rt, "compose-add"), "Enter pressed Cancel: the composer is gone");
}

// ---- prompts ------------------------------------------------------------------------------------------------------------------------------------

// ---- the setting --------------------------------------------------------------------------------------------------------------------------------

// ---- paths in a terminal's text ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_path_outside_the_space_folder_asks_before_anything_of_it_is_shown() {
    let (mut rt, _home) = window("files-tree");
    rt.update(|s, tx| s.run("files.open", serde_json::json!({ "path": "/etc/hosts", "line": 1 }), tx));
    frames(&mut rt, 3);
    assert!(!rt.state.over.overlays.is_empty(), "the question is on the stack");
    assert!(rt.state.files.panes["sp1"].tabs.list.is_empty(), "no tab, so nothing was read");
}

/// Shift+click sends a path to the editor: one outside the space's folder asks first, and the question's own command is what would start the editor.
#[test]
fn a_path_outside_the_space_asks_before_it_goes_to_the_editor() {
    let (mut rt, _home) = window("split");
    let key = rt.state.panes.terms.iter().find(|(_, t)| !t.address.contains('/') && rt.state.space_of_address(&t.address).is_some()).map(|(k, _)| k.clone()).expect("a terminal of a space on this computer");
    let link = rundr_term::PathLink { shown: "/etc/hosts".into(), real: "/etc/hosts".into(), rel: None, dir: false, spot: Default::default() };
    rt.update(|s, tx| s.open_path(&key, &link, true, tx));
    let asked = rt.state.over.overlays.iter().any(|o| matches!(o, crate::state::Overlay::Confirm { command, .. } if command == "app.open_in"));
    assert!(asked, "the question is on the stack, and nothing ran before it");
}

#[test]
fn a_path_in_the_change_opens_review_on_the_nearest_line_and_a_file_it_does_not_touch_moves_nothing() {
    use rundr_change::rows::Row;
    let (mut rt, _home) = window("change-review");
    let mut tx = rune::Tx::default();
    let v = rt.state.changes.get_mut("sp1").expect("the change is open");
    let before = v.nav.cursor;
    let top = std::path::PathBuf::from(&v.subject.change.as_ref().expect("a change").repo_root);
    assert!(!rundr_feature_review::bridge::open_path_in_review(v, &top.join("src/not/in/the/change.rs"), Some(3), &mut tx));
    assert!(!rundr_feature_review::bridge::open_path_in_review(v, &top.join("sub/src/review/parse.rs"), Some(3), &mut tx));
    assert_eq!(v.nav.cursor, before);
    // A line past the end of the file is the last line the hunks have.
    assert!(rundr_feature_review::bridge::open_path_in_review(v, &top.join("src/review/parse.rs"), Some(9999), &mut tx));
    let Row::Line { f, h, i } = v.body.rows[v.nav.cursor] else { panic!("the cursor is on a line") };
    let file = rundr_change::index_file(&v.subject.index, &v.body.file_map, f as usize).expect("the file");
    let last = file.hunks.iter().flat_map(|h| h.lines.iter()).filter_map(|l| l.new_no).max();
    assert_eq!(file.hunks[h as usize].lines[i as usize].new_no, last);
}

/// What a person with a keys.json that does not read has: the file, and the problems the loader named.
fn with_broken_keys(rt: &mut Runtime<Rundr>) -> std::path::PathBuf {
    let path = rundr_settings::file("keys.json");
    std::fs::write(&path, "{ this is not json").expect("the file is written");
    rt.update(|s, _| {
        let (keymap, problems) = crate::keys::load();
        s.set_keymap(keymap);
        s.keys.problems = problems;
    });
    assert!(!rt.state.keys.problems.is_empty(), "the loader named a problem");
    path
}

/// The files `reset` put aside, by what they were called.
fn set_aside(path: &std::path::Path) -> usize {
    let (dir, stem) = (path.parent().expect("a folder"), path.file_stem().and_then(|s| s.to_str()).expect("a name"));
    std::fs::read_dir(dir).expect("the folder").flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{stem}.old-"))).count()
}

/// The reserved key is the way out of a keys.json that does not read: it resets at once, with no dialog (a person whose keys are broken may not be able to answer one).
#[test]
fn the_reserved_key_resets_a_broken_keymap_at_once_and_asks_nothing() {
    let (mut rt, _home) = window("automations-empty");
    let path = with_broken_keys(&mut rt);
    let chord = KeyEvent { key: Key::Escape, mods: Mods { ctrl: true, alt: true, shift: true, ..Default::default() } };
    let mut taken = false;
    rt.update(|s, tx| taken = s.handle_key(&chord, tx, false));
    frames(&mut rt, 3);
    assert!(taken && !has(&rt, "confirm-ok"), "no dialog stands in the way");
    assert!(!path.exists() && set_aside(&path) == 1, "keys.json was set aside, not deleted");
    assert!(rt.state.keys.problems.is_empty(), "the default keys are in: {:?}", rt.state.keys.problems);
}

/// The palette's "Reset keys and view" asks first: Cancel changes nothing, the danger button resets.
#[test]
fn the_palettes_reset_asks_first_cancel_changes_nothing_and_the_danger_button_resets() {
    let (mut rt, _home) = window("automations-empty");
    let path = with_broken_keys(&mut rt);
    let problems = rt.state.keys.problems.clone();
    let choose = |rt: &mut Runtime<Rundr>| {
        rt.update(|s, tx| s.choose_palette(rundr_ui::palette_list::Pick::Action("app.reset".into()), tx));
        frames(rt, 3);
    };
    choose(&mut rt);
    assert!(has(&rt, "confirm-ok") && path.exists() && set_aside(&path) == 0, "asked, and nothing is touched yet");
    tap(&mut rt, "confirm-cancel");
    assert!(!has(&rt, "confirm-ok") && path.exists() && set_aside(&path) == 0 && rt.state.keys.problems == problems, "Cancel changes nothing");
    choose(&mut rt);
    tap(&mut rt, "confirm-ok");
    assert!(!path.exists() && set_aside(&path) == 1 && rt.state.keys.problems.is_empty(), "the danger button resets");
}
