//! What rundr says it sees in a terminal and would do about it: the core's facts first, whether an unattended `terminal.send` would be attempted and how, the screen guard second.

use crate::gate::Cause;
use crate::report::Rest;
use crate::why::{Kind, Observed, diagnose};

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
        screen: Ok(screen.to_owned()),
    }
}

const IDLE: &str = "⏺ Done.\n\n╭────────────────────╮\n│ > ⟪Try \"fix lint\"⟫  │\n╰────────────────────╯\n  ? for shortcuts";
const ASKS: &str = "╭──────────────────────╮\n│ Do you want to proceed?\n│ ❯ 1. Yes\n│   2. No\n╰──────────────────────╯";

fn sends(d: &crate::why::Diagnosis) -> Vec<(&'static str, bool)> {
    d.decisions.iter().map(|d| (d.who, d.sends)).collect()
}

#[test]
fn an_idle_agent_is_sent_to_in_send_mode_and_a_hold_never_sends() {
    let d = diagnose(claude(Some("idle"), None, IDLE));
    assert!(d.report.is_none() && d.guard.is_none());
    assert_eq!(d.rest, Some(Rest::Idle));
    assert_eq!(sends(&d), [("Automation, hold mode", false), ("Automation, send mode", true), ("Your own send", true)]);
    let text = d.render();
    assert!(text.contains("would be attempted with if: \"idle\""), "{text}");
}

/// An agent that rests in `done` is sent to too, without `if` (the core has none for `done`), and the answer says so.
#[test]
fn a_done_agent_is_sent_to_in_send_mode_without_if_and_the_answer_says_why() {
    let d = diagnose(claude(Some("done"), None, IDLE));
    assert!(d.report.is_none() && d.guard.is_none());
    assert_eq!(d.rest, Some(Rest::Done));
    assert_eq!(sends(&d), [("Automation, hold mode", false), ("Automation, send mode", true), ("Your own send", true)]);
    let text = d.render();
    assert!(text.contains("would be attempted without if"), "{text}");
    assert!(text.contains("would call terminal.send without if (the core has none for done; never force)"), "{text}");
    assert!(text.contains("the history says so"), "{text}");
}

#[test]
fn the_cores_facts_come_before_the_screen() {
    let facts = diagnose(claude(Some("idle"), None, IDLE)).facts();
    let at = |what: &str| facts.iter().position(|(k, _)| k == what).unwrap_or_else(|| panic!("no row {what}: {facts:?}"));
    assert_eq!(at("Terminal"), 0);
    assert!(at("Status word") < at("Status age") && at("Status age") < at("Ever reported"));
    assert!(at("Ever reported") < at("Unattended send") && at("Unattended send") < at("Screen guard"));
}

#[test]
fn an_agent_that_never_reported_is_not_sent_to_unattended_and_a_persons_send_asks_first() {
    let mut o = claude(None, None, IDLE);
    o.kind = Kind::Silent;
    let d = diagnose(o);
    assert_eq!(d.report.as_ref().map(|w| w.cause), Some(Cause::Unknown));
    assert!(d.hint.is_some(), "what to do about a terminal that never reports");
    assert_eq!(sends(&d), [("Automation, hold mode", false), ("Automation, send mode", false), ("Your own send", false)]);
    assert!(d.render().contains("the core has never had a report from it"));
}

#[test]
fn a_terminal_that_is_not_an_agent_is_not_sent_to_unattended_and_a_persons_send_asks_first() {
    let mut o = claude(None, None, "wes@box ~/work $");
    o.kind = Kind::Other;
    o.program = "zsh".into();
    let d = diagnose(o);
    assert_eq!(d.report.as_ref().map(|w| w.cause), Some(Cause::NotAgent));
    assert_eq!(sends(&d), [("Automation, hold mode", false), ("Automation, send mode", false), ("Your own send", false)]);
}

#[test]
fn a_working_or_blocked_agent_waits_unattended_and_a_persons_send_is_the_cores_to_refuse() {
    for (word, kind) in [("working", None), ("blocked", Some("permission")), ("error", None)] {
        let d = diagnose(claude(Some(word), kind, IDLE));
        assert!(d.report.is_some(), "{word}");
        assert_eq!(sends(&d), [("Automation, hold mode", false), ("Automation, send mode", false), ("Your own send", true)], "{word}: a person's send makes the call and the core decides (blocked is refused, never forced)");
    }
}

#[test]
fn a_dialog_on_the_screen_holds_an_unattended_message_whatever_the_status_says() {
    let d = diagnose(claude(Some("idle"), None, ASKS));
    assert!(d.report.is_none());
    assert_eq!(d.guard.map(|g| g.pattern), Some("numbered-options"));
    assert_eq!(sends(&d)[1], ("Automation, send mode", false));
    assert!(!d.matched.is_empty());
    let mut o = claude(Some("idle"), None, IDLE);
    o.screen = Err("the terminal went away".into());
    assert_eq!(sends(&diagnose(o))[1], ("Automation, send mode", false), "a screen that cannot be read is not a screen that asks nothing");
}
