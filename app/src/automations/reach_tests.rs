//! Reaching the terminals of a workspace that is not in front, in process over the fake core (`rundr_core::fake`, built on what an isolated real herdr-core measured): a message is typed into the
//! agent terminal of a background workspace, on this machine or another, without a resize, a focus frame or a change of what is on screen; the person's typing counts per terminal; an agent that waits
//! for an answer is not typed over; a fresh agent is started in a new tab (a fake `claude` on a path of the test's own records what it was started with and what it was typed).

use std::time::{Duration, Instant};

use rundr_automations::engine::Input;
use rundr_automations::events;
use rundr_automations::model::{Action, Event as Auto, Mode, Ms, Outcome, Request, Scope, Source, Status, Target, Trigger};
use rundr_core::fake::{self, Fake, Options};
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
    bin: tmp::Tmp,
    _home: tmp::Tmp,
    /// The programs behind the agents' terminals (`drive`).
    agents: Vec<(String, Arc<Mutex<SceneAgent>>)>,
}

const T0: Ms = 1_800_000_000_000;

/// A fake `claude`: records its argv, folder and environment, prints a prompt after a moment (the fake core reports it as an agent then), and records every byte it is typed.
const FAKE_CLAUDE: &str = "#!/bin/sh\nlog=\"$FAKE_AGENT_LOG\"\n{ printf 'argv:'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; printf '\\n'; printf 'term:%s\\n' \"$TERM\"; printf 'hc:%s\\n' \"$HC_TERMINAL_ID\"; } >> \"$log\"\nsleep 0.3\nprintf 'READY\\r\\n\\r\\n\\342\\225\\255\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\225\\256\\r\\n\\342\\224\\202 > \\033[2mTry it\\033[22m \\342\\224\\202\\r\\n\\342\\225\\260\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\224\\200\\342\\225\\257\\r\\n  ? for shortcuts\\r\\n'\ncat >> \"$log.stdin\"\n";

fn world(report: bool) -> World {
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
    let options = Options { path: vec![bin.to_path_buf()], ready: "READY".into(), report: report.then(|| "claude".to_owned()), machines: vec!["vps".into()], env: vec![("FAKE_AGENT_LOG".into(), bin.join("agent.log").to_string_lossy().into_owned())] };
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
    let mut w = World { s, fake, bin, _home: home, agents };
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

    /// The window's clock goes on by this much with every poll of a test: the delivery machine looks at a screen twice, 400 ms apart, and the clock a test pins does not move by itself.
    const STEP: Ms = 50;

    /// Polls the window as its clock does until `done`, for at most `secs`.
    fn until(&mut self, secs: f64, mut done: impl FnMut(&mut World) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.refresh();
            self.s.poll_automations();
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

    /// What was typed into `address`, with the bracketed paste marks taken off (a program that asked for paste is typed its text between them).
    fn typed_text(&self, address: &str) -> String {
        self.typed(address).replace("\u{1b}[200~", "").replace("\u{1b}[201~", "")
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
        let request = Request { name: name.to_owned(), trigger, action, expires: None, directory: Some(dir.clone()), session_id: None, scope: Some(Scope::Workspace), mode: Some(mode), catch_up: None, max_runs: None };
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

    fn typed(&self, address: &str) -> String {
        String::from_utf8_lossy(&self.fake.typed(address)).into_owned()
    }

    fn log(&self, file: &str) -> String {
        std::fs::read_to_string(self.bin.join(file)).unwrap_or_default()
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

// ---- typing into a workspace that is not in front -------------------------------------------------------------------------------------------

#[test]
fn a_message_for_the_workspace_behind_is_typed_without_a_resize_a_focus_frame_or_a_change_of_what_is_shown() {
    let mut w = world(false);
    w.pin(T0);
    let front = w.s.model.active.clone();
    let tab_behind = w.s.model.space("sp1").and_then(|sp| sp.active.clone());
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), Mode::Wait);
    let sizes = w.fake.size_changes("t1");
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.typed("t1").is_empty()), "typed into the terminal of the workspace behind");
    let text = w.typed_text("t1");
    assert!(text.starts_with("Look at [job]. ") && text.contains("\"job\":\"test\"") && !text.contains('\r'), "the instruction, then the event as data, and no Enter in 'wait for me': {text:?}");
    assert_eq!(w.fake.size_changes("t1"), sizes, "the program was not resized");
    assert_eq!(w.fake.focus_frames("t1"), 0, "no focus frame: the core does not count the terminal as looked at");
    assert!(w.fake.wait_until(Duration::from_secs(2), |f| f.viewers("t1") == 0), "the viewer is gone again");
    assert_eq!((w.s.model.active.clone(), w.s.model.space("sp1").and_then(|sp| sp.active.clone())), (front, tab_behind), "the workspace in front and the tab behind are what they were");
    assert!(w.until(3.0, |w| w.info("rundr", &id).run_count == 1), "accepted: the run is counted");
    let run = w.history("rundr").pop().expect("a history entry");
    assert_eq!((run.to.as_deref(), run.outcome), (Some("t1"), Outcome::Fired));
    let toast = w.s.toasts.take_queue().into_iter().find(|t| t.title == "Automation typed into rundr").expect("the toast says where");
    assert_eq!(toast.show.as_deref(), Some("t1"), "its button shows the terminal");
    assert!(w.s.autos.marks.contains_key("t1"), "the terminal carries the mark");
}

#[test]
fn the_person_typing_counts_per_terminal_not_per_workspace_in_front_and_a_peeked_terminal_counts() {
    let mut w = world(false);
    w.pin(T0);
    w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    // The person types in the agent of the workspace in front: another terminal, so the message for rundr's agent goes.
    let (front_key, _) = w.workspace("herdr-core");
    w.s.auto_run(vec![Input::PersonTyped { workspace: front_key, terminal: "t2".into(), now: T0 }]);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.typed("t1").is_empty()), "typing in t2 does not hold a message for t1");
    // The person peeks at rundr's agent (it has no pane open here) and types: that terminal is left alone for ten seconds.
    let mut w = world(false);
    w.pin(T0);
    w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    let term = rundr_term::Terminal::new(crate::look::terminal_config(&w.s.settings, w.s.dark()));
    w.s.terms.insert("peek:t1".into(), crate::terms::TermSlot { key: "peek:t1".into(), address: "t1".into(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: "t1".into() });
    w.s.person_typed("peek:t1", b"x");
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(15);
    assert!(w.fake.typed("t1").is_empty(), "they typed there a moment ago");
    let (key, _) = w.workspace("rundr");
    let waiting = rundr_feature_automations_ui::autos_engine(&w.s).unwrap().list(&key).into_iter().find_map(|i| i.waiting);
    assert_eq!(waiting.as_deref(), Some("you typed in the agent's terminal a moment ago"));
    w.pin(T0 + 11_000);
    assert!(w.until(5.0, |w| !w.fake.typed("t1").is_empty()), "ten seconds on it is typed");
}

#[test]
fn an_agent_that_waits_for_an_answer_is_not_typed_over_and_gets_the_message_when_it_is_between_turns() {
    let mut w = world(false);
    w.pin(T0);
    w.fake.report("t1", "claude-code", "blocked");
    w.refresh();
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(15);
    assert!(w.fake.typed("t1").is_empty(), "an Enter could answer its question");
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code is waiting for your answer"));
    w.fake.report("t1", "claude-code", "idle");
    assert!(w.until(5.0, |w| w.typed("t1").ends_with('\r')), "the text, then Enter once it was seen on the input line");
    assert!(w.typed("t1").ends_with('\r'), "'press Enter': the one control byte, after the text");
    assert_eq!(w.agent("t1").lock().expect("the agent").submitted.len(), 1, "and the agent got one message");
}

// ---- only at a known agent's empty input line ---------------------------------------------------------------------------------------------------

/// "Look at the job" in rundr (whose agent is `t1`) in `mode`, with the event happened; the polls go on for a while (the clock with them).
fn happens_in(w: &mut World, mode: Mode) -> String {
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}."), mode);
    w.happens("rundr", "forge", "checks.failed", "e1");
    w.quiet(40);
    id
}

#[test]
fn an_agent_whose_screen_asks_a_question_is_not_typed_into_even_when_its_report_says_idle() {
    for mode in [Mode::Wait, Mode::Enter] {
        let mut w = world(false);
        w.pin(T0);
        w.agent("t1").lock().expect("the agent").asking = true;
        w.repaint("t1");
        let id = happens_in(&mut w, mode);
        assert!(w.fake.typed("t1").is_empty(), "{mode:?}: nothing typed, so no Enter can answer the dialog");
        assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code is asking you to choose"));
        assert!(w.s.autos.marks.is_empty(), "nothing typed: no mark");
        // The dialog is answered: the next look types.
        w.agent("t1").lock().expect("the agent").asking = false;
        w.repaint("t1");
        w.pin(w.now() + 6_000);
        assert!(w.until(5.0, |w| !w.fake.typed("t1").is_empty()), "{mode:?}");
    }
}

#[test]
fn text_already_on_the_input_line_is_never_appended_to_and_no_enter_is_pressed_on_it() {
    for mode in [Mode::Wait, Mode::Enter] {
        let mut w = world(false);
        w.pin(T0);
        *w.agent("t1").lock().expect("the agent") = SceneAgent::with_draft("half a thought");
        w.repaint("t1");
        let id = happens_in(&mut w, mode);
        assert!(w.fake.typed("t1").is_empty(), "{mode:?}: nothing typed over a draft, nothing sent");
        assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("there is text on Claude Code's input line already"));
        assert_eq!(w.agent("t1").lock().expect("the agent").input, "half a thought");
        assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty());
    }
}

#[test]
fn a_report_that_is_not_idle_stops_the_message_in_each_of_its_words() {
    for (word, why) in [("working", "Claude Code is working"), ("blocked", "Claude Code is waiting for your answer"), ("error", "Claude Code reported an error and may be waiting for you"), ("pondering", "Claude Code reported a status rundr does not know (pondering)")] {
        let mut w = world(false);
        w.pin(T0);
        w.fake.report("t1", "claude-code", word);
        w.refresh();
        let id = happens_in(&mut w, Mode::Enter);
        assert!(w.fake.typed("t1").is_empty(), "{word}");
        assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some(why), "{word}");
    }
}

/// An agent CLI that never reports a status (no status integration) is a terminal rundr cannot tell the state of: it is named in the row, and nothing is typed. A plain shell is no agent at all.
#[test]
fn an_agent_that_reports_nothing_and_a_plain_shell_are_not_typed_into() {
    let mut w = world(false);
    w.pin(T0);
    // rundr's terminal t1 runs `claude` but has never reported: take its report away.
    let record = w.s.live.get_mut("t1").expect("a record for t1");
    record["status"] = serde_json::Value::Null;
    record["program"] = json!({ "key": "claude", "name": "Claude Code", "agent": false, "shell": false });
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    for _ in 0..40 {
        w.s.poll_automations();
        w.pin(w.now() + World::STEP);
    }
    assert!(w.fake.typed("t1").is_empty());
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code has not reported a status, so rundr cannot tell that it is at its input line"));
    // A shell in the workspace: no agent terminal at all.
    let mut w = world(false);
    w.pin(T0);
    w.s.live.get_mut("t1").expect("a record for t1")["program"] = json!({ "key": "shell", "name": "Shell", "agent": false, "shell": true });
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    for _ in 0..40 {
        w.s.poll_automations();
        w.pin(w.now() + World::STEP);
    }
    assert!(w.fake.typed("t1").is_empty());
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("no agent terminal in this workspace"));
}

/// The report is older than the terminal's own output by more than the bound: the agent started something it never said. (The window knows the terminal's output only for a terminal it shows.)
#[test]
fn a_report_the_terminals_output_has_overtaken_is_stale_and_does_not_let_a_message_through() {
    let mut w = world(false);
    w.pin(T0);
    w.fake.set_clock(T0 - 60_000);
    w.fake.report("t1", "claude-code", "idle");
    w.refresh();
    w.s.autos.outputs.entry("t1".to_owned()).or_default().bytes(T0);
    let id = happens_in(&mut w, Mode::Wait);
    assert!(w.fake.typed("t1").is_empty());
    assert_eq!(w.info("rundr", &id).waiting.as_deref(), Some("Claude Code's status (idle) is 60 s older than what its terminal has shown since"));
}

#[test]
fn the_text_goes_in_as_a_paste_and_enter_is_a_separate_byte_after_the_screen_showed_it() {
    let mut w = world(false);
    w.pin(T0);
    w.make("rundr", "Look at the job", checks_failed(), prompt("Look at {job}.\rThen press enter.\n"), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(8.0, |w| w.typed("t1").ends_with('\r')), "typed, then Enter");
    let typed = w.typed("t1");
    assert!(typed.starts_with("\u{1b}[200~Look at [job]. Then press enter. ") && typed.contains("\u{1b}[201~\r"), "a paste (the agent asked for bracketed paste), one line, then the Enter: {typed:?}");
    assert_eq!(typed.matches('\r').count(), 1, "the one Enter, and no other line break");
    assert_eq!(w.agent("t1").lock().expect("the agent").submitted.len(), 1);
}

#[test]
fn when_the_text_cannot_be_seen_on_the_input_line_enter_is_not_pressed_and_the_run_says_so() {
    let mut w = world(false);
    w.pin(T0);
    w.agent("t1").lock().expect("the agent").swallow = true;
    let id = w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(8.0, |w| w.info("rundr", &id).run_count == 1), "the run is accepted all the same");
    assert!(!w.typed("t1").ends_with('\r'), "no Enter: {:?}", w.typed("t1"));
    assert!(w.agent("t1").lock().expect("the agent").submitted.is_empty());
    let i = w.info("rundr", &id);
    assert!(i.last_output.as_deref().is_some_and(|o| o.starts_with("Typed, not sent: could not confirm")), "{:?}", i.last_output);
    // The mark says the line waits for the person: Enter was not pressed.
    assert!(w.s.autos.marks.contains_key("t1"));
}

#[test]
fn only_the_terminal_that_received_the_text_carries_the_mark() {
    let mut w = world(false);
    w.pin(T0);
    w.make("rundr", "Look at the job", checks_failed(), prompt("Look."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(8.0, |w| w.s.autos.marks.contains_key("t1")));
    assert!(!w.s.autos.marks.contains_key("t2") && !w.s.autos.marks.contains_key("t3"), "{:?}", w.s.autos.marks.keys().collect::<Vec<_>>());
    assert!(w.agent("t2").lock().expect("the agent").input.is_empty(), "the other agent was left alone");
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
fn a_remote_workspaces_agent_is_typed_into_the_same_way_and_waits_with_the_reason_while_its_machine_is_down() {
    let mut w = world(false);
    remote(&mut w);
    w.pin(T0);
    let id = w.make("box", "Tell it", agent_stopped(), prompt("It stopped."), Mode::Wait);
    // The machine's connection is down: the message waits, and says why in the machine's own words.
    w.fake.machine_down("vps", "ssh: connection reset by peer");
    if let Some(slot) = w.s.documents.get_mut("vps") {
        slot.available = false;
        slot.error = Some("ssh: connection reset by peer".into());
    }
    w.happens("box", "agent", "stopped", "a1");
    w.quiet(10);
    assert!(w.fake.typed("vps/t7").is_empty());
    assert_eq!(w.info("box", &id).waiting.as_deref(), Some("not available on vps: ssh: connection reset by peer"));
    // It is back: the message goes, to the terminal on that machine, with no resize.
    w.fake.machine_up("vps");
    if let Some(slot) = w.s.documents.get_mut("vps") {
        slot.available = true;
        slot.error = None;
    }
    let sizes = w.fake.size_changes("vps/t7");
    assert!(w.until(5.0, |w| !w.fake.typed("vps/t7").is_empty()));
    assert!(w.typed_text("vps/t7").starts_with("It stopped. "), "{:?}", w.typed("vps/t7"));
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
    let toast = w.s.toasts.take_queue();
    assert!(toast.iter().all(|t| t.title != "Automation typed into box"), "and nothing waits silently");
    let rows: Vec<_> = rundr_feature_automations_ui::autos_groups(&w.s).into_iter().flat_map(|g| g.rows).collect();
    let row = rows.iter().find(|r| r.id == id).expect("the row");
    assert_eq!(row.unavailable.as_deref(), Some("not available on vps: rundr reads merge requests on this computer only"), "the list row says it");
}

// ---- a fresh agent ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_fresh_agent_starts_in_a_new_tab_of_the_workspace_behind_is_typed_once_it_is_ready_and_a_second_run_starts_a_second_tab() {
    let mut w = world(true);
    w.pin(T0);
    let front = w.s.model.active.clone();
    let tab_behind = w.s.model.space("sp1").and_then(|sp| sp.active.clone());
    let tabs_before = w.s.model.space("sp1").map_or(0, |sp| sp.tabs.len());
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look at {job}."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.runs().is_empty()), "the agent was started");
    let runs = w.fake.runs();
    let run = &runs[0];
    assert_eq!(run.argv, ["claude"], "bare: the prompt is typed, not an argument, in 'wait for me'");
    assert_eq!((run.cwd.as_deref(), run.on.as_deref()), (Some("/work/rundr"), None), "in the workspace's folder, on this machine");
    assert_eq!((run.labels["rundr.automation"].as_str(), run.labels["herdr.space"].as_str()), (Some(id.as_str()), Some("sp1")), "labelled with the automation, in the workspace");
    let tabs = w.s.model.space("sp1").map(|sp| sp.tabs.clone()).unwrap_or_default();
    assert_eq!(tabs.len(), tabs_before + 1, "a new tab");
    assert!(tabs.iter().any(|t| t.name == "Pipeline helper"), "named after the automation: {:?}", tabs.iter().map(|t| t.name.clone()).collect::<Vec<_>>());
    assert_eq!((w.s.model.active.clone(), w.s.model.space("sp1").and_then(|sp| sp.active.clone())), (front, tab_behind), "nothing was brought to the front, and the tab was not selected");
    // Not yet typed: it has not reported itself as an agent. Then it does, and the prompt is typed once, with no Enter.
    let address = run.address.clone();
    assert!(w.until(10.0, |w| !w.fake.typed(&address).is_empty()), "typed once it is an agent");
    let text = w.typed(&address);
    assert!(text.starts_with("Look at [job]. ") && !text.contains('\r'), "{text:?}");
    assert!(w.fake.wait_until(Duration::from_secs(5), |_| w.log("agent.log.stdin") == text), "the agent read exactly what was typed: {:?}", w.log("agent.log.stdin"));
    let log = w.log("agent.log");
    assert!(log.contains("argv:\n") && log.contains("term:xterm-256color") && log.contains(&format!("hc:{address}")), "{log}");
    assert!(w.until(3.0, |w| w.info("rundr", &id).run_count == 1));
    assert_eq!(w.history("rundr").pop().and_then(|r| r.to), Some(address.clone()), "the run records the terminal");
    // A second event, a minute on: a second tab, a second agent.
    w.pin(T0 + 61_000);
    w.happens("rundr", "forge", "checks.failed", "e2");
    assert!(w.until(5.0, |w| w.fake.runs().len() == 2), "a new child each run");
    assert_ne!(w.fake.runs()[1].address, address);
    assert_eq!(w.s.model.space("sp1").map_or(0, |sp| sp.tabs.len()), tabs_before + 2);
}

#[test]
fn a_fresh_agent_that_presses_enter_gets_the_prompt_as_its_first_message_and_nothing_is_typed() {
    let mut w = world(true);
    w.pin(T0);
    w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look at {job}."), Mode::Enter);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.runs().is_empty()));
    let run = w.fake.runs().remove(0);
    assert_eq!(run.argv.len(), 2, "the agent and its first message: {:?}", run.argv);
    assert!(run.argv[1].starts_with("Look at [job]. "), "{:?}", run.argv);
    assert!(w.until(5.0, |w| w.log("agent.log").contains("argv: [Look at [job]. ")), "{}", w.log("agent.log"));
    assert!(w.fake.typed(&run.address).is_empty(), "started with it: nothing to type");
}

#[test]
fn past_the_cap_of_open_agent_tabs_a_run_is_skipped_with_the_reason() {
    let mut w = world(true);
    w.pin(T0);
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look."), Mode::Enter);
    for n in 0..3 {
        w.pin(T0 + n * 61_000);
        w.happens("rundr", "forge", "checks.failed", &format!("e{n}"));
        let want = (n + 1) as usize;
        assert!(w.until(5.0, |w| w.fake.runs().len() == want), "agent {want} started");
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
    let id = w.make("rundr", "Pipeline helper", checks_failed(), fresh("claude", "Look."), Mode::Wait);
    w.happens("rundr", "forge", "checks.failed", "e1");
    assert!(w.until(5.0, |w| !w.fake.runs().is_empty()));
    w.quiet(10);
    assert_eq!(w.info("rundr", &id).status, Status::Active, "it may still be starting");
    w.pin(T0 + 91_000);
    assert!(w.until(5.0, |w| w.info("rundr", &id).status == Status::Paused));
    let reason = w.info("rundr", &id).last_output.unwrap_or_default();
    assert!(reason.contains("did not report itself as an agent within 90 seconds"), "{reason}");
    assert!(w.fake.typed(&w.fake.runs()[0].address).is_empty(), "never typed");
}
