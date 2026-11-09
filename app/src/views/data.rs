//! What the views draw, worked out from the model and the core's records (pure, so it's
//! tested): how a tab is called and marked, how a space reads, the machines' states.

use crate::titles;
use rundr_core::model::{Model, Space, Tab};
use serde_json::Value;
use std::collections::HashMap;

/// A tab as the strip draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct TabInfo {
    pub id: String,
    pub name: String,
    /// The most urgent state of its terminals (blocked, done, working), if any; idle isn't shown.
    pub status: Option<&'static str>,
    pub program_name: Option<String>,
    /// The program's shipped icon and whether it takes the colour it sits in.
    pub icon: Option<String>,
    pub tint: bool,
    pub zoomed: bool,
    pub active: bool,
}

fn program<'a>(live: &'a HashMap<String, Value>, addr: &str) -> Option<&'a Value> {
    live.get(addr).map(|r| &r["program"])
}

/// The terminal a tab is called after: its agent, else the focused one, else the first.
pub fn lead<'a>(model: &'a Model, tab: &'a Tab, live: &HashMap<String, Value>) -> Option<&'a str> {
    let terms: Vec<&str> = tab.root.panes().into_iter().filter_map(|p| p.terminal()).collect();
    terms
        .iter()
        .copied()
        .find(|a| program(live, a).is_some_and(|p| p["agent"] == true))
        .or_else(|| tab.focused_pane().and_then(|f| model.address_of(&f)).and_then(|a| terms.iter().copied().find(|t| *t == a)))
        .or_else(|| terms.first().copied())
}

/// The tabs of a space to show: the ones put away (settled) stay out unless shown.
pub fn tab_infos(model: &Model, space: &Space, live: &HashMap<String, Value>) -> Vec<TabInfo> {
    let active = space.active_tab().map(|t| t.id.as_str());
    space
        .tabs
        .iter()
        .filter(|t| t.settled.is_none() || Some(t.id.as_str()) == active)
        .map(|tab| {
            let lead = lead(model, tab, live);
            let prog = lead.and_then(|a| program(live, a));
            let program_name = prog.and_then(|p| p["name"].as_str()).map(str::to_owned);
            let program_key = prog.and_then(|p| p["key"].as_str());
            let live_title = lead.and_then(|a| live.get(a)).and_then(|r| r["title"].as_str()).unwrap_or_default();
            let named = Model::tab_name(space, tab);
            // A tab named after its program shows what that program says it's doing.
            let shown = titles::tab_title(&named, program_name.as_deref(), program_key, live_title);
            let name = titles::tab_label(&shown, program_name.as_deref());
            let addrs = rundr_core::model::addresses(&tab.root);
            let status = model.rollup(&addrs).filter(|s| *s != "idle");
            TabInfo {
                id: tab.id.clone(),
                name,
                status,
                program_name,
                icon: prog.and_then(|p| p["icon"].as_str()).map(str::to_owned),
                tint: prog.is_none_or(|p| p["tint"] != false),
                zoomed: tab.zoomed.is_some(),
                active: Some(tab.id.as_str()) == active,
            }
        })
        .collect()
}

/// A space row's git tail: only what's unusual, after the name: the repo or branch goes when
/// the name already says it (a worktree is named after its branch), and master/main go.
pub fn git_tail(name: &str, repo: &str, branch: Option<&str>) -> String {
    let same = |a: &str| a.eq_ignore_ascii_case(name);
    let branch = branch.unwrap_or("detached");
    let branch = if same(branch) || branch == "master" || branch == "main" { "" } else { branch };
    let repo = if same(repo) { "" } else { repo };
    [repo, branch].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")
}

/// The rollup of a space's terminals: what its row says (a dot for blocked or done).
pub fn space_status(model: &Model, space: &Space) -> Option<&'static str> {
    let addrs: Vec<String> = space.tabs.iter().flat_map(|t| rundr_core::model::addresses(&t.root)).collect();
    model.rollup(&addrs)
}

/// How the sidebar groups spaces: a header per machine once one isn't this computer.
pub struct MachineGroup {
    /// `None`: this computer.
    pub machine: Option<String>,
    pub spaces: Vec<usize>,
}

pub fn machine_groups(model: &Model, known: &[Value]) -> Vec<MachineGroup> {
    let mut names: Vec<String> = model.spaces.iter().filter_map(|s| s.machine.clone()).collect();
    names.extend(known.iter().filter_map(|m| m["name"].as_str().map(str::to_owned)));
    names.sort();
    names.dedup();
    let mut groups = vec![MachineGroup { machine: None, spaces: Vec::new() }];
    groups.extend(names.into_iter().map(|n| MachineGroup { machine: Some(n), spaces: Vec::new() }));
    for (i, s) in model.spaces.iter().enumerate() {
        if let Some(g) = groups.iter_mut().find(|g| g.machine == s.machine) {
            g.spaces.push(i);
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_core::model::Tab;
    use serde_json::json;

    fn live() -> HashMap<String, Value> {
        let rec = |name: &str, key: &str, agent: bool, title: &str| json!({"title": title, "program": {"name": name, "key": key, "agent": agent, "shell": !agent}});
        [("t1".to_owned(), rec("zsh", "shell", false, "~/src")), ("t2".to_owned(), rec("Claude Code", "claude", true, "\u{2733} Fix login"))].into()
    }

    fn model() -> Model {
        let mut m = Model::default();
        m.add_space("p1", "api", "/src/api", Tab::new("tb1", "", "x1", "t1"));
        m.add_tab("p1", Tab::new("tb2", "Claude Code", "x2", "t2"));
        m.add_tab("p1", Tab::new("tb3", "review", "x3", "t3"));
        m
    }

    #[test]
    fn tabs_read_by_name_then_by_what_their_program_says() {
        let m = model();
        let infos = tab_infos(&m, m.space("p1").unwrap(), &live());
        assert_eq!(infos.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["1", "Fix login", "review"]);
        assert_eq!(infos[0].program_name.as_deref(), Some("zsh"));
        assert!(!infos[0].active && infos[2].active, "the last added is selected");
    }

    #[test]
    fn a_tab_is_marked_by_its_most_urgent_terminal_and_idle_says_nothing() {
        let mut m = model();
        m.set_word("t1", Some("working".into()), None, true);
        m.set_word("t2", Some("working".into()), Some("claude".into()), true);
        m.set_word("t2", Some("blocked".into()), None, true);
        let infos = tab_infos(&m, m.space("p1").unwrap(), &live());
        assert_eq!(infos.iter().map(|t| t.status).collect::<Vec<_>>(), [Some("working"), Some("blocked"), None]);
        m.set_word("t1", Some("idle".into()), None, true);
        assert_eq!(tab_infos(&m, m.space("p1").unwrap(), &live())[0].status, None);
    }

    #[test]
    fn settled_tabs_are_put_away_unless_shown() {
        let mut m = model();
        m.settle("tb1", 5);
        let infos = tab_infos(&m, m.space("p1").unwrap(), &live());
        assert_eq!(infos.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["tb2", "tb3"]);
    }

    #[test]
    fn the_agent_leads_a_tab_with_several_terminals() {
        let mut m = model();
        m.split("x1", rundr_core::layout::Axis::Row, "x9", "t2");
        let tab = m.tab("tb1").unwrap();
        assert_eq!(lead(&m, tab, &live()), Some("t2"));
    }

    #[test]
    fn a_git_tail_shows_only_what_is_unusual() {
        assert_eq!(git_tail("herdr", "herdr", Some("main")), "");
        assert_eq!(git_tail("herdr", "herdr", Some("spike")), "spike");
        assert_eq!(git_tail("spike", "herdr", Some("spike")), "herdr");
        assert_eq!(git_tail("api", "herdr", Some("fix/login")), "herdr \u{b7} fix/login");
        assert_eq!(git_tail("api", "api", None), "detached");
    }

    #[test]
    fn machines_group_spaces_with_this_computer_first() {
        let mut m = model();
        m.add_space("vps/p9", "web", "/w", Tab::new("vps/tb9", "", "vps/x9", "vps/t9"));
        m.space_mut("vps/p9").unwrap().machine = Some("vps".into());
        let known = vec![json!({"name": "vps"}), json!({"name": "nas"})];
        let groups = machine_groups(&m, &known);
        let shape: Vec<_> = groups.iter().map(|g| (g.machine.as_deref(), g.spaces.len())).collect();
        assert_eq!(shape, [(None, 1), (Some("nas"), 0), (Some("vps"), 1)]);
    }
}
