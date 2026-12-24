//! Scenes of the Automations page: the page (empty, with the shipped defaults, mixed states, one paused with its reason, a workspace's own layer, history, the paused-all banner), the editor in
//! each family of trigger, the simple conditions, the script with an error, the Test panel, the dialogs, the marks (pane header, sidebar), the toast and the Settings section.
//!
//! A scene never reads the automations of `$RUNDR_HOME`: its engine is opened over a folder of its own inside it (`scene-automations/`, which the caller's scratch home or a test's guard removes) and filled by
//! the engine's own commands (create, run now, pause) at a pinned clock, so what the page shows (last fired, next due, history, a pause and its reason) is what a real run leaves, not a drawing of it.

use rundr_automations::client::Client;
use rundr_automations::engine::live::{CoreFact, EngineState, NotRunning};
use rundr_automations::engine::{Engine, Input};
use rundr_automations::events;
use rundr_automations::model::{Action, Event, Mode, Ms, Request, Scope, Source, Target, Trigger, parse_iso};
use rundr_automations::store::Store;
use rune::{TextEdit, Tx};

use rundr_automations::scene_agent::SceneAgent;

use super::waiting;
use rundr_feature_automations_ui::draft::{Draft, Family, Kind, Where};
use rundr_feature_automations_ui::{Tab, mode};
use crate::state::Rundr;

/// The instant every scene is drawn at: a Monday morning.
/// The scene's engine, to do what a person would through the page (a scene has an engine of its own in the process).
fn engine(s: &mut Rundr) -> &mut rundr_automations::client::Client {
    &mut s.automations.as_mut().expect("an engine").client
}

fn now() -> Ms {
    parse_iso("2026-09-14T10:00:00Z").expect("a fixed instant")
}

const MIN: Ms = 60_000;
const HOUR: Ms = 60 * MIN;

fn pin(s: &mut Rundr, ms: Ms) {
    s.activity_clock.pin(ms as u64);
}

/// What the core says of the agent at `address`: `word` (and `kind` for a block), reported three minutes before the scenes' instant.
pub(super) fn report_as(s: &mut Rundr, address: &str, word: &str, kind: Option<&str>) {
    s.model.set_word(address, Some(word.into()), Some("claude-code".into()), true);
    if let Some(record) = s.live.get_mut(address) {
        record["status"] = serde_json::json!(word);
        record["status_ms"] = serde_json::json!(now() - 3 * MIN);
        record["report"] = serde_json::json!({ "state": word, "app": "claude-code", "kind": kind });
    }
}

/// The delivery machine's turns, which are a moment apart (its two looks at a screen are 400 ms apart): the pinned clock goes on in half seconds for ten seconds, as the window's own poll would.
fn settle(s: &mut Rundr) {
    let begin = rundr_feature_automations_ui::autos_now(s);
    for turn in 1..=20 {
        pin(s, begin + turn * 500);
        s.poll_automations();
    }
}

/// Two workspaces (rundr, and herdr-core in front), the clock pinned, and an engine over a store of its own; the shipped defaults arrive when asked for.
fn open(s: &mut Rundr, name: &str, defaults: bool) {
    waiting(s);
    // Both agents are between turns by their own report, three minutes ago, and show an empty input line (`waiting` has one working and one asking a question): an automation types into an agent
    // only where it is known to be at its input line.
    for address in ["t1", "t2"] {
        report_as(s, address, "idle", None);
        super::agent::install(s, address, SceneAgent::idle());
    }
    pin(s, now());
    attach_engine(s, name, defaults);
}

/// An engine of the scene's own, in this process, adopted by the window as the one that runs (the Changes scenes of the queue have no Automations page).
pub(crate) fn attach_engine(s: &mut Rundr, name: &str, defaults: bool) {
    // Every scene (and every test that draws one) has a folder of its own: they run side by side. It is under the scene's own `RUNDR_HOME` (the caller's scratch folder, or a test's
    // guard), so nothing is left in the system temp folder.
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = rundr_settings::home_dir().join("scene-automations").join(format!("{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::open(dir);
    let mut engine = Engine::open(store.clone(), now(), Some("UTC".to_owned()));
    if defaults {
        engine.seed_defaults(now()).expect("the defaults are seeded");
    }
    // The scene's engine is in this process (`automations_pump`); the page is told it runs, since three hours.
    let mut client = Client::open(store, now(), Some("UTC".to_owned()), crate::automations::cli::this_build());
    client.attach_local(engine, running());
    s.automations_adopt(client);
    s.poll_automations();
}

/// What the person queued for `terminal` of the workspace `key`, as the engine holds it: `(text, where it came from, its send record)`, in the order they go.
pub(super) fn queue_for(s: &mut Rundr, key: &str, terminal: &str, items: &[(&str, rundr_automations::held::Origin, Option<String>)]) {
    let at = rundr_feature_automations_ui::autos_now(s);
    for (text, origin, record) in items {
        let told = s.automations.as_mut().map(|a| a.client.queue(key, terminal, text, origin.clone(), record.clone(), at));
        assert!(matches!(told, Some(Ok(()))), "the engine takes the queue: {told:?}");
    }
    s.poll_automations();
}

/// What a running engine says of itself in a scene.
fn running() -> EngineState {
    EngineState::Running { pid: 4242, since: now() - 3 * HOUR, version: crate::automations::cli::this_build(), core: Some(CoreFact::Connected { id: "scene".to_owned(), version: "0.1.22".to_owned() }), draining: false, socket: None, older: false }
}

fn event_trigger(server: &str, event: &str) -> Trigger {
    Trigger::Event { server: server.to_owned(), event: event.to_owned(), args: None }
}

fn args_trigger(server: &str, event: &str, key: &str, n: u64) -> Trigger {
    Trigger::Event { server: server.to_owned(), event: event.to_owned(), args: Some([(key.to_owned(), serde_json::json!(n))].into_iter().collect()) }
}

fn prompt(text: &str) -> Action {
    Action::Prompt { prompt: text.to_owned(), to: None }
}

fn request(name: &str, trigger: Trigger, action: Action, scope: Scope, mode: Mode) -> Request {
    Request { name: name.to_owned(), trigger, action, expires: None, directory: None, session_id: None, scope: Some(scope), mode: Some(mode), catch_up: None, max_runs: None, wait_turn: None, tell_parent: None }
}

/// The key of the n-th workspace the engine knows, the one in front first (herdr-core), then rundr.
fn workspace(s: &Rundr, n: usize) -> (String, String, String) {
    let list = rundr_feature_automations_ui::autos_engine(s).expect("an engine").workspaces();
    let mut list: Vec<_> = list.into_iter().collect();
    list.sort_by_key(|w| !w.front);
    let w = &list[n];
    (w.key.clone(), w.directory.clone(), w.name.clone())
}

/// Creates an automation as the person would (it starts active), and carries out what the engine asks.
fn make(s: &mut Rundr, mut r: Request, ws: usize) -> String {
    let (_, directory, name) = workspace(s, ws);
    if r.scope == Some(Scope::Workspace) {
        r.directory = Some(directory.clone());
    }
    let at = rundr_feature_automations_ui::autos_now(s);
    let created = engine(s).create(r, Source::User, Some(&directory), &name, false, at).expect("a valid scene automation");
    s.poll_automations();
    created.definition.id
}

fn sample(server: &str, name: &str) -> Event {
    events::sample(server, name, None, now()).expect("a sample of a known kind")
}

/// "Run now" on a sample at `when`: a real run, with the history entry a real one has.
fn fire(s: &mut Rundr, id: &str, ws: usize, event: Option<Event>, when: Ms) {
    pin(s, when);
    let (key, ..) = workspace(s, ws);
    engine(s).run_now(id, &key, event, when).expect("a run");
    s.poll_automations();
}

fn pause(s: &mut Rundr, id: &str) {
    let at = rundr_feature_automations_ui::autos_now(s);
    engine(s).pause(id, None, at).expect("a pause");
    s.poll_automations();
}

/// The page, open on every workspace.
fn page(s: &mut Rundr) {
    rundr_feature_automations_ui::open_autos(s, None);
    s.autos.selected = rundr_feature_automations_ui::autos_groups(s).first().and_then(|g| g.rows.first()).map(|r| r.id.clone());
}

fn select(s: &mut Rundr, name: &str) {
    let id = rundr_feature_automations_ui::autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.name == name).map(|r| r.id.clone()).expect("the automation is listed");
    s.autos.selected = Some(id);
}

/// A set of automations in every state a list shows.
fn mixed(s: &mut Rundr, name: &str) {
    open(s, name, false);
    let failed = make(s, request("Pipeline failed \u{2192} fix it", event_trigger("forge", "checks.failed"), prompt("Request {request}: a pipeline job failed: {job} in stage {stage}. Find the cause and fix it on this branch."), Scope::All, Mode::Hold), 0);
    make(s, request("Reviewer commented \u{2192} look", event_trigger("forge", "comment.created"), prompt("{login} commented on {request}. Read the thread and say what you would change."), Scope::All, Mode::Hold), 0);
    let idle = make(s, request("Idle agent \u{2192} nudge it", args_trigger("agent", "idle", "minutes", 20), prompt("You have been idle for a while: pick up the next item on the list."), Scope::All, Mode::Hold), 0);
    make(s, request("Rebase when behind", args_trigger("git", "behind", "by", 5), prompt("The branch is behind {target}: rebase it and run the tests."), Scope::Workspace, Mode::Send), 0);
    let standup = make(s, request("Weekday standup summary", Trigger::Cron { cron: "0 9 * * 1-5".to_owned(), tz: Some("UTC".to_owned()) }, Action::Prompt { prompt: "Summarise yesterday's changes.".to_owned(), to: Some(Target::Notify { notify: true }) }, Scope::All, Mode::Hold), 0);
    let scripted = make(s, request("Summarise the failing log", event_trigger("forge", "checks.failed"), Action::Code { code: "return { send: { prompt: input.event.nothing.here } };".to_owned(), args: None, to: None }, Scope::Workspace, Mode::Hold), 1);
    fire(s, &failed, 0, Some(sample("forge", "checks.failed")), now() - 26 * MIN);
    // The held message was sent by the person: nothing is held for the agent any more, and the history says who sent it.
    let held = rundr_feature_automations_ui::autos_engine(s).and_then(|e| e.held_for("t2")).map(|h| (h.workspace, h.terminal));
    if let Some((workspace, terminal)) = held {
        rundr_feature_automations_ui::autos_held_send(s, &workspace, &terminal, None);
        s.poll_automations();
    }
    fire(s, &standup, 0, None, now() - HOUR);
    // Three scripts that fail in a row pause the automation, with the reason.
    for i in 0..3 {
        fire(s, &scripted, 1, Some(sample("forge", "checks.failed")), now() - 20 * MIN + i * MIN);
    }
    pin(s, now());
    pause(s, &idle);
    s.poll_automations();
    // What the seeding told (a notify-only run, a pause) is not what the scene is about.
    let _ = s.toasts.take_queue();
    page(s);
    select(s, "Pipeline failed \u{2192} fix it");
}

// ---- the page ---------------------------------------------------------------------------------------------------------------------------

pub fn empty(s: &mut Rundr) {
    open(s, "empty", true);
    let ids: Vec<String> = rundr_feature_automations_ui::autos_engine(s).expect("an engine").definitions().iter().map(|d| d.id.clone()).collect();
    for id in ids {
        let at = rundr_feature_automations_ui::autos_now(s);
        engine(s).delete(&id, at).expect("a delete");
    }
    page(s);
}

pub fn defaults(s: &mut Rundr) {
    open(s, "defaults", true);
    rundr_feature_automations_ui::open_autos(s, None);
}

pub fn mixed_states(s: &mut Rundr) {
    mixed(s, "mixed");
}

/// An automation paused by what it did: the reason, "Resume" and "Show last output".
pub fn paused_reason(s: &mut Rundr) {
    mixed(s, "paused");
    select(s, "Summarise the failing log");
}

pub fn paused_all(s: &mut Rundr) {
    mixed(s, "paused-all");
    rundr_feature_automations_ui::autos_run_all(s, false);
}

/// A definitions file edited by hand: loaded paused, with its reason.
pub fn edited_outside(s: &mut Rundr) {
    open(s, "outside", false);
    let id = make(s, request("Pipeline failed \u{2192} fix it", event_trigger("forge", "checks.failed"), prompt("Fix the failing job."), Scope::All, Mode::Hold), 0);
    let path = rundr_feature_automations_ui::autos_engine(s).expect("an engine").store().definitions_path();
    let text = std::fs::read_to_string(&path).expect("the definitions file");
    std::fs::write(&path, text.replace("Fix the failing job.", "Fix the failing job, then merge it.")).expect("a hand edit");
    s.poll_automations();
    page(s);
    s.autos.selected = Some(id);
}

/// An automation's own history: what it did and the exact text typed, opened on the newest line.
pub fn history(s: &mut Rundr) {
    mixed(s, "history");
    s.autos.open_folds.insert(format!("auto-history/0/{}", now() - 26 * MIN));
    s.autos.scroll_to = Some("auto-section-history".to_owned());
}

// ---- the engine ---------------------------------------------------------------------------------------------------------------------------

/// The engine is not running: the first fact on the page, and the button that starts it.
pub fn engine_off(s: &mut Rundr) {
    mixed(s, "engine-off");
    engine(s).pretend(EngineState::NotRunning(NotRunning::Gone { pid: 4242, last_seen: now() - 2 * HOUR }));
    // The toast that says it stopped is not what the scene is about.
    s.poll_automations();
    let _ = s.toasts.take_queue();
}

/// An engine of an older build runs: the page says so, with the button that hands over to this one.
pub fn engine_old(s: &mut Rundr) {
    mixed(s, "engine-old");
    let version = rundr_automations::lease::Version { semver: "0.0.9".to_owned(), built: now() - 9 * 24 * HOUR };
    engine(s).pretend(EngineState::Running { pid: 4242, since: now() - 9 * HOUR, version, core: Some(CoreFact::Connected { id: "scene".to_owned(), version: "0.1.22".to_owned() }), draining: false, socket: None, older: true });
}

/// The page opened after a while away: what happened since the person was last here, and a message that waits for them.
pub fn since_last(s: &mut Rundr) {
    held_row(s);
    rundr_feature_automations_ui::close_autos(s);
    s.autos.restore(now() - 5 * HOUR, Default::default(), now() - 5 * HOUR);
    page(s);
}

/// The sidebar after runs nobody looked at: one space with a request, whose run is a bolt at its line's end, and one where the run failed.
pub fn traces(s: &mut Rundr) {
    mixed(s, "traces");
    rundr_feature_automations_ui::close_autos(s);
    s.autos.restore(0, Default::default(), 1);
    super::found(s, "sp2", super::request(rundr_explain::model::Forge::Gitlab, 565, "Carry the section git prints", "acme/rundr", rundr_explain::forge::Checks::Running, rundr_explain::forge::Review::Pending, "main"));
}

/// The one-time notice, shown when the window is quit with automations active: they keep running without it.
pub fn keep_notice(s: &mut Rundr) {
    mixed(s, "keep-notice");
    rundr_feature_automations_ui::close_autos(s);
    s.keep_show(true);
}

// ---- a workspace's layer ----------------------------------------------------------------------------------------------------------------

pub fn workspace_view(s: &mut Rundr) {
    mixed(s, "workspace");
    let (key, ..) = workspace(s, 0);
    let reviewer = rundr_feature_automations_ui::autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.name.starts_with("Reviewer")).map(|r| r.id.clone()).expect("a global automation");
    let idle = rundr_feature_automations_ui::autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.name.starts_with("Idle")).map(|r| r.id.clone()).expect("a global automation");
    rundr_feature_automations_ui::autos_switch(s, &reviewer, &key, true);
    // "Customise for this workspace": its own text, typed in the editor and saved as an override.
    let mut tx = Tx::default();
    rundr_feature_automations_ui::open_autos(s, Some(key.clone()));
    rundr_feature_automations_ui::autos_customise(s, &idle, &key, &mut tx);
    if let Some(d) = s.autos.draft.as_deref_mut() {
        d.instruction = TextEdit::new("The agent here has been idle: check the list in TODO.md and take the first open item.");
    }
    rundr_feature_automations_ui::autos_save(s, &mut tx);
    s.autos.tab = Tab::Automations;
    s.autos.selected = Some(idle);
}

pub fn workspace_history(s: &mut Rundr) {
    workspace_view(s);
    s.autos.tab = Tab::Activity;
}

// ---- the editor -------------------------------------------------------------------------------------------------------------------------

/// The editor over a new automation, after `tweak`, scrolled to the section the scene is about.
fn editor(s: &mut Rundr, name: &str, tweak: impl FnOnce(&mut Draft)) {
    mixed(s, name);
    let mut tx = Tx::default();
    rundr_feature_automations_ui::autos_event(s, mode::Event::New, &mut tx);
    if let Some(d) = s.autos.draft.as_deref_mut() {
        tweak(d);
    }
    rundr_feature_automations_ui::autos_recheck(s);
    s.autos.scroll_to = match name {
        "ed-conditions" | "ed-script" => Some("editor-send"),
        "ed-enter" => Some("editor-deliver"),
        "ed-test" | "ed-test-script" => Some("editor-test"),
        n if n.starts_with("ed-") => Some("editor-when"),
        _ => None,
    }
    .map(str::to_owned);
}

fn text(t: &str) -> TextEdit {
    TextEdit::new(t)
}

pub fn editor_event(s: &mut Rundr) {
    editor(s, "ed-event", |d| {
        d.name = text("Pipeline failed on a request of mine");
        d.instruction = text("Request {request}: a pipeline job failed: {job} in stage {stage}. Find the cause and fix it on this branch.");
        d.kinds = vec!["forge.checks.failed".to_owned(), "forge.conflicts".to_owned()];
    });
}

pub fn editor_idle(s: &mut Rundr) {
    editor(s, "ed-idle", |d| {
        d.name = text("Nudge an idle agent");
        d.instruction = text("{name} has been idle for a while: pick up the next item on the list.");
        d.kinds = vec!["agent.idle".to_owned()];
        d.idle_minutes = text("20");
    });
}

pub fn editor_behind(s: &mut Rundr) {
    editor(s, "ed-behind", |d| {
        d.name = text("Rebase when behind");
        d.instruction = text("The branch is behind {target}: rebase it and run the tests.");
        d.kinds = vec!["git.behind".to_owned()];
        d.behind_by = text("5");
    });
}

pub fn editor_at(s: &mut Rundr) {
    editor(s, "ed-at", |d| {
        d.name = text("Remind me about the release");
        d.instruction = text("It is time to cut the release: check the changelog and tag it.");
        d.family = Family::At;
        d.at = text("2026-09-15T09:00");
        d.tz = text("Europe/Berlin");
    });
}

pub fn editor_every(s: &mut Rundr) {
    editor(s, "ed-every", |d| {
        d.name = text("Check on the build");
        d.instruction = text("Look at the pipeline and say whether it is green.");
        d.family = Family::Every;
        d.every = text("2 hours");
    });
}

pub fn editor_cron(s: &mut Rundr) {
    editor(s, "ed-cron", |d| {
        d.name = text("Weekday standup");
        d.instruction = text("Summarise yesterday's changes in three lines.");
        d.family = Family::Cron;
        d.cron = text("0 9 * * 1-5");
        d.tz = text("Europe/Berlin");
        d.to = Where::Notify;
    });
}

/// The simple builder: ticked conditions that write the script.
pub fn editor_conditions(s: &mut Rundr) {
    editor(s, "ed-conditions", |d| {
        d.name = text("Fix lint failures from teammates");
        d.instruction = text("A lint job failed: fix it on this branch.");
        d.conds.job = (true, text("lint"));
        d.conds.author_not_in = (true, text("dependabot, renovate"));
        d.conds.per_hour = (true, text("2"));
    });
}

/// The script, with a mistake on line 3.
pub fn editor_script_error(s: &mut Rundr) {
    editor(s, "ed-script", |d| {
        d.name = text("Wake on failure only");
        d.kind = Kind::Script;
        d.script = text("const failing = (input.event.data.jobs || []).filter((j) => j.name.includes(\"test\"));\nif (failing.length === 0) return;\nreturn { send: { prompt: \"Failing: \" + failing.map((j) => j.name).join(\", \") } ;\n");
    });
}

pub fn editor_enter(s: &mut Rundr) {
    editor(s, "ed-enter", |d| {
        d.name = text("Rebase and go");
        d.instruction = text("The branch is behind {target}: rebase it and run the tests.");
        d.kinds = vec!["git.behind".to_owned()];
        d.mode = Mode::Send;
        d.enter_chosen = false;
    });
}

pub fn editor_test(s: &mut Rundr) {
    editor(s, "ed-test", |d| {
        d.name = text("Pipeline failed \u{2192} fix it");
        d.instruction = text("Request {request}: a pipeline job failed: {job} in stage {stage}. Its log tail is {log_tail}. Find the cause and fix it on this branch.");
    });
    let mut tx = Tx::default();
    rundr_feature_automations_ui::autos_test(s, &mut tx);
}

pub fn editor_test_script(s: &mut Rundr) {
    editor(s, "ed-test-script", |d| {
        d.name = text("Wake on failure only");
        d.kind = Kind::Script;
        d.script = text("const failing = (input.event.data.jobs || []).filter((j) => j.name.includes(\"test\"));\nif (failing.length === 0) return;\nreturn { state: { seen: failing.length }, send: { prompt: \"Failing: \" + failing.map((j) => j.name).join(\", \") } };\n");
    });
    let mut tx = Tx::default();
    rundr_feature_automations_ui::autos_test(s, &mut tx);
}

// ---- the questions ----------------------------------------------------------------------------------------------------------------------

fn ask(s: &mut Rundr, name: &str, event: impl FnOnce(&Rundr) -> mode::Event) {
    mixed(s, name);
    let event = event(s);
    rundr_feature_automations_ui::autos_event(s, event, &mut Tx::default());
}

pub fn delete(s: &mut Rundr) {
    ask(s, "delete", |s| mode::Event::AskDelete { id: s.autos.selected.clone().expect("a selection") });
}

pub fn run_now(s: &mut Rundr) {
    mixed(s, "run");
    let id = s.autos.selected.clone().expect("a selection");
    rundr_feature_automations_ui::autos_ask_run(s, &id, &mut Tx::default());
}

pub fn resume_enter(s: &mut Rundr) {
    mixed(s, "resume-enter");
    select(s, "Rebase when behind");
    let id = s.autos.selected.clone().expect("a selection");
    pause(s, &id);
    rundr_feature_automations_ui::autos_resume_ask(s, &id, &mut Tx::default());
}

pub fn forget(s: &mut Rundr) {
    mixed(s, "forget");
    let (key, ..) = workspace(s, 0);
    rundr_feature_automations_ui::open_autos(s, Some(key.clone()));
    rundr_feature_automations_ui::autos_event(s, mode::Event::AskForget { workspace: key }, &mut Tx::default());
}

pub fn discard(s: &mut Rundr) {
    editor(s, "discard", |d| d.name = text("Something half written"));
    rundr_feature_automations_ui::autos_event(s, mode::Event::Close { dirty: true }, &mut Tx::default());
}

// ---- what an automation does -------------------------------------------------------------------------------------------------------------

/// An automation typed a message into the agent of the workspace in front: the pane's header says so, and so does the sidebar.
pub fn mark(s: &mut Rundr) {
    mixed(s, "mark");
    // The agent has finished the message it was sent and waits at its input line: the clock shows beside it (and its space) in the sidebar, which it does not while the agent works or asks.
    report_as(s, "t2", "idle", None);
    super::agent::install(s, "t2", SceneAgent::idle());
    let id = rundr_feature_automations_ui::autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.name.starts_with("Reviewer")).map(|r| r.id.clone()).expect("an automation");
    fire(s, &id, 0, Some(sample("forge", "comment.created")), now() - 3 * MIN);
    settle(s);
    pin(s, now());
    s.poll_automations();
    rundr_feature_automations_ui::close_autos(s);
}

/// The same in a workspace that is not in front: a toast whose press shows the terminal.
pub fn toast(s: &mut Rundr) {
    mixed(s, "toast");
    let id = rundr_feature_automations_ui::autos_groups(s).iter().flat_map(|g| g.rows.iter()).find(|r| r.name.starts_with("Reviewer")).map(|r| r.id.clone()).expect("an automation");
    fire(s, &id, 1, Some(sample("forge", "comment.created")), now());
    settle(s);
    rundr_feature_automations_ui::close_autos(s);
}

// ---- when it does not type -----------------------------------------------------------------------------------------------------------------------

/// "Reviewer commented" in herdr-core (in front) with its agent as `prepare` leaves it, in `mode`; the event happens, the machine takes its turns, and the page shows the automation.
fn reviewer(s: &mut Rundr, name: &str, mode: Mode, prepare: impl FnOnce(&mut Rundr)) {
    open(s, name, false);
    prepare(s);
    let id = make(s, request("Reviewer commented \u{2192} look", event_trigger("forge", "comment.created"), prompt("{login} commented on {request}: read the thread."), Scope::All, mode), 0);
    fire(s, &id, 0, Some(sample("forge", "comment.created")), now());
    settle(s);
    let _ = s.toasts.take_queue();
    page(s);
    s.autos.selected = Some(id);
}

/// The agent is asking for permission (its report says `blocked`, its screen shows the dialog): the row says so, and nothing was sent.
pub fn blocked_row(s: &mut Rundr) {
    reviewer(s, "blocked", Mode::Send, |s| {
        report_as(s, "t2", "blocked", Some("permission"));
        super::agent::install(s, "t2", SceneAgent::asking());
    });
}

/// An agent CLI that does not report a status at all (Claude Code without the status integration): rundr cannot tell where it is, so nothing is sent.
pub fn unknown_row(s: &mut Rundr) {
    reviewer(s, "unknown", Mode::Send, |s| {
        if let Some(record) = s.live.get_mut("t2") {
            record["status"] = serde_json::Value::Null;
            record["status_ms"] = serde_json::Value::Null;
            record["report"] = serde_json::Value::Null;
            record["program"] = serde_json::json!({ "key": "claude", "name": "Claude Code", "icon": "claude", "tint": true, "shell": false, "agent": false });
        }
    });
}

/// Hold for me: "Reviewer commented" has a message for the agent of herdr-core and **nothing was sent**: the row says it waits for the person, with Send, Edit and Discard.
pub fn held_row(s: &mut Rundr) {
    reviewer(s, "held", Mode::Hold, |_| {});
}

/// The same with its "Edit" dialog open: the message in a small field first; Cancel keeps it held, Send sends what it says.
pub fn held_edit(s: &mut Rundr) {
    held_row(s);
    let (key, ..) = workspace(s, 0);
    s.held_edit_open(&key, "t2", None, &mut rune::Tx::default());
}

/// A held message the person sent and the core refused (the agent asks a permission question): it stays held, with the reason, and Send tries again.
pub fn held_failed(s: &mut Rundr) {
    held_row(s);
    report_as(s, "t2", "blocked", Some("permission"));
    let (key, ..) = workspace(s, 0);
    rundr_feature_automations_ui::autos_held_send(s, &key, "t2", None);
    s.poll_automations();
}

/// The agent is working on something (its report says `working`, its screen shows it): the message waits for it to finish, and "Deliver now" is a way to ask again at once, as it may have finished.
pub fn busy_row(s: &mut Rundr) {
    reviewer(s, "busy", Mode::Send, |s| {
        report_as(s, "t2", "working", None);
        super::agent::install(s, "t2", SceneAgent { working: Some("Remove the old toast code".to_owned()), ..SceneAgent::idle() });
    });
}

/// "Why isn't it sending?" pressed on the row of an agent that asks for permission: the panel of what rundr sees in its terminal, the core's facts first, the screen guard second.
pub fn why_panel(s: &mut Rundr) {
    blocked_row(s);
    let (key, ..) = workspace(s, 0);
    rundr_feature_automations_ui::autos_why(s, &key, &mut rune::Tx::default());
}

/// "Press Enter": the message was sent when the agent was idle (`terminal.send`, `if: idle`), and the history keeps what the core said: the status it went in on, whether the agent started, the turn.
pub fn sent_row(s: &mut Rundr) {
    reviewer(s, "sent", Mode::Send, |_| {});
}

// ---- reaching a workspace, a fresh agent, replay -------------------------------------------------------------------------------------------

/// "Reviewer commented" cannot be sent to the agent of herdr-core yet: it is working (the core says so). The row says what it waits for, with "Deliver now" and "Skip this event".
pub fn waiting_row(s: &mut Rundr) {
    busy_row(s);
}

/// A third workspace on another machine (`vps`), the machine's connection dropped: what rundr reads on this computer only is not available there, and a message for its agent waits with the
/// connection's own words.
pub fn unavailable_row(s: &mut Rundr) {
    mixed(s, "unavailable");
    s.model.add_space("sp3", "box", "/srv/box", rundr_core::model::Tab::new("tab9", "main", "p9", "vps/t7"));
    if let Some(sp) = s.model.space_mut("sp3") {
        sp.machine = Some("vps".to_owned());
    }
    s.model.active = Some("sp2".to_owned());
    s.machines = vec![serde_json::json!({ "name": "vps", "state": "unreachable" })];
    s.live.insert("vps/t7".to_owned(), serde_json::json!({ "address": "vps/t7", "state": "live", "status": "idle", "title": "box", "cols": 120, "rows": 40, "program": { "agent": true, "name": "Claude Code", "key": "claude" } }));
    let slot = s.documents.entry("vps".to_owned()).or_default();
    slot.available = false;
    slot.error = Some("ssh: connection reset by peer".to_owned());
    s.poll_automations();
    let sources = make(s, request("Pipeline failed \u{2192} fix it", event_trigger("forge", "checks.failed"), prompt("Fix the failing job."), Scope::Workspace, Mode::Hold), 2);
    let stopped = make(s, request("Agent stopped \u{2192} tell it", event_trigger("agent", "stopped"), prompt("You stopped: say what is left."), Scope::Workspace, Mode::Send), 2);
    fire(s, &stopped, 2, Some(sample("agent", "stopped")), now());
    s.poll_automations();
    let _ = s.toasts.take_queue();
    page(s);
    s.autos.selected = Some(sources);
}

/// A fresh agent in a new tab of the workspace in front (named after the automation, not selected) and another in the workspace behind (a toast whose press shows its terminal).
pub fn fresh_tab(s: &mut Rundr) {
    open(s, "fresh-tab", false);
    let id = make(s, request("Pipeline failed \u{2192} fix it", event_trigger("forge", "checks.failed"), Action::Prompt { prompt: "Fix {job}.".to_owned(), to: Some(Target::Subagent { subagent: "claude".to_owned() }) }, Scope::All, Mode::Send), 0);
    fire(s, &id, 0, Some(sample("forge", "checks.failed")), now());
    fire(s, &id, 1, Some(sample("forge", "checks.failed")), now());
    rundr_feature_automations_ui::close_autos(s);
}

/// A request as one read of it shows it: the jobs that fail now.
fn read_of(head: &str, failing: &[&str]) -> rundr_explain::forge::watch::Watched {
    use rundr_explain::forge::{Check, CheckStatus, RequestDetails, RequestState, Review};
    use rundr_explain::model::Forge;
    rundr_explain::forge::watch::Watched {
        details: RequestDetails {
            number: 12,
            forge: Forge::Gitlab,
            host: "gitlab.example".into(),
            url: "https://gitlab.example/acme/app/-/merge_requests/12".into(),
            state: RequestState::Open,
            title: "Add retries to the uploader".into(),
            description: String::new(),
            description_cut: false,
            author: "me".into(),
            draft: false,
            source_branch: "feature/retries".into(),
            target_branch: "origin/main".into(),
            head_sha: Some(head.into()),
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            conflicts: false,
            mergeable: Some(true),
            checks: failing.iter().map(|n| Check { name: (*n).into(), status: CheckStatus::Failing, url: Some(format!("https://gitlab.example/acme/app/-/jobs/{n}")), external_url: None, duration: None, group: Some("test".into()) }).collect(),
            checks_more: false,
        },
        review: Review::Pending,
        remarks: Vec::new(),
        unresolved: None,
        reads: None,
    }
}

/// History with replayed lines: an automation was paused while jobs failed, and delivered what was still true when it was resumed, twice; a live one is among them.
pub fn replayed(s: &mut Rundr) {
    open(s, "replayed", false);
    let id = make(s, request("Pipeline failed \u{2192} fix it", event_trigger("forge", "checks.failed"), prompt("Fix {job} in stage {stage}."), Scope::All, Mode::Hold), 0);
    let (key, ..) = workspace(s, 0);
    let read = |s: &mut Rundr, at: Ms, head: &str, failing: &[&str]| {
        pin(s, at);
        s.local_feed(vec![Input::Read { workspace: key.clone(), now: at, read: Box::new(read_of(head, failing)), viewer: Some("me".to_owned()) }]);
    };
    read(s, now() - 4 * HOUR, "a1b2c3d4e5f6", &[]);
    let (pause_at, resume_at) = (now() - 3 * HOUR, now() - 2 * HOUR);
    pin(s, pause_at);
    pause(s, &id);
    read(s, now() - 150 * MIN, "a1b2c3d4e5f6", &["lint"]);
    pin(s, resume_at);
    engine(s).resume(&id, None, resume_at).expect("a resume");
    s.poll_automations();
    settle(s);
    super::agent::install(s, "t2", SceneAgent::idle());
    // A live one: the watcher's own event, a push later.
    fire(s, &id, 0, Some(sample("forge", "checks.failed")), now() - 90 * MIN);
    settle(s);
    super::agent::install(s, "t2", SceneAgent::idle());
    pin(s, now() - 80 * MIN);
    pause(s, &id);
    read(s, now() - 70 * MIN, "a1b2c3d4e5f6", &["lint", "e2e"]);
    let again = now() - 30 * MIN;
    pin(s, again);
    engine(s).resume(&id, None, again).expect("a resume");
    s.poll_automations();
    settle(s);
    pin(s, now());
    s.poll_automations();
    let _ = s.toasts.take_queue();
    page(s);
    s.autos.selected = Some(id);
    s.autos.open_folds.insert(format!("auto-history/0/{}", again));
    s.autos.scroll_to = Some("auto-section-history".to_owned());
}

pub fn settings(s: &mut Rundr) {
    open(s, "settings", true);
    rundr_feature_automations_ui::autos_set_settings(s, |a| a.allowlist = vec!["alice".to_owned(), "bob".to_owned()]);
    s.page.open = true;
    s.page.section = rundr_feature_settings::Section::Automations;
}

// ---- the person's queue --------------------------------------------------------------------------------------------------------------------

/// The agent of herdr-core is `word`, and the person queued two messages for it (a note and a question): nothing is sent; the pane's header says "2 queued for Claude Code" and why they wait.
fn queued(s: &mut Rundr, name: &str, word: &str) {
    use rundr_automations::held::Origin;
    open(s, name, false);
    report_as(s, "t2", word, if word == "blocked" { Some("permission") } else { None });
    super::agent::install(s, "t2", if word == "blocked" { SceneAgent::asking() } else { SceneAgent { working: Some("Remove the old toast code".to_owned()), ..SceneAgent::idle() } });
    let (key, ..) = workspace(s, 0);
    queue_for(s, &key, "t2", &[("[rundr] 1 review note on all changes", Origin::Note { place: "src/review/parse.rs:10".into() }, None), ("[rundr] src/fold.rs:40-44 (new side, all changes): why a tilde?", Origin::Ask { place: "src/fold.rs:40-44".into() }, None)]);
    let _ = s.toasts.take_queue();
    rundr_feature_automations_ui::close_autos(s);
}

/// The agent is working: the pane's header says "2 queued for Claude Code \u{b7} waiting for it to finish", with Show.
pub fn queue_strip(s: &mut Rundr) {
    queued(s, "queue-strip", "working");
}

/// The agent asks for permission: the queue waits, and says so ("waiting: the agent needs you"); nothing is sent.
pub fn queue_blocked(s: &mut Rundr) {
    queued(s, "queue-blocked", "blocked");
}

/// "Show" on the strip: the messages in the order they go, each with where it came from and when it expires, Edit, Send now and Remove.
pub fn queue_dialog(s: &mut Rundr) {
    queued(s, "queue-dialog", "working");
    let (key, ..) = workspace(s, 0);
    s.queue_open(&key, "t2", &mut Tx::default());
}

/// "Edit" on the second message: the small dialog on that one message, Save keeps it queued in its place.
pub fn queue_edit(s: &mut Rundr) {
    queue_dialog(s);
    s.queue_edit(1, &mut Tx::default());
}

#[cfg(feature = "dev")]
const STRESS_AUTOMATIONS: usize = 300;
#[cfg(feature = "dev")]
const STRESS_RUNS: usize = 2_000;

#[cfg(feature = "dev")]
/// A page of 300 automations (four kinds of trigger, a third paused) and 2,000 runs of history, for `perf-automations` (`scenes::perf`): written once, in one file, as an engine that had run for months would leave it.
pub fn stress(s: &mut Rundr) {
    use rundr_automations::store::write_atomic;
    open(s, "automations-stress", false);
    let mut ids = Vec::with_capacity(STRESS_AUTOMATIONS);
    for i in 0..STRESS_AUTOMATIONS {
        let tz = Some("UTC".to_owned());
        let trigger = match i % 4 {
            0 => Trigger::Every { every: format!("{} minutes", 5 + i % 55), tz },
            1 => Trigger::Cron { cron: format!("{} {} * * 1-5", i % 60, 6 + i % 12), tz },
            2 => Trigger::At { at: format!("2030-01-{:02}T09:00", 1 + i % 28), tz },
            _ => Trigger::Event { server: "forge".to_owned(), event: "checks.failed".to_owned(), args: None },
        };
        let r = request(&format!("Auto {i:03}"), trigger, prompt(&format!("Stress prompt {i:03}")), Scope::Workspace, Mode::Hold);
        let id = make(s, r, i % 2);
        if i % 3 == 0 {
            pause(s, &id);
        }
        ids.push(id);
    }
    let key = workspace(s, 0).0;
    // The runs of workspace 0's automations (the even ones).
    let mine: Vec<usize> = (0..STRESS_AUTOMATIONS).step_by(2).collect();
    let history = rundr_automations::scene_agent::stress_history(&key, &mine.iter().map(|i| ids[*i].clone()).collect::<Vec<_>>(), &mine.iter().map(|i| format!("Auto {i:03}")).collect::<Vec<_>>(), STRESS_RUNS, now());
    let path = rundr_feature_automations_ui::autos_engine(s).expect("the scene's engine").store().history_path(&key);
    write_atomic(&path, &(serde_json::to_string_pretty(&history).expect("history json") + "\n")).expect("the stress history is written");
    s.poll_automations();
    s.toasts.take_queue();
    page(s);
    // Something changes at every frame (an agent's word, a toast, a poll's answer): the page is built again each time, as it is while a person works beside it.
    super::perf::set_drive(|_, _, _| true);
}

#[cfg(feature = "dev")]
/// The History tab of the first workspace of [`stress`]: 1,000 runs of its own automations.
pub fn stress_history(s: &mut Rundr) {
    stress(s);
    let (key, ..) = workspace(s, 0);
    rundr_feature_automations_ui::open_autos(s, Some(key));
    s.autos.tab = Tab::Activity;
}

// ---- a command the engine has not answered, and one it would not take --------------------------------------------------------------------------------------------------

/// The scenes of what a command to the engine looks like while it waits and after it failed (`rundr_feature_automations_ui::calls`): no engine answers, the machine is told what a worker would say.
pub const SCENES: &[super::Scene] = &[("automations-call-pending", call_pending), ("automations-call-failed", call_failed), ("automations-held-strip-pending", held_strip_pending), ("automations-held-strip-failed", held_strip_failed)];

/// Sends `command` as `key` and answers it with `result` (none: it waits).
fn call(s: &mut Rundr, key: String, command: rundr_automations::engine::Command, result: Option<&str>) {
    let now = rundr_feature_automations_ui::autos_now(s) as f64 / 1000.0;
    let (ticket, _) = s.autos.calls.send(&key, now, command).expect("the first press sends");
    if let Some(why) = result {
        s.autos.calls.answered(&key, ticket, Err(why.to_owned()));
    }
}

fn pause_of(s: &mut Rundr, result: Option<&str>) {
    use rundr_feature_automations_ui::calls::keys;
    busy_row(s);
    let id = s.autos.selected.clone().expect("a row is selected");
    call(s, keys::pause(&id, None), rundr_automations::engine::Command::Pause { id, workspace: None }, result);
}

/// Pause was pressed and the engine has not answered: the button says "Pausing…" and is disabled, the busy glyph beside it.
pub fn call_pending(s: &mut Rundr) {
    pause_of(s, None);
}

/// Pause was pressed and the engine did not answer in two seconds: the row's inline error, with "Try again" and "Dismiss"; the automation is as it was.
pub fn call_failed(s: &mut Rundr) {
    pause_of(s, Some(rundr_feature_automations_ui::calls::TIMED_OUT));
}

fn strip_of(s: &mut Rundr, result: Option<&str>) {
    held_row(s);
    let (key, ..) = workspace(s, 0);
    let action = rundr_automations::engine::HeldAction::Send;
    call(s, rundr_feature_automations_ui::calls::keys::held("t2"), rundr_automations::engine::Command::Held { workspace: key, terminal: "t2".to_owned(), action }, result);
    rundr_feature_automations_ui::close_autos(s);
}

/// "Send" on the pane's strip for a held message was pressed and the engine has not answered: no buttons, "Sending the message…".
pub fn held_strip_pending(s: &mut Rundr) {
    strip_of(s, None);
}

/// The engine would not take it: the strip says why, and Send is "Try again".
pub fn held_strip_failed(s: &mut Rundr) {
    strip_of(s, Some("The automation engine is not running: start it, then try again"));
}

// ---- run by hand, and a script that asks ---------------------------------------------------------------------------------------------------

const ASK_PICK: &str = "const range = await ui.pick({ title: 'Summarise what changed', placeholder: 'Since when?', items: [{ id: 'yesterday', title: 'Since yesterday' }, { id: 'week', title: 'In the last week', subtitle: 'seven days' }] }); if (!range) return; return { send: { prompt: 'Summarise since ' + range } };";
const ASK_INPUT: &str = "const text = await ui.input({ title: 'Send to the agent', placeholder: 'What should it do?' }); if (!text) return; return { send: { prompt: text } };";

/// An automation set to "When I run it" whose script asks `prompt`: run by a person, prepared on a worker that is blocked in the question (the scene stands in for the worker: it feeds the engine the question).
fn asking(s: &mut Rundr, name: &str, code: &str, prompt: serde_json::Value, kind: &str) {
    open(s, name, false);
    let id = make(s, request("Summarise since yesterday", Trigger::Manual, Action::Code { code: code.to_owned(), args: None, to: None }, Scope::All, Mode::Send), 0);
    let (key, ..) = workspace(s, 0);
    let at = now();
    let engine = s.automations.as_mut().and_then(|a| a.client.local_engine()).expect("a local engine");
    let outs = engine.run_now(rundr_automations::engine::By::Window, &id, &key, None, at).expect("a run by a person");
    let ticket = outs.iter().find_map(|o| if let rundr_automations::engine::Output::Prepare { ticket, .. } = o { Some(*ticket) } else { None }).expect("prepared on a worker");
    let prompt = rundr_automations::asking::Prompt::from_args(kind, &prompt).expect("a question");
    engine.handle(Input::Asked { id: "q1".to_owned(), ticket, now: at, prompt });
    s.poll_automations();
    page(s);
}

/// The palette lists "Run: <name>" for an automation that is run by hand, after the commands.
pub fn by_hand_palette(s: &mut Rundr) {
    open(s, "by-hand", false);
    make(s, request("Send to agent\u{2026}", Trigger::Manual, Action::Code { code: ASK_INPUT.to_owned(), args: None, to: None }, Scope::All, Mode::Send), 0);
    make(s, request("Summarise since yesterday", Trigger::Manual, Action::Code { code: ASK_PICK.to_owned(), args: None, to: None }, Scope::All, Mode::Send), 0);
    s.poll_automations();
    s.palette.edit = TextEdit::new("run");
    s.open_overlay(crate::state::Overlay::Palette);
}

/// `ui.pick`: the palette is the question, a list to choose from, and "Cancel run" under it (what pressing Answer on the notice shows).
pub fn ask_pick(s: &mut Rundr) {
    asking(s, "ask-pick", ASK_PICK, serde_json::json!({ "title": "Summarise what changed", "placeholder": "Since when?", "items": [{ "id": "yesterday", "title": "Since yesterday" }, { "id": "week", "title": "In the last week", "subtitle": "seven days" }, { "id": "branch", "title": "On this branch", "subtitle": "since it left its target" }] }), "pick");
    s.ask_answer();
}

/// `ui.input`: the palette is the question, a field.
pub fn ask_input(s: &mut Rundr) {
    asking(s, "ask-input", ASK_INPUT, serde_json::json!({ "title": "Send to the agent", "placeholder": "What should it do?" }), "input");
    s.ask_answer();
    s.autos.ask_edit = TextEdit::new("Add a test for the parser");
}

/// A window that did not start the run: the row of the automation whose run waits for an answer says "Waiting for your answer", and the notice (an Answer button) tells of the question; the palette is not opened.
pub fn asking_row(s: &mut Rundr) {
    asking(s, "asking-row", ASK_INPUT, serde_json::json!({ "title": "Send to the agent", "placeholder": "What should it do?" }), "input");
}
