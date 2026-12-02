//! What an agent's own report says about whether it is at its input line: the positive rule, and the staleness bound.

use crate::report::{EXPLAINED, Output, Report, STALE_AFTER, ready};

const NOW: i64 = 1_800_000_000_000;

fn report(word: Option<&str>, kind: Option<&str>) -> Report {
    Report { name: "Claude Code".into(), word: word.map(str::to_owned), kind: kind.map(str::to_owned), since: word.map(|_| NOW - 60_000), output: None }
}

#[test]
fn only_idle_and_done_are_at_the_input_line() {
    assert_eq!(ready(&report(Some("idle"), None)), Ok(()));
    assert_eq!(ready(&report(Some("done"), None)), Ok(()));
}

#[test]
fn every_other_report_is_a_reason_in_words() {
    for (word, kind, why) in [
        (None, None, "Claude Code has not reported a status, so rundr cannot tell that it is at its input line"),
        (Some("working"), None, "Claude Code is working"),
        (Some("blocked"), Some("permission"), "Claude Code is asking for permission"),
        (Some("blocked"), Some("question"), "Claude Code is asking a question"),
        (Some("blocked"), Some("auth"), "Claude Code needs you to sign in"),
        (Some("blocked"), None, "Claude Code is waiting for your answer"),
        (Some("error"), None, "Claude Code reported an error and may be waiting for you"),
        (Some("thinking-hard"), None, "Claude Code reported a status rundr does not know (thinking-hard)"),
    ] {
        assert_eq!(ready(&report(word, kind)), Err(why.to_owned()));
    }
}

#[test]
fn a_word_with_no_time_cannot_be_trusted() {
    let mut r = report(Some("idle"), None);
    r.since = None;
    assert_eq!(ready(&r), Err("Claude Code's status has no time, so rundr cannot tell how old it is".to_owned()));
}

#[test]
fn a_report_that_the_terminals_output_has_overtaken_is_stale_past_the_bound() {
    let mut r = report(Some("idle"), None);
    let since = r.since.expect("a time");
    r.output = Some(since + STALE_AFTER);
    assert_eq!(ready(&r), Ok(()), "output within the bound of the report is the end of the turn, not news");
    r.output = Some(since + STALE_AFTER + 1);
    assert_eq!(ready(&r), Err("Claude Code's status (idle) is 10 s older than what its terminal has shown since".to_owned()));
    r.output = Some(since + 5 * 60_000);
    assert_eq!(ready(&r), Err("Claude Code's status (idle) is 5 min older than what its terminal has shown since".to_owned()));
    r.output = Some(since - 5_000);
    assert_eq!(ready(&r), Ok(()), "output before the report is what the report describes");
    r.output = None;
    assert_eq!(ready(&r), Ok(()), "a terminal the host does not show has no clock: the screen's own checks stand in");
}

#[test]
fn output_that_a_keystroke_a_resize_or_an_attach_explains_is_not_the_agents() {
    let mut o = Output::default();
    assert_eq!(o.agent(), None);
    o.bytes(NOW);
    assert_eq!(o.agent(), Some(NOW), "bytes with nothing to explain them are the agent's");
    o.explained(NOW + 1_000);
    o.bytes(NOW + 1_000 + EXPLAINED - 1);
    assert_eq!(o.agent(), Some(NOW), "the echo of a keystroke");
    o.bytes(NOW + 1_000 + EXPLAINED);
    assert_eq!(o.agent(), Some(NOW + 1_000 + EXPLAINED), "once the explanation has run out");
}
