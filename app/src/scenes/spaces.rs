//! The scenes of the sidebar's Spaces list: the rail, the avatars, how a space is named, the repositories' trees and the whole sidebar (`sidebar`,
//! `sidebar-local`). Fixed records, no core.

use super::*;

/// `sidebar` folded to its rail.
pub fn rail(s: &mut Rundr) {
    sidebar(s);
    s.ui.sidebar_width = crate::state::SIDEBAR_MIN;
}

/// Nine spaces outside any repository: the avatar's six colours in order and the first of them again, a name that
/// is not Latin, an accented one, one whose upper case is two letters, and the home folder's `~`, which is given no
/// colour of its own.
pub fn avatars(s: &mut Rundr) {
    base(s);
    let names = ["notes", "api", "docs", "émile", "日本語", "~", "web", "ops", "ßeta"];
    listing(s, serde_json::Value::Array((1..=names.len()).map(|n| json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": names[n - 1], "state": "live", "status": "idle" })).collect()));
    for (n, name) in names.iter().enumerate() {
        let (space, folder) = (format!("sp{}", n + 1), if *name == "~" { "/home/dev".to_owned() } else { format!("/work/{name}") });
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
pub fn names(s: &mut Rundr) {
    base(s);
    // (space, name it was given, its folder, the repository's main checkout, branch)
    let spaces = [
        ("sp1", "Payments API", "/work/payments-api", "/work/payments-api", "main"),
        ("sp2", "", "/work/payments-api-wt-refunds", "/work/payments-api", "pay-392-refund-worker-deploy"),
        ("sp3", "Storefront Toolkit", "/work/storefront-toolkit-wt-checkout", "/work/storefront-toolkit", "web-379-checkout-runtime"),
        ("sp4", "", "/work/rundr", "/work/rundr", "main"),
        ("sp5", "Billing", "/work/acme/billing", "/work/acme/billing", "main"),
        ("sp6", "Billing", "/work/personal/billing", "/work/personal/billing", "main"),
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
pub fn trees(s: &mut Rundr) {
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

/// The sidebar as herdr-app draws it: spaces with worktrees nested under their main checkout, ahead and behind, a request
/// line, a header per machine (one connected, one asleep), and agents in every group.
pub fn sidebar(s: &mut Rundr) {
    sidebar_local(s);
    // A second machine with one space, and a third the core knows that is asleep.
    s.machines = vec![json!({ "name": "vps", "state": "connected" }), json!({ "name": "nas", "state": "asleep" })];
    let agent = json!({ "address": "vps/t20", "argv": ["codex"], "title": "Rotate the keys", "state": "live", "status": { "state": "working", "app": "codex" } });
    let mut live = s.live.clone();
    live.extend(rundr_core::listing::shape_listing(&json!({ "terminals": [agent] })));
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
pub fn sidebar_local(s: &mut Rundr) {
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

/// `requests-native` with the shown space among those with a request (`refunds-as-a-joined-table`, failing checks), one request a draft and one with conflicts (the blocked colour).
pub fn requests_states(s: &mut Rundr) {
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    requests_native(s);
    let mut draft = request(Forge::Gitlab, 565, "Carry the section git prints", "acme/payments-api", Checks::Running, Review::Pending, "main");
    draft.draft = true;
    found(s, "sp4", draft);
    s.requests.found.get_mut("sp5").unwrap().conflicts = true;
    // One has work to review: its row shows the Changes button under the pointer.
    s.changes.chips.insert("sp4".into(), rundr_change::Chip { look: 0, session: Some(false), figure: None });
    s.model.active = Some("sp3".into());
}

/// A summary too long for the list at its least width (a long event's words after the state): it ends in an ellipsis on its one line.
pub fn requests_long(s: &mut Rundr) {
    requests_native(s);
    s.requests.show_event("sp3", "comment from alice and 3 more", false, false, std::time::Instant::now());
    s.ui.sidebar_width = crate::state::RAIL_BELOW;
}
