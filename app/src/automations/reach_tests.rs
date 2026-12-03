//! Reaching the terminals of a workspace, in process over the fake core (`rundr_core::fake`, built on what an isolated real herdr-core measured and checked against it by `send_conformance`): what the
//! window hands herdr-core is one `terminal.send` (`if: "idle"` for an automation, none for a person, never `force`), and **nothing at all** where the core's record says the agent is not idle, never
//! reported or is not an agent, or its screen asks something; wait mode holds the message and sends nothing until the person's Send; a fresh agent is started by the core (a template run or the
//! program's own command) in a new tab (a fake `claude` on a path of the test's own records what it was started with and what it was sent).

use std::time::{Duration, Instant};

use rundr_automations::engine::Input;
use rundr_automations::events;
use rundr_automations::model::{Action, Event as Auto, Mode, Ms, Outcome, Request, Scope, Source, Status, Target, Trigger};
use rundr_core::fake::{self, Fake, Options, TemplateFile};
use rundr_core::model::Tab;
use rune::AppSpec;
use serde_json::json;
use std::sync::{Arc, Mutex};

use rundr_automations::scene_agent::SceneAgent;

use crate::state::{Host, Rundr};
use rundr_testkit::tmp;

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// A window over the Automations scenes' two workspaces (rundr behind, herdr-core in front), connected to a fake core that holds their terminals: `t1` (rundr's agent) and `t2` (herdr-core's
/// agent), both between turns by their report and showing Claude Code's idle input line, and `t3` (a shell).
struct World {
    s: Rundr,
    fake: Fake,
    _bin: tmp::Tmp,
    _home: tmp::Tmp,
    /// The programs behind the agents' terminals (`drive`).
    agents: Vec<(String, Arc<Mutex<SceneAgent>>)>,
}

const T0: Ms = 1_800_000_000_000;

/// A fake `claude`: records its argv, folder and environment, prints a prompt after a moment (the fake core reports it as an agent then), and records every byte it is typed.
const FAKE_CLAUDE: &str = "#!/bin/sh\nlog=\"$FAKE_AGENT_LOG\"\n{ printf 'argv:'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; printf '\\n'; printf 'term:%s\\n' \"$TERM\"; printf 'hc:%s\\n' \"$HC_TERMINAL_ID\"; } >> \"$log\"\nsleep 0.3\nprintf 'READY\\r\\n\\r\\n\\342\\225\\255\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\225\\256\\r\\n\\342\\224\\202 > \\033[2mTry it\\033[22m \\342\\224\\202\\r\\n\\342\\225\\260\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\225\\257\\r\\n  ? for shortcuts\\r\\n'\ncat >> \"$log.stdin\"\n";

fn world(report: bool) -> World {
    world_with(report, Vec::new())
}

fn world_with(report: bool, templates: Vec<TemplateFile>) -> World {
    use std::os::unix::fs::PermissionsExt;
    let home = tmp::Tmp::new("reach");
    rundr_settings::set_test_home(home.to_path_buf());
    let bin = tmp::Tmp::new("reach-bin");
    std::fs::write(bin.join("claude"), FAKE_CLAUDE).expect("the fake agent");
    std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).expect("executable");
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "automations-empty").expect("the scene");
    build(&mut s);
    let options = Options { path: vec![bin.to_path_buf()], ready: "READY".into(), report: report.then(|| "claude".to_owned()), machines: vec!["vps".into()], env: vec![("FAKE_AGENT_LOG".into(), bin.join("agent.log").to_string_lossy().into_owned())], templates, ..Options::default() };
    let (core, fake) = fake::start(options).expect("a fake core");
    s.core = Some(core);
    s.documents.entry(String::new()).or_default().available = true;
    s.machines = vec![json!({ "name": "vps", "state": "connected" })];
    fake.add_terminal("t1", &["claude"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    fake.report("t1", "claude-code", "idle");
    fake.add_terminal("t2", &["claude"], "/work/herdr-core", json!({ "herdr.space": "sp2", "herdr.tab": "tab2" }));
    fake.report("t2", "claude-code", "idle");
    fake.add_terminal("t3", &["zsh"], "/work/herdr-core", json!({ "herdr.space": "sp2", "herdr.tab": "tab3" }));
    let agents = vec![("t1".to_owned(), drive(&fake, "t1", SceneAgent::idle())), ("t2".to_owned(), drive(&fake, "t2", SceneAgent::idle()))];
    let mut w = World { s, fake, _bin: bin, _home: home, agents };
    w.refresh();
    w
}

/// A program of the test's own behind the fake core's terminal `address`: Claude Code's idle screen, with what is typed into it shown and Enter sending it (`scenes::agent`).
fn drive(fake: &Fake, address: &str, agent: SceneAgent) -> Arc<Mutex<SceneAgent>> {
    let shared = Arc::new(Mutex::new(agent));
    let first = shared.lock().expect("the agent").paint().into_bytes();
    let inside = shared.clone();
    fake.drive(address, first, move |bytes| {
        let mut agent = inside.lock().expect("the agent");
        agent.apply(bytes);
        agent.paint().into_bytes()
    });
    shared
}

impl World {
    /// What the core says of its terminals, as the window's own listing shapes it.
    fn refresh(&mut self) {
        self.s.live = crate::core_sync::shape_listing(&self.fake.live());
    }

    /// The window's clock goes on by this much with every poll of a test: the machines' waits are in the window's clock, which a test pins.
    const STEP: Ms = 50;

    /// Polls the window as its clock does until `done`, for at most `secs`.
    fn until(&mut self, secs: f64, mut done: impl FnMut(&mut World) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.refresh();
            self.s.poll_automations();
            self.s.poll_sends(&mut rune::Tx::default());
            if done(self) {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            self.pin(self.now() + Self::STEP);
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Lets some polls go by with nothing expected: what a test that something is not done must not skip.
    fn quiet(&mut self, polls: usize) {
        for _ in 0..polls {
            self.refresh();
            self.s.poll_automations();
            self.pin(self.now() + Self::STEP);
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// The agent behind the fake core's terminal `address`, as the test drives it.
    fn agent(&self, address: &str) -> Arc<Mutex<SceneAgent>> {
        self.agents.iter().find(|(a, _)| a == address).map(|(_, a)| a.clone()).unwrap_or_else(|| panic!("no agent behind {address}"))
    }

    /// The fake core's terminal `address` is painted with what its agent shows now (after a test changed it).
    fn repaint(&self, address: &str) {
        self.fake.paint(address, self.agent(address).lock().expect("the agent").paint().into_bytes());
    }

    fn pin(&mut self, ms: Ms) {
        self.s.activity_clock.pin(ms as u64);
    }

    fn now(&self) -> Ms {
        rundr_feature_automations_ui::autos_now(&self.s)
    }

    /// The key and folder of the workspace called `name`.
    fn workspace(&self, name: &str) -> (String, String) {
        let w = rundr_feature_automations_ui::autos_engine(&self.s).expect("an engine").workspaces().into_iter().find(|w| w.name == name).unwrap_or_else(|| panic!("no workspace {name}"));
        (w.key, w.directory)
    }

    /// Makes an automation of one workspace (as the person would: active) and carries out what the engine asks.
    fn make(&mut self, workspace: &str, name: &str, trigger: Trigger, action: Action, mode: Mode) -> String {
        let (_, dir) = self.workspace(workspace);
        let request = Request { name: name.to_owned(), trigger, action, expires: None, directory: Some(dir.clone()), session_id: None, scope: Some(Scope::Workspace), mode: Some(mode), catch_up: None, max_runs: None, wait_turn: None, tell_parent: None };
        let at = self.now();
        let created = rundr_feature_automations_ui::autos_engine_mut(&mut self.s).expect("an engine").create(request, Source::User, Some(&dir), workspace, false, at).expect("created");
        self.s.auto_apply(created.outputs);
        created.definition.id
    }

    /// An event of `server`.`name` happens in the workspace (its id is `id`, so two are two).
    fn happens(&mut self, workspace: &str, server: &str, name: &str, id: &str) {
        let (key, _) = self.workspace(workspace);
        let now = self.now();
        let mut event: Auto = events::sample(server, name, None, now).expect("a sample");
        event.id = id.to_owned();
        self.s.auto_run(vec![Input::Forge { workspace: key, now, events: vec![event] }]);
    }

    fn info(&self, workspace: &str, id: &str) -> rundr_automations::model::Info {
        let (key, _) = self.workspace(workspace);
        rundr_feature_automations_ui::autos_engine(&self.s).expect("an engine").list(&key).into_iter().find(|i| i.id == id).expect("listed")
    }

    fn history(&self, workspace: &str) -> Vec<rundr_automations::model::Run> {
        let (key, _) = self.workspace(workspace);
        rundr_feature_automations_ui::autos_engine(&self.s).expect("an engine").history(&key)
    }

}

fn checks_failed() -> Trigger {
    Trigger::Event { server: "forge".into(), event: "checks.failed".into(), args: None }
}

fn agent_stopped() -> Trigger {
    Trigger::Event { server: "agent".into(), event: "stopped".into(), args: None }
}

fn prompt(text: &str) -> Action {
    Action::Prompt { prompt: text.to_owned(), to: None }
}

fn fresh(program: &str, text: &str) -> Action {
    Action::Prompt { prompt: text.to_owned(), to: Some(Target::Subagent { subagent: program.to_owned() }) }
}

// ---- sending to a workspace that is not in front --------------------------------------------------------------------------------------------

/// Every `terminal.send` the window made: what it asked of the core, as the core was asked.
fn sends(w: &World) -> Vec<rundr_core::fake::SendCall> {
    w.fake.sends()
}

#[test]
fn an_automations_message_for_the_workspace_behind_is_one_send_call_with_if_idle_never_force_and_nothing_else() {
    let mut w = world(false);
    w.pin(T0);
    let front = w.s.model.active.clone();
    let tab_behind = w.s.model.space("sp1").and_then(|sp| sp.active.clone());
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Enter);
    let sizes = w.fake.size_changes("t1");
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.sends().is_empty() && w.agent("t1").lock().expect("the agent").submitted.len() == 1), "sent to the terminal of the workspace behind, and the core delivered it");
    let calls = sends(&w);
    assert_eq!(calls.len(), 1, "one call: {calls:?}");
    let call = &calls[0];
    assert_eq!((call.terminal.as_str(), call.only_if.as_deref(), call.force, call.wait), ("t1", Some("idle"), false, false), "`if: idle`, never `force`: {call:?}");
    assert!(call.caller.as_deref().is_some_and(|c| c.starts_with("rundr-")), "as a caller that is not a terminal, so the core does not wrap it: {:?}", call.caller);
    assert!(call.text.starts_with("Look at [job]. ") && call.text.contains("\"job\":\"test\""), "the instruction, then the event as data: {:?}", call.text);
    assert!(call.text.chars().all(|c| !c.is_control()), "one plain line: no Enter, no escape, no newline of rundr's own: {:?}", call.text);
    assert_eq!(w.agent("t1").lock().expect("the agent").submitted.len(), 1, "and the agent got one message, submitted by the core");
    assert_eq!(w.fake.size_changes("t1"), sizes, "the program was not resized");
    assert_eq!(w.fake.focus_frames("t1"), 0, "no focus frame: the core does not count the terminal as looked at");
    assert_eq!(w.fake.viewers("t1"), 0, "and the window did not attach to it");
    assert_eq!((w.s.model.active.clone(), w.s.model.space("sp1").and_then(|sp| sp.active.clone())), (front, tab_behind), "nothing was brought to the front");
    assert!(w.until(3.0, |w| w.info("rundr", &id).run_count == 1));
    let run = w.history("rundr").pop().expect("a run");
    assert_eq!((run.to.as_deref(), run.delivered.as_ref().and_then(|d| d.status.as_deref())), (Some("t1"), Some("idle")), "the history keeps what the core said: the terminal and the status it went in on");
}

/// The core's record decides, for each word: nothing is called where the record says the agent is not idle, never reported, or is no agent.
#[test]
fn an_unattended_message_is_never_sent_to_a_working_blocked_or_never_reported_agent_nor_to_a_shell() {
    for word in ["working", "blocked", "error", "pondering"] {
        let mut w = world(false);
        w.pin(T0);
        w.fake.report("t1", "claude-code", word);
        w.refresh();
        let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Enter);
        w.happens("rundr", "forge", "checks.failed", "e1");
        w.quiet(30);
        assert!(sends(&w).is_empty(), "{word}: no call was made");
        assert!(w.info("rundr", &id).waiting.is_some(), "{word}: the row says why it waits");
    }
    // An agent CLI that never reported: rundr cannot tell where it is.
    let mut w = world(false);
    w.pin(T0);
    let record = w.s.live.get_mut("t1").expect("a record for t1");
    record["status"] = serde_json::Value::Null;
    record["program"] = json!({ "key": "claude", "name": "Claude Code", "agent": false, "shell": false });
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    for _ in 0..40 {
        w.s.poll_automations();
        w.pin(w.now() + World::STEP);
    }
    assert!(sends(&w).is_empty(), "never reported: no call was made");
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code has not reported a status, so rundr cannot tell that it is at its input line"));
    // A shell: no agent terminal at all.
    let mut w = world(false);
    w.pin(T0);
    w.s.live.get_mut("t1").expect("a record for t1")["program"] = json!({ "key": "shell", "name": "Shell", "agent": false, "shell": true });
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    for _ in 0..40 {
        w.s.poll_automations();
        w.pin(w.now() + World::STEP);
    }
    assert!(sends(&w).is_empty(), "a shell: no call was made");
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("no agent terminal in this workspace"));
}

/// The guard that is left: the record says idle but the screen asks something.
#[test]
fn an_agent_whose_screen_asks_a_question_is_not_sent_to_even_when_its_report_says_idle_and_is_when_it_is_answered() {
    let mut w = world(false);
    w.pin(T0);
    w.agent("t1").lock().expect("the agent").asking = true;
    w.repaint("t1");
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(40);
    assert!(sends(&w).is_empty(), "no call: Enter could answer the dialog");
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code is asking you to choose"));
    w.agent("t1").lock().expect("the agent").asking = false;
    w.repaint("t1");
    w.pin(w.now() + 6_000);
    assert!(w.until(5.0, |w| sends(w).len() == 1), "the next look sends");
}

#[test]
fn an_agent_that_waits_for_an_answer_gets_the_message_when_the_core_says_it_is_idle_again() {
    let mut w = world(false);
    w.pin(T0);
    w.fake.report("t1", "claude-code", "blocked");
    w.refresh();
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(15);
    assert!(sends(&w).is_empty());
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code is waiting for your answer"));
    w.fake.report("t1", "claude-code", "idle");
    assert!(w.until(5.0, |w| sends(w).len() == 1 && w.agent("t1").lock().expect("the agent").submitted.len() == 1));
}

/// The core refuses (`if`) what the record judged ready: the agent went to work in between. Nothing is retried in a loop, the run waits and says the core's word.
#[test]
fn a_message_the_core_refuses_because_the_agent_started_working_in_between_waits_and_is_sent_when_it_is_idle() {
    let mut w = world(false);
    w.pin(T0);
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    // The window's own listing still says idle, the core's record says working.
    w.fake.report("t1", "claude-code", "working");
    w.happens("rundr", "forge", "checks.failed", "e1");
    for _ in 0..5 {
        w.s.poll_automations();
        w.s.poll_sends(&mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(15));
        w.pin(w.now() + World::STEP);
    }
    assert!(w.fake.sends().iter().all(|c| c.only_if.as_deref() == Some("idle") && !c.force), "if it was called, it was with `if` and never forced");
    assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty(), "the core did not send to a working agent");
    w.fake.report("t1", "claude-code", "idle");
    w.pin(w.now() + 6_000);
    assert!(w.until(5.0, |w| w.info("rundr", &id).run_count == 1), "and when it is idle it goes");
}

/// The race that is left for `done`: the window's listing says done, the core's record says something else by the call. `working`: the core (not told "only if done") types it, the answer says what the
/// text went in on, the run carries the warning and nothing is sent again. `blocked`: the core refuses with no `if` as well, nothing goes in, and the message goes when the agent is at rest again.
#[test]
fn a_done_agent_that_changed_before_the_call_is_typed_into_once_with_a_warning_or_refused_when_blocked() {
    for word in ["working", "blocked"] {
        let mut w = world(false);
        w.pin(T0);
        w.fake.report("t1", "claude-code", "done");
        w.refresh();
        let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
        w.fake.report("t1", "claude-code", word);
        w.happens("rundr", "forge", "checks.failed", "e1");
        for _ in 0..40 {
            w.s.poll_automations();
            w.s.poll_sends(&mut rune::Tx::default());
            std::thread::sleep(Duration::from_millis(15));
            w.pin(w.now() + World::STEP);
            if !w.fake.sends().is_empty() {
                break;
            }
        }
        assert!(w.fake.sends().iter().all(|c| c.only_if.is_none() && !c.force), "{word}: no `if`, never `force`");
        if word == "blocked" {
            assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty(), "nothing went into the blocked agent");
            w.fake.report("t1", "claude-code", "done");
            w.pin(w.now() + 6_000);
            assert!(w.until(5.0, |w| w.info("rundr", &id).run_count == 1), "and when it is at rest it goes");
            continue;
        }
        assert!(w.until(5.0, |w| w.info("rundr", &id).run_count == 1), "the call was made and its answer recorded");
        let run = w.history("rundr").pop().expect("a run");
        assert_eq!(run.delivered.as_ref().map(|d| (d.status.as_deref(), d.changed)), Some((Some("working"), true)), "{run:?}");
        assert!(run.output.starts_with("Sent into a changed state: Claude Code was done when rundr looked, and working when the text went in"), "{}", run.output);
        w.fake.report("t1", "claude-code", "done");
        w.pin(w.now() + 120_000);
        w.quiet(40);
        assert_eq!(sends(&w).len(), 1, "not again: {:?}", sends(&w));
    }
}

// ---- wait mode: held in rundr ---------------------------------------------------------------------------------------------------------------

#[test]
fn wait_mode_holds_the_message_and_calls_the_core_for_nothing_until_the_person_sends_it_and_then_without_if_and_never_force() {
    let mut w = world(false);
    w.pin(T0);
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(30);
    assert!(sends(&w).is_empty(), "nothing was sent");
    assert!(w.fake.typed("t1").is_empty(), "and nothing was typed: not a byte");
    let held = rundr_feature_automations_ui::autos_engine(&w.s).and_then(|e| e.held_for("t1")).expect("held for the terminal");
    assert_eq!(held.items.len(), 1);
    assert_eq!(w.info("rundr", &id).run_count, 1, "the automation fired; what became of its message is recorded when the person decides");
    let (key, _) = w.workspace("rundr");
    rundr_feature_automations_ui::autos_held_send(&mut w.s, &key, "t1");
    assert!(w.until(5.0, |w| !sends(w).is_empty() && rundr_feature_automations_ui::autos_engine(&w.s).is_some_and(|e| e.held_for("t1").is_none())));
    let calls = sends(&w);
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].only_if.as_deref(), calls[0].force), (None, false), "the person sent it: no `if`, and never `force`");
    assert_eq!(calls[0].text, held.text);
}

/// Even a blocked agent: the message is held, nothing is typed, and the person's Send is refused by the core (never forced): it is kept.
#[test]
fn a_held_message_for_a_blocked_agent_is_refused_by_the_core_on_send_and_kept_and_never_forced() {
    let mut w = world(false);
    w.pin(T0);
    w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    w.fake.block("t1", "claude-code", "permission");
    w.refresh();
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(10);
    assert!(sends(&w).is_empty());
    let (key, _) = w.workspace("rundr");
    rundr_feature_automations_ui::autos_held_send(&mut w.s, &key, "t1");
    w.until(5.0, |w| rundr_feature_automations_ui::autos_engine(&w.s).and_then(|e| e.held_for("t1")).is_some_and(|h| h.failure.is_some()));
    assert!(w.fake.sends().iter().all(|c| !c.force), "never forced");
    let held = rundr_feature_automations_ui::autos_engine(&w.s).and_then(|e| e.held_for("t1")).expect("still held");
    assert!(held.failure.is_some(), "it says why it was not sent: {held:?}");
    assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty());
}

// ---- a person's own send --------------------------------------------------------------------------------------------------------------------

fn agent_of(w: &World, address: &str) -> rundr_automations::ask::Agent {
    w.s.ask_agents("sp1").into_iter().chain(w.s.ask_agents("sp2")).find(|a| a.address == address).expect("an agent")
}

#[test]
fn a_persons_own_send_is_one_call_with_no_if_never_force_and_one_plain_line() {
    let mut w = world(false);
    w.pin(T0);
    let a = agent_of(&w, "t1");
    w.s.ask_deliver_as("sp1", &a, "[rundr] a\r\nb\u{1b}[31mc?".to_owned(), Vec::new(), "question copied", &mut rune::Tx::default());
    assert!(w.until(5.0, |w| !sends(w).is_empty()));
    let calls = sends(&w);
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].only_if.as_deref(), calls[0].force, calls[0].wait), (None, false, false));
    assert!(calls[0].text.chars().all(|c| !c.is_control()), "{:?}", calls[0].text);
    assert_eq!(calls[0].text, "[rundr] ab[31mc?");
}

#[test]
fn a_persons_send_to_a_blocked_agent_is_refused_in_a_dialog_with_copy_and_never_forced() {
    let mut w = world(false);
    w.pin(T0);
    w.fake.block("t1", "claude-code", "permission");
    w.refresh();
    let a = agent_of(&w, "t1");
    w.s.ask_deliver_as("sp1", &a, "[rundr] why?".to_owned(), Vec::new(), "question copied", &mut rune::Tx::default());
    assert!(w.until(5.0, |w| w.s.sends.asked.is_some()), "the dialog asks");
    let asked = w.s.sends.asked.clone().expect("asked");
    assert!(asked.options.copy && !asked.options.anyway, "Copy instead, and never `anyway` for a program that asks the person");
    assert!(w.fake.sends().iter().all(|c| !c.force), "never forced: {:?}", w.fake.sends());
    w.s.send_answer(rundr_automations::explicit::Answer::Anyway, &mut rune::Tx::default());
    assert!(w.s.sends.asked.is_some(), "the question stays: it is not taken");
    w.s.send_answer(rundr_automations::explicit::Answer::Copy, &mut rune::Tx::default());
    assert!(w.s.sends.asked.is_none());
    assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty(), "nothing was sent");
}

#[test]
fn a_persons_send_to_an_agent_that_never_reported_asks_first_and_type_anyway_is_the_same_call_without_force() {
    let mut w = world(false);
    w.pin(T0);
    let record = w.s.live.get_mut("t1").expect("a record for t1");
    record["status"] = serde_json::Value::Null;
    record["program"] = json!({ "key": "claude", "name": "Claude Code", "agent": false, "shell": false });
    let a = rundr_automations::ask::Agent { key: "p1".into(), address: "t1".into(), name: "Claude Code".into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), main: false };
    w.s.ask_deliver_as("sp1", &a, "[rundr] why?".to_owned(), Vec::new(), "question copied", &mut rune::Tx::default());
    assert!(w.s.sends.asked.is_some(), "asked before anything is sent");
    assert!(sends(&w).is_empty());
    w.s.send_answer(rundr_automations::explicit::Answer::Anyway, &mut rune::Tx::default());
    assert!(w.until(5.0, |w| !sends(w).is_empty()));
    assert_eq!(sends(&w).iter().map(|c| (c.only_if.clone(), c.force)).collect::<Vec<_>>(), [(None, false)]);
}

// ---- which agent: the label ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_agent_a_person_made_the_workspaces_own_is_the_one_and_a_label_on_a_gone_terminal_falls_back_to_asking() {
    let mut w = world(false);
    w.pin(T0);
    // Two agents in the space: asked which.
    w.s.model.add_tab("sp1", Tab::new("tab5", "second", "p5", "t5"));
    w.fake.add_terminal("t5", &["claude"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab5" }));
    w.fake.report("t5", "claude-code", "idle");
    w.refresh();
    assert!(matches!(rundr_automations::ask::choose(w.s.ask_agents("sp1")), rundr_automations::ask::Choice::Many(_)));
    let second = agent_of(&w, "t5");
    w.s.set_main_agent("sp1", &second);
    assert!(w.fake.wait_until(Duration::from_secs(3), |f| f.live()["terminals"].as_array().is_some_and(|t| t.iter().any(|r| r["address"] == "t5" && r["labels"]["rundr.main"] == "1"))), "the core's own label carries it");
    w.refresh();
    match rundr_automations::ask::choose(w.s.ask_agents("sp1")) {
        rundr_automations::ask::Choice::One(a) => assert_eq!(a.address, "t5", "later sends go there without asking"),
        other => panic!("{other:?}"),
    }
    // The labelled terminal is gone: the label is not found, and asking is back.
    w.s.live.remove("t5");
    w.s.model.remove_tab("tab5");
    assert!(w.s.main_agent("sp1").is_none());
    assert!(!matches!(rundr_automations::ask::choose(w.s.ask_agents("sp1")), rundr_automations::ask::Choice::Many(_)), "one agent is left: it is the one");
}

// ---- a workspace on another machine -----------------------------------------------------------------------------------------------------------

fn remote(w: &mut World) {
    w.s.model.add_space("sp3", "box", "/srv/box", Tab::new("tab9", "main", "p9", "vps/t7"));
    if let Some(sp) = w.s.model.space_mut("sp3") {
        sp.machine = Some("vps".into());
    }
    w.s.model.active = Some("sp2".into());
    w.s.documents.entry("vps".into()).or_default().available = true;
    w.fake.add_terminal("vps/t7", &["claude"], "/srv/box", json!({ "herdr.space": "sp3", "herdr.tab": "tab9" }));
    w.fake.report("vps/t7", "claude-code", "idle");
    w.agents.push(("vps/t7".to_owned(), drive(&w.fake, "vps/t7", SceneAgent::idle())));
    w.refresh();
    w.s.poll_automations();
}

#[test]
fn a_remote_workspaces_agent_is_sent_to_the_same_way_and_waits_with_the_reason_while_its_machine_is_down() {
    let mut w = world(false);
    remote(&mut w);
    w.pin(T0);
    let id = w.make("box", "Tell it", agent_stopped(), prompt("It stopped."), Mode::Enter);
    // The machine's connection is down: the message waits, and says why in the machine's own words.
    w.fake.machine_down("vps", "ssh: connection reset by peer");
    if let Some(slot) = w.s.documents.get_mut("vps") {
        slot.available = false;
        slot.error = Some("ssh: connection reset by peer".into());
    }
    w.happens("box", "agent", "stopped", "a1");
    w.quiet(10);
    assert!(sends(&w).is_empty());
    assert_eq!(w.info("box", &id).waiting.as_deref(), Some("not available on vps: ssh: connection reset by peer"));
    // It is back: the message goes, to the terminal on that machine, with no resize.
    w.fake.machine_up("vps");
    if let Some(slot) = w.s.documents.get_mut("vps") {
        slot.available = true;
        slot.error = None;
    }
    let sizes = w.fake.size_changes("vps/t7");
    assert!(w.until(5.0, |w| !sends(w).is_empty()));
    assert!(sends(&w)[0].text.starts_with("It stopped. ") && sends(&w)[0].terminal == "vps/t7", "{:?}", sends(&w));
    assert_eq!(w.fake.size_changes("vps/t7"), sizes);
    assert!(w.until(3.0, |w| w.info("box", &id).run_count == 1));
    assert_eq!(w.history("box").pop().and_then(|r| r.to).as_deref(), Some("vps/t7"));
}

#[test]
fn a_source_rundr_reads_on_this_computer_only_says_not_available_on_the_machine_at_once_and_in_the_list() {
    let mut w = world(false);
    remote(&mut w);
    w.pin(T0);
    let id = w.make("box", "Pipeline failed", checks_failed(), prompt("Fix it."), Mode::Wait);
    assert_eq!(w.info("box", &id).unavailable.as_deref(), Some("not available on vps: rundr reads merge requests on this computer only"));
    let rows: Vec<_> = rundr_feature_automations_ui::autos_groups(&w.s).into_iter().flat_map(|g| g.rows).collect();
    let row = rows.iter().find(|r| r.id == id).expect("the row");
    assert_eq!(row.unavailable.as_deref(), Some("not available on vps: rundr reads merge requests on this computer only"), "the list row says it");
}

// ---- a fresh agent ----------------------------------------------------------------------------------------------------------------------------

fn claude_template() -> TemplateFile {
    TemplateFile { name: "claude".into(), description: "the lab's helper".into(), command: "claude".into(), body: "You are a helper.".into() }
}

#[test]
fn a_fresh_agent_of_a_program_the_core_has_a_template_for_is_started_from_it_with_the_task_labelled_and_silent() {
    let mut w = world_with(true, vec![claude_template()]);
    w.s.delivery.templates = w.s.core.as_ref().expect("a core").templates().expect("the templates");
    w.pin(T0);
    let front = w.s.model.active.clone();
    let tab_behind = w.s.model.space("sp1").and_then(|sp| sp.active.clone());
    let tabs_before = w.s.model.space("sp1").map_or(0, |sp| sp.tabs.len());
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look at {job}."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(10.0, |w| !w.fake.runs().is_empty()), "the agent was started");
    let run = w.fake.runs().remove(0);
    assert_eq!(run.template.as_deref(), Some("claude"), "from the core's template: {run:?}");
    assert!(run.first.as_deref().is_some_and(|m| m.starts_with("You are a helper.") && m.contains("Look at [job]. ")), "the core sent the first message: {:?}", run.first);
    assert!(run.no_notify && run.parent.is_none(), "silent: the automation did not ask to be told");
    assert_eq!((run.cwd.as_deref(), run.on.as_deref()), (Some("/work/rundr"), None), "in the workspace's folder, on this machine");
    assert_eq!((run.labels["rundr.automation"].as_str(), run.labels["herdr.space"].as_str()), (Some(id.as_str()), Some("sp1")), "labelled with the automation, in the workspace");
    assert!(w.until(5.0, |w| w.s.model.space("sp1").map_or(0, |sp| sp.tabs.len()) == tabs_before + 1), "a new tab");
    let tabs = w.s.model.space("sp1").map(|sp| sp.tabs.clone()).unwrap_or_default();
    assert!(tabs.iter().any(|t| t.name == "Pipeline helper"), "named after the automation: {:?}", tabs.iter().map(|t| t.name.clone()).collect::<Vec<_>>());
    assert_eq!((w.s.model.active.clone(), w.s.model.space("sp1").and_then(|sp| sp.active.clone())), (front, tab_behind), "nothing was brought to the front, and the tab was not selected");
    assert!(w.until(3.0, |w| w.info("rundr", &id).run_count == 1));
    assert!(sends(&w).is_empty(), "no separate send: the template carries the first message");
}

#[test]
fn a_fresh_agent_the_core_has_no_template_for_is_started_by_its_command_and_the_message_follows_as_an_ordinary_send_with_no_readiness_guess() {
    let mut w = world(true);
    w.pin(T0);
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look at {job}."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(10.0, |w| !w.fake.runs().is_empty()), "the agent was started");
    let run = w.fake.runs().remove(0);
    assert!(run.template.is_none() && run.first.is_none(), "{run:?}");
    assert!(run.argv.iter().any(|a| a == "claude"), "its own command: {:?}", run.argv);
    // It reports itself as an agent (the fake `claude` does after a moment), and then the ordinary send goes: `if: idle`.
    assert!(w.until(10.0, |w| !sends(w).is_empty()), "sent once the core says it is idle");
    let call = &sends(&w)[0];
    assert_eq!((call.terminal.as_str(), call.only_if.as_deref(), call.force), (run.address.as_str(), Some("idle"), false));
    assert!(call.text.starts_with("Look at [job]. "), "{:?}", call.text);
    assert!(w.until(3.0, |w| w.info("rundr", &id).run_count == 1));
}

#[test]
fn past_the_cap_of_open_agent_tabs_a_run_is_skipped_with_the_reason() {
    let mut w = world_with(true, vec![claude_template()]);
    w.s.delivery.templates = w.s.core.as_ref().expect("a core").templates().expect("the templates");
    w.pin(T0);
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look."), Mode::Enter);
    for n in 0..3 {
        w.pin(T0 + n * 61_000);
        w.happens("rundr", "forge", "checks.failed", &format!("e{n}"));
        let want = (n + 1) as usize;
        assert!(w.until(10.0, |w| w.fake.runs().len() == want && w.info("rundr", &id).run_count == n as u64 + 1), "agent {want} started and its run recorded");
    }
    w.pin(T0 + 3 * 61_000);
    w.happens("rundr", "forge", "checks.failed", "e3");
    w.quiet(15);
    assert_eq!(w.fake.runs().len(), 3, "the limit is three tabs");
    let i = w.info("rundr", &id);
    assert_eq!(i.last_outcome, Some(Outcome::Skipped));
    assert!(i.last_output.as_deref().is_some_and(|o| o.contains("3 agents started by automations are still open") && o.contains("raise the limit in Settings")), "{:?}", i.last_output);
    assert_eq!(i.run_count, 3);
    assert_eq!(i.status, Status::Active, "skipped is not a failure");
}

#[test]
fn a_fresh_agent_that_never_reports_itself_pauses_the_automation_with_the_reason() {
    let mut w = world(false);
    w.pin(T0);
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(10.0, |w| !w.fake.runs().is_empty()));
    w.quiet(10);
    assert_eq!(w.info("rundr", &id).status, Status::Active, "it may still be starting");
    w.pin(T0 + 11 * 60_000);
    assert!(w.until(5.0, |w| w.info("rundr", &id).status == Status::Paused));
    assert!(sends(&w).is_empty(), "never sent: it never said it was an agent");
}
