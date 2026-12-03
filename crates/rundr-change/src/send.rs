use rundr_explain::forge::post::{self, PostError, Posted, Progress, ReviewPlan};
use rundr_explain::forge::{self, ForgeError};
use std::sync::atomic::AtomicBool;
use rundr_explain::change::Origin;
use rundr_explain::forge::post::{Run};
use std::path::PathBuf;
use std::sync::Arc;

/// What a send is asked to do, off the UI thread.
pub struct Job {
    /// The checkout the request's calls run in.
    pub top: PathBuf,
    /// The project the request is in, where the watcher found it; otherwise the checkout's own `origin`.
    pub origin: Option<Origin>,
    pub number: u64,
    pub plan: ReviewPlan,
    /// The head of the range the person reviewed: the request must still be at it.
    pub expect_head: String,
    pub cancel: Arc<AtomicBool>,
}

/// What does the sending. The real one calls `glab`; a test or a scene holds one that touches nothing.
pub type Poster = fn(&Job, &dyn Fn(Progress)) -> Result<Posted, PostError>;

/// The real thing: `rundr_explain::forge::post::submit_review_at`.
pub fn post(job: &Job, progress: &dyn Fn(Progress)) -> Result<Posted, PostError> {
    let run = Run { timeout: forge::TIMEOUT, cancel: Some(&job.cancel), progress };
    let origin = match &job.origin {
        Some(origin) => origin.clone(),
        None => post::checkout_origin(&job.top, run.timeout)?,
    };
    post::submit_review_at(&job.top, &origin, job.number, &job.plan, &job.expect_head, &run)
}

/// Never sends: a test that has not said what a send does must not reach a forge.
pub fn refuses(_: &Job, _: &dyn Fn(Progress)) -> Result<Posted, PostError> {
    Err(PostError::Read(ForgeError::Failed("no forge is reached from a test".to_owned())))
}

/// Where a send stands, while its dialog is open.
pub enum Phase {
    /// The preview: nothing has been asked of the forge.
    Preview,
    /// Going on, off the UI thread. `cancel` is heard until the publish begins.
    Working { progress: Progress, cancel: Arc<AtomicBool> },
    /// It ended without sending the review; the person reads what happened.
    Failed(PostError),
}

/// The preview and what follows it.
pub struct Sending {
    pub space: String,
    pub plan: ReviewPlan,
    /// The notes the person chose "Send again" for: sent before and written to since.
    pub again: Vec<String>,
    /// The head of the range the notes were written on.
    pub expect: String,
    /// The account's login on the request's host, where the watcher has read it.
    pub login: Option<String>,
    pub phase: Phase,
}

impl Sending {
    pub fn working(&self) -> bool {
        matches!(self.phase, Phase::Working { .. })
    }
}

/// Whether "Send review…" can be pressed, and if not why not. Only asked while the setting is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ready {
    /// It opens the preview of this many comments.
    Go(usize),
    /// The request's head is not the range's: the button says "Refresh first".
    Refresh,
    /// It is there and off, with the reason.
    No(String),
}

/// `5 comments`, `1 comment`.
pub fn comments(n: usize) -> String {
    format!("{n} comment{}", if n == 1 { "" } else { "s" })
}

/// `5 notes as comments`, `1 note as a comment`: what the preview says is going to be posted (a note is the person's own until it is sent).
pub fn notes_as_comments(n: usize) -> String {
    if n == 1 { "1 note as a comment".to_owned() } else { format!("{n} notes as comments") }
}

pub const FOREVER_POLL: std::time::Duration = std::time::Duration::from_millis(20);
