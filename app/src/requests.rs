//! The merge request watcher: each space of this computer whose folder is a checkout on a branch with a GitHub or GitLab `origin` has
//! the open request of that branch watched in the background (`rundr_explain::forge`, read-only `gh` and `glab`), so the sidebar's request line
//! needs no `herdr-mr-watch` terminal.
//!
//! `Watcher` is the schedule and the memory, with no I/O and a clock passed in: when a space is polled, how many polls run, how a failure backs
//! off, when a rate limit pauses and a missing CLI or login stops, when a request is given up on, and what is worth telling the person. `Rundr`'s
//! methods at the end start the polls on worker threads (as `change::probe_chips` does for chips) and turn what the watcher says into toasts, the
//! sidebar's words and, where the space asks for it, a line typed into its agent (`tell`).
//!
//! The design is t3code's watch (MIT, T3 Tools Inc.: `apps/server/src/orchestration-v2/PullRequestWatchReactor.ts`), kept where it is better than
//! rundr's was: a poll of a request it knows asks the forge for a cheap **fingerprint** first (state, mergeability, head commit, time of the last
//! update, the pipeline's figures, approvals, how many comments) and reads everything only when the fingerprint moved, or every [`FULL_EVERY`]
//! because fingerprints miss some edits; a rate limit pauses the host (30 s, doubling to 15 minutes) and is no failure; 8 hard failures in a row
//! stop watching that request until `requests.refresh` ([`GIVE_UP_AFTER`]); and the events between two reads (`forge::events`) are what is told.

use crate::state::Rundr;
use rundr_explain::forge::events::Event;
use rundr_explain::forge::{self, ForgeError, RequestInfo};
use rune::Tx;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub mod ask;
mod details;
pub mod discussion;
pub(crate) mod records;
pub mod tell;
pub mod send;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
pub(crate) mod send_support;
pub use rundr_change::watcher::{Look, Notice, Reply, Watcher, cli_words};
pub use rundr_change::watcher::details::Detail;

impl Rundr {
    /// The engine polls for this window: it is the one poller. A watcher that has taken the engine's facts forgets that it ever polled for itself: it starts again when no engine runs.
    pub fn engine_polls(&self) -> bool {
        self.automations.as_ref().is_some_and(|a| a.client.polls_requests())
    }

    /// The spaces that can have a request, with what each is: on this computer, in a checkout, on a branch.
    pub fn request_wants(&self) -> Vec<(String, Look)> {
        self.model
            .spaces
            .iter()
            .filter(|sp| !self.change_is_remote(&sp.id))
            .filter_map(|sp| {
                let info = self.model.space_info(sp)?;
                let branch = info.branch.clone().filter(|_| !info.repo.is_empty())?;
                let top = if info.top.is_empty() { self.folder_for(&sp.id) } else { info.top.clone() };
                Some((sp.id.clone(), Look { top, branch, head: info.head.clone() }))
            })
            .collect()
    }

    /// The polls to start now (see [`Watcher::plan`]); none under `--scene`, which never calls a forge, and none with the setting off.
    pub fn request_starts(&mut self, now: Instant) -> Vec<(String, Look)> {
        self.requests.note_window(self.window_active, now);
        if crate::scenes::requested() {
            return Vec::new();
        }
        if !self.settings.watch_requests {
            self.requests.clear();
            return Vec::new();
        }
        // The engine is the one poller while it runs: this watcher reads what it found ([`Rundr::take_engine_requests`]) and asks the forge nothing.
        if self.engine_polls() {
            return Vec::new();
        }
        let wants = self.request_wants();
        self.requests.plan(&wants, now)
    }

    /// The engine's side of the one poller: tells it which spaces this window shows (at start, when they change and once a minute while it is open: it polls for as long as it hears), and takes what
    /// it found since the last look. Whether anything the views show changed.
    fn take_engine_requests(&mut self, now: Instant) -> bool {
        if !self.settings.watch_requests || crate::scenes::requested() {
            return false;
        }
        let wants = self.request_wants();
        let keys: Vec<String> = wants.iter().filter_map(|(space, _)| self.automations.as_ref()?.key_of.get(space).cloned()).collect();
        let at = rundr_service::system_now();
        if self.requests.awake(now) && self.requests.said_at.is_none_or(|said| at - said >= rundr_automations::requests::SAY_EVERY) {
            self.requests.said_at = Some(at);
            self.say_watch(keys.clone(), false);
        }
        let Some(a) = self.automations.as_ref() else { return false };
        let Some(facts) = a.client.request_facts() else { return false };
        if self.requests.taken == Some(facts.at) {
            return false;
        }
        self.requests.taken = Some(facts.at);
        let facts = facts.clone();
        let mut notices = Vec::new();
        for (space, look) in &wants {
            let Some(key) = self.automations.as_ref().and_then(|a| a.key_of.get(space)).cloned() else { continue };
            if let Some(fact) = facts.workspaces.get(&key).filter(|f| f.branch == look.branch) {
                notices.extend(self.requests.adopt(space, fact, now));
            }
        }
        self.tell_notices(notices);
        true
    }

    /// Tells the engine which workspaces this window shows, off the UI thread (a call to a socket may wait): `refresh` reads every request again now.
    fn say_watch(&self, keys: Vec<String>, refresh: bool) {
        let root = rundr_automations::store::Store::at_home(&rundr_settings::home_dir()).root().to_owned();
        self.host.spawn("rundr-watch", move |_host| {
            let _ = rundr_automations::client::say_watch(&root, keys, refresh, rundr_service::system_now());
        });
    }

    /// Starts the polls that are due, each on a thread of its own, and wakes nothing: the answer is posted when it lands. Whether anything the
    /// view shows changed (an event's words that were shown long enough).
    pub fn poll_requests(&mut self) -> bool {
        let now = Instant::now();
        let expired = self.requests.expire(now);
        let taken = self.engine_polls() && self.take_engine_requests(now);
        for (id, look) in self.request_starts(now) {
            let ask = self.requests.ask(&id, now);
            let probe = self.requests.probe;
            self.host.spawn("rundr-request", move |host| {
                let result = probe(Path::new(&look.top), &ask);
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_answered(&id, &look, result, Instant::now()));
            });
        }
        self.poll_request_details();
        let landed = self.poll_request_discussions();
        expired || landed || taken
    }

    /// A poll ended: what it found is kept, and the person is told what the watcher says: a toast and a system notification for each event. (The agent is told by an automation:
    /// `poll_automations` takes this poll's read from the watcher.)
    pub fn request_answered(&mut self, id: &str, look: &Look, result: Result<Reply, ForgeError>, now: Instant) {
        if !self.settings.watch_requests {
            return;
        }
        let notices = self.requests.finish(id, look, result, now);
        self.tell_notices(notices);
    }

    /// What the watcher decided is worth telling: a toast and a system notification for each event, and the one about a CLI that is missing or signed out.
    fn tell_notices(&mut self, notices: Vec<Notice>) {
        for notice in notices {
            match notice {
                Notice::Cli { forge, host, missing } => self.toast(cli_words(forge, host.as_deref(), missing), "", false, None),
                Notice::Event { space, info, event } => {
                    let name = self.model.space(&space).map(|sp| self.model.space_name(sp, &self.home())).unwrap_or_else(|| space.clone());
                    let title = format!("{name}: {} {}", forge::reference(&info), event.words());
                    let body = match &event {
                        Event::ChecksFailed { .. } | Event::ChecksFinished { .. } => rundr_automations::legacy::line_of(&event, info.forge),
                        _ => rundr_automations::text::clean(&info.title, 200),
                    };
                    if self.settings.notifications && self.settings.alert_choice(rundr_settings::alerts::Kind::of_event(&event).id()).notify {
                        crate::alerts::notify(&format!("request-{}", info.number), &title, &body, rundr_service::notify::Goes::Space(space.clone()), &rundr_core::listing::space_group(&space), false);
                    }
                    self.toast(title, body, event.is_bad(), None);
                }
            }
        }
    }

    /// The request a space has, from the native watcher.
    pub fn request_info(&self, space: &str) -> Option<&RequestInfo> {
        self.requests.found.get(space)
    }

    /// The words of the latest event of a space's request, while they are shown, and how long ago it happened: `(words, age)`. The Overview
    /// puts them after the request's state word (`checks failing · review from alice 2m ago`), muted: an event never replaces the state.
    pub fn request_event(&self, space: &str) -> Option<(&str, Duration)> {
        let now = Instant::now();
        self.requests.latest_of(space, now).map(|l| (l.words.as_str(), now.saturating_duration_since(l.at)))
    }

    /// The latest event's words of every space that has them, for the sidebar's lines.
    pub fn request_events(&self) -> HashMap<String, (String, bool, bool)> {
        let now = Instant::now();
        self.requests.found.keys().filter_map(|id| self.requests.latest_of(id, now).map(|l| (id.clone(), (l.words.clone(), l.bad, l.good)))).collect()
    }

    /// `requests.refresh`: look at every space now.
    pub fn refresh_requests(&mut self) -> Result<(), String> {
        // The Overview in front reads its request again, whatever the setting says: it is the one thing a refresh can do with watching off. So does
        // Review once it has a diff to place the threads of the discussion against.
        let overview = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == rundr_change::Mode::Overview)).map(str::to_owned);
        let reading = self.change_front().filter(|id| self.changes.get(*id).is_some_and(|v| v.mode == rundr_change::Mode::Overview || (v.mode == rundr_change::Mode::Review && v.ready_to_read()))).map(str::to_owned);
        if let Some(id) = &overview {
            self.requests.want_details(id, true);
        }
        if let Some(id) = &reading {
            self.requests.want_talk(id, true);
        }
        if !self.settings.watch_requests {
            return if reading.is_some() { Ok(()) } else { Err("Watching requests is off: turn on Watch requests in Settings".into()) };
        }
        // What was learned of each host (which reads it takes, whether `glab` is signed in to it) is asked again.
        forge::glab::forget_reads(None);
        self.requests.refresh();
        // The engine is the one poller while it runs: it is asked to read every request again.
        if self.engine_polls() {
            let keys: Vec<String> = self.request_wants().iter().filter_map(|(space, _)| self.automations.as_ref()?.key_of.get(space).cloned()).collect();
            self.say_watch(keys, true);
        }
        Ok(())
    }

    /// The address to open for a space's request: the forge's, https, and on the origin's own host.
    pub fn request_url(&self, space: &str) -> Result<String, String> {
        if let Some(info) = self.request_info(space) {
            return info.openable_url().map(str::to_owned).ok_or_else(|| format!("{:?} is not an https address on {}, so it is not opened", info.url, info.host));
        }
        // With watching off a refresh of the Overview still reads the request: its address opens the same way.
        let details = self.request_details_of(space).ok_or("this space has no request to open")?;
        details.openable_url().map(str::to_owned).ok_or_else(|| format!("{:?} is not an https address on {}, so it is not opened", details.url, details.host))
    }

    /// Opens a space's request in the browser, as a link in a terminal opens.
    pub fn open_request(&mut self, space: &str) -> Result<(), String> {
        let url = self.request_url(space)?;
        crate::hosts::overview::open_url(&url);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_change::watcher::fixture::*;
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;

    /// A window over a folder of its own with the `change-review` scene's spaces: `sp1` a worktree on `feature/hunk-signatures`, `sp2` on `main`.
    fn window(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
        let home = rundr_testkit::tmp::Tmp::new(&format!("requests-{name}"));
        rundr_settings::set_test_home(home.to_path_buf());
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
        let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "change-review").unwrap();
        build(&mut s);
        s.settings.notifications = false;
        (s, home)
    }

    #[test]
    fn the_spaces_to_watch_are_the_local_ones_in_a_checkout_on_a_branch_and_the_commit_is_part_of_the_question() {
        let (mut s, _home) = window("wants");
        s.model.folder_info.get_mut("t1").unwrap().head = "a1".into();
        let wants = s.request_wants();
        assert_eq!(wants.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
        assert_eq!(wants[0].1, Look { top: "/work/rundr-wt-signatures".into(), branch: "feature/hunk-signatures".into(), head: "a1".into() });
        // A detached head, a folder that is no repository and a space on another machine are not asked about.
        s.model.folder_info.get_mut("t3").unwrap().branch = None;
        s.model.folder_info.get_mut("t1").unwrap().repo.clear();
        assert!(s.request_wants().is_empty());
        s.model.folder_info.get_mut("t1").unwrap().repo = "/work/rundr/.git".into();
        s.model.space_mut("sp1").unwrap().machine = Some("vps".into());
        assert!(s.request_wants().is_empty());
    }

    #[test]
    fn a_commit_a_checkout_or_a_new_space_is_looked_at_at_once_and_nothing_else_before_its_time() {
        let (mut s, _home) = window("starts");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        assert_eq!(started.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"], "both at first sight (two at most)");
        let look = started[0].1.clone();
        s.request_answered("sp1", &look, reply(Ok(None)), at(t0, 1));
        s.request_answered("sp2", &started[1].1, reply(Ok(None)), at(t0, 1));
        assert!(s.request_starts(at(t0, 2)).is_empty(), "nothing is due");
        // The folders look found HEAD elsewhere (a commit, a pull): that space is asked again, at once.
        s.model.folder_info.get_mut("t1").unwrap().head = "b2".into();
        assert_eq!(s.request_starts(at(t0, 3)).iter().map(|(id, l)| (id.as_str(), l.head.as_str())).collect::<Vec<_>>(), [("sp1", "b2")]);
    }

    #[test]
    fn with_watch_requests_off_nothing_is_looked_at_and_what_was_found_goes() {
        let (mut s, _home) = window("off");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        let l = started[0].1.clone();
        s.request_answered("sp1", &l, reply(open(565)), at(t0, 1));
        assert!(s.request_info("sp1").is_some());
        s.settings.watch_requests = false;
        assert!(s.request_starts(at(t0, 1000)).is_empty());
        assert!(s.request_info("sp1").is_none(), "the line goes: a running herdr-mr-watch is read again");
        // An answer that was still on its way is not kept either.
        s.request_answered("sp1", &l, reply(open(565)), at(t0, 1001));
        assert!(s.request_info("sp1").is_none());
        // With no view that reads (Review's diff or the Overview) a refresh has nothing to do with watching off: it says so. Review in front has its threads to read
        // (`change::discuss_tests`).
        s.changes.clear();
        assert!(s.refresh_requests().unwrap_err().contains("Watch requests"));
    }

    #[test]
    fn only_an_https_address_on_the_origins_host_opens_and_a_space_with_no_request_says_so() {
        let (mut s, _home) = window("open");
        let mut good = info(Forge::Gitlab, 565, Checks::Passing, Review::Pending);
        good.url = "https://gitlab.com/acme/rundr/-/merge_requests/565".into();
        s.requests.found.insert("sp1".into(), good.clone());
        assert_eq!(s.request_url("sp1"), Ok("https://gitlab.com/acme/rundr/-/merge_requests/565".to_owned()));
        for bad in ["http://gitlab.com/a", "https://gitlab.com.evil.example/a", "https://evil.example/gitlab.com", "https://gitlab.com@evil.example/", "file:///etc/passwd", ""] {
            good.url = bad.into();
            s.requests.found.insert("sp1".into(), good.clone());
            assert!(s.request_url("sp1").unwrap_err().contains("not opened"), "{bad:?}");
        }
        assert!(s.request_url("sp2").unwrap_err().contains("no request"));
        // As a command, a refusal is the command's error, and nothing is opened.
        let answer = s.run_as("request.open", serde_json::json!({ "space": "sp1" }), false, &mut Tx::default());
        assert!(answer["error"].as_str().unwrap().contains("not opened"), "{answer}");
        let none = s.run_as("request.open", serde_json::json!({ "space": "sp2" }), false, &mut Tx::default());
        assert!(none["error"].as_str().unwrap().contains("no request"), "{none}");
    }

    #[test]
    fn a_refresh_with_the_overview_in_front_reads_even_with_watching_off_and_without_it_says_the_setting_is_off() {
        let (mut s, _home) = window("details-refresh");
        s.settings.watch_requests = false;
        s.changes.clear();
        assert!(s.refresh_requests().unwrap_err().contains("Watch requests"), "no view: as before");
        s.changes.insert("sp1".into(), crate::change::ChangeView::new(1));
        s.changes.get_mut("sp1").unwrap().mode = rundr_change::Mode::Overview;
        s.side_put("sp1", rundr_feature_side::State::Open { tabs: rundr_feature_side::Tabs::one(rundr_ui::window::Panel::Changes), focus: rundr_feature_side::Focus::Panel });
        s.model.active = Some("sp1".into());
        assert_eq!(s.refresh_requests(), Ok(()), "the Overview is the one thing a refresh can do");
        let starts: Vec<(String, Option<u64>)> = s.details_starts(Instant::now()).into_iter().map(|(id, _, number)| (id, number)).collect();
        assert_eq!(starts, [("sp1".to_owned(), None)], "the watcher has no request, so the read finds the branch's");
    }
}
