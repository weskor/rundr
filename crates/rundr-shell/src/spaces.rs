//! What the sidebar's spaces list knows, ported from herdr-app's `defaults/mods/spaces/main.js`: worktree spaces nested under their main checkout's space (`ordered`), the words after a
//! space's name (`tail`), machine groups, and how a space moves in the list: a checkout with its worktrees as one block, a worktree among its checkout's (`shift`, `relocate`). The nesting
//! is what git says of each space's folder and is not stored; the order of the spaces is the model's (`Model::move_block`), which is what the shared document keeps. Pure data in, rows out.

use rundr_core::model::FolderInfo;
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
    /// The folder it is in, counted from 1 in the order of the folders; 0: none (`space_folders::Folders::place`). Read of a row of the first level: a nested worktree is where its checkout is.
    pub folder: usize,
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
/// folder is that repository's own checkout). A worktree whose main checkout is not a space stays where it is. The spaces in no folder come first, then folder by folder.
pub fn ordered(items: &[Item]) -> Vec<Placed> {
    let mains: HashSet<(Option<&str>, &str)> = items.iter().filter(|i| i.shown && !i.linked()).filter_map(Item::repo).collect();
    let nested = |i: &Item| i.linked() && i.repo().is_some_and(|r| mains.contains(&r));
    let mut out: Vec<Vec<Placed>> = Vec::new();
    let mut placed: HashSet<(Option<&str>, &str)> = HashSet::new();
    for (n, item) in items.iter().enumerate() {
        if !item.shown || nested(item) {
            continue;
        }
        out.push(vec![Placed { item: n, tree: false }]);
        let Some(repo) = item.repo().filter(|_| !item.linked()) else {
            continue;
        };
        if !placed.insert(repo) {
            continue;
        }
        let block = out.last_mut().expect("the checkout was just added");
        block.extend(items.iter().enumerate().filter(|(_, k)| k.shown && nested(k) && k.repo() == Some(repo)).map(|(k, _)| Placed { item: k, tree: true }));
    }
    out.sort_by_key(|block| items[block[0].item].folder);
    out.concat()
}

/// The row of `rows` a nested row hangs under: the checkout row above it.
fn parent_row(rows: &[Placed], at: usize) -> Option<usize> {
    rows[..at].iter().rposition(|r| !r.tree).filter(|_| rows[at].tree)
}

/// The rows that move as one with row `at`: a checkout with the worktrees nested under it, a nested row alone (as indexes of `rows`).
fn block(rows: &[Placed], at: usize) -> std::ops::Range<usize> {
    let end = if rows[at].tree { at + 1 } else { at + 1 + rows[at + 1..].iter().take_while(|r| r.tree).count() };
    at..end
}

/// The rows that row `at` may be put beside (itself among them): its machine's checkouts, whatever folder they are in, or the worktrees nested under one checkout. Order is one per machine and one per
/// checkout: a row does not move into another level, into another machine, or inside another checkout's block.
fn level(items: &[Item], rows: &[Placed], at: usize) -> Vec<usize> {
    let (machine, tree, parent) = (items[rows[at].item].machine, rows[at].tree, parent_row(rows, at));
    (0..rows.len()).filter(|&k| rows[k].tree == tree && items[rows[k].item].machine == machine && parent_row(rows, k) == parent).collect()
}

/// The rows that take turns with row `at` one place at a time: those of its [`level`] in the same folder.
fn turns(items: &[Item], rows: &[Placed], at: usize) -> Vec<usize> {
    let folder = |k: usize| items[rows[k].item].folder;
    level(items, rows, at).into_iter().filter(|&k| rows[at].tree || folder(k) == folder(at)).collect()
}

/// The space at the head of the block `item` is in: the checkout a nested worktree hangs under, else itself.
pub fn head_of(rows: &[Placed], item: usize) -> usize {
    let at = rows.iter().position(|r| r.item == item);
    at.and_then(|at| parent_row(rows, at)).map_or(item, |p| rows[p].item)
}

/// Whether a drag of `item`'s row has another row to land beside.
pub fn can_relocate(items: &[Item], rows: &[Placed], item: usize) -> bool {
    rows.iter().position(|r| r.item == item).is_some_and(|at| level(items, rows, at).len() > 1)
}

/// The items of the block row `at` heads, in the list's order.
pub fn block_items(rows: &[Placed], at: usize) -> Vec<usize> {
    rows[block(rows, at)].iter().map(|r| r.item).collect()
}

/// What moving `item` one place up or down in the list does: the block it moves (the item itself and the worktrees under it), the block it lands beside, and whether before it. `None` at the ends.
pub struct Shift {
    pub moving: Vec<usize>,
    pub beside: Vec<usize>,
    pub before: bool,
}

/// Which way `item` can move in the list, one place at a time: `(up, down)`.
pub fn can_shift(items: &[Item], rows: &[Placed], item: usize) -> (bool, bool) {
    let Some(at) = rows.iter().position(|r| r.item == item) else { return (false, false) };
    let peers = turns(items, rows, at);
    let me = peers.iter().position(|&k| k == at).unwrap_or(0);
    (me > 0, me + 1 < peers.len())
}

/// The move of `item` one place `up` or down among the rows it takes turns with; `None` at an end (or for a space the list does not show).
pub fn shift(items: &[Item], rows: &[Placed], item: usize, up: bool) -> Option<Shift> {
    let at = rows.iter().position(|r| r.item == item)?;
    let peers = turns(items, rows, at);
    let me = peers.iter().position(|&k| k == at)?;
    let next = if up { peers.get(me.checked_sub(1)?)? } else { peers.get(me + 1)? };
    Some(Shift { moving: block_items(rows, at), beside: block_items(rows, *next), before: up })
}

/// The move of `item` to the place of `target` (a drop): the two must take turns (`level`): a checkout among the checkouts of its machine, a worktree among the worktrees of its
/// checkout. `before`: it lands before `target`'s block, else after it.
pub fn relocate(items: &[Item], rows: &[Placed], item: usize, target: usize, before: bool) -> Result<Shift, String> {
    let at = |i: usize| rows.iter().position(|r| r.item == i).ok_or("that space is not in the list");
    let (a, b) = (at(item)?, at(target)?);
    if !level(items, rows, a).contains(&b) {
        return Err("a space moves among the spaces of its own level: a checkout among the checkouts, a worktree among its checkout's worktrees".into());
    }
    Ok(Shift { moving: block_items(rows, a), beside: block_items(rows, b), before })
}

/// The words after a space's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tail {
    /// `repository · branch`, each only where the name does not already say it.
    pub place: String,
    pub ahead: u32,
    pub behind: u32,
}

impl Tail {
    /// The lines a row's tooltip starts with: where the space is, and how far it is from its upstream.
    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = (!self.place.is_empty()).then(|| self.place.clone()).into_iter().collect();
        out.extend((self.ahead > 0).then(|| format!("{} ahead of its upstream", self.ahead)));
        out.extend((self.behind > 0).then(|| format!("{} behind its upstream", self.behind)));
        out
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

/// A space as [`twin_notes`] compares it.
#[derive(Clone, Copy, Debug)]
pub struct Named<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub folder: &'a str,
    /// The branch its folder is on, where git has said.
    pub branch: Option<&'a str>,
}

/// What tells spaces of one name apart, for each id whose name another space has too (case aside): the first of its folder's parent (`Billing` in `~/acme/billing` and `~/personal/billing` read
/// `acme` and `personal`), its branch and its folder's own name that none of its twins has and that is not the name itself. A space with none gets none: there is nothing a row can say.
pub fn twin_notes(spaces: &[Named]) -> HashMap<String, String> {
    let last = |path: &std::path::Path| path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    let words = |s: &Named| {
        let path = std::path::Path::new(s.folder);
        [path.parent().map(last).unwrap_or_default(), s.branch.unwrap_or_default().to_owned(), last(path)]
    };
    let mut out = HashMap::new();
    for s in spaces {
        let twins: Vec<[String; 3]> = spaces.iter().filter(|o| o.id != s.id && o.name.eq_ignore_ascii_case(s.name)).map(words).collect();
        if twins.is_empty() {
            continue;
        }
        let own = words(s).into_iter().enumerate().find(|(n, w)| !w.is_empty() && !w.eq_ignore_ascii_case(s.name) && twins.iter().all(|t| t[*n] != *w));
        out.extend(own.map(|(_, w)| (s.id.to_owned(), w)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn spaces_of_one_name_are_told_apart_by_parent_folder_then_branch_then_folder_and_a_lone_name_gets_nothing() {
        let of = |id, name, folder, branch| Named { id, name, folder, branch };
        let notes = twin_notes(&[
            of("a", "Billing", "/w/acme/billing", None),
            of("b", "billing", "/w/personal/billing", None),
            of("c", "rundr", "/w/rundr", Some("main")),
            of("d", "docs", "/w/x/docs", Some("main")),
            of("e", "docs", "/w/x/docs", Some("main")),
            of("g1", "egg", "/w/egg", Some("egg")),
            of("g2", "egg", "/w/egg-2", Some("egg-fix")),
            of("g3", "egg", "/w/egg-3", Some("egg")),
        ]);
        let mut got: Vec<(&str, &str)> = notes.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        got.sort_unstable();
        // `c` has a name of its own; `d` and `e` are the same folder on the same branch; `g1` has nothing its name does not say, and its twins say what they are.
        assert_eq!(got, [("a", "acme"), ("b", "personal"), ("g2", "egg-fix"), ("g3", "egg-3")]);
    }

    fn info(name: &str, branch: Option<&str>, repo: &str, linked: bool) -> FolderInfo {
        FolderInfo { name: name.into(), branch: branch.map(str::to_owned), repo: repo.into(), linked, ..Default::default() }
    }

    fn item(info: Option<&FolderInfo>) -> Item<'_> {
        Item { machine: None, info, shown: true, folder: 0 }
    }

    fn shape(rows: &[Placed]) -> Vec<(usize, bool)> {
        rows.iter().map(|r| (r.item, r.tree)).collect()
    }

    /// The spaces of a test: id, machine and what git says of its folder (a checkout of repository `repo`, a worktree of it, or nothing).
    /// A space of the test: id, machine and git's word (the repository, and whether it is a worktree).
    type Fixture = (&'static str, Option<&'static str>, Option<(&'static str, bool)>);
    const WORLD: &[Fixture] = &[
        ("a", None, Some(("/a", false))),
        ("a1", None, Some(("/a", true))),
        ("b", None, Some(("/b", false))),
        ("a2", None, Some(("/a", true))),
        ("c", None, None),
        ("lone", None, Some(("/gone", true))),
        ("vps/x", Some("vps"), Some(("/x", false))),
        ("vps/x1", Some("vps"), Some(("/x", true))),
        ("vps/y", Some("vps"), None),
    ];

    fn model() -> rundr_core::model::Model {
        let mut m = rundr_core::model::Model::default();
        for (id, machine, _) in WORLD {
            let local = rundr_core::mirror::local(id, *machine);
            let tab = rundr_core::model::Tab::new(&format!("t-{local}"), "", &format!("p-{local}"), &format!("term-{local}"));
            m.add_space(id, local, &format!("/{local}"), tab);
            m.space_mut(id).unwrap().machine = machine.map(str::to_owned);
        }
        m.order_spaces();
        m
    }

    fn infos() -> HashMap<String, FolderInfo> {
        WORLD.iter().filter_map(|(id, _, git)| git.map(|(repo, linked)| ((*id).to_owned(), info(id, Some("main"), &format!("{repo}/.git"), linked)))).collect()
    }

    /// The list as the sidebar draws it: `(space, the checkout it hangs under)`, top to bottom.
    fn drawn(m: &rundr_core::model::Model, infos: &HashMap<String, FolderInfo>) -> Vec<(String, Option<String>)> {
        let items: Vec<Item> = m.spaces.iter().map(|sp| Item { machine: sp.machine.as_deref(), info: infos.get(&sp.id), shown: true, folder: 0 }).collect();
        let rows = ordered(&items);
        rows.iter().enumerate().map(|(k, r)| (m.spaces[r.item].id.clone(), parent_row(&rows, k).map(|p| m.spaces[rows[p].item].id.clone()))).collect()
    }

    fn apply(m: &mut rundr_core::model::Model, plan: Result<Shift, String>) -> Result<(), String> {
        let plan = plan?;
        let ids = |v: &[usize]| v.iter().map(|&i| m.spaces[i].id.clone()).collect::<Vec<_>>();
        let (moving, beside) = (ids(&plan.moving), ids(&plan.beside));
        m.move_block(&moving, &beside, plan.before)
    }

    /// Moves of a checkout (with its worktrees), of a worktree, of a space with no repository, of the other machine's: what is asked, and what the list looks like after, if it was done.
    /// Whatever is asked, no space is lost or doubled, none changes machine, none leaves its checkout, and the order is what a reload reads back.
    #[test]
    fn a_move_keeps_every_space_on_its_machine_under_its_checkout_and_the_order_survives_a_reload() {
        use rundr_core::mirror::Document;
        enum Ask {
            Drop(&'static str, &'static str, bool),
            Shift(&'static str, bool),
        }
        let table: &[(&str, Ask, Option<&[&str]>)] = &[
            ("a checkout goes after the next one, its worktrees with it", Ask::Drop("a", "b", false), Some(&["b", "a", "a1", "a2", "c", "lone", "vps/x", "vps/x1", "vps/y"])),
            ("a checkout goes before the one above it", Ask::Drop("b", "a", true), Some(&["b", "a", "a1", "a2", "c", "lone", "vps/x", "vps/x1", "vps/y"])),
            ("a checkout shifts down past a block of two worktrees", Ask::Shift("a", false), Some(&["b", "a", "a1", "a2", "c", "lone", "vps/x", "vps/x1", "vps/y"])),
            ("a worktree among its checkout's worktrees", Ask::Drop("a1", "a2", false), Some(&["a", "a2", "a1", "b", "c", "lone", "vps/x", "vps/x1", "vps/y"])),
            ("a space with no repository moves to the front", Ask::Drop("c", "a", true), Some(&["c", "a", "a1", "a2", "b", "lone", "vps/x", "vps/x1", "vps/y"])),
            ("a worktree whose checkout is no space is a level-one row", Ask::Shift("lone", true), Some(&["a", "a1", "a2", "b", "lone", "c", "vps/x", "vps/x1", "vps/y"])),
            ("a machine's block is moved inside the machine", Ask::Shift("vps/x", false), Some(&["a", "a1", "a2", "b", "c", "lone", "vps/y", "vps/x", "vps/x1"])),
            ("the first of its level cannot go up", Ask::Shift("a", true), None),
            ("the last of its level cannot go down", Ask::Shift("a2", false), None),
            ("a worktree does not leave its checkout for another level", Ask::Drop("a1", "b", true), None),
            ("a checkout does not go inside another's block", Ask::Drop("b", "a1", true), None),
            ("a space does not change machine", Ask::Drop("c", "vps/y", true), None),
            ("the other machine's worktree does not land among the local ones", Ask::Drop("vps/x1", "a1", true), None),
        ];
        let infos = infos();
        for (what, ask, want) in table {
            let mut m = model();
            let before = drawn(&m, &infos);
            let machines: HashMap<String, Option<String>> = m.spaces.iter().map(|sp| (sp.id.clone(), sp.machine.clone())).collect();
            let items: Vec<Item> = m.spaces.iter().map(|sp| Item { machine: sp.machine.as_deref(), info: infos.get(&sp.id), shown: true, folder: 0 }).collect();
            let rows = ordered(&items);
            let at = |id: &str| m.spaces.iter().position(|sp| sp.id == id).unwrap();
            let plan = match ask {
                Ask::Drop(id, target, before) => relocate(&items, &rows, at(id), at(target), *before),
                Ask::Shift(id, up) => shift(&items, &rows, at(id), *up).ok_or_else(|| "at the end".to_owned()),
            };
            let done = apply(&mut m, plan);
            assert_eq!(done.is_ok(), want.is_some(), "{what}");
            let after = drawn(&m, &infos);
            if let Some(want) = want {
                assert_eq!(after.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), *want, "{what}");
            } else {
                assert_eq!(after, before, "{what}: a refusal changes nothing");
            }
            // Nothing lost or doubled, nobody on another machine, every worktree under the checkout it was under.
            let mut ids: Vec<&str> = m.spaces.iter().map(|sp| sp.id.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), WORLD.len(), "{what}");
            assert!(m.spaces.iter().all(|sp| machines[&sp.id] == sp.machine), "{what}");
            let parent = |list: &[(String, Option<String>)], id: &str| list.iter().find(|(i, _)| i == id).unwrap().1.clone();
            assert!(WORLD.iter().all(|(id, ..)| parent(&before, id) == parent(&after, id)), "{what}");
            // The order is the document's: it comes back from what is written, machine by machine.
            let mut reloaded = rundr_core::model::Model::default();
            for machine in [None, Some("vps")] {
                let doc: Document = serde_json::from_str(&serde_json::to_string(&Document::capture(&m, machine)).unwrap()).unwrap();
                doc.replace(&mut reloaded, machine);
            }
            assert_eq!(drawn(&reloaded, &infos), after, "{what}: after a reload");
        }
    }

    #[test]
    fn the_same_repository_path_on_two_machines_is_two_repositories() {
        let main = info("app", Some("main"), "/w/app/.git", false);
        let wt = info("app", Some("fix"), "/w/app/.git", true);
        let items = [item(Some(&main)), Item { machine: Some("vps"), info: Some(&wt), shown: true, folder: 0 }];
        assert_eq!(shape(&ordered(&items)), [(0, false), (1, false)]);
    }
}
