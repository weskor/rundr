//! `rundr show` end to end with no window: the engine over a fake core, the command line through its socket, the file a window reads, and the person's answer given the way the window gives it.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

use rundr_automations::cli::Io;
use rundr_automations::client::Client;
use rundr_automations::engine::{By, Command, Reply};
use rundr_automations::ipc::{self, Ask};
use rundr_automations::showfile;
use rundr_show::{Answer, Did, Given};

use crate::common::*;

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Said {
    code: i32,
    out: String,
    err: String,
}

/// The clock's step that lets a terminal show again.
const MIN_GAP: i64 = rundr_show::MIN_SHOW_GAP_MS as i64;
const GO: &str = r#"{ "root": "go", "elements": { "go": { "type": "Button", "props": { "label": "Go ahead" } } } }"#;
const OTHER: &str = r#"{ "root": "page", "elements": { "page": { "type": "Stack", "children": ["note", "stop"] }, "note": { "type": "Markdown", "props": { "text": "Done?" } }, "stop": { "type": "Button", "props": { "label": "Stop" } } } }"#;

/// `rundr show <args>` in `terminal`, as the agent there: the spec on standard input when `stdin` has one.
fn show(lab: &Lab, terminal: Option<&str>, args: &[&str], stdin: &str) -> Said {
    show_at(&lab.home, lab.now(), terminal, args, stdin)
}

/// [`show`] where the engine's home is, from any thread.
fn show_at(home: &std::path::Path, now: i64, terminal: Option<&str>, args: &[&str], stdin: &str) -> Said {
    let (out, err) = (Buf::default(), Buf::default());
    let mut env = BTreeMap::new();
    if let Some(t) = terminal {
        env.insert("HC_TERMINAL_ID".to_owned(), t.to_owned());
    }
    let mut io = Io { stdin: Box::new(std::io::Cursor::new(stdin.as_bytes().to_vec())), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env, cwd: home.to_path_buf(), home: home.to_path_buf(), now, interactive: false };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let code = rundr_service::show_cli::run(&args, &mut io);
    let text = |b: &Buf| String::from_utf8(b.0.lock().unwrap().clone()).unwrap();
    Said { code, out: text(&out), err: text(&err) }
}

fn answer_to(element: &str) -> Answer {
    Answer { element: element.into(), event: Did::Press, value: Given::One(element.into()), values: BTreeMap::new() }
}

/// What the window does with a press: the command with the session it opened.
fn answered(lab: &Lab, terminal: &str, seq: u64, element: &str) -> Result<Reply, String> {
    lab.window(Command::ShowAnswer { terminal: terminal.to_owned(), seq, answer: answer_to(element) })
}

fn table(lab: &Lab) -> rundr_show::Snapshot {
    showfile::read(&lab.dir()).map(|f| f.snapshot).unwrap_or_default()
}

fn seq_of(lab: &Lab, terminal: &str) -> u64 {
    table(lab).panels.iter().find(|p| p.terminal == terminal).map_or(0, |p| p.seq)
}

#[test]
fn a_spec_shown_from_a_terminal_the_core_has_reaches_the_file_and_a_window_that_looks_adopts_it_and_only_when_it_is_the_running_engines() {
    let mut lab = lab();
    lab.start();
    let said = show(&lab, Some("t1"), &["-"], GO);
    assert_eq!((said.code, said.err.as_str()), (0, ""), "{}", said.out);
    let file = showfile::read(&lab.dir()).expect("the engine wrote the table");
    assert_eq!(file.snapshot.panels.len(), 1);
    assert_eq!(file.snapshot.panels[0].terminal, "t1");
    assert_eq!(std::fs::metadata(lab.dir().join(showfile::FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(lab.said.has("t1: shown, 1 elements, asks"), "{:?}", lab.said.lines());
    assert!(!lab.said.lines().iter().any(|l| l.contains("Go ahead")), "the log never has the spec's text");

    let mut client = Client::open(lab.store(), lab.now(), Some("UTC".into()), lab.version.clone());
    assert!(client.show().panels.is_empty());
    let before = client.show_revision();
    client.poll(lab.now());
    assert_eq!(client.show().panels.len(), 1, "a window that looks has what the terminals show");
    assert_ne!(client.show_revision(), before);
    let revision = client.show_revision();
    client.poll(lab.now());
    assert_eq!(client.show_revision(), revision, "a look that finds the same table moves nothing");

    // Another engine's file (its pid) and a file over the limit show nothing.
    let mut other = file.clone();
    other.pid += 1;
    showfile::write(&lab.dir(), &other).unwrap();
    client.poll(lab.now());
    assert!(client.show().panels.is_empty(), "a file of another engine shows nothing");
    showfile::write(&lab.dir(), &file).unwrap();
    client.poll(lab.now());
    assert_eq!(client.show().panels.len(), 1);
    let mut text = serde_json::to_string(&file).unwrap();
    text.push_str(&" ".repeat(showfile::MAX_BYTES as usize));
    std::fs::write(lab.dir().join(showfile::FILE), text).unwrap();
    client.poll(lab.now());
    assert!(client.show().panels.is_empty(), "a file over 8 MiB is not read");
    lab.stop();
    // An engine that starts again shows nothing of the one before.
    lab.start();
    assert!(!lab.dir().join(showfile::FILE).exists() && table(&lab).panels.is_empty());
    lab.stop();
}

#[test]
fn a_terminal_the_core_does_not_have_is_refused_and_nothing_is_written() {
    let mut lab = lab();
    lab.start();
    for (terminal, args) in [(Some("no-such-terminal"), vec!["-"]), (None, vec!["-"]), (Some("no-such-terminal"), vec!["--wait", "-"]), (Some("no-such-terminal"), vec!["--wait"]), (None, vec!["--wait", "--showing", "1"])] {
        let said = show(&lab, terminal, &args, GO);
        assert_eq!(said.code, 1, "{}", said.err);
        assert!(said.err.contains("rundr show is for an agent in a rundr terminal"), "{}", said.err);
    }
    assert!(!lab.dir().join(showfile::FILE).exists(), "nothing was written");
    lab.stop();
}

#[test]
fn a_spec_that_does_not_pass_the_catalog_is_refused_with_every_issue_a_line_and_nothing_is_shown() {
    let mut lab = lab();
    lab.start();
    let said = show(&lab, Some("t1"), &["-"], r#"{ "root": "a", "elements": { "a": { "type": "Stack", "props": { "gap": "huge" }, "children": ["missing"] } } }"#);
    assert_eq!(said.code, 1);
    assert!(said.err.lines().count() >= 2, "every issue, a line each: {}", said.err);
    assert!(!lab.dir().join(showfile::FILE).exists());
    lab.stop();
}

#[test]
fn the_command_line_cannot_answer_for_the_person_and_a_window_can_and_an_answer_to_a_replaced_showing_is_refused() {
    let mut lab = lab();
    lab.start();
    assert_eq!(show(&lab, Some("t1"), &["-"], GO).code, 0);
    let first = seq_of(&lab, "t1");
    let by_hand = |by, token: Option<&str>| lab.claim(by, Command::ShowAnswer { terminal: "t1".into(), seq: first, answer: answer_to("go") }, token, true);
    assert!(by_hand(By::Cli, None).is_err(), "the command line has no session");
    assert!(by_hand(By::Window, None).is_err(), "a claim of being the window with no session is refused");
    assert!(by_hand(By::Window, Some("made-up")).is_err());
    assert_eq!(table(&lab).panels[0].answer, None);

    lab.advance(MIN_GAP);
    assert_eq!(show(&lab, Some("t1"), &["-"], OTHER).code, 0);
    let second = seq_of(&lab, "t1");
    assert_ne!(first, second);
    assert!(answered(&lab, "t1", first, "go").is_err(), "an answer to what was replaced is refused");
    assert!(answered(&lab, "t1", second, "ghost").is_err(), "an answer from a control that is not there is refused");
    assert!(answered(&lab, "t1", second, "stop").is_ok(), "the window's answer, with its session, is taken");
    assert!(answered(&lab, "t1", second, "stop").is_err(), "and only once");
    assert!(lab.until(5.0, |l| table(l).panels[0].answer.is_some()), "the answer is in the file for the windows");
    assert!(lab.said.has("t1: answered, control stop"), "{:?}", lab.said.lines());
    lab.stop();
}

#[test]
fn a_wait_reads_the_answer_and_asking_twice_reads_the_same_one() {
    let mut lab = lab();
    lab.start();
    // `--wait <spec>` waits while the person (this test, as the window) answers after it has been shown.
    let waiting = {
        let (home, now) = (lab.home.to_path_buf(), lab.now());
        std::thread::spawn(move || show_at(&home, now, Some("t1"), &["--wait", "--timeout", "30", "-"], GO))
    };
    assert!(lab.until(8.0, |l| seq_of(l, "t1") != 0), "the spec is shown while the command waits");
    answered(&lab, "t1", seq_of(&lab, "t1"), "go").expect("the window answers");
    let said = waiting.join().unwrap();
    assert_eq!(said.code, 0, "{}", said.err);
    let out = said.out;
    let line: serde_json::Value = serde_json::from_str(out.trim()).expect("one line of JSON");
    assert_eq!((line["element"].as_str(), line["event"].as_str(), line["value"].as_str()), (Some("go"), Some("press"), Some("go")), "{out}");
    assert_eq!(out.trim().lines().count(), 1);
    let (again, twice) = (show(&lab, Some("t1"), &["--wait"], ""), show(&lab, Some("t1"), &["--wait"], ""));
    assert_eq!((again.code, twice.code), (0, 0));
    assert_eq!((again.out.as_str(), twice.out.as_str()), (out.as_str(), out.as_str()), "asked again, the same answer");
    lab.stop();
}

#[test]
fn a_terminal_the_core_stops_listing_ends_its_content_and_a_wait_for_it_is_over_unless_it_was_answered_first() {
    let mut lab = lab();
    lab.start();
    assert_eq!(show(&lab, Some("t1"), &["-"], GO).code, 0);
    assert_eq!(show(&lab, Some("t2"), &["-"], GO).code, 0);
    answered(&lab, "t2", seq_of(&lab, "t2"), "go").unwrap();
    lab.fake.end_terminal("t1");
    lab.fake.end_terminal("t2");
    assert!(lab.until(8.0, |l| table(l).panels.iter().all(|p| p.ended)), "both ended in the file: {:?}", lab.said.lines());
    assert_eq!(table(&lab).panels.len(), 2, "what they showed stays to be read");
    assert!(lab.said.has("t1: ended"));
    let unanswered = show(&lab, Some("t1"), &["--wait"], "");
    assert_eq!(unanswered.code, 5, "{}", unanswered.err);
    assert!(unanswered.err.contains("terminal ended"), "{}", unanswered.err);
    let answered_first = show(&lab, Some("t2"), &["--wait"], "");
    assert_eq!(answered_first.code, 0, "{}", answered_first.err);
    // A terminal that ended cannot be answered any more.
    assert!(answered(&lab, "t1", seq_of(&lab, "t1"), "go").is_err());
    lab.stop();
}

#[test]
fn a_show_with_a_request_id_is_done_once_and_clear_takes_the_content_away_from_the_command_line() {
    let mut lab = lab();
    lab.start();
    let ask = |spec: &str, request: Option<&str>| {
        let (mut client, _) = ipc::Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap();
        match client.ask(Ask::Show { terminal: Some("t1".into()), spec: spec.into(), request: request.map(str::to_owned) }).unwrap().reply {
            Some(Reply::Shown { seq }) => seq,
            other => panic!("{other:?}"),
        }
    };
    let (a, b) = (ask(GO, Some("same")), ask(GO, Some("same")));
    assert_eq!(a, b, "the same request id answers the same number");
    assert_eq!(lab.said.lines().iter().filter(|l| l.contains("t1: shown")).count(), 1, "and shows nothing twice: {:?}", lab.said.lines());
    assert_eq!(seq_of(&lab, "t1"), a);
    // Not the same request: another showing. Asked again with the first id, the first answer, and what is shown stays the newer.
    lab.advance(MIN_GAP);
    let c = ask(OTHER, None);
    assert_ne!(c, a);
    assert_eq!(ask(GO, Some("same")), a);
    assert_eq!(seq_of(&lab, "t1"), c, "a retry of an old request does not put the old spec back");
    let said = show(&lab, Some("t1"), &["--clear"], "");
    assert_eq!(said.code, 0, "{}", said.err);
    assert!(lab.until(5.0, |l| table(l).panels.is_empty()));
    assert!(lab.said.has("t1: cleared"));
    assert_eq!(show(&lab, Some("t1"), &["--wait"], "").code, 5, "nothing is shown: nothing to wait for");
    lab.stop();
}

#[test]
fn a_wait_is_ended_by_a_clear_and_by_something_newer_and_with_no_engine_the_command_says_so() {
    let mut lab = lab();
    lab.start();
    assert_eq!(show(&lab, Some("t1"), &["-"], GO).code, 0);
    let (home, now) = (lab.home.to_path_buf(), lab.now());
    let waiter = {
        let home = home.clone();
        std::thread::spawn(move || show_at(&home, now, Some("t1"), &["--wait", "--timeout", "30"], ""))
    };
    std::thread::sleep(std::time::Duration::from_millis(700));
    lab.advance(MIN_GAP);
    assert_eq!(show(&lab, Some("t1"), &["-"], OTHER).code, 0, "something newer");
    let said = waiter.join().unwrap();
    assert_eq!(said.code, 5, "{}", said.err);
    assert!(said.err.contains("replaced"), "{}", said.err);
    let waiter = std::thread::spawn(move || show_at(&home, now, Some("t1"), &["--wait", "--timeout", "30"], ""));
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!(show(&lab, Some("t1"), &["--clear"], "").code, 0);
    let said = waiter.join().unwrap();
    assert_eq!(said.code, 5, "{}", said.err);
    assert!(said.err.contains("cleared"), "{}", said.err);
    lab.stop();
    let none = show(&lab, Some("t1"), &["--wait"], "");
    assert_eq!(none.code, 3, "{}", none.err);
    assert_eq!(show(&lab, Some("t1"), &["--clear"], "").code, 3);
    assert_eq!(show(&lab, Some("t1"), &["-"], GO).code, 3);
    assert_eq!(show(&lab, Some("t1"), &["--catalog"], "").code, 0, "the catalog needs no engine");
}

#[test]
fn a_window_reads_at_most_the_engines_limits_and_anything_more_reads_as_nothing_shown() {
    use rundr_show::{Entry, MAX_BYTES, MAX_PANELS, Snapshot};
    let lab = lab();
    let dir = lab.dir();
    let entry = |n: usize, spec: serde_json::Value| Entry { terminal: format!("t{n}"), seq: n as u64 + 1, at: 0, spec, answer: None, ended: false };
    let small = |n: usize| entry(n, serde_json::from_str(GO).unwrap());
    let shown = |panels: Vec<Entry>| {
        showfile::write(&dir, &showfile::ShowFile { pid: 7, started: 9, snapshot: Snapshot { panels, ..Snapshot::default() } }).unwrap();
        showfile::shown(&dir, Some((7, 9))).panels.len()
    };
    assert_eq!(shown((0..MAX_PANELS).map(small).collect()), MAX_PANELS, "the table's own limit is read");
    assert_eq!(shown((0..=MAX_PANELS).map(small).collect()), 0, "one entry more is not read at all");
    // A string spec of exactly MAX_BYTES as JSON (two quotes and the text), and one byte more.
    let text = |bytes: usize| serde_json::Value::String("a".repeat(bytes - 2));
    assert_eq!(shown(vec![entry(0, text(MAX_BYTES))]), 1);
    assert_eq!(shown(vec![small(1), entry(0, text(MAX_BYTES + 1))]), 0, "one spec over the limit voids the table");
}

#[test]
fn a_terminal_cannot_flood_and_a_retry_of_a_show_is_not_a_second_one() {
    let mut lab = lab();
    lab.start();
    let ask = |lab: &Lab, terminal: &str, spec: &str, request: Option<&str>| {
        let (mut client, _) = ipc::Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap();
        client.ask(Ask::Show { terminal: Some(terminal.into()), spec: spec.into(), request: request.map(str::to_owned) }).unwrap()
    };
    let first = ask(&lab, "t1", GO, Some("one"));
    assert!(matches!(first.reply, Some(Reply::Shown { .. })), "{first:?}");
    lab.advance(MIN_GAP - 1);
    let quick = show(&lab, Some("t1"), &["-"], OTHER);
    assert_eq!(quick.code, 1, "{}", quick.out);
    assert!(quick.err.contains("put what you have to show in one spec"), "{}", quick.err);
    assert_eq!(ask(&lab, "t1", GO, Some("one")).reply, first.reply, "a retry of the same request id is the same show, not a refused one");
    assert_eq!(show(&lab, Some("t2"), &["-"], GO).code, 0, "another terminal is not held back");
    lab.advance(1);
    assert_eq!(show(&lab, Some("t1"), &["-"], OTHER).code, 0, "the gap passed");
    lab.stop();
}

#[test]
fn a_showing_after_the_engine_started_again_has_a_number_above_every_one_before() {
    let mut lab = lab();
    lab.start();
    let mut before = Vec::new();
    for terminal in ["t1", "t2"] {
        assert_eq!(show(&lab, Some(terminal), &["-"], GO).code, 0);
        before.push(seq_of(&lab, terminal));
    }
    lab.stop();
    lab.advance(1000);
    lab.start();
    assert_eq!(show(&lab, Some("t1"), &["-"], GO).code, 0);
    let after = seq_of(&lab, "t1");
    assert!(before.iter().all(|b| after > *b), "{after} after {before:?}");
    lab.stop();
}
