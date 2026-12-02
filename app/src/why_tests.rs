//! `rundr automation why`: over a fake core (a terminal that reports and paints), over a stub that lists spaces and terminals, and over a capture file. What it prints is what the delivery
//! machine's judgement says ([`rundr_automations::why`]); these tests hold the command's own parts: where it reads from, that it writes a file only when asked and says what the file holds,
//! how it picks the terminals of a space, and that a capture it wrote reads back the same.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rundr_automations::cli::Io;
use rundr_core::fake::{self, Options};
use serde_json::{Value, json};

use super::why::{self, CoreSource, Source};
use crate::scenes::agent::SceneAgent;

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
    Io { stdin: Box::new(std::io::empty()), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env: BTreeMap::new(), cwd: std::env::temp_dir(), home: std::env::temp_dir(), now: NOW }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

/// What a run printed and returned: `(exit code, stdout, stderr)`.
fn run(list: &[&str], source: impl Fn() -> Result<Box<dyn Source>, String>) -> (i32, String, String) {
    let (out, err) = (Sink::default(), Sink::default());
    let code = why::run(&args(list), &mut io(&out, &err), &source, Duration::ZERO);
    (code, out.text(), err.text())
}

/// A core that is not there: a command that needs none must not ask for one.
fn no_core() -> Result<Box<dyn Source>, String> {
    Err("no core in this test".to_owned())
}

/// A stub of the core: the terminals it lists, the layout it holds and what each paints.
struct Stub {
    listing: Value,
    layout: Value,
    paints: BTreeMap<String, Vec<u8>>,
}

impl Source for Stub {
    fn listing(&self) -> Result<Value, String> {
        Ok(self.listing.clone())
    }

    fn layout(&self) -> Result<Value, String> {
        Ok(self.layout.clone())
    }

    fn paint(&self, address: &str, _cols: u16, _rows: u16) -> Result<Vec<u8>, String> {
        self.paints.get(address).cloned().ok_or_else(|| format!("no terminal {address}"))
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
        paints: BTreeMap::from([
            ("t1".to_owned(), SceneAgent::idle().paint().into_bytes()),
            ("t2".to_owned(), SceneAgent::asking().paint().into_bytes()),
            ("t3".to_owned(), b"$ ".to_vec()),
            ("t4".to_owned(), SceneAgent::idle().paint().into_bytes()),
            ("t5".to_owned(), SceneAgent::idle().paint().into_bytes()),
        ]),
    }
}

fn stub_source() -> Result<Box<dyn Source>, String> {
    Ok(Box::new(stub()))
}

#[test]
fn a_terminal_at_its_empty_input_line_is_one_an_automation_and_a_person_would_type_into() {
    let (code, out, err) = run(&["t1"], stub_source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for want in ["t1 in herdr-core: Claude Code (claude), an agent", "idle, 1 min ago; a report was received", "normal input line: Claude Code", "yes (two looks, a moment apart, agree)", "Bracketed paste     on"] {
        assert!(out.contains(want), "{want:?} in:\n{out}");
    }
    assert!(out.contains("Automation in wait mode") && out.contains("would type"), "{out}");
    assert!(!out.contains("would wait"), "{out}");
}

#[test]
fn a_terminal_that_asks_says_which_pattern_matched_with_the_lines_and_that_nothing_would_be_typed() {
    let (code, out, _) = run(&["t2"], stub_source);
    assert_eq!(code, 0);
    assert!(out.contains("blocked, 1 min ago") || out.contains("blocked"), "{out}");
    assert!(out.contains("Matched lines") && out.contains("Do you want to proceed") || out.contains("1. Yes"), "the lines that matched are quoted: {out}");
    assert!(out.contains("would wait") && out.contains("would type nothing and ask"), "{out}");
}

#[test]
fn a_known_agent_that_never_reported_says_so_and_what_to_do() {
    let (code, out, _) = run(&["t4"], stub_source);
    assert_eq!(code, 0);
    assert!(out.contains("a known agent program that has not reported a status") && out.contains("no report was ever received"), "{out}");
    assert!(out.contains("There is no installer in rundr for this: Claude Code"), "{out}");
}

#[test]
fn a_terminal_that_changed_between_the_two_looks_is_not_steady() {
    struct Moving(std::sync::atomic::AtomicUsize);
    impl Source for Moving {
        fn listing(&self) -> Result<Value, String> {
            Ok(stub().listing)
        }
        fn layout(&self) -> Result<Value, String> {
            Ok(Value::Null)
        }
        fn paint(&self, _: &str, _: u16, _: u16) -> Result<Vec<u8>, String> {
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(SceneAgent::with_draft(&format!("draft {n}")).paint().into_bytes())
        }
    }
    let (code, out, _) = run(&["t1"], || Ok(Box::new(Moving(Default::default()))));
    assert_eq!(code, 0);
    assert!(out.contains("no: it changed between two looks"), "{out}");
    assert!(out.contains("would wait"), "a screen that is still changing is not typed into: {out}");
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
    for list in [&[][..], &["t1", "t2"], &["t1", "--space", "Docs"], &["--bogus"], &["--fixture", "x", "t1"], &["--capture"]] {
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

/// Nothing is written anywhere unless `--capture` is given; with it, one file, and the words say what it holds.
#[test]
fn a_capture_is_written_only_when_asked_says_it_may_hold_the_screen_and_reads_back_as_the_same_answer() {
    let dir = crate::tmp::Tmp::new("why-capture");
    let file = dir.join("claude-idle.txt");
    let (code, plain, _) = run(&["t1"], stub_source);
    assert_eq!(code, 0);
    assert!(!file.exists() && std::fs::read_dir(&*dir).unwrap().next().is_none(), "no flag, no file");
    assert!(!plain.contains("Wrote"), "{plain}");
    let (code, out, err) = run(&["t1", "--capture", file.to_str().unwrap()], stub_source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("Wrote") && out.contains("what was on this terminal's screen") && out.contains("read it before you share it"), "{out}");
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.starts_with("rundr capture 1\n") && written.contains("address: t1") && written.contains("Try \"refactor toasts.rs\""), "{written}");
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 1, "one file");
    // The capture, read back with no core, gives the same decisions.
    let (code, again, err) = run(&["--fixture", file.to_str().unwrap()], no_core);
    assert_eq!((code, err.as_str()), (0, ""), "{again}");
    // (The file holds one look, so what it says of the screen being steady is "not checked": every other line is the same.)
    for line in plain.lines().filter(|l| l.contains("would type") || l.contains("would wait") || l.starts_with("Screen  ") || l.starts_with("Input line")) {
        assert!(again.contains(line.trim_end()), "{line:?} in:\n{again}");
    }
    // Several terminals cannot go to one file.
    let (code, _, err) = run(&["--space", "herdr-core", "--capture", file.to_str().unwrap()], stub_source);
    assert_eq!(code, 2);
    assert!(err.contains("one terminal"), "{err}");
}

#[test]
fn a_capture_with_an_expect_line_is_checked_against_what_rundr_reads() {
    let dir = crate::tmp::Tmp::new("why-expect");
    let file = dir.join("c.txt");
    run(&["t1", "--capture", file.to_str().unwrap()], stub_source);
    let text = std::fs::read_to_string(&file).unwrap();
    for (expect, code, says) in [("input-empty", 0, "reads as the capture says"), ("input-text", 1, "Not as the capture says"), ("refuse:numbered-options", 1, "Not as the capture says")] {
        std::fs::write(&file, text.replacen("---\n", &format!("expect: {expect}\n---\n"), 1)).unwrap();
        let (c, out, _) = run(&["--fixture", file.to_str().unwrap()], no_core);
        assert_eq!(c, code, "{expect}: {out}");
        assert!(out.contains(says), "{expect}: {out}");
    }
    let (code, _, err) = run(&["--fixture", dir.join("missing.txt").to_str().unwrap()], no_core);
    assert_eq!(code, 1);
    assert!(err.contains("cannot read"), "{err}");
}

/// The fake core: a terminal that reported, painting an agent's screen, read through the same `observe_paint` the machine reads with.
#[test]
fn through_a_core_the_terminal_is_read_from_its_own_paint_with_its_own_report() {
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    let address = core.run(vec!["claude".to_owned()], Some("/".into()), json!({ "herdr.space": "sp1" }), None).expect("a terminal");
    fake.report(&address, "claude-code", "idle");
    fake.paint(&address, SceneAgent::with_draft("also rename the queue").paint().into_bytes());
    let (code, out, err) = run(&[&address], || Ok(Box::new(CoreSource(core.clone()))));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("an agent") && out.contains("idle") && out.contains("no: there is text on it"), "{out}");
    assert!(out.contains("would wait") && out.contains("would type nothing and ask"), "text on the input line: nothing typed after it, and a person is asked: {out}");
    assert!(fake.typed(&address).is_empty(), "reading is watch-only: nothing was typed");
}
