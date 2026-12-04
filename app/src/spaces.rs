//! What the sidebar's spaces list knows, ported from herdr-app's `defaults/mods/spaces/main.js`: worktree spaces nested
//! under their main checkout's space, the words after a space's name, machine groups (`rundr_core::spaces`), and the request line some worktrees carry (the data of herdr-app's
//! `spaces-mr` mod), what holds a new space back, and the window's commands that move a space. Pure data in, rows out.

use crate::state::Rundr;
use rundr_core::spaces::{Item, Placed, Shift, block_items, can_shift, machine_groups, ordered, relocate, shift};
use rundr_explain::forge::{self, RequestInfo};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Instant;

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

    /// Holds a new space back until git has said where it belongs (`rundr_core::spaces::Held`), and wakes the window when the wait ends.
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

    /// The move `plan` makes of the list as it is now, done.
    fn space_plan(&mut self, plan: impl FnOnce(&[Item], &[Placed]) -> Result<Shift, String>) -> Result<(), String> {
        let items = self.space_items();
        let plan = plan(&items, &ordered(&items))?;
        let ids = |v: &[usize]| v.iter().map(|&i| self.model.spaces[i].id.clone()).collect::<Vec<_>>();
        self.model.move_block(&ids(&plan.moving), &ids(&plan.beside), plan.before)
    }

    fn space_at(&self, id: &str) -> Result<usize, String> {
        self.model.spaces.iter().position(|s| s.id == id).ok_or_else(|| format!("no space {id:?}"))
    }

    /// The space `id` moved to just before or after the block of `target` (`space.move`: what a drop of its row does).
    pub fn space_move(&mut self, id: &str, target: &str, before: bool) -> Result<(), String> {
        let (a, b) = (self.space_at(id)?, self.space_at(target)?);
        self.space_plan(|items, rows| relocate(items, rows, a, b, before))
    }

    /// The space `id` one place up or down among those it takes turns with (`space.shift`).
    pub fn space_shift(&mut self, id: &str, up: bool) -> Result<(), String> {
        let a = self.space_at(id)?;
        self.space_plan(|items, rows| shift(items, rows, a, up).ok_or_else(|| format!("it is already the {} of its level", if up { "first" } else { "last" })))
    }

    /// Whether the space can move up, and whether down, in the list (`space.shift`): the menu's two rows.
    pub fn space_shifts(&self, id: &str) -> (bool, bool) {
        let items = self.space_items();
        self.space_at(id).map_or((false, false), |i| can_shift(&items, &ordered(&items), i))
    }

    /// The ids of the rows that move with the row of `id`: itself first, then the worktrees nested under it.
    pub fn space_block(&self, id: &str) -> Vec<String> {
        let items = self.space_items();
        let rows = ordered(&items);
        let Some(at) = self.space_at(id).ok().and_then(|i| rows.iter().position(|r| r.item == i)) else { return vec![id.to_owned()] };
        block_items(&rows, at).into_iter().map(|i| self.model.spaces[i].id.clone()).collect()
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
