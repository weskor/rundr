//! What the window knows of the terminals that run: the core's record of each, the folder it is in and what git was asked about it, and the ones that are being moved between a pane and none.

use crate::folders::{Folders, Job, Key, Wake};
use rundr_core::hc::Core;
use rundr_core::listing::{self, FolderCheck};
use rundr_core::model::{FolderInfo, Model};
use rundr_core::programs;
use rundr_core::terminal::Terminals;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

pub struct Known {
    /// The core's records of live terminals, by address, with `program` resolved.
    pub live: Terminals,
    /// The addresses in `live`, for the words terminals turn into links (shared with their resolvers).
    addresses: Rc<RefCell<HashSet<String>>>,
    /// The folder each terminal is in.
    pub cwds: HashMap<String, String>,
    checks: HashMap<String, FolderCheck>,
    /// The git looks at those folders, run off the UI thread.
    folders: Folders,
    /// The terminals being kept, parked or adopted: nothing else places them meanwhile.
    pub changing: HashSet<String>,
    /// A terminal being kept in a tab of its own, by address: the new tab's id, which the peek showing it flies into when the tab arrives.
    pub keeping: HashMap<String, String>,
}

fn machine_of(address: &str) -> Option<&str> {
    address.split_once('/').map(|(machine, _)| machine)
}

impl Known {
    /// `wake` is called by the workers when git answered (`answers`).
    pub fn new(wake: Wake) -> Known {
        Known { live: Terminals::new(), addresses: Default::default(), cwds: HashMap::new(), checks: HashMap::new(), folders: Folders::new(wake), changing: HashSet::new(), keeping: HashMap::new() }
    }

    /// The terminals that run now, in place of the ones before.
    pub fn set(&mut self, live: Terminals) {
        *self.addresses.borrow_mut() = live.keys().cloned().collect();
        self.live = live;
    }

    /// The addresses of the terminals that run, kept true to `live` by `set`.
    pub fn addresses(&self) -> Rc<RefCell<HashSet<String>>> {
        self.addresses.clone()
    }

    /// Reads each terminal's live folder and asks git about it where that is due. Whether a terminal moved.
    pub fn track(&mut self, core: Option<&Arc<Core>>, home: &str, window_active: bool) -> bool {
        let mut asked: HashSet<Key> = HashSet::new();
        let mut in_use: HashSet<Key> = HashSet::new();
        let mut moved = false;
        for (address, record) in &self.live {
            // Core's live folder of what runs there (any machine), else the shell's (local: a pid on another machine means nothing here).
            let cwd = record
                .foreground
                .cwd
                .clone()
                .or_else(|| record.pid.filter(|_| machine_of(address).is_none()).and_then(crate::process_cwd::read).map(|p| p.to_string_lossy().into_owned()))
                .or_else(|| record.cwd.clone());
            let Some(cwd) = cwd else { continue };
            let busy = programs::busy(record.status(), &record.program);
            let last = self.checks.get_mut(address);
            let key = (machine_of(address).map(str::to_owned), cwd.clone());
            if listing::recheck(last.as_deref(), &cwd, busy, window_active) {
                moved |= self.cwds.get(address) != Some(&cwd);
                self.cwds.insert(address.clone(), cwd.clone());
                let repo = last.as_ref().is_none_or(|l| l.cwd != cwd || l.repo); // until git says otherwise
                self.checks.insert(address.clone(), FolderCheck { at: Instant::now(), cwd, busy, repo });
                // Another machine's terminal (`vps/t7`): git runs there. Once per machine and folder, however many terminals are there.
                if asked.insert(key.clone()) {
                    self.folders.ask(key.clone(), Job { core: core.cloned(), home: home.to_owned() });
                }
            } else if let Some(last) = last {
                last.busy = busy;
            }
            in_use.insert(key);
        }
        self.checks.retain(|a, _| self.live.contains_key(a));
        self.folders.retain(&in_use);
        moved
    }

    /// The answers the git workers left, in the order they came.
    pub fn answers(&self) -> Vec<crate::folders::Answered> {
        self.folders.take_answers()
    }

    /// What git said about a folder, for every terminal in it. Whether that is new to the model.
    pub fn answered(&mut self, model: &mut Model, machine: Option<&str>, cwd: &str, info: &FolderInfo, repo: bool) -> bool {
        let mut changed = false;
        for (address, _) in self.cwds.iter().filter(|(a, c)| *c == cwd && machine_of(a) == machine) {
            if let Some(check) = self.checks.get_mut(address) {
                check.repo = repo;
            }
            if model.folder_info.get(address) != Some(info) {
                model.folder_info.insert(address.clone(), info.clone());
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_git_says_of_a_folder_goes_to_the_terminals_in_it_on_that_machine_only() {
        let mut known = Known::new(Arc::new(|| {}));
        for (address, cwd) in [("t1", "/garden"), ("t2", "/garden"), ("t3", "/shed"), ("vps/t1", "/garden")] {
            known.cwds.insert(address.into(), cwd.into());
        }
        let (mut model, info) = (Model::default(), FolderInfo { branch: Some("main".into()), ..Default::default() });
        assert!(known.answered(&mut model, None, "/garden", &info, true));
        let mut told: Vec<&String> = model.folder_info.keys().collect();
        told.sort();
        assert_eq!(told, ["t1", "t2"]);
        assert!(!known.answered(&mut model, None, "/garden", &info, true), "the same again is no news");
        assert!(known.answered(&mut model, Some("vps"), "/garden", &info, true));
    }
}
