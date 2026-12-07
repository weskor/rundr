//! Named, synthetic states for looking at the window (`rundr --scene NAME --snap out.png`, `scripts/look.sh`) and for the tests that start from one. A scene never reaches a core: the model, the core's terminal
//! records and the terminals' contents are built here from fixed values, so a render does not
//! depend on `hc`, the machine's name, the shell's prompt or what is in `$RUNDR_HOME`.

pub mod agent;
mod base;
pub(crate) use base::base;

use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use rundr_settings::Settings;
use crate::state::{Overlay, Rundr};
use crate::terms::TermSlot;
use rundr_core::layout::Axis;
use rundr_core::model::{FolderInfo, Tab};
use rundr_term::Terminal;
use serde_json::json;

pub mod activity_scenes;
pub mod areas;
pub mod boot;
#[cfg(feature = "dev")] pub mod perf;

mod term;

mod openin;

mod files;

mod since;

mod rich;

mod spaces;
use spaces::{avatars, names, rail, sidebar, sidebar_local, trees};
mod shell;
pub(crate) mod side;
use rundr_feature_side::{By, Focus, State, Tabs};
use rundr_ui::window::Panel::{Changes, Files};
mod automations;
pub(crate) mod board;
mod automations_pump;
mod send;
mod settings;
mod basics;
use basics::{AGENT_ASKS, AGENT_BUSY, TESTS, one_pane, two_panes, waiting};

pub type Scene = (&'static str, fn(&mut Rundr));

const SCENES: &[Scene] = &[
    ("empty", shell::empty),
    ("pane", shell::pane),
    ("split", shell::split),
    ("palette", palette),
    ("palette-recent", palette_recent),
    ("help", help),
    ("machines", machines),
    ("add-machine", add_machine),
    ("toast", toast),
    ("toasts", toasts),
    ("needs-you", needs_you),
    ("confirm", confirm),
    ("settings", settings::appearance),
    ("settings-appearance", settings::appearance),
    ("settings-terminal", settings::terminal),
    ("settings-agents", settings::agents),
    ("settings-changes", settings::changes),
    ("settings-requests", settings::requests),
    ("settings-walkthrough", settings::walkthrough),
    ("settings-notifications", settings::notifications),
    ("settings-shortcuts", settings::shortcuts),
    ("settings-shortcuts-reset", settings::shortcuts_reset),
    ("settings-machines", settings::machines),
    ("peek", peek),
    ("rail", rail),
    ("avatars", avatars),
    ("names", names),
    ("trees", trees),
    ("sidebar", sidebar),
    ("sidebar-local", sidebar_local),
    ("agents", activity_scenes::agents),
    ("agents-open", activity_scenes::agents_open),
    ("agents-long", activity_scenes::agents_long),
    ("agents-empty", activity_scenes::agents_empty),
    ("agents-rail", activity_scenes::agents_rail),
    ("automations-empty", automations::empty),
    ("automations-defaults", automations::defaults),
    ("automations", automations::mixed_states),
    ("automations-paused", automations::paused_reason),
    ("automations-paused-all", automations::paused_all),
    ("automations-outside", automations::edited_outside),
    ("automations-history", automations::history),
    ("automations-workspace", automations::workspace_view),
    ("automations-workspace-history", automations::workspace_history),
    ("automations-editor-event", automations::editor_event),
    ("automations-editor-idle", automations::editor_idle),
    ("automations-editor-behind", automations::editor_behind),
    ("automations-editor-at", automations::editor_at),
    ("automations-editor-every", automations::editor_every),
    ("automations-editor-cron", automations::editor_cron),
    ("automations-editor-conditions", automations::editor_conditions),
    ("automations-editor-script", automations::editor_script_error),
    ("automations-editor-enter", automations::editor_enter),
    ("automations-editor-test", automations::editor_test),
    ("automations-editor-test-script", automations::editor_test_script),
    ("automations-delete", automations::delete),
    ("automations-run", automations::run_now),
    ("automations-resume-enter", automations::resume_enter),
    ("automations-forget", automations::forget),
    ("automations-discard", automations::discard),
    ("automations-mark", automations::mark),
    ("automations-by-hand", automations::by_hand_palette),
    ("automations-ask-pick", automations::ask_pick),
    ("automations-ask-input", automations::ask_input),
    ("automations-asking", automations::asking_row),
    ("queue-strip", automations::queue_strip),
    ("queue-blocked", automations::queue_blocked),
    ("queue-dialog", automations::queue_dialog),
    ("queue-edit", automations::queue_edit),
    ("since-send-queued", since::send_queued),
    ("since-send-queued-list", since::send_queued_list),
    ("automations-toast", automations::toast),
    ("automations-waiting", automations::waiting_row),
    ("automations-unavailable", automations::unavailable_row),
    ("automations-blocked", automations::blocked_row),
    ("automations-unknown", automations::unknown_row),
    ("automations-held", automations::held_row),
    ("automations-held-edit", automations::held_edit),
    ("automations-held-failed", automations::held_failed),
    ("automations-busy", automations::busy_row),
    ("automations-why", automations::why_panel),
    ("automations-sent", automations::sent_row),
    ("automations-fresh-tab", automations::fresh_tab),
    ("automations-replayed", automations::replayed),
    ("automations-engine-off", automations::engine_off),
    ("automations-engine-old", automations::engine_old),
    ("automations-since", automations::since_last),
    ("automations-keep-notice", automations::keep_notice),
    ("settings-automations", automations::settings),
    ("side-closed", |s| side::put(s, "change-review", State::Closed)),
    ("side-changes", |s| side::put(s, "change-review", side::beside(Changes, None, Focus::Panel))),
    ("side-changes-terminal", |s| side::put(s, "change-review", side::beside(Changes, None, Focus::Terminal))),
    ("side-changes-split", side::split),
    ("side-files", |s| side::put(s, "files-tree", side::beside(Files, None, Focus::Panel))),
    ("side-overview", |s| side::put(s, "change-overview", side::beside(Changes, None, Focus::Panel))),
    ("side-walk", |s| side::put(s, "change-walk", side::beside(Changes, None, Focus::Panel))),
    ("side-read", |s| side::put(s, "change-read", side::beside(Changes, None, Focus::Panel))),
    ("side-both-changes", |s| side::put(s, "change-review", side::beside(Changes, Some(Files), Focus::Panel))),
    ("side-both-files", |s| side::put(s, "files-tree", side::beside(Files, Some(Changes), Focus::Panel))),
    ("side-maximised", |s| side::put(s, "change-review", State::Maximised { tabs: Tabs::one(Changes), by: By::Person })),
    // At 700x500 the window cannot give the terminals their columns and the panel its minimum: the region maximises itself.
    ("side-narrow", |s| side::put(s, "change-review", side::beside(Changes, None, Focus::Panel))),
    ("side-dragging", side::dragging),
    ("float-terminals", crate::float::scenes::terminals),
    ("float-over-changes", crate::float::scenes::over_changes),
    ("float-capsule", crate::float::scenes::capsule),
    ("float-dragging", crate::float::scenes::dragging),
    ("float-only-pane", crate::float::scenes::only_pane),
    ("files-remote-menu", files::remote_menu),
    ("files-help", files::help),
    ("files-link", files::link),
    ("requests-native", requests_native),
    ("requests-events", requests_events),
    ("send-refused-blocked", send::blocked),
    ("send-refused-unknown", send::unknown),
    ("send-refused-shell", send::shell),
    ("tell-notes", since::tell),
    ("tell-notes-none", since::tell_none),
    ("tell-notes-many", since::tell_many),
    ("tell-notes-busy", since::tell_busy),
    ("tell-notes-sent", since::sent),
    ("tell-notes-card", since::sent_card),
    ("since-send-working", since::send_working),
    ("since-send-answered", since::send_answered),
    ("since-send-touched", since::send_touched),
    ("since-send-list", since::send_list),
    ("since-send-needs-you", since::send_needs_you),
    ("since-send-not-started", since::send_not_started),
    ("since-send-gone", since::send_gone),
    ("since-send-unknown", since::send_unknown),
    ("since-send-ask", since::send_ask),
    ("since-send-overview", since::send_overview),
    ("since-send-source", since::send_source),
    ("since-send-menu", since::send_menu),
    ("side-sends-352", since::side_352),
    ("side-sends-480", since::side_480),
    ("openin-sidebar", openin::sidebar),
    ("openin-remote", openin::remote),
    ("openin-terminal", openin::terminal),
    ("openin-terminal-unknown", openin::terminal_unknown),
    ("openin-review", openin::review),
    ("openin-buffer", openin::buffer),
    ("openin-worktree", openin::worktree),
    ("openin-commit", openin::commit),
    ("openin-settings", openin::settings),
    ("openin-settings-bad", openin::settings_bad),
    ("openin-settings-gone", openin::settings_gone),
    ("openin-failed", openin::failed),
    ("term-paste-lines", term::paste_lines),
    ("term-paste-controls", term::paste_controls),
    ("term-paste-long", term::paste_long),
    ("term-paste-ticked", term::paste_ticked),
    ("term-link-text", term::link_text),
    ("term-link-scheme", term::link_scheme),
    ("term-link-both", term::link_both),
    ("term-link-editor", term::link_editor),
    ("term-path-hover", term::path_hover),
    ("term-path-files", term::path_files),
    ("term-path-review", term::path_review),
    ("term-find", term::find),
    ("term-find-matches", term::find_matches),
    ("term-find-none", term::find_none),
    ("term-find-case", term::find_case),
    ("term-prompt-landed", term::prompt_landed),
    ("term-prompt-none", term::prompt_none),
    // The story playground (`stories`).
    ("story", crate::stories::scene),
    ("drag", shell::drag),
    ("spaces-nested", shell::spaces_nested),
    ("spaces-menu", shell::spaces_menu),
    ("spaces-menu-live", shell::spaces_menu_live),
    ("spaces-drag-block", shell::spaces_drag_block),
    ("spaces-drag-nested", shell::spaces_drag_nested),
    ("spaces-drag-invalid", shell::spaces_drag_invalid),
    ("split-three", shell::split_three),
    ("split-nested", shell::split_nested),
    ("tabs-many", shell::tabs_many),
    ("empty-tab", shell::empty_tab),
];

/// Lists the window's own scenes (the features list theirs in their `register`).
pub fn register(r: &mut crate::hosts::Registry) {
    for (name, build) in SCENES.iter().chain(boot::SCENES).chain(term::STARTING).chain(automations::SCENES).chain(side::SCENES) {
        r.scene(name, *build);
    }
}

/// Puts the window in the state of a Walkthrough scene (`WalkScenes::scene`): the data of each (a Change view over a fixture, the plan, a run that is simulated) needs the model of spaces and the
/// request watcher, which are the window's.
pub fn walkthrough(s: &mut Rundr, scene: rundr_feature_walkthrough::scenes::Scene) {
    use rundr_feature_walkthrough::scenes::Scene;
    match scene {
        Scene::ChangeSpacesSteps => change_spaces_steps(s),
        Scene::ChangeSteps => change_steps(s),
        Scene::ChangeStepsSeen => change_steps_seen(s),
        Scene::ChangeWalk => change_walk(s),
        Scene::ChangeWalkSummary => change_walk_summary(s),
        Scene::ChangeWalkFile => change_walk_file(s),
        Scene::ChangeWalkLook => change_walk_look(s),
        Scene::ChangeWalkRich => change_walk_rich(s),
        Scene::ChangeRest => change_rest(s),
        Scene::ChangeRead => change_read(s),
        Scene::ChangeReadNarrow => change_read_narrow(s),
        Scene::ChangeReadRest => change_read_rest(s),
        Scene::ChangeReadDiagram => change_read_diagram(s),
        Scene::ChangeReadDiagramWide => change_read_diagram_wide(s),
        Scene::ChangeReadDiagramBad => change_read_diagram_bad(s),
        Scene::ChangeReadDiagramCap => change_read_diagram_cap(s),
        Scene::ChangeReadDiagramMany => change_read_diagram_many(s),
        Scene::ChangeReadAgent => change_read_agent(s),
        Scene::ChangeStaleWalk => change_stale_walk(s),
        Scene::ChangeGenerating => change_generating(s),
        Scene::ChangePlan => change_plan(s),
        Scene::ChangeAuthFailed => change_auth_failed(s),
        Scene::ChangeReplaceConfirm => change_replace_confirm(s),
        Scene::ChangeInstructions => change_instructions(s),
        Scene::ChangeReadFirst => change_read_first(s),
        Scene::ChangeReadLook => change_read_look(s),
        Scene::ChangeReadMap => change_read_map(s),
        Scene::ChangeWalkRegenerating => change_walk_regenerating(s),
        Scene::ChangeWalkInstructions => change_walk_instructions(s),
        Scene::ChangeInstructionsDialog => send::change_instructions_dialog(s),
        Scene::ReadRichCard => rich::card(s),
        Scene::ReadRichFacts => rich::facts(s),
        Scene::ReadRichBad => rich::bad(s),
        Scene::ReadRichMany => rich::many(s),
    }
}

/// Puts the window in the state of a Review scene (`ReviewScenes::scene`): the data of each (a Change view over a fixture, a request that is fixed data, the agents behind the terminals) needs the model of spaces, the
/// request watcher and the agents, which are the window's.
pub fn review(s: &mut Rundr, scene: rundr_feature_review::scenes::Scene) {
    use rundr_feature_review::scenes::Scene;
    match scene {
        Scene::ChangeReview => change_review(s),
        Scene::ChangeTree => change_tree(s),
        Scene::ChangeSpaces => change_spaces(s),
        Scene::ChangeSpacesHidden => change_spaces_hidden(s),
        Scene::ChangeWrap => change_wrap(s),
        Scene::ChangeSplit => change_split(s),
        Scene::ChangeTicks => change_ticks(s),
        Scene::ChangeEmpty => change_empty(s),
        Scene::ChangeLoading => change_loading(s),
        Scene::ChangeNotes => change_notes(s),
        Scene::ChangeCompose => change_compose(s),
        Scene::ChangeSummary => change_summary(s),
        Scene::ChangeSummaryRich => change_summary_rich(s),
        Scene::ChangeSummaryLook => change_summary_look(s),
        Scene::ChangeStale => change_stale(s),
        Scene::ChangeChips => change_chips(s),
        Scene::ChangeCommits => change_commits(s),
        Scene::ChangeUncommitted => change_uncommitted(s),
        Scene::ChangeKinds => change_kinds(s),
        Scene::ChangeTestsHidden => change_tests_hidden(s),
        Scene::ChangeCaveats => change_caveats(s),
        Scene::ChangeCaveatsReview => change_caveats_review(s),
        Scene::ChangeRequest => change_request(s),
        Scene::ChangeDiscussion => change_discussion(s),
        Scene::ChangeDiscussionSplit => change_discussion_split(s),
        Scene::ChangeGit => change_git(s),
        Scene::ChangeAsk => send::change_ask(s),
        Scene::ChangeAskAgents => send::change_ask_agents(s),
        Scene::ChangeSendReview => change_send_review(s),
        Scene::ChangeMenu => change_menu(s),
        Scene::ChangeNotesPop => change_notes_pop(s),
        Scene::ChangeFiles => change_files(s),
        Scene::ChangeFilePicker => change_file_picker(s),
        Scene::ChangeBuffer => change_buffer(s),
        Scene::ChangeGrep => change_grep(s),
        Scene::ChangeConfirm => change_confirm(s),
        Scene::ChangeAgents => send::change_agents(s),
        Scene::ChangeKindsReview => change_kinds_review(s),
        Scene::ChangeTreeMenu => change_tree_menu(s),
        Scene::ChangeFailed => change_failed(s),
        Scene::ChangeRemote => change_remote(s),
        Scene::ChangeToasts => change_toasts(s),
        Scene::SinceStopped => since::stopped(s),
        Scene::SinceLook => since::look(s),
        Scene::SinceNothing => since::nothing(s),
        Scene::SinceCapped => since::capped(s),
        Scene::SinceMenu => since::menu(s),
        Scene::SinceMenuNone => since::menu_none(s),
    }
}

/// Every scene, the window's own and the features': what `--scene NAME`, the smoke test and `look.sh` read.
pub fn table() -> &'static [Scene] {
    crate::hosts::registry().scenes()
}

/// Whether this run was asked for a scene: the window then starts from it, not from a core.
pub fn requested() -> bool {
    std::env::args().any(|a| a == "--scene" || a == "--story" || a == "--pose")
}

thread_local! {
    /// The smoke test draws every scene in process, as `look.sh` does in a process of its own: the panels of the scenes from before the side region are maximised in both.
    static MAXIMISED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// This thread draws scenes as a run of `--scene` does (the smoke test): see [`panels_maximised`].
#[cfg(test)]
pub fn draw_scenes_as_a_run() {
    MAXIMISED.set(true);
}

/// Whether a panel that a scene opens is drawn maximised, the whole main area, as the tab was: in every scene but the ones about the side region (`side-*`, and the terminal's paths, `term-path-*`), whose panel is beside the terminals
/// (`side::hosts`).
pub fn panels_maximised() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let beside = args.iter().position(|a| a == "--scene" || a == "--pose").and_then(|i| args.get(i + 1)).is_some_and(|name| name.starts_with("side-") || name.starts_with("term-path-"));
    (requested() && !beside) || MAXIMISED.get()
}

/// Whether the test seams are honoured: only for a scene (the headless run the tests and the proof scripts drive) and in this crate's own
/// tests. A normal launch ignores `RUNDR_TEST_CLAUDE_DIR` (which would put any program in place of `claude`, with the diff on its stdin) and
/// `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS` and `RUNDR_EXPLAIN_WPM` (a dwell of 0 counts every line in view as read).
pub fn seams_allowed() -> bool {
    cfg!(test) || requested()
}

/// The value of the test seam `name` from the environment, when seams are allowed (see [`seams_allowed`]).
pub fn seam(name: &str) -> Option<String> {
    seam_from(seams_allowed(), |n| std::env::var(n).ok(), name)
}

fn seam_from(allowed: bool, get: impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    if allowed { get(name) } else { None }
}

/// A scene's `--theme` value: the colour theme's id and the appearance it forces (none: the window's own, rune's `--theme dark|light`).
pub fn theme_arg(arg: Option<&str>) -> (String, Option<bool>) {
    let Some(arg) = arg else { return (opencode_ui::themes::DEFAULT.to_owned(), None) };
    if arg == "dark" || arg == "light" {
        return (opencode_ui::themes::DEFAULT.to_owned(), None);
    }
    let (id, how) = arg.split_once(':').unwrap_or((arg, ""));
    let appearance = match how {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    };
    (rundr_ui::theme::known(id).to_owned(), appearance)
}

/// What the core lists: its terminals, as `terminal.list` shapes them.
pub(crate) fn listing(s: &mut Rundr, terminals: serde_json::Value) {
    s.live = rundr_core::listing::shape_listing(&json!({ "terminals": terminals }));
    *s.live_addresses.borrow_mut() = s.live.keys().cloned().collect();
}

/// A terminal on screen for `pane`, showing `screen` (plain bytes written from the top, so it
/// reads the same at any size).
pub(crate) fn screen(s: &mut Rundr, pane: &str, address: &str, bytes: &str) {
    let term = Terminal::new(crate::look::terminal_config(&s.settings, s.dark()));
    term.write(bytes.as_bytes());
    let slot = TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() };
    s.terms.insert(pane.to_owned(), slot);
}

/// Terminal `address`, shown in `pane`, is a Claude Code between turns: it reported `idle` a minute ago and its screen is its empty input line, so a send of the person's own is typed into it (a send
/// is typed only where an automation would type).
pub(crate) fn idle_agent(s: &mut Rundr, pane: &str, address: &str) {
    if let Some(record) = s.live.get_mut(address) {
        record["status_ms"] = json!(rundr_core::model::now_ms() as i64 - 60_000);
        record["reported"] = json!(true);
    }
    screen(s, pane, address, "");
    agent::install(s, address, rundr_automations::scene_agent::SceneAgent::idle());
}

/// Gives the terminal of `pane` the keyboard.
pub(crate) fn focus(s: &mut Rundr, pane: &str) {
    s.focused_key = Some(pane.to_owned());
    if let Some(slot) = s.terms.get(pane) {
        slot.term.set_focused(true);
    }
}

/// What git said of the folder of terminal `address`: the checkout `top` of the repository whose main checkout is `main`, on `branch`.
pub(crate) fn repo(s: &mut Rundr, address: &str, top: &str, main: &str, branch: &str) {
    let name = main.rsplit('/').next().unwrap_or(main).to_owned();
    s.model.folder_info.insert(address.to_owned(), FolderInfo { top: top.to_owned(), branch: Some(branch.to_owned()),
            repo: format!("{main}/.git"),
            git_dir: if top == main { format!("{main}/.git") } else { format!("{main}/.git/worktrees/{}", top.rsplit('/').next().unwrap_or(top)) },
            name,
            linked: top != main,
            ..Default::default() });
}

fn palette(s: &mut Rundr) {
    two_panes(s);
    s.open_overlay(Overlay::Palette);
}

/// The palette after a few commands were run: they come first, under Recent.
fn palette_recent(s: &mut Rundr) {
    two_panes(s);
    s.ui.recent = vec!["tab.new".into(), "pane.split:right".into(), "app.settings".into()];
    s.open_overlay(Overlay::Palette);
}

fn help(s: &mut Rundr) {
    two_panes(s);
    s.open_overlay(Overlay::Help);
}

/// Two machines besides this computer: one connected, one not.
pub(crate) fn with_machines(s: &mut Rundr) {
    two_panes(s);
    s.machines = vec![serde_json::json!({ "name": "vps", "state": "connected" }), serde_json::json!({ "name": "mini", "state": "unreachable" })];
}

fn machines(s: &mut Rundr) {
    with_machines(s);
    s.open_overlay(Overlay::Machines);
}

/// The add-a-machine dialog with the hosts of an ssh config, one being added and one already there.
fn add_machine(s: &mut Rundr) {
    with_machines(s);
    s.machine_add.hosts = Some(crate::machine_add::parse_config("Host vps\n  HostName 203.0.113.7\n  User deploy\nHost mini\n  HostName mini.local\nHost box\n  HostName 192.168.1.20\n  User wes\n"));
    s.machine_add.targets.insert("box".into(), crate::machine_add::target::State::Adding);
    s.open_overlay(Overlay::AddMachine);
}

fn toast(s: &mut Rundr) {
    two_panes(s);
    s.toast_agent("Claude Code needs you", "Remove the old toast code \u{b7} herdr\u{2011}core", "t2".into(), rundr_ui::agent_mark::AgentState::NeedsYou);
}

fn toasts(s: &mut Rundr) {
    two_panes(s);
    s.toast("Layout changed elsewhere", "The other screen\u{2019}s layout is shown.", false, None);
    s.toast_agent("Claude Code needs you", "Remove the old toast code \u{b7} herdr\u{2011}core", "t2".into(), rundr_ui::agent_mark::AgentState::NeedsYou);
    s.toast("Couldn\u{2019}t split the pane", "No terminal could be started on this machine. Is the terminal service running?", true, None);
}

fn needs_you(s: &mut Rundr) {
    waiting(s);
}

fn confirm(s: &mut Rundr) {
    two_panes(s);
    s.open_overlay(Overlay::Confirm {
        title: "Close space?".into(),
        detail: "Ends the 3 terminals in rundr (2 tabs). You can undo for 10 s.".into(),
        action: "Close space".into(),
        command: "space.close".into(),
        args: json!({ "id": "sp1", "confirmed": true }),
    });
}

fn peek(s: &mut Rundr) {
    waiting(s);
    // The sub-agent peeked at is under its agent's row, which is unfolded. Its time is held where the scene is made, as the Agents scenes hold theirs: a window
    // draws on the virtual clock of a run, and a clock that ran on the wall's would roll a digit (a few frames of motion) at whatever frame the wall's second ended.
    s.ui.agents_open.push("t2".into());
    s.activity_clock.pin(rundr_core::model::now_ms());
    screen(s, "peek:t4", "t4", "\x1b[1m$ cargo test\x1b[0m\r\n   Compiling rundr v0.0.0\r\n    Finished `test` profile in 4.2s\r\n\r\nrunning 38 tests\r\ntest agents::arrange ... \x1b[32mok\x1b[0m\r\ntest keys::defaults ... \x1b[32mok\x1b[0m\r\n");
    s.open_overlay(Overlay::Peek { address: "t4".into() });
}

/// Seconds-resolution stamps for the agents' ages: `hours` ago, and half an hour more, so a render a few minutes later
/// still reads the same hour.
fn aged(s: &mut Rundr, address: &str, status: &str, hours: f64) {
    let at = rundr_core::model::now_ms().saturating_sub((hours * 3_600_000.0) as u64);
    s.tracker.changed.insert(address.to_owned(), crate::agents::Stamp { s: status.to_owned(), at });
}

/// A request as the native watcher found it, for a scene (which never calls a forge).
fn found(s: &mut Rundr, space: &str, request: rundr_explain::forge::RequestInfo) {
    s.requests.found.insert(space.to_owned(), request);
}

fn request(forge: rundr_explain::model::Forge, number: u64, title: &str, path: &str, checks: rundr_explain::forge::Checks, review: rundr_explain::forge::Review, target: &str) -> rundr_explain::forge::RequestInfo {
    use rundr_explain::model::Forge;
    let (host, url) = match forge {
        Forge::Gitlab => ("gitlab.com", format!("https://gitlab.com/{path}/-/merge_requests/{number}")),
        Forge::Github => ("github.com", format!("https://github.com/{path}/pull/{number}")),
    };
    rundr_explain::forge::RequestInfo {
        number,
        forge,
        host: host.into(),
        title: title.into(),
        url,
        draft: false,
        checks,
        review,
        conflicts: false,
        target_branch: target.into(),
        head_sha: None,
    }
}

/// The sidebar with requests from both sources: two found by the native watcher (`refunds-as-a-joined-table`: failing checks on GitLab;
/// `Shop App`: approved, on GitHub) and one a `herdr-mr-watch` terminal reports by its labels (`holiday-banner`, `!565 in review`).
fn requests_native(s: &mut Rundr) {
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    sidebar_local(s);
    found(s, "sp3", request(Forge::Gitlab, 561, "Make the refund tables joinable", "acme/payments-api", Checks::Failing, Review::Pending, "main"));
    found(s, "sp5", request(Forge::Github, 212, "Emit the order task events", "acme/storefront-app", Checks::Passing, Review::Approved, "main"));
}

/// `change-review` for a worktree whose merge request is aimed at `develop`, not `origin/main` (what the view compares with): the request's
/// number is a link in the header, and a notice says where the request goes.
fn change_request(s: &mut Rundr) {
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    change_review(s);
    found(s, "sp1", request(Forge::Gitlab, 565, "Carry the section git prints after the second @@", "acme/rundr", Checks::Running, Review::Pending, "develop"));
}

/// `requests-native` with the latest event's words on two lines, as the watcher leaves them for ten minutes after an event: the GitLab request's
/// checks just failed (`checks failed`, in the blocked colour), and on the GitHub one someone else approved (`review from alice`, in the done colour).
fn requests_events(s: &mut Rundr) {
    requests_native(s);
    let now = std::time::Instant::now();
    s.requests.show_event("sp3", "checks failed", true, false, now);
    s.requests.show_event("sp5", "review from alice", false, true, now);
}

/// The window in the state of an Overview scene (`rundr-feature-overview` registers their names; the state is the window's: the model of spaces and the request watcher are its).
pub fn overview(s: &mut Rundr, scene: rundr_feature_overview::scenes::Scene) {
    use rundr_feature_overview::scenes::Scene;
    match scene {
        Scene::Failing => change_overview(s),
        Scene::Passing => change_overview_passing(s),
        Scene::Tell => change_overview_tell(s),
        Scene::NoRequest => change_overview_none(s),
        Scene::Discussion => change_discussion_overview(s),
        Scene::Caveats => change_caveats_overview(s),
        Scene::Diagram => change_overview_diagram(s),
        Scene::Rich => rich::overview(s),
    }
}

/// The Change view of the three-commit change (`change-commits`) in Overview mode, for a worktree with a merge request: its number and title,
/// state, "targets develop" (the view compares with `origin/main`, so the notice shows too), who and when, labels, reviewers in each state, the
/// description (a heading, lists, a task list, a table, code, an image as text and links, one of which may not be pressed) and the checks of four
/// stages and every status, failing first, over the commits (`rundr_change::fixture_overview`). The request is fixed data: a scene calls no forge.
fn change_overview(s: &mut Rundr) {
    use rundr_change::fixture_overview;
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    change_commits(s);
    in_overview(s);
    found(s, "sp1", request(Forge::Gitlab, fixture_overview::NUMBER, fixture_overview::TITLE, "acme/rundr", Checks::Failing, Review::ChangesRequested, "develop"));
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(rundr_change::request::Fetch::Ready, Some(fixture_overview::details(rundr_core::model::now_ms()))));
}

/// `change-overview` with every check passing: the Checks section is its heading and one summary line (a press on the heading opens the list).
fn change_overview_passing(s: &mut Rundr) {
    use rundr_change::fixture_overview;
    use rundr_explain::forge::{Checks, CheckStatus, Review};
    use rundr_explain::model::Forge;
    change_overview(s);
    found(s, "sp1", request(Forge::Gitlab, fixture_overview::NUMBER, fixture_overview::TITLE, "acme/rundr", Checks::Passing, Review::ChangesRequested, "develop"));
    if let Some(details) = s.requests.details.get_mut("sp1").and_then(|d| d.details.as_mut()) {
        for check in &mut details.checks {
            check.status = CheckStatus::Passing;
        }
    }
}

/// The Overview of a request whose checks all pass (the rail is short, so its Request section is in view) after an event: its "Last event" row says `review from alice` just now.
fn change_overview_tell(s: &mut Rundr) {
    change_overview_passing(s);
    s.requests.show_event("sp1", "review from alice", false, false, std::time::Instant::now());
}

/// `change-overview` for a branch that has no open request: the change is named by its first commit (its subject, and its body as the
/// description), a quiet line says there is no request, and the commits are listed.
fn change_overview_none(s: &mut Rundr) {
    change_commits(s);
    in_overview(s);
    if let Some(first) = s.changes.get_mut("sp1").and_then(|v| v.subject.change.as_mut()).and_then(|change| change.commits.first_mut()) {
        first.body = "Reads the **section** git prints after the second `@@`.\n\n- the parser keeps it\n- the index carries it\n".to_owned();
    }
}

/// The request of `sp1` (a GitLab merge request, !565) with its seven threads (`rundr_change::fixture_discuss`) as the cache has them, for the view `v`
/// (put in the scene): the threads are placed against its diff by hand and the view takes them. A scene never calls a forge.
fn with_discussion(s: &mut Rundr, v: crate::change::ChangeView) {
    use rundr_change::fixture_discuss;
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    found(s, "sp1", request(Forge::Gitlab, 565, "Carry the section git prints after the second @@", "acme/rundr", Checks::Running, Review::ChangesRequested, "main"));
    let index = v.subject.index.clone().unwrap_or_else(|| unreachable!("the scene's view has loaded"));
    let range = (index.base.clone(), index.head.clone());
    let talk = rundr_change::discuss::Talk::new(fixture_discuss::discussions(rundr_core::model::now_ms()), fixture_discuss::placements(&index), Some(range));
    s.requests.talks.insert("sp1".into(), talk);
    s.changes.insert("sp1".into(), v);
    s.sync_talks();
}

/// `change-review` for a worktree whose merge request has a discussion: five of its seven threads wait for an answer. Under the lines they are on
/// are a thread with two replies ("2 replies"), one on a removed line, one with a picture that is not fetched (its address is text), and a resolved
/// one folded to a muted line; a bubble marks each line in column A; the header says "5 waiting". One thread is about a line that has since
/// changed and one is about a file this change does not touch (both only in the Overview), and one is on the request as a whole.
fn change_discussion(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    with_discussion(s, v);
}

/// `change-discussion` in the split layout (a golden at 1600x1000): a thread is a row across both halves, under the pair it is on.
fn change_discussion_split(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.change_layout = rundr_settings::ChangeLayout::Split;
    let mut v = s.change_fresh_view(1);
    v.fill(fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    with_discussion(s, v);
}

/// The Overview of `change-discussion`: the Discussion section lists the seven threads, the five that wait for an answer first, the outdated ones
/// flagged with the caveat mark and the place they were written on.
fn change_discussion_overview(s: &mut Rundr) {
    use rundr_change::{fixture, fixture_overview};
    change_space(s, 3);
    let v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    with_discussion(s, v);
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(rundr_change::request::Fetch::Ready, Some(fixture_overview::details(rundr_core::model::now_ms()))));
    in_overview(s);
}

/// The Change view of `sp1` in Overview mode: the view, and the space's saved mode.
fn in_overview(s: &mut Rundr) {
    if let Some(v) = s.changes.get_mut("sp1") {
        v.mode = rundr_change::Mode::Overview;
    }
    if let Some(ui) = s.ui.change.get_mut("sp1") {
        ui.mode = rundr_change::Mode::Overview;
    }
}

/// A worktree space of rundr on its feature branch, three commits ahead of `origin/main`, with its Change view open in
/// front of its panes (the view itself is the scene's to give). A second space is there for the sidebar to read as one.
fn change_space(s: &mut Rundr, ahead: u32) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    s.model.add_space("sp1", "", "/work/rundr-wt-signatures", Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_tab("sp1", Tab::new("tab2", "tests", "p2", "t2"));
    s.model.select_tab("tab1");
    s.model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab3", "main", "p3", "t3"));
    repo(s, "t1", "/work/rundr-wt-signatures", "/work/rundr", "feature/hunk-signatures");
    if let Some(info) = s.model.folder_info.get_mut("t1") {
        info.ahead = ahead;
    }
    repo(s, "t3", "/work/herdr-core", "/work/herdr-core", "main");
    s.model.active = Some("sp1".into());
    // The Changes view alone over the main area, as it was when it was a tab: what these scenes are about is its content (the `side-*` scenes show it beside the terminals).
    s.ui.change.insert("sp1".into(), rundr_change::ChangeUi::default());
    s.ui.side.insert("sp1".into(), rundr_feature_side::SideUi { state: rundr_feature_side::State::Maximised { tabs: rundr_feature_side::Tabs::one(rundr_ui::window::Panel::Changes), by: rundr_feature_side::By::Person }, terminal_width: None });
}

/// Where a scene's sessions live: under the scene's own `RUNDR_HOME`, as the app's do.
fn explain_root() -> std::path::PathBuf {
    rundr_settings::home_dir().join("explain")
}

/// The Change view of a change with four files: two hunks with signatures and a collapsed run between them, a second file,
/// a lock file and a deleted file (the last two start folded). Its session is read from, and written to, `$RUNDR_HOME`:
/// a second run over the same home starts with what the first left read.
fn change_review(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    put_view(s, 1, fixture::loaded(&explain_root(), fixture::Seed::default()));
}

/// The Change view of a change of three commits, read as All changes: the picker over "All changes · 3 commits" in the header, the commits'
/// own sessions loaded when they are opened (`rundr_change::fixture_commits`: the newest is a merge; the lines each commit wrote are known, so
/// reading adds up between the range and its commits). Its walkthrough has a step on each of two files. No git: a script picks commits by key
/// (`space c`, `] g`) or by pressing the picker's rows.
fn change_commits(s: &mut Rundr) {
    use rundr_change::fixture_commits;
    change_space(s, 3);
    // The load ids of the commits' views start after the range's (1).
    s.changes.loads = 1;
    let mut v = s.change_view(1, fixture_commits::loaded(&explain_root()));
    v.subject.commits = fixture_commits::commits(&explain_root());
    v.relink();
    s.changes.insert("sp1".into(), v);
}

/// The same change with the uncommitted changes of its worktree chosen as the source (`rundr_change::fixture_commits::loaded_worktree`: two tracked files changed on disk,
/// an untracked source file and its test, an image and a nested repository as rows that say they are not shown), the range parked under it as a view of one
/// commit parks it. The working tree is dirty (the picker's row has its figures, `] g` and `[ g` go round to it) and nothing is read from a disk: a scene has a
/// fixed loader. The header's coverage figure carries the caveat that what is read here does not carry into commits.
fn change_uncommitted(s: &mut Rundr) {
    use rundr_change::commits::Source;
    use rundr_change::fixture_commits;
    change_space(s, 3);
    // The load ids of the views made later start after the range's (1) and this one's (2).
    s.changes.loads = 2;
    let root = explain_root();
    let mut all = s.change_view(1, fixture_commits::loaded(&root));
    all.subject.commits = fixture_commits::commits(&root);
    all.relink();
    all.subject.worktree = fixture_commits::worktree_state(&root);
    let mut v = s.change_fresh_view(2);
    v.fill(fixture_commits::loaded_worktree(&root), None);
    v.subject.source = Source::Worktree;
    v.parked = Some(Box::new(all));
    s.changes.insert("sp1".into(), v);
}

/// A change with a file of every kind (`rundr_change::fixture_commits::loaded_kinds`), part of it read, in Overview mode: under the commit the breakdown by kind
/// (files, `+`, `−`, lines seen), with its Total row.
fn change_kinds(s: &mut Rundr) {
    kinds(s, false);
    in_overview(s);
}

/// The same in Review with "Hide test files" on: the two test files are in neither the diff nor the tree, the bar at the end of the diff says "2 test files hidden ·
/// show", the figure carries the mark that they are still counted, and the tree's Tests chip is dimmed with its count. A golden at 1280x800 (the tree needs the room).
fn change_tests_hidden(s: &mut Rundr) {
    kinds(s, true);
}

/// The kinds fixture in `sp1`'s view, with what `settings.json` would say about hiding test files, and the first hunks of three files read.
fn kinds(s: &mut Rundr, hide_tests: bool) {
    use rundr_change::fixture_commits;
    change_space(s, 1);
    s.settings.change_hide_tests = hide_tests;
    let mut v = s.change_fresh_view(1);
    v.kinds.hide_tests = hide_tests;
    v.fill(fixture_commits::loaded_kinds(&explain_root()), None);
    v.subject.commits = fixture_commits::kinds_commits();
    if let Some(index) = v.subject.index.clone() {
        for path in ["src/head.rs", "tests/head_test.rs", "dist/app.min.js"] {
            let Some(file) = index.files.iter().find(|f| f.path == path) else { continue };
            let Some(hunk) = file.hunks.first() else { continue };
            let lines: Vec<u32> = hunk.lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect();
            v.reading.cover.mark_seen(&index, file, hunk, &lines, 1.0);
        }
    }
    s.changes.insert("sp1".into(), v);
}

/// The player over the walkthrough of a run that left things out (`fixture_caveats::walkthrough`): its sub-bar carries the marks for the hunks the
/// model did not see and the hunk it saw cut short, and for the 4 lines read in the range before a refresh; the rail's last group of the rest is the
/// one the generator filled, with its mark. Part of the change is read, so the figure has lines to carry.
fn change_caveats(s: &mut Rundr) {
    use rundr_change::{fixture, fixture_caveats};
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }));
    v.install_walkthrough(Some(fixture_caveats::walkthrough()));
    v.reading.cover.set_carried(4);
    v.lesson.rail.open.insert(1);
    in_player(s, v);
}

/// Review over the whitespace fixture with the changes hidden and its files ticked (so the figure says how many lines it leaves out, with its
/// mark) after a refresh that carried 6 lines over; the repository's files hold `docs/log.txt`, which a buffer reads as the start of a longer file,
/// and a search for `needle` stops at three of its four matches.
fn change_caveats_review(s: &mut Rundr) {
    use rundr_change::{fixture_caveats, fixture_ws};
    spaces(s, fixture_ws::Reading::Ticks, true);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.reading.cover.set_carried(6);
        if let Some(blobs) = v.subject.blobs.as_mut() {
            fixture_caveats::blobs(blobs);
        }
    }
}

/// The Overview of `change-overview` over a request whose list of checks was cut at the page the forge gave (`checks_more`): the Checks heading
/// carries its mark.
fn change_caveats_overview(s: &mut Rundr) {
    use rundr_change::fixture_overview;
    change_overview(s);
    let mut details = fixture_overview::details(rundr_core::model::now_ms());
    details.checks_more = true;
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(rundr_change::request::Fetch::Ready, Some(details)));
}

/// What the repository's own instructions say in `change-instructions` (the file `$RUNDR_HOME/explain/instructions/rundr-5c1e9a3f.md` the scene writes).
pub const INSTRUCTIONS_TEXT: &str = "Start with the behaviour changes.\nPut the tests in the rest.\nKeep each narration short.";

/// The player over the fixture walkthrough written with the repository's own instructions (`meta.instructions`: scope repo, their hash): its sub-bar has the quiet
/// instructions mark. The repository has that text (written under the scene's own home), so the dialog a script opens (`space` menu's item, the palette's command, or
/// the Overview's button) says its own instructions apply and holds it. The dialog is not open.
fn change_instructions(s: &mut Rundr) {
    use rundr_change::fixture;
    use rundr_explain::instructions::{sha256_hex, write_repo};
    use rundr_explain::model::{InstructionsMeta, InstructionsScope};
    change_space(s, 3);
    let root = explain_root();
    let key = fixture::change().repo_key;
    let _ = write_repo(&root, &key, INSTRUCTIONS_TEXT);
    let mut v = s.change_view(1, fixture::loaded(&root, fixture::Seed { walkthrough: true, ..Default::default() }));
    if let Some(mut w) = v.lesson.walkthrough.clone() {
        w.meta.instructions = Some(InstructionsMeta { scope: InstructionsScope::Repo, sha256: sha256_hex(INSTRUCTIONS_TEXT) });
        v.install_walkthrough(Some(w));
    }
    s.instructions_read(&key);
    in_player(s, v);
}

/// The view of `sp1`, made by the window's own constructor (`Rundr::change_view`: the scene's settings are in it) from a change that is already read.
pub(crate) fn put_view(s: &mut Rundr, load_id: u64, loaded: rundr_change::Loaded) {
    let v = s.change_view(load_id, loaded);
    s.changes.insert("sp1".into(), v);
}

/// The second fixture (`fixture_ws`: whitespace-only changes, one 300-character line) in the view, under the options as `settings.json` would have them: hide whitespace
/// as given, every other option the default (the lines wrap), put into the scene's settings and so into its view (`Rundr::change_view`).
fn spaces(s: &mut Rundr, reading: rundr_change::fixture_ws::Reading, hide_whitespace: bool) {
    use rundr_change::fixture_ws;
    change_space(s, 2);
    s.settings.change_hide_whitespace = hide_whitespace;
    put_view(s, 1, fixture_ws::loaded(&explain_root(), reading));
}

/// The whitespace fixture with every change shown (the option is off): a script presses `space w` to hide the whitespace-only ones.
fn change_spaces(s: &mut Rundr) {
    spaces(s, rundr_change::fixture_ws::Reading::Nothing, false);
}

/// The same with "hide whitespace changes" on: pairs are single rows, the whitespace-only hunk is a bar, and the header says how many lines
/// are not counted.
fn change_spaces_hidden(s: &mut Rundr) {
    spaces(s, rundr_change::fixture_ws::Reading::Nothing, true);
}

/// The whitespace fixture with "hide whitespace changes" on and a walkthrough of four steps whose first lines are whitespace-only (`fixture_ws::walkthrough`):
/// in the rail, in the player, and for what "Open in Review" and the rail do with a line that is a bar or a pair drawn as one row.
fn change_spaces_steps(s: &mut Rundr) {
    spaces(s, rundr_change::fixture_ws::Reading::Steps, true);
}

/// The same with "wrap lines" turned off (it is on by default, as in OpenCode): the 300-character line runs off the text column and the diff scrolls sideways.
fn change_wrap(s: &mut Rundr) {
    s.settings.change_wrap_lines = false;
    spaces(s, rundr_change::fixture_ws::Reading::Nothing, false);
}

/// The split layout (`change_layout`: split): the change made for it (`fixture_split`), whose first file has a changed pair with its words
/// marked, a run of three removed lines against two added, a pure addition, a pure removal, a reindented block and two long lines; its second
/// is an added file, which is drawn unified. It needs room for two halves: a golden at 1600x1000.
fn change_split(s: &mut Rundr) {
    use rundr_change::fixture_split;
    change_space(s, 2);
    s.settings.change_layout = rundr_settings::ChangeLayout::Split;
    let mut v = s.change_fresh_view(1);
    v.fill(fixture_split::loaded(&explain_root()), None);
    s.changes.insert("sp1".into(), v);
}

/// The whitespace fixture with two files ticked (`src/render.rs` and `src/table.rs`, folded, their boxes checked) and one, `src/layout.rs`,
/// that was viewed when it had other hunks: open, with the "Changed" badge, its box empty. The file tree beside the diff shows the same.
fn change_ticks(s: &mut Rundr) {
    spaces(s, rundr_change::fixture_ws::Reading::Ticks, false);
}

/// `change-review` with part of the change read and two notes on its first file, for the file tree beside the diff (it needs room: a
/// golden at 1280x800): every kind of mark (a modified, a renamed, a deleted and a lock file), the counts, the folder's, a bar part
/// way, and a note count. The tree is on the file under the cursor.
fn change_tree(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { reading: fixture::Reading::Partial, notes: true, ..Default::default() };
    put_view(s, 1, fixture::loaded(&explain_root(), seed));
}

/// `change-review` with the session's walkthrough: three steps over the diff (two on the first hunk of `parse.rs`, and
/// one over unchanged lines in `fold.rs`), listed in the rail.
fn change_steps(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    put_view(s, 1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, ..Default::default() }));
}

/// `change-steps` part way through: 5 of 10 changed lines seen, the first hunk read (so the first two steps are checked),
/// and the figure a second space shows on its row. Coverage already in the home is left as it is.
fn change_steps_seen(s: &mut Rundr) {
    use rundr_change::{Chip, fixture};
    change_space(s, 3);
    put_view(s, 1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, reading: fixture::Reading::Partial, ..Default::default() }));
    let figure = rundr_explain::coverage::Tally { lines_seen: 12, lines_total: 40, hunks_viewed: 2, hunks_total: 7, files_viewed: 1, files_total: 3 };
    s.changes.chips.insert("sp2".into(), Chip { look: 0, session: Some(true), figure: Some(figure) });
}

/// The Change view in Walkthrough mode as the player (`walk_layout`: play: the scenes of the player ask for it, the default is Read): `v` is put in it.
fn in_player(s: &mut Rundr, v: crate::change::ChangeView) {
    s.settings.walk_layout = rundr_settings::WalkLayout::Play;
    in_walkthrough(s, v);
}

/// The Change view in Walkthrough mode over the fixture change, in whichever layout the scene's settings say: `v` is put in it, and the space remembers the mode.
fn in_walkthrough(s: &mut Rundr, mut v: crate::change::ChangeView) {
    v.mode = rundr_change::Mode::Walkthrough;
    if let Some(ui) = s.ui.change.get_mut("sp1") {
        ui.mode = rundr_change::Mode::Walkthrough;
    }
    s.changes.insert("sp1".into(), v);
}

/// The walkthrough player on the fixture change: a walkthrough of three steps with a diagram of six nodes and five edges (three
/// labelled), at its first step, paused. A script plays it (`space`), and `--at` stops inside a step. `RUNDR_EXPLAIN_WPM` sets how
/// fast the narration is read.
fn change_walk(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, ..Default::default() }));
    in_player(s, v);
}

/// The player over a walkthrough the generator could only summarise: the summary and the reasons.
fn change_walk_summary(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { summary: true, ..Default::default() }));
    in_player(s, v);
}

/// The player over the walkthrough with steps that ask for a close look and a rest of two groups (`fixture::walkthrough_look`), on its second step, which does: its
/// strip says "Look closely" and why, the rail marks it and the third, and the scrubber has a dot over each of them. "Next" twice lands on the closing card.
fn change_walk_look(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { look: true, ..Default::default() }));
    v.lesson.walk.step = 1;
    in_player(s, v);
}

/// The player over `fixture::walkthrough_rich` on its fourth step: two excerpts from two files, each under its own header with a caption, the lines
/// that carry a note lettered A, B and C in column A and the notes listed under their excerpt, and a look of kind "A contract to check" in the strip.
/// The rail says "parse.rs +1" for the step. (Its `also` file and questions are in the data, and not drawn by this player.)
fn change_walk_rich(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }));
    v.lesson.walk.step = 3;
    in_player(s, v);
}

/// The Read layout (`walk_layout`: read, the default) on `fixture::walkthrough_rich`'s fourth step, for a window 1600 points wide: the title and the prose at
/// their measure, the look-closely callout (a contract), two excerpts from two files each under its header and caption with their notes in a column to the
/// right, "Also in this step" (one file), "Questions to consider" and the footer's "Next" button (the last step: "Next: the rest").
fn change_read(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }));
    v.lesson.walk.step = 3;
    in_walkthrough(s, v);
}

/// [`change_read`] for a narrow window (1000 by 700): the notes are listed under their excerpt and the steps' rail is the dropdown of the strip's "Step n of
/// m", shown open.
fn change_read_narrow(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }));
    v.lesson.walk.step = 3;
    v.lesson.rail.focus = true;
    v.lesson.rail.cursor = 3;
    in_walkthrough(s, v);
}

/// The page of the rest in the Read layout: the groups of files that need no close reading, with their notes and files, and "Finish review".
fn change_read_rest(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }));
    v.lesson.walk.step = 3;
    v.lesson.walk.closing = true;
    in_walkthrough(s, v);
}

/// The Read layout on `fixture_mermaid::walkthrough` at its step `n` (0 to 4): the narrations hold fenced mermaid blocks.
fn read_diagram(s: &mut Rundr, n: usize) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { mermaid: Some(rundr_change::fixture_mermaid::Caps { source: rundr_ui::mermaid::MAX_SOURCE, diagrams: rundr_ui::mermaid::MAX_DIAGRAMS }), ..Default::default() }));
    v.lesson.walk.step = n;
    in_walkthrough(s, v);
}

/// Read on the first step of `fixture_mermaid::walkthrough`: a flowchart and a sequence diagram between the paragraphs of the narration, drawn in the prose column
/// with their zoom buttons and "Copy source".
fn change_read_diagram(s: &mut Rundr) {
    read_diagram(s, 0);
}

/// Read on the second step: a flowchart wider than the column, which pans (the wheel, a drag of the background) and zooms (the buttons, Ctrl and the wheel).
fn change_read_diagram_wide(s: &mut Rundr) {
    read_diagram(s, 1);
}

/// Read on the third step: a block no diagram type reads and one that names a type with nothing under it are the code block with "Could not draw this diagram",
/// and the one after them is drawn.
fn change_read_diagram_bad(s: &mut Rundr) {
    read_diagram(s, 2);
}

/// Read on the fourth step: a source over the size cap is the code block with the line over it.
fn change_read_diagram_cap(s: &mut Rundr) {
    read_diagram(s, 3);
}

/// Read on the fifth step: seven diagrams in a row, the seventh over the count cap.
fn change_read_diagram_many(s: &mut Rundr) {
    read_diagram(s, 4);
}

/// `change-overview` with a description that holds diagrams (`fixture_mermaid::DESCRIPTION`): a flowchart, a sequence diagram and a block that is not a diagram.
fn change_overview_diagram(s: &mut Rundr) {
    change_overview(s);
    if let Some(details) = s.requests.details.get_mut("sp1").and_then(|d| d.details.as_mut()) {
        details.description = rundr_change::fixture_mermaid::DESCRIPTION.to_owned();
    }
}

/// [`change_read`] in a space whose agent terminal is there (`p1`, on `t1`, running Claude Code): a question pressed on the page is typed into that
/// terminal, not copied. A question is the person's own press and needs no automation.
fn change_read_agent(s: &mut Rundr) {
    change_read(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["claude"], "title": "rundr", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    idle_agent(s, "p1", "t1");
}

/// The Read layout on a walkthrough that was carried into this range from an earlier head (`fixture::walkthrough_stale`), at its fourth step, for a window 1600
/// points wide: the quiet banner under the header ("Written for 5a9c1e0 · 3 of 5 excerpts still match · 1 new file" and "Rewrite walkthrough"), the steps' rail
/// with the second step struck through and marked outdated, the first excerpt of the page live and the second folded under "This excerpt no longer matches the
/// change" with its disclosure.
fn change_stale_walk(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { stale: true, ..Default::default() }));
    v.lesson.walk.step = 3;
    in_walkthrough(s, v);
}

/// Review with the same walkthrough, part read: the rail has "The rest" under the steps, its first group open on the files it lists (a lockfile and a deleted file,
/// with the marks the file tree gives them).
fn change_rest(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { look: true, reading: fixture::Reading::Partial, ..Default::default() };
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), seed));
    v.lesson.rail.open.insert(0);
    s.changes.insert("sp1".into(), v);
}

/// The player over a walkthrough file named by `RUNDR_WALK_FILE` (a `walkthrough.json`, as the generator wrote it), on the fixture
/// change: only to look at how the layout holds for what a model really wrote. The steps' hunks are not in the fixture's diff, so the
/// code panel shows each excerpt's own text; with no variable, or a file that cannot be read, it is the fixture's own walkthrough.
fn change_walk_file(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    let path = std::env::var_os("RUNDR_WALK_FILE");
    let read = path.as_ref().map(|p| std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<rundr_explain::model::Walkthrough>(&t).map_err(|e| e.to_string())));
    match read {
        Some(Ok(w)) => v.install_walkthrough(Some(w)),
        Some(Err(e)) => {
            eprintln!("change-walk-file: {e}");
            v.install_walkthrough(Some(fixture::walkthrough()));
        }
        None => v.install_walkthrough(Some(fixture::walkthrough())),
    }
    in_player(s, v);
}

/// A walkthrough being generated, over a change that has none: the card shows the phases the run has been through (it has read the diff
/// and is asking claude) and "Cancel". No worker is behind it, so a script can look at it and press Cancel without a model.
fn change_generating(s: &mut Rundr) {
    use rundr_change::generate::Gen;
    use rundr_change::fixture;
    use rundr_explain::generator::{Phase, Progress};
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    v.lesson.generation = Gen::simulated(vec![Progress::phase(Phase::Resolve), Progress::phase(Phase::Diff), Progress { phase: Phase::Call, detail: Some("claude".into()), attempt: Some(1) }]);
    in_player(s, v);
}

/// The card of a change that has no walkthrough, saying before a run what will be used: Auto, which chose omp and the model the user's omp default is.
fn change_plan(s: &mut Rundr) {
    use rundr_change::plan::WalkPlan;
    use rundr_change::plan::machine::Shown;
    use rundr_change::fixture;
    use rundr_explain::generator::Plan;
    use rundr_explain::model::Cli;
    change_space(s, 3);
    let v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    in_player(s, v);
    let plan = Plan { cli: Cli::Omp, model: Some("anthropic/claude-sonnet-5-5".into()), thinking: None, auto: true, notes: Vec::new() };
    s.changes.walk.plan = WalkPlan::fixed(s.settings.explain_cli, &s.settings.explain_model, Shown::Ready(plan));
}

/// What a run that could not use its model CLI leaves on the card of a change with no walkthrough: Auto tried omp, whose default model is on a provider with
/// no OAuth login, then claude, which is signed in with an API key. The text is the library's wording for that case (the tests that run the real
/// preflight against fakes hold it), written out here because a scene calls no CLI; the path is made up.
fn change_auth_failed(s: &mut Rundr) {
    use rundr_change::generate::Gen;
    use rundr_change::generate::machine::State;
    use rundr_change::fixture;
    use rundr_explain::generator::llm::{ModelCliError, Reason};
    use rundr_explain::model::Cli;
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed::default()));
    let error = ModelCliError::of(
        Cli::None,
        Reason::NotSubscription,
        "Neither omp nor claude can be used.\nomp \u{b7} anthropic/claude-opus-5-5: omp has no OAuth login for provider anthropic in the agent directory /Users/example/.omp/agent (the default profile) (`omp token anthropic --list` lists no account).\nclaude \u{b7} Anthropic \u{b7} its default model: claude is logged in through \"api_key\", not with a Claude subscription, and the generator never uses an API key.",
    )
    .with_fix("run `omp login anthropic` and sign in with a subscription, not an API key; or run `claude login` and sign in with your Claude subscription, not an API key");
    v.lesson.generation = Gen { state: State::Failed(error) };
    in_player(s, v);
}

/// The player over a walkthrough, with the "Regenerate walkthrough?" dialog the Generate button opens when one exists.
fn change_replace_confirm(s: &mut Rundr) {
    change_walk(s);
    let _ = s.change_generate(false);
}

/// The player with the notice that the worktree has newer commits than the range the view pinned.
fn change_stale(s: &mut Rundr) {
    use rundr_change::refresh::Newer;
    change_walk(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.subject.range = rundr_change::refresh::drift::State::behind(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 4 });
    }
}

/// The sidebar's two chip states: `sp1`, a linked worktree with commits its target lacks and no session yet, has the quiet "Review"; `sp2` has
/// the figure of a session part read. Its Change view is closed, so the panes are in front.
fn change_chips(s: &mut Rundr) {
    use rundr_change::Chip;
    change_steps_seen(s);
    s.ui.change.clear();
    s.changes.clear();
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
    s.changes.chips.insert("sp1".into(), Chip { look: 0, session: Some(false), figure: None });
}

/// The Change view of a real worktree, named by `RUNDR_CHANGE_REPO`, read by the real loader (git, and a session under `$RUNDR_HOME`): the
/// one scene that needs git, because generating reads the repository. Generating takes its `claude` from `RUNDR_TEST_CLAUDE_DIR`
/// (see `change::generate`). The view opens in Walkthrough mode.
fn change_git(s: &mut Rundr) {
    change_space(s, 3);
    let Some(repo) = std::env::var_os("RUNDR_CHANGE_REPO").map(std::path::PathBuf::from) else {
        eprintln!("change-git: RUNDR_CHANGE_REPO names the worktree to read");
        return;
    };
    if let Some(space) = s.model.space_mut("sp1") {
        space.folder = repo.to_string_lossy().into_owned();
    }
    let view = match rundr_change::load(&repo, &explain_root()) {
        Ok(loaded) => {
            if let Some(info) = s.model.folder_info.get_mut("t1") {
                info.ahead = loaded.change.commits.len() as u32;
            }
            s.change_view(1, loaded)
        }
        Err(message) => {
            let mut v = s.change_fresh_view(1);
            v.fail(message);
            v
        }
    };
    in_player(s, view);
}

/// Nothing ahead of `origin/main`.
fn change_empty(s: &mut Rundr) {
    use rundr_change::{Loaded, fixture};
    change_space(s, 0);
    let mut change = fixture::change();
    change.commits.clear();
    change.head = change.base.clone();
    change.title = change.label.clone();
    let index = rundr_explain::diff::parse("", &[], &change.base, &change.head);
    let loaded = Loaded { change, patch: String::new(), index, blobs: rundr_change::blobs::Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() };
    put_view(s, 1, loaded);
}

/// The change is still being read.
fn change_loading(s: &mut Rundr) {
    change_space(s, 3);
    let v = s.change_fresh_view(1);
    s.changes.insert("sp1".into(), v);
}

/// The first hunk of `parse.rs` selected on its last two changed lines (the removed and the added `Some(Header …)`), the cursor on the
/// last of them. A view's rows are built, so the selection is only a range of that hunk's lines.
fn select_two_lines(v: &mut crate::change::ChangeView) {
    use rundr_change::{rows::Row, select::Selection};
    v.writing.selection = Some(Selection { f: 0, h: 0, anchor: 7, head: 8 });
    if let Some(at) = v.body.rows.iter().position(|r| *r == (Row::Line { f: 0, h: 0, i: 8 })) {
        v.nav.cursor = at;
    }
}

/// Two saved notes, one on a line of the first hunk and one on three lines of the second, and a selection of two lines in the first
/// (what the next note will be written on), with the walkthrough's rail (its first step shows the first note). Part of the change is
/// read, so the seen marks show beside the notes' marks.
fn change_notes(s: &mut Rundr) {
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { walkthrough: true, reading: fixture::Reading::Partial, notes: true, ..Default::default() };
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), seed));
    select_two_lines(&mut v);
    s.changes.insert("sp1".into(), v);
}

/// The composer open under a selection of two lines, with a note being typed in it.
fn change_compose(s: &mut Rundr) {
    use rundr_change::note::Target;
    use rundr_change::fixture;
    change_space(s, 3);
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }));
    select_two_lines(&mut v);
    v.compose_open(Target::Lines { f: 0, h: 0, start: 7, end: 8 }, None);
    s.changes.insert("sp1".into(), v);
    s.changes.review.note_edit = rune::TextEdit::new("The header now carries the section git prints after the second @@.\nDoes anything else read `Header` by its four fields?");
    s.changes.review.note_edit.focused = true;
}

/// The closing summary of a change that is part way read: the first hunk of `parse.rs` marked (reviewed), one line of its second
/// seen by scrolling (scrolled past), and `fold.rs` untouched (pending), with the two notes.
fn change_summary(s: &mut Rundr) {
    use rundr_change::layers::Panel;
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), seed));
    v.writing.panel = Panel::Summary { active: None };
    s.changes.insert("sp1".into(), v);
}

/// [`change_summary`] over the walkthrough that marks steps for a close look (`fixture::walkthrough_look`: the second step, over the header's new field, and the
/// third, over unchanged lines): the first hunk of `parse.rs` is marked, so the second step is read and the third is not, and the summary lists both under
/// "Look closely", the one still to read first.
fn change_summary_look(s: &mut Rundr) {
    use rundr_change::layers::Panel;
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { look: true, reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), seed));
    v.writing.panel = Panel::Summary { active: None };
    s.changes.insert("sp1".into(), v);
}

/// [`change_summary_look`] over `fixture::walkthrough_rich`: the closing summary also lists the fourth step, which has two excerpts and three notes, and the export
/// (`notes-export-rich.md`) names both of its excerpts' lines and its lettered notes.
fn change_summary_rich(s: &mut Rundr) {
    use rundr_change::layers::Panel;
    use rundr_change::fixture;
    change_space(s, 3);
    let seed = fixture::Seed { rich: true, reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = s.change_view(1, fixture::loaded(&explain_root(), seed));
    v.writing.panel = Panel::Summary { active: None };
    s.changes.insert("sp1".into(), v);
}

/// The preview of sending a review (a golden at 1280x800): Review with the Change view's dialog open over it: "Send 5 comments to !565?", the request's
/// title and target, "As weskor on gitlab.com", the five comments as they will be posted (a line, a selection, a removed line, a whole hunk, and a note
/// whose hunk is gone, which goes as a comment on the request with its place quoted) and, under "Not sent", an empty note and a note that was sent and
/// edited since ("Send again"), with a line for the one that was sent and is as it was. The request is fixed data and the send is
/// [`rundr_feature_review::send::scene_post`]: a scene calls no forge, and a script can press the buttons (`RUNDR_SEND_OUTCOME` says how it ends). The session's
/// notes are the scene's own (`fixture::send_notes`).
fn change_send_review(s: &mut Rundr) {
    use rundr_change::{fixture, fixture_overview};
    use rundr_explain::forge::{Checks, DiffRefs, Review};
    use rundr_explain::model::Forge;
    change_space(s, 3);
    s.settings.allow_posting = true;
    let now = rundr_core::model::now_ms();
    let root = explain_root();
    if let Ok(dir) = rundr_explain::paths::session_dir_in(&root, &fixture::change()) {
        let _ = rundr_explain::store::save_notes(&dir, &fixture::send_notes(now));
    }
    let seed = fixture::Seed { reading: fixture::Reading::Marked, ..Default::default() };
    put_view(s, 1, fixture::loaded(&root, seed));
    found(s, "sp1", request(Forge::Gitlab, fixture_overview::NUMBER, fixture_overview::TITLE, "acme/rundr", Checks::Passing, Review::Pending, "develop"));
    let mut details = fixture_overview::details(now);
    details.head_sha = Some(fixture::HEAD.to_owned());
    details.diff_refs = Some(DiffRefs { base_sha: fixture::BASE.to_owned(), start_sha: fixture::BASE.to_owned(), head_sha: fixture::HEAD.to_owned() });
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(rundr_change::request::Fetch::Ready, Some(details)));
    s.requests.know_viewer("gitlab.com", "weskor");
    let _ = s.change_send_open();
}

// ---- the Changes view ------------------------------------------------------------

/// The `⋯` menu open.
fn change_menu(s: &mut Rundr) {
    change_review(s);
    crate::change::menu::open_in_scene(s);
}

/// The notes of the change as a popover under the toolbar.
fn change_notes_pop(s: &mut Rundr) {
    change_notes(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.writing.selection = None;
        v.writing.panel = rundr_change::layers::Panel::Notes { active: 0 };
    }
}

fn change_kinds_review(s: &mut Rundr) {
    change_kinds(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.mode = rundr_change::Mode::Review;
    }
}
fn change_tree_menu(s: &mut Rundr) {
    change_kinds_review(s);
    rundr_feature_review::treeview::open_in_scene(s);
}

/// A change that could not be read: its card says why and has "Try again".
fn change_failed(s: &mut Rundr) {
    change_loading(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.fail("fatal: bad object 7f3c2a1 (the repository is being repacked)".to_owned());
    }
}

/// A space on another machine, where there is no repository to read.
fn change_remote(s: &mut Rundr) {
    change_review(s);
    if let Some(space) = s.model.space_mut("sp1") {
        space.machine = Some("vps".into());
    }
    s.changes.clear();
}

/// Toasts: three at once, one with an action, as the stack shows them at the window's lower right.
fn change_toasts(s: &mut Rundr) {
    change_review(s);
    s.toast("Notes exported", "Nine notes were written to .rundr/review-notes.md", false, None);
    s.toast("Could not save coverage", "The coverage file is read-only. Reading carries on; nothing is saved until it is fixed.", true, None);
    s.toast("Search", "No match for \u{201c}fold_all\u{201d}", false, None);
    let mut tx = rune::Tx::default();
    s.pump_toasts(&mut tx);
}

/// The file jump (`space f`) over Review, "rev" typed: the files of `src/review/` first (this change's own, parse.rs and fold.rs, with their `+N −M`), then mod.rs.
fn change_file_picker(s: &mut Rundr) {
    change_review(s);
    s.run("change.files", serde_json::Value::Null, &mut rune::Tx::default());
    s.changes.review.file_jump.search = rune::TextEdit::new("rev");
    s.changes.review.file_jump.search.focused = true;
}

/// `parse.rs` open as a whole file, the cursor on line 10 (one this change added: the diff's bar and tint are on its added lines).
fn change_buffer(s: &mut Rundr) {
    change_review(s);
    s.change_open_file("src/review/parse.rs", Some(10), &mut rune::Tx::default());
}

/// The repository search done for "Header": the results grouped by file, the first hit lit.
fn change_grep(s: &mut Rundr) {
    change_review(s);
    let mut tx = rune::Tx::default();
    s.run("change.grep", serde_json::Value::Null, &mut tx);
    s.changes.review.grep_edit = rune::TextEdit::new("Header");
    s.changes.review.grep_edit.focused = true;
    s.change_grep_edited();
    s.change_grep_key(&rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() }, &mut tx);
}

/// A file of each kind that has no lines: an image, a file moved unchanged, one too large to read, beside a file whose first hunk starts on line 1.
fn change_files(s: &mut Rundr) {
    use rundr_change::fixture_commits;
    change_space(s, 1);
    let mut v = s.change_fresh_view(1);
    v.fill(fixture_commits::loaded_files(&explain_root()), None);
    s.changes.insert("sp1".into(), v);
}

/// The step `n` of the front view, as a manual arrival at it: what the scenes below start on.
fn read_step(s: &mut Rundr, n: usize) {
    if let Some(v) = s.changes.get_mut("sp1") {
        v.lesson.walk.step = n;
    }
}

/// Read on the first step: the step list at the left, the page, one excerpt.
fn change_read_first(s: &mut Rundr) {
    change_read(s);
    read_step(s, 0);
}

/// Read on a step that asks for a close look.
fn change_read_look(s: &mut Rundr) {
    change_read(s);
    read_step(s, 1);
}

/// Read with the Map open.
fn change_read_map(s: &mut Rundr) {
    change_read(s);
    read_step(s, 1);
    s.settings.walk_map = true;
}

/// A walkthrough being written again over one that exists: its steps stay, the header has the ring and the list's Cancel.
fn change_walk_regenerating(s: &mut Rundr) {
    use rundr_change::generate::Gen;
    use rundr_explain::generator::{Phase, Progress};
    change_read(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.lesson.walk.step = 0;
        v.lesson.generation = Gen::simulated(vec![Progress::phase(Phase::Resolve), Progress::phase(Phase::Diff), Progress { phase: Phase::Call, detail: Some("claude".into()), attempt: Some(1) }]);
    }
}

/// A walkthrough written with the repository's own instructions, in Read.
fn change_walk_instructions(s: &mut Rundr) {
    change_instructions(s);
    s.settings.walk_layout = Settings::default().walk_layout;
}

/// "Regenerate walkthrough?" over the player.
fn change_confirm(s: &mut Rundr) {
    change_walk(s);
    let _ = s.change_generate(false);
}

#[cfg(test)]
mod seam_tests;

