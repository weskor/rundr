//! The merge request watcher: each space of this computer whose folder is a checkout on a branch with a GitHub or GitLab `origin` has
//! the open request of that branch looked up in the background (`rundr_explain::forge`, read-only `gh` and `glab`), so the sidebar's
//! request line needs no `herdr-mr-watch` terminal.
//!
//! `Watcher` is the schedule and the memory, with no I/O and a clock passed in: when a space is looked at, how many looks run, how a failure
//! backs off, when a missing CLI stops a forge, when a request's state changed enough to say so. `Rundr`'s methods at the end start the looks
//! on worker threads (as `change::probe_chips` does for chips) and turn what the watcher says into toasts.

use crate::state::Rundr;
use rundr_explain::forge::{self, ForgeError, RequestInfo};
use rundr_explain::model::Forge;
use rune::Tx;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// How often a space with an open request is looked at again, and one without.
pub const OPEN_EVERY: Duration = Duration::from_secs(90);
pub const QUIET_EVERY: Duration = Duration::from_secs(300);
/// The longest wait after failures.
pub const BACKOFF_MAX: Duration = Duration::from_secs(15 * 60);
/// Nothing runs once the window has been inactive for longer than this.
pub const AWAY_LIMIT: Duration = Duration::from_secs(10 * 60);
/// Looks running at once: so forge calls in flight (a look makes its calls one after another).
pub const MOST_RUNNING: usize = 2;

/// What a space's lookup is for: its checkout, branch and the commit it is at. A change of any is a new question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub top: String,
    pub branch: String,
    pub head: String,
}

#[derive(Debug, Default)]
struct Slot {
    /// What the last look that was started was for.
    asked: Option<Look>,
    /// What the space is now (the last `plan`'s want).
    wanted: Option<Look>,
    /// When the next look is due; none: now.
    next: Option<Instant>,
    failures: u32,
    running: bool,
    /// The last answer had a request.
    open: bool,
    /// The forge the last answer or error was about.
    forge: Option<Forge>,
}

/// The wait after `failures` failures in a row: the interval for the space's state, doubled for each, to at most [`BACKOFF_MAX`].
pub fn backoff(failures: u32, open: bool) -> Duration {
    let base = if open { OPEN_EVERY } else { QUIET_EVERY };
    base.saturating_mul(1u32 << failures.min(10)).min(BACKOFF_MAX)
}

/// What the person is told, decided by the watcher and worded by `Rundr`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// A watched request's state became `blocked` or `done`.
    Changed { space: String, info: RequestInfo, status: &'static str },
    /// A forge's CLI is not installed, or not logged in: said once per forge per run.
    Cli { forge: Forge, missing: bool },
}

/// The words of the CLI notice: one quiet toast per forge.
pub fn cli_words(forge: Forge, missing: bool) -> String {
    match (forge, missing) {
        (Forge::Github, true) => "gh is not installed: pull requests are not watched".into(),
        (Forge::Gitlab, true) => "glab is not installed: merge requests are not watched".into(),
        (Forge::Github, false) => "Run `gh auth login` to watch pull requests".into(),
        (Forge::Gitlab, false) => "Run `glab auth login` to watch merge requests".into(),
    }
}

/// How one space's request is looked up: `forge::request_for_branch` in the app. Tests, which must never start `gh`, hold one that finds nothing.
pub type Lookup = fn(&Path) -> Result<Option<RequestInfo>, ForgeError>;

fn finds_nothing(_: &Path) -> Result<Option<RequestInfo>, ForgeError> {
    Ok(None)
}

pub struct Watcher {
    slots: HashMap<String, Slot>,
    running: usize,
    /// Forges that are not asked again until a refresh.
    stopped: Vec<Forge>,
    /// Forges the person has been told about, this run.
    told: Vec<Forge>,
    /// Since when the window has been inactive.
    away_since: Option<Instant>,
    /// The request of each space, as last found (by space id).
    pub found: HashMap<String, RequestInfo>,
    /// The number and colour word each space's request had at its last look; present once the space has been looked at. The first look of
    /// a space only fills this in.
    states: HashMap<String, Option<(u64, &'static str)>>,
    pub lookup: Lookup,
}

impl Default for Watcher {
    fn default() -> Self {
        Watcher {
            slots: HashMap::new(),
            running: 0,
            stopped: Vec::new(),
            told: Vec::new(),
            away_since: None,
            found: HashMap::new(),
            states: HashMap::new(),
            lookup: if cfg!(test) { finds_nothing } else { forge::request_for_branch },
        }
    }
}

impl Watcher {
    /// The window became active or inactive.
    pub fn note_window(&mut self, active: bool, now: Instant) {
        if active {
            self.away_since = None;
        } else if self.away_since.is_none() {
            self.away_since = Some(now);
        }
    }

    /// Whether anything may run: while the window is active, and for [`AWAY_LIMIT`] after it stops being.
    pub fn awake(&self, now: Instant) -> bool {
        self.away_since.is_none_or(|since| now.saturating_duration_since(since) <= AWAY_LIMIT)
    }

    /// The setting is off: nothing found, nothing remembered. What the person was told stays told.
    pub fn clear(&mut self) -> bool {
        let had = !self.found.is_empty();
        *self = Watcher { away_since: self.away_since, told: std::mem::take(&mut self.told), lookup: self.lookup, ..Default::default() };
        had
    }

    /// `requests.refresh`: every space is looked at now, and a forge that was given up on is asked again.
    pub fn refresh(&mut self) {
        self.stopped.clear();
        for slot in self.slots.values_mut() {
            slot.next = None;
            slot.failures = 0;
        }
    }

    #[cfg(test)]
    pub fn is_stopped(&self, forge: Forge) -> bool {
        self.stopped.contains(&forge)
    }

    /// The looks to start now. `wants` is every space that can have a request (a local one, in a checkout, on a branch), with what it is;
    /// a space not in it is forgotten. A space is looked at when it is new, when its [`Look`] changed, and when its interval has run out;
    /// not while its previous look runs, not while its forge is given up on, not past [`MOST_RUNNING`] looks, and not while the window has
    /// been away too long.
    pub fn plan(&mut self, wants: &[(String, Look)], now: Instant) -> Vec<(String, Look)> {
        let keep = |id: &String| wants.iter().any(|(w, _)| w == id);
        // A space that is gone is forgotten; its look that is still running keeps its place until it ends, and is then dropped.
        self.slots.retain(|id, slot| {
            if keep(id) {
                return true;
            }
            slot.wanted = None;
            slot.running
        });
        self.found.retain(|id, _| keep(id));
        self.states.retain(|id, _| keep(id));
        let awake = self.awake(now);
        let mut start = Vec::new();
        for (id, look) in wants {
            let slot = self.slots.entry(id.clone()).or_default();
            // Another branch is another request: the old one goes at once, whether or not a look can start.
            if slot.wanted.as_ref().is_some_and(|w| w.branch != look.branch) {
                self.found.remove(id);
                self.states.remove(id);
            }
            slot.wanted = Some(look.clone());
            if !awake || slot.running || self.running >= MOST_RUNNING || slot.forge.is_some_and(|f| self.stopped.contains(&f)) {
                continue;
            }
            let changed = slot.asked.as_ref() != Some(look);
            if changed || slot.next.is_none_or(|due| now >= due) {
                slot.asked = Some(look.clone());
                slot.running = true;
                self.running += 1;
                start.push((id.clone(), look.clone()));
            }
        }
        start
    }

    /// A look ended. Its notices, if any; an answer for a space that has since gone elsewhere is dropped.
    pub fn finish(&mut self, id: &str, look: &Look, result: Result<Option<RequestInfo>, ForgeError>, now: Instant) -> Vec<Notice> {
        let Some(slot) = self.slots.get_mut(id).filter(|s| s.running) else { return Vec::new() };
        slot.running = false;
        self.running = self.running.saturating_sub(1);
        match &slot.wanted {
            None => {
                self.slots.remove(id);
                return Vec::new();
            }
            Some(w) if w.branch != look.branch => {
                slot.next = None;
                return Vec::new();
            }
            Some(_) => {}
        }
        let mut notices = Vec::new();
        match result {
            Ok(Some(info)) => {
                slot.failures = 0;
                slot.open = true;
                slot.forge = Some(info.forge);
                slot.next = Some(now + OPEN_EVERY);
                let now_state = (info.number, forge::status(&info));
                // Only a request that was already being watched, and only into a state worth saying.
                let before = self.states.insert(id.to_owned(), Some(now_state)).flatten();
                let changed = before.is_some_and(|(number, status)| number == now_state.0 && status != now_state.1);
                if changed && matches!(now_state.1, "blocked" | "done") {
                    notices.push(Notice::Changed { space: id.to_owned(), info: info.clone(), status: now_state.1 });
                }
                self.found.insert(id.to_owned(), info);
            }
            Ok(None) => {
                slot.failures = 0;
                slot.open = false;
                slot.next = Some(now + QUIET_EVERY);
                self.found.remove(id);
                self.states.insert(id.to_owned(), None);
            }
            Err(error) => {
                slot.failures += 1;
                slot.forge = error.forge().or(slot.forge);
                slot.next = Some(now + backoff(slot.failures, slot.open));
                let (forge, missing) = match error {
                    ForgeError::MissingCli(f) => (f, true),
                    ForgeError::NotLoggedIn(f) => (f, false),
                    _ => return notices,
                };
                if !self.stopped.contains(&forge) {
                    self.stopped.push(forge);
                }
                if !self.told.contains(&forge) {
                    self.told.push(forge);
                    notices.push(Notice::Cli { forge, missing });
                }
            }
        }
        notices
    }
}

/// Whether a request that targets `target` is aimed somewhere else than the branch the Change view compared the work with (`against`, as
/// `origin/main` or `main`). A view that compared with nothing has nothing to differ from.
pub fn targets_elsewhere(against: Option<&str>, target: &str) -> bool {
    let Some(against) = against else { return false };
    !target.is_empty() && against != target && against.split_once('/').is_none_or(|(_, branch)| branch != target)
}

impl Rundr {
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

    /// The looks to start now (see [`Watcher::plan`]); none under `--scene`, which never calls a forge, and none with the setting off.
    pub fn request_starts(&mut self, now: Instant) -> Vec<(String, Look)> {
        self.requests.note_window(self.window_active, now);
        if crate::scenes::requested() {
            return Vec::new();
        }
        if !self.settings.watch_requests {
            self.requests.clear();
            return Vec::new();
        }
        let wants = self.request_wants();
        self.requests.plan(&wants, now)
    }

    /// Starts the looks that are due, each on a thread of its own, and wakes nothing: the answer is posted when it lands.
    pub fn poll_requests(&mut self) {
        let now = Instant::now();
        for (id, look) in self.request_starts(now) {
            let lookup = self.requests.lookup;
            self.host.spawn("rundr-request", move |host| {
                let result = lookup(Path::new(&look.top));
                host.post(move |s: &mut Rundr, _tx: &mut Tx| s.request_answered(&id, &look, result, Instant::now()));
            });
        }
    }

    /// A look ended: what it found is kept, and the person is told what the watcher says.
    pub fn request_answered(&mut self, id: &str, look: &Look, result: Result<Option<RequestInfo>, ForgeError>, now: Instant) {
        if !self.settings.watch_requests {
            return;
        }
        for notice in self.requests.finish(id, look, result, now) {
            match notice {
                Notice::Cli { forge, missing } => self.toast(cli_words(forge, missing), "", false, None),
                Notice::Changed { space, info, status } => {
                    let name = self.model.space(&space).map(|sp| self.model.space_name(sp, &self.home())).unwrap_or(space);
                    let title = format!("{name}: {}", forge::summary(&info));
                    let body = info.title.clone();
                    if self.settings.notifications {
                        crate::alerts::notify(&format!("request-{}", info.number), &title, &body, "");
                    }
                    self.toast(title, body, status == "blocked", None);
                }
            }
        }
    }

    /// The request a space has, from the native watcher.
    pub fn request_info(&self, space: &str) -> Option<&RequestInfo> {
        self.requests.found.get(space)
    }

    /// `requests.refresh`: look at every space now.
    pub fn refresh_requests(&mut self) -> Result<(), String> {
        if !self.settings.watch_requests {
            return Err("Watching merge requests is off: turn on Watch merge requests in Settings".into());
        }
        self.requests.refresh();
        Ok(())
    }

    /// The address to open for a space's request: the forge's, https, and on the origin's own host.
    pub fn request_url(&self, space: &str) -> Result<String, String> {
        let info = self.request_info(space).ok_or("this space has no request to open")?;
        info.openable_url().map(str::to_owned).ok_or_else(|| format!("{:?} is not an https address on {}, so it is not opened", info.url, info.host))
    }

    /// Opens a space's request in the browser, as a link in a terminal opens.
    pub fn open_request(&mut self, space: &str) -> Result<(), String> {
        let url = self.request_url(space)?;
        rundr_term::links::open(&rundr_term::links::Target::Url(url));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::forge::{Checks, Review};

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    fn look(branch: &str, head: &str) -> Look {
        Look { top: "/work/app".into(), branch: branch.into(), head: head.into() }
    }

    fn wants(ids: &[&str]) -> Vec<(String, Look)> {
        ids.iter().map(|id| (id.to_string(), look("fix", "a1"))).collect()
    }

    fn info(forge: Forge, number: u64, checks: Checks, review: Review) -> RequestInfo {
        RequestInfo {
            number,
            forge,
            host: "gitlab.com".into(),
            title: "Fix it".into(),
            url: "https://gitlab.com/a/b/-/merge_requests/1".into(),
            draft: false,
            checks,
            review,
            conflicts: false,
            target_branch: "main".into(),
            head_sha: None,
        }
    }

    fn open(number: u64) -> Result<Option<RequestInfo>, ForgeError> {
        Ok(Some(info(Forge::Gitlab, number, Checks::Passing, Review::Pending)))
    }

    fn ids(started: &[(String, Look)]) -> Vec<&str> {
        started.iter().map(|(id, _)| id.as_str()).collect()
    }

    /// Starts and ends one space's look, at `t0 + secs`.
    fn answer(w: &mut Watcher, id: &str, l: &Look, r: Result<Option<RequestInfo>, ForgeError>, t0: Instant, secs: u64) -> Vec<Notice> {
        w.finish(id, l, r, at(t0, secs))
    }

    #[test]
    fn a_space_is_looked_at_when_it_first_appears_and_not_again_while_that_look_runs() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        assert_eq!(ids(&w.plan(&w1, t0)), ["sp1"]);
        assert!(w.plan(&w1, at(t0, 1)).is_empty(), "the first look has not ended");
        assert!(w.plan(&w1, at(t0, 1000)).is_empty(), "however long it takes");
    }

    #[test]
    fn a_space_with_a_request_is_looked_at_every_90_seconds_and_one_without_every_5_minutes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w2 = wants(&["with", "without"]);
        assert_eq!(w.plan(&w2, t0).len(), 2);
        answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 1);
        answer(&mut w, "without", &look("fix", "a1"), Ok(None), t0, 1);
        assert!(w.plan(&w2, at(t0, 90)).is_empty(), "89 s after the answer");
        assert_eq!(ids(&w.plan(&w2, at(t0, 91))), ["with"]);
        answer(&mut w, "with", &look("fix", "a1"), open(7), t0, 91);
        assert!(w.plan(&w2, at(t0, 180)).is_empty(), "89 s after the second answer");
        // The space without a request waits five minutes from its answer.
        let only = wants(&["without"]);
        assert!(w.plan(&only, at(t0, 300)).is_empty());
        assert_eq!(ids(&w.plan(&only, at(t0, 301))), ["without"], "300 s after its answer");
        assert_eq!(QUIET_EVERY, Duration::from_secs(300));
        assert_eq!(OPEN_EVERY, Duration::from_secs(90));
    }

    #[test]
    fn a_new_branch_or_head_is_looked_at_at_once_even_before_the_interval_and_the_old_request_goes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = |l: Look| vec![("sp1".to_string(), l)];
        w.plan(&one(look("fix", "a1")), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        assert!(w.request_for("sp1").is_some());
        // A new commit on the same branch: asked again, and the request stays up until the answer.
        assert_eq!(ids(&w.plan(&one(look("fix", "b2")), at(t0, 5))), ["sp1"]);
        assert!(w.request_for("sp1").is_some());
        answer(&mut w, "sp1", &look("fix", "b2"), open(7), t0, 6);
        // Another branch: the old branch's request is gone the moment it is seen, and the new branch is asked about.
        assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 8))), ["sp1"]);
        assert!(w.request_for("sp1").is_none());
    }

    #[test]
    fn an_answer_for_a_branch_the_space_has_left_is_dropped() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let one = |l: Look| vec![("sp1".to_string(), l)];
        w.plan(&one(look("fix", "a1")), t0);
        // The space moves to another branch while the first look runs: that look is held back, and its answer is not the new branch's.
        assert!(w.plan(&one(look("other", "c3")), at(t0, 1)).is_empty());
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 2);
        assert!(w.request_for("sp1").is_none());
        assert_eq!(ids(&w.plan(&one(look("other", "c3")), at(t0, 3))), ["sp1"], "and the new branch is looked at next");
    }

    #[test]
    fn never_more_than_two_looks_run_and_the_rest_wait_for_a_place() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w4 = wants(&["a", "b", "c", "d"]);
        assert_eq!(ids(&w.plan(&w4, t0)), ["a", "b"]);
        assert!(w.plan(&w4, at(t0, 1)).is_empty());
        answer(&mut w, "a", &look("fix", "a1"), Ok(None), t0, 2);
        assert_eq!(ids(&w.plan(&w4, at(t0, 2))), ["c"], "one place is free");
        answer(&mut w, "b", &look("fix", "a1"), Ok(None), t0, 3);
        answer(&mut w, "c", &look("fix", "a1"), Ok(None), t0, 3);
        assert_eq!(ids(&w.plan(&w4, at(t0, 3))), ["d"]);
    }

    #[test]
    fn a_failure_waits_twice_as_long_each_time_up_to_fifteen_minutes_and_a_success_starts_over() {
        assert_eq!(backoff(1, true), Duration::from_secs(180));
        assert_eq!(backoff(2, true), Duration::from_secs(360));
        assert_eq!(backoff(3, true), Duration::from_secs(720));
        assert_eq!(backoff(4, true), BACKOFF_MAX);
        assert_eq!(backoff(1, false), Duration::from_secs(600));
        assert_eq!(backoff(2, false), BACKOFF_MAX);
        assert_eq!(backoff(40, false), BACKOFF_MAX);
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        let boom = || Err(ForgeError::Offline(Forge::Gitlab));
        w.plan(&w1, t0);
        answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 1);
        assert!(w.plan(&w1, at(t0, 600)).is_empty(), "10 minutes: the quiet interval doubled is 601 s after the answer");
        assert_eq!(w.plan(&w1, at(t0, 602)).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), boom(), t0, 602);
        assert!(w.plan(&w1, at(t0, 602 + 899)).is_empty(), "now the cap, 15 minutes");
        assert_eq!(w.plan(&w1, at(t0, 602 + 900)).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1502);
        assert!(w.plan(&w1, at(t0, 1502 + 89)).is_empty());
        assert_eq!(w.plan(&w1, at(t0, 1502 + 90)).len(), 1, "back to the plain interval");
    }

    #[test]
    fn a_missing_cli_or_login_stops_that_forge_until_a_refresh_and_is_said_once_per_forge() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w3 = wants(&["a", "b", "c"]);
        assert_eq!(w.plan(&w3, t0).len(), 2);
        let said = answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
        assert_eq!(said, [Notice::Cli { forge: Forge::Gitlab, missing: true }]);
        // The other gitlab space that was running ends the same way: not said again.
        assert_eq!(answer(&mut w, "b", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1), []);
        assert!(w.is_stopped(Forge::Gitlab));
        // `a` and `b` know their forge: never asked again, however long it is. `c` never answered, so it is asked once.
        assert_eq!(ids(&w.plan(&w3, at(t0, 100_000))), ["c"]);
        assert_eq!(answer(&mut w, "c", &look("fix", "a1"), Err(ForgeError::NotLoggedIn(Forge::Github)), t0, 100_001), [Notice::Cli { forge: Forge::Github, missing: false }]);
        assert!(w.plan(&w3, at(t0, 200_000)).is_empty());
        // A refresh asks again; a second failure of a forge already told about is silent.
        w.refresh();
        assert!(!w.is_stopped(Forge::Gitlab));
        assert_eq!(w.plan(&w3, at(t0, 200_001)).len(), 2);
        assert_eq!(answer(&mut w, "a", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 200_002), []);
        assert!(w.is_stopped(Forge::Gitlab), "and it stops again");
    }

    #[test]
    fn the_words_of_the_cli_notices() {
        assert_eq!(cli_words(Forge::Gitlab, true), "glab is not installed: merge requests are not watched");
        assert_eq!(cli_words(Forge::Github, false), "Run `gh auth login` to watch pull requests");
    }

    #[test]
    fn a_failure_that_is_not_about_the_cli_backs_off_quietly() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        w.plan(&w1, t0);
        for error in [ForgeError::Offline(Forge::Github), ForgeError::Timeout(Forge::Github), ForgeError::Failed("x".into())] {
            w.slots.get_mut("sp1").unwrap().running = true;
            w.running = 1;
            assert_eq!(w.finish("sp1", &look("fix", "a1"), Err(error), t0), []);
        }
        assert!(!w.is_stopped(Forge::Github));
    }

    #[test]
    fn nothing_runs_once_the_window_has_been_inactive_for_more_than_ten_minutes_and_everything_is_due_when_it_returns() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let w1 = wants(&["sp1"]);
        w.note_window(true, t0);
        assert_eq!(w.plan(&w1, t0).len(), 1);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        w.note_window(false, at(t0, 10));
        w.note_window(false, at(t0, 400));
        assert_eq!(w.plan(&w1, at(t0, 100)).len(), 1, "inactive for 90 s: still watching, so a toast can come while another app is in front");
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 101);
        assert!(w.awake(at(t0, 610)) && !w.awake(at(t0, 611)), "ten minutes after the window left");
        assert!(w.plan(&w1, at(t0, 5000)).is_empty(), "long inactive: nothing");
        w.note_window(true, at(t0, 5001));
        assert_eq!(w.plan(&w1, at(t0, 5001)).len(), 1, "back in front: what is due runs");
    }

    #[test]
    fn a_space_that_is_gone_is_forgotten_with_its_request_and_its_running_look_is_dropped() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        w.plan(&wants(&["sp1", "sp2"]), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 1);
        assert!(w.plan(&wants(&["sp2"]), at(t0, 2)).is_empty());
        assert!(w.request_for("sp1").is_none());
        // The answer of the look that was running arrives after the space left: nothing happens.
        assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), open(7), t0, 3), []);
        assert!(w.request_for("sp1").is_none());
    }

    impl Watcher {
        fn request_for(&self, id: &str) -> Option<&RequestInfo> {
            self.found.get(id)
        }
    }

    fn run(w: &mut Watcher, id: &str, t0: Instant, secs: u64, r: RequestInfo) -> Vec<Notice> {
        w.slots.entry(id.into()).or_default().running = true;
        w.slots.get_mut(id).unwrap().wanted = Some(look("fix", "a1"));
        w.running += 1;
        w.finish(id, &look("fix", "a1"), Ok(Some(r)), at(t0, secs))
    }

    #[test]
    fn a_request_that_turns_blocked_or_done_is_said_once_and_the_first_look_says_nothing() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let state = |checks, review| info(Forge::Gitlab, 565, checks, review);
        // The first look, even of a request that is failing, says nothing.
        assert_eq!(run(&mut w, "sp1", t0, 0, state(Checks::Failing, Review::Pending)), []);
        // The same state again: nothing.
        assert_eq!(run(&mut w, "sp1", t0, 90, state(Checks::Failing, Review::Pending)), []);
        // Running is not worth saying; passing and approved is.
        assert_eq!(run(&mut w, "sp1", t0, 180, state(Checks::Running, Review::Pending)), []);
        let done = run(&mut w, "sp1", t0, 270, state(Checks::Passing, Review::Approved));
        assert!(matches!(done.as_slice(), [Notice::Changed { space, status: "done", .. }] if space == "sp1"), "{done:?}");
        assert_eq!(run(&mut w, "sp1", t0, 360, state(Checks::Passing, Review::Approved)), [], "never again for the same state");
        // Failing after that: blocked, said once.
        let blocked = run(&mut w, "sp1", t0, 450, state(Checks::Failing, Review::Approved));
        assert!(matches!(blocked.as_slice(), [Notice::Changed { status: "blocked", info, .. }] if info.number == 565), "{blocked:?}");
        assert_eq!(run(&mut w, "sp1", t0, 540, state(Checks::Failing, Review::Approved)), []);
        // Changes requested and conflicts are blocked too.
        assert_eq!(run(&mut w, "sp1", t0, 600, state(Checks::Passing, Review::Pending)), []);
        let asked = run(&mut w, "sp1", t0, 700, state(Checks::Passing, Review::ChangesRequested));
        assert!(matches!(asked.as_slice(), [Notice::Changed { status: "blocked", .. }]), "{asked:?}");
        assert_eq!(run(&mut w, "sp1", t0, 750, state(Checks::Passing, Review::Pending)), []);
        let mut conflicted = state(Checks::Passing, Review::Pending);
        conflicted.conflicts = true;
        assert!(matches!(run(&mut w, "sp1", t0, 800, conflicted).as_slice(), [Notice::Changed { status: "blocked", .. }]));
    }

    #[test]
    fn a_request_first_seen_blocked_and_another_requests_state_are_not_changes() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        let bad = |n| info(Forge::Github, n, Checks::Failing, Review::Pending);
        // A look that found nothing, then a request already failing: there was nothing being watched to change.
        w.slots.entry("sp1".into()).or_default().wanted = Some(look("fix", "a1"));
        w.slots.get_mut("sp1").unwrap().running = true;
        w.running = 1;
        w.finish("sp1", &look("fix", "a1"), Ok(None), t0);
        assert_eq!(run(&mut w, "sp1", t0, 10, bad(5)), []);
        // A different request on the branch (the first was merged, a new one opened): its first state says nothing.
        assert_eq!(run(&mut w, "sp1", t0, 20, info(Forge::Github, 6, Checks::Passing, Review::Pending)), []);
        let after = run(&mut w, "sp1", t0, 30, bad(6));
        assert_eq!(after.len(), 1);
        // A failed look in between does not forget the state: no repeat when the failure ends.
        w.slots.get_mut("sp1").unwrap().running = true;
        w.running = 1;
        w.finish("sp1", &look("fix", "a1"), Err(ForgeError::Offline(Forge::Github)), at(t0, 40));
        assert_eq!(run(&mut w, "sp1", t0, 50, bad(6)), []);
    }

    #[test]
    fn clearing_the_watcher_for_the_setting_forgets_requests_but_not_what_the_person_was_told() {
        let (mut w, t0) = (Watcher::default(), Instant::now());
        w.plan(&wants(&["sp1"]), t0);
        answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 1);
        run(&mut w, "sp2", t0, 2, info(Forge::Github, 1, Checks::Passing, Review::Pending));
        assert!(w.clear());
        assert!(w.found.is_empty() && !w.is_stopped(Forge::Gitlab));
        assert!(!w.clear());
        // Turned on again, the CLI is still missing: not said a second time.
        w.plan(&wants(&["sp1"]), at(t0, 10));
        assert_eq!(answer(&mut w, "sp1", &look("fix", "a1"), Err(ForgeError::MissingCli(Forge::Gitlab)), t0, 11), []);
    }

    #[test]
    fn a_request_to_a_branch_other_than_the_one_the_view_compares_with_is_noticed() {
        assert!(!targets_elsewhere(Some("origin/main"), "main"));
        assert!(!targets_elsewhere(Some("main"), "main"));
        assert!(!targets_elsewhere(Some("origin/release/1.2"), "release/1.2"));
        assert!(targets_elsewhere(Some("origin/main"), "develop"));
        assert!(targets_elsewhere(Some("origin/main"), "release/1.2"));
        assert!(!targets_elsewhere(None, "develop"), "compared with no branch: nothing to differ from");
        assert!(!targets_elsewhere(Some("origin/main"), ""), "a target the forge did not say");
    }

    // ---- the window's side ------------------------------------------------------------------------------------------------

    /// A window over a folder of its own with the `change-review` scene's spaces: `sp1` a worktree on `feature/hunk-signatures`, `sp2` on `main`.
    fn window(name: &str) -> (Rundr, crate::tmp::Tmp) {
        let home = crate::tmp::Tmp::new(&format!("requests-{name}"));
        crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
        let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "change-review").unwrap();
        build(&mut s);
        s.settings.notifications = false;
        (s, home)
    }

    fn titles(s: &mut Rundr) -> Vec<(String, bool)> {
        s.toasts.pump(0.0);
        s.toasts.stack().entries().iter().map(|e| (e.options.title.clone(), e.options.error)).collect()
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
        s.request_answered("sp1", &look, Ok(None), at(t0, 1));
        s.request_answered("sp2", &started[1].1, Ok(None), at(t0, 1));
        assert!(s.request_starts(at(t0, 2)).is_empty(), "nothing is due");
        // The folders look found HEAD elsewhere (a commit, a pull): that space is asked again, at once.
        s.model.folder_info.get_mut("t1").unwrap().head = "b2".into();
        assert_eq!(s.request_starts(at(t0, 3)).iter().map(|(id, l)| (id.as_str(), l.head.as_str())).collect::<Vec<_>>(), [("sp1", "b2")]);
    }

    #[test]
    fn with_watch_merge_requests_off_nothing_is_looked_at_and_what_was_found_goes() {
        let (mut s, _home) = window("off");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        let l = started[0].1.clone();
        s.request_answered("sp1", &l, open(565), at(t0, 1));
        assert!(s.request_info("sp1").is_some());
        s.settings.watch_requests = false;
        assert!(s.request_starts(at(t0, 1000)).is_empty());
        assert!(s.request_info("sp1").is_none(), "the line goes: a running herdr-mr-watch is read again");
        // An answer that was still on its way is not kept either.
        s.request_answered("sp1", &l, open(565), at(t0, 1001));
        assert!(s.request_info("sp1").is_none());
        assert!(s.refresh_requests().unwrap_err().contains("Watch merge requests"));
    }

    #[test]
    fn a_state_change_raises_one_toast_that_names_the_space_and_the_state_and_the_first_look_raises_none() {
        let (mut s, _home) = window("toasts");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        let l = started[0].1.clone();
        let answer = |s: &mut Rundr, secs: u64, checks, review| s.request_answered("sp1", &l, Ok(Some(info(Forge::Gitlab, 565, checks, review))), at(t0, secs));
        s.requests.slots.get_mut("sp1").unwrap().running = true;
        answer(&mut s, 1, Checks::Failing, Review::Pending);
        assert!(titles(&mut s).is_empty(), "the first look says nothing, even of a failing request");
        for (secs, checks, review) in [(100, Checks::Failing, Review::Pending), (200, Checks::Running, Review::Pending)] {
            s.requests.slots.get_mut("sp1").unwrap().running = true;
            answer(&mut s, secs, checks, review);
        }
        assert!(titles(&mut s).is_empty(), "the same state, and a state that is not worth saying");
        s.requests.slots.get_mut("sp1").unwrap().running = true;
        answer(&mut s, 300, Checks::Passing, Review::Approved);
        assert_eq!(titles(&mut s), [("rundr-wt-signatures: !565 approved".to_owned(), false)]);
        s.requests.slots.get_mut("sp1").unwrap().running = true;
        answer(&mut s, 400, Checks::Failing, Review::Approved);
        let said = titles(&mut s);
        assert_eq!(said.len(), 2);
        assert_eq!(said[1], ("rundr-wt-signatures: !565 checks failing".to_owned(), true), "a failing request is an error toast");
        assert_eq!(s.toasts.stack().entries()[1].options.body, "Fix it");
    }

    #[test]
    fn a_missing_cli_is_one_quiet_toast_per_forge_for_the_run_and_a_refresh_asks_again_without_another() {
        let (mut s, _home) = window("cli");
        let t0 = Instant::now();
        let started = s.request_starts(t0);
        s.request_answered("sp1", &started[0].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
        s.request_answered("sp2", &started[1].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 1));
        assert_eq!(titles(&mut s), [("glab is not installed: merge requests are not watched".to_owned(), false)]);
        s.refresh_requests().expect("the setting is on");
        let again = s.request_starts(at(t0, 2));
        assert_eq!(again.len(), 2, "both are asked again");
        s.request_answered("sp1", &again[0].1, Err(ForgeError::MissingCli(Forge::Gitlab)), at(t0, 3));
        assert_eq!(titles(&mut s).len(), 1, "and it is not said a second time");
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
}
