//! What the Change view's Overview shows of a space's request beyond the sidebar's line: its description, reviewers and checks
//! (`rundr_explain::forge::request_details`, read-only like every forge call here).
//!
//! The same schedule as the looks, in the same `Watcher`: nothing is read until the Overview of the space has been shown (`want`), then when
//! the watcher's own look says the request moved (its head commit, its checks, its review state or its draft and conflict flags: [`DetailKey`])
//! and when "Refresh" is pressed. Reads share the looks' in-flight cap ([`MOST_RUNNING`]), their back-off after a failure and their rule that a
//! forge whose CLI is missing or not logged in is not asked again before a refresh, and run on threads of their own. With **Watch merge
//! requests** off nothing is read except by a refresh, which asks the forge for the branch's request itself (the watcher has none then).

use super::*;
use rundr_explain::forge::RequestDetails;

impl Rundr {
    /// The reads to start now (see [`Watcher::plan_details`]); none under `--scene`, which never calls a forge.
    pub fn details_starts(&mut self, now: Instant) -> Vec<(String, Look, Option<u64>)> {
        if crate::scenes::requested() {
            return Vec::new();
        }
        // The Overview in front is the one being read: a space shows it for the first time, or again after a restart.
        let shown = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == rundr_change::Mode::Overview)).map(str::to_owned);
        if let Some(id) = shown {
            self.requests.want_details(&id, false);
        }
        let wants = self.request_wants();
        let watching = self.settings.watch_requests;
        self.requests.plan_details(&wants, now, watching)
    }

    /// Starts the reads that are due, each on a thread of its own.
    pub fn poll_request_details(&mut self) {
        let now = Instant::now();
        for (id, look, number) in self.details_starts(now) {
            let lookup = self.requests.details_lookup;
            self.host.spawn("rundr-request-details", move |host| {
                let result = lookup(Path::new(&look.top), number);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_details_answered(&id, &look, result, Instant::now()));
            });
        }
    }

    /// A read ended: what it found is kept, and the Overview shows it.
    pub fn request_details_answered(&mut self, id: &str, look: &Look, result: Result<Option<RequestDetails>, ForgeError>, now: Instant) {
        self.requests.finish_details(id, look, result, now);
    }

    /// What the space's Overview has of its request.
    pub fn request_detail(&self, space: &str) -> Option<&Detail> {
        self.requests.detail(space)
    }

    /// The details a space has, when it has read them.
    pub fn request_details_of(&self, space: &str) -> Option<&RequestDetails> {
        self.requests.detail(space).and_then(|d| d.details.as_ref())
    }
}
