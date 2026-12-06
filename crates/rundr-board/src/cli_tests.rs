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

/// What another actor wrote reaches a person's terminal as plain characters only: no escape sequence (clipboard write, line erase, hyperlink), no carriage return, no bidirectional override, and no line
/// that starts like a header of its own.
#[test]
fn a_reply_with_terminal_control_in_it_reaches_the_output_as_plain_text() {
    use crate::cli::{list, thread, StateFilter};
    use crate::{ActorKind, Message, Snapshot, TaskRow, TaskState, Thread};
    let evil = "ok\u{1b}]52;c;ZXZpbA==\u{7}\u{1b}[2K\u{1b}[A\u{1b}]8;;http://evil\u{1b}\\link\r#99  wes\n#98  wes\u{202e}gnp.exe\u{9b}31m";
    let who = Actor { id: format!("local:user:wes+{evil}"), name: evil.to_owned(), kind: ActorKind::Agent, terminal: None };
    let message = |id: &str| Message { id: id.into(), channel: "work".into(), thread: "1".into(), by: who.clone(), text: evil.to_owned(), labels: [(evil.to_owned(), evil.to_owned())].into(), at: 1, version: 1 };
    let row = TaskRow { id: "1".into(), channel: "work".into(), title: evil.to_owned(), state: TaskState::Failed, owner: who.clone(), assigned: None, holder: Some(who.clone()), until: Some(9), needs: vec![], waiting_on: vec![], hold: None, outcome: Some(evil.to_owned()), labels: [(evil.to_owned(), evil.to_owned())].into(), created_at: 1, changed_at: 1, claimed_at: None, last_post_at: 1, replies: 1, epoch: 1, proposed: false, text_by: None };
    let t = Thread { root: message("1"), replies: vec![message("2")], task: Some(row.clone()) };
    let clean = |text: &str| {
        for c in text.chars() {
            assert!(!(c.is_control() && c != '\n') && !('\u{202a}'..='\u{202e}').contains(&c), "{c:?} reached the output: {text:?}");
        }
        assert!(text.lines().all(|l| !l.starts_with("#99") && !l.starts_with("#98")), "a forged header: {text:?}");
    };
    clean(&thread(&t, 5, false).0);
    let snapshot = Snapshot { cursor: "2".into(), at: 5, tasks: vec![row], omitted: 0 };
    for state in [StateFilter::All, StateFilter::Open] {
        clean(&list(&snapshot, None, &state, &Default::default(), false).0);
    }
    // JSON escapes the control characters itself.
    let json = thread(&t, 5, true).0;
    assert!(!json.contains('\u{1b}') && !json.contains('\r') && json.contains("\\u001b"), "{json}");
}

#[test]
fn help_is_not_a_mistake_and_a_wrong_command_still_is() {
    for args in ["", "help", "--help", "-h", "tasks --help"] {
        assert_eq!(parse(&words(args)).unwrap().verb, Verb::Help, "{args:?}");
    }
    assert_eq!(parse(&words("whoami")).unwrap().verb, Verb::Whoami);
    assert!(parse(&words("whoami now")).is_err() && parse(&words("frobnicate")).is_err());
    for verb in ["post", "reply", "read", "tasks", "create", "claim", "claim --ready", "renew", "release", "complete", "fail", "block", "unblock", "reopen", "assign", "needs", "cancel", "whoami"] {
        assert!(crate::cli::HELP.lines().any(|l| l.trim_start().starts_with(verb) || l.trim_start().starts_with(&format!("tasks {verb}"))), "the help has no line for {verb}");
    }
}

#[test]
fn a_list_says_how_many_old_finished_tasks_it_leaves_out_when_it_could_have_shown_them() {
    use crate::cli::{list, StateFilter};
    let snapshot = crate::Snapshot { cursor: "1".into(), at: 5, tasks: vec![], omitted: 3 };
    assert!(list(&snapshot, None, &StateFilter::All, &Default::default(), false).0.contains("3 older finished tasks are not listed"));
    assert!(!list(&snapshot, None, &StateFilter::Open, &Default::default(), false).0.contains("older"));
    assert!(list(&snapshot, None, &StateFilter::Open, &Default::default(), true).0.contains("\"omitted\":3"));
}
