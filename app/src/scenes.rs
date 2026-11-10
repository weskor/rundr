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

type Scene = (&'static str, fn(&mut Rundr));

pub const SCENES: &[Scene] =
    &[("empty", empty), ("pane", pane), ("split", split), ("palette", palette), ("toast", toast), ("toasts", toasts), ("needs-you", needs_you), ("confirm", confirm), ("peek", peek)];

/// Whether this run was asked for a scene: the window then starts from it, not from a core.
pub fn requested() -> bool {
    std::env::args().any(|a| a == "--scene")
}

/// What every scene starts from: running, with the shipped keys and settings and an empty
/// layout the core has delivered.
fn base(s: &mut Rundr) {
    s.phase = Phase::Running;
    // The mono font the app ships, so a render never depends on the machine's fonts.
    s.settings = Settings { font: crate::theme::SHIPPED_MONO.into(), ..Settings::default() };
    s.keymap = Keymap::defaults();
    s.keys_problems.clear();
    s.ui = Ui::default();
    s.tracker = Default::default();
    if let Some(local) = s.documents.get_mut("") {
        local.available = true;
    }
}

/// What the core lists: its terminals, as `terminal.list` shapes them.
fn listing(s: &mut Rundr, terminals: serde_json::Value) {
    s.live = crate::core_sync::shape_listing(&json!({ "terminals": terminals }));
    *s.live_addresses.borrow_mut() = s.live.keys().cloned().collect();
}

/// A terminal on screen for `pane`, showing `screen` (plain bytes written from the top, so it
/// reads the same at any size).
fn screen(s: &mut Rundr, pane: &str, address: &str, bytes: &str) {
    let term = Terminal::new(crate::theme::terminal_config(&s.settings, s.dark()));
    term.write(bytes.as_bytes());
    let slot = TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() };
    s.terms.insert(pane.to_owned(), slot);
}

/// Gives the terminal of `pane` the keyboard.
fn focus(s: &mut Rundr, pane: &str) {
    s.focused_key = Some(pane.to_owned());
    if let Some(slot) = s.terms.get(pane) {
        slot.term.set_focused(true);
    }
}

fn repo(s: &mut Rundr, address: &str, top: &str, branch: &str) {
    s.model.folder_info.insert(address.to_owned(), FolderInfo { top: top.to_owned(), branch: Some(branch.to_owned()) });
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
    repo(s, "t1", "/work/rundr", "design-system-kit");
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
    repo(s, "t1", "/work/rundr", "design-system-kit");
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
    repo(s, "t1", "/work/rundr", "design-system-kit");
    repo(s, "t2", "/work/herdr-core", "attach-credits");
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

fn peek(s: &mut Rundr) {
    waiting(s);
    screen(s, "peek:t4", "t4", "\x1b[1m$ cargo test\x1b[0m\r\n   Compiling rundr v0.0.0\r\n    Finished `test` profile in 4.2s\r\n\r\nrunning 38 tests\r\ntest agents::arrange ... \x1b[32mok\x1b[0m\r\ntest keys::defaults ... \x1b[32mok\x1b[0m\r\n");
    s.open_overlay(Overlay::Peek { address: "t4".into() });
}
