//! The grammar's rules that keep a cut-short command from changing something, and the token that prints nowhere.

use crate::cli::{Verb, assignee, parse, render};
use crate::{Actor, Board, Command, Reply};

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn a_command_cut_short_is_usage_and_changes_nothing() {
    // `needs` takes the tasks or --none, never neither; `assign` a profile or --pool, never neither or both
    assert!(parse(&words("tasks needs 814")).is_err());
    assert!(parse(&words("tasks needs 814 --none 812")).is_err());
    assert!(parse(&words("tasks assign 814")).is_err());
    assert!(parse(&words("tasks assign 814 fixer --pool")).is_err());
    assert!(parse(&words("tasks complete")).is_err());
    assert!(parse(&words("tasks claim 812 --lease 10s")).is_err());
    assert!(parse(&words("tasks claim 812 --lease 2h")).is_err());
    assert_eq!(parse(&words("tasks needs 814 --none")).unwrap().verb, Verb::Needs { id: "814".into(), needs: vec![] });
    assert_eq!(parse(&words("tasks claim 812 --lease 1h")).unwrap().verb, Verb::Claim { id: "812".into(), lease_ms: Some(3_600_000) });
}

#[test]
fn the_claims_token_prints_nowhere_json_included() {
    let mut b = Board::new();
    let a = Actor::person("julian");
    b.apply(Command::TaskCreate { channel: "work".into(), text: "one".into(), labels: Default::default(), needs: vec![], assign: None, client_id: None }, &a, 1).unwrap();
    let (reply, _) = b.apply(Command::Claim { id: "1".into(), lease_ms: None, token: "the-secret-token".into() }, &a, 2).unwrap();
    assert!(matches!(reply, Reply::Claim { .. }));
    let inv = parse(&words("tasks claim 1 --json")).unwrap();
    for json in [false, true] {
        let (out, code) = render(&inv, &Ok(reply.clone()), json);
        assert_eq!(code, 0);
        assert!(!out.contains("the-secret-token"), "{out}");
    }
}

#[test]
fn a_refusal_exits_1_and_names_the_way_out() {
    let mut b = Board::new();
    let a = Actor::person("julian");
    b.apply(Command::TaskCreate { channel: "work".into(), text: "one".into(), labels: Default::default(), needs: vec![], assign: None, client_id: None }, &a, 1).unwrap();
    let err = b.apply(Command::Complete { id: "1".into(), epoch: 1, token: "x".into(), result: None }, &a, 2).unwrap_err();
    let inv = parse(&words("tasks complete 1")).unwrap();
    let (out, code) = render(&inv, &Err(err), false);
    assert_eq!(code, 1);
    assert!(out.contains("rundr board tasks claim 1"), "{out}");
}

#[test]
fn extra_words_are_usage_so_a_text_is_never_cut_short() {
    for line in [
        "tasks fail 812 tests broke on CI",
        "post work hello world",
        "reply 5 on it now",
        "tasks release 12 13",
        "tasks block 5 needs input please",
        "tasks cancel 5 no longer needed",
        "tasks complete 5 all green now",
        "tasks claim 12 13",
        "tasks unblock 5 6",
        "tasks renew 5 6",
        "read 5 6",
        "tasks assign 5 fixer claude",
        "tasks create work text more",
        "tasks needs 5 --none 6",
        "tasks claim --ready work web",
        "tasks work web",
    ] {
        let err = parse(&words(line)).expect_err(line);
        assert!(err.words.contains("takes") || err.words.contains("lists"), "{line}: {}", err.words);
    }
    // quoted, they are one word each
    let quoted = ["tasks", "fail", "812", "tests broke on CI"].map(str::to_owned);
    assert_eq!(parse(&quoted).unwrap().verb, Verb::Fail { id: "812".into(), reason: "tests broke on CI".into() });
}

#[test]
fn a_flag_a_verb_does_not_take_is_usage_not_dropped() {
    for line in [
        "tasks complete 5 --lease 1h",
        "tasks release 5 --ready",
        "tasks claim 5 --from x --wait 10m",
        "tasks claim 5 --label a=b",
        "tasks renew 5 --kind x",
        "tasks fail 5 why --needs 3",
        "tasks needs 5 6 --pool",
        "tasks assign 5 fixer --none",
        "tasks --lease 1h",
        "tasks create work text --lease 1h",
        "tasks create 5 --label a=b",
        "post work hi --label a=b",
        "tasks claim --ready work --kind x",
    ] {
        let err = parse(&words(line)).expect_err(line);
        assert!(err.words.contains("takes no") || err.words.contains("takes --needs"), "{line}: {}", err.words);
    }
    assert!(parse(&words("tasks claim --ready work --label a=b --from julian --wait 1m --lease 5m --json --as claude")).is_ok());
    assert_eq!(parse(&words("tasks create 5 --needs 3 --for fixer")).unwrap().verb, Verb::CreateOf { id: "5".into(), needs: vec!["3".into()], assign: Some("fixer".into()) });
}

#[test]
fn a_word_after_tasks_is_a_command_or_a_channel_by_the_rule() {
    // the rule: a channel is a path of words without spaces (`work`, `work/web`, `work/` for all under it), and a word of five letters or more one letter from a command is a misspelt command
    for typo in ["claimm", "relase", "cancle", "blokc", "assing"] {
        let err = parse(&words(&format!("tasks {typo}"))).expect_err(typo);
        assert!(err.words.contains("did you mean"), "{typo}: {}", err.words);
    }
    for channel in ["work", "work/web", "work/", "claimm/", "mail", "chat"] {
        assert!(matches!(parse(&words(&format!("tasks {channel}"))).unwrap().verb, Verb::Tasks { channel: Some(c), .. } if c == channel), "{channel}");
    }
    assert!(parse(&words("tasks /work")).is_err());
}

#[test]
fn a_bare_word_assigns_to_a_profile_of_the_caller_and_a_whole_id_as_it_is() {
    let wes = Actor::person("Wes");
    assert_eq!(assignee(&wes, "Fixer"), "local:user:wes+fixer");
    assert_eq!(assignee(&Actor::agent("wes", "claude", None), "fixer"), "local:user:wes+fixer");
    assert_eq!(assignee(&wes, "local:user:eve+claude"), "local:user:eve+claude");
}
