//! The scenes of the Agents sidebar's unfolding rows (`activity`, `views/activity`): fixed records with the timestamps a core would report
//! (`created_ms`, `status_ms`), and the activity clock pinned, so every render reads the same times.

use super::*;

/// The pinned moment of these scenes: ms since the epoch.
pub const NOW: u64 = 1_800_000_000_000;

/// `secs` seconds before [`NOW`], in ms.
fn ago(secs: u64) -> u64 {
    NOW - secs * 1000
}

fn agent(address: &str, app: &str, word: &str, title: &str, since: u64, extra: serde_json::Value) -> serde_json::Value {
    let mut record = json!({ "address": address, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": { "state": word, "app": app }, "status_ms": ago(since), "created_ms": ago(since + 600) });
    if let (Some(base), Some(more)) = (record.as_object_mut(), extra.as_object()) {
        base.extend(more.clone());
    }
    record
}

/// Four agents in three spaces, with what the core reports of their children:
/// - `t1` (working): a running sub-agent, a done one and a failed one;
/// - `t2` (needs you): one sub-agent waiting for an answer;
/// - `t3`: no title and no sub-agents, so nothing to unfold;
/// - `t4` (done): long words everywhere.
fn world(s: &mut Rundr) {
    base(s);
    s.activity_clock.pin(NOW);
    let none = || json!({});
    let child = |address: &str, parent: &str, name: &str, word: &str, title: &str, created: u64, changed: u64| {
        let mut record = agent(address, "claude-code", word, title, changed, json!({ "parent": parent, "name": name }));
        record["created_ms"] = ago(created).into();
        record
    };
    listing(
        s,
        json!([
            agent("t1", "claude-code", "working", "Add the activity rows to the Agents sidebar", 185, none()),
            child("t11", "t1", "explorer", "working", "Reading app/src/views/sidebar.rs", 125, 2),
            child("t12", "t1", "test-runner", "done", "cargo test -p rundr", 300, 240),
            child("t13", "t1", "linter", "error", "clippy found 4 errors", 90, 30),
            agent("t2", "claude-code", "blocked", "Remove the old toast code", 42, none()),
            child("t21", "t2", "reviewer", "blocked", "Waiting for permission: cargo test", 70, 20),
            agent("t3", "omp", "working", "", 12, none()),
            agent("t4", "claude-code", "idle", "Rewrite the whole migration runner so that every step is checked against the schema before it runs and rolled back on failure", 3_700, none()),
            child("t41", "t4", "migration-verification-and-rollback-worker", "done", "Checked 214 migrations against the production schema snapshot", 4_000, 400),
        ]),
    );
    let spaces = [("sp1", "rundr", "/work/rundr", "t1", "design-system-kit"), ("sp2", "herdr-core", "/work/herdr-core", "t2", "attach-credits"), ("sp3", "migrations", "/work/migrations", "t4", "main")];
    for (n, (id, name, folder, t, branch)) in spaces.iter().enumerate() {
        s.model.add_space(id, name, folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), t));
        repo(s, t, folder, folder, branch);
    }
    s.model.add_tab("sp2", Tab::new("tab4", "build", "p4", "t3"));
    for (t, word, app) in [("t1", "working", "claude-code"), ("t2", "blocked", "claude-code"), ("t3", "working", "omp"), ("t4", "working", "claude-code")] {
        s.model.set_word(t, Some(word.into()), Some(app.into()), true);
    }
    // Done is an agent that finished while nobody looked.
    s.model.set_word("t4", Some("idle".into()), Some("claude-code".into()), false);
    for (t, word, hours) in [("t1", "working", 0.05), ("t2", "blocked", 0.01), ("t3", "working", 0.003), ("t4", "done", 1.0)] {
        aged(s, t, word, hours);
    }
    s.model.select_tab("tab1");
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", AGENT_BUSY);
    screen(s, "p2", "t2", AGENT_ASKS);
    screen(s, "p3", "t4", TESTS);
    focus(s, "p1");
}

/// Every row folded: a chevron on the rows that have something to show (`t3` has none).
pub fn agents(s: &mut Rundr) {
    world(s);
}

/// The working agent (a running, a done and a failed sub-agent) and the one that needs you, unfolded.
pub fn agents_open(s: &mut Rundr) {
    world(s);
    s.ui.agents_open = vec!["t1".into(), "t2".into()];
}

/// The done agent with long words everywhere, unfolded: the last line and the sub-agent's name and detail are cut with an ellipsis.
pub fn agents_long(s: &mut Rundr) {
    world(s);
    s.ui.agents_open = vec!["t4".into()];
}

/// No agent reports a status: spaces with plain shells.
pub fn agents_empty(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab2", "main", "p2", "t2"));
    repo(s, "t1", "/work/rundr", "/work/rundr", "main");
    repo(s, "t2", "/work/herdr-core", "/work/herdr-core", "main");
    s.model.active = Some("sp1".into());
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

/// The unfolded scene on the rail: no rows, no chevrons.
pub fn agents_rail(s: &mut Rundr) {
    agents_open(s);
    s.ui.sidebar_width = crate::state::SIDEBAR_MIN;
}
