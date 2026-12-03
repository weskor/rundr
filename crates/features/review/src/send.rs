//! Sending the person's own notes to the space's GitLab merge request as one review: the first and only place rundr writes to a forge (the library side is
//! `rundr_explain::forge::post`, whose module documentation says exactly what may be sent and in what order; everything else in rundr stays read-only).
//!
//! What stands between a note and the forge, in order: the setting **Allow sending reviews to GitLab** (off by default; with it off nothing here is drawn
//! and the command refuses); the person pressing "Send review…" or running the palette's "Send review…", either of which only **opens the preview**; the
//! preview (`sendview`) showing every comment exactly as it will be posted, what is not sent and why, and whose account it goes under; and its confirm
//! button, "Send 5 comments", which is not the focused button (Cancel is, so Enter sends nothing). **No key and no sequence leads to sending**: the keymap
//! refuses to bind `change.send` (`rundr_settings::seq::never_on_a_key`), and `app/src/change/send_tests.rs` presses every binding and every sequence and counts the calls.
//!
//! The review is made of the range's own notes and of the notes written in commit views where the origin table moved them onto the range; notes on
//! uncommitted changes are listed as not sent. It is always about All changes: a commit's view or the uncommitted changes is left for the range first
//! (the closing summary does the same).
//!
//! While it goes on the dialog says how far it is ("Creating comment 3 of 5…", "Publishing the review…") and can be cancelled until the publish begins. A
//! failure is a dialog with the library's precise outcome ([`PostError::explain`]: nothing sent / the drafts removed again / N drafts left on GitLab) and what
//! to do. A success marks each sent note (`posted` in `notes.json`, which the note's row and the notes list show as "sent", and which keeps it from going
//! again) and says so in a toast with "Open request".
use crate::prelude::*;
use rundr_change::send::{FOREVER_POLL, Job, Phase, Poster, Ready, Sending, comments, post};

use rune::Tx;
use rundr_explain::forge::post::{self, NoteSet, PostError, Posted, Progress, ReviewPlan, Sent, Source};
use rundr_explain::forge::{self, ForgeError, RequestState};
use rundr_explain::model::{Forge, Note, PostMark};
use rundr_explain::{paths, store, worktree};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
/// How the send dialog closes: its work is done (the keyboard goes where the work says), or it was cancelled (the keyboard goes back to where it was).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Done,
    Cancelled,
}

pub trait SendActs: ReviewHost {
    /// The plan of a review of the range's notes against the space's request, as it would be sent now. `None` without a range, a diff or a request read.
    fn send_plan(&self, space: &str, again: &[String], with_worktree: bool) -> Option<ReviewPlan> {
        let all = self.view(space)?.all_ref();
        let (change, index) = (all.subject.change.as_ref()?, all.subject.index.as_ref()?);
        let details = self.request(space).details?;
        let worktree = if with_worktree { uncommitted_notes(&rundr_settings::home_dir().join("explain"), all) } else { Vec::new() };
        let own = all.writing.notes.file();
        let commits = all.writing.notes.foreign();
        Some(post::plan_review(change, index, &NoteSet { own: &own, commits: &commits, worktree: &worktree }, details, again))
    }

    /// Whether the space's review can be sent: `None` with the setting off (nothing about sending is drawn then).
    fn send_ready(&self, space: &str) -> Option<Ready> {
        if !self.settings().allow_posting {
            return None;
        }
        let no = |why: &str| Some(Ready::No(why.to_owned()));
        let Some(v) = self.view(space) else { return no("No change is open") };
        if !v.on_range() {
            return no("Sending is from All changes, the whole range: choose it first");
        }
        let facts = self.request(space);
        let details = facts.details;
        let forge = details.map(|d| d.forge).or_else(|| facts.info.map(|i| i.forge));
        match forge {
            None => {}
            Some(Forge::Github) => return no("Sending reviews is for GitLab: this request is on GitHub"),
            Some(Forge::Gitlab) => {}
        }
        let Some(d) = details else {
            use rundr_change::request::Fetch;
            return match (facts.fetch, facts.info) {
                (Some(Fetch::Failed(why)), _) => Some(Ready::No(format!("The request could not be read: {why}"))),
                (Some(Fetch::Loading), _) | (_, Some(_)) => no("Reading the request\u{2026}"),
                _ if !self.settings().watch_requests => no("Watching requests is off and this request has not been read: Refresh in the Overview reads it"),
                _ => no("This branch has no open request"),
            };
        };
        if d.state != RequestState::Open {
            return Some(Ready::No(format!("The request is {}, so there is nothing to send to", if d.state == RequestState::Merged { "merged" } else { "closed" })));
        }
        let Some(index) = v.subject.index.as_ref() else { return no("The change is still loading") };
        if d.head_sha.as_deref() != Some(index.head.as_str()) {
            return Some(Ready::Refresh);
        }
        match self.send_plan(space, &[], false) {
            Some(plan) if !plan.items.is_empty() => Some(Ready::Go(plan.items.len())),
            _ => no("No note is left to send: each is sent already, empty, or written where the request cannot place it"),
        }
    }

    /// Asks for what the button needs to know when a panel that has it opens: the request, read once. Reading only.
    fn change_send_wants(&mut self, space: &str) {
        if !self.settings().allow_posting || self.around().scene {
            return;
        }
        let facts = self.request(space);
        let unread = facts.details.is_none() && facts.fetch.is_none_or(|f| matches!(f, rundr_change::request::Fetch::Idle | rundr_change::request::Fetch::Empty));
        self.read_request_details(space, unread);
    }

    /// `change.send` and the button: opens the preview, and nothing else. An error says why it did not.
    fn change_send_open(&mut self) -> Result<(), String> {
        let space = self.change_front().map(str::to_owned).ok_or("no Change view is shown")?;
        if !self.settings().allow_posting {
            return Err("Sending reviews is off: turn on Allow sending reviews to GitLab in Settings".to_owned());
        }
        if self.review_mut().send.as_ref().is_some_and(Sending::working) {
            return Err("A review is being sent".to_owned());
        }
        match self.send_ready(&space) {
            Some(Ready::Go(_)) => {}
            Some(Ready::Refresh) => return Err("The request has new commits, or this view does not have its head: refresh first".to_owned()),
            Some(Ready::No(why)) => return Err(why),
            None => return Err("Sending reviews is off".to_owned()),
        }
        let plan = self.send_plan(&space, &[], true).ok_or("the request has not been read")?;
        let login = self.request_viewer(&plan.host);
        let expect = plan.diff_head.clone();
        self.review_mut().send = Some(Sending { space, plan, again: Vec::new(), expect, login, phase: Phase::Preview });
        self.open_send_dialog();
        Ok(())
    }

    /// "Send again" (or "Leave out", `on` false) on a note that was sent and written to since: the plan is made again with it in (or out).
    fn change_send_again(&mut self, id: &str, on: bool) {
        let Some(send) = self.review_mut().send.as_ref().filter(|s| matches!(s.phase, Phase::Preview)) else { return };
        let mut again = send.again.clone();
        again.retain(|a| a != id);
        if on {
            again.push(id.to_owned());
        }
        let space = send.space.clone();
        if let Some(plan) = self.send_plan(&space, &again, true)
            && let Some(send) = self.review_mut().send.as_mut()
        {
            send.plan = plan;
            send.again = again;
        }
    }

    /// The preview's confirm button: starts the send. Everything the preview showed is what goes; what is checked again is the setting and, by the library
    /// and off the UI thread, the request's state and head.
    fn change_send_confirm(&mut self) {
        let Some((space, job)) = self.change_send_begin() else { return };
        let poster = self.review_mut().poster;
        self.spawn("rundr-send-review", Box::new(move |post| {
            let report = |p: Progress| post(Box::new(move |s: &mut Self, _tx: &mut Tx| s.change_send_progress(p)));
            let result = poster(&job, &report);
            post(Box::new(move |s: &mut Self, tx: &mut Tx| s.change_send_done(&space, result, tx.clock())));
        }));
    }

    /// The state side of the confirm: the preview becomes the send that is going on, and the work to do is returned with its space. None when there is no
    /// preview to confirm, or when sending was turned off meanwhile (then the dialog closes and a toast says nothing was sent).
    fn change_send_begin(&mut self) -> Option<(String, Job)> {
        self.review_mut().send.as_ref().filter(|s| matches!(s.phase, Phase::Preview))?;
        if !self.settings().allow_posting {
            self.send_close(How::Done);
            self.toast("Nothing was sent", "Sending reviews was turned off in Settings.", false);
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let send = self.review_mut().send.as_mut()?;
        send.phase = Phase::Working { progress: Progress::Checking, cancel: cancel.clone() };
        let (space, plan, expect) = (send.space.clone(), send.plan.clone(), send.expect.clone());
        let facts = self.request(&space);
        let top = match (self.place(&space), facts.top) {
            (Place::Here, Some(top)) => PathBuf::from(if top.is_empty() { self.folder_for(&space) } else { top.to_owned() }),
            _ => PathBuf::from(self.folder_for(&space)),
        };
        let origin = facts.origin.cloned();
        Some((space, Job { top, origin, number: plan.number, plan, expect_head: expect, cancel }))
    }

    /// How far the send has got.
    fn change_send_progress(&mut self, now: Progress) {
        if let Some(Phase::Working { progress, .. }) = self.review_mut().send.as_mut().map(|s| &mut s.phase) {
            *progress = now;
        }
    }

    /// The send ended. A review that went is marked in the notes and told in a toast; one that did not stays on screen as a dialog.
    fn change_send_done(&mut self, space: &str, result: Result<Posted, PostError>, now: f64) {
        match result {
            Ok(posted) => {
                let (host, reference) = self.review_mut().send.as_ref().map(|s| (s.plan.host.clone(), s.plan.reference())).unwrap_or_default();
                self.send_mark(space, &posted, now);
                self.send_close(How::Done);
                let who = self.request_viewer(&host).map(|l| format!(" as {l}")).unwrap_or_default();
                // The button opens the address the forge gave, where it is `https://` on the request's own host.
                let address = forge::safe_url(&posted.url, &host).map(str::to_owned);
                self.toast_open(&format!("Review sent to {reference}"), &format!("{}{who}", comments(posted.results.len())), address);
            }
            Err(error) => {
                if let Some(send) = self.review_mut().send.as_mut() {
                    send.phase = Phase::Failed(error);
                }
            }
        }
    }

    /// Stamps what was sent: the range's own notes and the commit sessions' notes it held, written at once.
    fn send_mark(&mut self, space: &str, posted: &Posted, now: f64) {
        let mark: PostMark = posted.mark();
        let Some(v) = self.view_mut(space) else { return };
        let all = v.all_mut();
        let ids = |from: &dyn Fn(&Source) -> bool| posted.results.iter().filter(|r: &&Sent| from(&r.note.source)).map(|r| r.note.id.clone()).collect::<Vec<String>>();
        all.writing.notes.mark_posted(&ids(&|s| *s == Source::Own), &mark, now);
        let commits: Vec<_> = all.subject.commits.sessions.keys().cloned().collect();
        for sha in commits {
            let mine = ids(&|s| *s == Source::Commit(sha.clone()));
            if let Some(session) = all.subject.commits.sessions.get(&sha).filter(|_| !mine.is_empty()) {
                session.notes.mark_posted(&mine, &mark, now);
            }
        }
        all.refresh_credits();
    }

    /// Closes the dialog and forgets the send. Not while it is going on.
    fn change_send_dismiss(&mut self) {
        if self.review_mut().send.as_ref().is_some_and(Sending::working) {
            return;
        }
        self.send_close(How::Cancelled);
    }

    fn send_close(&mut self, how: How) {
        self.review_mut().send = None;
        match how {
            How::Done => self.finish_send_dialog(),
            How::Cancelled => self.cancel_send_dialog(),
        }
    }

    /// The dialog's Cancel: closes the preview and the failure; while the drafts are being made, asks the worker to stop (it removes what it made); once
    /// the publish has begun it does nothing.
    fn change_send_cancel(&mut self) {
        match self.review_mut().send.as_ref().map(|s| &s.phase) {
            Some(Phase::Working { progress, cancel }) => {
                if *progress != Progress::Publishing {
                    cancel.store(true, Ordering::SeqCst);
                }
            }
            Some(_) => self.send_close(How::Cancelled),
            None => {}
        }
    }

    /// "Refresh first": asks the forge about the request again, and loads the range again where the repository has moved on.
    fn change_send_refresh(&mut self, tx: &mut Tx) {
        let _ = tx;
        let newer = self.change_front().and_then(|id| self.view(id)).is_some_and(|v| v.subject.range.newer().is_some());
        if let Err(why) = self.refresh_requests() {
            self.toast("Refresh", &why, true);
        }
        if newer && let Err(why) = self.change_refresh() {
            self.toast("Refresh", &why, true);
        }
    }
}
impl<H: ReviewHost> SendActs for H {}

/// The poster a window starts with: the real one. The window puts [`scene_post`] under `--scene` (which never calls a forge) and [`refuses`] in its tests (which start nothing).
pub fn default_poster() -> Poster {
    post
}

/// A scene's send: nothing is run and nothing is sent. `RUNDR_SEND_OUTCOME` (honoured for a scene only) picks what it does: `sent` (the default),
/// `fail3` (the third comment cannot be made; the two drafts made are removed), `stuck` (the same, and one of the two cannot be removed), `publish` (all
/// are made and the publish fails) or `forever` (it never ends, so a picture can be taken of it at work).
pub fn scene_post(job: &Job, progress: &dyn Fn(Progress)) -> Result<Posted, PostError> {
    use post::Cleanup;
    let of = job.plan.items.len();
    progress(Progress::Checking);
    // Only a scene installs this poster, so the variable is the scene's own.
    let outcome = std::env::var("RUNDR_SEND_OUTCOME").unwrap_or_else(|_| "sent".to_owned());
    let made = |n: usize| (1..=n).for_each(|i| progress(Progress::Creating { n: i, of }));
    match outcome.as_str() {
        "fail3" | "stuck" => {
            made(3.min(of));
            let cleanup = if outcome == "stuck" { Cleanup { removed: 1, stuck: vec![(102, ForgeError::Failed("403 Forbidden".to_owned()))], unknown: 0 } } else { Cleanup { removed: 2, stuck: Vec::new(), unknown: 0 } };
            Err(PostError::Create { n: 3, of, cause: ForgeError::Failed("422 Unprocessable Entity: line_code is invalid".to_owned()), cleanup })
        }
        "publish" => {
            made(of);
            progress(Progress::Publishing);
            Err(PostError::Publish { cause: ForgeError::Failed("500 Internal Server Error".to_owned()), left: of })
        }
        "forever" => {
            made(3.min(of));
            loop {
                if job.cancel.load(Ordering::SeqCst) {
                    return Err(PostError::Cancelled { cleanup: Cleanup { removed: 3.min(of), stuck: Vec::new(), unknown: 0 } });
                }
                std::thread::sleep(FOREVER_POLL);
            }
        }
        _ => {
            made(of);
            progress(Progress::Publishing);
            let results = job.plan.items.iter().enumerate().map(|(i, item)| Sent { note: item.note.clone(), label: item.label.clone(), draft: 100 + i as u64 }).collect();
            Ok(Posted { url: job.plan.url.clone(), number: job.number, head_sha: job.expect_head.clone(), at: store::now_iso(), results })
        }
    }
}

/// The notes written on uncommitted changes, which no origin table maps onto the request: read from the session they live in (none when there is none).
fn uncommitted_notes<V: ReviewViews>(root: &std::path::Path, all: &Change<V>) -> Vec<Note> {
    let (Some(change), Some(index)) = (all.subject.change.as_ref(), all.subject.index.as_ref()) else { return Vec::new() };
    let Ok(dir) = paths::session_dir_in(root, &worktree::change_of(change, &index.head)) else { return Vec::new() };
    store::load_notes(&dir).map(|file| file.notes).unwrap_or_default()
}
