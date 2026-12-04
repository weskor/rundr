//! The request's existing discussion (its review threads), read for the Change view's Review and Overview: `rundr_explain::forge::discussions`,
//! read-only like every forge call here, and where each thread sits against the view's diff (`rundr_explain::discussion::place_in_repo`).
//!
//! The same schedule as the details, in the same `Watcher`: nothing is read until Review or the Overview of the space has been shown (`want`), then
//! when the watcher's own look of the request says it moved in a way a thread can ([`TalkKey`]: the head commit, or the count and last edit of the
//! comments, which the watcher's fingerprint carries), when the view's range changed (the threads are placed again, not read again), and when
//! "Refresh" is pressed. Reads share the looks' in-flight cap ([`MOST_RUNNING`]), their back-off after a failure and their rule that a forge whose
//! CLI is missing or not logged in is not asked again before a refresh, and run on threads of their own. With **Watch merge requests** off nothing
//! is read except by a refresh, which asks the forge for the branch's request itself. Threads are never stored in `notes.json`.

use super::*;
use rundr_change::discuss::Range;
use rundr_change::watcher::discussion::{Done, Job, work};
use std::collections::HashMap;

impl Rundr {
    /// The reads to start now (see [`Watcher::plan_talks`]); none under `--scene`, which never calls a forge. The view of the space in front, in
    /// Review or the Overview, is the one that wants its threads.
    pub fn talk_starts(&mut self, now: Instant) -> Vec<Job> {
        if crate::scenes::requested() {
            return Vec::new();
        }
        let shown = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| matches!(v.mode, rundr_change::Mode::Review | rundr_change::Mode::Overview))).map(str::to_owned);
        if let Some(id) = shown {
            self.requests.want_talk(&id, false);
        }
        let wants = self.request_wants();
        let ranges: HashMap<String, Range> = self.changes.iter().filter_map(|(id, v)| v.all_ref().subject.index.as_ref().map(|i| (id.clone(), (i.base.clone(), i.head.clone())))).collect();
        let watching = self.settings.watch_requests;
        self.requests
            .plan_talks(&wants, &ranges, now, watching)
            .into_iter()
            .map(|(space, look, number, reuse)| {
                let index = self.changes.get(&space).and_then(|v| v.all_ref().subject.index.clone());
                Job { space, look, number, reuse, index }
            })
            .collect()
    }

    /// Starts the reads that are due, each on a thread of its own, and takes what has landed into the views.
    pub fn poll_request_discussions(&mut self) -> bool {
        let now = Instant::now();
        for Job { space, look, number, reuse, index } in self.talk_starts(now) {
            let seams = self.requests.talk_seams;
            self.host.spawn("rundr-request-discussion", move |host| {
                let result = work(seams, Path::new(&look.top), number, reuse, index);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_talk_answered(&space, &look, result, Instant::now()));
            });
        }
        self.sync_talks()
    }

    /// A read ended: what it found is kept, and the views take it.
    pub fn request_talk_answered(&mut self, id: &str, look: &Look, result: Result<Done, ForgeError>, now: Instant) {
        self.requests.finish_talk(id, look, result, now);
        self.sync_talks();
    }

    /// Puts each space's threads into its view of the range, where the view does not have this version of them (a new answer, another range, the
    /// setting changed). Whether any view changed.
    pub fn sync_talks(&mut self) -> bool {
        let shown = self.settings.change_discussion;
        let mut changed = false;
        let ids: Vec<String> = self.requests.talks.keys().cloned().collect();
        for id in ids {
            let Some(t) = self.requests.talks.get(&id) else { continue };
            let host = self.requests.found.get(&id).map(|i| i.host.clone()).unwrap_or_default();
            let Some(v) = self.changes.get_mut(&id) else { continue };
            changed |= v.all_mut().discuss_sync(t, &host, shown);
        }
        changed
    }
}
