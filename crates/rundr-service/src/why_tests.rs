//! `rundr automation why`: over a fake core (a terminal that reports and paints), and over a stub that lists spaces and terminals. What it prints is what rundr's judgement says
//! ([`rundr_automations::why`]): the core's facts first, the screen guard second; these tests hold the command's own parts: where it reads from (`terminal.read`, which touches nothing), how it picks
//! the terminals of a space, and that it says so when it cannot.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use rundr_automations::cli::Io;
use rundr_core::fake::{self, Options};
use serde_json::{Value, json};

use super::{CoreSource, Hooks, Source, run as run_why};
use crate::Programs;

/// What a terminal that shows `agent` has on its visible screen, as text (what `terminal.read` answers).
fn screen_of(agent: &SceneAgent) -> String {
    rundr_term::snapshot_of(agent.paint().as_bytes(), 80, 24).lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")
}
use rundr_automations::scene_agent::SceneAgent;

const NOW: i64 = 1_800_000_000_000;

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Sink {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

fn io(out: &Sink, err: &Sink) -> Io {
    Io { stdin: Box::new(std::io::empty()), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env: BTreeMap::new(), cwd: std::env::temp_dir(), home: std::env::temp_dir(), now: NOW, interactive: false }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

/// What a run printed and returned: `(exit code, stdout, stderr)`.
fn run(list: &[&str], source: impl Fn() -> Result<Box<dyn Source>, String>) -> (i32, String, String) {
    let (out, err) = (Sink::default(), Sink::default());
    let code = run_why(&args(list), &mut io(&out, &err), &source, &hooks());
    (code, out.text(), err.text())
}

/// What the window gives the command, as the window's tables do: a record's status word and the program it runs, and `claude` as the one agent program known.
fn hooks() -> Hooks {
    fn shape(obj: &mut serde_json::Map<String, Value>) {
        let report = obj.remove("status").unwrap_or(Value::Null);
        let word = report.get("state").cloned().unwrap_or_else(|| if report.is_string() { report.clone() } else { Value::Null });
        obj.insert("status".into(), word);
        let argv = rundr_core::programs::running_argv(&Value::Object(obj.clone()));
        let p = rundr_core::programs::of(report.get("app").and_then(Value::as_str), &argv);
        obj.insert("program".into(), json!({ "key": p.key, "name": p.name, "icon": p.icon, "tint": p.tint, "shell": p.shell, "agent": p.agent }));
        obj.insert("report".into(), report);
    }
    Hooks { programs: Programs { shape, known: rundr_core::programs::startable, run_argv: rundr_core::programs::run_argv, finish: |argv| argv }, engine: || (true, "running in the test".to_owned()) }
}

/// A core that is not there: a command that needs none must not ask for one.
fn no_core() -> Result<Box<dyn Source>, String> {
    Err("no core in this test".to_owned())
}

/// A stub of the core: the terminals it lists, the layout it holds and what each paints.
struct Stub {
    listing: Value,
    layout: Value,
    screens: BTreeMap<String, String>,
}

impl Source for Stub {
    fn listing(&self) -> Result<Value, String> {
        Ok(self.listing.clone())
    }

    fn layout(&self) -> Result<Value, String> {
        Ok(self.layout.clone())
    }

    fn screen(&self, address: &str) -> Result<String, String> {
        self.screens.get(address).cloned().ok_or_else(|| format!("no terminal {address}"))
    }
}

fn record(address: &str, argv: &[&str], status: Option<(&str, &str)>) -> Value {
    let mut r = json!({ "address": address, "state": "live", "argv": argv, "cols": 80, "rows": 24, "labels": {} });
    if let Some((state, app)) = status {
        r["status"] = json!({ "state": state, "app": app });
        r["status_ms"] = json!(NOW - 90_000);
        r["reported"] = json!(true);
    }
    r
}

fn stub() -> Stub {
    Stub {
        listing: json!({ "terminals": [
            record("t1", &["claude"], Some(("idle", "claude-code"))),
            record("t2", &["claude"], Some(("blocked", "claude-code"))),
            record("t3", &["bash"], None),
            record("t4", &["claude"], None),
            record("t5", &["claude"], Some(("idle", "claude-code"))),
        ]}),
        layout: json!({ "spaces": [
            { "id": "sp1", "name": "", "folder": "/work/herdr-core", "tabs": [
                { "id": "tab1", "root": { "terminal": "t1" } },
                { "id": "tab2", "root": { "children": [{ "terminal": "t2" }, { "terminal": "t3" }] } },
            ]},
            { "id": "sp2", "name": "Docs", "folder": "/work/docs", "tabs": [{ "id": "tab3", "root": { "terminal": "t4" } }] },
        ]}),
        screens: BTreeMap::from([
            ("t1".to_owned(), screen_of(&SceneAgent::idle())),
            ("t2".to_owned(), screen_of(&SceneAgent::asking())),
            ("t3".to_owned(), "$ ".to_owned()),
            ("t4".to_owned(), screen_of(&SceneAgent::idle())),
            ("t5".to_owned(), screen_of(&SceneAgent::idle())),
        ]),
    }
}

fn stub_source() -> Result<Box<dyn Source>, String> {
    Ok(Box::new(stub()))
}

#[test]
fn an_idle_agent_is_one_an_automation_would_call_the_core_for_and_the_core_facts_come_first() {
    let (code, out, err) = run(&["t1"], stub_source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for want in ["t1 in herdr-core: Claude Code (claude), an agent", "idle", "1 min 30 s ago", "Ever reported", "Unattended send  would be attempted with if: \"idle\": the core says it is idle", "the screen asks nothing a sent line could answer"] {
        assert!(out.contains(want), "{want:?} in:\n{out}");
    }
    assert!(out.find("Status word").unwrap() < out.find("Screen guard").unwrap(), "the core's facts first, the screen guard second:\n{out}");
    assert!(out.contains("would call terminal.send with if: \"idle\" (never force)") && !out.contains("would wait"), "{out}");
}

#[test]
fn a_blocked_agent_would_not_be_called_and_a_person_who_sends_is_told_the_core_would_refuse() {
    let (code, out, _) = run(&["t2"], stub_source);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Unattended send  would not be attempted"), "{out}");
    assert!(out.contains("Automation, send mode") && out.contains("would wait"), "{out}");
}

#[test]
fn an_agent_that_never_reported_says_so_and_says_what_to_do_about_it() {
    let (code, out, _) = run(&["t4"], stub_source);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("a known agent program that has not reported a status") && out.contains("no: the core has never had a report from it"), "{out}");
    assert!(out.contains("would not be attempted"), "{out}");
    assert!(out.contains("Your own send") && out.contains("would ask first"), "a person is asked before it is sent: {out}");
}

#[test]
fn a_space_is_every_agent_terminal_in_it_by_its_name_its_folder_or_its_id_and_never_a_shell() {
    for name in ["herdr-core", "HERDR-CORE", "sp1"] {
        let (code, out, err) = run(&["--space", name], stub_source);
        assert_eq!((code, err.as_str()), (0, ""), "{name}: {out}");
        assert!(out.contains("t1 in herdr-core") && out.contains("t2 in herdr-core"), "{name}: {out}");
        assert!(!out.contains("t3 in"), "{name}: a shell is no agent: {out}");
    }
    let (_, out, _) = run(&["--space=Docs"], stub_source);
    assert!(out.contains("t4 in Docs"), "{out}");
    let (code, _, err) = run(&["--space", "nowhere"], stub_source);
    assert_eq!(code, 1);
    assert!(err.contains("no space called \"nowhere\""), "{err}");
}

#[test]
fn a_command_that_does_not_make_sense_says_the_usage_and_asks_for_nothing_from_the_core() {
    for list in [&[][..], &["t1", "t2"], &["t1", "--space", "Docs"], &["--bogus"], &["--fixture", "x"], &["--capture", "x", "t1"]] {
        let (code, out, err) = run(list, no_core);
        assert_eq!(code, 2, "{list:?}");
        assert!(out.is_empty() && err.contains("rundr automation why"), "{list:?}: {err}");
    }
    let (code, _, err) = run(&["t1"], no_core);
    assert_eq!(code, 1);
    assert!(err.contains("cannot reach the core: no core in this test"), "{err}");
    let (code, _, err) = run(&["nope"], stub_source);
    assert_eq!(code, 1);
    assert!(err.contains("no terminal \"nope\""), "{err}");
}

/// The fake core: a terminal that reported, showing an agent's screen with a question on it, read with `terminal.read` (lines 0), which types nothing and sends nothing. It is a record of a `claude` terminal, not a `claude` that runs: the fake core starts only stubs and a few system programs.
#[test]
fn through_a_core_the_terminal_is_read_with_terminal_read_and_nothing_is_sent_or_typed() {
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    fake.add_terminal("t1", &["claude"], "/", json!({ "herdr.space": "sp1" }));
    fake.report("t1", "claude-code", "idle");
    fake.paint("t1", SceneAgent::asking().paint().into_bytes());
    let (code, out, err) = run(&["t1"], || Ok(Box::new(CoreSource(core.clone()))));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("an agent") && out.contains("idle"), "{out}");
    assert!(out.contains("Unattended send  would be attempted") && out.contains("holds an unattended message"), "the record says idle, the screen asks something: {out}");
    assert!(fake.typed("t1").is_empty() && fake.sends().is_empty(), "reading is read-only: nothing was sent or sent");
}
