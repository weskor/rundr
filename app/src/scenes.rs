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

pub const SCENES: &[Scene] = &[
    ("empty", empty),
    ("pane", pane),
    ("split", split),
    ("palette", palette),
    ("toast", toast),
    ("toasts", toasts),
    ("needs-you", needs_you),
    ("confirm", confirm),
    ("peek", peek),
    ("rail", rail),
    ("avatars", avatars),
    ("names", names),
    ("trees", trees),
    ("sidebar", sidebar),
    ("sidebar-local", sidebar_local),
];

/// Whether this run was asked for a scene: the window then starts from it, not from a core.
pub fn requested() -> bool {
    std::env::args().any(|a| a == "--scene")
}

/// What every scene starts from: running, with the shipped keys and settings and an empty
/// layout the core has delivered.
fn base(s: &mut Rundr) {
    s.phase = Phase::Running;
    // The mono font the app ships, so a render never depends on the machine's fonts.
    // `RUNDR_TERM_SMOOTHING=auto|on|off` renders the terminals' text with that smoothing: a scene ignores settings.json, so
    // this is the one way to draw it both ways headless.
    let smoothing = std::env::var("RUNDR_TERM_SMOOTHING").ok().and_then(|v| crate::settings::TextSmoothing::parse(&v)).unwrap_or_default();
    s.settings = Settings { font: crate::theme::SHIPPED_MONO.into(), terminal_smoothing: smoothing, ..Settings::default() };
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

/// What git said of the folder of terminal `address`: the checkout `top` of the repository whose main checkout is `main`, on `branch`.
fn repo(s: &mut Rundr, address: &str, top: &str, main: &str, branch: &str) {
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
