//! Reviewing one commit at a time. The Change view shows one source: "All changes" (the range `merge-base..HEAD`, as ever) or one commit of
//! it, against its first parent. A commit's view is a [`ChangeView`] like the range's, with its own session (`<parent12>..<sha12>`, made
//! through `rundr_explain::store`), so everything Review has works in it. While one is shown it is the space's view (`Rundr.changes`), and the
//! range's view is parked inside it ([`ChangeView::parked`]); the keys, the rows, the dwell, the notes and the search therefore act on what is
//! on screen without knowing about sources, and only what is the range's (its load, its refresh, its walkthrough, the sidebar's chip) goes to
//! [`ChangeView::all_ref`] and [`ChangeView::all_mut`].
//!
//! **Reading adds up.** An added line of the range was written by one commit of it (`git blame`, [`rundr_explain::blame`]); the same line is in
//! that commit's diff. A line read in one view counts as read in the other, and only that (`rundr_explain::credit`): a line a later commit
//! rewrote has the later commit as its origin, and removed lines are never credited. Credits are not stored. They are made again from the
//! origins whenever either side was read ([`ChangeView::refresh_credits`], run by the poll), so a rebase, which changes the origins, cannot leave
//! a stale one; a commit session whose commit has left the range is kept on disk and credits nothing.
//!
//! **What is loaded when.** The commit list and the origin table are read off the UI thread after the range loads ([`Rundr::change_load_commits`]);
//! the sessions of commits that have something saved come with the table (they have to, to credit the range), and any other commit's session is
//! loaded when it is first opened. The picker therefore ticks a commit it knows to be read: one whose session is loaded.
//!
//! Notes written in a commit's view stay in its session and are shown in All changes too, on the line they map to or, where they map to none,
//! listed under "From commit": see `rundr_explain::credit::map_notes`.
use super::ext::*;
use rundr_change::commits::{Commits, Linked, Listing, Loader, Pick, Saved, Session, Source, link_job, list, load_commit, short};

use rundr_change::cover::Cover;
use rundr_change::notes::Notes;
use super::ChangeView;
use rundr_change::{Loaded, Mode};
use crate::state::{Host, Rundr};
use rune::Tx;
use rundr_explain::commits::CommitInfo;
use std::path::PathBuf;
// ---- what the workers read ------------------------------------------------------------------------------------------------

// ---- the window's side ----------------------------------------------------------------------------------------------------

impl Rundr {
    /// The space's view of its range, whichever source is shown.
    pub(super) fn change_all_mut(&mut self, space: &str) -> Option<&mut ChangeView> {
        self.changes.get_mut(space).map(ChangeView::all_mut)
    }

    /// The view an answer to load `load_id` is for: the space's own, or the range's parked under a commit's.
    pub(super) fn change_for_load(&mut self, space: &str, load_id: u64) -> Option<&mut ChangeView> {
        let v = self.changes.get_mut(space)?;
        if v.subject.load_id == load_id {
            return Some(v);
        }
        v.parked.as_deref_mut().filter(|p| p.subject.load_id == load_id)
    }

    /// Reads the commits of the range for the picker, then where their lines come from, off the UI thread. A scene has its own.
    pub fn change_load_commits(&mut self, space: &str) {
        if crate::scenes::requested() {
            return;
        }
        let Some(v) = self.change_all_mut(space).filter(|v| v.ready_to_read()) else { return };
        let (Some(change), Some(index)) = (v.subject.change.clone(), v.subject.index.clone()) else { return };
        let load_id = v.subject.load_id;
        v.subject.commits = Commits { state: Listing::Loading, ..Commits::default() };
        let root = rundr_settings::home_dir().join("explain");
        let space = space.to_owned();
        self.host.spawn("rundr-change-commits", move |host: Host| {
            let listed = list(&change);
            let commits = listed.clone().unwrap_or_default();
            {
                let space = space.clone();
                host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_commits_listed(&space, load_id, listed, tx));
            }
            if !commits.is_empty() {
                let linked = link_job(&change, &index, &commits, &root);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_commits_linked(&space, load_id, linked));
            }
        });
    }

    /// The commit list arrived. A commit that was shown and is not in the range any more (a rebase): back to All changes, with a toast.
    pub fn change_commits_listed(&mut self, space: &str, load_id: u64, listed: Result<Vec<CommitInfo>, String>, tx: &mut Tx) {
        let root = rundr_settings::home_dir().join("explain");
        let Some(v) = self.change_for_load(space, load_id) else { return };
        match listed {
            Ok(list) => {
                v.subject.commits.total = v.subject.change.as_ref().map_or(list.len(), |c| c.commits.len()).max(list.len());
                v.subject.commits.list = list;
                v.subject.commits.state = Listing::Ready;
                if let Some(change) = &v.subject.change {
                    v.subject.commits.loader = Some(Loader::Git { repo: PathBuf::from(&change.repo_root), root });
                }
            }
            Err(message) => v.subject.commits.state = Listing::Failed(message),
        }
        self.change_commit_gone(space, tx);
    }

    /// The origin table and the saved commit sessions arrived: the credits are made.
    pub fn change_commits_linked(&mut self, space: &str, load_id: u64, linked: Linked) {
        // The commit on screen, if any, is a session the range knows even when nothing of it is saved yet.
        let shown = self.changes.get(space).and_then(ChangeView::commit_session);
        let Some(v) = self.change_for_load(space, load_id) else { return };
        let Linked { table, sessions } = linked;
        v.subject.commits.table = table;
        v.subject.commits.sessions.clear();
        for saved in sessions {
            let Saved { info, index, coverage, notes, dir } = saved;
            let session = Session { cover: Cover::open(&index, coverage, Some(dir.clone())), notes: Notes::open(notes, Some(dir)), index };
            v.subject.commits.sessions.insert(info.sha, session);
        }
        if let Some((sha, session)) = shown.filter(|(sha, _)| v.subject.commits.index_of(sha).is_some()) {
            v.subject.commits.sessions.insert(sha, session);
        }
        v.subject.commits.linked = true;
        v.relink();
    }

    /// Back to All changes when the commit on screen is not one of the range's commits: a refresh moved the range under it.
    pub(super) fn change_commit_gone(&mut self, space: &str, tx: &mut Tx) {
        let gone = self.changes.get(space).and_then(|v| v.commit().filter(|c| v.all_ref().subject.commits.state == Listing::Ready && v.all_ref().subject.commits.index_of(&c.sha).is_none()).cloned());
        if let Some(c) = gone {
            self.change_leave_commit(space, tx);
            self.toast("Back to all changes", format!("Commit {} is not in the range any more.", short(&c.sha)), false, None);
        }
    }

    /// Shows `want` as the space's source. Says why it cannot when the change or its commits are not loaded or the commit is not one of them.
    pub fn change_pick_source(&mut self, space: &str, want: Pick, tx: &mut Tx) -> Result<(), String> {
        match &want {
            Pick::Worktree => return self.change_pick_worktree(space, tx),
            Pick::Since(kind) => return self.change_pick_since(space, *kind, tx),
            // Back to All changes, which a range with no commits has too: the uncommitted changes of a branch with nothing committed yet are the one thing it can leave.
            Pick::All if self.changes.get(space).is_some_and(|v| !v.on_range() && v.all_ref().subject.change.is_some()) => {
                self.change_leave_commit(space, tx);
                return Ok(());
            }
            _ => {}
        }
        let v = self.changes.get(space).filter(|v| v.all_ref().ready_to_read()).ok_or("the change is not loaded")?;
        let all = v.all_ref();
        match want {
            // Taken above: it needs no commits to be read.
            Pick::Worktree | Pick::Since(_) => Ok(()),
            Pick::All => {
                if !v.on_range() {
                    self.change_leave_commit(space, tx);
                }
                Ok(())
            }
            Pick::Commit(sha) => {
                if v.commit().is_some_and(|c| c.sha == sha) {
                    return Ok(());
                }
                if all.subject.commits.state != Listing::Ready {
                    return Err("the commits of the change are still being read".into());
                }
                let info = all.subject.commits.list.iter().find(|c| c.sha == sha).cloned().ok_or_else(|| format!("{} is not one of the first {} commits of the change", short(&sha), rundr_explain::commits::PICKER_MAX))?;
                let (Some(loader), Some(change)) = (all.subject.commits.loader.clone(), all.subject.change.clone()) else { return Err("the change is not loaded".into()) };
                self.changes.loads += 1;
                let load_id = self.changes.loads;
                if let Some(all) = self.change_all_mut(space) {
                    all.subject.commits.pending = Some((sha, load_id));
                }
                match loader {
                    Loader::Fixed(make) => {
                        let loaded = make(&info);
                        self.change_commit_loaded(space, load_id, info, loaded, tx);
                    }
                    Loader::Git { repo, root } => {
                        let space = space.to_owned();
                        self.host.spawn("rundr-change-commit", move |host: Host| {
                            let loaded = load_commit(&repo, &root, &change, &info);
                            host.post(move |s: &mut Rundr, tx: &mut Tx| s.change_commit_loaded(&space, load_id, info, loaded, tx));
                        });
                    }
                }
                Ok(())
            }
        }
    }

    /// A commit's view arrived: it becomes the space's view, the range's parked under it, and its reading and notes are known to the range.
    pub fn change_commit_loaded(&mut self, space: &str, load_id: u64, info: CommitInfo, loaded: Result<Loaded, String>, tx: &mut Tx) {
        let Some(mut cur) = self.changes.remove(space) else { return };
        let asked = cur.all_ref().subject.commits.pending.as_ref().is_some_and(|(sha, id)| *sha == info.sha && *id == load_id);
        if !asked {
            self.changes.insert(space.to_owned(), cur);
            return;
        }
        cur.all_mut().subject.commits.pending = None;
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(message) => {
                self.changes.insert(space.to_owned(), cur);
                self.toast(format!("Could not read commit {}", short(&info.sha)), message, true, None);
                return;
            }
        };
        let (warning, problem) = (loaded.warning.clone(), loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone()));
        let mut all = match cur.parked.take() {
            Some(all) => {
                let _ = (cur.reading.cover.flush(), cur.writing.notes.flush());
                *all
            }
            None => cur,
        };
        let _ = (all.reading.cover.flush(), all.writing.notes.flush());
        let mut view = self.change_fresh_view(load_id);
        view.fill(loaded, None);
        view.subject.source = Source::Commit(info.clone());
        view.mode = all.mode;
        view.browse.tree.card_w = all.browse.tree.card_w;
        view.nav.scroll_box.set(all.nav.scroll_box.get());
        if let Some((sha, session)) = view.commit_session() {
            all.subject.commits.sessions.insert(sha, session);
        }
        all.subject.commits.pending = None;
        all.relink();
        view.parked = Some(Box::new(all));
        self.changes.insert(space.to_owned(), view);
        if let Some(message) = warning {
            self.toast("Coverage will not be saved", message, true, None);
        }
        if let Some(message) = problem {
            self.toast("The walkthrough file could not be read", message, true, None);
        }
        self.change_load_files(space);
        self.change_remember(tx);
    }

    /// Back to All changes: the commit's view goes (what was read and noted in it is written first and stays in its session), and the
    /// range's, where it was left, is the space's again.
    pub fn change_leave_commit(&mut self, space: &str, tx: &mut Tx) {
        let Some(mut cur) = self.changes.remove(space) else { return };
        let Some(all) = cur.parked.take() else {
            self.changes.insert(space.to_owned(), cur);
            return;
        };
        let failed: Vec<(&str, String)> = [("coverage", cur.reading.cover.flush().err()), ("notes", cur.writing.notes.flush().err())].into_iter().filter_map(|(what, e)| e.map(|e| (what, e.to_string()))).collect();
        let mut all = *all;
        // Review or the player is the person's choice, whichever source it was made in.
        all.mode = cur.mode;
        // What was read in the commit is in the range's coverage already (the poll made the credits); make sure of it before the range is drawn.
        all.refresh_credits();
        all.reading.started = false;
        all.forget_movement();
        all.unwatch();
        all.show_cursor(tx);
        self.changes.insert(space.to_owned(), all);
        for (what, message) in failed {
            self.toast(format!("Could not save {what}"), message, true, None);
        }
        self.change_remember(tx);
    }

    /// A step of the walkthrough in a commit's card: All changes comes back, in the player, on that step.
    pub fn change_commit_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        self.change_leave_commit(&space, tx);
        self.change_mode(Mode::Walkthrough, tx);
        self.walk_goto(n, tx);
    }

    /// `]g` and `[g`: the next or the previous source round the ring of All changes, the commits (oldest to newest) and the uncommitted changes while the tree
    /// is dirty (see [`Commits::neighbour`]).
    pub fn change_step_commit(&mut self, forward: bool, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get(&space).filter(|v| v.all_ref().subject.change.is_some()) else { return };
        let all = v.all_ref();
        if all.ready_to_read() && all.subject.commits.state != Listing::Ready {
            return self.toast("Commits", "The commits of the change are still being read.", false, None);
        }
        let to = all.subject.commits.neighbour(&v.subject.source, forward, all.subject.worktree.dirty().is_some());
        if let Err(message) = self.change_pick_source(&space, to, tx) {
            self.toast("Commits", message, false, None);
        }
    }

    /// `space c`: the commit picker, opened over the view.
    pub fn change_open_commits(&mut self, space: &str) -> bool {
        let Some(v) = self.changes.get_mut(space) else { return true };
        v.compose_cancel();
        v.writing.panel = super::Panel::None;
        self.changes.picker.close();
        // What is on disk now: the picker's uncommitted row is as fresh as opening it.
        self.change_probe_uncommitted(space);
        self.changes.commits_pick.open();
        true
    }

    /// `change.commit`: `next`, `prev`, `all`, `worktree` (the uncommitted changes), or a commit by its id (a prefix of at least 4 characters of the id, which names one commit).
    pub fn change_commit_command(&mut self, to: &str, tx: &mut Tx) -> Result<(), String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        match to {
            "next" | "prev" => {
                self.change_step_commit(to == "next", tx);
                Ok(())
            }
            "all" => self.change_pick_source(&space, Pick::All, tx),
            "worktree" => self.change_pick_source(&space, Pick::Worktree, tx),
            rundr_change::since::STOPPED_ID => self.change_pick_source(&space, Pick::Since(rundr_explain::snapshot::Kind::Stopped), tx),
            rundr_change::since::LOOK_ID => self.change_pick_source(&space, Pick::Since(rundr_explain::snapshot::Kind::Look), tx),
            prefix => {
                let all = self.changes.get(&space).map(ChangeView::all_ref).ok_or("the change is not loaded")?;
                let mut found = all.subject.commits.list.iter().filter(|c| prefix.len() >= 4 && c.sha.starts_with(prefix));
                match (found.next(), found.next()) {
                    (Some(c), None) => {
                        let sha = c.sha.clone();
                        self.change_pick_source(&space, Pick::Commit(sha), tx)
                    }
                    (None, _) => Err(format!("change.commit: no commit {prefix:?} in the change: next, prev, all, or at least 4 characters of a commit's id")),
                    _ => Err(format!("change.commit: {prefix:?} names more than one commit")),
                }
            }
        }
    }
}

