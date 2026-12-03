//! What the sidebar's spaces list knows, ported from herdr-app's `defaults/mods/spaces/main.js`: worktree spaces nested
//! under their main checkout's space, the words after a space's name (repository and branch, only where unusual, with
//! the commits ahead and behind), machine groups, and the request line some worktrees carry (the data of herdr-app's
//! `spaces-mr` mod). Pure data in, rows out.

use crate::state::Rundr;
use rundr_core::model::FolderInfo;
use rundr_explain::forge::{self, RequestInfo};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long a space made while rundr runs waits for git to say where it belongs, so a worktree appears under its
/// repository instead of jumping there (herdr-app's `born`, `spaces/main.js`).
pub const HOLD: Duration = Duration::from_millis(1500);

/// Which spaces the list shows yet. Those there when it first looked are shown; a space made after is shown once git has
/// answered for its folder or `HOLD` has passed.
#[derive(Debug, Default)]
pub struct Held {
    shown: HashSet<String>,
    born: HashMap<String, Instant>,
    started: bool,
    /// A wake-up is on its way (`Rundr::sync` sets and clears it).
    pub armed: bool,
}

impl Held {
    /// Looks at the spaces now, each with whether git has answered for it: the time until the first held space is due, if any.
    pub fn update(&mut self, spaces: &[(&str, bool)], now: Instant) -> Option<Duration> {
        self.shown.retain(|id| spaces.iter().any(|(s, _)| s == id));
        self.born.retain(|id, _| spaces.iter().any(|(s, _)| s == id));
        if !self.started {
            self.started = !spaces.is_empty();
            self.shown.extend(spaces.iter().map(|(id, _)| (*id).to_owned()));
            return None;
        }
        let mut due: Option<Duration> = None;
        for (id, answered) in spaces {
            if self.shown.contains(*id) {
                continue;
            }
            let born = *self.born.entry((*id).to_owned()).or_insert(now);
            let waited = now.saturating_duration_since(born);
            if *answered || waited >= HOLD {
                self.shown.insert((*id).to_owned());
                self.born.remove(*id);
            } else {
                let left = HOLD - waited;
                due = Some(due.map_or(left, |d| d.min(left)));
            }
        }
        due
    }

    /// Before the first look nothing is held.
    pub fn shown(&self, id: &str) -> bool {
        !self.started || self.shown.contains(id)
    }
}

/// A space as the list sees it.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    /// The machine it lives on; `None` for this computer.
    pub machine: Option<&'a str>,
    /// What git said of its folder; `None` until it has (or when it is no repository).
    pub info: Option<&'a FolderInfo>,
    /// Shown yet (`Held`); a space held back is left out of the list.
    pub shown: bool,
}

impl Item<'_> {
    /// The repository this space's folder belongs to, per machine (the same path on two machines is two repositories).
    fn repo(&self) -> Option<(Option<&str>, &str)> {
        self.info.filter(|i| !i.repo.is_empty()).map(|i| (self.machine, i.repo.as_str()))
    }

    fn linked(&self) -> bool {
        self.info.is_some_and(|i| i.linked)
    }
}

/// One row of the list: the space (an index into the items) and whether it is a worktree nested under its main checkout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub item: usize,
    pub tree: bool,
}

/// Spaces in their order, each worktree space moved under its repository's main checkout space (the first space whose
/// folder is that repository's own checkout). A worktree whose main checkout is not a space stays where it is.
pub fn ordered(items: &[Item]) -> Vec<Placed> {
    let mains: HashSet<(Option<&str>, &str)> = items.iter().filter(|i| i.shown && !i.linked()).filter_map(Item::repo).collect();
    let nested = |i: &Item| i.linked() && i.repo().is_some_and(|r| mains.contains(&r));
    let mut out = Vec::new();
    let mut placed: HashSet<(Option<&str>, &str)> = HashSet::new();
    for (n, item) in items.iter().enumerate() {
        if !item.shown || nested(item) {
            continue;
        }
        out.push(Placed { item: n, tree: false });
        let Some(repo) = item.repo().filter(|_| !item.linked()) else {
            continue;
        };
        if !placed.insert(repo) {
            continue;
        }
        out.extend(items.iter().enumerate().filter(|(_, k)| k.shown && nested(k) && k.repo() == Some(repo)).map(|(k, _)| Placed { item: k, tree: true }));
    }
    out
}

/// The words after a space's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tail {
    /// `repository · branch`, each only where the name does not already say it.
    pub place: String,
    pub ahead: u32,
    pub behind: u32,
}

#[cfg(test)]
impl Tail {
    fn is_empty(&self) -> bool {
        self.place.is_empty() && self.ahead == 0 && self.behind == 0
    }
}

/// Only what is unusual: the repository goes when the name already says it (or the row is nested under it), the branch
/// when the name says it or it is `main` or `master` (nearly every space is on one). A detached head is `detached`.
pub fn tail(info: &FolderInfo, tree: bool, name: &str) -> Tail {
    let same = |a: &str| a.eq_ignore_ascii_case(name);
    let raw = info.branch.as_deref().unwrap_or("detached");
    let branch = if same(raw) || matches!(raw, "main" | "master") { "" } else { raw };
    let repo = if tree || same(&info.name) { "" } else { info.name.as_str() };
    let place = [repo, branch].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{b7} ");
    Tail { place, ahead: info.ahead, behind: info.behind }
}

/// A machine's rows under its header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineGroup {
    /// `None` is this computer.
    pub machine: Option<String>,
    pub rows: Vec<Placed>,
}

/// With every space on this computer and no other machine known, the plain list (`None`); else a group per machine: this
/// computer first, then the others by name, including machines the core knows that have no space yet.
pub fn machine_groups(items: &[Item], rows: Vec<Placed>, known: &[&str]) -> Option<Vec<MachineGroup>> {
    let mut remote: Vec<&str> = items.iter().filter_map(|i| i.machine).chain(known.iter().copied()).collect();
    remote.sort_unstable();
    remote.dedup();
    if remote.is_empty() {
        return None;
    }
    let mut groups = vec![MachineGroup { machine: None, rows: Vec::new() }];
    groups.extend(remote.into_iter().map(|m| MachineGroup { machine: Some(m.to_owned()), rows: Vec::new() }));
    for row in rows {
        let machine = items[row.item].machine;
        if let Some(g) = groups.iter_mut().find(|g| g.machine.as_deref() == machine) {
            g.rows.push(row);
        }
    }
    Some(groups)
}

/// What a space's merge request line says: the line under the space (`!565 in review`) and its colour word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub summary: String,
    /// `blocked` (failing), `done` (approved), or anything else (in review).
    pub status: String,
    /// The request's title: in the row's tooltip. Empty for one only a `herdr-mr-watch` terminal reported.
    pub title: String,
    /// Where the request is, when it is safe to open: only the native watcher's, only `https://` on the origin's own host.
    pub url: Option<String>,
}

/// The requests of each space (by space id): what rundr's own watcher found (`requests::Watcher`), with the words of its latest event where there
/// is one (`events`: words, bad, good), and for the spaces it has nothing for (another machine's, or the watcher off) what a still-running
/// `herdr-mr-watch` reports. The native result wins.
///
/// That program's terminal, while it runs in front, has the labels `mr-watch.space`, `mr-watch.summary` and `mr-watch.status` (herdr-app's
/// `spaces-mr` mod reads exactly these). A terminal on another machine (`vps/t7`) names its space as that machine does: the id here carries the
/// machine.
pub fn requests(live: &HashMap<String, Value>, native: &HashMap<String, RequestInfo>, events: &HashMap<String, (String, bool, bool)>) -> HashMap<String, Request> {
    let mut out = HashMap::new();
    for (address, rec) in live {
        let labels = &rec["labels"];
        let (Some(space), Some(summary)) = (labels["mr-watch.space"].as_str().filter(|s| !s.is_empty()), labels["mr-watch.summary"].as_str().filter(|s| !s.is_empty())) else {
            continue;
        };
        let program = rec["foreground"]["argv"][0].as_str().unwrap_or_default();
        // A watcher that died leaves its labels behind.
        if rec["state"] != "live" || !(program == "herdr-mr-watch" || program.ends_with("/herdr-mr-watch")) {
            continue;
        }
        let id = match address.split_once('/') {
            Some((machine, _)) => format!("{machine}/{space}"),
            None => space.to_owned(),
        };
        out.insert(id, Request { summary: summary.to_owned(), status: labels["mr-watch.status"].as_str().unwrap_or_default().to_owned(), ..Default::default() });
    }
    for (id, info) in native {
        // The request's state word always stays (`!565 checks failing`); the latest event's words (`review from alice`, `checks passed`) follow it, for
        // a while (`requests::EVENT_SHOWN`), and say nothing twice. The dot is the state's colour: blocked for failing and conflicts only, done for
        // settled good news, the state's own otherwise.
        let (summary, status) = match events.get(id) {
            Some((words, _, good)) => {
                let state = forge::summary(info);
                (if state.ends_with(words.as_str()) { state } else { format!("{state} \u{b7} {words}") }, if *good { "done" } else { forge::status(info) }.to_owned())
            }
            None => (forge::summary(info), forge::status(info).to_owned()),
        };
        out.insert(id.clone(), Request { summary, status, title: info.title.clone(), url: info.openable_url().map(str::to_owned) });
    }
    out
}

impl Rundr {
    /// The spaces as the list sees them, in the core's order.
    pub fn space_items(&self) -> Vec<Item<'_>> {
        self.model.spaces.iter().map(|sp| Item { machine: sp.machine.as_deref(), info: self.model.space_info(sp), shown: self.held.shown(&sp.id) }).collect()
    }

    /// The spaces' ids in the core's order, as `space_items` has them.
    /// Holds a new space back until git has said where it belongs (`spaces::Held`), and wakes the window when the wait ends.
    pub fn hold_new_spaces(&mut self) {
        let spaces: Vec<(&str, bool)> = self.model.spaces.iter().map(|sp| (sp.id.as_str(), self.model.space_info(sp).is_some())).collect();
        let Some(wait) = self.held.update(&spaces, Instant::now()) else {
            return;
        };
        if self.held.armed {
            return;
        }
        self.held.armed = true;
        self.host.spawn("rundr-hold", move |host| {
            std::thread::sleep(wait);
            host.post(|s, tx| {
                s.held.armed = false;
                s.sync(tx);
            });
        });
    }

    pub fn space_ids(&self) -> Vec<String> {
        self.model.spaces.iter().map(|sp| sp.id.clone()).collect()
    }

    /// The machines the core lists, by name.
    pub fn machine_names(&self) -> Vec<&str> {
        self.machines.iter().filter_map(|m| m["name"].as_str()).collect()
    }

    /// The spaces' ids in the order the sidebar shows them (worktrees under their main checkout, a group per machine):
    /// what the rail's numbers, `space.select` by number and `space.next` / `space.prev` walk.
    pub fn space_order(&self) -> Vec<String> {
        let items = self.space_items();
        let rows = ordered(&items);
        let order: Vec<usize> = match machine_groups(&items, rows.clone(), &self.machine_names()) {
            None => rows.iter().map(|r| r.item).collect(),
            Some(groups) => groups.iter().flat_map(|g| g.rows.iter().map(|r| r.item)).collect(),
        };
        order.into_iter().map(|i| self.model.spaces[i].id.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info(name: &str, branch: Option<&str>, repo: &str, linked: bool) -> FolderInfo {
        FolderInfo { name: name.into(), branch: branch.map(str::to_owned), repo: repo.into(), linked, ..Default::default() }
    }

    fn item(info: Option<&FolderInfo>) -> Item<'_> {
        Item { machine: None, info, shown: true }
    }

    fn shape(rows: &[Placed]) -> Vec<(usize, bool)> {
        rows.iter().map(|r| (r.item, r.tree)).collect()
    }

    #[test]
    fn a_new_space_waits_for_git_or_a_moment_and_the_spaces_there_at_the_start_do_not() {
        let t0 = Instant::now();
        let mut held = Held::default();
        assert!(held.shown("p1"), "before the first look nothing is held");
        assert_eq!(held.update(&[("p1", false), ("p2", false)], t0), None);
        assert!(held.shown("p1") && held.shown("p2"));
        // A space made later is held until git answers for it.
        assert_eq!(held.update(&[("p1", true), ("p2", true), ("p3", false)], t0), Some(HOLD));
        assert!(!held.shown("p3"));
        assert_eq!(held.update(&[("p1", true), ("p2", true), ("p3", false)], t0 + Duration::from_millis(500)), Some(HOLD - Duration::from_millis(500)));
        assert_eq!(held.update(&[("p1", true), ("p2", true), ("p3", true)], t0 + Duration::from_millis(600)), None);
        assert!(held.shown("p3"));
        // Or until the moment has passed, however slow git is. Once shown, a space stays shown.
        held.update(&[("p4", false)], t0 + Duration::from_secs(1));
        assert!(!held.shown("p4"));
        assert_eq!(held.update(&[("p4", false)], t0 + Duration::from_secs(1) + HOLD), None);
        assert!(held.shown("p4") && !held.shown("p1"), "a space that is gone is forgotten");
    }

    #[test]
    fn a_space_held_back_is_left_out_of_the_list_and_what_nests_under_it_stays_out_of_its_place() {
        let main = info("app", Some("main"), "/w/app/.git", false);
        let wt = info("app", Some("fix"), "/w/app/.git", true);
        let held = Item { machine: None, info: Some(&main), shown: false };
        let items = [held, item(Some(&wt))];
        // The worktree has no main checkout shown yet, so it stays a row of its own.
        assert_eq!(shape(&ordered(&items)), [(1, false)]);
        assert_eq!(shape(&ordered(&[item(Some(&main)), item(Some(&wt))])), [(0, false), (1, true)]);
    }

    #[test]
    fn a_worktree_nests_under_its_main_checkout_and_the_spaces_after_it_keep_their_order() {
        let main = info("app", Some("main"), "/w/app/.git", false);
        let wt1 = info("app", Some("fix-a"), "/w/app/.git", true);
        let other = info("api", Some("main"), "/w/api/.git", false);
        let wt2 = info("app", Some("fix-b"), "/w/app/.git", true);
        let items = [item(Some(&wt1)), item(Some(&other)), item(Some(&main)), item(Some(&wt2)), item(None)];
        // Both worktrees go under the main checkout's space, in their own order; "plain" has no repository.
        assert_eq!(shape(&ordered(&items)), [(1, false), (2, false), (0, true), (3, true), (4, false)]);
    }

    #[test]
    fn a_worktree_without_its_main_checkout_in_the_list_stays_where_it_is() {
        let wt = info("app", Some("fix-a"), "/w/app/.git", true);
        let items = [item(None), item(Some(&wt))];
        assert_eq!(shape(&ordered(&items)), [(0, false), (1, false)]);
    }

    #[test]
    fn the_same_repository_path_on_two_machines_is_two_repositories() {
        let main = info("app", Some("main"), "/w/app/.git", false);
        let wt = info("app", Some("fix"), "/w/app/.git", true);
        let items = [item(Some(&main)), Item { machine: Some("vps"), info: Some(&wt), shown: true }];
        assert_eq!(shape(&ordered(&items)), [(0, false), (1, false)]);
    }

    #[test]
    fn the_branch_is_hidden_when_the_name_says_it_or_it_is_main_or_master() {
        let on = |branch: &str| info("herdr", Some(branch), "/w/herdr/.git", false);
        assert_eq!(tail(&on("main"), false, "docs").place, "herdr");
        assert_eq!(tail(&on("master"), false, "docs").place, "herdr");
        assert_eq!(tail(&on("fix/login"), false, "docs").place, "herdr \u{b7} fix/login");
        assert_eq!(tail(&on("Spike"), false, "spike").place, "herdr", "case does not matter");
    }

    #[test]
    fn the_repository_is_hidden_when_the_name_says_it_or_the_row_is_nested() {
        let wt = info("herdr", Some("fix/login"), "/w/herdr/.git", true);
        assert_eq!(tail(&wt, false, "herdr").place, "fix/login");
        assert_eq!(tail(&wt, true, "docs").place, "fix/login");
        assert_eq!(tail(&info("herdr", Some("main"), "/w/herdr/.git", false), false, "herdr").place, "");
    }

    #[test]
    fn a_detached_head_says_so_and_counts_follow_the_branch() {
        let mut detached = info("api", None, "/w/api/.git", false);
        assert_eq!(tail(&detached, false, "api").place, "detached");
        detached.ahead = 2;
        detached.behind = 71;
        let t = tail(&detached, false, "api");
        assert_eq!((t.ahead, t.behind, t.is_empty()), (2, 71, false));
        assert!(tail(&info("api", Some("main"), "/w/api/.git", false), false, "api").is_empty());
    }

    #[test]
    fn machines_group_the_spaces_with_this_computer_first_and_a_machine_with_no_space_has_its_header() {
        let a = info("a", Some("main"), "/a/.git", false);
        let items = [item(Some(&a)), Item { machine: Some("vps"), info: None, shown: true }];
        let rows = ordered(&items);
        assert_eq!(machine_groups(&items, rows.clone(), &[]).map(|g| g.len()), Some(2));
        let groups = machine_groups(&items, rows, &["nas", "vps"]).unwrap();
        let shape: Vec<_> = groups.iter().map(|g| (g.machine.as_deref(), g.rows.len())).collect();
        assert_eq!(shape, [(None, 1), (Some("nas"), 0), (Some("vps"), 1)]);
        // Every space here and no other machine known: no headers.
        assert_eq!(machine_groups(&items[..1], ordered(&items[..1]), &[]), None);
    }

    #[test]
    fn a_running_watcher_names_the_request_of_its_space_and_a_dead_one_says_nothing() {
        let watcher = |state: &str, program: &str| {
            json!({ "state": state, "foreground": { "argv": [program] },
                    "labels": { "mr-watch.space": "p3", "mr-watch.summary": "!565 in review", "mr-watch.status": "idle" } })
        };
        let live: HashMap<String, Value> = [
            ("t9".to_owned(), watcher("live", "/Users/me/.local/bin/herdr-mr-watch")),
            ("vps/t2".to_owned(), watcher("live", "herdr-mr-watch")),
            ("t4".to_owned(), watcher("exited", "herdr-mr-watch")),
            ("t5".to_owned(), watcher("live", "zsh")),
            ("t6".to_owned(), json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] }, "labels": {} })),
        ]
        .into();
        let found = requests(&live, &HashMap::new(), &HashMap::new());
        assert_eq!(found.len(), 2);
        assert_eq!(found["p3"], Request { summary: "!565 in review".into(), status: "idle".into(), ..Default::default() });
        assert!(found.contains_key("vps/p3"), "a machine's watcher names its space with the machine in front");
    }

    fn native(forge: rundr_explain::model::Forge, number: u64, url: &str, checks: forge::Checks, review: forge::Review) -> RequestInfo {
        RequestInfo {
            number,
            forge,
            host: "gitlab.com".into(),
            title: "Retry the deploy".into(),
            url: url.into(),
            draft: false,
            checks,
            review,
            conflicts: false,
            target_branch: "main".into(),
            head_sha: None,
        }
    }

    #[test]
    fn the_native_result_wins_and_a_watchers_labels_are_read_for_the_spaces_it_has_nothing_for() {
        use forge::{Checks, Review};
        use rundr_explain::model::Forge;
        let watcher = json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] },
                "labels": { "mr-watch.space": "p3", "mr-watch.summary": "!1 in review", "mr-watch.status": "idle" } });
        let other = json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] },
                "labels": { "mr-watch.space": "p4", "mr-watch.summary": "!2 in review", "mr-watch.status": "idle" } });
        let live: HashMap<String, Value> = [("t9".to_owned(), watcher), ("t8".to_owned(), other)].into();
        let mine: HashMap<String, RequestInfo> = [
            ("p3".to_owned(), native(Forge::Gitlab, 565, "https://gitlab.com/a/b/-/merge_requests/565", Checks::Failing, Review::Pending)),
            ("p5".to_owned(), native(Forge::Github, 12, "https://evil.example/a/b/pull/12", Checks::Passing, Review::Approved)),
        ]
        .into();
        let found = requests(&live, &mine, &HashMap::new());
        assert_eq!(found.len(), 3);
        // The native watcher's request replaces the label's for the same space, with its title and address.
        assert_eq!(
            found["p3"],
            Request { summary: "!565 checks failing".into(), status: "blocked".into(), title: "Retry the deploy".into(), url: Some("https://gitlab.com/a/b/-/merge_requests/565".into()) }
        );
        // The label's, where the native watcher has nothing: unchanged, and with nothing to open.
        assert_eq!(found["p4"], Request { summary: "!2 in review".into(), status: "idle".into(), title: String::new(), url: None });
        // An address off the origin's host is still a request line, and is not openable.
        assert_eq!((found["p5"].summary.as_str(), found["p5"].status.as_str(), found["p5"].url.clone()), ("#12 approved", "done", None));
        // The watcher off: the labels alone, as before.
        assert_eq!(requests(&live, &HashMap::new(), &HashMap::new()).len(), 2);
    }
}
