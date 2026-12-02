//! Freshness: the pane looks at the disk again while it is in front and the window is active, and when it is shown or the window is focused. There is no
//! watcher (a recursive one on a repository with tens of thousands of folders is what this is not), only one pass over what the pane has open:
//!
//! - **each open file** is looked at (its size and modified time against the ones it was read with). One that changed is read again silently while its reader
//!   is near its top ([`RELOAD_KEEP`]), and otherwise shows the chip "Changed on disk · Reload", for the reader chooses when the text moves under them; one
//!   that is gone from the disk keeps what was read and says "Deleted on disk";
//! - **each open folder** is listed again when its own time moved, so a file made or removed shows;
//! - **git's status** is asked again.
//!
//! Every [`POLL`](super::POLL) seconds at most, one job at a time; none in a scene (a script runs `files.refresh` to ask for one).

use super::pass::{self, Effect, Event};
use super::list::{self, Listing};
use super::load::Check;
use super::safe::{self, Place};
use super::tabs::{Notice, Stamp};
use super::tree::Dir;
use crate::state::Rundr;
use rune::Tx;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// How far from its top a reader may have scrolled (in points, three lines of the code view) and still have the file read again under them.
pub const RELOAD_KEEP: f32 = 72.0;

/// What the disk says of an open file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Same,
    Changed,
    Gone,
}

/// A file's tab, as the worker needs to look at it.
struct Open {
    path: String,
    real: Option<PathBuf>,
    stamp: Option<Stamp>,
}

/// How `seen` compares what the disk has with what was read.
pub fn compare(read: Option<Stamp>, now: Option<Stamp>) -> Seen {
    match (read, now) {
        (_, None) => Seen::Gone,
        (Some(a), Some(b)) if a == b => Seen::Same,
        (None, Some(_)) => Seen::Same,
        _ => Seen::Changed,
    }
}

fn look(root: &std::path::Path, open: &Open) -> Option<Stamp> {
    let real = match &open.real {
        Some(r) => r.clone(),
        None => match safe::resolve(root, &open.path) {
            Ok(Place::Inside(p) | Place::Outside(p)) => p,
            Err(_) => return None,
        },
    };
    let meta = fs::metadata(real).ok()?;
    Some(Stamp { len: meta.len(), modified: meta.modified().ok() })
}

/// What a pass found.
struct Found {
    files: Vec<(String, Seen)>,
    dirs: Vec<(String, Result<Listing, String>)>,
    status: list::Status,
}

impl Rundr {
    /// Asks for a look at the disk at the next turn of the poll.
    pub fn files_refresh_soon(&mut self, space: &str) {
        if let Some(p) = self.files.panes.get_mut(space) {
            pass::step(&mut p.refresh, Event::Soon);
        }
    }

    /// The window's turn: a look at the disk if one is due. True when something changed.
    pub fn poll_files(&mut self, tx: &mut Tx) -> bool {
        let now = tx.clock();
        self.poll_files_at(now, tx)
    }

    pub fn poll_files_at(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.files_follow(tx);
        // A pane that a restart left in front is made.
        if let Some(space) = self.files_front().map(str::to_owned)
            && !self.files.panes.contains_key(&space)
        {
            if self.open_files(Some(space.clone()), tx).is_err()
                && let Some(ui) = self.ui.files.get_mut(&space)
            {
                (ui.open, ui.front) = (false, false);
            }
            changed = true;
        }
        // What the person set in Settings that decides what the tree lists.
        self.files_apply_settings(tx);
        let Some(space) = self.files_front().map(str::to_owned) else { return changed };
        // The filter's field is the pane's: its text narrows the tree.
        if self.files.panes.get(&space).is_some_and(|p| p.filter.text != p.tree.query) {
            self.files_filter_changed(&space, tx);
            changed = true;
        }
        if let Some(act) = self.files.panes.get_mut(&space).and_then(|p| p.seq.lapse(now)) {
            self.files_act(act, tx);
            changed = true;
        }
        if let Some(due) = self.files.panes.get(&space).and_then(|p| p.seq.due()) {
            tx.wake_at(due);
        }
        if crate::scenes::requested() || !self.window_active {
            return changed;
        }
        self.files_turn(&space, now, tx) || changed
    }

    /// One pass over what the pane has open, now. True when the pass ran inline (a scene or a test) and changed something the pane draws; a pass on a worker says
    /// so when it lands, and says nothing if the disk is as the pane has it.
    pub fn files_refresh_now(&mut self, space: &str, now: f64, tx: &mut Tx) -> bool {
        let Some(pane) = self.files.panes.get_mut(space) else { return false };
        pass::step(&mut pane.refresh, Event::Soon);
        self.files_turn(space, now, tx)
    }

    /// The pass machine's turn at `now`: what it asks for is done (a pass, a wake for the next one). True when a pass ran inline and changed something the pane draws.
    fn files_turn(&mut self, space: &str, now: f64, tx: &mut Tx) -> bool {
        let Some(pane) = self.files.panes.get_mut(space) else { return false };
        let mut changed = false;
        for effect in pass::step(&mut pane.refresh, Event::Turn { now }) {
            match effect {
                Effect::Look => changed |= self.files_look(space, tx),
                Effect::WakeIn(secs) => tx.wake_after(Duration::from_secs_f64(secs)),
            }
        }
        changed
    }

    /// One pass over what the pane has open, begun (the machine has it running): the disk is looked at off the UI thread, and what it found lands in `files_fresh_landed`.
    fn files_look(&mut self, space: &str, tx: &mut Tx) -> bool {
        let Some(pane) = self.files.panes.get_mut(space) else { return false };
        let root = pane.root.clone();
        let (hidden, ignored) = (pane.tree.show_hidden, pane.tree.show_ignored);
        let tabs: Vec<Open> = pane.tabs.list.iter().map(|t| Open { path: t.path.clone(), real: t.real.clone(), stamp: t.stamp }).collect();
        // The folders that are open and read, and the root: each with the listing it has, to see whether its own time moved.
        let mut dirs: Vec<(String, Option<Listing>)> = Vec::new();
        for rel in std::iter::once(String::new()).chain(pane.tree.expanded.iter().cloned()) {
            if let Some(Dir::Ready(l)) = pane.tree.dirs.get(&rel) {
                dirs.push((rel, Some(l.clone())));
            }
        }
        let space = space.to_owned();
        self.files_check("rundr-files-fresh", tx, move || {
            let files = tabs.iter().map(|t| (t.path.clone(), compare(t.stamp, look(&root, t)))).collect();
            let dirs = dirs
                .into_iter()
                .filter(|(rel, had)| had.as_ref().is_none_or(|l| list::changed_since(&root, rel, l)))
                .map(|(rel, _)| {
                    let listed = list::list(&root, &rel, hidden, ignored);
                    (rel, listed)
                })
                .collect();
            let found = Found { files, dirs, status: list::status(&root) };
            Box::new(move |s: &mut Rundr, tx: &mut Tx| s.files_fresh_landed(&space, found, tx)) as Check
        })
    }

    /// Lands a pass. True when something the pane draws is different now: the git letters, a file's chip, a folder's listing, a file read again.
    fn files_fresh_landed(&mut self, space: &str, found: Found, tx: &mut Tx) -> bool {
        let mut reread = Vec::new();
        let mut changed = false;
        {
            let Some(pane) = self.files.panes.get_mut(space) else { return false };
            pass::step(&mut pane.refresh, Event::Landed);
            if pane.status != found.status {
                pane.status = found.status;
                changed = true;
            }
            for (path, seen) in found.files {
                let Some(i) = pane.tabs.find(&path) else { continue };
                let tab = &mut pane.tabs.list[i];
                let notice = match seen {
                    Seen::Gone => Some(Notice::Gone),
                    Seen::Same if tab.notice == Some(Notice::Gone) => {
                        reread.push(path);
                        continue;
                    }
                    Seen::Same => continue,
                    // A reader near the top is not moved by it; one further down is asked.
                    Seen::Changed if tab.scroll.get()[0] <= RELOAD_KEEP => {
                        reread.push(path);
                        continue;
                    }
                    Seen::Changed => Some(Notice::Changed),
                };
                if tab.notice != notice {
                    tab.notice = notice;
                    changed = true;
                }
            }
            let mut need = Vec::new();
            for (rel, listed) in found.dirs {
                match listed {
                    Ok(listing) => {
                        let same = matches!(pane.tree.dirs.get(&rel), Some(Dir::Ready(l)) if l.entries == listing.entries);
                        if same {
                            if let Some(Dir::Ready(l)) = pane.tree.dirs.get_mut(&rel) {
                                l.stamp = listing.stamp;
                            }
                        } else {
                            need.extend(pane.tree.landed(&rel, listing));
                            changed = true;
                        }
                    }
                    Err(_) if !rel.is_empty() => {
                        pane.tree.dirs.remove(&rel);
                        pane.tree.expanded.remove(&rel);
                        pane.tree.rebuild();
                        changed = true;
                    }
                    Err(why) => {
                        if !matches!(pane.tree.dirs.get(&rel), Some(Dir::Failed(had)) if *had == why) {
                            pane.tree.dirs.insert(rel, Dir::Failed(why));
                            pane.tree.rebuild();
                            changed = true;
                        }
                    }
                }
            }
            for dir in need {
                self.files_ensure_dir(space, &dir, tx);
            }
        }
        // A file read again shows its loading state until it lands.
        changed |= !reread.is_empty();
        for path in reread {
            self.files_read(space, &path, false, tx);
        }
        self.files_remember(space);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn stamp(len: u64, secs: u64) -> Option<Stamp> {
        Some(Stamp { len, modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)) })
    }

    #[test]
    fn a_stamp_that_differs_is_a_change_and_none_is_a_file_that_is_gone() {
        assert_eq!(compare(stamp(1, 1), stamp(1, 1)), Seen::Same);
        assert_eq!(compare(stamp(1, 1), stamp(2, 1)), Seen::Changed, "its size");
        assert_eq!(compare(stamp(1, 1), stamp(1, 2)), Seen::Changed, "its time");
        assert_eq!(compare(stamp(1, 1), None), Seen::Gone);
        assert_eq!(compare(None, stamp(1, 1)), Seen::Same, "a read that has not landed has nothing to differ from");
        assert_eq!(compare(Some(Stamp { len: 1, modified: None }), Some(Stamp { len: 1, modified: None })), Seen::Same, "a file system with no times is told by its size");
    }
}
