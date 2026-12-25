//! The scenes of the Spaces list that need nothing of the window but its model: the avatars, how a space is named, and the folders. Fixed records, no core.

use crate::SpacesHost;
use rundr_core::layout::Axis;
use rundr_core::model::{FolderInfo, Tab};
use rundr_shell::space_folders::{folder_key, trees_key};
use rundr_kernel::host::SceneHost;
use rundr_kernel::scene_text::{AGENT_ASKS, AGENT_BUSY, TESTS};
use serde_json::{Value, json};

/// What the scenes ask of the window.
pub trait Scene: SpacesHost + SceneHost {}

impl<T: SpacesHost + SceneHost> Scene for T {}

/// Nine spaces outside any repository: the avatar's six colours in order and the first of them again, a name that
/// is not Latin, an accented one, one whose upper case is two letters, and the home folder's `~`, which is given no
/// colour of its own.
pub fn avatars<H: Scene>(s: &mut H) {
    s.scene_base();
    let names = ["notes", "api", "docs", "émile", "日本語", "~", "web", "ops", "ßeta"];
    s.scene_listing(Value::Array((1..=names.len()).map(|n| json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": names[n - 1], "state": "live", "status": "idle" })).collect()));
    for (n, name) in names.iter().enumerate() {
        let (space, folder) = (format!("sp{}", n + 1), if *name == "~" { "/home/dev".to_owned() } else { format!("/work/{name}") });
        s.model_mut().add_space(&space, name, &folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &format!("t{}", n + 1)));
    }
    s.model_mut().active = Some("sp1".into());
    s.scene_screen("p1", "t1", TESTS);
    s.scene_focus("p1");
}

/// How a space gets its name, from a real sidebar with other names: `Payments API` (a space in the main checkout of the folder
/// `payments-api` has that name; its other worktree space has none), `Storefront Toolkit` (only a worktree of its repository is
/// open, and that space has the name), `rundr` (no space has a name: the folder's), two repositories whose spaces are both called
/// `Billing` (told apart by their folders), and two spaces outside any repository.
pub fn names<H: Scene>(s: &mut H) {
    s.scene_base();
    // (space, name it was given, its folder, the repository's main checkout, branch)
    let spaces = [
        ("sp1", "Payments API", "/work/payments-api", "/work/payments-api", "main"),
        ("sp2", "", "/work/payments-api-wt-refunds", "/work/payments-api", "pay-392-refund-worker-deploy"),
        ("sp3", "Storefront Toolkit", "/work/storefront-toolkit-wt-checkout", "/work/storefront-toolkit", "web-379-checkout-runtime"),
        ("sp4", "", "/work/rundr", "/work/rundr", "main"),
        ("sp5", "Billing", "/work/acme/billing", "/work/acme/billing", "main"),
        ("sp6", "Billing", "/work/personal/billing", "/work/personal/billing", "main"),
    ];
    let mut terminals: Vec<Value> = spaces.iter().enumerate().map(|(n, _)| json!({ "address": format!("t{}", n + 1), "argv": ["/bin/zsh"], "title": "zsh", "state": "live", "status": if n == 1 { json!({ "state": "working", "app": "claude-code" }) } else { json!("idle") } })).collect();
    terminals.extend(["Office", "Herdr App"].iter().enumerate().map(|(n, name)| json!({ "address": format!("t{}", n + 7), "argv": ["/bin/zsh"], "title": name, "state": "live", "status": "idle" })));
    s.scene_listing(Value::Array(terminals));
    for (n, (id, name, folder, main, branch)) in spaces.iter().enumerate() {
        let t = format!("t{}", n + 1);
        s.model_mut().add_space(id, name, folder, Tab::new(&format!("tab{}", n + 1), "main", &format!("p{}", n + 1), &t));
        s.scene_repo(&t, folder, main, branch);
    }
    s.model_mut().set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    for (n, name) in ["Office", "Herdr App"].iter().enumerate() {
        s.model_mut().add_space(&format!("sp{}", n + 7), name, "/work/notes", Tab::new(&format!("tab{}", n + 7), "main", &format!("p{}", n + 7), &format!("t{}", n + 7)));
    }
    s.model_mut().active = Some("sp1".into());
    s.scene_screen("p1", "t1", TESTS);
    s.scene_focus("p1");
}

/// Two repositories that are both called `api`, one with a
/// linked worktree and a space of three agents (two in one tab, a third in another tab that needs you), and a
/// space outside any repository. Where a space sits never depends on its tab or pane.
pub fn trees<H: Scene>(s: &mut H) {
    s.scene_base();
    let agent = |t: &str, title: &str, w: &str| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": w, "app": "claude-code" } });
    s.scene_listing(json!([
            agent("t1", "Refactor the router", "working"),
            agent("t6", "Write the changelog", "idle"),
            agent("t5", "Delete the old tables?", "blocked"),
            agent("t2", "Rotate the keys", "idle"),
            agent("t3", "Fix the retry loop", "working"),
            { "address": "t4", "argv": ["/bin/zsh"], "title": "scratch", "state": "live", "status": "idle" },
        ]),
    );
    s.model_mut().add_space("sp1", "", "/a/api", Tab::new("tab1", "main", "p1", "t1"));
    s.model_mut().split("p1", Axis::Row, "p6", "t6");
    s.model_mut().add_tab("sp1", Tab::new("tab1b", "review", "p5", "t5"));
    s.model_mut().select_tab("tab1");
    s.model_mut().focus_pane("p1");
    s.model_mut().add_space("sp2", "", "/b/api", Tab::new("tab2", "main", "p2", "t2"));
    s.model_mut().add_space("sp3", "", "/a/api-wt-fix", Tab::new("tab3", "main", "p3", "t3"));
    s.model_mut().add_space("sp4", "scratch", "/tmp/scratch", Tab::new("tab4", "main", "p4", "t4"));
    for (t, w) in [("t1", "working"), ("t6", "idle"), ("t5", "blocked"), ("t2", "idle"), ("t3", "working")] {
        s.model_mut().set_word(t, Some(w.into()), Some("claude-code".into()), true);
    }
    s.scene_repo("t1", "/a/api", "/a/api", "main");
    s.scene_repo("t5", "/a/api", "/a/api", "main");
    s.scene_repo("t2", "/b/api", "/b/api", "main");
    s.scene_repo("t3", "/a/api-wt-fix", "/a/api", "fix/retry");
    s.model_mut().folder_info.insert("t4".into(), FolderInfo { top: "/tmp/scratch".into(), branch: None, ..Default::default() });
    for (pane, t) in [("p1", "t1"), ("p6", "t6"), ("p5", "t5"), ("p2", "t2"), ("p3", "t3"), ("p4", "t4")] {
        s.scene_screen(pane, t, if t == "t5" { AGENT_ASKS } else { AGENT_BUSY });
    }
    s.model_mut().active = Some("sp1".into());
    s.scene_focus("p1");
}

/// A list with worktrees nested under their checkouts, in the order the core keeps: `rundr` (two worktrees, which the core keeps after the other checkouts), `api` (one), `docs`
/// (no repository) and `edge` on another machine.
pub fn nested<H: Scene>(s: &mut H) {
    s.scene_base();
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    s.scene_listing(json!([shell("t1", "rundr"), shell("t2", "api"), shell("t3", "notes"), shell("t4", "rundr"), shell("t5", "rundr"), shell("t6", "api"), shell("vps/t7", "edge")]));
    s.model_mut().add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model_mut().add_space("sp2", "api", "/work/api", Tab::new("tab2", "main", "p2", "t2"));
    s.model_mut().add_space("sp3", "docs", "/work/docs", Tab::new("tab3", "main", "p3", "t3"));
    s.model_mut().add_space("sp4", "lane1", "/work/rundr-lane1", Tab::new("tab4", "main", "p4", "t4"));
    s.model_mut().add_space("sp5", "lane3", "/work/rundr-lane3", Tab::new("tab5", "main", "p5", "t5"));
    s.model_mut().add_space("sp6", "api-fix", "/work/api-fix", Tab::new("tab6", "main", "p6", "t6"));
    s.model_mut().add_space("vps/sp7", "edge", "/srv/edge", Tab::new("vps/tab7", "main", "vps/p7", "vps/t7"));
    s.model_mut().space_mut("vps/sp7").unwrap().machine = Some("vps".into());
    *s.machines_mut() = vec![json!({ "name": "vps", "state": "connected" })];
    s.scene_repo("t1", "/work/rundr", "/work/rundr", "main");
    s.scene_repo("t2", "/work/api", "/work/api", "main");
    s.scene_repo("t4", "/work/rundr-lane1", "/work/rundr", "spaces-order");
    s.scene_repo("t5", "/work/rundr-lane3", "/work/rundr", "design-system-kit");
    s.scene_repo("t6", "/work/api-fix", "/work/api", "retry-deploy");
    s.model_mut().order_spaces();
    s.model_mut().select_tab("tab1");
    s.model_mut().active = Some("sp1".into());
}

/// Two spaces on this computer and a third on `vps`: the first has three tabs, the first of them two panes side by side; the second has one tab; the third (another machine)
/// has two, which a tab of the first cannot go to.
pub fn drag<H: Scene>(s: &mut H) {
    s.scene_base();
    let shell = |t: &str, title: &str| json!({ "address": t, "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    let agent = |t: &str, title: &str| json!({ "address": t, "argv": ["claude"], "title": title, "state": "live", "status": { "state": "working", "app": "claude-code" } });
    s.scene_listing(
        json!([shell("t1", "rundr"), agent("t2", "Fix the failing palette test"), shell("t3", "review"), shell("t4", "docs"), shell("t5", "api"), shell("vps/t6", "edge"), shell("vps/t7", "logs")]),
    );
    s.model_mut().add_space("sp1", "rundr", "/work/rundr", Tab::new("tab1", "main", "p1", "t1"));
    s.model_mut().split("p1", Axis::Row, "p2", "t2");
    s.model_mut().add_tab("sp1", Tab::new("tab2", "review", "p3", "t3"));
    s.model_mut().add_tab("sp1", Tab::new("tab3", "docs", "p4", "t4"));
    s.model_mut().add_space("sp2", "api", "/work/api", Tab::new("tab4", "main", "p5", "t5"));
    s.model_mut().add_space("vps/sp3", "edge", "/srv/edge", Tab::new("vps/tab5", "main", "vps/p6", "vps/t6"));
    s.model_mut().space_mut("vps/sp3").unwrap().machine = Some("vps".into());
    s.model_mut().add_tab("vps/sp3", Tab::new("vps/tab6", "logs", "vps/p7", "vps/t7"));
    *s.machines_mut() = vec![json!({ "name": "vps", "state": "connected" })];
    s.model_mut().set_word("t2", Some("working".into()), Some("claude-code".into()), true);
    s.scene_repo("t1", "/work/rundr", "/work/rundr", "design-system-kit");
    s.model_mut().select_tab("tab1");
    s.model_mut().focus_pane("p1");
    s.scene_screen("p1", "t1", TESTS);
    s.scene_screen("p2", "t2", AGENT_BUSY);
    s.scene_focus("p1");
}

/// `sidebar-local` sorted into two folders: `Work` with a checkout and its worktrees and a second space, `Tools`, which is empty; two spaces are in none.
pub fn folders<H: Scene>(s: &mut H) {
    s.scene_from("sidebar-local");
    let family = s.space_family("sp2");
    let folders = s.folders_mut().0;
    let work = folders.create("Work", None).expect("a first folder");
    folders.create("Tools", None).expect("a second folder");
    folders.put(&family, None, Some(&work)).expect("local spaces");
    folders.put(&["sp5".to_owned()], None, Some(&work)).expect("a local space");
}

/// `spaces-folders` with the checkout's worktrees folded away and a folded folder: each says the most urgent state it hides.
pub fn folded<H: Scene>(s: &mut H) {
    folders(s);
    let (folders, folded) = s.folders_mut();
    let done = folders.create("Later", None).expect("a third folder");
    folders.put(&["sp5".to_owned()], None, Some(&done)).expect("a local space");
    folded.extend([trees_key("sp2"), folder_key(&done)]);
}

/// Folders beside machine heads: `sidebar` (a second machine and one asleep) with a folder on this computer.
pub fn machines<H: Scene>(s: &mut H) {
    s.scene_from("sidebar");
    let family = s.space_family("sp2");
    let folders = s.folders_mut().0;
    let work = folders.create("Work", None).expect("a first folder");
    folders.put(&family, None, Some(&work)).expect("local spaces");
}
