//! Scenes for the window's own arrangement: tabs and panes that can be dragged (`drag`), spaces with worktrees nested under them and dragged (`spaces-nested`, `spaces-drag-*`), three panes in one tab (`split-three`, the narrow window's pane switcher).

use super::{AGENT_BUSY, TESTS, base, focus, listing, repo, screen};
use crate::state::Rundr;
use rundr_core::layout::Axis;
use rundr_core::model::Tab;
use rundr_kernel::host::SceneHost;
use serde_json::json;

/// `spaces-nested` with the row of `source` lifted and the pointer at `at`, as the machine has it after a press and a move over the rows the sidebar lays out in this scene (216 wide at x 8,
/// 28 tall, from y 100, in the order the list draws: `rundr` and its two worktrees, `api` and its one, `docs`; `edge` below its machine's head): the line is wherever the machine puts it.
fn dragging_space(s: &mut Rundr, source: &str, at: [f32; 2]) {
    use crate::drag::machine::{Event, Source, State, step};
    s.scene_from("spaces-nested");
    for (id, y) in [("sp1", 100.0), ("sp4", 128.0), ("sp5", 156.0), ("sp2", 184.0), ("sp6", 212.0), ("sp3", 240.0), ("vps/sp7", 296.0)] {
        s.drag.note(&format!("space:{id}"), [8.0, y, 216.0, 28.0]);
        s.drag.rows_add(id, true);
    }
    s.drag.state = State::Pending { source: Source::Space { space: source.into() }, touch: false };
    let geometry = s.drag_geometry();
    step(&mut s.drag.state, Event::Move { at, dx: 40.0, dy: 0.0, grab: [60.0, 14.0], geometry: Some(geometry), now: 0.0 });
}

/// A checkout dragged with its worktrees (all three rows dimmed, the copy holds them) between the blocks of its level: the line is above `docs`.
pub fn spaces_drag_block(s: &mut Rundr) {
    dragging_space(s, "sp1", [100.0, 250.0]);
}

/// A worktree dragged among its checkout's: the line is above the first of the two.
pub fn spaces_drag_nested(s: &mut Rundr) {
    dragging_space(s, "sp5", [100.0, 134.0]);
}

/// A worktree held over another checkout's worktree: not a place it may go to, so no line and a release does nothing.
pub fn spaces_drag_invalid(s: &mut Rundr) {
    dragging_space(s, "sp5", [100.0, 224.0]);
}

/// The menu of the last worktree of a checkout: Move space up is there, Move space down is off (it is the last of its level), both with their keys.
pub fn spaces_menu(s: &mut Rundr) {
    s.scene_from("spaces-nested");
    let mut tx = rune::Tx::default();
    crate::menus::space(s, "sp5", false, [120.0, 170.0], &mut tx);
}

/// The menu of a checkout in the middle of its level whose folder is on this computer (`$RUNDR_HOME` stands in): the Open in submenu is live and no row is off, so its rules are seen once beside the disabled one of [`spaces_menu`].
pub fn spaces_menu_live(s: &mut Rundr) {
    s.scene_from("spaces-nested");
    if let Some(space) = s.model.spaces.iter_mut().find(|sp| sp.id == "sp2") {
        space.folder = rundr_settings::home_dir().to_string_lossy().into_owned();
    }
    let mut tx = rune::Tx::default();
    crate::menus::space(s, "sp2", false, [120.0, 170.0], &mut tx);
}

/// The menu of a tab, and of an agent in the sidebar.
pub fn tab_menu(s: &mut Rundr) {
    s.scene_from("tabs-many");
    crate::menus::tab(s, "tab3", [500.0, 40.0], &mut rune::Tx::default());
}

pub fn agent_menu(s: &mut Rundr) {
    s.scene_from("split");
    crate::menus::agent(s, "t2", [60.0, 170.0], &mut rune::Tx::default());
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

/// One tab with `p1` beside a column of `p2` over `p3`, `p2` focused: closing `p2` and then `p3` folds the column away, and Undo of `p2` has no row to go back to.
pub fn split_nested(s: &mut Rundr) {
    split_three(s);
    s.model.remove_pane("p3");
    s.model.split("p1", Axis::Row, "p3", "t3");
    s.model.remove_pane("p2");
    s.model.split("p3", Axis::Column, "p2", "t2");
    s.model.focus_pane("p2");
}

/// Twelve tabs in one space (the third working, the fifth waiting for an answer, the eighth done), the sixth shown, the sidebar 400 wide: five named by a person, the others read as what their terminal says
/// (a task or the program: two are `zsh`, the second told apart by its place). The strip shares its room down to the narrowest tab and then scrolls, with a menu of every tab at its end.
pub fn tabs_many(s: &mut Rundr) {
    base(s);
    let titles = ["rundr", "cargo test", "Fix the failing palette test", "docs", "Delete the old tables?", "api", "edge logs", "Migrate the billing schema", "~/scratch", "explain-mr", "herdr-core", "wes@box: ~"];
    let states = [(3, "working"), (5, "blocked"), (8, "done")];
    let record = |n: usize, title: &str| match states.iter().find(|(i, _)| *i == n) {
        Some((_, state)) => json!({ "address": format!("t{n}"), "argv": ["claude"], "title": title, "state": "live", "status": { "state": state, "app": "claude-code" } }),
        None => json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" }),
    };
    listing(s, serde_json::Value::Array(titles.iter().enumerate().map(|(i, t)| record(i + 1, t)).collect()));
    s.model.add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", titles[0], "p1", "t1"));
    for (i, title) in titles.iter().enumerate().skip(1) {
        s.model.add_tab("sp1", Tab::new(&format!("tab{}", i + 1), if [0, 3, 5, 9, 10].contains(&i) { title } else { "" }, &format!("p{}", i + 1), &format!("t{}", i + 1)));
    }
    for (n, word) in states {
        s.model.set_word(&format!("t{n}"), Some(word.into()), Some("claude-code".into()), true);
    }
    s.model.set_word("t8", Some("idle".into()), Some("claude-code".into()), false);
    repo(s, "t1", "/work/rundr", "/work/rundr", "design-system-kit");
    s.model.select_tab("tab4");
    s.model.focus_pane("p4");
    for n in 1..=titles.len() {
        screen(s, &format!("p{n}"), &format!("t{n}"), TESTS);
    }
    focus(s, "p6");
    s.ui.sidebar_width = 400.0;
    s.ui.wide_width = 400.0;
}

/// A space with no tab: the empty card of a new tab, with a launcher for each first thing to do.
pub fn empty_tab(s: &mut Rundr) {
    base(s);
    // The folder is a real one (the app's own), so the launchers that need a folder (Open files) work in the scene.
    let folder = env!("CARGO_MANIFEST_DIR");
    s.model.add_space("sp1", "rundr", folder, Tab::new("tab1", "main", "p1", "t1"));
    repo(s, "t1", folder, folder, "design-system-kit");
    s.model.space_mut("sp1").unwrap().tabs.clear();
}

/// No spaces yet.
pub fn empty(s: &mut Rundr) {
    base(s);
}

pub fn pane(s: &mut Rundr) {
    super::one_pane(s);
}

pub fn split(s: &mut Rundr) {
    super::two_panes(s);
}
