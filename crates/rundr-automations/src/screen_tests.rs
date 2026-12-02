//! What may be typed into: one test per pattern of the table, one per known agent's input line that must not be refused, and the rules around them.
//!
//! **What is real and what is not.** No terminal recording of any of these agents was available (running them would reach a model), so every screen here is a reconstruction. The wording is not
//! invented where it could be checked: Claude Code's "Do you want to proceed?", "? for shortcuts", "esc to interrupt", "No, and tell Claude what to do differently" and its `[Pasted text #1 +N lines]`
//! were read out of the installed binary's strings, Codex's "Ask Codex to do anything", "Would you like to run the following command?" and `[Pasted Content N chars]` out of Codex's, OpenCode's "Permission
//! required", "Allow once", "Always allow", "Reject" and "Ask anything…" out of its TUI's source (`packages/cli-rs/crates/tui`), omp's "Ask anything, edit files, run tools" and "Allow once" out of omp's. The
//! **geometry** (where the box, the bar and the footer are) is from memory of each program's screen, and omp's is a guess modelled on Claude Code's: those are synthetic.

use crate::screen::{Kind, Landed, PATTERNS, Screen, Verdict, check, landed};

const CLAUDE_IDLE: &str = include_str!("fixtures/screens/claude-idle.txt");
const CLAUDE_DRAFT: &str = include_str!("fixtures/screens/claude-draft.txt");
const CLAUDE_PERMISSION: &str = include_str!("fixtures/screens/claude-permission.txt");
const CLAUDE_WORKING: &str = include_str!("fixtures/screens/claude-working.txt");
const CODEX_IDLE: &str = include_str!("fixtures/screens/codex-idle.txt");
const CODEX_DRAFT: &str = include_str!("fixtures/screens/codex-draft.txt");
const CODEX_APPROVAL: &str = include_str!("fixtures/screens/codex-approval.txt");
const OPENCODE_IDLE: &str = include_str!("fixtures/screens/opencode-idle.txt");
const OPENCODE_DRAFT: &str = include_str!("fixtures/screens/opencode-draft.txt");
const OPENCODE_PERMISSION: &str = include_str!("fixtures/screens/opencode-permission.txt");
const OMP_IDLE: &str = include_str!("fixtures/screens/omp-idle.txt");
const OMP_DRAFT: &str = include_str!("fixtures/screens/omp-draft.txt");
const OMP_PERMISSION: &str = include_str!("fixtures/screens/omp-permission.txt");

fn pattern_of(screen: &Screen) -> Option<&'static str> {
    match check(screen) {
        Verdict::Refuse(r) => Some(r.pattern),
        Verdict::Input(_) => None,
    }
}

fn input_of(screen: &Screen) -> crate::screen::Input {
    match check(screen) {
        Verdict::Input(input) => input,
        Verdict::Refuse(r) => panic!("refused by {}: {screen:#?}", r.pattern),
    }
}

// ---- the patterns ------------------------------------------------------------------------------------------------------------------------------

/// Every pattern of the table with the screens it must refuse: `(pattern, on the alternate screen, the screen)`. A pattern with no case here fails `every_pattern_has_a_test`.
const REFUSED: &[(&str, bool, &str)] = &[
    ("numbered-options", false, "Pick one:\n ❯ 1. Yes\n   2. No"),
    ("numbered-options", false, "Run the tests?\n › 1. Yes, proceed (y)\n   2. Yes, always\n   3. No"),
    ("numbered-options", true, "│ ❯ 1. Allow once │\n│   2. Reject │"),
    ("menu-keys", false, "Which model?\n  opus\n  sonnet\n Enter to select · ↑/↓ to navigate · Esc to cancel"),
    ("menu-keys", false, "Continue?\n  Press a number to choose"),
    ("permission-dialog", false, "△ Permission required\n  Run cargo test\n Allow once  Always allow  Reject"),
    ("yes-no", false, "Overwrite src/lib.rs? (y/n)"),
    ("yes-no", false, "Proceed with the install [Y/n]"),
    ("yes-no", false, "Delete the branch? [y/N]"),
    ("yes-no", false, "Are you sure? (yes/no)"),
    ("press-enter", false, "Installation finished.\nPress Enter to continue"),
    ("press-enter", false, "Press any key to exit"),
    ("do-you-want", false, "Remove 3 files\nDo you want to proceed?"),
    ("do-you-want", false, "Would you like to apply these changes"),
    ("password", false, "[sudo] password for dev:"),
    ("password", false, "Enter passphrase for key '/home/dev/.ssh/id_ed25519':"),
    ("pager", false, "line one\nline two\n:"),
    ("pager", false, "line one\n(END)"),
    ("pager", false, "build log\n--More--"),
    ("pager-help", false, "LS(1)   User Commands   LS(1)\nManual page ls(1) line 1/52 (press h for help or q to quit)"),
    ("editor", true, "  1 fn main() {\n  2 }\n~\n~\n-- INSERT --"),
    ("editor", true, "  GNU nano 7.2        notes.txt\n\n^G Get Help  ^O Write Out  ^X Exit"),
    ("mid-turn", false, "✻ Thinking… (12s · esc to interrupt)"),
    ("scrolled-back", false, "> hello"),
    ("blank", false, "\n\n   \n"),
    ("full-screen", true, "htop\n  PID USER  CPU%  COMMAND\n 1234 wes    3.0  firefox"),
    ("no-input-line", false, "wes@box ~/work/rundr $"),
];

#[test]
fn every_pattern_has_a_test() {
    let tested: std::collections::BTreeSet<&str> = REFUSED.iter().map(|c| c.0).collect();
    for p in PATTERNS {
        assert!(tested.contains(p.name), "the pattern {} has no screen in REFUSED", p.name);
    }
    for rule in ["scrolled-back", "blank", "full-screen", "no-input-line"] {
        assert!(tested.contains(rule), "the rule {rule} has no screen in REFUSED");
    }
}

#[test]
fn each_screen_is_refused_by_the_pattern_it_is_listed_under() {
    for (pattern, alt, text) in REFUSED {
        let mut screen = Screen::from_text(text);
        screen.alt = *alt;
        screen.scrolled = *pattern == "scrolled-back";
        assert_eq!(pattern_of(&screen), Some(*pattern), "{text:?}");
    }
}

#[test]
fn a_pattern_names_what_kind_of_thing_it_is_in_the_words_of_a_row() {
    let words = |text: &str, alt: bool| {
        let mut screen = Screen::from_text(text);
        screen.alt = alt;
        match check(&screen) {
            Verdict::Refuse(r) => r.words("Claude Code"),
            Verdict::Input(_) => panic!("not refused: {text}"),
        }
    };
    assert_eq!(words("Pick:\n ❯ 1. Yes\n   2. No", false), "Claude Code is asking you to choose");
    assert_eq!(words("Overwrite? (y/n)", false), "Claude Code is asking you to confirm");
    assert_eq!(words("[sudo] password for wes:", false), "a password is being asked for in Claude Code's terminal");
    assert_eq!(words("a\n:", false), "a pager is open in Claude Code's terminal");
    assert_eq!(words("-- INSERT --", true), "an editor is open in Claude Code's terminal");
    assert_eq!(words("htop", true), "a full-screen program is open in Claude Code's terminal");
    assert_eq!(words("wes@box $", false), "rundr cannot see Claude Code's input line");
    assert_eq!(words("✻ Thinking… (3s · esc to interrupt)", false), "Claude Code is working");
}

// ---- the known agents' own screens -------------------------------------------------------------------------------------------------------------

/// Each known agent's idle input line (its placeholder is faint, so it is not text) is not refused, and each shape names itself.
#[test]
fn the_idle_input_line_of_each_known_agent_is_not_refused() {
    for (what, text, alt, shape) in [
        ("Claude Code", CLAUDE_IDLE, false, "Claude Code and omp"),
        ("omp", OMP_IDLE, false, "Claude Code and omp"),
        ("Codex", CODEX_IDLE, false, "Codex"),
        ("OpenCode", OPENCODE_IDLE, true, "OpenCode"),
    ] {
        let mut screen = Screen::from_text(text);
        screen.alt = alt;
        let input = input_of(&screen);
        assert_eq!(input.shape, shape, "{what}");
        assert!(input.is_empty(), "{what}: the placeholder is not text, got {:?}", input.text);
    }
}

/// What an agent said above its input line is history: a question in it ("Do you want to proceed with …?", "Would you like to …?") does not stop the next message; the same words with no
/// input line below them do.
#[test]
fn an_agent_s_own_question_above_its_input_line_is_not_a_prompt() {
    for text in [CLAUDE_IDLE, CODEX_IDLE] {
        assert!(text.to_lowercase().contains("do you want to") || text.to_lowercase().contains("would you like to"));
        assert_eq!(pattern_of(&Screen::from_text(text)), None);
    }
    let bare = "⏺ Done.\n  Do you want to proceed with the follow-up cleanup?";
    assert_eq!(pattern_of(&Screen::from_text(bare)), Some("do-you-want"));
}

#[test]
fn a_numbered_list_without_a_selection_marker_is_a_reply_not_a_menu() {
    let text = "⏺ Three options:\n  1. keep it\n  2. rename it\n  3. delete it\n\n╭──────────────────────────────╮\n│ > ⟪Try something⟫             │\n╰──────────────────────────────╯\n  ? for shortcuts";
    assert_eq!(pattern_of(&Screen::from_text(text)), None);
}

/// What is on the line is read off the cells that are not faint: a draft is text, a placeholder is not.
#[test]
fn text_already_on_the_input_line_is_seen_and_a_placeholder_is_not() {
    for (text, alt, shape, typed) in [
        (CLAUDE_DRAFT, false, "Claude Code and omp", "also rename the queue"),
        (OMP_DRAFT, false, "Claude Code and omp", "and the formatter"),
        (CODEX_DRAFT, false, "Codex", "run the formatter too and then show me the diff"),
        (OPENCODE_DRAFT, true, "OpenCode", "rename the toast queue"),
    ] {
        let mut screen = Screen::from_text(text);
        screen.alt = alt;
        let input = input_of(&screen);
        assert_eq!((input.shape, input.text.as_str()), (shape, typed));
        assert!(!input.is_empty());
    }
}

#[test]
fn the_permission_or_question_screen_of_each_known_agent_is_refused() {
    for (text, alt, pattern) in [
        (CLAUDE_PERMISSION, false, "numbered-options"),
        (CODEX_APPROVAL, false, "numbered-options"),
        (OPENCODE_PERMISSION, true, "menu-keys"),
        (OMP_PERMISSION, false, "menu-keys"),
        (CLAUDE_WORKING, false, "mid-turn"),
    ] {
        let mut screen = Screen::from_text(text);
        screen.alt = alt;
        assert_eq!(pattern_of(&screen), Some(pattern));
    }
}

#[test]
fn a_full_screen_program_is_typed_into_only_when_it_is_a_known_agent() {
    // OpenCode's TUI is on the alternate screen and is a known agent.
    assert_eq!(pattern_of(&Screen::from_text(OPENCODE_IDLE).on_alt()), None);
    // The same bar-and-text drawn by something else is not: a shell on the alternate screen has no known input line.
    assert_eq!(pattern_of(&Screen::from_text("wes@box ~ $ ").on_alt()), Some("full-screen"));
}

#[test]
fn a_screen_that_is_scrolled_back_is_never_typed_into() {
    let mut screen = Screen::from_text(CLAUDE_IDLE);
    assert_eq!(pattern_of(&screen), None);
    screen.scrolled = true;
    assert_eq!(pattern_of(&screen), Some("scrolled-back"));
}

// ---- after typing ------------------------------------------------------------------------------------------------------------------------------

fn claude_with(line: &str) -> Screen {
    Screen::from_text(&format!("⏺ Done.\n\n╭──────────────────────────────────────────╮\n│ > {line:<38} │\n╰──────────────────────────────────────────╯\n  ? for shortcuts"))
}

#[test]
fn text_at_the_end_of_the_input_line_has_landed() {
    let text = "[rundr] !565: check failed: \"lint\". See Overview.";
    assert_eq!(landed(&claude_with("[rundr] !565: check failed: \"lint\". See Overview."), text, false), Landed::Yes);
    assert_eq!(landed(&claude_with(""), text, false), Landed::No, "an empty line: nothing landed");
    assert_eq!(landed(&claude_with("something else the person typed"), text, false), Landed::No);
}

#[test]
fn a_text_wrapped_over_two_rows_of_the_box_has_landed() {
    let screen = Screen::from_text("╭────────────────╮\n│ > [rundr] fix  │\n│   the lint job │\n╰────────────────╯\n  ? for shortcuts");
    assert_eq!(landed(&screen, "[rundr] fix the lint job", false), Landed::Yes);
}

#[test]
fn a_long_paste_shown_as_a_placeholder_has_landed_only_when_it_was_a_paste() {
    let screen = claude_with("[Pasted text #1 +1 lines]");
    assert_eq!(landed(&screen, &"x".repeat(2000), true), Landed::Yes);
    assert_eq!(landed(&screen, &"x".repeat(2000), false), Landed::No, "typed, not pasted: a placeholder is not the text");
    let codex = Screen::from_text("› [Pasted Content 2000 chars]\n\n  ? for shortcuts      100% context left");
    assert_eq!(landed(&codex, &"x".repeat(2000), true), Landed::Yes);
}

#[test]
fn a_question_that_appeared_after_typing_is_not_a_landing() {
    let screen = Screen::from_text(CLAUDE_PERMISSION);
    match landed(&screen, "hello", false) {
        Landed::Refused(r) => assert_eq!((r.pattern, r.kind), ("numbered-options", Kind::Choice)),
        other => panic!("{other:?}"),
    }
}
