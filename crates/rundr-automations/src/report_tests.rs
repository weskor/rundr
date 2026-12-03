//! What the core's record says about whether an agent is at rest: the positive rule (`idle` and `done`, nothing else), and every other word as a reason in words.

use crate::gate::{Ask, Cause};
use crate::report::{Rest, Report, age, judge};

fn report(word: Option<&str>, kind: Option<&str>) -> Report {
    Report { name: "Claude Code".into(), word: word.map(str::to_owned), kind: kind.map(str::to_owned) }
}

/// `done` is an agent that ended its turn and waits for the next prompt: an automation that waited for `idle` alone would wait for ever on one that rests there.
#[test]
fn idle_and_done_put_an_agent_at_rest_and_each_says_which() {
    assert_eq!(judge(&report(Some("idle"), None)), Ok(Rest::Idle));
    assert_eq!(judge(&report(Some("done"), None)), Ok(Rest::Done));
}

/// After a send to a `done` agent the core's word says whether it was still at rest (`if` cannot ask that of the core for `done`).
#[test]
fn a_send_to_a_done_agent_is_in_rest_only_on_done_or_idle() {
    for (status, kept) in [(Some("done"), true), (Some("idle"), true), (Some("working"), false), (Some("error"), false), (Some("blocked"), false), (Some("anything"), false), (None, false)] {
        assert_eq!(Rest::Done.kept_in(status), kept, "{status:?}");
    }
    assert!(Rest::Idle.kept_in(Some("working")), "`if: idle` is the core's own refusal: an answer on idle is the one the core gave");
}

#[test]
fn every_word_that_is_not_rest_is_a_reason_in_words_and_of_a_kind() {
    for (word, kind, cause, why) in [
        (None, None, Cause::Unknown, "Claude Code has not reported a status, so rundr cannot tell that it is at its input line"),
        (Some("working"), None, Cause::Working, "Claude Code is working"),
        (Some("blocked"), Some("permission"), Cause::Asks(Ask::Permission), "Claude Code is asking for permission"),
        (Some("blocked"), Some("question"), Cause::Asks(Ask::Question), "Claude Code is asking a question"),
        (Some("blocked"), Some("auth"), Cause::Asks(Ask::SignIn), "Claude Code needs you to sign in"),
        (Some("blocked"), None, Cause::Asks(Ask::Answer), "Claude Code is waiting for your answer"),
        (Some("error"), None, Cause::Asks(Ask::Failed), "Claude Code reported an error and may be waiting for you"),
        (Some("thinking-hard"), None, Cause::Unknown, "Claude Code reported a status rundr does not know (thinking-hard)"),
    ] {
        let got = judge(&report(word, kind)).expect_err(&format!("{word:?} is not at rest"));
        assert_eq!((got.cause, got.words.as_str()), (cause, why), "{word:?} {kind:?}");
    }
}

#[test]
fn ages_read_in_the_unit_that_fits() {
    assert_eq!(age(12_000), "12 s");
    assert_eq!(age(5 * 60_000), "5 min");
    assert_eq!(age(3 * 3_600_000), "3 h");
}
