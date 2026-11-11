//! What the sidebar knows about agents, ported from herdr-app's `defaults/mods/agents/main.js`: attention
//! ranks, sub-agent trees, pins, parents taking their most urgent sub-agent's place, and a done agent that
//! stays done while you look at it. Pure data in, words out.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Herdr's attention rank: blocked > done > working > idle.
pub fn rank_of(status: &str) -> u8 {
    match status {
        "blocked" => 4,
        "done" => 3,
        "working" => 2,
        "idle" => 1,
        _ => 0,
    }
}

/// An agent with a pane: what the list shows (herdr-app's `agents()`).
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub address: String,
    pub pane: String,
    pub space: String,
    pub space_name: String,
    pub tab: String,
    /// working, blocked, done or idle.
    pub status: String,
    pub seq: u64,
    /// The pane the person is on.
    pub focused: bool,
}

/// A terminal core lists, for the sub-agent tree under an agent.
#[derive(Clone, Debug, PartialEq)]
pub struct Kid {
    pub address: String,
    pub parent: Option<String>,
    pub live: bool,
    /// The raw status word core reports (error counts as blocked, done as idle).
    pub status: Option<String>,
}

/// How the sidebar lists the work: as a tree of projects (the default), or flat across all projects, most
/// urgent first. Older saves said `priority` or `grouped` (the agents list's two ways): they load as the
/// default, since neither means what these do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Urgency,
    /// Also what a name this version does not know loads as: one odd value must not reset the whole file.
    #[default]
    #[serde(alias = "priority", alias = "grouped", other)]
    Project,
}

/// A sub-agent without a pane isn't in the list: its raw word, error counting as
/// blocked. It's never done: it reports to its parent, and the parent's done is the news.
pub fn kid_status(kid: &Kid, listed: &HashMap<&str, &str>) -> &'static str {
    let s = listed.get(kid.address.as_str()).copied().or(kid.status.as_deref()).unwrap_or("");
    match s {
        "error" | "blocked" => "blocked",
        "done" | "idle" => "idle",
        "working" => "working",
        _ => "",
    }
}

/// One sub-agent row with the tree lines in front of it (`├`, `└`, `│`, ``).
#[derive(Clone, Debug, PartialEq)]
pub struct SubRow {
    pub kid: usize,
    pub lines: Vec<&'static str>,
}

/// Live sub-agents of `addr`, depth first.
pub fn tree(kids: &[Kid], addr: &str) -> Vec<SubRow> {
    fn walk(kids: &[Kid], addr: &str, lead: &[&'static str], seen: &mut HashSet<usize>, out: &mut Vec<SubRow>) {
        let mine: Vec<usize> = kids.iter().enumerate().filter(|(_, k)| k.parent.as_deref() == Some(addr) && k.live).map(|(i, _)| i).collect();
        for (n, &i) in mine.iter().enumerate() {
            if !seen.insert(i) {
                continue;
            }
            let last = n == mine.len() - 1;
            let mut lines = lead.to_vec();
            lines.push(if last { "└" } else { "├" });
            out.push(SubRow { kid: i, lines });
            let mut next = lead.to_vec();
            next.push(if last { "" } else { "│" });
            walk(kids, &kids[i].address, &next, seen, out);
        }
    }
    let mut out = Vec::new();
    walk(kids, addr, &[], &mut HashSet::new(), &mut out);
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stamp {
    pub s: String,
    pub at: u64,
}

/// What the list remembers between frames and restarts: when each agent's state
/// changed, pins, and which done agent is held in Done while looked at.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Tracker {
    #[serde(default)]
    pub changed: HashMap<String, Stamp>,
    #[serde(default)]
    pub pins: Vec<String>,
    #[serde(default)]
    pub sort: Sort,
    #[serde(skip)]
    held: Option<(String, u8)>,
}

impl Tracker {
    /// Stamps agents whose state changed. Done and idle count as one: looking at a
    /// finished agent turns done into idle, and looking isn't the agent doing anything.
    /// Returns whether anything was stamped (the caller saves then).
    pub fn track(&mut self, list: &[Agent], now: u64) -> bool {
        let mut dirty = false;
        for a in list {
            let s = if a.status == "done" { "idle" } else { a.status.as_str() };
            if self.changed.get(&a.address).is_some_and(|c| c.s == s) {
                continue;
            }
            self.changed.insert(a.address.clone(), Stamp { s: s.to_owned(), at: now });
            dirty = true;
        }
        if dirty {
            // Gone and old: the list alone is empty right after a start.
            let listed: HashSet<&str> = list.iter().map(|a| a.address.as_str()).collect();
            self.changed.retain(|k, c| listed.contains(k.as_str()) || now.saturating_sub(c.at) <= 30 * 86_400_000);
        }
        dirty
    }

    pub fn since(&self, address: &str) -> u64 {
        self.changed.get(address).map_or(0, |c| c.at)
    }

    /// Looking at a done agent makes it idle; it stays with Done until you leave
    /// it rather than drop away under you. Any other change moves it at once.
    pub fn hold(&mut self, list: &[Agent]) {
        let cur = list.iter().find(|a| a.focused);
        let same = cur.is_some_and(|c| self.held.as_ref().is_some_and(|h| h.0 == c.address));
        // Arriving, or any change but done turning idle, sets what it was.
        if !same || cur.is_some_and(|c| c.status != "idle") {
            self.held = cur.map(|c| (c.address.clone(), rank_of(&c.status)));
        }
    }

    pub fn rank(&self, a: &Agent) -> u8 {
        let saw_done = self.held.as_ref().is_some_and(|h| h.0 == a.address && h.1 == rank_of("done")) && a.status == "idle";
        if saw_done { rank_of("done") } else { rank_of(&a.status) }
    }

    /// Drops pins of agents that ended. Only for machines the list has heard from:
    /// right after a start, or while a machine connects, its agents aren't listed yet.
    pub fn prune_pins(&mut self, all: &[Kid]) -> bool {
        let machine = |a: &str| a.split_once('/').map(|(m, _)| m.to_owned()).unwrap_or_default();
        let heard: HashSet<String> = all.iter().map(|k| machine(&k.address)).collect();
        let live: HashSet<&str> = all.iter().filter(|k| k.live).map(|k| k.address.as_str()).collect();
        let before = self.pins.len();
        self.pins.retain(|p| !heard.contains(&machine(p)) || live.contains(p.as_str()));
        before != self.pins.len()
    }

    pub fn toggle_pin(&mut self, address: &str) {
        if let Some(i) = self.pins.iter().position(|p| p == address) {
            self.pins.remove(i);
        } else {
            self.pins.push(address.to_owned());
        }
    }
}

/// What an agent's row says: the tracker's word (a done agent being looked at stays done), and when a
/// sub-agent is more urgent than it, that one's word (a parent takes its most urgent sub-agent's place).
pub fn family_status(tracker: &Tracker, a: &Agent, kids: &[Kid], listed: &HashMap<&str, &str>) -> &'static str {
    let own = if tracker.rank(a) == rank_of("done") { "done" } else { word(&a.status) };
    let kid = tree(kids, &a.address).iter().map(|s| kid_status(&kids[s.kid], listed)).max_by_key(|w| rank_of(w)).unwrap_or("");
    if rank_of(kid) > rank_of(own) { kid } else { own }
}

fn word(status: &str) -> &'static str {
    match status {
        "blocked" => "blocked",
        "done" => "done",
        "working" => "working",
        "idle" => "idle",
        _ => "",
    }
}

/// How long ago: `<1m`, `5m`, `3h`, `2d`.
pub fn duration(ms: u64) -> String {
    let m = ms / 60_000;
    if m < 1 {
        return "<1m".into();
    }
    if m < 60 {
        return format!("{m}m");
    }
    let h = m / 60;
    if h < 24 { format!("{h}h") } else { format!("{}d", h / 24) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(address: &str, space: &str, status: &str, seq: u64) -> Agent {
        Agent {
            address: address.into(),
            pane: format!("p-{address}"),
            space: space.into(),
            space_name: space.to_uppercase(),
            tab: "tb".into(),
            status: status.into(),
            seq,
            focused: false,
        }
    }

    fn kid(address: &str, parent: Option<&str>, status: Option<&str>) -> Kid {
        Kid { address: address.into(), parent: parent.map(str::to_owned), live: true, status: status.map(str::to_owned) }
    }

    #[test]
    fn a_parent_takes_its_most_urgent_sub_agent_s_place() {
        let t = Tracker::default();
        let agents = [agent("t1", "a", "idle", 1), agent("t2", "a", "working", 2)];
        let kids = vec![kid("t1", None, Some("idle")), kid("t9", Some("t1"), Some("error")), kid("t10", Some("t9"), Some("working"))];
        let listed: HashMap<&str, &str> = agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
        assert_eq!(family_status(&t, &agents[0], &kids, &listed), "blocked");
        assert_eq!(family_status(&t, &agents[1], &kids, &listed), "working");
    }

    #[test]
    fn old_saved_sort_values_load_as_the_default_and_the_new_ones_round_trip() {
        let load = |text: &str| serde_json::from_str::<Tracker>(text).unwrap().sort;
        assert_eq!(load(r#"{"sort": "priority"}"#), Sort::Project);
        assert_eq!(load(r#"{"sort": "grouped"}"#), Sort::Project);
        assert_eq!(load(r#"{"sort": "urgency"}"#), Sort::Urgency);
        assert_eq!(load("{}"), Sort::Project);
        assert_eq!(serde_json::to_string(&Sort::Urgency).unwrap(), "\"urgency\"");
    }

    #[test]
    fn a_sub_agent_is_never_done_and_a_listed_one_uses_the_list_s_word() {
        let listed: HashMap<&str, &str> = [("t9", "working")].into();
        assert_eq!(kid_status(&kid("t9", Some("t1"), Some("idle")), &listed), "working");
        assert_eq!(kid_status(&kid("t8", Some("t1"), Some("done")), &listed), "idle");
        assert_eq!(kid_status(&kid("t7", Some("t1"), Some("error")), &listed), "blocked");
        assert_eq!(kid_status(&kid("t6", Some("t1"), None), &listed), "");
    }

    #[test]
    fn sub_agent_trees_draw_their_lines() {
        let kids = vec![kid("a", Some("root"), None), kid("b", Some("a"), None), kid("c", Some("root"), None), Kid { live: false, ..kid("d", Some("root"), None) }];
        let rows = tree(&kids, "root");
        let shape: Vec<_> = rows.iter().map(|r| (kids[r.kid].address.as_str(), r.lines.clone())).collect();
        assert_eq!(shape, [("a", vec!["├"]), ("b", vec!["│", "└"]), ("c", vec!["└"])]);
    }

    #[test]
    fn pins_are_pruned_only_for_machines_the_list_has_heard_from() {
        let mut t = Tracker { pins: vec!["t2".into(), "gone".into(), "vps/t1".into()], ..Default::default() };
        // Local terminals were heard from: `gone` isn't live and is dropped; `vps` wasn't heard, so its pin stays.
        assert!(t.prune_pins(&[kid("t2", None, None)]));
        assert_eq!(t.pins, ["t2", "vps/t1"]);
    }

    #[test]
    fn looking_at_a_done_agent_keeps_it_under_done_until_you_leave_it() {
        let mut t = Tracker::default();
        let mut agents = vec![agent("t1", "a", "done", 1), agent("t2", "a", "working", 2)];
        agents[0].focused = true;
        t.hold(&agents);
        assert_eq!(t.rank(&agents[0]), 3);
        // Seeing it turns it idle; it stays Done meanwhile.
        agents[0].status = "idle".into();
        t.hold(&agents);
        assert_eq!(t.rank(&agents[0]), 3);
        let listed: HashMap<&str, &str> = agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
        assert_eq!(family_status(&t, &agents[0], &[], &listed), "done", "still done while it is looked at");
        // Leaving it lets it fall to Idle.
        agents[0].focused = false;
        agents[1].focused = true;
        t.hold(&agents);
        assert_eq!(t.rank(&agents[0]), 1);
    }

    #[test]
    fn done_and_idle_are_one_state_for_timestamps_and_old_gone_agents_expire() {
        let mut t = Tracker::default();
        let mut a = vec![agent("t1", "a", "working", 1)];
        assert!(t.track(&a, 100));
        a[0].status = "done".into();
        assert!(t.track(&a, 200));
        assert_eq!(t.since("t1"), 200);
        a[0].status = "idle".into();
        assert!(!t.track(&a, 300), "looking at it is not the agent doing something");
        assert_eq!(t.since("t1"), 200);
        t.changed.insert("old".into(), Stamp { s: "idle".into(), at: 1 });
        a[0].status = "working".into();
        assert!(t.track(&a, 31 * 86_400_000));
        assert!(!t.changed.contains_key("old"));
    }

    #[test]
    fn durations_read_short() {
        assert_eq!([duration(30_000), duration(5 * 60_000), duration(3 * 3_600_000), duration(49 * 3_600_000)], ["<1m", "5m", "3h", "2d"]);
    }
}
