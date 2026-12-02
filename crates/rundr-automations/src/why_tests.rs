//! What rundr says it sees in a terminal: the diagnosis, a capture and the fixtures a capture becomes.

use crate::screen::Screen;
use crate::why::{Kind, Observed, Steady, capture, diagnose, meets_expectation, parse};

const CLAUDE_IDLE: &str = include_str!("fixtures/screens/claude-idle.txt");
const CLAUDE_DRAFT: &str = include_str!("fixtures/screens/claude-draft.txt");
const CLAUDE_PERMISSION: &str = include_str!("fixtures/screens/claude-permission.txt");
const CODEX_IDLE: &str = include_str!("fixtures/screens/codex-idle.txt");
const OPENCODE_IDLE: &str = include_str!("fixtures/screens/opencode-idle.txt");
const OMP_IDLE: &str = include_str!("fixtures/screens/omp-idle.txt");

const NOW: i64 = 1_800_000_000_000;

/// A Claude Code terminal that reported `word` (and `kind`) a minute ago and shows `screen`.
fn claude(word: Option<&str>, kind: Option<&str>, screen: &str) -> Observed {
    Observed {
        address: "t3".into(),
        workspace: "herdr-core".into(),
        kind: Kind::Agent,
        program_key: "claude".into(),
        program: "Claude Code".into(),
        word: word.map(str::to_owned),
        report_kind: kind.map(str::to_owned),
        age: word.map(|_| 60_000),
        reported: word.is_some(),
        screen: Ok(Screen::from_text(screen).with_paste()),
        steady: Steady::Yes,
        expect: String::new(),
    }
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

fn says(text: &str, line: &str) -> bool {
    lines_of(text).iter().any(|l| l == line)
}

#[test]
fn an_idle_agent_at_its_empty_input_line_would_be_typed_into_in_every_mode() {
    let d = diagnose(claude(Some("idle"), None, CLAUDE_IDLE), NOW);
    let text = d.render();
    assert!(says(&text, "Terminal t3 in herdr-core: Claude Code (claude), an agent"), "{text}");
    assert!(says(&text, "Last status report idle, 1 min ago; a report was received") || says(&text, "Last status report idle, 60 s ago; a report was received"), "{text}");
    assert!(says(&text, "Screen normal input line: Claude Code and omp's"), "{text}");
    assert!(says(&text, "Input line Claude Code and omp's input line is showing"), "{text}");
    assert!(says(&text, "Input line empty yes"), "{text}");
    assert!(says(&text, "Screen steady yes (two looks, a moment apart, agree)"), "{text}");
    assert!(says(&text, "Bracketed paste on"), "{text}");
    assert!(d.decisions.iter().all(|d| d.types), "{text}");
    assert!(says(&text, "Automation in wait mode would type"), "{text}");
    assert!(says(&text, "Automation in enter mode would type, then press Enter once the text is seen on the input line"), "{text}");
    assert!(says(&text, "Your own send (ask the agent, send notes) would type"), "{text}");
    assert!(d.hint.is_none());
}

#[test]
fn a_dialog_on_the_screen_shows_the_matched_lines_and_what_each_mode_does_about_it() {
    let d = diagnose(claude(Some("idle"), None, CLAUDE_PERMISSION), NOW);
    let text = d.render();
    assert!(says(&text, "Screen refused by the pattern \"numbered-options\" (Claude Code is asking you to choose)"), "{text}");
    assert!(d.matched.len() == 3 && d.matched[0].contains("1. Yes"), "the numbered rows are quoted: {:?}", d.matched);
    assert!(says(&text, "Matched lines “❯ 1. Yes”"), "{text}");
    assert!(says(&text, "“3. No, and tell Claude what to do differently (esc)”"), "{text}");
    assert!(says(&text, "Automation in wait mode would wait: Claude Code is asking you to choose"), "{text}");
    assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"Claude Code in herdr-core is asking you to choose\" (Copy instead, Cancel)"), "{text}");
    assert!(d.decisions.iter().all(|d| !d.types));
}

#[test]
fn text_on_the_input_line_is_said_and_never_offered_to_be_typed_over() {
    let d = diagnose(claude(Some("idle"), None, CLAUDE_DRAFT), NOW);
    let text = d.render();
    assert!(says(&text, "Input line empty no: there is text on it"), "{text}");
    assert!(says(&text, "Automation in wait mode would wait: there is text on Claude Code's input line already"), "{text}");
    assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"There is already text on the input line\" (Copy instead, Cancel)"), "{text}");
}

#[test]
fn a_blocked_report_alone_is_enough_and_a_working_one_is_typed_to_only_by_a_person() {
    let text = diagnose(claude(Some("blocked"), Some("permission"), CLAUDE_IDLE), NOW).render();
    assert!(says(&text, "Last status report blocked, permission, 60 s ago; a report was received"), "{text}");
    assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"Claude Code in herdr-core is asking for permission\" (Copy instead, Cancel)"), "{text}");
    let working = diagnose(claude(Some("working"), None, CLAUDE_IDLE), NOW);
    assert!(!working.decisions[0].types && working.decisions[0].words == "would wait: Claude Code is working");
    assert!(working.decisions[2].types && working.decisions[2].words.starts_with("would type (an agent that is working"));
}

#[test]
fn a_screen_that_changed_between_two_looks_is_a_reason_in_every_mode() {
    let mut o = claude(Some("idle"), None, CLAUDE_IDLE);
    o.steady = Steady::No;
    let d = diagnose(o, NOW);
    assert!(d.decisions.iter().all(|d| !d.types && d.words.contains("screen is still changing")), "{:?}", d.decisions);
    assert!(says(&d.render(), "Screen steady no: it changed between two looks"));
    let mut o = claude(Some("idle"), None, CLAUDE_IDLE);
    o.steady = Steady::NotChecked;
    assert!(says(&diagnose(o, NOW).render(), "Screen steady not checked (one look)"));
}

/// An agent that never reported: nothing is typed by an automation, a person is offered "type anyway" (rundr cannot tell, it does not know of a dialog), and the text says what to do.
#[test]
fn an_agent_that_never_reports_says_what_to_do_about_it() {
    for (key, name, sentence) in [
        ("claude", "Claude Code", "There is no installer in rundr for this: Claude Code reports its own status when its terminal answers its probe, which herdr-core's does, so update Claude Code and do not run it inside tmux, screen or an ssh that hides escape codes."),
        ("codex", "Codex", "There is no installer in rundr for this: Codex reports its own status when its terminal answers its probe, which herdr-core's does, so update Codex and do not run it inside tmux, screen or an ssh that hides escape codes."),
        ("omp", "omp", "Turn on omp's own status report: run `omp config set terminal.programStatus true` (it is on by default), then start omp again."),
        ("opencode", "OpenCode", "There is no installer in rundr for OpenCode, and no setting is known that makes it report its status to a herdr-core terminal."),
    ] {
        let mut o = claude(None, None, CLAUDE_IDLE);
        o.kind = Kind::Silent;
        o.program_key = key.into();
        o.program = name.into();
        let d = diagnose(o, NOW);
        let text = d.render();
        assert!(says(&text, "Last status report none: no report was ever received"), "{text}");
        assert!(says(&text, &format!("Terminal t3 in herdr-core: {name} ({key}), a known agent program that has not reported a status")), "{text}");
        assert_eq!(d.hint.as_deref(), Some(sentence), "{key}");
        assert!(text.contains(sentence), "{key}: the answer says it");
        assert!(says(&text, &format!("Automation in wait mode would wait: {name} has not reported a status, so rundr cannot tell that it is at its input line")), "{text}");
        assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"rundr cannot tell what this terminal is doing\" (Copy instead, Type anyway, Cancel)"), "{text}");
    }
}

#[test]
fn a_terminal_that_is_not_an_agent_is_said_so_and_a_prompt_in_it_still_forbids_typing() {
    let mut o = claude(None, None, "wes@box ~/work/rundr $");
    o.kind = Kind::Other;
    o.program = "Shell".into();
    o.program_key = "shell".into();
    let text = diagnose(o.clone(), NOW).render();
    assert!(says(&text, "Terminal t3 in herdr-core: Shell (shell), not a known agent"), "{text}");
    assert!(says(&text, "Screen no known input line"), "{text}");
    assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"This terminal is not a known agent\" (Copy instead, Type anyway, Cancel)"), "{text}");
    o.screen = Ok(Screen::from_text("[sudo] password for dev:"));
    let text = diagnose(o, NOW).render();
    assert!(says(&text, "Your own send (ask the agent, send notes) would type nothing and ask: \"Shell in herdr-core is asking for a password\" (Copy instead, Cancel)"), "{text}");
}

#[test]
fn a_screen_that_could_not_be_read_is_said() {
    let mut o = claude(Some("idle"), None, CLAUDE_IDLE);
    o.screen = Err("the terminal went away".into());
    let d = diagnose(o, NOW);
    assert!(says(&d.render(), "Screen could not be read: the terminal went away"));
    assert!(d.decisions.iter().all(|d| !d.types && d.words.contains("could not read the screen")));
}

// ---- captures ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_capture_reads_back_as_what_was_seen_faint_text_and_modes_included() {
    for (name, text) in [("claude", CLAUDE_IDLE), ("codex", CODEX_IDLE), ("opencode", OPENCODE_IDLE), ("omp", OMP_IDLE), ("claude draft", CLAUDE_DRAFT), ("claude dialog", CLAUDE_PERMISSION)] {
        let mut seen = claude(Some("blocked"), Some("question"), text);
        seen.expect = "refuse:numbered-options".into();
        let file = capture(&seen);
        assert!(file.starts_with("rundr capture 1\n"), "{name}");
        assert!(file.contains("may hold private text"), "{name}: the file says what it holds");
        let back = parse(&file).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (a, b) = (seen.screen.as_ref().unwrap(), back.screen.as_ref().unwrap());
        // Trailing blank rows are not kept; everything that shows something is, with what is faint.
        assert_eq!(a.rows.iter().filter(|r| !r.text.is_empty()).count(), b.rows.iter().filter(|r| !r.text.is_empty()).count(), "{name}");
        for (x, y) in a.rows.iter().zip(&b.rows) {
            assert_eq!((&x.text, &x.solid), (&y.text, &y.solid), "{name}");
        }
        assert_eq!((a.paste, a.alt, a.scrolled), (b.paste, b.alt, b.scrolled), "{name}");
        assert_eq!((&back.word, &back.report_kind, back.age, back.reported, back.kind, &back.expect), (&seen.word, &seen.report_kind, seen.age, seen.reported, seen.kind, &seen.expect), "{name}");
        assert_eq!(diagnose(back, NOW).render().replace("one look", "x"), diagnose(Observed { steady: Steady::NotChecked, ..seen }, NOW).render().replace("one look", "x"), "{name}: the same verdict");
    }
}

#[test]
fn a_capture_without_the_header_or_the_separator_or_a_terminal_kind_is_refused_in_words() {
    assert!(parse("hello").unwrap_err().contains("not a rundr capture"));
    assert!(parse("rundr capture 1\nterminal: agent\n").unwrap_err().contains("\"---\""));
    assert!(parse("rundr capture 1\nprogram: x\n---\n> hi").unwrap_err().contains("terminal:"));
    assert!(parse("rundr capture 1\nthis is not a pair\n---\n").unwrap_err().contains("key: value"));
}

#[test]
fn a_captures_expectation_is_checked_against_what_the_screen_reads_as() {
    let mut o = claude(Some("idle"), None, CLAUDE_IDLE);
    assert!(meets_expectation(&o).unwrap_err().contains("no \"expect:\" line (add one: the screen reads as input-empty)"));
    o.expect = "input-empty".into();
    assert_eq!(meets_expectation(&o), Ok(()));
    o.expect = "input-text".into();
    assert_eq!(meets_expectation(&o).unwrap_err(), "expected input-text, the screen reads as input-empty");
    let mut o = claude(Some("idle"), None, CLAUDE_PERMISSION);
    o.expect = "refuse:numbered-options".into();
    assert_eq!(meets_expectation(&o), Ok(()));
}

/// Every capture in `fixtures/real/` is a fixture: a screen a real agent showed, with what a person who looked at it says it is (`expect:`). Copying a capture there (see `docs/automations.md`) makes this
/// test read it; it fails when the tables say otherwise.
#[test]
fn every_real_capture_reads_as_its_expect_line_says() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fixtures/real");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).expect("the folder of real captures exists") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "txt") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a capture reads");
        let o = parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        meets_expectation(&o).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        seen += 1;
    }
    eprintln!("{seen} real capture(s) checked");
}
