//! The Repositories page: the open requests of every repository the person has a space of on this computer, what waits for them first, and Review, which makes a request's branch a space of its own
//! and shows it in the Changes view.
//!
//! - [`model`]: what is listed, in what order, and what "needs you" means.
//! - [`poll`] and [`making`]: when the forges are read, and the one checkout being made (state machines).
//! - [`summary`] and [`summing`]: what was merged in a sentence or two, by a small model when the person asks for it.
//! - [`checkout`]: a request's branch as a worktree, with git.
//! - [`view`]: the page, and the sidebar's count.
//!
//! The forges are read through `gh` and `glab`, read-only (`rundr_explain::forge::open_requests`), on worker threads. Nothing here approves, comments on or merges anything, and no model is asked but by a press.

#![forbid(unsafe_code)]

pub mod checkout;
pub mod making;
pub mod model;
pub mod poll;
mod poses;
pub mod scenes;
pub mod summary;
pub mod summing;
pub mod view;

#[cfg(test)]
mod checkout_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod summary_tests;

use model::{Place, Problem, Read};
use rundr_core::model::FolderInfo;
use rundr_explain::forge::merged_requests::{Merged, merged_requests};
use rundr_explain::forge::open_requests::{Listed, OpenRequest, open_requests};
use rundr_explain::forge::{ForgeError, TIMEOUT, reference};
use rundr_explain::generator::llm::Cancel;
use rundr_kernel::command::cmd;
use rundr_kernel::host::{Opener, SceneHost, ShellHost};
use rundr_kernel::registry::Area;
use rundr_settings::Settings;
use rundr_ui::story::Registry;
use rundr_ui::window::Effects;
use rune::{Key, KeyEvent, Mods, TextEdit, Tx};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// How far back "merged" goes: three days, in ms.
pub const MERGED_WITHIN: i64 = 3 * 24 * 3_600_000;

/// How many repositories are read at a time.
const AT_ONCE: usize = 4;

/// What this feature asks of the window.
pub trait RepositoriesHost: Effects + Opener + ShellHost {
    /// The feature's state, which the window owns.
    fn repositories(&self) -> &Repositories;

    fn repositories_mut(&mut self) -> &mut Repositories;

    /// The spaces of this computer that are checkouts ([`model::places`]).
    fn repository_places(&self) -> Vec<Place>;

    /// What the page needs to know of the window.
    fn repositories_facts(&self) -> Facts<'_>;

    /// Shuts the other pages: this one comes to the front.
    fn leave_other_pages(&mut self);

    /// Makes a space for `folder` and selects it: its id. `info`: what git will say of the folder, where it was just made.
    fn open_checkout(&mut self, folder: &str, info: Option<FolderInfo>, tx: &mut Tx) -> Result<String, String>;
}

/// See [`RepositoriesHost::repositories_facts`].
pub struct Facts<'a> {
    /// Whether the forges may be asked while the page is not in front: requests are watched, and someone is at the window.
    pub watch: bool,
    /// The time (ms since the epoch); a scene's stands still.
    pub now: i64,
    /// The settings: the model CLI that walkthroughs use.
    pub settings: &'a Settings,
}

/// What the window keeps of the page.
pub struct Repositories {
    poll: poll::State,
    making: making::State,
    /// What was read, by the repository's common git folder.
    read: HashMap<String, Read>,
    /// A forge of the round that is out asked to be asked less often.
    limited: bool,
    pub query: TextEdit,
    /// The repositories whose drafts and automatic updates are unfolded.
    unfolded: HashSet<String>,
    /// The repositories whose merged requests are unfolded.
    merged_open: HashSet<String>,
    /// When the page was last left, in ms (the window keeps it in `ui.json`); 0: never. What was merged since is new.
    seen: i64,
    summing: summing::State,
    /// Stops the call that is out.
    cancel: Cancel,
    /// What was merged, in words.
    summaries: summary::Kept,
}

impl Default for Repositories {
    fn default() -> Self {
        Repositories { poll: poll::State::Away { due: poll::START }, making: making::State::default(), read: HashMap::new(), limited: false, query: TextEdit::new(String::new()), unfolded: HashSet::new(), merged_open: HashSet::new(), seen: 0, summing: summing::State::default(), cancel: Cancel::new(), summaries: summary::Kept::new() }
    }
}

impl Repositories {
    pub fn is_open(&self) -> bool {
        self.poll.front()
    }

    /// The page as `ui.json` kept it: when it was last left.
    pub fn since(seen: i64) -> Repositories {
        Repositories { seen, ..Repositories::default() }
    }

    /// When the page was last left, for `ui.json`.
    pub fn seen(&self) -> i64 {
        self.seen
    }

    /// Whether what was merged at `at` came after the last visit; on the first one nothing is called new.
    pub fn is_new(&self, at: i64) -> bool {
        self.seen > 0 && at > self.seen
    }

    /// The first request listed for the repository `repo`.
    pub fn first_request(&self, repo: &str) -> Option<OpenRequest> {
        self.read.get(repo)?.listed.as_ref()?.requests.first().cloned()
    }

    /// How many requests wait for the person: the sidebar's count.
    pub fn needs(&self) -> usize {
        self.read.values().filter_map(|r| r.listed.as_ref()).flat_map(|l| &l.requests).filter(|q| model::needs_you(q)).count()
    }
}

/// `repositories.open`: the page comes to the front, or goes when it was there.
pub fn toggle<H: RepositoriesHost>(s: &mut H) {
    if s.repositories().is_open() {
        return close(s);
    }
    s.leave_other_pages();
    poll::step(&mut s.repositories_mut().poll, poll::Event::Opened);
}

pub fn close<H: RepositoriesHost>(s: &mut H) {
    if !s.repositories().is_open() {
        return;
    }
    let page = s.repositories_mut();
    poll::step(&mut page.poll, poll::Event::Left);
    page.query = TextEdit::new(String::new());
    // Only what was on the page counts as seen: from the oldest of the reads it showed, so what was merged after one is still new next time.
    let shown = page.read.values().filter(|r| r.merged.is_some()).map(|r| r.merged_at).min();
    page.seen = page.seen.max(shown.unwrap_or(0));
}

/// A key while the page is open and no menu has the keys: Escape clears the search, then leaves.
pub fn key<H: RepositoriesHost>(s: &mut H, ev: &KeyEvent) -> bool {
    if !s.repositories().is_open() || ev.key != Key::Escape || ev.mods != Mods::default() {
        return false;
    }
    if s.repositories().query.text.is_empty() {
        close(s);
    } else {
        s.repositories_mut().query = TextEdit::new(String::new());
    }
    true
}

/// Asks the forges again now.
pub fn refresh<H: RepositoriesHost>(s: &mut H) {
    poll::step(&mut s.repositories_mut().poll, poll::Event::Refresh);
}

/// Every poll of the window, cheap: starts a round when one is due. What it finds is posted, so this itself changes nothing that is drawn but the header's "Reading".
pub fn poll<H: RepositoriesHost>(s: &mut H, tx: &mut Tx) -> bool {
    // A scene asks no forge.
    if s.seams_allowed() || !(s.repositories().is_open() || s.repositories_facts().watch) {
        return false;
    }
    let mut repos = s.repository_places();
    let mut seen = HashSet::new();
    repos.retain(|p| seen.insert(p.repo.clone()));
    let page = s.repositories_mut();
    page.read.retain(|repo, _| seen.contains(repo));
    if repos.is_empty() {
        return false;
    }
    // A repository that came since the last round does not wait for the next, nor does what was merged when the page opened during a round without it; the first round is not brought forward.
    let front = page.is_open();
    let unread = |p: &Place| page.read.get(&p.repo).is_none_or(|r| front && r.listed.is_some() && r.merged.is_none() && r.merged_problem.is_none());
    if !page.read.is_empty() && repos.iter().any(unread) {
        poll::step(&mut page.poll, poll::Event::Refresh);
    }
    if poll::step(&mut page.poll, poll::Event::Tick { now: tx.clock() }).is_empty() {
        return false;
    }
    page.limited = false;
    // What was merged is only on the page: a round for the count alone does not ask.
    let began = front.then(|| s.repositories_facts().now);
    s.spawn(
        "rundr-repositories",
        Box::new(move |post| {
            if began.is_some() {
                let kept = summary::load();
                post(Box::new(move |s: &mut H, _: &mut Tx| {
                    let summaries = &mut s.repositories_mut().summaries;
                    for (repo, summary) in kept {
                        summaries.entry(repo).or_insert(summary);
                    }
                }));
            }
            for some in repos.chunks(AT_ONCE) {
                std::thread::scope(|scope| {
                    for place in some {
                        let post = post.clone();
                        scope.spawn(move || {
                            let answer = open_requests(Path::new(&place.top), TIMEOUT);
                            let repo = place.repo.clone();
                            let merged = began.filter(|_| matches!(answer, Ok(Some(_)))).map(|at| (at, merged_requests(Path::new(&place.top), at - MERGED_WITHIN, TIMEOUT)));
                            post(Box::new(move |s: &mut H, _: &mut Tx| answered(s.repositories_mut(), repo, answer, merged)));
                        });
                    }
                });
            }
            post(Box::new(|s: &mut H, tx: &mut Tx| {
                let page = s.repositories_mut();
                let limited = page.limited;
                poll::step(&mut page.poll, poll::Event::Answered { now: tx.clock(), limited });
            }));
        }),
    );
    true
}

fn answered(page: &mut Repositories, repo: String, answer: Result<Option<Listed>, ForgeError>, merged: Option<(i64, Result<Option<Merged>, ForgeError>)>) {
    let read = page.read.entry(repo).or_default();
    match answer {
        Ok(Some(listed)) => (read.listed, read.problem) = (Some(listed), None),
        Ok(None) => *read = Read { problem: Some(Problem::NoForge), ..Read::default() },
        Err(error) => {
            page.limited |= matches!(error, ForgeError::RateLimited(_));
            read.problem = Some(Problem::Failed(error.to_string().replace('`', "")));
        }
    }
    match merged {
        // The remote went between the two reads: the next round says so.
        Some((_, Ok(None))) => read.merged_problem = Some("the repository has no forge any more".into()),
        Some((at, Ok(merged))) => (read.merged, read.merged_problem, read.merged_at) = (merged, None, at),
        Some((_, Err(error))) => {
            page.limited |= matches!(error, ForgeError::RateLimited(_));
            read.merged_problem = Some(error.to_string().replace('`', ""));
        }
        None => {}
    }
}

/// Opens a request in the browser.
pub fn browse<H: RepositoriesHost>(s: &mut H, q: &OpenRequest) {
    browse_url(s, q.info.openable_url());
}

/// Opens a request's page: none where its address is not one that may be opened.
pub fn browse_url<H: RepositoriesHost>(s: &mut H, url: Option<&str>) {
    match url {
        Some(url) => s.open_url(url),
        None => s.toast("The request was not opened", "Its address is not on the repository's own host.", true),
    }
}

/// Review: the space its branch is in, or a new worktree of the branch as a space of its own, with its Changes view in front.
pub fn review<H: RepositoriesHost>(s: &mut H, place: &Place, q: &OpenRequest, space: Option<&str>, tx: &mut Tx) {
    if let Some(space) = space {
        s.run("space.select", json!({ "id": space }), tx);
        return show(s, space, tx);
    }
    let pressed = making::Event::Pressed { repo: place.repo.clone(), number: q.info.number };
    if s.seams_allowed() || making::step(&mut s.repositories_mut().making, pressed).is_empty() {
        return;
    }
    let (top, q) = (place.top.clone(), q.clone());
    s.spawn(
        "rundr-request-checkout",
        Box::new(move |post| {
            let home = rundr_core::core_bin::home().to_string_lossy().into_owned();
            let made = checkout::prepare(&top, &q, &rundr_core::worktree::default_root(), &home);
            post(Box::new(move |s: &mut H, tx: &mut Tx| ended(s, &q, made, tx)));
        }),
    );
}

/// The checkout is there, or could not be made: its space opens with Review in front, or the person is told why not.
pub fn ended<H: RepositoriesHost>(s: &mut H, q: &OpenRequest, made: Result<checkout::Ready, String>, tx: &mut Tx) {
    making::step(&mut s.repositories_mut().making, making::Event::Ended);
    let name = reference(&q.info);
    let ready = match made {
        Ok(ready) => ready,
        Err(why) => return s.toast(&format!("{name} could not be opened"), &why, true),
    };
    match s.open_checkout(&ready.folder, ready.info, tx) {
        Err(why) => s.toast(&format!("{name} is checked out, but its space was not made"), &format!("{}\n{why}", ready.folder), true),
        Ok(space) => {
            show(s, &space, tx);
            if let Some(note) = ready.note {
                s.toast(&format!("{name} may be newer than what you see"), &note, false);
            }
        }
    }
}

fn show<H: RepositoriesHost>(s: &mut H, space: &str, tx: &mut Tx) {
    s.run("change.open", json!({ "space": space }), tx);
    s.run("change.mode", json!({ "mode": "review" }), tx);
}

/// Lists the page's command, its palette entry and its scenes.
pub fn register<H: RepositoriesHost + SceneHost>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    r.command(cmd("repositories.open", &[], "Open the Repositories page: the open pull and merge requests of every repository you have a space of, what waits for you first. Review makes a worktree of a request's branch and opens it as a space. Press again to go back."));
    r.palette("Repositories", "repositories.open", Some("app.settings"));
    r.scene("repositories", scenes::page::<H>);
    r.scene("repositories-unfolded", scenes::unfolded::<H>);
    r.scene("repositories-merged", scenes::merged::<H>);
    r.scene("repositories-summarising", scenes::summarising::<H>);
    r.scene("repositories-making", scenes::making::<H>);
    r.scene("repositories-reading", scenes::reading::<H>);
    r.scene("repositories-search", scenes::search::<H>);
    r.scene("repositories-none", scenes::none::<H>);
    r.area(Area { name: "repositories", about: "the Repositories page: what needs you, each repository's open requests, a read that failed, a checkout being made", paths: &["crates/features/repositories/"], scenes: &["repositories*"], stories: &[] });
}
