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
        let run = Run { at: T0 + n, automation: "aut_1".into(), name: "x".into(), outcome: Outcome::Fired, event: Some(format!("e{n}")), output: format!("run {n}"), sent: None, exit: None, kind: None, data: None, to: None, replayed: false, delivered: None, turn_end: None, held: false, previous: false };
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
    let mut io = Io { stdin: Box::new(std::io::Cursor::new(stdin.as_bytes().to_vec())), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env, cwd: cwd.to_path_buf(), home: home.to_path_buf(), now: T0, interactive: false };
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

/// `resume` starts an automation working: the command line shows what it does and, with no terminal to ask at, needs `--yes`. Nothing changes without it.
#[test]
fn resume_from_the_command_line_shows_what_it_does_and_needs_yes_without_a_terminal() {
    let h = home();
    let cwd = folder(h.path());
    let mut engine = Engine::open(Store::at_home(h.path()), T0, Some("UTC".into()));
    let request = rundr_automations::model::Request {
        name: "check back".into(),
        trigger: rundr_automations::model::Trigger::Every { every: "1 hour".into(), tz: None },
        action: rundr_automations::model::Action::Prompt { prompt: "Is the deploy done?".into(), to: None },
        expires: None,
        directory: Some(cwd.to_string_lossy().into_owned()),
        session_id: None,
        scope: None,
        mode: None,
        catch_up: None,
        max_runs: None,
        wait_turn: None,
        tell_parent: None,
    };
    let made = engine.create(request, rundr_automations::model::Source::User, Some(&cwd.to_string_lossy()), "alpha", true, T0).expect("made");
    let id = made.definition.id;
    let status = || Store::at_home(h.path()).load().unwrap().automations.iter().find(|d| d.id == id).unwrap().status;
    assert_eq!(status(), rundr_automations::model::Status::Paused);
    let refused = cli(h.path(), &cwd, "automation", &["resume", &id], "", Some("t7"));
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("This starts") && refused.err.contains("check back") && refused.err.contains("needs --yes"), "{}", refused.err);
    assert_eq!(status(), rundr_automations::model::Status::Paused, "nothing changed");
    let done = cli(h.path(), &cwd, "automation", &["resume", &id, "--yes"], "", Some("t7"));
    assert_eq!(done.code, 0, "{}", done.err);
    assert_eq!(status(), rundr_automations::model::Status::Active);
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

/// What an older version left: a message typed into a terminal that waited there for Enter cannot be recovered, so its history row says what it was and nothing acts on it. Everything else of the
/// file is read as it was, and what was never typed is not marked.
#[test]
fn history_and_state_from_the_version_that_typed_into_terminals_are_marked_and_nothing_else_is_changed() {
    let dir = home();
    let store = Store::at_home(dir.path());
    let old_run = |n: u32, output: &str, to: Option<&str>| {
        serde_json::json!({ "at": T0 + i64::from(n), "automation": "aut_1", "name": "fix it", "outcome": "fired", "event": format!("e{n}"), "output": output, "sent": "Fix lint.", "to": to })
    };
    let history = serde_json::json!({ "version": 1, "workspace": "local:/w", "name": "alpha", "runs": [
        old_run(1, "Typed, waiting for you", Some("t1")),
        old_run(2, "Typed, not sent: could not confirm that the text is on the input line", Some("t1")),
        old_run(3, "Typed and sent", Some("t1")),
        old_run(4, "Notified", None),
    ] });
    std::fs::create_dir_all(store.history_path("local:/w").parent().unwrap()).unwrap();
    std::fs::write(store.history_path("local:/w"), history.to_string()).unwrap();
    let state = serde_json::json!({ "version": 1, "workspace": "local:/w", "name": "alpha", "automations": { "aut_1": { "status": "active", "runCount": 3, "lastOutput": "Typed, waiting for you" } } });
    std::fs::create_dir_all(store.state_path("local:/w").parent().unwrap()).unwrap();
    std::fs::write(store.state_path("local:/w"), state.to_string()).unwrap();

    let loaded = store.load_history("local:/w", "alpha").unwrap();
    assert_eq!(loaded.runs.iter().map(|r| r.previous).collect::<Vec<_>>(), [true, true, false, false], "only what waited in a terminal for Enter, or was left there");
    assert!(loaded.runs.iter().all(|r| !r.held && r.delivered.is_none()), "nothing of it is a held or a delivered message of this version");
    let loaded_state = store.load_state("local:/w", "alpha").unwrap();
    assert_eq!(loaded_state.automations["aut_1"].last_output.as_deref(), Some("left in the terminal by the previous version: Typed, waiting for you"));
    assert_eq!(loaded_state.automations["aut_1"].run_count, 3, "the rest of what it remembered is as it was");
    assert!(loaded_state.held.is_empty(), "nothing is held on the strength of it");
}
