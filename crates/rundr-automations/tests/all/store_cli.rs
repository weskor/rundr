//! The files (atomic writes, a file that does not read is an error and never reset, history capped) and the command line (`rundr automations …`, `rundr automation …`) run in-process against a
//! temporary home.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rundr_automations::cli::{FOR_AGENTS, Io, run};
use rundr_automations::engine::{Engine, Tell};
use rundr_automations::model::{File, Outcome, Run};
use rundr_automations::store::Store;
use rundr_automations::workspace::Workspace;
use serde_json::{Value, json};

const T0: i64 = 1_800_000_000_000;

fn home() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::var_os("TMPDIR").unwrap_or_else(|| "/var/tmp".into())).expect("a temp dir")
}

// ---- the files -----------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_definitions_file_that_does_not_read_is_an_error_and_is_never_reset_or_rewritten() {
    let dir = home();
    let store = Store::at_home(dir.path());
    std::fs::create_dir_all(store.root()).unwrap();
    let path = store.definitions_path();
    std::fs::write(&path, "{ this is not json").unwrap();
    assert!(store.load().is_err());
    let mut engine = Engine::open(store.clone(), T0, Some("UTC".into()));
    assert!(engine.error().is_some_and(|e| e.contains("automations.json")), "{:?}", engine.error());
    let made = engine.seed_defaults(T0);
    assert!(made.is_err(), "nothing is written until it is fixed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ this is not json", "the file is as the person left it");
}

#[test]
fn a_file_from_a_newer_version_is_refused_not_downgraded() {
    let dir = home();
    let store = Store::at_home(dir.path());
    std::fs::create_dir_all(store.root()).unwrap();
    let text = json!({ "version": 99, "automations": [] }).to_string();
    std::fs::write(store.definitions_path(), &text).unwrap();
    let err = store.load().expect_err("newer");
    assert!(err.0.contains("99"), "{}", err.0);
    let mut engine = Engine::open(store.clone(), T0, None);
    assert!(engine.seed_defaults(T0).is_err());
    assert_eq!(std::fs::read_to_string(store.definitions_path()).unwrap(), text);
}

#[test]
fn a_write_is_whole_or_not_at_all_and_leaves_no_temporary_file() {
    let dir = home();
    let store = Store::at_home(dir.path());
    store.save(&File::default()).unwrap();
    let names: Vec<String> = std::fs::read_dir(store.root()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["automations.json"], "no .tmp left behind: {names:?}");
    assert!(store.load().is_ok());
}

#[test]
fn history_is_capped_at_two_hundred_runs_newest_kept() {
    let dir = home();
    let store = Store::at_home(dir.path());
    for n in 0..205 {
        let run = Run { at: T0 + n, automation: "aut_1".into(), name: "x".into(), outcome: Outcome::Fired, event: Some(format!("e{n}")), output: format!("run {n}"), sent: None, exit: None, kind: None, data: None, to: None, replayed: false };
        store.append_history("local:/w", "alpha", run, 200).unwrap();
    }
    let history = store.load_history("local:/w", "alpha").unwrap();
    assert_eq!(history.runs.len(), 200);
    assert_eq!(history.runs.last().map(|r| r.output.as_str()), Some("run 204"));
    assert_eq!(history.runs.first().map(|r| r.output.as_str()), Some("run 5"));
}

#[test]
fn the_old_tell_the_agent_switches_become_automations_once() {
    let dir = home();
    let mut engine = Engine::open(Store::at_home(dir.path()), T0, Some("UTC".into()));
    let w = |n: &str| Workspace { key: format!("local:/work/{n}"), name: n.into(), directory: format!("/work/{n}"), repo: "r".into(), branch: "b".into(), machine: None, front: false };
    let tells = [Tell { workspace: w("a"), on: true, enter: true }, Tell { workspace: w("b"), on: true, enter: false }, Tell { workspace: w("c"), on: false, enter: true }];
    engine.migrate_tell(&tells, T0).unwrap();
    engine.migrate_tell(&tells, T0 + 1).unwrap();
    let names: Vec<(&str, Option<&str>)> = engine.definitions().iter().map(|d| (d.name.as_str(), d.directory.as_deref())).collect();
    assert_eq!(names, [("Tell the agent", Some("/work/a")), ("Tell the agent", Some("/work/b"))], "one per space that had it on, and not twice");
    // A restart does not migrate again, and deleting one does not bring it back.
    let id = engine.definitions()[0].id.clone();
    engine.delete(&id, T0 + 2).unwrap();
    let mut again = Engine::open(Store::at_home(dir.path()), T0 + 3, Some("UTC".into()));
    again.migrate_tell(&tells, T0 + 3).unwrap();
    assert_eq!(again.definitions().len(), 1);
}

// ---- the command line ----------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Buf(Rc<RefCell<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Buf {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

struct Out {
    code: i32,
    out: String,
    err: String,
}

fn cli(home: &Path, cwd: &Path, family: &str, args: &[&str], stdin: &str, terminal: Option<&str>) -> Out {
    let (out, err) = (Buf::default(), Buf::default());
    let mut env = std::collections::BTreeMap::new();
    if let Some(t) = terminal {
        env.insert("HC_TERMINAL_ID".to_owned(), t.to_owned());
    }
    let mut io = Io { stdin: Box::new(std::io::Cursor::new(stdin.as_bytes().to_vec())), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env, cwd: cwd.to_path_buf(), home: home.to_path_buf(), now: T0 };
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let code = run(family, &args, &mut io);
    Out { code, out: out.text(), err: err.text() }
}

fn json_of(o: &Out) -> Value {
    serde_json::from_str(o.out.trim()).unwrap_or_else(|e| panic!("not JSON ({e}): {}", o.out))
}

fn folder(home: &Path) -> PathBuf {
    let d = home.join("work").join("alpha");
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn an_agent_creates_an_automation_with_the_command_line_and_it_arrives_paused_and_only_the_window_can_resume_it() {
    let h = home();
    let cwd = folder(h.path());
    let request = json!({ "name": "check back", "trigger": { "type": "every", "every": "1 hour" }, "action": { "type": "prompt", "prompt": "Is the deploy done?" } }).to_string();
    let made = cli(h.path(), &cwd, "automation", &["create", "--json", &request, "--by", "Claude Code"], "", Some("t7"));
    assert_eq!(made.code, 0, "{}", made.err);
    let info = json_of(&made)["automation"].clone();
    assert_eq!(info["status"], "paused");
    assert_eq!(info["approval"]["by"], "Claude Code (t7)", "named, with the terminal it was made from");
    let id = info["id"].as_str().unwrap().to_owned();
    // Its recipient is the terminal it was made from.
    let shown = cli(h.path(), &cwd, "automations", &["show", &id, "--json"], "", None);
    assert_eq!(shown.code, 0, "{}", shown.err);
    // The agent cannot resume its own.
    let refused = cli(h.path(), &cwd, "automation", &["resume", &id], "", Some("t7"));
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("review and resume it in rundr"), "{}", refused.err);
    // It can pause and delete it.
    assert_eq!(cli(h.path(), &cwd, "automation", &["pause", &id], "", Some("t7")).code, 0);
    let listed = cli(h.path(), &cwd, "automation", &["list", "--json"], "", None);
    assert_eq!(listed.code, 0);
    assert!(listed.out.contains(&id));
    assert_eq!(cli(h.path(), &cwd, "automation", &["delete", &id], "", Some("t7")).code, 0);
    assert!(!cli(h.path(), &cwd, "automation", &["list", "--json"], "", None).out.contains(&id));
}

#[test]
fn a_request_that_is_not_valid_is_refused_with_the_reason_and_nothing_is_written() {
    let h = home();
    let cwd = folder(h.path());
    let bad = json!({ "name": "x", "trigger": { "type": "every", "every": "1 second" }, "action": { "type": "prompt", "prompt": "p" } }).to_string();
    let r = cli(h.path(), &cwd, "automation", &["create", "--json", &bad], "", None);
    assert_eq!(r.code, 1);
    assert!(!r.err.is_empty());
    assert!(!Store::at_home(h.path()).definitions_path().exists(), "nothing written");
    let r = cli(h.path(), &cwd, "automation", &["create", "--json", "{ nonsense"], "", None);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("not a valid automation"), "{}", r.err);
}

#[test]
fn validate_and_test_read_a_file_offline_and_show_what_a_script_would_send_for_an_event() {
    let h = home();
    let cwd = folder(h.path());
    let file = cwd.join("auto.json");
    let source = "if (input.event.data.job !== 'lint') return; return { send: { prompt: 'fix ' + input.event.data.job } };";
    std::fs::write(&file, json!({ "name": "only lint", "trigger": { "type": "event", "server": "forge", "event": "checks.failed" }, "action": { "type": "code", "code": source } }).to_string()).unwrap();
    let ok = cli(h.path(), &cwd, "automations", &["validate", "auto.json"], "", None);
    assert_eq!((ok.code, ok.out.trim()), (0, "ok: only lint"), "{}", ok.err);
    let hit = cli(h.path(), &cwd, "automations", &["test", "auto.json", "--event", &json!({ "kind": "forge.checks.failed", "data": { "job": "lint" } }).to_string(), "--json"], "", None);
    assert_eq!(hit.code, 0, "{}", hit.err);
    let v = json_of(&hit);
    assert_eq!((v["matches"].clone(), v["send"]["text"].clone()), (json!(true), json!("fix lint")));
    let miss = cli(h.path(), &cwd, "automations", &["test", "auto.json", "--event", &json!({ "kind": "forge.checks.failed", "data": { "job": "test" } }).to_string(), "--json"], "", None);
    assert_eq!(json_of(&miss)["send"], Value::Null, "declined");
    std::fs::write(&file, json!({ "name": "bad", "trigger": { "type": "event", "server": "forge", "event": "no.such.event" }, "action": { "type": "prompt", "prompt": "p" } }).to_string()).unwrap();
    let bad = cli(h.path(), &cwd, "automations", &["validate", "auto.json"], "", None);
    assert_eq!(bad.code, 1);
    assert!(bad.err.contains("no.such.event"), "{}", bad.err);
}

#[test]
fn the_catalogue_and_the_help_for_agents_are_printed_and_credit_opencode() {
    let h = home();
    let cwd = folder(h.path());
    let events = cli(h.path(), &cwd, "automation", &["events", "--json"], "", None);
    assert_eq!(events.code, 0, "{}", events.err);
    for name in ["checks.failed", "review.changed", "stopped", "behind"] {
        assert!(events.out.contains(name), "{name} is in the catalogue");
    }
    let help = cli(h.path(), &cwd, "automation", &["help", "--for-agents"], "", None);
    assert_eq!((help.code, help.out.trim_end()), (0, FOR_AGENTS.trim_end()));
    assert!(FOR_AGENTS.contains("OpenCode") && FOR_AGENTS.contains("MIT"));
    assert_eq!(cli(h.path(), &cwd, "automations", &["nonsense"], "", None).code, 2);
}
