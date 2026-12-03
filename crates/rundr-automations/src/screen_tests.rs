//! The one guard over the screen of an unattended send: "the visible screen looks like a choice, a confirmation, a password prompt, a pager or an editor". One test row per pattern of the table, and
//! the screens an agent shows when it asks nothing, which must not be held.
//!
//! **What is real and what is not.** No terminal recording of any of these agents was available (running them would reach a model), so every screen here is a reconstruction. The wording is not invented
//! where it could be checked: Claude Code's "Do you want to proceed?", "? for shortcuts" and "No, and tell Claude what to do differently" were read out of the installed binary's strings, Codex's
//! "Would you like to run the following command?" out of Codex's, OpenCode's "Permission required", "Allow once", "Always allow" and "Reject" out of its TUI's source. The geometry is from memory.

use crate::screen::{Kind, PATTERNS, explain, guard};

/// Every pattern of the table with the screens it must hold: `(pattern, the screen)`. A pattern with no case here fails `every_pattern_has_a_test`.
const HELD: &[(&str, &str)] = &[
    ("numbered-options", "Pick one:\n ❯ 1. Yes\n   2. No"),
    ("numbered-options", "Run the tests?\n › 1. Yes, proceed (y)\n   2. Yes, always\n   3. No"),
    ("numbered-options", "│ ❯ 1. Allow once │\n│   2. Reject │"),
    ("menu-keys", "Which model?\n  opus\n  sonnet\n Enter to select · ↑/↓ to navigate · Esc to cancel"),
    ("menu-keys", "Continue?\n  Press a number to choose"),
    ("permission-dialog", "△ Permission required\n  Run cargo test\n Allow once  Always allow  Reject"),
    ("yes-no", "Overwrite src/lib.rs? (y/n)"),
    ("yes-no", "Proceed with the install [Y/n]"),
    ("yes-no", "Delete the branch? [y/N]"),
    ("yes-no", "Are you sure? (yes/no)"),
    ("press-enter", "Installation finished.\nPress Enter to continue"),
    ("press-enter", "Press any key to exit"),
    ("password", "[sudo] password for dev:"),
    ("password", "Enter passphrase for key '/home/dev/.ssh/id_ed25519':"),
    ("pager", "line one\nline two\n:"),
    ("pager", "line one\n(END)"),
    ("pager", "build log\n--More--"),
    ("pager-help", "LS(1)   User Commands   LS(1)\nManual page ls(1) line 1/52 (press h for help or q to quit)"),
    ("editor", "  1 fn main() {\n  2 }\n~\n~\n-- INSERT --"),
    ("editor", "  GNU nano 7.2        notes.txt\n\n^G Get Help  ^O Write Out  ^X Exit"),
];

/// What an agent shows when it asks nothing: none of these may be held (a false alarm holds a message for as long as the screen shows it).
const FREE: &[(&str, &str)] = &[
    ("Claude Code between turns", "⏺ Done: the old toast code is removed and the tests pass.\n\n╭──────────────────────────────────────────────╮\n│ > Try \"refactor toasts.rs\"                    │\n╰──────────────────────────────────────────────╯\n  ? for shortcuts"),
    ("Claude Code with text on its line", "⏺ Done.\n\n╭──────────────────────────────────────────────╮\n│ > also rename the queue                      │\n╰──────────────────────────────────────────────╯\n  ? for shortcuts"),
    ("Codex between turns", "• Ran cargo test\n\n› Ask Codex to do anything\n\n  100% context left · ? for shortcuts"),
    ("OpenCode between turns", "Tests pass.\n\n ┃\n ┃  Ask anything…\n ┃\n ┃  Build  Claude Sonnet\n"),
    ("a numbered list in the agent's own words, no selection marker", "Here are the steps:\n1. Read the file\n2. Change the call\n3. Run the tests\n\n╭────────────────╮\n│ > ⟪x⟫          │\n╰────────────────╯"),
    ("a shell prompt", "wes@box ~/work/rundr $"),
    ("a program that is working", "✻ Thinking… (12s · esc to interrupt)"),
];

#[test]
fn every_pattern_has_a_test() {
    let tested: std::collections::BTreeSet<&str> = HELD.iter().map(|c| c.0).collect();
    for p in PATTERNS {
        assert!(tested.contains(p.name), "the pattern {} has no screen in HELD", p.name);
    }
}

#[test]
fn every_screen_that_asks_something_is_held_by_the_pattern_it_is_listed_for() {
    for (pattern, screen) in HELD {
        let explained = explain(screen);
        let got = explained.refusal.unwrap_or_else(|| panic!("{pattern}: not held: {screen:?}"));
        assert_eq!(got.pattern, *pattern, "{screen:?}");
        assert!(!explained.matched.is_empty(), "{pattern}: it says which rows matched");
    }
}

#[test]
fn a_screen_that_asks_nothing_is_not_held() {
    for (what, screen) in FREE {
        assert_eq!(guard(screen), None, "{what}: {screen:?}");
    }
}

/// Kinds are what the words and the row's offers are made from: each is what its pattern is.
#[test]
fn a_held_screen_has_the_kind_of_what_it_asks() {
    let kind = |screen: &str| guard(screen).map(|r| r.kind);
    assert_eq!(kind("Pick one:\n ❯ 1. Yes\n   2. No"), Some(Kind::Choice));
    assert_eq!(kind("Overwrite? (y/n)"), Some(Kind::Confirm));
    assert_eq!(kind("[sudo] password for dev:"), Some(Kind::Secret));
    assert_eq!(kind("line\n(END)"), Some(Kind::Pager));
    assert_eq!(kind("-- INSERT --"), Some(Kind::Editor));
    assert_eq!(guard("Overwrite? (y/n)").map(|r| r.words("Claude Code")), Some("Claude Code is asking you to confirm".to_owned()));
}

/// Only the last rows are read: a question the agent asked a screen ago, in what it printed above its input box, is history.
#[test]
fn something_asked_far_above_is_history_not_a_question() {
    let mut screen = String::from("Overwrite src/lib.rs? (y/n)\n");
    for i in 0..10 {
        screen.push_str(&format!("line {i}\n"));
    }
    screen.push_str("╭──────────╮\n│ > ⟪x⟫    │\n╰──────────╯");
    assert_eq!(guard(&screen), None);
}
