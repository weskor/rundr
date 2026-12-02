//! Scenes for the window's own arrangement: tabs and panes that can be dragged (`drag`), three panes in one tab (`split-three`, the narrow window's pane switcher).

use super::{AGENT_BUSY, TESTS, base, focus, listing, repo, screen};
use crate::state::Rundr;
use rundr_core::layout::Axis;
use rundr_core::model::Tab;
use serde_json::json;

/// Two spaces on this computer and a third on `vps`: the first has three tabs, the first of them two panes side by side; the second has one tab; the third (another machine)
/// has two, which a tab of the first cannot go to.
pub fn drag(s: &mut Rundr) {
    base(s);
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    let agent = |t: &str, title: &str| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": "working", "app": "claude-code" } });
    listing(
        s,
        json!([shell("t1", "rundr"), agent("t2", "Fix the failing palette test"), shell("t3", "review"), shell("t4", "docs"), shell("t5", "api"), shell("vps/t6", "edge"), shell("vps/t7", "logs")]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.split("p1", Axis::Row, "p2", "t2");
    s.model.add_tab("sp1", Tab::new("tab2", "review", "p3", "t3"));
    s.model.add_tab("sp1", Tab::new("tab3", "docs", "p4", "t4"));
    s.model.add_space("sp2", "api", "/work/api", Tab::new("tab4", "main", "p5", "t5"));
    s.model.add_space("vps/sp3", "edge", "/srv/edge", Tab::new("vps/tab5", "main", "vps/p6", "vps/t6"));
    s.model.space_mut("vps/sp3").unwrap().machine = Some("vps".into());
    s.model.add_tab("vps/sp3", Tab::new("vps/tab6", "logs", "vps/p7", "vps/t7"));
    s.machines = vec![json!({ "name": "vps", "state": "connected" })];
    s.model.set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    s.model.select_tab("tab1");
    s.model.focus_pane("p1");
    screen(s, "p1", "t1", TESTS);
    screen(s, "p2", "t2", AGENT_BUSY);
    focus(s, "p1");
}

/// Three terminals side by side in one tab: where a narrow window cannot give each 360 points, one shows at a time.
pub fn split_three(s: &mut Rundr) {
    base(s);
    listing(
        s,
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t2", "argv": ["/bin/zsh"], "title": "Fix the failing palette test", "state": "live", "status": { "state": "working", "app": "claude-code" } },
            { "address": "t3", "argv": ["/bin/zsh"], "title": "cargo test", "state": "live", "status": "idle" },
        ]),
    );
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model.split("p1", Axis::Row, "p2", "t2");
    s.model.split("p2", Axis::Row, "p3", "t3");
    s.model.focus_pane("p2");
    s.model.set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    screen(s, "p1", "t1", TESTS);
    screen(s, "p2", "t2", AGENT_BUSY);
    screen(s, "p3", "t3", TESTS);
    focus(s, "p2");
}
