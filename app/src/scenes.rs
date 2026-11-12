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
use rundr_lead::{Agent, Approval, Checks, Review, ReviewState, WorkItem};
use rune_kit::diff::FileDiff;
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
    ("review", review),
    ("board", board),
    ("project", project),
    ("projects", projects),
    ("rail", rail),
    ("avatars", avatars),
    ("names", names),
    ("trees", trees),
    ("board-one", board_one),
    ("board-many", board_many),
    ("review-item", |s| review_item(s, Variant::Unified)),
    ("review-item-split", |s| review_item(s, Variant::Split)),
    ("review-item-note", |s| review_item(s, Variant::Note)),
    ("review-item-norequest", |s| review_item(s, Variant::NoRequest)),
    ("review-item-error", |s| review_item(s, Variant::FetchError)),
    ("review-item-empty", |s| review_item(s, Variant::Empty)),
    ("review-item-missing", |s| review_item(s, Variant::Missing)),
    ("review-item-files", |s| review_item(s, Variant::ManyFiles)),
    ("review-item-huge", |s| review_item(s, Variant::Huge)),
    ("memory", memory),
    ("project-settings", project_settings),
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

fn repo(s: &mut Rundr, address: &str, top: &str, main: &str, branch: &str) {
    s.model.folder_info.insert(address.to_owned(), FolderInfo { top: top.to_owned(), branch: Some(branch.to_owned()), main: main.to_owned(), id: format!("{main}/.git") });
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

/// A work item of `repo` on `branch`, its worker at `terminal`.
fn work(id: &str, repo: &str, branch: &str, terminal: &str) -> WorkItem {
    let n = id.trim_start_matches('w');
    WorkItem {
        id: id.into(),
        repo: format!("/work/{repo}").into(),
        repo_name: repo.into(),
        branch: branch.into(),
        base: Some("origin/main".into()),
        worktree: format!("/work/{repo}-wt-{n}").into(),
        task: String::new(),
        agent: Agent::Claude,
        project: format!("/work/{repo}/.git"),
        terminal: terminal.into(),
        space: format!("sp{terminal}"),
        tab: format!("tb{terminal}"),
        parent: Some(if repo == "rundr" { "t10" } else { "t20" }.into()),
        origin: Some(format!("git@github.com:acme/{repo}.git")),
        forge: Some(rundr_lead::Forge::Github),
        created: 0,
        done: None,
    }
}

/// What a forge said of a request: its state, number, title, checks (passed, failed, running) and unresolved threads.
fn request(state: ReviewState, number: u64, title: &str, checks: (u32, u32, u32), unresolved: u32, approval: Approval) -> Review {
    Review {
        state,
        number: Some(number),
        title: title.into(),
        url: format!("https://github.com/acme/app/pull/{number}"),
        draft: state == ReviewState::Draft,
        unresolved,
        checks: Checks::from_counts(checks.0, checks.1, checks.2),
        approval,
        approved_by: Vec::new(),
        mergeable: if state == ReviewState::Ready { rundr_lead::Mergeable::Yes } else { rundr_lead::Mergeable::Unknown },
        target: "main".into(),
        head: format!("{number:040x}"),
    }
}

/// Two projects, rundr and herdr-core, and work in every state (the board's columns), one item with a fetch
/// error; no forge, no `work.json`. rundr's lead works (a worker has a sub-agent), herdr-core's agent has ended: its
/// lead terminal shows a shell, so it reads not running. Beside them an unregistered worktree opened by hand
/// and a space outside any repository (Other).
fn lead_work(s: &mut Rundr) {
    base(s);
    let lead = |t: &str, project: &str, state: Option<&str>| {
        let labels = json!({ "herdr.space": format!("sp{t}"), "herdr.tab": format!("tb{t}"), "rundr.role": "lead", "rundr.project": format!("/work/{project}/.git") });
        match state {
            Some(w) => json!({ "address": t, "argv": ["claude"], "title": "Lead", "state": "live", "status": { "state": w, "app": "claude-code" }, "labels": labels }),
            None => json!({ "address": t, "argv": ["/bin/zsh"], "title": "Lead", "state": "live", "labels": labels }),
        }
    };
    let worker = |t: &str, title: &str, parent: &str, w: &str, id: &str, project: &str| {
        json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "parent": parent, "status": { "state": w, "app": "claude-code" },
                "labels": { "herdr.space": format!("sp{t}"), "herdr.tab": format!("tb{t}"), "rundr.work": id, "rundr.project": format!("/work/{project}/.git") } })
    };
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
            lead("t10", "rundr", Some("working")),
            lead("t20", "herdr-core", None),
            worker("t11", "Fix the login redirect", "t10", "working", "w1", "rundr"),
            worker("t13", "Fix palette scoring", "t10", "idle", "w3", "rundr"),
            worker("t12", "Rate limit the export endpoint", "t20", "blocked", "w2", "herdr-core"),
            { "address": "t14", "name": "reviewer", "argv": ["claude"], "title": "Review the redirect", "state": "live", "parent": "t11", "status": { "state": "working", "app": "claude-code" } },
            { "address": "t30", "argv": ["claude"], "title": "Term fonts", "state": "live", "status": { "state": "idle", "app": "claude-code" } },
            { "address": "t31", "argv": ["/bin/zsh"], "title": "scratch", "state": "live", "status": "idle" },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab2", "main", "p2", "t2"));
    s.model.add_space("sp10", "Lead \u{b7} rundr", "/home/me/.config/rundr/lead/rundr", Tab::new("tab10", "", "p10", "t10"));
    s.model.add_space("sp20", "Lead \u{b7} herdr-core", "/home/me/.config/rundr/lead/herdr-core", Tab::new("tab20", "", "p20", "t20"));
    s.model.add_space("spt11", "", "/work/rundr-wt-11", Tab::new("tbt11", "", "p11", "t11"));
    s.model.add_space("spt13", "", "/work/rundr-wt-13", Tab::new("tbt13", "", "p13", "t13"));
    s.model.add_space("spt12", "", "/work/herdr-core-wt-12", Tab::new("tbt12", "", "p12", "t12"));
    s.model.add_space("spt30", "", "/work/rundr-wt-hand", Tab::new("tbt30", "", "p30", "t30"));
    s.model.add_space("spt31", "scratch", "/tmp/scratch", Tab::new("tbt31", "", "p31", "t31"));
    s.model.active = Some("sp1".into());
    for (t, w) in [("t10", "working"), ("t11", "working"), ("t13", "idle"), ("t12", "blocked"), ("t14", "working"), ("t30", "idle"), ("t1", "idle"), ("t2", "idle"), ("t31", "idle")] {
        s.model.set_word(t, Some(w.into()), Some("claude-code".into()), true);
    }
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    repo(s, "t2", "/work/herdr-core", "/work/herdr-core", "attach-credits");
    repo(s, "t11", "/work/rundr-wt-11", "/work/rundr", "fix/login-redirect");
    repo(s, "t13", "/work/rundr-wt-13", "/work/rundr", "fix/palette-score");
    repo(s, "t12", "/work/herdr-core-wt-12", "/work/herdr-core", "feat/rate-limits");
    repo(s, "t30", "/work/rundr-wt-hand", "/work/rundr", "spike/term-fonts");
    s.model.folder_info.insert("t31".into(), FolderInfo { top: "/tmp/scratch".into(), branch: None, ..Default::default() });
    screen(s, "p1", "t1", TESTS);
    screen(s, "p2", "t2", TESTS);
    screen(s, "p10", "t10", "\x1b[1mClaude Code\x1b[0m\r\n\r\n\x1b[2m> <rundr review=\"w1\" event=\"comments\">3 unresolved review threads</rundr>\x1b[0m\r\n\r\n\x1b[36m*\x1b[0m rundr review comments w1\r\n\x1b[36m*\x1b[0m hc send t11 \"...\"\r\n\r\n\x1b[33mWorking\u{2026}\x1b[0m ");
    screen(s, "p20", "t20", "$ claude --continue\r\nThe lead's agent ended.\r\n$ ");
    screen(s, "p11", "t11", AGENT_BUSY);
    for p in ["p13", "p12", "p30", "p31"] {
        screen(s, p, &format!("t{}", &p[1..]), TESTS);
    }
    focus(s, "p1");
    use ReviewState::*;
    let rows = [
        (work("w1", "rundr", "fix/login-redirect", "t11"), Some(request(Comments, 214, "Fix the login redirect", (13, 0, 0), 3, Approval::ChangesRequested))),
        (work("w2", "herdr-core", "feat/rate-limits", "t12"), Some(request(ChecksFailing, 88, "Rate limit the export endpoint", (9, 3, 0), 0, Approval::Needed))),
        (work("w3", "rundr", "fix/palette-score", "t13"), Some(request(Ready, 31, "Fix palette scoring", (6, 0, 0), 0, Approval::Approved))),
        (work("w4", "rundr", "docs/lead-readme", "t24"), Some(request(Ready, 32, "Document the lead", (6, 0, 0), 0, Approval::Clear))),
        (work("w5", "rundr", "refactor/sidebar", "t15"), Some(request(InReview, 29, "Extract the sidebar sections", (4, 0, 2), 0, Approval::Needed))),
        (work("w6", "rundr", "feat/review-board", "t16"), Some(request(Draft, 35, "Review board", (2, 0, 0), 0, Approval::Needed))),
        (work("w7", "herdr-core", "chore/bump-deps", "t17"), Some(Review::none())),
        (work("w8", "rundr", "fix/toast-timer", "t18"), Some(request(Merged, 27, "Hold toast timers while hovered", (5, 0, 0), 0, Approval::Approved))),
        (work("w9", "herdr-core", "fix/flaky-attach", "t19"), Some(request(Closed, 19, "Retry the attach test", (3, 1, 0), 0, Approval::Needed))),
        (work("w10", "herdr-core", "feat/attach-credits", "t21"), Some(request(InReview, 22, "Attach credits", (3, 0, 0), 0, Approval::Needed))),
    ];
    for (item, review) in rows {
        let id = item.id.clone();
        let error = (id == "w10").then(|| "`gh` is not logged in to github.com (run `gh auth login`)".to_owned());
        s.lead.tracked.insert(id, crate::lead::Tracked { review, error, fetching: false });
        s.lead.items.push(item);
    }
}

/// The sidebar's tree: two projects' work in every state, each with its lead.
fn review(s: &mut Rundr) {
    lead_work(s);
}

/// The review board over the window: two projects, every state. Ctrl+1 to Ctrl+6 change the work as the
/// forge would: a draft goes into review (1), a request with comments is answered and back in review (2), one in
/// review gets comments (3), a ready one is merged (4), the lead starts a new item (5), one in review is closed (6).
fn board(s: &mut Rundr) {
    lead_work(s);
    let keys = r#"{"global": {"ctrl-1": "scene.review:w6:in-review", "ctrl-2": "scene.review:w1:in-review", "ctrl-3": "scene.review:w5:comments",
        "ctrl-4": "scene.review:w3:merged", "ctrl-5": "scene.work:rundr:feat/new-idea", "ctrl-6": "scene.review:w10:closed"}}"#;
    s.keymap = Keymap::with_overrides(keys).0;
    s.open_overlay(Overlay::Board);
}

/// `scene.review`: the request of work item `id` is now in `state`, as a poll that read it would say.
pub fn set_review(s: &mut Rundr, id: &str, state: &str, tx: &mut rune::Tx) -> Result<serde_json::Value, String> {
    use ReviewState::*;
    let item = s.lead.item(id).ok_or_else(|| format!("no work item {id}"))?.clone();
    let previous = s.lead.review(id).cloned();
    let number = previous.as_ref().and_then(|r| r.number).unwrap_or(100 + id.trim_start_matches('w').parse::<u64>().unwrap_or(0));
    let title = previous.as_ref().map(|r| r.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| format!("Work on {}", item.branch));
    let review = match state {
        "none" => Review::none(),
        "draft" => request(Draft, number, &title, (2, 0, 0), 0, Approval::Needed),
        "in-review" => request(InReview, number, &title, (4, 0, 2), 0, Approval::Needed),
        "comments" => request(Comments, number, &title, (6, 0, 0), 3, Approval::ChangesRequested),
        "failing" => request(ChecksFailing, number, &title, (5, 2, 0), 0, Approval::Needed),
        "ready" => request(Ready, number, &title, (6, 0, 0), 0, Approval::Approved),
        "merged" => request(Merged, number, &title, (6, 0, 0), 0, Approval::Approved),
        "closed" => request(Closed, number, &title, (3, 1, 0), 0, Approval::Needed),
        other => return Err(format!("no state {other}")),
    };
    s.review_arrived(id, Ok(review), tx);
    Ok(json!({ "id": id, "state": state }))
}

/// `scene.work`: the lead of the project whose folder is named `repo` starts a work item on `branch`.
pub fn add_work(s: &mut Rundr, repo: &str, branch: &str, tx: &mut rune::Tx) -> Result<serde_json::Value, String> {
    let next = s.lead.items.iter().filter_map(|i| i.id.trim_start_matches('w').parse::<u64>().ok()).max().unwrap_or(0) + 1;
    let mut item = work(&format!("w{next}"), repo, branch, &format!("t4{next}"));
    item.created = next;
    let mut items = s.lead.items.clone();
    items.push(item);
    s.work_loaded(Ok(items), tx);
    Ok(json!({ "id": format!("w{next}") }))
}

/// One project with its lead working and two work items: the tree with a single header.
fn project(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t10", "argv": ["claude"], "title": "Lead", "state": "live", "status": { "state": "working", "app": "claude-code" },
              "labels": { "herdr.space": "sp10", "herdr.tab": "tb10", "rundr.role": "lead", "rundr.project": "/work/rundr/.git" } },
            { "address": "t11", "argv": ["claude"], "title": "Fix the login redirect", "state": "live", "parent": "t10", "status": { "state": "working", "app": "claude-code" },
              "labels": { "herdr.space": "spt11", "herdr.tab": "tbt11", "rundr.work": "w1", "rundr.project": "/work/rundr/.git" } },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_space("sp10", "Lead \u{b7} rundr", "/home/me/.config/rundr/lead/rundr", Tab::new("tab10", "", "p10", "t10"));
    s.model.add_space("spt11", "", "/work/rundr-wt-11", Tab::new("tbt11", "", "p11", "t11"));
    s.model.active = Some("sp1".into());
    for (t, w) in [("t1", "idle"), ("t10", "working"), ("t11", "working")] {
        s.model.set_word(t, Some(w.into()), Some("claude-code".into()), true);
    }
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    repo(s, "t11", "/work/rundr-wt-11", "/work/rundr", "fix/login-redirect");
    for (p, t) in [("p1", "t1"), ("p10", "t10"), ("p11", "t11")] {
        screen(s, p, t, TESTS);
    }
    focus(s, "p1");
    use ReviewState::*;
    for (item, review) in [
        (work("w1", "rundr", "fix/login-redirect", "t11"), request(Comments, 214, "Fix the login redirect", (13, 0, 0), 3, Approval::ChangesRequested)),
        (work("w2", "rundr", "fix/palette-score", "t12"), request(Ready, 31, "Fix palette scoring", (6, 0, 0), 0, Approval::Approved)),
    ] {
        s.lead.tracked.insert(item.id.clone(), crate::lead::Tracked { review: Some(review), error: None, fetching: false });
        s.lead.items.push(item);
    }
}

/// Four projects with long branch names and names: how the tree reads when it is crowded.
fn projects(s: &mut Rundr) {
    base(s);
    let names = ["rundr", "herdr-core", "customer-portal-frontend", "infra"];
    let mut terminals = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let t = format!("t{}", n + 1);
        terminals.push(json!({ "address": t, "argv": ["/bin/zsh"], "title": name, "state": "live", "status": if n == 1 { json!({ "state": "blocked", "app": "claude-code" }) } else { json!("idle") } }));
        if n < 3 {
            let l = format!("t{}", 10 + n);
            let word = ["working", "idle", "done"][n];
            terminals.push(json!({ "address": l, "argv": ["claude"], "title": "Lead", "state": "live", "status": { "state": word, "app": "claude-code" },
                "labels": { "herdr.space": format!("sp{l}"), "herdr.tab": format!("tb{l}"), "rundr.role": "lead", "rundr.project": format!("/work/{name}/.git") } }));
        }
    }
    // Three of the five work items (customer-portal-frontend's first, rundr's, infra's) have their worktree open as a space, with a worker
    // in it; the other two (herdr-core's, customer-portal-frontend's `fix/a`) are registered with no space open.
    for n in [0, 1, 3] {
        terminals.push(json!({ "address": format!("t2{n}"), "argv": ["claude"], "title": "Worker", "state": "live", "status": "idle" }));
    }
    listing(s, serde_json::Value::Array(terminals));
    for (n, name) in names.iter().enumerate() {
        let t = format!("t{}", n + 1);
        s.model.add_space(&format!("sp{}", n + 1), name, &format!("/work/{name}"), Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &t));
        s.model.set_word(&t, Some(if n == 1 { "blocked" } else { "idle" }.into()), Some("claude-code".into()), true);
        repo(s, &t, &format!("/work/{name}"), &format!("/work/{name}"), "main");
        screen(s, &format!("p{}", n + 1), &t, TESTS);
    }
    s.model.active = Some("sp1".into());
    focus(s, "p1");
    use ReviewState::*;
    let long = ["feature/customer-portal-single-sign-on-with-organisation-switching", "bugfix/very-long-branch-name-that-does-not-fit-in-the-sidebar-at-all", "fix/login-redirect", "chore/rotate-the-staging-database-credentials"];
    for (n, (project, branch)) in [("customer-portal-frontend", long[0]), ("rundr", long[1]), ("herdr-core", long[2]), ("infra", long[3]), ("customer-portal-frontend", "fix/a")].iter().enumerate() {
        let item = work(&format!("w{}", n + 1), project, branch, &format!("t2{n}"));
        let state = [Comments, Ready, ChecksFailing, InReview, Draft][n];
        s.lead.tracked.insert(item.id.clone(), crate::lead::Tracked { review: Some(request(state, 100 + n as u64, "A title", (4, (n == 2) as u32, 0), (n == 0) as u32 * 12, Approval::Needed)), error: None, fetching: false });
        if [0, 1, 3].contains(&n) {
            let t = format!("t2{n}");
            let top = item.worktree.to_string_lossy().into_owned();
            s.model.add_space(&item.space, "", &top, Tab::new(&item.tab, "", &format!("pw2{n}"), &t));
            repo(s, &t, &top, &format!("/work/{project}"), branch);
        }
        s.lead.items.push(item);
    }
    // The first space stays the one on screen (`add_space` makes the newest active).
    s.model.active = Some("sp1".into());
}

/// `projects` with the sidebar folded to its rail.
fn rail(s: &mut Rundr) {
    projects(s);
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

/// How a project gets its name, from a real sidebar with other names: `Payments API` (a space in the main checkout of the folder
/// `payments-api` has that name; its other worktree space has none), `Storefront Toolkit` (only a worktree of its repository is
/// open, and that space has the name), `rundr` (no space has a name: the folder's), two repositories whose spaces are both called
/// `Billing` (told apart by their folders), `infra` and `ledger` (a lead folder and no space: a letter and a hue of their own), and
/// two spaces outside any repository.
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
    // Two projects with a lead folder and nothing open: no space gives them a colour, so each has the hue its repository's id gives it.
    s.lead.folders.push(crate::tree::ProjectRef { id: "/work/infra/.git".into(), name: "infra".into(), repo: "/work/infra".into() });
    s.lead.folders.push(crate::tree::ProjectRef { id: "/work/ledger/.git".into(), name: "ledger".into(), repo: "/work/ledger".into() });
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// Two repositories that are both called `api` (one has a lead that needs you; the other none), one with a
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
            { "address": "t10", "argv": ["claude"], "title": "Lead", "state": "live", "status": { "state": "blocked", "app": "claude-code" },
              "labels": { "herdr.space": "sp10", "herdr.tab": "tb10", "rundr.role": "lead", "rundr.project": "/a/api/.git" } },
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
    s.model.add_space("sp10", "Lead \u{b7} api", "/home/wes/.local/share/rundr/lead/api", Tab::new("tb10", "lead", "p10", "t10"));
    for (t, w) in [("t1", "working"), ("t6", "idle"), ("t5", "blocked"), ("t2", "idle"), ("t3", "working"), ("t10", "blocked")] {
        s.model.set_word(t, Some(w.into()), Some("claude-code".into()), true);
    }
    repo(s, "t1", "/a/api", "/a/api", "main");
    repo(s, "t5", "/a/api", "/a/api", "main");
    repo(s, "t2", "/b/api", "/b/api", "main");
    repo(s, "t3", "/a/api-wt-fix", "/a/api", "fix/retry");
    s.model.folder_info.insert("t4".into(), FolderInfo { top: "/tmp/scratch".into(), branch: None, ..Default::default() });
    for (pane, t) in [("p1", "t1"), ("p6", "t6"), ("p5", "t5"), ("p2", "t2"), ("p3", "t3"), ("p4", "t4"), ("p10", "t10")] {
        screen(s, pane, t, if t == "t5" { AGENT_ASKS } else { AGENT_BUSY });
    }
    s.model.active = Some("sp1".into());
    focus(s, "p1");
}

/// The board with one project: its lane and two items.
fn board_one(s: &mut Rundr) {
    project(s);
    s.open_overlay(Overlay::Board);
}

/// The board crowded: four projects (one with a long name) and thirty items in every state with long branch
/// names, so the lanes stack tall and the surface has to scroll.
fn board_many(s: &mut Rundr) {
    use ReviewState::*;
    base(s);
    let names = ["rundr", "herdr-core", "customer-portal-frontend", "infra"];
    let mut terminals = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let l = format!("t{}", 10 + n);
        let word = ["working", "blocked", "done", "idle"][n];
        terminals.push(json!({ "address": l, "argv": ["claude"], "title": "Lead", "state": "live", "status": { "state": word, "app": "claude-code" },
            "labels": { "herdr.space": format!("sp{l}"), "herdr.tab": format!("tb{l}"), "rundr.role": "lead", "rundr.project": format!("/work/{name}/.git") } }));
    }
    listing(s, serde_json::Value::Array(terminals));
    let branches = [
        "feature/customer-portal-single-sign-on-with-organisation-switching",
        "fix/login-redirect",
        "chore/rotate-the-staging-database-credentials",
        "bugfix/very-long-branch-name-that-does-not-fit-in-the-board-at-all",
        "docs/lead-readme",
        "refactor/sidebar",
        "feat/review-board",
        "fix/flaky-attach",
    ];
    let states = [Comments, InReview, Ready, Draft, ChecksFailing, InReview, Merged, InReview, Closed, Ready, NoRequest, Comments];
    for n in 0..30usize {
        // The first project gets the most; the last the fewest.
        let project = names[[0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 3][n % 13]];
        let mut item = work(&format!("w{}", n + 1), project, &format!("{}-{}", branches[n % branches.len()], n + 1), &format!("t{}", 50 + n));
        item.created = n as u64;
        let state = states[n % states.len()];
        let review = if state == NoRequest { Review::none() } else { request(state, 200 + n as u64, "A request title that is long enough to be cut off", (4, (state == ChecksFailing) as u32, (state == InReview) as u32), (state == Comments) as u32 * 4, Approval::Needed) };
        let error = (n % 11 == 4).then(|| "`gh` is not logged in to github.com (run `gh auth login`)".to_owned());
        s.lead.tracked.insert(item.id.clone(), crate::lead::Tracked { review: Some(review), error, fetching: false });
        s.lead.items.push(item);
    }
    s.open_overlay(Overlay::Board);
}

// ---- the review surface of a work item, the memory view and the project settings dialog ------------------------
//
// All synthetic: the diffs are made from embedded texts, the threads and notes are written here, and nothing runs
// `git`, `gh` or `glab`, meets the core or writes a file.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant {
    Unified,
    Split,
    /// Lines selected and a note written for the worker.
    Note,
    /// The branch has no request yet: the diff is still there.
    NoRequest,
    /// The request could not be read.
    FetchError,
    Empty,
    Missing,
    /// Two hundred changed files: the tree.
    ManyFiles,
    /// Thirty thousand changed lines in one file.
    Huge,
}

const OLD_ROUTER: &str = "use crate::session::Session;

/// Where a login lands after it succeeds.
pub fn landing(session: &Session, requested: Option<&str>) -> String {
    match requested {
        Some(path) => path.to_owned(),
        None => \"/\".to_owned(),
    }
}

pub fn is_safe(path: &str) -> bool {
    path.starts_with('/')
}

pub fn strip_query(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

pub fn describe(session: &Session) -> String {
    format!(\"{} ({})\", session.user, session.id)
}

pub fn is_admin(session: &Session) -> bool {
    session.roles.iter().any(|r| r == \"admin\")
}

pub fn expired(session: &Session, now: u64) -> bool {
    session.expires < now
}

pub fn label(session: &Session) -> &str {
    &session.user
}
";

const NEW_ROUTER: &str = "use crate::session::Session;

/// Where a login lands after it succeeds: the page that asked for it, if it is on this site.
pub fn landing(session: &Session, requested: Option<&str>) -> String {
    match requested.filter(|p| is_safe(p)) {
        Some(path) => strip_query(path).to_owned(),
        None if is_admin(session) => \"/admin\".to_owned(),
        None => \"/\".to_owned(),
    }
}

pub fn is_safe(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with(\"//\")
}

pub fn strip_query(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

pub fn describe(session: &Session) -> String {
    format!(\"{} ({})\", session.user, session.id)
}

pub fn is_admin(session: &Session) -> bool {
    session.roles.iter().any(|r| r == \"admin\")
}

pub fn expired(session: &Session, now: u64) -> bool {
    session.expires <= now
}

pub fn label(session: &Session) -> &str {
    &session.user
}
";

const OLD_TS: &str = "export function redirectTarget(next: string | null): string {\n\treturn next ?? '/'\n}\n";
const NEW_TS: &str = "export function redirectTarget(next: string | null): string {\n\tif (!next || !next.startsWith('/') || next.startsWith('//')) return '/'\n\treturn next\n}\n";
const NEW_DOC: &str = "# Login redirects\n\nA login returns to the page that asked for it, when that page is on this site.\nAnything else lands on `/`.\n";
const OLD_CFG: &str = "[login]\nlegacy_redirect = true\ndelay_ms = 250\n";
const RENAME_AND_BINARY: &str = "diff --git a/web/old_login.css b/web/login.css\nsimilarity index 100%\nrename from web/old_login.css\nrename to web/login.css\ndiff --git a/web/assets/login-hero.png b/web/assets/login-hero.png\nnew file mode 100644\nindex 0000000..4b825dc\nBinary files /dev/null and b/web/assets/login-hero.png differ\n";

/// A thread as GitHub gives one: on `side`, with the text of the line it was written on.
fn thread(path: Option<&str>, line: Option<u32>, side: rundr_lead::ThreadSide, anchor: Option<&str>, outdated: bool, notes: &[(&str, &str)]) -> rundr_lead::Thread {
    rundr_lead::Thread { path: path.map(str::to_owned), line, side, outdated, anchor: anchor.map(str::to_owned), notes: notes.iter().map(|(a, b)| rundr_lead::Note { author: (*a).to_owned(), body: (*b).to_owned() }).collect() }
}

/// Line `n` (1-based) of `text`: what a thread written there has as its anchor.
fn line_of(text: &str, n: usize) -> &str {
    text.lines().nth(n - 1).unwrap_or_default()
}

fn change(path: &str, old: Option<&str>, kind: rundr_lead::diff::Change) -> rundr_lead::diff::Changed {
    rundr_lead::diff::Changed { path: path.to_owned(), old_path: old.map(str::to_owned), change: kind }
}

/// The request's head commit in the scenes (the worktree's, short, is `9f3c2ab`).
const HEAD: &str = "9f3c2ab4d1e8a07b5c63f2d9e0a1b7c84d5e6f30";

/// The scene's compared-with sentence: what a worktree's change is measured against.
fn compared(uncommitted: bool) -> rundr_lead::diff::Compared {
    rundr_lead::diff::Compared { branch: "fix/login-redirect".into(), head: "9f3c2ab".into(), head_full: HEAD.into(), target: "origin/main".into(), source: rundr_lead::diff::Target::Request, merge_base: "41d07e5".into(), uncommitted, edited: uncommitted, stamp: String::new() }
}

fn review_item(s: &mut Rundr, v: Variant) {
    use rundr_lead::diff::Change::{Added, Deleted, Modified, Renamed};
    project(s);
    // The request: comments on the item (w1), as the board and the sidebar have it; the variants change what the forge said.
    match v {
        Variant::NoRequest => {
            s.lead.tracked.insert("w1".into(), crate::lead::Tracked { review: Some(Review::none()), error: None, fetching: false });
        }
        Variant::FetchError => {
            if let Some(t) = s.lead.tracked.get_mut("w1") {
                t.error = Some("`gh` is not logged in to github.com (run `gh auth login`)".into());
            }
        }
        _ => {}
    }
    use rundr_lead::ThreadSide::{New, Old};
    let threads = vec![
        thread(Some("src/auth/router.rs"), Some(8), New, Some(line_of(NEW_ROUTER, 8)), false, &[("ann", "Should this keep the query string? `strip_query` drops `?next=` chains, so a second redirect loses where it came from."), ("bob", "It does on purpose: see the **open redirect** note in `src/docs/login.md`.")]),
        thread(Some("src/auth/router.rs"), Some(17), New, Some(line_of(NEW_ROUTER, 17)), false, &[("ann", "`//evil.example` passes `starts_with('/')`. Is that covered by a test?")]),
        thread(Some("web/login.ts"), Some(3), New, Some(line_of(NEW_TS, 3)), false, &[("carol", "Same rule as the server: please share the check instead of copying it.")]),
        thread(Some("src/auth/session.rs"), Some(42), New, None, true, &[("bob", "This was about the old expiry rule, which changed since.")]),
        // On a deleted line: its number is of the old file.
        thread(Some("src/config/legacy.toml"), Some(2), Old, Some(line_of(OLD_CFG, 2)), false, &[("dan", "Is anything still reading `legacy_redirect`? Deleting it silently changes the default.")]),
        // Written on a line that is not what the worktree has at that number now.
        thread(Some("src/auth/router.rs"), Some(12), New, Some("    let target = next.unwrap_or(\"/\");"), false, &[("ann", "Name this `landing`: it is not the request's target.")]),
    ];
    let summaries = vec![thread(None, None, New, None, false, &[("ann", "Please add a test for the admin landing page too.")])];
    let mut changed = vec![
        change("src/auth/router.rs", None, Modified),
        change("web/login.ts", None, Modified),
        change("src/docs/login.md", None, Added),
        change("src/config/legacy.toml", None, Deleted),
        change("web/login.css", Some("web/old_login.css"), Renamed),
        change("web/assets/login-hero.png", None, Added),
    ];
    let mut diffs: Vec<FileDiff> = vec![
        FileDiff::from_texts("src/auth/router.rs", OLD_ROUTER, NEW_ROUTER),
        FileDiff::from_texts("web/login.ts", OLD_TS, NEW_TS),
        FileDiff::between(None, Some("src/docs/login.md".into()), "", NEW_DOC),
        FileDiff::between(Some("src/config/legacy.toml".into()), None, OLD_CFG, ""),
    ];
    diffs.extend(rune_kit::diff::parse(RENAME_AND_BINARY));
    let mut uncommitted = true;
    match v {
        Variant::ManyFiles => {
            for n in 0..200 {
                let dir = ["src/session", "web/components", "web/pages", "docs", "tests/integration", "crates/core/src", "config", "src/lib"][n % 8];
                let path = format!("{dir}/file_{n:03}.rs");
                diffs.push(FileDiff::from_texts(path.clone(), &format!("fn f{n}() {{}}\n"), &format!("fn f{n}() {{\n    work({n});\n}}\n")));
                changed.push(change(&path, None, Modified));
            }
        }
        Variant::Huge => {
            let old: String = (0..30_000).map(|n| format!("pub const ROW_{n}: u32 = {n};\n")).collect();
            let new: String = (0..30_000).map(|n| if n % 3 == 0 { format!("pub const ROW_{n}: u32 = {};\n", n + 1) } else { format!("pub const ROW_{n}: u32 = {n};\n") }).collect();
            diffs = vec![FileDiff::from_texts("src/tables.rs", &old, &new)];
            changed = vec![change("src/tables.rs", None, Modified)];
        }
        _ => {}
    }
    if v == Variant::Unified || v == Variant::Split || v == Variant::Note {
        uncommitted = true;
    }
    // Ctrl+1 and Ctrl+2: the forge says the request is ready (merge is offered), or has comments again.
    s.keymap = Keymap::with_overrides(r#"{"global": {"ctrl-1": "scene.review:w1:ready", "ctrl-2": "scene.review:w1:comments"}}"#).0;
    s.item_review = crate::item_review::ItemReview::default();
    s.ui.review_split = v == Variant::Split;
    let r = &mut s.item_review;
    r.diff.set_mode(if v == Variant::Split { rune_kit::diff::DiffMode::Split } else { rune_kit::diff::DiffMode::Unified });
    match v {
        Variant::Empty => {
            r.id = "w1".into();
            r.set_threads(HEAD, threads, summaries);
            r.apply_outcome(rundr_lead::diff::Outcome::Empty { compared: compared(false) });
        }
        Variant::Missing => {
            r.id = "w1".into();
            r.set_threads(HEAD, threads, summaries);
            r.apply_outcome(rundr_lead::diff::Outcome::MissingWorktree("/work/rundr-wt-11".into()));
        }
        Variant::NoRequest => {
            r.id = "w1".into();
            r.apply_threads(Ok(None));
            r.compared = Some(compared(uncommitted));
            r.show_parsed(&changed, diffs, true);
            r.phase = crate::item_review::Phase::Ready;
        }
        Variant::FetchError => {
            r.id = "w1".into();
            r.load_synthetic_files("w1", compared(uncommitted), changed, diffs, HEAD, Vec::new(), Vec::new());
            r.threads_phase = crate::item_review::Threads::Failed("`gh` is not logged in to github.com (run `gh auth login`)".into());
        }
        Variant::Huge | Variant::ManyFiles => r.load_synthetic_files("w1", compared(uncommitted), changed, diffs, HEAD, if v == Variant::Huge { Vec::new() } else { threads }, if v == Variant::Huge { Vec::new() } else { summaries }),
        _ => r.load_synthetic_files("w1", compared(uncommitted), changed, diffs, HEAD, threads, summaries),
    }
    if v == Variant::Note {
        // Lines 7 to 9 of the router, selected; a note written.
        let router = s.item_review.diff.file_index("src/auth/router.rs").unwrap_or(0);
        s.item_review.diff.set_selection(Some(rune_kit::diff::LineRange { file: router, start: rune_kit::diff::LineRef::new(rune_kit::diff::Side::New, 7), end: rune_kit::diff::LineRef::new(rune_kit::diff::Side::New, 9) }));
        s.item_review.note = rune::TextEdit::new("Also reject paths that start with a backslash, and add a test for it.");
    }
    s.open_overlay(Overlay::Item);
}

/// The memory view of rundr's lead, with notes that look like a lead's.
fn memory(s: &mut Rundr) {
    project(s);
    let doc = |kind, name: &str, text: Option<&str>, notice: Option<&str>| crate::memory::Doc { kind, name: name.to_owned(), path: format!("/home/me/.config/rundr/lead/rundr/{name}").into(), text: text.map(str::to_owned), notice: notice.map(str::to_owned) };
    use crate::memory::Kind::{Day, Memory, User};
    s.memory = crate::memory::Memory::new("/work/rundr/.git", "rundr", std::path::Path::new("/home/me/.config/rundr/lead/rundr"));
    s.memory.set(vec![
        doc(Memory, "MEMORY.md", Some("# rundr\n\n## How to work here\n\n- Build: `cargo build -p rundr` (needs `ZIG` set for the terminal engine).\n- Test: `cargo test -p rundr --no-fail-fast`. Five motion tests fail on Linux and are known.\n- Base branch for workers: `main`. Never push to it.\n\n## Decisions\n\n| Date | Decision | Why |\n|---|---|---|\n| 2026-11-02 | The sidebar is a tree of projects | One list instead of three |\n| 2026-11-09 | Workers report with `hc send` | The lead hears at once |\n\n## Gotchas\n\n1. A worker whose agent has ended shows a shell: never type into it.\n2. `gh` must be logged in or reviews read as errors.\n\n```sh\ncargo clippy -p rundr --all-targets\n```\n"), None),
        doc(User, "USER.md", Some("# About the user\n\nPrefers short answers and a link to the request. Reviews in the morning.\n"), None),
        doc(Day, "2026-11-11", Some("# 2026-11-11\n\n- Started `w1` on the login redirect; the worker opened #214.\n- Review asked for 3 changes: told the worker.\n- **Waiting:** the user on whether `strip_query` should keep `next`.\n"), None),
        doc(Day, "2026-11-10", Some("# 2026-11-10\n\n- Merged #209 (toast timers).\n- `w3` is ready; the user merges.\n"), None),
        doc(Day, "2026-11-09", None, None),
    ]);
    s.ask_editor();
    s.open_overlay(Overlay::Memory);
}

/// The project settings dialog, over the tree: rundr's lead is set to omp and not allowed to merge, with a base branch; herdr-core's lead may merge.
fn project_settings(s: &mut Rundr) {
    projects(s);
    s.lead.permissions.projects.insert("/work/rundr/.git".into(), rundr_lead::project_settings::ProjectSettings { agent: Some(Agent::Omp), merge_when_ready: Some(false), base: None });
    // Another project's lead may merge (confirmed): its header says so.
    s.lead.permissions.projects.insert("/work/herdr-core/.git".into(), rundr_lead::project_settings::ProjectSettings { merge_when_ready: Some(true), ..Default::default() });
    s.lead.permissions.grants.projects.insert("/work/herdr-core/.git".into());
    let _ = s.open_project_settings(Some("/work/rundr/.git"));
}
