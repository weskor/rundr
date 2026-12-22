//! The scenes every other scene starts from: one pane, two panes, two spaces with an agent waiting for an answer, and the screens they show.

pub(super) use rundr_kernel::scene_text::{AGENT_ASKS, AGENT_BUSY, TESTS};
use super::*;




/// One space on this computer with one tab and one terminal.
pub(super) fn one_pane(s: &mut Rundr) {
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
pub(super) fn two_panes(s: &mut Rundr) {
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
pub(super) fn waiting(s: &mut Rundr) {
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
