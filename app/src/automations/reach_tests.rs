//! A person's own send, in process over the fake core (`rundr_core::fake`, built on what an isolated real herdr-core measured and checked against it by `send_conformance`): one `terminal.send` with no
//! `if` and never `force`, asked first where the program never reported a status, refused in a dialog (Copy instead) where it asks the person something; and "Always use this agent", the core's
//! own label. (An automation's sends are the engine's: `crates/rundr-service/tests`.)

use std::time::{Duration, Instant};

use rundr_core::fake::{self, Fake, Options};
use rundr_core::model::Tab;
use rune::AppSpec;
use serde_json::json;
use std::sync::{Arc, Mutex};

use rundr_automations::model::Ms;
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
    _home: tmp::Tmp,
    /// The programs behind the agents' terminals (`drive`).
    agents: Vec<(String, Arc<Mutex<SceneAgent>>)>,
}

const T0: Ms = 1_800_000_000_000;

fn world() -> World {
    let home = tmp::Tmp::new("reach");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "automations-empty").expect("the scene");
    build(&mut s);
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    s.link.core = Some(core);
    s.link.documents.entry(String::new()).or_default().available = true;
    fake.add_terminal("t1", &["claude"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    fake.report("t1", "claude-code", "idle");
    fake.add_terminal("t2", &["claude"], "/work/herdr-core", json!({ "herdr.space": "sp2", "herdr.tab": "tab2" }));
    fake.report("t2", "claude-code", "idle");
    let agents = vec![("t1".to_owned(), drive(&fake, "t1", SceneAgent::idle())), ("t2".to_owned(), drive(&fake, "t2", SceneAgent::idle()))];
    let mut w = World { s, fake, _home: home, agents };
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
        self.s.known.live = rundr_core::listing::shape_listing(&self.fake.live());
    }

    /// Polls the window as its clock does until `done`, for at most `secs`.
    fn until(&mut self, secs: f64, mut done: impl FnMut(&mut World) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.refresh();
            self.s.poll_sends(&mut rune::Tx::default());
            if done(self) {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// The agent behind the fake core's terminal `address`, as the test drives it.
    fn agent(&self, address: &str) -> Arc<Mutex<SceneAgent>> {
        self.agents.iter().find(|(a, _)| a == address).map(|(_, a)| a.clone()).unwrap_or_else(|| panic!("no agent behind {address}"))
    }

    fn pin(&mut self, ms: Ms) {
        self.s.lists.clock.pin(ms as u64);
    }
}

/// Every `terminal.send` the window made: what it asked of the core, as the core was asked.
fn sends(w: &World) -> Vec<rundr_core::fake::SendCall> {
    w.fake.sends()
}

fn agent_of(w: &World, address: &str) -> rundr_automations::ask::Agent {
    w.s.ask_agents("sp1").into_iter().chain(w.s.ask_agents("sp2")).find(|a| a.address == address).expect("an agent")
}

#[test]
fn a_persons_own_send_is_one_call_with_no_if_never_force_and_one_plain_line() {
    let mut w = world();
    w.pin(T0);
    let a = agent_of(&w, "t1");
    w.s.ask_deliver_as("sp1", &a, "[rundr] a\r\nb\u{1b}[31mc?".to_owned(), Default::default(), "question copied", &mut rune::Tx::default());
    assert!(w.until(5.0, |w| !sends(w).is_empty()));
    let calls = sends(&w);
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].only_if.as_deref(), calls[0].force, calls[0].wait), (None, false, false));
    assert!(calls[0].text.chars().all(|c| !c.is_control()), "{:?}", calls[0].text);
    assert_eq!(calls[0].text, "[rundr] ab[31mc?");
}

#[test]
fn a_persons_send_to_a_blocked_agent_is_refused_in_a_dialog_with_copy_and_never_forced() {
    let mut w = world();
    w.pin(T0);
    w.fake.block("t1", "claude-code", "permission");
    w.refresh();
    let a = agent_of(&w, "t1");
    w.s.ask_deliver_as("sp1", &a, "[rundr] why?".to_owned(), Default::default(), "question copied", &mut rune::Tx::default());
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
    let mut w = world();
    w.pin(T0);
    let record = w.s.known.live.get_mut("t1").expect("a record for t1");
    record.status = None;
    record.program = rundr_core::programs::Program { key: "claude".into(), name: "Claude Code".into(), ..Default::default() };
    let a = rundr_automations::ask::Agent { key: "p1".into(), address: "t1".into(), name: "Claude Code".into(), icon: None, tint: false, tab: "tab1".into(), tab_title: "main".into(), main: false, queueable: false };
    w.s.ask_deliver_as("sp1", &a, "[rundr] why?".to_owned(), Default::default(), "question copied", &mut rune::Tx::default());
    assert!(w.s.sends.asked.is_some(), "asked before anything is sent");
    assert!(sends(&w).is_empty());
    w.s.send_answer(rundr_automations::explicit::Answer::Anyway, &mut rune::Tx::default());
    assert!(w.until(5.0, |w| !sends(w).is_empty()));
    assert_eq!(sends(&w).iter().map(|c| (c.only_if.clone(), c.force)).collect::<Vec<_>>(), [(None, false)]);
}

// ---- which agent: the label ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_agent_a_person_made_the_workspaces_own_is_the_one_and_a_label_on_a_gone_terminal_falls_back_to_asking() {
    let mut w = world();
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
    w.s.known.live.remove("t5");
    w.s.model.remove_tab("tab5");
    assert!(w.s.ask_agents("sp1").iter().all(|a| !a.main), "no agent carries the label any more");
    assert!(!matches!(rundr_automations::ask::choose(w.s.ask_agents("sp1")), rundr_automations::ask::Choice::Many(_)), "one agent is left: it is the one");
}

// ---- a workspace on another machine -----------------------------------------------------------------------------------------------------------
