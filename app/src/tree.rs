//! The sidebar's tree, worked out from plain facts (pure, so it is tested): every level is a place, and a
//! place has at most one agent.
//!
//! - a **project** (a git repository, identified by its common git directory, never by its name) with its
//!   **lead** in the header: it appears when it has a lead (running, or a lead folder), a work item, or a space
//!   open in the repository. It is **called** by the space the person named in it (`naming`), else by its folder;
//! - under it, **rows**, one per worktree: the main checkout (only while a space is open there), each work
//!   item's worktree (its worker and its request) and any other worktree a space is open in (a plain row). A
//!   space is placed by where it lives (its first terminal's checkout, as the space is named), so switching a
//!   tab or pane never moves it; a work item's row is where its registered worktree is. A row stands for its
//!   space and its main agent; further agents of that space (other tabs, panes) are rows under it;
//! - **other**: spaces outside any git repository (entries of their own, no header); and a group per remote machine.

use crate::agents::{self, Agent, Kid, rank_of};
use crate::lead::LeadStatus;
use crate::space_colors::PALETTE;
use crate::state::Rundr;
use rundr_lead::{ReviewState, WorkItem};
use std::collections::HashMap;

/// A project as the tree names it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectRef {
    /// The repository's canonical common git directory: what identifies the project.
    pub id: String,
    /// The repository folder's name: what the project's own files and folders are named by (never what the sidebar
    /// calls it: that is `Group::name`).
    pub name: String,
    /// The checkout the lead works from.
    pub repo: String,
}

/// An agent in a space: its terminal, its pane, its word (`blocked`, `done`, `working`, `idle`, a sub-agent more
/// urgent than it counted) and what to call it (its tab's name).
#[derive(Clone, Debug, PartialEq)]
pub struct AgentFact {
    pub address: String,
    pub pane: String,
    pub word: &'static str,
    pub name: String,
}

/// A space, as the tree sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceFact {
    pub id: String,
    pub machine: Option<String>,
    /// The checkout its first terminal is in and the project of that checkout; `None`: not in a git repository (or
    /// not known yet).
    pub top: Option<String>,
    pub project: Option<ProjectRef>,
    pub branch: Option<String>,
    /// What the space is called (its name, else its folder's), and its folder's name.
    pub name: String,
    /// Whether the person gave it that name (a rename in herdr-app or rundr), not the folder's.
    pub given: bool,
    pub folder: String,
    /// Its agents, the most urgent first.
    pub agents: Vec<AgentFact>,
}

/// A lead: its terminal when its agent runs, the space that terminal is in, and its word (`""`: not running).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeadFact {
    pub address: Option<String>,
    pub space: Option<String>,
    pub status: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// The main checkout.
    Main,
    /// A work item's worktree.
    Item,
    /// Any other space of the project (an unregistered worktree), or of a machine or Other.
    Plain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub level: Level,
    pub space: Option<String>,
    pub item: Option<String>,
    /// The branch (empty: unknown).
    pub branch: String,
    /// What the space is called and its folder's name: a row says enough to be told apart where no header does.
    pub name: String,
    /// Whether the person gave the space its name (`SpaceFact::given`).
    pub named: bool,
    pub folder: String,
    /// The space's main agent, and the others (rows of their own under it).
    pub agent: Option<AgentFact>,
    pub extra: Vec<AgentFact>,
}

impl Row {
    pub fn word(&self) -> &'static str {
        self.agent.as_ref().map_or("", |a| a.word)
    }

    /// The most urgent word among all the row's agents.
    pub fn top(&self) -> &'static str {
        self.extra.iter().map(|a| a.word).fold(self.word(), |t, w| if rank_of(w) > rank_of(t) { w } else { t })
    }

    /// Every agent of the row: the main one first.
    pub fn agents(&self) -> impl Iterator<Item = &AgentFact> {
        self.agent.iter().chain(&self.extra)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The project's id.
    pub id: String,
    /// A unique name for keys (two repositories with one folder name differ): from the repository's folder, so a rename
    /// of the space the project is named after changes no key.
    pub key: String,
    /// What the project is called: the name of the space it is named after (see `build`), else the repository folder's.
    pub name: String,
    /// The repository folder's name (what `name` falls back to, and what the project's folders and files are named by).
    pub repo_name: String,
    /// What the header says: the name, and with another project called the same, what tells them apart.
    pub label: String,
    pub repo: String,
    pub lead: LeadFact,
    pub rows: Vec<Row>,
    /// Only a lead folder (or a lead) makes it appear: nothing else is open there.
    pub folder_only: bool,
    /// The space whose colour the header's avatar has: the one the project is named after, else the main checkout's,
    /// else the first other space of the project. `None`: no space is open in it (the avatar then has `tone`).
    pub space: Option<String>,
    /// The palette hue the header's avatar has while no space gives it a colour: `tone(id)`.
    pub tone: &'static str,
}

impl Group {
    pub fn has_work(&self) -> bool {
        self.rows.iter().any(|r| r.item.is_some())
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Tree {
    pub groups: Vec<Group>,
    pub other: Vec<Row>,
    /// Remote machines, in name order, with their spaces.
    pub machines: Vec<(String, Vec<Row>)>,
}

impl Tree {
    /// One project with nothing in it but spaces: no lead, no work, nothing elsewhere. The sidebar then lists
    /// the spaces as plainly as it did before projects existed.
    pub fn is_bare(&self) -> bool {
        self.other.is_empty() && self.machines.is_empty() && matches!(self.groups.as_slice(), [g] if g.lead.address.is_none() && !g.has_work() && !g.folder_only)
    }
}

/// `w12` as 12, so `w2` comes before `w10`.
fn number(id: &str) -> u64 {
    id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(u64::MAX)
}

fn fnv(bytes: &[u8]) -> u32 {
    (bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)) & 0xffff_ffff) as u32
}

/// The avatar hue of a project no space gives a colour: one of herdr-app's six (`space_colors::PALETTE`), the low 32 bits of the
/// 64-bit FNV-1a of the project's id (its repository's canonical common git directory: the identity the keys come from, never
/// its display name) taken modulo six. A pure function of that string, with no seed: the same on every build, every
/// restart and every machine for the same repository path. It is kept nowhere (`space-colors.json` is per space id).
pub fn tone(id: &str) -> &'static str {
    PALETTE[fnv(id.as_bytes()) as usize % PALETTE.len()]
}

/// The id of the project a work item belongs to (an old item without one: its repository's path).
pub fn project_id_of(it: &WorkItem) -> String {
    if it.project.is_empty() { it.repo.to_string_lossy().into_owned() } else { it.project.clone() }
}

pub struct Facts<'a> {
    /// Every space, in the order of the model.
    pub spaces: &'a [SpaceFact],
    pub items: &'a [WorkItem],
    /// Projects with a lead folder, and the ids of live lead terminals.
    pub known: &'a [ProjectRef],
    pub lead_ids: &'a [String],
    pub lead_of: &'a dyn Fn(&str) -> LeadFact,
}

pub fn build(f: &Facts) -> Tree {
    let mut tree = Tree::default();
    let ensure = |tree: &mut Tree, p: &ProjectRef, folder_only: bool| -> usize {
        let i = tree.groups.iter().position(|g| g.id == p.id).unwrap_or_else(|| {
            tree.groups.push(Group { id: p.id.clone(), key: String::new(), name: p.name.clone(), repo_name: p.name.clone(), label: p.name.clone(), repo: p.repo.clone(), lead: (f.lead_of)(&p.id), rows: Vec::new(), folder_only, space: None, tone: tone(&p.id) });
            tree.groups.len() - 1
        });
        if !folder_only {
            tree.groups[i].folder_only = false;
        }
        i
    };
    let item_project = |it: &WorkItem| ProjectRef { id: project_id_of(it), name: it.repo_name.clone(), repo: it.repo.to_string_lossy().into_owned() };
    // A work item's row is where its registered worktree is: its space, whatever its terminal's folder is now.
    let space_ids: Vec<&str> = f.spaces.iter().map(|s| s.id.as_str()).collect();
    let bound = |sp: &SpaceFact| f.items.iter().find(|it| it.space == sp.id && space_ids.contains(&it.space.as_str()));
    for sp in f.spaces {
        let mut agents = sp.agents.iter().cloned();
        let mut row = Row { level: Level::Plain, space: Some(sp.id.clone()), item: None, branch: sp.branch.clone().unwrap_or_default(), name: sp.name.clone(), named: sp.given, folder: sp.folder.clone(), agent: agents.next(), extra: agents.collect() };
        if let Some(it) = bound(sp) {
            row.level = Level::Item;
            row.item = Some(it.id.clone());
            row.branch = it.branch.clone();
            let i = ensure(&mut tree, &item_project(it), false);
            tree.groups[i].rows.push(row);
            continue;
        }
        if let Some(m) = sp.machine.as_deref().filter(|m| !m.is_empty()) {
            match tree.machines.iter_mut().find(|(n, _)| n == m) {
                Some((_, rows)) => rows.push(row),
                None => tree.machines.push((m.to_owned(), vec![row])),
            }
            continue;
        }
        let Some(p) = sp.project.as_ref().filter(|_| sp.top.is_some()) else {
            tree.other.push(row);
            continue;
        };
        if sp.top.as_deref() == Some(p.repo.as_str()) {
            row.level = Level::Main;
        }
        let i = ensure(&mut tree, p, false);
        tree.groups[i].rows.push(row);
    }
    // Work items whose space is not open (not adopted yet, or closed): still a row, with no space to go to.
    for item in f.items {
        let i = ensure(&mut tree, &item_project(item), false);
        if !tree.groups[i].rows.iter().any(|r| r.item.as_deref() == Some(item.id.as_str())) {
            tree.groups[i].rows.push(Row { level: Level::Item, space: None, item: Some(item.id.clone()), branch: item.branch.clone(), name: String::new(), named: false, folder: String::new(), agent: None, extra: Vec::new() });
        }
    }
    for p in f.known {
        ensure(&mut tree, p, true);
    }
    for id in f.lead_ids {
        let name = std::path::Path::new(id).parent().and_then(|p| p.file_name()).map_or_else(|| id.clone(), |n| n.to_string_lossy().into_owned());
        ensure(&mut tree, &ProjectRef { id: id.clone(), name, repo: String::new() }, true);
    }
    for g in &mut tree.groups {
        // The main checkout first, then the items by number, then the other worktrees as they were opened.
        g.rows.sort_by_key(|r| (r.level, r.item.as_deref().map_or(0, number)));
        (g.name, g.space) = naming(g);
    }
    // A key for each group: its repository folder's name, and with eight hex digits of its id when another has that
    // folder name too. A label: its name, and with another project called the same, what tells them apart.
    let folders: Vec<String> = tree.groups.iter().map(|g| g.repo_name.clone()).collect();
    let names: Vec<String> = tree.groups.iter().map(|g| g.name.to_lowercase()).collect();
    for (i, g) in tree.groups.iter_mut().enumerate() {
        let plain: String = g.repo_name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
        g.key = if folders.iter().filter(|n| **n == g.repo_name).count() > 1 { format!("{plain}-{:08x}", fnv(g.id.as_bytes())) } else { plain };
        let same: Vec<usize> = (0..names.len()).filter(|j| names[*j] == names[i]).collect();
        if same.len() > 1 {
            // The repository folder tells them apart when the folders differ among them and this one's is not the name
            // itself; else the folder the repository is in.
            let distinct = same.iter().all(|j| *j == i || folders[*j] != folders[i]);
            let parent = std::path::Path::new(&g.repo).parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            let by = if distinct && !g.repo_name.eq_ignore_ascii_case(&g.name) { Some(g.repo_name.clone()) } else { parent };
            g.label = by.map_or_else(|| g.name.clone(), |b| format!("{} ({b})", g.name));
        } else {
            g.label = g.name.clone();
        }
    }
    tree.machines.sort_by(|a, b| a.0.cmp(&b.0));
    tree
}

/// What a project is called and whose avatar its header wears. Named after the space in its main checkout when that
/// one has a name its person gave it, else the first such space in the order the model keeps (the rows are in that
/// order within their kind), whatever its checkout; a work item's space never names it (a worker's space is
/// rundr's, and a lead's space is not a row). With no named space the repository folder's name, and the avatar of
/// the main checkout's space, else of the first other space. No space: the folder's name, and `Group::tone`.
fn naming(g: &Group) -> (String, Option<String>) {
    let own = |r: &&Row| r.space.is_some() && r.level != Level::Item;
    let rows = || g.rows.iter().filter(own);
    let named = rows().find(|r| r.level == Level::Main && r.named).or_else(|| rows().find(|r| r.named));
    let shown = named.or_else(|| rows().find(|r| r.level == Level::Main)).or_else(|| rows().next());
    (named.map_or_else(|| g.repo_name.clone(), |r| r.name.clone()), shown.and_then(|r| r.space.clone()))
}

/// A row's attention class for the flat view: 0 needs you, 1 the worker has comments or failing checks, 2 done
/// or ready, 3 working or in review, 4 the rest.
pub fn class(word: &str, review: Option<ReviewState>) -> u8 {
    match (word, review) {
        ("blocked", _) => 0,
        (_, Some(ReviewState::Comments | ReviewState::ChecksFailing)) => 1,
        ("done", _) | (_, Some(ReviewState::Ready)) => 2,
        ("working", _) | (_, Some(ReviewState::InReview)) => 3,
        _ => 4,
    }
}

/// An entry of the screen: a row (and its project, if it has one) or a running lead.
#[derive(Debug, PartialEq)]
pub enum Entry<'a> {
    Row(&'a Row, Option<&'a Group>),
    Lead(&'a Group),
}

/// The rows, pinned ones first (a stable order inside each part).
pub fn pinned_first<'a>(rows: &'a [Row], pinned: &dyn Fn(&Row) -> bool) -> Vec<&'a Row> {
    let (mut first, rest): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| pinned(r));
    first.extend(rest);
    first
}

/// Everything in the order the sidebar shows it: by project (each project's lead, then its rows, then Other and
/// the machines) or, with `urgency`, in one list most urgent first (a stable order inside a class); a running lead
/// is an entry of its own there, so one that needs you is not hidden by the headers being gone. Pinned rows go
/// first. `review_of` is the state of a work item. This is also the order the keyboard walks.
pub fn screen<'a>(tree: &'a Tree, urgency: bool, review_of: &dyn Fn(&str) -> Option<ReviewState>, pinned: &dyn Fn(&Row) -> bool) -> Vec<Entry<'a>> {
    let mut out: Vec<Entry> = Vec::new();
    if !urgency {
        for g in &tree.groups {
            if g.lead.address.is_some() {
                out.push(Entry::Lead(g));
            }
            out.extend(pinned_first(&g.rows, pinned).into_iter().map(|r| Entry::Row(r, Some(g))));
        }
        out.extend(pinned_first(&tree.other, pinned).into_iter().map(|r| Entry::Row(r, None)));
        for (_, rows) in &tree.machines {
            out.extend(pinned_first(rows, pinned).into_iter().map(|r| Entry::Row(r, None)));
        }
        return out;
    }
    let mut all: Vec<(u8, bool, Entry)> = Vec::new();
    for g in &tree.groups {
        if g.lead.address.is_some() {
            all.push((class(g.lead.status, None), false, Entry::Lead(g)));
        }
        for r in &g.rows {
            all.push((class(r.top(), r.item.as_deref().and_then(review_of)), pinned(r), Entry::Row(r, Some(g))));
        }
    }
    for r in tree.other.iter().chain(tree.machines.iter().flat_map(|(_, rows)| rows)) {
        all.push((class(r.top(), None), pinned(r), Entry::Row(r, None)));
    }
    all.sort_by_key(|(c, pin, _)| (!*pin, *c));
    all.into_iter().map(|(_, _, e)| e).collect()
}

/// The spaces in screen order (a lead's space where its lead is): what `space.next`, `space.select` by number
/// and the rail's numbers address.
pub fn space_order(entries: &[Entry]) -> Vec<String> {
    entries.iter().filter_map(|e| match e {
        Entry::Lead(g) => g.lead.space.clone(),
        Entry::Row(r, _) => r.space.clone(),
    }).collect()
}

/// The agents in screen order: a lead, then each row's agents (the main one first).
pub fn agent_order(entries: &[Entry]) -> Vec<String> {
    entries.iter().flat_map(|e| match e {
        Entry::Lead(g) => g.lead.address.iter().cloned().collect::<Vec<_>>(),
        Entry::Row(r, _) => r.agents().map(|a| a.address.clone()).collect(),
    }).collect()
}

impl Rundr {
    /// The sidebar's tree of what is open and what the leads work on, with the agents and sub-agents it was built
    /// from (worked out once, for every row).
    pub fn tree_ctx(&self) -> (Tree, Vec<Agent>, Vec<Kid>) {
        let agents = self.agent_rows();
        let kids = self.kids();
        let listed: HashMap<&str, &str> = agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
        let starting: Vec<&str> = self.lead.starting.values().map(|(a, _)| a.as_str()).collect();
        let mut spaces = Vec::new();
        for sp in &self.model.spaces {
            let terminals: Vec<&str> = sp.tabs.iter().flat_map(|t| t.root.terminals()).filter_map(|n| n.terminal()).collect();
            // A lead's space is not a row: the lead is its project's header (also the one just started, not listed yet).
            if terminals.iter().any(|a| self.lead_project_of(a).is_some() || starting.contains(a)) {
                continue;
            }
            // Where the space lives: its first terminal's checkout, as its name is taken (never the focused pane).
            let info = terminals.first().and_then(|a| self.model.folder_info.get(*a)).filter(|f| !f.id.is_empty());
            let remote = sp.machine.as_deref().is_some_and(|m| !m.is_empty());
            let mut mine: Vec<&Agent> = agents.iter().filter(|a| a.space == sp.id).collect();
            mine.sort_by_key(|a| std::cmp::Reverse(self.tracker.rank(a)));
            let facts: Vec<AgentFact> = mine
                .into_iter()
                .map(|a| AgentFact {
                    address: a.address.clone(),
                    pane: a.pane.clone(),
                    word: agents::family_status(&self.tracker, a, &kids, &listed),
                    // What the agent is doing (its terminal's title), else its tab's name, else its program.
                    name: self.live.get(&a.address).and_then(|r| r["title"].as_str()).filter(|t| !t.is_empty()).map(str::to_owned).or_else(|| sp.tab(&a.tab).map(|t| rundr_core::model::Model::tab_name(sp, t)).filter(|n| !n.chars().all(|c| c.is_ascii_digit()))).unwrap_or_else(|| self.live.get(&a.address).and_then(|r| r["program"]["name"].as_str()).unwrap_or("agent").to_owned()),
                })
                .collect();
            let project = info.filter(|_| !remote).map(|f| ProjectRef { id: f.id.clone(), name: std::path::Path::new(&f.main).file_name().map_or_else(|| f.main.clone(), |n| n.to_string_lossy().trim_end_matches(".git").to_owned()), repo: f.main.clone() });
            let top = info.filter(|_| !remote).map(|f| f.top.clone());
            let branch = info.and_then(|f| f.branch.clone());
            let folder = info.map(|f| f.top.as_str()).unwrap_or(&sp.folder);
            spaces.push(SpaceFact {
                id: sp.id.clone(),
                machine: sp.machine.clone(),
                top,
                project,
                branch,
                name: self.model.space_name(sp, &self.home()),
                given: !sp.name.is_empty(),
                folder: std::path::Path::new(folder).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                agents: facts,
            });
        }
        let lead_ids = self.lead_ids();
        let lead_of = |id: &str| {
            let address = self.lead_address(id);
            // The lead's word counts its sub-agents: a helper that needs you is not hidden.
            let own = address.as_ref().and_then(|a| agents.iter().find(|x| x.address == *a));
            let status = match (own, self.lead_status(id)) {
                (_, LeadStatus::NotRunning) => "",
                (Some(a), _) => agents::family_status(&self.tracker, a, &kids, &listed),
                (None, LeadStatus::Working) => "working",
                (None, LeadStatus::NeedsYou) => "blocked",
                (None, LeadStatus::Done) => "done",
                (None, LeadStatus::Idle) => "idle",
            };
            let space = address.as_ref().and_then(|a| self.model.pane_of(a)).and_then(|p| self.model.space_of(&p)).map(|sp| sp.id.clone());
            LeadFact { address, space, status }
        };
        let tree = build(&Facts { spaces: &spaces, items: &self.lead.items, known: &self.lead.folders, lead_ids: &lead_ids, lead_of: &lead_of });
        (tree, agents, kids)
    }

    pub fn tree(&self) -> Tree {
        self.tree_ctx().0
    }

    /// The ids of the projects of the live lead terminals (their `rundr.project` labels).
    fn lead_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.live.keys().filter_map(|a| self.lead_project_of(a)).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The sidebar's entries in screen order, for the keyboard.
    pub fn screen_order(&self) -> (Vec<String>, Vec<String>) {
        let tree = self.tree();
        let review_of = |id: &str| self.lead.state(id);
        let entries = screen(&tree, self.tracker.sort == agents::Sort::Urgency && !tree.is_bare(), &review_of, &|r: &Row| r.agent.as_ref().is_some_and(|a| self.tracker.pins.contains(&a.address)));
        let mut spaces = space_order(&entries);
        // A space with no row (a lead's, not placed yet) is still reachable, after the rest.
        let rest: Vec<String> = self.model.spaces.iter().map(|s| s.id.clone()).filter(|id| !spaces.contains(id)).collect();
        spaces.extend(rest);
        (spaces, agent_order(&entries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_lead::Agent;

    fn item(id: &str, project: &str, branch: &str, space: &str) -> WorkItem {
        WorkItem {
            id: id.into(),
            repo: format!("/src/{project}").into(),
            repo_name: project.into(),
            branch: branch.into(),
            base: None,
            worktree: format!("/src/{project}-wt-{id}").into(),
            task: String::new(),
            agent: Agent::Claude,
            project: format!("/src/{project}/.git"),
            terminal: format!("t-{space}"),
            space: space.into(),
            tab: String::new(),
            parent: None,
            origin: None,
            forge: None,
            created: 0,
            done: None,
        }
    }

    fn agent(space: &str, n: u32, word: &'static str) -> AgentFact {
        AgentFact { address: format!("t-{space}-{n}"), pane: format!("p-{space}-{n}"), word, name: format!("tab{n}") }
    }

    /// A space checked out at `top` of the repository `repo` (`/src/<repo>`), with one agent.
    fn space(id: &str, repo: &str, top: &str, branch: &str, word: Option<&'static str>) -> SpaceFact {
        SpaceFact {
            id: id.into(),
            machine: None,
            top: Some(top.into()),
            project: Some(ProjectRef { id: format!("/src/{repo}/.git"), name: repo.into(), repo: format!("/src/{repo}") }),
            branch: Some(branch.into()),
            name: id.into(),
            given: false,
            folder: top.rsplit('/').next().unwrap().into(),
            agents: word.map(|w| agent(id, 0, w)).into_iter().collect(),
        }
    }

    fn loose(id: &str, machine: Option<&str>) -> SpaceFact {
        SpaceFact { id: id.into(), machine: machine.map(str::to_owned), top: None, project: None, branch: None, name: id.into(), given: false, folder: id.into(), agents: Vec::new() }
    }

    /// `sp` as the person named it.
    fn named(mut sp: SpaceFact, name: &str) -> SpaceFact {
        sp.name = name.into();
        sp.given = true;
        sp
    }

    fn make(spaces: &[SpaceFact], items: &[WorkItem], known: &[ProjectRef], leads: &[(&str, &'static str)]) -> Tree {
        let lead_of = |id: &str| leads.iter().find(|(l, _)| format!("/src/{l}/.git") == id).map_or(LeadFact::default(), |(l, w)| LeadFact { address: Some(format!("lead-{l}")), space: Some(format!("sp-{l}")), status: w });
        let ids: Vec<String> = leads.iter().map(|(l, _)| format!("/src/{l}/.git")).collect();
        build(&Facts { spaces, items, known, lead_ids: &ids, lead_of: &lead_of })
    }

    fn names(t: &Tree) -> Vec<&str> {
        t.groups.iter().map(|g| g.name.as_str()).collect()
    }

    fn no_review(_: &str) -> Option<ReviewState> {
        None
    }

    #[test]
    fn spaces_group_under_their_repository_in_the_order_they_were_opened() {
        let spaces = [space("sp1", "rundr", "/src/rundr", "main", Some("idle")), space("sp2", "core", "/src/core", "main", None), space("sp3", "rundr", "/src/rundr-wt-fix", "fix", Some("working")), loose("sp4", None), loose("sp5", Some("devbox"))];
        let t = make(&spaces, &[], &[], &[]);
        assert_eq!(names(&t), ["rundr", "core"]);
        assert_eq!(t.groups[0].rows.iter().map(|r| (r.space.as_deref().unwrap(), r.level)).collect::<Vec<_>>(), [("sp1", Level::Main), ("sp3", Level::Plain)]);
        assert_eq!(t.other.len(), 1);
        assert_eq!(t.machines[0].0, "devbox");
        assert!(!t.is_bare(), "other spaces and a machine are not a bare list");
    }

    #[test]
    fn two_repositories_with_one_folder_name_are_two_projects_with_distinct_keys() {
        let mut a = space("sp1", "api", "/src/api", "main", None);
        let mut b = space("sp2", "api", "/src/api", "main", None);
        a.project.as_mut().unwrap().id = "/one/api/.git".into();
        b.project = Some(ProjectRef { id: "/two/api/.git".into(), name: "api".into(), repo: "/two/api".into() });
        b.top = Some("/two/api".into());
        let t = make(&[a, b], &[], &[], &[]);
        assert_eq!(t.groups.len(), 2, "by repository, not by name");
        assert_eq!(t.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["/one/api/.git", "/two/api/.git"]);
        assert_ne!(t.groups[0].key, t.groups[1].key);
        assert!(t.groups.iter().all(|g| g.key.starts_with("api-")), "{:?}", t.groups.iter().map(|g| &g.key).collect::<Vec<_>>());
        // A name nobody else has stays plain.
        let one = make(&[space("sp1", "api", "/src/api", "main", None)], &[], &[], &[]);
        assert_eq!(one.groups[0].key, "api");
    }

    #[test]
    fn a_work_items_row_is_where_its_worktree_is_whatever_its_terminal_does() {
        let items = [item("w1", "rundr", "feat/x", "spw1")];
        // Its terminal has cd'd into another repository: the space is found by the item, once.
        let spaces = [space("spw1", "core", "/src/core", "main", Some("working"))];
        let t = make(&spaces, &items, &[], &[]);
        assert_eq!(names(&t), ["rundr"], "the item's own project, not where the terminal now is");
        assert_eq!(t.groups[0].rows.len(), 1);
        assert_eq!((t.groups[0].rows[0].item.as_deref(), t.groups[0].rows[0].level, t.groups[0].rows[0].branch.as_str()), (Some("w1"), Level::Item, "feat/x"));
        // Without its space open, the item still has a row to go through.
        let t = make(&[], &items, &[], &[]);
        assert_eq!((t.groups[0].rows[0].space.clone(), t.groups[0].rows[0].item.as_deref()), (None, Some("w1")));
    }

    #[test]
    fn a_projects_rows_go_main_then_work_by_number_then_other_worktrees() {
        let items = [item("w10", "rundr", "b10", "sp10"), item("w2", "rundr", "b2", "sp2")];
        let spaces = [space("sp9", "rundr", "/src/rundr-wt-x", "x", None), space("sp10", "rundr", "/src/w10", "b10", None), space("sp2", "rundr", "/src/w2", "b2", None), space("sp1", "rundr", "/src/rundr", "main", None)];
        let t = make(&spaces, &items, &[], &[]);
        assert_eq!(t.groups[0].rows.iter().map(|r| r.space.as_deref().unwrap()).collect::<Vec<_>>(), ["sp1", "sp2", "sp10", "sp9"]);
    }

    #[test]
    fn a_lead_a_work_item_or_a_lead_folder_makes_a_project_appear_and_a_plain_one_is_bare() {
        let spaces = [space("sp1", "rundr", "/src/rundr", "main", None)];
        assert!(make(&spaces, &[], &[], &[]).is_bare());
        assert!(!make(&spaces, &[], &[], &[("rundr", "idle")]).is_bare());
        assert!(!make(&spaces, &[item("w1", "rundr", "b", "sp9")], &[], &[]).is_bare());
        let known = [ProjectRef { id: "/src/api/.git".into(), name: "api".into(), repo: "/src/api".into() }];
        let t = make(&spaces, &[], &known, &[]);
        assert_eq!(t.groups.iter().map(|g| (g.name.as_str(), g.rows.len(), g.folder_only)).collect::<Vec<_>>(), [("rundr", 1, false), ("api", 0, true)]);
        assert!(!t.is_bare());
    }

    /// What a project is called, whatever order the spaces are in: the space in the main checkout that has a name, else the first named
    /// space in the order the model keeps them, else the repository folder's. Each row of the table: the spaces (id, where, name given)
    /// in model order, and the project's name and the space its avatar is taken from.
    #[test]
    fn a_project_is_named_by_its_main_checkouts_space_else_the_first_named_space_else_its_folder() {
        let (main, wt) = ("/src/api", "/src/api-wt");
        let table: [(&[(&str, &str, Option<&str>)], &str, Option<&str>); 9] = [
            (&[("sp1", main, Some("Gateway"))], "Gateway", Some("sp1")),
            // The main checkout's wins over a worktree's that came first.
            (&[("sp1", wt, Some("Worktree")), ("sp2", main, Some("Gateway"))], "Gateway", Some("sp2")),
            // No main checkout open (the owner's `Storefront Toolkit`): the worktree space's name.
            (&[("sp1", wt, Some("Storefront Toolkit"))], "Storefront Toolkit", Some("sp1")),
            // Several named worktrees and no named main: the first in the model's order, and the order decides it.
            (&[("sp1", main, None), ("sp2", wt, Some("B")), ("sp3", wt, Some("C"))], "B", Some("sp2")),
            (&[("sp1", main, None), ("sp3", wt, Some("C")), ("sp2", wt, Some("B"))], "C", Some("sp3")),
            // No name anywhere: the repository folder's, with the main checkout's avatar.
            (&[("sp1", wt, None), ("sp2", main, None)], "api", Some("sp2")),
            // No main checkout either: the first space's avatar.
            (&[("sp1", wt, None), ("sp2", wt, None)], "api", Some("sp1")),
            // A named main checkout beats a named worktree for the avatar as for the name.
            (&[("sp1", wt, Some("W")), ("sp2", main, Some("M")), ("sp3", main, Some("N"))], "M", Some("sp2")),
            (&[], "api", None),
        ];
        for (spaces, name, shown) in table {
            let facts: Vec<SpaceFact> = spaces
                .iter()
                .map(|(id, top, given)| {
                    let sp = space(id, "api", top, "b", None);
                    given.map_or(sp.clone(), |n| named(sp, n))
                })
                .collect();
            let t = make(&facts, &[], &[ProjectRef { id: "/src/api/.git".into(), name: "api".into(), repo: "/src/api".into() }], &[]);
            assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref(), t.groups[0].repo_name.as_str()), (name, shown, "api"), "{spaces:?}");
        }
    }

    /// Only spaces of the repository that are rows of it count: not a work item's (a worker's space is rundr's), not a lead's
    /// (it is not a row at all), not one on a machine or outside any repository.
    #[test]
    fn a_work_items_space_or_a_space_elsewhere_does_not_name_a_project() {
        let worker = named(space("spw1", "rundr", "/src/rundr-wt-w1", "feat", None), "w1-feat");
        let items = [item("w1", "rundr", "feat", "spw1")];
        let t = make(&[worker.clone(), space("sp2", "rundr", "/src/rundr", "main", None)], &items, &[], &[]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref()), ("rundr", Some("sp2")), "named after the folder, shown by the main checkout");
        // Only the worker's space is open: the project has a name of its own folder's and no avatar.
        let t = make(&[worker], &items, &[], &[]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref()), ("rundr", None));
        let elsewhere = named(loose("sp3", Some("devbox")), "Remote");
        assert_eq!(make(&[elsewhere], &[], &[], &[]).groups.len(), 0, "a machine's space makes no project");
    }

    /// A lead folder or work items with no space open: the folder's name, and the hue its repository's id gives it.
    #[test]
    fn a_project_with_no_space_is_called_by_its_folder_and_has_a_hue_of_its_own() {
        let t = make(&[], &[], &[ProjectRef { id: "/src/infra/.git".into(), name: "infra".into(), repo: "/src/infra".into() }], &[]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].label.as_str(), t.groups[0].space.as_deref(), t.groups[0].tone), ("infra", "infra", None, tone("/src/infra/.git")));
        let t = make(&[], &[item("w1", "rundr", "b", "spx")], &[], &[]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref(), t.groups[0].tone), ("rundr", None, tone(&t.groups[0].id)));
        let t = make(&[], &[], &[], &[("rundr", "idle")]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref(), t.groups[0].tone), ("rundr", None, tone("/src/rundr/.git")));
    }

    /// The hue is a pure function of the repository's id: pinned here for known paths, so a build that changes the hash
    /// (and with it every no-space project's colour) fails. It never depends on the display name, on a space appearing or
    /// being named, or on another project of the same name.
    #[test]
    fn a_no_space_projects_hue_is_stable_and_comes_from_its_repository_not_its_name() {
        for (id, hue) in [("/src/infra/.git", "ansi6"), ("/src/ledger/.git", "ansi3"), ("/work/infra/.git", "ansi5"), ("/work/ledger/.git", "ansi2"), ("/work/atlas/.git", "ansi4"), ("/src/api/.git", "ansi6")] {
            assert_eq!(tone(id), hue, "{id}");
            assert!(PALETTE.contains(&tone(id)));
        }
        let folders = [ProjectRef { id: "/src/infra/.git".into(), name: "infra".into(), repo: "/src/infra".into() }, ProjectRef { id: "/src/ledger/.git".into(), name: "ledger".into(), repo: "/src/ledger".into() }];
        let (a, b) = (make(&[], &[], &folders, &[]), make(&[], &[], &folders, &[]));
        assert_eq!(a, b, "the same tree twice");
        assert_ne!(a.groups[0].tone, a.groups[1].tone, "two space-less projects tell apart where the hash allows");
        // Two projects with one name and one folder name in two places: each its own hue, from its own path.
        let same = [ProjectRef { id: "/one/api/.git".into(), name: "api".into(), repo: "/one/api".into() }, ProjectRef { id: "/two/api/.git".into(), name: "api".into(), repo: "/two/api".into() }];
        let t = make(&[], &[], &same, &[]);
        assert_eq!((t.groups[0].tone, t.groups[1].tone), (tone("/one/api/.git"), tone("/two/api/.git")));
        // A space appearing for the project: its name and colour take over (the header reads `space`), the hue stays what it was
        // (it is the fallback, not state), and renaming the space moves no hue.
        let sp = named(space("sp1", "infra", "/src/infra", "main", None), "Plumbing");
        let t = make(&[sp.clone()], &[], &folders[..1], &[]);
        assert_eq!((t.groups[0].name.as_str(), t.groups[0].space.as_deref(), t.groups[0].tone), ("Plumbing", Some("sp1"), tone("/src/infra/.git")));
        let t = make(&[named(sp, "Else")], &[], &folders[..1], &[]);
        assert_eq!(t.groups[0].tone, tone("/src/infra/.git"));
    }

    /// Two repositories whose spaces carry one name are told apart on the header: by the repository folder when they differ,
    /// else by the folder the repository is in. Keys come from the repository, so a rename moves no key.
    #[test]
    fn projects_called_the_same_are_told_apart_and_a_rename_changes_no_key() {
        let a = named(space("sp1", "api", "/src/api", "main", None), "Billing");
        let mut b = named(space("sp2", "billing-api", "/src/billing-api", "main", None), "Billing");
        let t = make(&[a.clone(), b.clone()], &[], &[], &[]);
        assert_eq!(t.groups.iter().map(|g| (g.name.as_str(), g.label.as_str(), g.key.as_str())).collect::<Vec<_>>(), [("Billing", "Billing (api)", "api"), ("Billing", "Billing (billing-api)", "billing-api")]);
        // The same folder name in two places: the place tells them apart.
        let mut c = a.clone();
        c.id = "sp3".into();
        c.top = Some("/two/api".into());
        c.project = Some(ProjectRef { id: "/two/api/.git".into(), name: "api".into(), repo: "/two/api".into() });
        let t = make(&[a.clone(), c], &[], &[], &[]);
        assert_eq!(t.groups.iter().map(|g| g.label.as_str()).collect::<Vec<_>>(), ["Billing (src)", "Billing (two)"]);
        // Renaming one of them: it is its own name, with no suffix, and keys stay.
        b.name = "Payments".into();
        let t = make(&[a, b], &[], &[], &[]);
        assert_eq!(t.groups.iter().map(|g| (g.label.as_str(), g.key.as_str())).collect::<Vec<_>>(), [("Billing", "api"), ("Payments", "billing-api")]);
    }

    /// A row's name is its space's: the header says the project's, which is the main checkout's space's name, so that row says nothing more.
    #[test]
    fn rows_carry_the_names_the_header_does_not_say() {
        let t = make(&[named(space("sp1", "api", "/src/api", "main", None), "Gateway"), named(space("sp2", "api", "/src/api-wt", "fix", None), "Hotfix")], &[], &[], &[]);
        let g = &t.groups[0];
        assert_eq!(g.name, "Gateway");
        let rows: Vec<(&str, bool)> = g.rows.iter().map(|r| (r.name.as_str(), r.named)).collect();
        assert_eq!(rows, [("Gateway", true), ("Hotfix", true)], "the rows know their names; the sidebar leaves out the header's");
    }

    #[test]
    fn the_screen_order_is_headers_leads_and_rows_pinned_first_and_the_keyboard_walks_it() {
        let mut two = space("sp3", "rundr", "/src/rundr-wt-b", "b", Some("idle"));
        two.agents.push(agent("sp3", 1, "working"));
        let spaces = [space("sp1", "rundr", "/src/rundr", "main", Some("idle")), space("sp2", "core", "/src/core", "main", Some("idle")), two, loose("sp4", None)];
        let t = make(&spaces, &[], &[], &[("rundr", "idle")]);
        let order = |urgency, pin: &'static str| {
            let entries = screen(&t, urgency, &no_review, &|r: &Row| r.space.as_deref() == Some(pin));
            (space_order(&entries), agent_order(&entries))
        };
        let (spaces_, agents_) = order(false, "none");
        assert_eq!(spaces_, ["sp-rundr", "sp1", "sp3", "sp2", "sp4"], "the lead's space, its rows, the next project, Other");
        assert_eq!(agents_, ["lead-rundr", "t-sp1-0", "t-sp3-0", "t-sp3-1", "t-sp2-0"], "a lead first, a space's agents together");
        let (pinned, _) = order(false, "sp3");
        assert_eq!(pinned, ["sp-rundr", "sp3", "sp1", "sp2", "sp4"], "a pin goes first within its project");
        // The urgency view: one flat list, most urgent first (stable inside a class).
        let (urgent, _) = order(true, "none");
        assert_eq!(urgent.first().map(String::as_str), Some("sp3"), "the working one before the idle ones");
        assert_eq!(urgent.len(), 5);
    }

    #[test]
    fn a_blocked_lead_is_an_entry_that_comes_first_in_the_urgency_view() {
        let spaces = [space("sp1", "core", "/src/core", "main", Some("working"))];
        let t = make(&spaces, &[], &[], &[("rundr", "blocked")]);
        let entries = screen(&t, true, &no_review, &|_| false);
        assert!(matches!(entries[0], Entry::Lead(g) if g.name == "rundr"));
    }

    #[test]
    fn attention_classes_rank_blocked_then_comments_then_done_then_working() {
        assert_eq!(class("blocked", None), 0);
        assert_eq!(class("working", Some(ReviewState::Comments)), 1);
        assert_eq!(class("idle", Some(ReviewState::ChecksFailing)), 1);
        assert_eq!(class("done", None), 2);
        assert_eq!(class("", Some(ReviewState::Ready)), 2);
        assert_eq!(class("working", None), 3);
        assert_eq!(class("idle", None), 4);
    }
}
