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

/// What the agents list shows: terminals with a status that sit in a pane (herdr-app's `agents()`).
pub fn rows(m: &rundr_core::model::Model, home: &str) -> Vec<Agent> {
    let focused = m.focused_pane();
    let mut out = Vec::new();
    for space in &m.spaces {
        for tab in &space.tabs {
            for p in tab.root.panes() {
                let Some(addr) = p.terminal() else { continue };
                let Some(status) = m.status(addr) else { continue };
                out.push(Agent {
                    address: addr.to_owned(),
                    pane: p.id.clone(),
                    space: space.id.clone(),
                    space_name: m.space_name(space, home),
                    tab: tab.id.clone(),
                    status: status.to_owned(),
                    seq: m.agents.get(addr).map_or(0, |a| a.seq),
                    focused: m.active.as_deref() == Some(space.id.as_str()) && focused.as_deref() == Some(p.id.as_str()),
                });
            }
        }
    }
    out
}

/// Every terminal core lists (`live`, by address), for the sub-agent trees.
pub fn kids(live: &HashMap<String, serde_json::Value>) -> Vec<Kid> {
    let mut kids: Vec<Kid> = live
        .iter()
        .map(|(addr, rec)| Kid {
            address: addr.clone(),
            parent: rec.get("parent").and_then(|p| p.as_str()).filter(|p| !p.is_empty()).map(str::to_owned),
            live: rec["state"] == "live",
            status: rec.get("status").and_then(|s| s.as_str()).map(str::to_owned),
        })
        .collect();
    kids.sort_by(|a, b| a.address.cmp(&b.address));
    kids
}

/// The terminals to end for `addresses`: themselves and the sub-agents under them, all the way down (one kept in a pane of its own stays).
pub fn doomed(live: &HashMap<String, serde_json::Value>, addresses: &[String]) -> Vec<String> {
    let mut doomed: Vec<String> = addresses.to_vec();
    let mut i = 0;
    while i < doomed.len() {
        let parent = doomed[i].clone();
        for (addr, rec) in live {
            let child = rec.get("parent").and_then(|p| p.as_str()) == Some(parent.as_str());
            let kept = rec.get("labels").and_then(|l| l.get("herdr.space")).and_then(|w| w.as_str()).is_some_and(|w| !w.is_empty());
            if child && !kept && !doomed.contains(addr) {
                doomed.push(addr.clone());
            }
        }
        i += 1;
    }
    doomed
}

/// How the agents list is ordered (herdr-app's `agents.sort`): by priority (Needs you, Done, Working, Idle), or grouped
/// by space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Grouped,
    /// Also what a name this version does not know loads as: one odd value must not reset the whole file.
    #[default]
    #[serde(other)]
    Priority,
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
    /// The agents that were working at the last [`Tracker::stops`].
    #[serde(skip)]
    working: HashSet<String>,
    /// What each row said at the last [`Tracker::moved`].
    #[serde(skip)]
    said: HashMap<String, &'static str>,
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

    /// The spaces whose agent stopped working since the last call, each once: an agent whose status was `working` and is now `idle`, `done` or `blocked` (an
    /// agent that is gone has ended, which is not a stop). What the Changes view's "Since the agent last stopped" takes a snapshot of the tree on (`change::since`).
    pub fn stops(&mut self, list: &[Agent]) -> Vec<String> {
        let mut spaces: Vec<String> = Vec::new();
        for a in list {
            let now_working = a.status == "working";
            let was_working = if now_working { !self.working.insert(a.address.clone()) } else { self.working.remove(&a.address) };
            if was_working && !now_working && !spaces.contains(&a.space) {
                spaces.push(a.space.clone());
            }
        }
        let listed: HashSet<&str> = list.iter().map(|a| a.address.as_str()).collect();
        self.working.retain(|address| listed.contains(address.as_str()));
        spaces
    }

    /// Whether an agent that was listed at the last call says another word now ([`family_status`]): its row changes its mark and its place in the list, which the list shows as a movement. One that came
    /// or went is not a change of state, and the first list there is has nothing to move from.
    pub fn moved(&mut self, list: &[Agent], kids: &[Kid]) -> bool {
        let now = family_words(list, kids, self);
        let moved = now.iter().any(|(address, word)| self.said.get(address).is_some_and(|was| was != word));
        self.said = now;
        moved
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

    /// Drops pins of agents that ended (see [`forget_ended`]).
    pub fn prune_pins(&mut self, all: &[Kid]) -> bool {
        forget_ended(&mut self.pins, all)
    }

    pub fn toggle_pin(&mut self, address: &str) {
        if let Some(i) = self.pins.iter().position(|p| p == address) {
            self.pins.remove(i);
        } else {
            self.pins.push(address.to_owned());
        }
    }
}

/// Puts `id` in `list`, or takes it out: what is folded, or unfolded, by the person's own choice.
pub fn toggle(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|x| x == id) {
        Some(i) => drop(list.remove(i)),
        None => list.push(id.to_owned()),
    }
}

/// Drops the addresses in `kept` whose agent ended. Only for machines the list has heard from: right after a start, or while a machine
/// connects, its agents aren't listed yet.
pub fn forget_ended(kept: &mut Vec<String>, all: &[Kid]) -> bool {
    let machine = |a: &str| a.split_once('/').map(|(m, _)| m.to_owned()).unwrap_or_default();
    let heard: HashSet<String> = all.iter().map(|k| machine(&k.address)).collect();
    let live: HashSet<&str> = all.iter().filter(|k| k.live).map(|k| k.address.as_str()).collect();
    let before = kept.len();
    kept.retain(|p| !heard.contains(&machine(p)) || live.contains(p.as_str()));
    before != kept.len()
}

/// One group of the list: a header and the agents under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// `pinned`, `needs-you`, `done`, `working`, `idle` (priority) or `sp-<space>` (grouped): what folding is keyed by.
    pub id: String,
    pub label: String,
    /// Indexes into `Arranged::list`.
    pub members: Vec<usize>,
}

pub struct Arranged {
    /// Every agent in the order the list shows them (also the order agent.next walks).
    pub list: Vec<Agent>,
    pub groups: Vec<Group>,
}

/// The state a rank's group is of: its id and its head.
fn state_group(rank: u8) -> (&'static str, &'static str) {
    let is = |word| rank == rank_of(word);
    match rank {
        _ if is("blocked") => ("needs-you", "Needs you"),
        _ if is("done") => ("done", "Done"),
        _ if is("working") => ("working", "Working"),
        _ => ("idle", "Idle"),
    }
}

/// Orders and groups the agents the way herdr-app's list does.
pub fn arrange(tracker: &Tracker, agents: &[Agent], kids: &[Kid]) -> Arranged {
    let listed: HashMap<&str, &str> = agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    let urgency: HashMap<String, u8> = agents
        .iter()
        .map(|a| {
            let kids_max = tree(kids, &a.address).iter().map(|s| rank_of(kid_status(&kids[s.kid], &listed))).max().unwrap_or(0);
            (a.address.clone(), tracker.rank(a).max(kids_max))
        })
        .collect();
    let by_priority = tracker.sort == Sort::Priority;
    let mut list: Vec<Agent> = agents.to_vec();
    if by_priority {
        list.sort_by(|x, y|  urgency[&y.address].cmp(&urgency[&x.address]).then(tracker.since(&y.address).cmp(&tracker.since(&x.address))).then(y.seq.cmp(&x.seq)));
    }
    let pinned: Vec<Agent> = tracker.pins.iter().filter_map(|p| list.iter().find(|a| &a.address == p).cloned()).collect();
    let rest: Vec<Agent> = list.iter().filter(|a| !tracker.pins.contains(&a.address)).cloned().collect();
    let pinned_count = pinned.len();
    let list: Vec<Agent> = pinned.into_iter().chain(rest).collect();

    // Groups in list order: spaces (grouped), or the states (priority). Agents of a
    // space are next to each other in the list, so neighbours make a group.
    let mut groups: Vec<Group> = Vec::new();
    if pinned_count > 0 {
        groups.push(Group { id: "pinned".into(), label: "Pinned".into(), members: (0..pinned_count).collect() });
    }
    for (i, a) in list.iter().enumerate().skip(pinned_count) {
        let (id, label) = if by_priority {
            let (id, label) = state_group(urgency[&a.address]);
            (id.to_owned(), label.to_owned())
        } else {
            (format!("sp-{}", a.space), a.space_name.clone())
        };
        match groups.last_mut() {
            Some(g) if g.id == id => g.members.push(i),
            _ => groups.push(Group { id, label, members: vec![i] }),
        }
    }
    Arranged { list, groups }
}

/// The most urgent status among a group's agents (for a folded header).
pub fn top_status<'a>(statuses: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    statuses.into_iter().fold(None, |top: Option<&str>, s| match top {
        Some(t) if rank_of(t) >= rank_of(s) => Some(t),
        _ => Some(s),
    })
}

/// What every listed agent's row says (`family_status`), by address: the words the sidebar's rows, a space's row and a tab's end mark are all made of, so none of them can say less than another.
pub fn family_words(rows: &[Agent], kids: &[Kid], tracker: &Tracker) -> HashMap<String, &'static str> {
    let listed: HashMap<&str, &str> = rows.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    rows.iter().map(|a| (a.address.clone(), family_status(tracker, a, kids, &listed))).collect()
}

/// What each space's row says: the most urgent ([`top_status`]) of its agents' words.
pub fn space_words(rows: &[Agent], words: &HashMap<String, &'static str>) -> HashMap<String, &'static str> {
    let mut out: HashMap<String, &'static str> = HashMap::new();
    for a in rows {
        let word = words.get(&a.address).copied().unwrap_or("");
        let top = out.entry(a.space.clone()).or_insert(word);
        *top = top_status([*top, word]).unwrap_or("");
    }
    out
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

/// What follows a row's name, per row of `(space name, label)` (herdr-app's `detail`): the label is a tab someone named or
/// the agent's own title, never an automatic tab number (`2`) unless two rows would otherwise read the same.
pub fn details(rows: &[(&str, &str)]) -> Vec<Option<String>> {
    let numbered = |label: &str| !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit());
    let mut out: Vec<Option<String>> = rows.iter().map(|(_, label)| (!numbered(label) && !label.is_empty()).then(|| (*label).to_owned())).collect();
    let mut unnamed: HashMap<&str, usize> = HashMap::new();
    for ((space, _), detail) in rows.iter().zip(&out) {
        if detail.is_none() {
            *unnamed.entry(space).or_default() += 1;
        }
    }
    for ((space, label), detail) in rows.iter().zip(out.iter_mut()) {
        if detail.is_none() && !label.is_empty() && unnamed[space] > 1 {
            *detail = Some((*label).to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odd_value_in_one_field_of_the_tracker_resets_that_field_not_the_file() {
        let t: Tracker = serde_json::from_str(r#"{"pins": ["t4"], "sort": "sideways"}"#).unwrap();
        assert_eq!((t.pins, t.sort), (vec!["t4".to_owned()], Sort::Priority));
    }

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

    fn ids(a: &Arranged) -> Vec<&str> {
        a.list.iter().map(|a| a.address.as_str()).collect()
    }

    #[test]
    fn priority_sorts_blocked_done_working_idle_then_recent_change_then_seq() {
        let mut t = Tracker::default();
        let agents = vec![agent("t1", "a", "idle", 1), agent("t2", "a", "working", 2), agent("t3", "b", "blocked", 3), agent("t4", "b", "done", 4), agent("t5", "b", "working", 5)];
        t.track(&agents, 1000);
        t.changed.get_mut("t5").unwrap().at = 2000; // t5 changed more recently than t2
        let a = arrange(&t, &agents, &[]);
        assert_eq!(ids(&a), ["t3", "t4", "t5", "t2", "t1"]);
        let labels: Vec<_> = a.groups.iter().map(|g| (g.label.as_str(), g.members.len())).collect();
        assert_eq!(labels, [("Needs you", 1), ("Done", 1), ("Working", 2), ("Idle", 1)]);
    }

    #[test]
    fn a_row_moves_when_an_agent_that_was_listed_says_another_word_and_not_when_one_comes_or_goes() {
        let mut t = Tracker::default();
        let mut a = vec![agent("t1", "a", "working", 1), agent("t2", "a", "idle", 2)];
        assert!(!t.moved(&a, &[]), "the first list has nothing to move from");
        assert!(!t.moved(&a, &[]));
        a[0].status = "blocked".into();
        assert!(t.moved(&a, &[]));
        a.push(agent("t3", "b", "working", 3));
        assert!(!t.moved(&a, &[]), "one that came");
        a.remove(0);
        assert!(!t.moved(&a, &[]), "one that went");
        assert!(t.moved(&a, &[kid("t9", Some("t2"), Some("error"))]), "a sub-agent that needs you moves its parent");
    }

    #[test]
    fn grouped_keeps_order_and_groups_neighbours_by_space() {
        let t = Tracker { sort: Sort::Grouped, ..Default::default() };
        let agents = vec![agent("t1", "a", "idle", 1), agent("t2", "a", "working", 2), agent("t3", "b", "blocked", 3)];
        let a = arrange(&t, &agents, &[]);
        assert_eq!(ids(&a), ["t1", "t2", "t3"]);
        assert_eq!(a.groups.iter().map(|g| (g.label.as_str(), g.members.clone())).collect::<Vec<_>>(), [("A", vec![0, 1]), ("B", vec![2])]);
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

    /// A tab and a space say the same thing of the same agents: the most urgent word in the sidebar's order, and a sub-agent that needs you makes its parent's word Needs you.
    #[test]
    fn a_group_says_its_most_urgent_word_in_the_sidebars_order() {
        let order = ["idle", "working", "done", "blocked"];
        for (a, b) in order.iter().flat_map(|a| order.iter().map(move |b| (a, b))) {
            let want = if order.iter().position(|w| w == a) >= order.iter().position(|w| w == b) { a } else { b };
            assert_eq!(top_status([*a, *b]), Some(*want), "{a} with {b}");
            assert_eq!(top_status([*b, *a]), Some(*want), "{b} with {a}");
        }
        assert_eq!(top_status([]), None);
        let t = Tracker::default();
        let rows = [agent("t1", "a", "working", 1), agent("t2", "a", "idle", 2), agent("t3", "b", "working", 3)];
        let kids = vec![kid("t1", None, Some("working")), kid("t9", Some("t1"), Some("error")), kid("t2", None, Some("idle")), kid("t3", None, Some("working"))];
        let words = family_words(&rows, &kids, &t);
        assert_eq!((words["t1"], words["t2"], words["t3"]), ("blocked", "idle", "working"));
        let spaces = space_words(&rows, &words);
        assert_eq!((spaces["a"], spaces["b"]), ("blocked", "working"));
    }

    #[test]
    fn saved_sort_values_load_and_an_odd_one_is_priority() {
        let load = |text: &str| serde_json::from_str::<Tracker>(text).unwrap().sort;
        assert_eq!(load(r#"{"sort": "priority"}"#), Sort::Priority);
        assert_eq!(load(r#"{"sort": "grouped"}"#), Sort::Grouped);
        // What an older rundr wrote for its project tree (`urgency`, `project`) is not a way to sort agents.
        assert_eq!(load(r#"{"sort": "urgency"}"#), Sort::Priority);
        assert_eq!(load("{}"), Sort::Priority);
        assert_eq!(serde_json::to_string(&Sort::Grouped).unwrap(), "\"grouped\"");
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
    fn pins_are_pruned_only_for_machines_the_list_has_heard_from() {
        let mut t = Tracker { pins: vec!["t2".into(), "gone".into(), "vps/t1".into()], ..Default::default() };
        // Local terminals were heard from: `gone` isn't live and is dropped; `vps` wasn't heard, so its pin stays.
        assert!(t.prune_pins(&[kid("t2", None, None)]));
        assert_eq!(t.pins, ["t2", "vps/t1"]);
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
    fn a_stop_is_an_agent_going_from_working_to_anything_else_once_and_for_its_space() {
        let mut t = Tracker::default();
        let mut a = vec![agent("t1", "s1", "idle", 1), agent("t2", "s1", "working", 2), agent("t3", "s2", "working", 3)];
        assert!(t.stops(&a).is_empty(), "the first look only learns who works: nothing stopped");
        a[1].status = "blocked".into();
        a[2].status = "working".into();
        assert_eq!(t.stops(&a), ["s1"], "needing the person is a stop");
        assert!(t.stops(&a).is_empty(), "told once");
        // Idle to done is not a stop (the agent was not working); working to done is, and two agents of one space are one stop.
        a[0].status = "working".into();
        t.stops(&a);
        a[0].status = "done".into();
        a[2].status = "idle".into();
        a[1].status = "working".into();
        t.stops(&a);
        a[1].status = "idle".into();
        a[0].status = "idle".into();
        a.push(agent("t4", "s1", "idle", 4));
        assert_eq!(t.stops(&a), ["s1"], "two agents of a space, one stop");
        // An agent that is gone has ended: that is not a stop.
        a[0].status = "working".into();
        t.stops(&a);
        a.remove(0);
        assert!(t.stops(&a).is_empty());
    }

}
