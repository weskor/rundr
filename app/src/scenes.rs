//! Named, synthetic states for snapshots (`rundr --scene NAME --snap out.png`) and the golden
//! tests (`app/tests/golden.rs`). A scene never reaches a core: the model, the core's terminal
//! records and the terminals' contents are built here from fixed values, so a render does not
//! depend on `hc`, the machine's name, the shell's prompt or what is in `$RUNDR_HOME`.

use crate::keys::Keymap;
use crate::settings::Settings;
use crate::state::{Overlay, Phase, Rundr, Ui};
use crate::terms::TermSlot;
use rundr_core::layout::Axis;
use rundr_core::model::{FolderInfo, Tab};
use rundr_term::Terminal;
use serde_json::json;

pub mod activity_scenes;

mod term;

mod openin;

mod files;

type Scene = (&'static str, fn(&mut Rundr));

pub const SCENES: &[Scene] = &[
    ("empty", empty),
    ("pane", pane),
    ("split", split),
    ("palette", palette),
    ("palette-recent", palette_recent),
    ("help", help),
    ("machines", machines),
    ("add-machine", add_machine),
    ("worktree", crate::worktree_scene::empty),
    ("worktree-valid", crate::worktree_scene::valid),
    ("worktree-bad-name", crate::worktree_scene::bad_name),
    ("worktree-duplicate", crate::worktree_scene::duplicate),
    ("worktree-folder-exists", crate::worktree_scene::folder_exists),
    ("worktree-inside", crate::worktree_scene::inside_repo),
    ("worktree-base", crate::worktree_scene::base_list),
    ("worktree-existing", crate::worktree_scene::existing),
    ("worktree-existing-picked", crate::worktree_scene::existing_picked),
    ("worktree-dirty", crate::worktree_scene::dirty),
    ("worktree-notrepo", crate::worktree_scene::not_a_repo),
    ("worktree-bare", crate::worktree_scene::bare),
    ("worktree-unborn", crate::worktree_scene::unborn),
    ("toast", toast),
    ("toasts", toasts),
    ("needs-you", needs_you),
    ("confirm", confirm),
    ("settings", settings),
    ("settings-appearance", settings),
    ("settings-terminal", settings_terminal),
    ("settings-changes", settings_changes),
    ("settings-requests", settings_requests),
    ("settings-walkthrough", settings_walkthrough),
    ("settings-notifications", settings_notifications),
    ("settings-shortcuts", settings_shortcuts),
    ("settings-machines", settings_machines),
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
    ("files-tree", files::tree),
    ("files-code", files::code),
    ("files-code-wrap", files::code_wrap),
    ("files-find", files::find),
    ("files-goto", files::goto),
    ("files-markdown", files::markdown),
    ("files-markdown-source", files::markdown_source),
    ("files-mermaid", files::mermaid),
    ("files-image", files::image),
    ("files-svg", files::svg),
    ("files-svg-source", files::svg_source),
    ("files-csv", files::csv_table),
    ("files-csv-source", files::csv_source),
    ("files-tsv", files::tsv_table),
    ("files-json", files::json_file),
    ("files-tabs", files::tabs),
    ("files-binary", files::binary),
    ("files-large", files::large),
    ("files-deleted", files::deleted),
    ("files-gone", files::gone),
    ("files-changed", files::changed),
    ("files-loading", files::loading),
    ("files-outside", files::outside),
    ("files-special", files::special),
    ("files-filter", files::filter),
    ("files-ignored", files::ignored),
    ("files-funnel", files::funnel),
    ("files-jump", files::jump),
    ("files-ask", files::ask),
    ("files-tab-menu", files::tab_menu),
    ("files-row-menu", files::row_menu),
    ("files-line-menu", files::line_menu),
    ("files-remote", files::remote),
    ("files-remote-menu", files::remote_menu),
    ("files-help", files::help),
    ("files-link", files::link),
    ("change-review", change_review),
    ("change-tree", change_tree),
    ("change-options", change_options),
    ("change-spaces", change_spaces),
    ("change-spaces-hidden", change_spaces_hidden),
    ("change-spaces-steps", change_spaces_steps),
    ("change-wrap", change_wrap),
    ("change-split", change_split),
    ("change-ticks", change_ticks),
    ("change-steps", change_steps),
    ("change-steps-seen", change_steps_seen),
    ("change-empty", change_empty),
    ("change-loading", change_loading),
    ("change-notes", change_notes),
    ("change-compose", change_compose),
    ("change-summary", change_summary),
    ("change-fill", change_fill),
    ("change-bars", change_bars),
    ("change-classic", change_classic),
    ("change-walk", change_walk),
    ("change-walk-summary", change_walk_summary),
    ("change-walk-file", change_walk_file),
    ("change-walk-look", change_walk_look),
    ("change-walk-rich", change_walk_rich),
    ("change-rest", change_rest),
    ("change-read", change_read),
    ("change-read-narrow", change_read_narrow),
    ("change-read-rest", change_read_rest),
    ("change-read-diagram", change_read_diagram),
    ("change-read-diagram-wide", change_read_diagram_wide),
    ("change-read-diagram-bad", change_read_diagram_bad),
    ("change-read-diagram-cap", change_read_diagram_cap),
    ("change-read-diagram-many", change_read_diagram_many),
    ("change-overview-diagram", change_overview_diagram),
    ("change-read-agent", change_read_agent),
    ("change-stale-walk", change_stale_walk),
    ("change-summary-rich", change_summary_rich),
    ("change-summary-look", change_summary_look),
    ("change-generating", change_generating),
    ("change-plan", change_plan),
    ("change-auth-failed", change_auth_failed),
    ("change-replace-confirm", change_replace_confirm),
    ("change-stale", change_stale),
    ("change-chips", change_chips),
    ("change-commits", change_commits),
    ("change-uncommitted", change_uncommitted),
    ("change-kinds", change_kinds),
    ("change-tests-hidden", change_tests_hidden),
    ("change-caveats", change_caveats),
    ("change-caveats-review", change_caveats_review),
    ("change-caveats-overview", change_caveats_overview),
    ("change-instructions", change_instructions),
    ("change-instructions-dialog", change_instructions_dialog),
    ("requests-native", requests_native),
    ("requests-events", requests_events),
    ("change-request", change_request),
    ("change-overview", change_overview),
    ("change-overview-passing", change_overview_passing),
    ("change-overview-tell", change_overview_tell),
    ("change-overview-none", change_overview_none),
    ("change-discussion", change_discussion),
    ("change-discussion-split", change_discussion_split),
    ("change-discussion-overview", change_discussion_overview),
    ("change-tab-behind", change_tab_behind),
    ("change-git", change_git),
    ("change-ask", change_ask),
    ("change-ask-agents", change_ask_agents),
    ("change-send-review", change_send_review),
    ("next-review", next_review),
    ("next-review-split", next_review_split),
    ("next-notes", next_notes),
    ("next-compose", next_compose),
    ("next-thread", next_thread),
    ("next-thread-split", next_thread_split),
    ("next-menu", next_menu),
    ("next-notes-pop", next_notes_pop),
    ("next-ticks", next_ticks),
    ("next-overview", next_overview),
    ("next-walk", next_walk),
    ("next-empty", next_empty),
    ("next-loading", next_loading),
    ("next-spaces", next_spaces),
    ("next-tests-hidden", next_tests_hidden),
    ("next-files", next_files),
    ("next-file-picker", next_file_picker),
    ("next-buffer", next_buffer),
    ("next-grep", next_grep),
    ("next-read", next_read),
    ("next-read-first", next_read_first),
    ("next-read-look", next_read_look),
    ("next-read-notes", next_read),
    ("next-read-rest", next_read_rest),
    ("next-read-diagram", next_read_diagram),
    ("next-read-diagram-wide", next_read_diagram_wide),
    ("next-read-diagram-bad", next_read_diagram_bad),
    ("next-read-diagram-cap", next_read_diagram_cap),
    ("next-read-diagram-many", next_read_diagram_many),
    ("next-overview-diagram", next_overview_diagram),
    ("next-read-map", next_read_map),
    ("next-read-narrow", next_read_narrow),
    ("next-walk-rich", next_walk_rich),
    ("next-walk-none", next_walk_none),
    ("next-walk-generating", next_walk_generating),
    ("next-walk-regenerating", next_walk_regenerating),
    ("next-walk-failed", next_walk_failed),
    ("next-walk-summary", next_walk_summary),
    ("next-walk-stale", next_walk_stale),
    ("next-walk-instructions", next_walk_instructions),
    ("next-summary", next_summary),
    ("next-summary-look", next_summary_look),
    ("next-send", next_send),
    ("next-confirm", next_confirm),
    ("next-ask", next_ask),
    ("next-agents", next_agents),
    ("next-instructions-dialog", next_instructions_dialog),
    ("next-overview-passing", next_overview_passing),
    ("next-overview-tell", next_overview_tell),
    ("next-overview-none", next_overview_none),
    ("next-overview-caveats", next_overview_caveats),
    ("next-overview-discussion", next_overview_discussion),
    ("next-overview-kinds", next_overview_kinds),
    ("next-commits", next_commits),
    ("next-uncommitted", next_uncommitted),
    ("next-kinds", next_kinds),
    ("next-request", next_request),
    ("next-stale", next_stale),
    ("next-tree-menu", next_tree_menu),
    ("next-failed", next_failed),
    ("next-remote", next_remote),
    ("next-toasts", next_toasts),
    ("openin-sidebar", openin::sidebar),
    ("openin-remote", openin::remote),
    ("openin-terminal", openin::terminal),
    ("openin-terminal-unknown", openin::terminal_unknown),
    ("openin-review", openin::review),
    ("openin-next", openin::next),
    ("openin-buffer", openin::buffer),
    ("openin-next-buffer", openin::next_buffer),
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
    ("term-find", term::find),
    ("term-find-matches", term::find_matches),
    ("term-find-none", term::find_none),
    ("term-find-case", term::find_case),
    ("term-prompt-landed", term::prompt_landed),
    ("term-prompt-none", term::prompt_none),
];

/// Whether this run was asked for a scene: the window then starts from it, not from a core.
pub fn requested() -> bool {
    std::env::args().any(|a| a == "--scene")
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
    (crate::theme::known(id).to_owned(), appearance)
}

/// What every scene starts from: running, with the shipped keys and settings and an empty
/// layout the core has delivered.
pub(crate) fn base(s: &mut Rundr) {
    s.phase = Phase::Running;
    // The mono font the app ships, so a render never depends on the machine's fonts.
    // `RUNDR_TERM_SMOOTHING=auto|on|off` renders the terminals' text with that smoothing: a scene ignores settings.json, so
    // this is the one way to draw it both ways headless.
    let smoothing = std::env::var("RUNDR_TERM_SMOOTHING").ok().and_then(|v| crate::settings::TextSmoothing::parse(&v)).unwrap_or_default();
    // `RUNDR_FONT` and `RUNDR_CODE_FONT` put another terminal font and code font in the scene (`OpenMono`), for the proofs of the bundled fonts.
    // Walkthrough mode is drawn as the player in every scene (what their pictures and tests were made of); the scenes of the Read layout choose it themselves.
    let font = seam("RUNDR_FONT").unwrap_or_else(|| crate::theme::SHIPPED_MONO.into());
    let code_font = crate::fonts::normalized(&seam("RUNDR_CODE_FONT").unwrap_or_default());
    s.settings = Settings { font, code_font, terminal_smoothing: smoothing, walk_layout: crate::settings::WalkLayout::Play, ..Settings::default() };
    // `--theme dracula` draws OpenCode's theme of that id (dark, as a headless run is); `dracula:light` and `dracula:dark` force the appearance; `dark` and `light`
    // are rune's own (the default theme in that appearance).
    let (color, appearance) = theme_arg(std::env::args().skip_while(|a| a != "--theme").nth(1).as_deref());
    s.settings.color_theme = color;
    if let Some(dark) = appearance {
        s.settings.theme = if dark { crate::settings::Theme::Dark } else { crate::settings::Theme::Light };
    }
    // `RUNDR_GREY_FILE_ICONS=1`: a render with "Coloured file icons" off (a scene ignores settings.json, so this is the one way to see it).
    s.settings.coloured_file_icons = std::env::var("RUNDR_GREY_FILE_ICONS").as_deref() != Ok("1");
    crate::theme::apply(&s.settings);
    s.set_keymap(Keymap::defaults());
    s.keys_problems.clear();
    s.ui = Ui::default();
    s.tracker = Default::default();
    if let Some(local) = s.documents.get_mut("") {
        local.available = true;
    }
}

/// What the core lists: its terminals, as `terminal.list` shapes them.
pub(crate) fn listing(s: &mut Rundr, terminals: serde_json::Value) {
    s.live = crate::core_sync::shape_listing(&json!({ "terminals": terminals }));
    *s.live_addresses.borrow_mut() = s.live.keys().cloned().collect();
}

/// A terminal on screen for `pane`, showing `screen` (plain bytes written from the top, so it
/// reads the same at any size).
pub(crate) fn screen(s: &mut Rundr, pane: &str, address: &str, bytes: &str) {
    let term = Terminal::new(crate::theme::terminal_config(&s.settings, s.dark()));
    term.write(bytes.as_bytes());
    let slot = TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() };
    s.terms.insert(pane.to_owned(), slot);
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

const TESTS: &str = "\x1b[1m$ cargo test -p rundr\x1b[0m\r\n   Compiling rundr v0.0.0\r\n    Finished `test` profile in 4.2s\r\n     Running unittests src/main.rs\r\n\r\nrunning 38 tests\r\ntest agents::arrange ... \x1b[32mok\x1b[0m\r\ntest keys::defaults ... \x1b[32mok\x1b[0m\r\ntest palette::score ... \x1b[32mok\x1b[0m\r\ntest theme::status ... \x1b[32mok\x1b[0m\r\n\r\ntest result: \x1b[32mok\x1b[0m. 38 passed; 0 failed\r\n\x1b[1m$\x1b[0m ";

const AGENT_BUSY: &str = "\x1b[1mClaude Code\x1b[0m\r\n\r\n\x1b[2m> Fix the failing palette test\x1b[0m\r\n\r\n\x1b[36m*\x1b[0m Reading app/src/views/palette.rs\r\n\x1b[36m*\x1b[0m Editing score()\r\n\r\n\x1b[33mWorking\u{2026}\x1b[0m ";

const AGENT_ASKS: &str = "\x1b[1mClaude Code\x1b[0m\r\n\r\n\x1b[2m> Remove the old toast code\x1b[0m\r\n\r\nRun \x1b[1mcargo test\x1b[0m?\r\n\r\n \x1b[32m1.\x1b[0m Yes\r\n \x1b[32m2.\x1b[0m Yes, and don't ask again\r\n \x1b[31m3.\x1b[0m No, tell Claude what to do\r\n";

/// One space on this computer with one tab and one terminal.
fn one_pane(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([{ "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" }]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// Two terminals side by side: a shell and an agent at work.
fn two_panes(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "Fix the failing palette test", "state": "live", "status": { "state": "working", "app": "claude-code" } },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.split("p1", Axis::Row, "p2", "t2");
    s.model.focus_pane("p1");
    s.model.set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    screen(s, "p1", "t1", TESTS);
    screen(s, "p2", "t2", AGENT_BUSY);
    focus(s, "p1");
}

/// Two spaces; an agent in the second one is waiting for an answer.
fn waiting(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "Fix the failing palette test", "state": "live", "status": { "state": "working", "app": "claude-code" } },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "Remove the old toast code", "state": "live", "status": { "state": "blocked", "app": "claude-code" } },
            { "address": "t3", "argv": ["/bin/zsh"], "title": "core", "state": "live", "status": "idle" },
            { "address": "t4", "argv": ["/bin/zsh"], "title": "cargo test", "state": "live", "parent": "t2", "status": { "state": "working", "app": "claude-code" } },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab2", "main", "p2", "t2"));
    s.model.add_tab("sp2", Tab::new("tab3", "build", "p3", "t3"));
    s.model.select_tab("tab2");
    s.model.active = Some("sp2".into());
    s.model.set_word("t1", Some("working".into()), Some("claude-code".into()), true);
    s.model.set_word("t2", Some("blocked".into()), Some("claude-code".into()), true);
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    repo(s, "t2", "/work/herdr-core", "/work/herdr-core", "attach-credits");
    screen(s, "p1", "t1", AGENT_BUSY);
    screen(s, "p2", "t2", AGENT_ASKS);
    focus(s, "p2");
}

/// No spaces yet.
fn empty(s: &mut Rundr) {
    base(s);
}

fn pane(s: &mut Rundr) {
    one_pane(s);
}

fn split(s: &mut Rundr) {
    two_panes(s);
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
fn with_machines(s: &mut Rundr) {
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
    s.machine_add.progress.insert("box".into(), crate::machine_add::Progress::Adding);
    s.open_overlay(Overlay::AddMachine);
}

fn toast(s: &mut Rundr) {
    two_panes(s);
    s.toast("Claude Code needs you", "Remove the old toast code \u{b7} herdr-core", false, Some("t2".into()));
}

fn toasts(s: &mut Rundr) {
    two_panes(s);
    s.toast("Layout changed elsewhere", "The other screen\u{2019}s layout is shown.", false, None);
    s.toast("Claude Code needs you", "Remove the old toast code \u{b7} herdr-core", false, Some("t2".into()));
    s.toast("split failed", "No terminal could be started on this machine.", true, None);
}

fn needs_you(s: &mut Rundr) {
    waiting(s);
}

fn confirm(s: &mut Rundr) {
    two_panes(s);
    s.open_overlay(Overlay::Confirm {
        title: "Close space?".into(),
        detail: "rundr \u{2014} 2 tabs, 3 terminals".into(),
        action: "Close space".into(),
        command: "space.close".into(),
        args: json!({ "id": "sp1", "confirmed": true }),
    });
}

/// Settings open at `section`, over a space with two terminals (the page covers them; the sidebar is its rail).
fn settings_at(s: &mut Rundr, section: crate::settings_page::Section) {
    two_panes(s);
    s.page.open = true;
    s.page.section = section;
}

fn settings(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Appearance);
}

fn settings_terminal(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Terminal);
}

fn settings_changes(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Changes);
}

fn settings_requests(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Requests);
}

/// The Walkthrough section with what omp and claude offer as a fixed list (no CLI is asked) and instructions typed in.
fn settings_walkthrough(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Walkthrough);
    s.page.offer = crate::settings_page::models::fixture();
    s.settings.pick_omp("anthropic/claude-sonnet-5-5");
    s.settings.explain_instructions = "Start with the behaviour changes, and keep each narration short.".into();
    s.page.sync_edits(&s.settings.clone());
}

fn settings_notifications(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Notifications);
}

fn settings_shortcuts(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Shortcuts);
}

fn settings_machines(s: &mut Rundr) {
    settings_at(s, crate::settings_page::Section::Machines);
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

/// `sidebar` folded to its rail.
fn rail(s: &mut Rundr) {
    sidebar(s);
    s.ui.sidebar_width = crate::state::SIDEBAR_MIN;
}

/// Nine spaces outside any repository: the avatar's six colours in order and the first of them again, a name that
/// is not Latin, an accented one, one whose upper case is two letters, and the home folder's `~`, which is given no
/// colour of its own.
fn avatars(s: &mut Rundr) {
    base(s);
    let names = ["notes", "api", "docs", "émile", "日本語", "~", "web", "ops", "ßeta"];
    listing(s, serde_json::Value::Array((1..=names.len()).map(|n| json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": names[n - 1], "state": "live", "status": "idle" })).collect()));
    for (n, name) in names.iter().enumerate() {
        let (space, folder) = (format!("sp{}", n + 1), if *name == "~" { "/home/wes".to_owned() } else { format!("/work/{name}") });
        s.model.add_space(&space, name, &folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &format!("t{}", n + 1)));
    }
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// How a space gets its name, from a real sidebar with other names: `Payments API` (a space in the main checkout of the folder
/// `payments-api` has that name; its other worktree space has none), `Storefront Toolkit` (only a worktree of its repository is
/// open, and that space has the name), `rundr` (no space has a name: the folder's), two repositories whose spaces are both called
/// `Billing` (told apart by their folders), and two spaces outside any repository.
fn names(s: &mut Rundr) {
    base(s);
    // (space, name it was given, its folder, the repository's main checkout, branch)
    let spaces = [
        ("sp1", "Payments API", "/work/payments-api", "/work/payments-api", "main"),
        ("sp2", "", "/work/payments-api-wt-refunds", "/work/payments-api", "pay-392-refund-worker-deploy"),
        ("sp3", "Storefront Toolkit", "/work/storefront-toolkit-wt-checkout", "/work/storefront-toolkit", "web-379-checkout-runtime"),
        ("sp4", "", "/work/rundr", "/work/rundr", "main"),
        ("sp5", "Billing", "/work/api", "/work/api", "main"),
        ("sp6", "Billing", "/work/billing-api", "/work/billing-api", "main"),
    ];
    let mut terminals: Vec<serde_json::Value> = spaces.iter().enumerate().map(|(n, _)| json!({ "address": format!("t{}", n + 1), "argv": ["/bin/zsh"], "title": "zsh", "state": "live", "status": if n == 1 { json!({ "state": "working", "app": "claude-code" }) } else { json!("idle") } })).collect();
    terminals.extend(["Office", "Herdr App"].iter().enumerate().map(|(n, name)| json!({ "address": format!("t{}", n + 7), "argv": ["/bin/zsh"], "title": name, "state": "live", "status": "idle" })));
    listing(s, serde_json::Value::Array(terminals));
    for (n, (id, name, folder, main, branch)) in spaces.iter().enumerate() {
        let t = format!("t{}", n + 1);
        s.model.add_space(id, name, folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &t));
        repo(s, &t, folder, main, branch);
    }
    s.model.set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    for (n, name) in ["Office", "Herdr App"].iter().enumerate() {
        s.model.add_space(&format!("sp{}", n + 7), name, "/work/notes", Tab::new(&format!("tab{}", n + 7), "main", &format!("p{}", n + 7), &format!("t{}", n + 7)));
    }
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// Two repositories that are both called `api`, one with a
/// linked worktree and a space of three agents (two in one tab, a third in another tab that needs you), and a
/// space outside any repository. Where a space sits never depends on its tab or pane.
fn trees(s: &mut Rundr) {
    base(s);
    let agent = |t: &str, title: &str, w: &str| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": w, "app": "claude-code" } });
    listing(
        s,
        json!([
            agent("t1", "Refactor the router", "working"),
            agent("t6", "Write the changelog", "idle"),
            agent("t5", "Delete the old tables?", "blocked"),
            agent("t2", "Rotate the keys", "idle"),
            agent("t3", "Fix the retry loop", "working"),
            { "address": "t4", "argv": ["/bin/zsh"], "title": "scratch", "state": "live", "status": "idle" },
        ]),
    );
    s.model.add_space("sp1", "", "/a/api", Tab::new("tab1", "main", "p1", "t1"));
    s.model.split("p1", Axis::Row, "p6", "t6");
    s.model.add_tab("sp1", Tab::new("tab1b", "review", "p5", "t5"));
    s.model.select_tab("tab1");
    s.model.focus_pane("p1");
    s.model.add_space("sp2", "", "/b/api", Tab::new("tab2", "main", "p2", "t2"));
    s.model.add_space("sp3", "", "/a/api-wt-fix", Tab::new("tab3", "main", "p3", "t3"));
    s.model.add_space("sp4", "scratch", "/tmp/scratch", Tab::new("tab4", "main", "p4", "t4"));
    for (t, w) in [("t1", "working"), ("t6", "idle"), ("t5", "blocked"), ("t2", "idle"), ("t3", "working")] {
        s.model.set_word(t, Some(w.into()), Some("claude-code".into()), true);
    }
    repo(s, "t1", "/a/api", "/a/api", "main");
    repo(s, "t5", "/a/api", "/a/api", "main");
    repo(s, "t2", "/b/api", "/b/api", "main");
    repo(s, "t3", "/a/api-wt-fix", "/a/api", "fix/retry");
    s.model.folder_info.insert("t4".into(), FolderInfo { top: "/tmp/scratch".into(), branch: None, ..Default::default() });
    for (pane, t) in [("p1", "t1"), ("p6", "t6"), ("p5", "t5"), ("p2", "t2"), ("p3", "t3"), ("p4", "t4")] {
        screen(s, pane, t, if t == "t5" { AGENT_ASKS } else { AGENT_BUSY });
    }
    s.model.active = Some("sp1".into());
    focus(s, "p1");
}

/// Seconds-resolution stamps for the agents' ages: `hours` ago, and half an hour more, so a render a few minutes later
/// still reads the same hour.
fn aged(s: &mut Rundr, address: &str, status: &str, hours: f64) {
    let at = rundr_core::model::now_ms().saturating_sub((hours * 3_600_000.0) as u64);
    s.tracker.changed.insert(address.to_owned(), crate::agents::Stamp { s: status.to_owned(), at });
}

/// The sidebar as herdr-app draws it: spaces with worktrees nested under their main checkout, ahead and behind, a request
/// line, a header per machine (one connected, one asleep), and agents in every group.
fn sidebar(s: &mut Rundr) {
    sidebar_local(s);
    // A second machine with one space, and a third the core knows that is asleep.
    s.machines = vec![json!({ "name": "vps", "state": "connected" }), json!({ "name": "nas", "state": "asleep" })];
    let agent = json!({ "address": "vps/t20", "argv": ["codex"], "title": "Rotate the keys", "state": "live", "status": { "state": "working", "app": "codex" } });
    let mut live = s.live.clone();
    live.extend(crate::core_sync::shape_listing(&json!({ "terminals": [agent] })));
    s.live = live;
    *s.live_addresses.borrow_mut() = s.live.keys().cloned().collect();
    s.model.add_space("vps/sp20", "edge", "/srv/edge", Tab::new("vps/tab20", "main", "vps/p20", "vps/t20"));
    s.model.space_mut("vps/sp20").unwrap().machine = Some("vps".into());
    s.model.set_word("vps/t20", Some("working".into()), Some("codex".into()), true);
    repo(s, "vps/t20", "/srv/edge", "/srv/edge", "main");
    aged(s, "vps/t20", "working", 0.1);
    s.model.active = Some("sp6".into());
}

/// `sidebar` with every space on this computer: no machine headers, as in the screenshot of herdr-app's own.
fn sidebar_local(s: &mut Rundr) {
    base(s);
    let claude = |t: &str, title: &str, word: &str| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": word, "app": "claude-code" } });
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    let watcher = json!({ "address": "t90", "argv": ["herdr-mr-watch"], "title": "mr watch", "state": "live", "foreground": { "argv": ["herdr-mr-watch"] },
        "labels": { "mr-watch.space": "sp4", "mr-watch.summary": "!565 in review", "mr-watch.status": "idle" } });
    listing(s,
        json!([
            shell("t1", "Office"),
            claude("t2", "Add the staging deploy step", "blocked"),
            claude("t3", "Join the refund tables", "working"),
            shell("t4", "holiday-banner"),
            claude("t5", "Wire the order task events", "idle"),
            shell("t6", "rundr"),
            claude("t7", "Move the sidebar to herdr's layout", "idle"),
            claude("t8", "Write the changelog", "working"),
            watcher,
        ]));
    // (id, name, folder, repository's main checkout, branch, ahead, behind): the first worktrees hang under `Payments API`.
    let spaces = [
        ("sp1", "Office", "/work/office", "/work/office", "main", 0, 71),
        ("sp2", "Payments API", "/work/payments-api", "/work/payments-api", "main", 0, 0),
        ("sp3", "refunds-as-a-joined-table", "/work/payments-api-costs", "/work/payments-api", "refunds-as-a-joined-table", 0, 0),
        ("sp4", "holiday-banner", "/work/payments-api-egg", "/work/payments-api", "holiday-banner", 3, 0),
        ("sp5", "Shop App", "/work/shop-app", "/work/storefront-app", "task/emit-events", 0, 2),
        ("sp6", "rundr", "/work/rundr", "/work/rundr", "main", 0, 0)
    ];
    for (n, (id, name, folder, main, branch, ahead, behind)) in spaces.iter().enumerate() {
        let t = format!("t{}", n + 1);
        s.model.add_space(id, name, folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &t));
        repo(s, &t, folder, main, branch);
        let info = s.model.folder_info.get_mut(&t).unwrap();
        (info.ahead, info.behind) = (*ahead, *behind);
    }
    // One more agent in two of the spaces: a tab of its own.
    s.model.add_tab("sp6", Tab::new("tab7", "sidebar", "p7", "t7"));
    s.model.add_tab("sp2", Tab::new("tab8", "docs", "p8", "t8"));
    for (t, word) in [("t2", "blocked"), ("t3", "working"), ("t5", "working"), ("t7", "idle"), ("t8", "working")] {
        s.model.set_word(t, Some(word.into()), Some("claude-code".into()), true);
    }
    // Done is an agent that finished while nobody looked: it was working and is idle now.
    s.model.set_word("t5", Some("idle".into()), Some("claude-code".into()), false);
    for (t, word, hours) in [("t2", "blocked", 0.3), ("t5", "done", 16.5), ("t3", "working", 2.5), ("t8", "working", 0.2), ("t7", "idle", 75.0)] {
        aged(s, t, word, hours);
    }
    s.model.select_tab("tab6");
    s.model.active = Some("sp6".into());
    screen(s, "p6", "t6", TESTS);
    focus(s, "p6");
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

/// `change-review` with a real tab in front: the Change view is still open, so its tab is in the strip after the two real tabs, not selected, and
/// the space shows the panes of its first tab.
fn change_tab_behind(s: &mut Rundr) {
    change_review(s);
    if let Some(ui) = s.ui.change.get_mut("sp1") {
        ui.front = false;
    }
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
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

/// The Change view of the three-commit change (`change-commits`) in Overview mode, for a worktree with a merge request: its number and title,
/// state, "targets develop" (the view compares with `origin/main`, so the notice shows too), who and when, labels, reviewers in each state, the
/// description (a heading, lists, a task list, a table, code, an image as text and links, one of which may not be pressed) and the checks of four
/// stages and every status, failing first, over the commits (`change::fixture_overview`). The request is fixed data: a scene calls no forge.
fn change_overview(s: &mut Rundr) {
    use crate::change::fixture_overview;
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    change_commits(s);
    in_overview(s);
    found(s, "sp1", request(Forge::Gitlab, fixture_overview::NUMBER, fixture_overview::TITLE, "acme/rundr", Checks::Failing, Review::ChangesRequested, "develop"));
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(crate::requests::Fetch::Ready, Some(fixture_overview::details(rundr_core::model::now_ms()))));
}

/// `change-overview` with every check passing: the Checks section is its heading and one summary line (a press on the heading opens the list).
fn change_overview_passing(s: &mut Rundr) {
    use crate::change::fixture_overview;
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

/// `change-overview` after an event and with "Tell the agent" on for the space (and "Press Enter after it" off): the state row shows the event's words
/// (`review from alice`), and the "⋯" menu has "Tell the agent" checked.
fn change_overview_tell(s: &mut Rundr) {
    change_overview(s);
    s.requests.show_event("sp1", "review from alice", false, false, std::time::Instant::now());
    s.ui.tell.insert("sp1".into(), crate::requests::tell::Setting { on: true, enter: false });
}

/// `change-overview` for a branch that has no open request: the change is named by its first commit (its subject, and its body as the
/// description), a quiet line says there is no request, and the commits are listed.
fn change_overview_none(s: &mut Rundr) {
    change_commits(s);
    in_overview(s);
    if let Some(first) = s.changes.get_mut("sp1").and_then(|v| v.change.as_mut()).and_then(|change| change.commits.first_mut()) {
        first.body = "Reads the **section** git prints after the second `@@`.\n\n- the parser keeps it\n- the index carries it\n".to_owned();
    }
}

/// The request of `sp1` (a GitLab merge request, !565) with its seven threads (`change::fixture_discuss`) as the cache has them, for the view `v`
/// (put in the scene): the threads are placed against its diff by hand and the view takes them. A scene never calls a forge.
fn with_discussion(s: &mut Rundr, v: crate::change::ChangeView) {
    use crate::change::fixture_discuss;
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    found(s, "sp1", request(Forge::Gitlab, 565, "Carry the section git prints after the second @@", "acme/rundr", Checks::Running, Review::ChangesRequested, "main"));
    let index = v.index.clone().unwrap_or_else(|| unreachable!("the scene's view has loaded"));
    let range = (index.base.clone(), index.head.clone());
    let talk = crate::requests::discussion::Talk::new(fixture_discuss::discussions(rundr_core::model::now_ms()), fixture_discuss::placements(&index), Some(range));
    s.requests.talks.insert("sp1".into(), talk);
    s.changes.insert("sp1".into(), v);
    s.sync_talks();
}

/// `change-review` for a worktree whose merge request has a discussion: five of its seven threads wait for an answer. Under the lines they are on
/// are a thread with two replies ("2 replies"), one on a removed line, one with a picture that is not fetched (its address is text), and a resolved
/// one folded to a muted line; a bubble marks each line in column A; the header says "5 unresolved". One thread is about a line that has since
/// changed and one is about a file this change does not touch (both only in the Overview), and one is on the request as a whole.
fn change_discussion(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    with_discussion(s, v);
}

/// `change-discussion` in the split layout (a golden at 1600x1000): a thread is a row across both halves, under the pair it is on.
fn change_discussion_split(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.change_layout = crate::settings::ChangeLayout::Split;
    let mut v = ChangeView::new(1);
    v.fit_layout(crate::settings::ChangeLayout::Split, 0.0);
    v.fill(fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    with_discussion(s, v);
}

/// The Overview of `change-discussion`: the Discussion section lists the seven threads, the five that wait for an answer first, the outdated ones
/// flagged with the caveat mark and the place they were written on.
fn change_discussion_overview(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture, fixture_overview};
    change_space(s, 3);
    let v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    with_discussion(s, v);
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(crate::requests::Fetch::Ready, Some(fixture_overview::details(rundr_core::model::now_ms()))));
    in_overview(s);
}

/// The Change view of `sp1` in Overview mode: the view, and the space's saved mode.
fn in_overview(s: &mut Rundr) {
    if let Some(v) = s.changes.get_mut("sp1") {
        v.mode = crate::change::Mode::Overview;
    }
    if let Some(ui) = s.ui.change.get_mut("sp1") {
        ui.mode = crate::change::Mode::Overview;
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
    s.ui.change.insert("sp1".into(), crate::change::ChangeUi { open: true, front: true, ..Default::default() });
}

/// Where a scene's sessions live: under the scene's own `RUNDR_HOME`, as the app's do.
fn explain_root() -> std::path::PathBuf {
    crate::settings::home_dir().join("explain")
}

/// The Change view of a change with four files: two hunks with signatures and a collapsed run between them, a second file,
/// a lock file and a deleted file (the last two start folded). Its session is read from, and written to, `$RUNDR_HOME`:
/// a second run over the same home starts with what the first left read.
fn change_review(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None));
}

/// The Change view of a change of three commits, read as All changes: the picker over "All changes · 3 commits" in the header, the commits'
/// own sessions loaded when they are opened (`change::fixture_commits`: the newest is a merge; the lines each commit wrote are known, so
/// reading adds up between the range and its commits). Its walkthrough has a step on each of two files. No git: a script picks commits by key
/// (`space c`, `] g`) or by pressing the picker's rows.
fn change_commits(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture_commits};
    change_space(s, 3);
    // The load ids of the commits' views start after the range's (1).
    s.change_loads = 1;
    let mut v = ChangeView::ready(1, fixture_commits::loaded(&explain_root()), None);
    v.commits = fixture_commits::commits(&explain_root());
    v.relink();
    s.changes.insert("sp1".into(), v);
}

/// The same change with the uncommitted changes of its worktree chosen as the source (`change::fixture_commits::loaded_worktree`: two tracked files changed on disk,
/// an untracked source file and its test, an image and a nested repository as rows that say they are not shown), the range parked under it as a view of one
/// commit parks it. The working tree is dirty (the picker's row has its figures, `] g` and `[ g` go round to it) and nothing is read from a disk: a scene has a
/// fixed loader. The header's coverage figure carries the caveat that what is read here does not carry into commits.
fn change_uncommitted(s: &mut Rundr) {
    use crate::change::commits::Source;
    use crate::change::{ChangeView, fixture_commits};
    change_space(s, 3);
    // The load ids of the views made later start after the range's (1) and this one's (2).
    s.change_loads = 2;
    let root = explain_root();
    let mut all = ChangeView::ready(1, fixture_commits::loaded(&root), None);
    all.commits = fixture_commits::commits(&root);
    all.relink();
    all.worktree = fixture_commits::worktree_state(&root);
    let mut v = ChangeView::new(2);
    v.fill(fixture_commits::loaded_worktree(&root), None);
    v.source = Source::Worktree;
    v.parked = Some(Box::new(all));
    s.changes.insert("sp1".into(), v);
}

/// A change with a file of every kind (`change::fixture_commits::loaded_kinds`), part of it read, in Overview mode: under the commit the breakdown by kind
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
    use crate::change::{ChangeView, fixture_commits};
    change_space(s, 1);
    s.settings.change_hide_tests = hide_tests;
    let mut v = ChangeView::new(1);
    v.hide_tests = hide_tests;
    v.fill(fixture_commits::loaded_kinds(&explain_root()), None);
    v.commits = fixture_commits::kinds_commits();
    if let Some(index) = v.index.clone() {
        for path in ["src/head.rs", "tests/head_test.rs", "dist/app.min.js"] {
            let Some(file) = index.files.iter().find(|f| f.path == path) else { continue };
            let Some(hunk) = file.hunks.first() else { continue };
            let lines: Vec<u32> = hunk.lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect();
            v.cover.mark_seen(&index, file, hunk, &lines, 1.0);
        }
    }
    s.changes.insert("sp1".into(), v);
}

/// The player over the walkthrough of a run that left things out (`fixture_caveats::walkthrough`): its sub-bar carries the marks for the hunks the
/// model did not see and the hunk it saw cut short, and for the 4 lines read in the range before a refresh; the rail's last group of the rest is the
/// one the generator filled, with its mark. Part of the change is read, so the figure has lines to carry.
fn change_caveats(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture, fixture_caveats};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None);
    v.install_walkthrough(Some(fixture_caveats::walkthrough()));
    v.cover.set_carried(4);
    v.rail.open.insert(1);
    in_player(s, v);
}

/// Review over the whitespace fixture with the changes hidden and its files ticked (so the figure says how many lines it leaves out, with its
/// mark) after a refresh that carried 6 lines over; the repository's files hold `docs/log.txt`, which a buffer reads as the start of a longer file,
/// and a search for `needle` stops at three of its four matches.
fn change_caveats_review(s: &mut Rundr) {
    use crate::change::{fixture_caveats, fixture_ws};
    spaces(s, fixture_ws::Reading::Ticks, true, false);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.cover.set_carried(6);
        if let Some(blobs) = v.blobs.as_mut() {
            fixture_caveats::blobs(blobs);
        }
    }
}

/// The Overview of `change-overview` over a request whose list of checks was cut at the page the forge gave (`checks_more`): the Checks heading
/// carries its mark.
fn change_caveats_overview(s: &mut Rundr) {
    use crate::change::fixture_overview;
    change_overview(s);
    let mut details = fixture_overview::details(rundr_core::model::now_ms());
    details.checks_more = true;
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(crate::requests::Fetch::Ready, Some(details)));
}

/// What the repository's own instructions say in `change-instructions` (the file `$RUNDR_HOME/explain/instructions/rundr-5c1e9a3f.md` the scene writes).
pub const INSTRUCTIONS_TEXT: &str = "Start with the behaviour changes.\nPut the tests in the rest.\nKeep each narration short.";

/// The player over the fixture walkthrough written with the repository's own instructions (`meta.instructions`: scope repo, their hash): its sub-bar has the quiet
/// instructions mark. The repository has that text (written under the scene's own home), so the dialog a script opens (`space` menu's item, the palette's command, or
/// the Overview's button) says its own instructions apply and holds it. The dialog is not open.
fn change_instructions(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    use rundr_explain::instructions::{sha256_hex, write_repo};
    use rundr_explain::model::{InstructionsMeta, InstructionsScope};
    change_space(s, 3);
    let root = explain_root();
    let key = fixture::change().repo_key;
    let _ = write_repo(&root, &key, INSTRUCTIONS_TEXT);
    let mut v = ChangeView::ready(1, fixture::loaded(&root, fixture::Seed { walkthrough: true, ..Default::default() }), None);
    if let Some(mut w) = v.walkthrough.clone() {
        w.meta.instructions = Some(InstructionsMeta { scope: InstructionsScope::Repo, sha256: sha256_hex(INSTRUCTIONS_TEXT) });
        v.install_walkthrough(Some(w));
    }
    s.instructions_read(&key);
    in_player(s, v);
}

/// `change-review` with the Diff options menu open under its button in the header: hide whitespace changes and wrap lines (both off), and the
/// three change styles with the one in force checked.
fn change_options(s: &mut Rundr) {
    change_review(s);
    s.change_options_open = true;
}

/// The second fixture (`fixture_ws`: whitespace-only changes, one 300-character line) in the view, under the options as `options` says: what
/// `settings.json` would have, put into the scene's settings and its view.
fn spaces(s: &mut Rundr, reading: crate::change::fixture_ws::Reading, hide_whitespace: bool, wrap: bool) {
    use crate::change::{ChangeView, fixture_ws};
    change_space(s, 2);
    s.settings.change_hide_whitespace = hide_whitespace;
    s.settings.change_wrap = wrap;
    let mut v = ChangeView::new(1);
    v.hide_ws = hide_whitespace;
    v.wrap = wrap;
    v.fill(fixture_ws::loaded(&explain_root(), reading), None);
    s.changes.insert("sp1".into(), v);
}

/// The whitespace fixture with every change shown (the option is off): a script presses `space w` to hide the whitespace-only ones.
fn change_spaces(s: &mut Rundr) {
    spaces(s, crate::change::fixture_ws::Reading::Nothing, false, false);
}

/// The same with "hide whitespace changes" on: pairs are single rows, the whitespace-only hunk is a bar, and the header says how many lines
/// are not counted.
fn change_spaces_hidden(s: &mut Rundr) {
    spaces(s, crate::change::fixture_ws::Reading::Nothing, true, false);
}

/// The whitespace fixture with "hide whitespace changes" on and a walkthrough of four steps whose first lines are whitespace-only (`fixture_ws::walkthrough`):
/// in the rail, in the player, and for what "Open in Review" and the rail do with a line that is a bar or a pair drawn as one row.
fn change_spaces_steps(s: &mut Rundr) {
    spaces(s, crate::change::fixture_ws::Reading::Steps, true, false);
}

/// The same with "wrap lines" on: the 300-character line is whole in the text column, over three lines.
fn change_wrap(s: &mut Rundr) {
    spaces(s, crate::change::fixture_ws::Reading::Nothing, false, true);
}

/// The split layout (`change_layout`: split): the change made for it (`fixture_split`), whose first file has a changed pair with its words
/// marked, a run of three removed lines against two added, a pure addition, a pure removal, a reindented block and two long lines; its second
/// is an added file, which is drawn unified. It needs room for two halves: a golden at 1600x1000.
fn change_split(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture_split};
    change_space(s, 2);
    s.settings.change_layout = crate::settings::ChangeLayout::Split;
    let mut v = ChangeView::new(1);
    v.fit_layout(crate::settings::ChangeLayout::Split, 0.0);
    v.fill(fixture_split::loaded(&explain_root()), None);
    s.changes.insert("sp1".into(), v);
}

/// The whitespace fixture with two files ticked (`src/render.rs` and `src/table.rs`, folded, their boxes checked) and one, `src/layout.rs`,
/// that was viewed when it had other hunks: open, with the "Changed" badge, its box empty. The file tree beside the diff shows the same.
fn change_ticks(s: &mut Rundr) {
    spaces(s, crate::change::fixture_ws::Reading::Ticks, false, false);
}

/// `change-review` with part of the change read and two notes on its first file, for the file tree beside the diff (it needs room: a
/// golden at 1280x800): every kind of mark (a modified, a renamed, a deleted and a lock file), the counts, the folder's, a bar part
/// way, and a note count. The tree is on the file under the cursor.
fn change_tree(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { reading: fixture::Reading::Partial, notes: true, ..Default::default() };
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None));
}

/// `change-review` with the session's walkthrough: three steps over the diff (two on the first hunk of `parse.rs`, and
/// one over unchanged lines in `fold.rs`), listed in the rail.
fn change_steps(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, ..Default::default() }), None));
}

/// `change-steps` part way through: 5 of 10 changed lines seen, the first hunk read (so the first two steps are checked),
/// and the figure a second space shows on its row. Coverage already in the home is left as it is.
fn change_steps_seen(s: &mut Rundr) {
    use crate::change::{Chip, ChangeView, fixture};
    change_space(s, 3);
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, reading: fixture::Reading::Partial, ..Default::default() }), None));
    let figure = rundr_explain::coverage::Tally { lines_seen: 12, lines_total: 40, hunks_viewed: 2, hunks_total: 7, files_viewed: 1, files_total: 3 };
    s.change_chips.insert("sp2".into(), Chip { look: 0, session: Some(true), figure: Some(figure) });
}

/// The Change view in Walkthrough mode over the fixture change: `v` is put in the player, and the space remembers the mode.
fn in_player(s: &mut Rundr, mut v: crate::change::ChangeView) {
    v.mode = crate::change::Mode::Walkthrough;
    if let Some(ui) = s.ui.change.get_mut("sp1") {
        ui.mode = crate::change::Mode::Walkthrough;
    }
    s.changes.insert("sp1".into(), v);
}

/// The walkthrough player on the fixture change: a walkthrough of three steps with a diagram of six nodes and five edges (three
/// labelled), at its first step, paused. A script plays it (`space`), and `--at` stops inside a step. `RUNDR_EXPLAIN_WPM` sets how
/// fast the narration is read.
fn change_walk(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    in_player(s, ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { walkthrough: true, ..Default::default() }), None));
}

/// The player over a walkthrough the generator could only summarise: the summary and the reasons.
fn change_walk_summary(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    in_player(s, ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { summary: true, ..Default::default() }), None));
}

/// The player over the walkthrough with steps that ask for a close look and a rest of two groups (`fixture::walkthrough_look`), on its second step, which does: its
/// strip says "Look closely" and why, the rail marks it and the third, and the scrubber has a dot over each of them. "Next" twice lands on the closing card.
fn change_walk_look(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { look: true, ..Default::default() }), None);
    v.walk.step = 1;
    in_player(s, v);
}

/// The player over `fixture::walkthrough_rich` on its fourth step: two excerpts from two files, each under its own header with a caption, the lines
/// that carry a note lettered A, B and C in column A and the notes listed under their excerpt, and a look of kind "A contract to check" in the strip.
/// The rail says "parse.rs +1" for the step. (Its `also` file and questions are in the data, and not drawn by this player.)
fn change_walk_rich(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }), None);
    v.walk.step = 3;
    in_player(s, v);
}

/// The Read layout (`walk_layout`: read, the default) on `fixture::walkthrough_rich`'s fourth step, for a window 1600 points wide: the title and the prose at
/// their measure, the look-closely callout (a contract), two excerpts from two files each under its header and caption with their notes in a column to the
/// right, "Also in this step" (one file), "Questions to consider" and the footer's "Next" button (the last step: "Next: the rest").
fn change_read(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }), None);
    v.walk.step = 3;
    in_player(s, v);
}

/// [`change_read`] for a narrow window (1000 by 700): the notes are listed under their excerpt and the steps' rail is the dropdown of the strip's "Step n of
/// m", shown open.
fn change_read_narrow(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }), None);
    v.walk.step = 3;
    v.rail.focus = true;
    v.rail.cursor = 3;
    in_player(s, v);
}

/// The page of the rest in the Read layout: the groups of files that need no close reading, with their notes and files, and "Finish review".
fn change_read_rest(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { rich: true, ..Default::default() }), None);
    v.walk.step = 3;
    v.walk.closing = true;
    in_player(s, v);
}

/// The Read layout on `fixture_mermaid::walkthrough` at its step `n` (0 to 4): the narrations hold fenced mermaid blocks.
fn read_diagram(s: &mut Rundr, n: usize) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { mermaid: true, ..Default::default() }), None);
    v.walk.step = n;
    in_player(s, v);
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
        details.description = crate::change::fixture_mermaid::DESCRIPTION.to_owned();
    }
}

/// [`change_read`] in a space whose agent terminal is there (`p1`, on `t1`, running Claude Code): a question pressed on the page is typed into that
/// terminal, not copied. The space's "Tell the agent" is off, as it is by default: a question is the person's own press and does not need it.
fn change_read_agent(s: &mut Rundr) {
    change_read(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["claude"], "title": "rundr", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    screen(s, "p1", "t1", "claude> ");
}

/// The Read layout on a walkthrough that was carried into this range from an earlier head (`fixture::walkthrough_stale`), at its fourth step, for a window 1600
/// points wide: the quiet banner under the header ("Written for 5a9c1e0 · 3 of 5 excerpts still match · 1 new file" and "Rewrite walkthrough"), the steps' rail
/// with the second step struck through and marked outdated, the first excerpt of the page live and the second folded under "This excerpt no longer matches the
/// change" with its disclosure.
fn change_stale_walk(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { stale: true, ..Default::default() }), None);
    v.walk.step = 3;
    in_player(s, v);
}

/// Review with the same walkthrough, part read: the rail has "The rest" under the steps, its first group open on the files it lists (a lockfile and a deleted file,
/// with the marks the file tree gives them).
fn change_rest(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { look: true, reading: fixture::Reading::Partial, ..Default::default() };
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None);
    v.rail.open.insert(0);
    s.changes.insert("sp1".into(), v);
}

/// The player over a walkthrough file named by `RUNDR_WALK_FILE` (a `walkthrough.json`, as the generator wrote it), on the fixture
/// change: only to look at how the layout holds for what a model really wrote. The steps' hunks are not in the fixture's diff, so the
/// code panel shows each excerpt's own text; with no variable, or a file that cannot be read, it is the fixture's own walkthrough.
fn change_walk_file(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None);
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
    use crate::change::{ChangeView, fixture, generate::Gen};
    use rundr_explain::generator::{Phase, Progress};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    v.generation = Gen::simulated(vec![Progress::phase(Phase::Resolve), Progress::phase(Phase::Diff), Progress { phase: Phase::Call, detail: Some("claude".into()), attempt: Some(1) }]);
    in_player(s, v);
}

/// The card of a change that has no walkthrough, saying before a run what will be used: Auto, which chose omp and the model the user's omp default is.
fn change_plan(s: &mut Rundr) {
    use crate::change::plan::{PlanState, WalkPlan};
    use crate::change::{ChangeView, fixture};
    use rundr_explain::generator::Plan;
    use rundr_explain::model::Cli;
    change_space(s, 3);
    in_player(s, ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None));
    let plan = Plan { cli: Cli::Omp, model: Some("anthropic/claude-sonnet-5-5".into()), thinking: None, auto: true, notes: Vec::new() };
    s.walk_plan = WalkPlan::fixed(s.settings.explain_cli, &s.settings.explain_model, PlanState::Ready(plan));
}

/// What a run that could not use its model CLI leaves on the card of a change with no walkthrough: Auto tried omp, whose default model is on a provider with
/// no OAuth login, then claude, which is signed in with an API key. The text is the library's wording for that case (the tests that run the real
/// preflight against fakes hold it), written out here because a scene calls no CLI; the path is made up.
fn change_auth_failed(s: &mut Rundr) {
    use crate::change::generate::{Gen, Last};
    use crate::change::{ChangeView, fixture};
    use rundr_explain::generator::llm::{ModelCliError, Reason};
    use rundr_explain::model::Cli;
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed::default()), None);
    let error = ModelCliError::of(
        Cli::None,
        Reason::NotSubscription,
        "Neither omp nor claude can be used.\nomp \u{b7} anthropic/claude-opus-5-5: omp has no OAuth login for provider anthropic in the agent directory /Users/example/.omp/agent (the default profile) (`omp token anthropic --list` lists no account).\nclaude \u{b7} Anthropic \u{b7} its default model: claude is logged in through \"api_key\", not with a Claude subscription, and the generator never uses an API key.",
    )
    .with_fix("run `omp login anthropic` and sign in with a subscription, not an API key; or run `claude login` and sign in with your Claude subscription, not an API key");
    v.generation = Gen { run: None, last: Some(Last::Failed(error)) };
    in_player(s, v);
}

/// The player over a walkthrough, with the "Replace walkthrough?" dialog the Generate button opens when one exists.
fn change_replace_confirm(s: &mut Rundr) {
    change_walk(s);
    let _ = s.change_generate(false);
}

/// The player with the notice that the worktree has newer commits than the range the view pinned.
fn change_stale(s: &mut Rundr) {
    use crate::change::refresh::Newer;
    change_walk(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.range.newer = Some(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 4 });
    }
}

/// The sidebar's two chip states: `sp1`, a linked worktree with commits its target lacks and no session yet, has the quiet "Review"; `sp2` has
/// the figure of a session part read. Its Change view is closed, so the panes are in front.
fn change_chips(s: &mut Rundr) {
    use crate::change::Chip;
    change_steps_seen(s);
    s.ui.change.clear();
    s.changes.clear();
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
    s.change_chips.insert("sp1".into(), Chip { look: 0, session: Some(false), figure: None });
}

/// The Change view of a real worktree, named by `RUNDR_CHANGE_REPO`, read by the real loader (git, and a session under `$RUNDR_HOME`): the
/// one scene that needs git, because generating reads the repository. Generating takes its `claude` from `RUNDR_TEST_CLAUDE_DIR`
/// (see `change::generate`). The view opens in Walkthrough mode.
fn change_git(s: &mut Rundr) {
    use crate::change::ChangeView;
    change_space(s, 3);
    let Some(repo) = std::env::var_os("RUNDR_CHANGE_REPO").map(std::path::PathBuf::from) else {
        eprintln!("change-git: RUNDR_CHANGE_REPO names the worktree to read");
        return;
    };
    if let Some(space) = s.model.space_mut("sp1") {
        space.folder = repo.to_string_lossy().into_owned();
    }
    let view = match crate::change::load(&repo, &explain_root()) {
        Ok(loaded) => {
            if let Some(info) = s.model.folder_info.get_mut("t1") {
                info.ahead = loaded.change.commits.len() as u32;
            }
            ChangeView::ready(1, loaded, None)
        }
        Err(message) => {
            let mut v = ChangeView::new(1);
            v.fail(message);
            v
        }
    };
    in_player(s, view);
}

/// Nothing ahead of `origin/main`.
fn change_empty(s: &mut Rundr) {
    use crate::change::{ChangeView, Loaded, fixture};
    change_space(s, 0);
    let mut change = fixture::change();
    change.commits.clear();
    change.head = change.base.clone();
    change.title = change.label.clone();
    let index = rundr_explain::diff::parse("", &[], &change.base, &change.head);
    let loaded = Loaded { change, patch: String::new(), index, blobs: crate::change::blobs::Blobs::fixed(Vec::new()), session: None, warning: None, extra: Default::default() };
    s.changes.insert("sp1".into(), ChangeView::ready(1, loaded, None));
}

/// The change is still being read.
fn change_loading(s: &mut Rundr) {
    change_space(s, 3);
    s.changes.insert("sp1".into(), crate::change::ChangeView::new(1));
}

/// The first hunk of `parse.rs` selected on its last two changed lines (the removed and the added `Some(Header …)`), the cursor on the
/// last of them. A view's rows are built, so the selection is only a range of that hunk's lines.
fn select_two_lines(v: &mut crate::change::ChangeView) {
    use crate::change::{rows::Row, select::Selection};
    v.selection = Some(Selection { f: 0, h: 0, anchor: 7, head: 8 });
    if let Some(at) = v.rows.iter().position(|r| *r == (Row::Line { f: 0, h: 0, i: 8 })) {
        v.cursor = at;
    }
}

/// Two saved notes, one on a line of the first hunk and one on three lines of the second, and a selection of two lines in the first
/// (what the next note will be written on), with the walkthrough's rail (its first step shows the first note). Part of the change is
/// read, so the seen marks show beside the notes' marks.
fn change_notes(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { walkthrough: true, reading: fixture::Reading::Partial, notes: true, ..Default::default() };
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None);
    select_two_lines(&mut v);
    s.changes.insert("sp1".into(), v);
}

/// The composer open under a selection of two lines, with a note being typed in it.
fn change_compose(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture, note::Target};
    change_space(s, 3);
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None);
    select_two_lines(&mut v);
    v.compose_open(Target::Lines { f: 0, h: 0, start: 7, end: 8 }, None);
    s.changes.insert("sp1".into(), v);
    s.change_note_edit = rune::TextEdit::new("The header now carries the section git prints after the second @@.\nDoes anything else read `Header` by its four fields?");
    s.change_note_edit.focused = true;
}

/// The closing summary of a change that is part way read: the first hunk of `parse.rs` marked (reviewed), one line of its second
/// seen by scrolling (scrolled past), and `fold.rs` untouched (pending), with the two notes.
fn change_summary(s: &mut Rundr) {
    use crate::change::{ChangeView, Panel, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None);
    v.panel = Panel::Summary { active: 0 };
    s.changes.insert("sp1".into(), v);
}

/// [`change_summary`] over the walkthrough that marks steps for a close look (`fixture::walkthrough_look`: the second step, over the header's new field, and the
/// third, over unchanged lines): the first hunk of `parse.rs` is marked, so the second step is read and the third is not, and the summary lists both under
/// "Look closely", the one still to read first.
fn change_summary_look(s: &mut Rundr) {
    use crate::change::{ChangeView, Panel, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { look: true, reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None);
    v.panel = Panel::Summary { active: 0 };
    s.changes.insert("sp1".into(), v);
}

/// [`change_summary_look`] over `fixture::walkthrough_rich`: the closing summary also lists the fourth step, which has two excerpts and three notes, and the export
/// (`notes-export-rich.md`) names both of its excerpts' lines and its lettered notes.
fn change_summary_rich(s: &mut Rundr) {
    use crate::change::{ChangeView, Panel, fixture};
    change_space(s, 3);
    let seed = fixture::Seed { rich: true, reading: fixture::Reading::Marked, notes: true, ..Default::default() };
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), seed), None);
    v.panel = Panel::Summary { active: 0 };
    s.changes.insert("sp1".into(), v);
}

/// The same change, part read and with two notes and a selection, in each of the three change styles.
fn styled(s: &mut Rundr, style: crate::settings::ChangeStyle) {
    change_notes(s);
    s.settings.change_style = style;
}

fn change_fill(s: &mut Rundr) {
    styled(s, crate::settings::ChangeStyle::Fill);
}

fn change_bars(s: &mut Rundr) {
    styled(s, crate::settings::ChangeStyle::Bars);
}

fn change_classic(s: &mut Rundr) {
    styled(s, crate::settings::ChangeStyle::Classic);
}

/// Review with a selection of two lines and the prompt that asks the agent about them open, a question typed in it. The second tab (`tests`, `p2` on
/// `t2`) runs Claude Code, so Enter types the question into it (nothing reaches a core here: the terminal is only a name) and the toast's "Show
/// terminal" selects that tab.
fn change_ask(s: &mut Rundr) {
    use crate::change::{ChangeView, ask::Ask, fixture, rows::Row, select::Selection};
    change_space(s, 3);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["claude"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
        ]),
    );
    let mut v = ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None);
    v.selection = Some(Selection { f: 0, h: 0, anchor: 4, head: 5 });
    if let Some(at) = v.rows.iter().position(|r| *r == (Row::Line { f: 0, h: 0, i: 5 })) {
        v.cursor = at;
    }
    v.ask = v.ask_review().ok().map(Ask::Prompt);
    s.changes.insert("sp1".into(), v);
    s.change_ask_edit = rune::TextEdit::new("Why is the section trimmed here and not where it is read?");
    s.change_ask_edit.focused = true;
}

/// Review with a question waiting for an agent to go to: the space has two (Claude Code on `t1`, Codex on `t2`), so "Which agent?" is open over it, the most recent
/// first, nothing typed yet.
fn change_ask_agents(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture};
    change_space(s, 3);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["claude"], "title": "rundr", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
            { "address": "t2", "argv": ["codex"], "title": "herdr-core", "state": "live", "status": { "state": "idle", "app": "codex" } },
        ]),
    );
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&explain_root(), fixture::Seed { reading: fixture::Reading::Partial, ..Default::default() }), None));
    s.ask_the_agent("sp1", "[rundr] src/review/parse.rs:10-11 (new side, all changes): Why is the section trimmed here?".to_owned(), true, &mut rune::Tx::default());
}

/// The preview of sending a review (a golden at 1280x800): Review with the Change view's dialog open over it: "Send 5 comments to !565?", the request's
/// title and target, "As weskor on gitlab.com", the five comments as they will be posted (a line, a selection, a removed line, a whole hunk, and a note
/// whose hunk is gone, which goes as a comment on the request with its place quoted) and, under "Not sent", an empty note and a note that was sent and
/// edited since ("Send again"), with a line for the one that was sent and is as it was. The request is fixed data and the send is
/// [`crate::change::send::scene_post`]: a scene calls no forge, and a script can press the buttons (`RUNDR_SEND_OUTCOME` says how it ends). The session's
/// notes are the scene's own (`fixture::send_notes`).
fn change_send_review(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture, fixture_overview};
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
    s.changes.insert("sp1".into(), ChangeView::ready(1, fixture::loaded(&root, seed), None));
    found(s, "sp1", request(Forge::Gitlab, fixture_overview::NUMBER, fixture_overview::TITLE, "acme/rundr", Checks::Passing, Review::Pending, "develop"));
    let mut details = fixture_overview::details(now);
    details.head_sha = Some(fixture::HEAD.to_owned());
    details.diff_refs = Some(DiffRefs { base_sha: fixture::BASE.to_owned(), start_sha: fixture::BASE.to_owned(), head_sha: fixture::HEAD.to_owned() });
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(crate::requests::Fetch::Ready, Some(details)));
    s.requests.know_viewer("gitlab.com", "weskor");
    let _ = s.change_send_open();
}

// ---- the `next` Changes view (`change::next`): each is a classic scene drawn by it ------------------------------------------------------------

/// A classic Change scene, drawn by the `next` view: the window's setting says so (a scene never writes `settings.json`) and every view's rows are made
/// the way `next` has them.
fn next_of(s: &mut Rundr, classic: fn(&mut Rundr)) {
    classic(s);
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
}

/// `change-review`: four files, the first with two hunks and a run between them, a second file, a lock file and a deleted one (the last two folded).
fn next_review(s: &mut Rundr) {
    next_of(s, change_review);
}

/// The split layout: the whitespace-free fixture of `change-split`.
fn next_review_split(s: &mut Rundr) {
    next_of(s, change_split);
}

/// Two saved notes and a selection of two lines, part of the change read (the seen bars are dimmer).
fn next_notes(s: &mut Rundr) {
    next_of(s, change_notes);
}

/// The composer open under the two selected lines, a note being typed.
fn next_compose(s: &mut Rundr) {
    next_of(s, change_compose);
}

/// A request's discussion: threads under their lines, one with replies, one resolved and folded.
fn next_thread(s: &mut Rundr) {
    next_of(s, change_discussion);
}

/// The same in the split layout.
fn next_thread_split(s: &mut Rundr) {
    next_of(s, change_discussion_split);
}

/// The `⋯` menu open.
fn next_menu(s: &mut Rundr) {
    next_of(s, change_review);
    crate::change::next::menu::open_in_scene(s);
}

/// The notes of the change as a popover under the toolbar.
fn next_notes_pop(s: &mut Rundr) {
    next_of(s, change_notes);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.selection = None;
        v.panel = crate::change::Panel::Notes { active: 0 };
    }
}

/// The whitespace fixture with two files viewed, for the tree's check marks and the files' headers.
fn next_ticks(s: &mut Rundr) {
    next_of(s, change_ticks);
}

/// The Overview under the new header (classic content).
fn next_overview(s: &mut Rundr) {
    next_of(s, change_overview);
}

/// Overview states, under the new header: all checks passing, "Tell the agent" on, a branch with no request, caveats, the discussion and the by-kind breakdown.
fn next_overview_passing(s: &mut Rundr) {
    next_of(s, change_overview_passing);
}
fn next_overview_tell(s: &mut Rundr) {
    next_of(s, change_overview_tell);
}
fn next_overview_none(s: &mut Rundr) {
    next_of(s, change_overview_none);
}
fn next_overview_caveats(s: &mut Rundr) {
    next_of(s, change_caveats_overview);
}
fn next_overview_discussion(s: &mut Rundr) {
    next_of(s, change_discussion_overview);
}
fn next_overview_kinds(s: &mut Rundr) {
    next_of(s, change_kinds);
}

/// Three commits read as All changes (`space c` opens the source picker), the uncommitted changes as the source, a file of every kind in the tree (the funnel
/// narrows it), a request aimed at another branch, the walkthrough older than the change, the sidebar chips.
fn next_commits(s: &mut Rundr) {
    next_of(s, change_commits);
}
fn next_uncommitted(s: &mut Rundr) {
    next_of(s, change_uncommitted);
}
fn next_kinds(s: &mut Rundr) {
    next_of(s, change_kinds);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.mode = crate::change::Mode::Review;
    }
}
fn next_request(s: &mut Rundr) {
    next_of(s, change_request);
}
fn next_stale(s: &mut Rundr) {
    next_of(s, change_stale);
}
fn next_tree_menu(s: &mut Rundr) {
    next_kinds(s);
    crate::change::next::tree::open_in_scene(s);
}

/// A change that could not be read: its card says why and has "Try again".
fn next_failed(s: &mut Rundr) {
    change_loading(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.fail("fatal: bad object 7f3c2a1 (the repository is being repacked)".to_owned());
    }
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
}

/// A space on another machine, where there is no repository to read.
fn next_remote(s: &mut Rundr) {
    change_review(s);
    if let Some(space) = s.model.space_mut("sp1") {
        space.machine = Some("vps".into());
    }
    s.changes.clear();
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
}

/// Toasts: three at once, one with an action, as the stack shows them at the window's lower right.
fn next_toasts(s: &mut Rundr) {
    next_of(s, change_review);
    s.toast("Notes exported", "Nine notes were written to .rundr/review-notes.md", false, None);
    s.toast("Could not save coverage", "The coverage file is read-only. Reading carries on; nothing is saved until it is fixed.", true, None);
    s.toast("Search", "No match for \u{201c}fold_all\u{201d}", false, None);
    let mut tx = rune::Tx::default();
    s.pump_toasts(&mut tx);
}

/// The player under the new header (classic content).
fn next_walk(s: &mut Rundr) {
    next_of(s, change_walk);
}

/// A change with nothing in it.
fn next_empty(s: &mut Rundr) {
    next_of(s, change_empty);
}

/// A change that is still being read.
fn next_loading(s: &mut Rundr) {
    next_of(s, change_loading);
}

/// Whitespace-only changes hidden (the `change-spaces-hidden` fixture): pairs drawn once as unchanged lines, a hunk of nothing else as one row, and the
/// figure's caveat mark.
fn next_spaces(s: &mut Rundr) {
    next_of(s, change_spaces_hidden);
}

/// Test files hidden (the `change-tests-hidden` fixture): not in the diff or the tree; the toolbar says how many, and that they are counted all the same.
fn next_tests_hidden(s: &mut Rundr) {
    next_of(s, change_tests_hidden);
}

/// The file jump (`space f`) over Review, "rev" typed: the files of `src/review/` first (this change's own, parse.rs and fold.rs, with their `+N −M`), then mod.rs.
fn next_file_picker(s: &mut Rundr) {
    next_of(s, change_review);
    s.run("change.files", serde_json::Value::Null, &mut rune::Tx::default());
    s.next_files.search = rune::TextEdit::new("rev");
    s.next_files.search.focused = true;
}

/// `parse.rs` open as a whole file, the cursor on line 10 (one this change added: the diff's bar and tint are on its added lines).
fn next_buffer(s: &mut Rundr) {
    next_of(s, change_review);
    s.change_open_file("src/review/parse.rs", Some(10), &mut rune::Tx::default());
}

/// The repository search done for "Header": the results grouped by file, the first hit lit.
fn next_grep(s: &mut Rundr) {
    next_of(s, change_review);
    let mut tx = rune::Tx::default();
    s.run("change.grep", serde_json::Value::Null, &mut tx);
    s.change_grep_edit = rune::TextEdit::new("Header");
    s.change_grep_edit.focused = true;
    s.change_grep_edited();
    s.change_grep_key(&rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() }, &mut tx);
}

/// A file of each kind that has no lines: an image, a file moved unchanged, one too large to read, beside a file whose first hunk starts on line 1.
fn next_files(s: &mut Rundr) {
    use crate::change::{ChangeView, fixture_commits};
    change_space(s, 1);
    let mut v = ChangeView::new(1);
    v.fill(fixture_commits::loaded_files(&explain_root()), None);
    s.changes.insert("sp1".into(), v);
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
}

/// The step `n` of the front view, as a manual arrival at it: what the scenes below start on.
fn next_step(s: &mut Rundr, n: usize) {
    if let Some(v) = s.changes.get_mut("sp1") {
        v.walk.step = n;
    }
}

/// Read on `fixture::walkthrough_rich`'s fourth step: the title and the prose, a look-closely callout, two excerpts from two files drawn by the code view, with their
/// captions and the walkthrough's notes under their lines, "Also in this step", "Questions to consider" and "The rest \u{2192}".
fn next_read(s: &mut Rundr) {
    next_of(s, change_read);
}

/// Read on the first step: the step list at the left, the page, one excerpt.
fn next_read_first(s: &mut Rundr) {
    next_of(s, change_read);
    next_step(s, 0);
}

/// Read on a step that asks for a close look.
fn next_read_look(s: &mut Rundr) {
    next_of(s, change_read);
    next_step(s, 1);
}

/// Read with the Map open.
fn next_read_map(s: &mut Rundr) {
    next_of(s, change_read);
    next_step(s, 1);
    s.settings.walk_map = true;
}

/// The `change-read-diagram*` scenes under the new header, and the Overview's.
fn next_read_diagram(s: &mut Rundr) {
    next_of(s, change_read_diagram);
}
fn next_read_diagram_wide(s: &mut Rundr) {
    next_of(s, change_read_diagram_wide);
}
fn next_read_diagram_bad(s: &mut Rundr) {
    next_of(s, change_read_diagram_bad);
}
fn next_read_diagram_cap(s: &mut Rundr) {
    next_of(s, change_read_diagram_cap);
}
fn next_read_diagram_many(s: &mut Rundr) {
    next_of(s, change_read_diagram_many);
}
fn next_overview_diagram(s: &mut Rundr) {
    next_of(s, change_overview_diagram);
}

/// The page of the rest.
fn next_read_rest(s: &mut Rundr) {
    next_of(s, change_read_rest);
}

/// Read in a card under 900: the step list is the `Step n of m` button, shown open.
fn next_read_narrow(s: &mut Rundr) {
    next_of(s, change_read_narrow);
}

/// Play on the rich walkthrough's fourth step: two excerpts in the code pane, with their notes.
fn next_walk_rich(s: &mut Rundr) {
    next_of(s, change_walk_rich);
}

/// No walkthrough yet: what will be used, and the one filled button.
fn next_walk_none(s: &mut Rundr) {
    next_of(s, change_plan);
}

/// A walkthrough being written over a change that has none.
fn next_walk_generating(s: &mut Rundr) {
    next_of(s, change_generating);
}

/// A walkthrough being written again over one that exists: its steps stay, the header has the ring and the list's Cancel.
fn next_walk_regenerating(s: &mut Rundr) {
    use crate::change::generate::Gen;
    use rundr_explain::generator::{Phase, Progress};
    next_of(s, change_read);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.walk.step = 0;
        v.generation = Gen::simulated(vec![Progress::phase(Phase::Resolve), Progress::phase(Phase::Diff), Progress { phase: Phase::Call, detail: Some("claude".into()), attempt: Some(1) }]);
    }
}

/// A run that could not use its model.
fn next_walk_failed(s: &mut Rundr) {
    next_of(s, change_auth_failed);
}

/// The generator could only write a summary.
fn next_walk_summary(s: &mut Rundr) {
    next_of(s, change_walk_summary);
}

/// A walkthrough written for another head: the 32 pt row at the top of the step list.
fn next_walk_stale(s: &mut Rundr) {
    next_of(s, change_stale_walk);
}

/// A walkthrough written with the repository's own instructions, in Read.
fn next_walk_instructions(s: &mut Rundr) {
    next_of(s, change_instructions);
    s.settings.walk_layout = Settings::default().walk_layout;
}

/// The summary of a part-read change with two notes: three rows on one card and the notes as a link.
fn next_summary(s: &mut Rundr) {
    next_of(s, change_summary);
}

/// The summary of the same change with a walkthrough that asks for a close look at two steps: a fourth row.
fn next_summary_look(s: &mut Rundr) {
    next_of(s, change_summary_look);
}

/// The preview of sending a review: the Large dialog over Review.
fn next_send(s: &mut Rundr) {
    next_of(s, change_send_review);
}

/// "Replace walkthrough?" over the player (the setting is `next` before the dialog is asked for: it names what it does in that view's words).
fn next_confirm(s: &mut Rundr) {
    change_walk(s);
    s.settings.changes_ui = crate::settings::ChangesUi::Next;
    s.next_apply();
    let _ = s.change_generate(false);
}

/// "Ask the agent" over Review, a question typed.
fn next_ask(s: &mut Rundr) {
    next_of(s, change_ask);
}

/// "Which agent?": the question was asked in a space that has two agents in the tab in front (Claude Code and omp), the one used last first.
fn next_agents(s: &mut Rundr) {
    use crate::change::ask::Ask;
    use crate::requests::ask::{Agent, Pending};
    next_of(s, change_ask);
    let agent = |n: usize, name: &str, icon: &str, tab: &str| Agent { key: format!("pane{n}"), address: format!("t{n}"), name: name.to_owned(), icon: Some(icon.to_owned()), tint: false, tab: format!("tab{n}"), tab_title: tab.to_owned(), attached: true };
    if let Some(v) = s.changes.get_mut("sp1") {
        v.ask = Some(Ask::Pick(Pending { text: "[rundr] src/review/parse.rs:10-11 (new side, all changes): Why is the section trimmed here?".to_owned(), question: true, agents: vec![agent(2, "Claude Code", "claude", "herdr-core"), agent(3, "omp", "omp", "docs")], active: 0 }));
    }
}

/// The walkthrough instructions dialog, open on the repository's own text.
fn next_instructions_dialog(s: &mut Rundr) {
    next_of(s, change_instructions);
    let _ = s.open_instructions(Some("sp1".to_owned()), &mut rune::Tx::default());
}

/// The walkthrough instructions dialog over the classic Changes view.
fn change_instructions_dialog(s: &mut Rundr) {
    change_instructions(s);
    let _ = s.open_instructions(Some("sp1".to_owned()), &mut rune::Tx::default());
}

#[cfg(test)]
mod seam_tests {
    use super::seam_from;
    use crate::change::{dwell, generate, walk};

    /// An environment where every seam is set to something that would change what the app does.
    fn set(name: &str) -> Option<String> {
        Some(if name == "RUNDR_TEST_CLAUDE_DIR" { "/tmp/fake-claude-dir" } else { "0" }.to_owned())
    }

    #[test]
    fn review_5_6_a_normal_launch_ignores_every_test_seam_and_a_scene_or_a_test_reads_them() {
        for name in [generate::CLAUDE_DIR_VAR, "RUNDR_EXPLAIN_DWELL_LINE_MS", "RUNDR_EXPLAIN_DWELL_STEP_MS", "RUNDR_EXPLAIN_WPM"] {
            assert_eq!(seam_from(false, set, name), None, "{name} in a normal launch");
            assert!(seam_from(true, set, name).is_some(), "{name} in a scene or a test");
        }
        let closed = |name: &str| seam_from(false, set, name);
        let open = |name: &str| seam_from(true, set, name);
        assert_eq!(generate::env_from(closed(generate::CLAUDE_DIR_VAR)), None);
        assert!(generate::env_from(open(generate::CLAUDE_DIR_VAR)).is_some());
        assert_eq!(dwell::secs_from(closed("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref()), dwell::LINE, "a dwell of 0 does not count in a normal launch");
        assert_eq!(dwell::secs_from(open("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref()), 0.0);
        assert_eq!(walk::dwell_from(closed("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref()), walk::STEP_DWELL);
        assert_eq!(walk::dwell_from(open("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref()), 0.0);
        assert_eq!(walk::wpm_from(open("RUNDR_EXPLAIN_WPM").as_deref()), walk::BASE_WPM, "0 is not a speed");
        assert_eq!(walk::wpm_from(closed("RUNDR_EXPLAIN_WPM").as_deref()), walk::BASE_WPM);
    }
}

