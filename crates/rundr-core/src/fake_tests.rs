//! The fake core against what was measured of herdr-core 0.1.22 (an isolated real core, with its own HOME and config), so that the tests that run against it hold for the real
//! one: the size a terminal has, and delivery as `terminal.send` does it (the person's draft, the quiet pause, held keys, the refusals, the answer's fields), `terminal.run` with a template.
//! `examples/send_conformance.rs` runs the same scenarios against a real core.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::calls::{CoreError, If, Kind, SendOptions, Start, WaitOptions};
use crate::fake::{self, DEFAULT_SIZE, Options, TemplateFile, Timing};
use crate::hc::Core;

fn display() -> Value {
    json!({ "fg": "#ffffff", "bg": "#000000", "cursor": "#ffffff" })
}

fn started(argv: &[&str]) -> (std::sync::Arc<Core>, fake::Fake, String) {
    let (core, fake) = fake::start(Options { machines: vec!["vps".into()], ..Options::default() }).expect("a fake core");
    let address = core.run(argv.iter().map(|a| (*a).to_owned()).collect(), Some("/".into()), json!({ "herdr.space": "sp1" }), None).expect("a terminal");
    (core, fake, address)
}

/// A terminal with no program of its own that reports `state` as an agent would.
fn agent(state: &str) -> (std::sync::Arc<Core>, fake::Fake) {
    let (core, fake) = fake::start(Options { machines: vec!["vps".into()], ..Options::default() }).expect("a fake core");
    fake.add_terminal("t1", &["claude"], "/", json!({}));
    if !state.is_empty() {
        fake.report("t1", "claude-code", state);
    }
    (core, fake)
}

#[test]
fn a_terminal_is_as_small_as_its_smallest_viewer_and_a_viewer_at_its_own_size_changes_nothing() {
    let (core, fake, t) = started(&["sleep", "30"]);
    assert_eq!(fake.size(&t), DEFAULT_SIZE, "nobody views it: 200 by 120, as the real core measured");
    let a = core.attach(&t, 100, 30, display()).expect("attach");
    assert_eq!(fake.size(&t), (100, 30), "a viewer sets it to its own size");
    let b = core.attach_with_history(&t, 100, 30, 0, display()).expect("a second viewer at the same size");
    assert_eq!(fake.size(&t), (100, 30));
    assert_eq!(fake.size_changes(&t), vec![(100, 30)], "the second viewer, at the terminal's own size, did not resize it");
    core.detach(b.channel);
    let c = core.attach(&t, 60, 20, display()).expect("a smaller viewer");
    assert_eq!(fake.size(&t), (60, 20), "the smallest viewer wins for everybody");
    core.detach(c.channel);
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.size(&t) == (100, 30)), "and it grows back when that viewer leaves");
    core.detach(a.channel);
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.size(&t) == DEFAULT_SIZE && f.viewers(&t) == 0));
}

#[test]
fn a_program_that_runs_reports_itself_once_it_is_up_and_what_is_sent_reaches_it_as_a_paste_and_a_return() {
    let (core, fake) = fake::start(Options { ready: "READY".into(), report: Some("claude".into()), ..Options::default() }).expect("a fake core");
    let address = core.run(vec!["sh".into(), "-c".into(), "echo READY; line=$(dd bs=1 count=9 2>/dev/null); echo got:$line".into()], Some("/".into()), json!({}), None).expect("a terminal");
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.live()["terminals"][0]["reported"] == true), "the report follows the program's own output");
    assert_eq!(fake.live()["terminals"][0]["status"]["app"], "claude");
    core.send(&address, "hi there", &SendOptions::default()).expect("sent");
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.screen(&address).contains("got:hi there")), "the program read what was sent, then Enter: {}", fake.screen(&address));
}

/// What the real core did in each of these cases (`lab/exp1.out`): the answer's fields, and which refusal comes first.
#[test]
fn send_answers_with_the_status_it_went_in_on_whether_it_started_and_the_turn_and_refuses_in_the_cores_order() {
    let (core, fake) = agent("idle");
    let sent = core.send("t1", "hello", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() }).expect("idle, if idle");
    assert_eq!((sent.status.as_deref(), sent.started, sent.turn), (Some("idle"), Some(false), 0), "went in on idle; the program did not go working within the window");
    assert_eq!(fake.typed("t1"), b"hello\r", "a program with no bracketed paste is given the text raw, then Enter");
    fake.report("t1", "claude-code", "working");
    let sent = core.send("t1", "again", &SendOptions { only_if: Some(If::Working), ..SendOptions::default() }).expect("working, if working");
    assert_eq!((sent.status.as_deref(), sent.started), (Some("working"), Some(true)));
    let mismatch = core.send("t1", "x", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() }).expect_err("working is not idle");
    assert_eq!(mismatch.kind(), Some(&Kind::StatusMismatch));
    assert!(mismatch.to_string().contains("working, not idle"), "{mismatch}");

    fake.block("t1", "claude-code", "permission");
    for options in [SendOptions::default(), SendOptions { only_if: Some(If::Idle), ..SendOptions::default() }, SendOptions { only_if: Some(If::Working), ..SendOptions::default() }] {
        assert_eq!(core.send("t1", "x", &options).expect_err("blocked").kind(), Some(&Kind::Blocked), "blocked wins over `if`: {options:?}");
    }
    let typed = fake.typed("t1").len();
    let forced = core.send("t1", "forced", &SendOptions { force: true, ..SendOptions::default() }).expect("force types into a blocked program");
    assert_eq!(forced.status.as_deref(), Some("blocked"));
    assert!(fake.typed("t1").len() > typed);

    fake.add_terminal("t2", &["sh"], "/", json!({}));
    let silent = core.send("t2", "x", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() }).expect_err("a program that never reported is never idle");
    assert_eq!(silent.kind(), Some(&Kind::StatusMismatch));
    assert!(silent.to_string().contains("silent, not idle"), "{silent}");
    let plain = core.send("t2", "hi", &SendOptions::default()).expect("without `if` the core types anyway");
    assert_eq!((plain.status, plain.started, plain.turn), (None, None, 0), "status null: it never said; started null: nobody can tell");

    assert_eq!(core.send("t99", "x", &SendOptions::default()).expect_err("no such terminal").kind(), Some(&Kind::NotFound));
    assert_eq!(core.send("nowhere/t1", "x", &SendOptions::default()).expect_err("no such machine").kind(), Some(&Kind::MachineUnknown));
    fake.add_terminal("vps/t1", &["claude"], "/srv", json!({}));
    fake.machine_down("vps", "the connection to vps dropped");
    let down = core.send("vps/t1", "x", &SendOptions::default()).expect_err("the machine is down");
    assert_eq!(down.kind(), Some(&Kind::Unavailable));
    assert!(down.to_string().contains("the connection to vps dropped"), "{down}");
    core.call("terminal.kill", json!({ "terminal": "t2" })).expect("kill");
    assert_eq!(core.send("t2", "x", &SendOptions::default()).expect_err("it has finished").kind(), Some(&Kind::Finished));
}

#[test]
fn text_is_pasted_in_brackets_where_the_program_asked_and_only_the_paste_end_is_taken_out_of_it() {
    let (core, fake) = agent("idle");
    fake.paint("t1", b"\x1b[?2004h> ".to_vec());
    core.send("t1", "line1\nline2\r\x03x\x1b[31mred\x1b[201~tail", &SendOptions::default()).expect("sent");
    // The core does not make the text safe (a newline, a carriage return, an escape go through as they are): whoever sends makes it one plain line. Only the paste end cannot end the paste early.
    assert_eq!(String::from_utf8_lossy(&fake.typed("t1")), "\u{1b}[200~line1\nline2\r\u{3}x\u{1b}[31mredtail\u{1b}[201~\r");
}

#[test]
fn a_draft_holds_a_send_until_the_person_sends_or_clears_it_or_the_draft_wait_has_passed() {
    let timing = Timing { draft_wait: Duration::from_millis(400), quiet: Duration::from_millis(40), ..Timing::fast() };
    let sent_after = |keys: &[&[u8]], then: Option<&[u8]>, after: Duration| {
        let (core, fake) = fake::start(Options { timing, ..Options::default() }).expect("a fake core");
        fake.add_terminal("t1", &["claude"], "/", json!({}));
        fake.report("t1", "claude-code", "idle");
        let viewer = core.attach("t1", 100, 30, display()).expect("the person's own viewer");
        for k in keys {
            core.input(viewer.channel, k);
        }
        let begun = Instant::now();
        let worker = {
            let core = core.clone();
            std::thread::spawn(move || core.send("t1", "AUTO", &SendOptions::default()).map(|_| Instant::now()))
        };
        std::thread::sleep(after);
        if let Some(keys) = then {
            core.input(viewer.channel, keys);
        }
        let done = worker.join().expect("the send ran").expect("delivered");
        let typed = String::from_utf8_lossy(&fake.typed("t1")).into_owned();
        (done.duration_since(begun), typed)
    };
    let (took, typed) = sent_after(&[b"abc"], Some(b"\r"), Duration::from_millis(100));
    assert!(took >= Duration::from_millis(100) && took < Duration::from_millis(300), "a draft the person sends lets it through at once after: {took:?}");
    assert_eq!(typed, "abc\rAUTO\r", "the person's line went first, then the message");
    let (took, typed) = sent_after(&[b"abc"], Some(b"\x03"), Duration::from_millis(100));
    assert!(took < Duration::from_millis(300), "a draft the person clears too: {took:?}");
    assert_eq!(typed, "abc\u{3}AUTO\r");
    let (took, _) = sent_after(&[b"abc"], None, Duration::ZERO);
    assert!(took >= Duration::from_millis(400), "a draft left alone holds it for the draft wait: {took:?}");
    let (took, _) = sent_after(&[b"q\r"], None, Duration::ZERO);
    assert!(took >= Duration::from_millis(40) && took < Duration::from_millis(300), "no draft: the quiet pause only: {took:?}");
    let (took, _) = sent_after(&[], None, Duration::ZERO);
    assert!(took < Duration::from_millis(100), "nobody typed: no wait but the two writes: {took:?}");
}

#[test]
fn keys_pressed_between_the_paste_and_the_return_are_held_and_come_after_it() {
    let timing = Timing { paste_gap: Duration::from_millis(200), ..Timing::fast() };
    let (core, fake) = fake::start(Options { timing, ..Options::default() }).expect("a fake core");
    fake.add_terminal("t1", &["claude"], "/", json!({}));
    fake.report("t1", "claude-code", "idle");
    let viewer = core.attach("t1", 100, 30, display()).expect("a viewer");
    let worker = {
        let core = core.clone();
        std::thread::spawn(move || core.send("t1", "AUTO", &SendOptions::default()))
    };
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.typed("t1").starts_with(b"AUTO")), "the paste is in");
    core.input(viewer.channel, b"Z");
    worker.join().expect("ran").expect("delivered");
    assert_eq!(String::from_utf8_lossy(&fake.typed("t1")), "AUTO\rZ", "Z waited for the Enter of the delivery");
}

#[test]
fn a_wait_ends_when_the_turn_a_send_started_ends_and_a_timeout_is_a_check_in() {
    let (core, fake) = agent("idle");
    fake.add_terminal("t2", &["sh"], "/", json!({}));
    let sent = {
        let core = core.clone();
        std::thread::spawn(move || core.send("t1", "go", &SendOptions { wait: true, timeout: Some(5.0), caller: Some("rundr".into()), ..SendOptions::default() }))
    };
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.typed("t1") == b"go\r"));
    fake.report("t1", "claude-code", "working");
    std::thread::sleep(Duration::from_millis(30));
    fake.report("t1", "claude-code", "idle");
    let sent = sent.join().expect("ran").expect("delivered");
    let wait = sent.wait.expect("with wait, how the turn ended");
    assert!(wait.ended && wait.reason == "status" && wait.status.as_deref() == Some("idle") && wait.turn == 1, "{wait:?}");
    let silent = core.wait("t2", &WaitOptions { timeout: Some(0.1), ..WaitOptions::default() }).expect("a check-in");
    assert!(!silent.ended && silent.reason == "timeout" && silent.status.is_none(), "a program that never reported is working until it exits: {silent:?}");
    assert!(core.wait("t1", &WaitOptions::default()).expect("idle: at once").ended);
}

#[test]
fn a_template_run_sends_its_body_and_the_task_as_the_first_message_once_the_agent_has_reported() {
    let template = TemplateFile { name: "reviewer".into(), description: "reviews".into(), command: "echo READY; line=$(dd bs=1 count=28 2>/dev/null); echo got:$line".into(), body: "You review.".into() };
    let (core, fake) = fake::start(Options { ready: "READY".into(), report: Some("claude".into()), templates: vec![template], ..Options::default() }).expect("a fake core");
    assert_eq!(core.templates().expect("listed")[0].name, "reviewer");
    let started = core.run_template("reviewer", "check src/a.rs", Start { cwd: Some("/".into()), labels: [("rundr.automation".to_owned(), "auto-1".to_owned())].into(), no_notify: true, ..Start::default() }).expect("started");
    let first = started.first_message.expect("a template run says whether the first message went in");
    assert!(first.sent, "{first:?}");
    let run = fake.runs().pop().expect("a run");
    assert_eq!((run.template.as_deref(), run.first.as_deref(), run.no_notify, run.parent), (Some("reviewer"), Some("You review.\n\ncheck src/a.rs"), true, None));
    assert_eq!(run.labels["rundr.automation"], "auto-1");
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.screen(&started.address).contains("got:You review.")), "{}", fake.screen(&started.address));
    let taken = core.start(&Start { argv: vec!["sleep".into(), "30".into()], name: Some("one".into()), ..Start::default() }).expect("named");
    let again = core.start(&Start { argv: vec!["sleep".into(), "30".into()], name: Some("one".into()), ..Start::default() }).expect_err("a name is unique among live terminals");
    assert_eq!((taken.address.is_empty(), again.kind()), (false, Some(&Kind::NameTaken)));
}

#[test]
fn a_template_whose_agent_never_reports_is_started_and_says_its_first_message_was_not_sent() {
    let template = TemplateFile { name: "quiet".into(), description: String::new(), command: "sleep 30".into(), body: "Hi.".into() };
    let timing = Timing { ready_within: Duration::from_millis(100), ..Timing::fast() };
    let (core, fake) = fake::start(Options { templates: vec![template], timing, ..Options::default() }).expect("a fake core");
    let started = core.run_template("quiet", "", Start::default()).expect("started");
    let first = started.first_message.expect("said");
    assert!(!first.sent && first.reason.is_some(), "{first:?}");
    assert!(fake.typed(&started.address).is_empty(), "nothing was sent to a program that never reported");
}

#[test]
fn labels_are_set_and_removed_and_the_screen_reads_as_text() {
    let (core, fake) = agent("idle");
    fake.paint("t1", b"\x1b[2J\x1b[Hlabagent ready\r\n> go".to_vec());
    let record = core.label("t1", &[("rundr.main", "1"), ("x", "y")]).expect("labelled");
    assert_eq!(record["labels"], json!({ "rundr.main": "1", "x": "y" }));
    assert_eq!(core.label("t1", &[("rundr.main", "")]).expect("removed")["labels"], json!({ "x": "y" }));
    assert_eq!(core.label("t99", &[("a", "b")]).expect_err("gone").kind(), Some(&Kind::NotFound));
    let read = core.read("t1", 0).expect("read");
    assert_eq!((read.text.as_str(), read.how.as_str(), read.complete), ("labagent ready\n> go", "screen", true));
    assert_eq!(core.get("t1").expect("get")["address"], "t1", "the record itself, not wrapped");
}

#[test]
fn a_core_without_a_method_is_told_so_with_the_version_to_update_to() {
    let (core, _fake) = fake::start(Options { version: Some("0.1.9".into()), lacks: vec!["terminal.send".into()], ..Options::default() }).expect("a fake core");
    let missing = core.send("t1", "x", &SendOptions::default()).expect_err("this core has no send");
    assert!(matches!(missing, CoreError::Missing { .. }));
    assert_eq!(missing.to_string(), format!("herdr-core 0.1.9 does not have terminal.send: update it (rundr needs {} or newer)", crate::hc::core_min()));
}
