//! Sending the person's own notes to GitLab as one review. **The one place rundr writes to a forge**, and a narrow one: the rest of `forge` stays
//! read-only (`tests/forge.rs` and `tests/forge_glab.rs` still read every other argument vector), and this module has an allowlist of its own
//! (`tests/forge_post.rs`: every call it can build is one of the four below, for the given project and request, with no other method, path or field).
//!
//! What may be sent, all through `glab api`, all by the person's explicit act (the app asks first and shows [`ReviewPlan`] as it will go):
//!
//! 1. `GET projects/<encoded path>/merge_requests/<iid>/draft_notes`: the person's own drafts already there. A read, and the one read this module
//!    makes of its own: `bulk_publish` publishes every draft the person has on the request, so one made in GitLab's page must not go out with the review.
//! 2. `POST …/draft_notes` with `note` and, for a comment on a line, `position`: one **draft** note per comment. A draft is private to its author.
//! 3. `DELETE …/draft_notes/<id>`: only of a draft this call created, and only when a later one failed (or the person cancelled).
//! 4. `POST …/draft_notes/bulk_publish`: no body; makes the drafts one review. Never retried by itself.
//!
//! Nothing else: no approval, no request for changes, no merge, no state, label, assignee or description change, no reply to a discussion, no resolving.
//!
//! The order is t3code's idea, changed for what GitLab offers: t3code (`GitLabPullRequestCli.ts`, MIT, T3 Tools Inc.) replays a review as separate
//! posts, so "a failure leaves earlier ones posted", and puts the approval last so that a half-sent review never looks finished. Drafts are the
//! better tool where GitLab has them: nothing is visible to anyone until the one publish, so a failure before it leaves nothing on the request and
//! the drafts made are taken away again. t3code's other rules are kept: the head the person reviewed must still be the request's head (its
//! `expectedHeadSha`), a position carries `base_sha`/`start_sha`/`head_sha`, `position_type: "text"`, `old_path` and `new_path` (both, "because GitLab
//! resolves a position against both sides of the diff"), `new_line` for an added line and `old_line` for a removed one, and a multi-line comment is a
//! `line_range` whose ends are `{ line_code, type, old_line/new_line }` with `line_code` `<sha1 of the path>_<old counter>_<new counter>` (the
//! counters GitLab's diff parser holds at that line; `gitLabLineCounters`). Its test fixtures' shapes are used as written.
//!
//! **NOT VERIFIED AGAINST A REAL GITLAB OR A REAL `glab`.** Neither is available here, and t3code does not use draft notes (it posts to
//! `/discussions` at once). The draft-note calls are GitLab's documented API (docs.gitlab.com/api/draft_notes: `POST …/draft_notes` with `note` and
//! `position[...]`, `DELETE …/draft_notes/:id`, `POST …/draft_notes/bulk_publish`); the position fields are t3code's. Everything here has run against a
//! fake `glab` only. The first real use should be on a throwaway merge request.
//!
//! **GitHub** can be planned (the plan is pure) and cannot be sent: [`submit_review`] answers [`PostError::NotSupported`]. There is no GitHub write code.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::details::{self, DiffRefs, RequestDetails, RequestState};
use super::{ForgeError, TIMEOUT, encode_path, glab_run, gitlab_place, gitlab_view, glab, origin_of};
use crate::change::Origin;
use crate::credit::CommitNote;
use crate::model::{DiffFile, DiffIndex, Forge, Hunk, Marker, Note, NoteScope, NotesFile, PostMark, ResolvedChange, Sha};
use crate::notes::{anchor_text, code_span, note_anchor, order_notes};

/// The most one comment may hold, in bytes (a longer note is cut at a character boundary and says so).
pub const BODY_MAX: usize = 60 * 1024;
const CUT_NOTICE: &str = "\n\n(cut by rundr at 60 KB)";
/// What a note on a whole hunk starts with: it is put on the hunk's first changed line.
pub const HUNK_PREFIX: &str = "(on this hunk)";

// ---- the plan ----------------------------------------------------------------------------------------------------------------

/// Where a note was written: this session's own file, or a commit's view of the range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Own,
    Commit(Sha),
}

/// A note by what it is stored as: its id, in the session of its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRef {
    pub id: String,
    pub source: Source,
}

/// What a line of a diff is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Context,
}

/// A line of the request's diff as GitLab names it: the numbers it has, and the counters its diff parser holds there (the number the next line of
/// each side would have), which make the `line_code` of a range's end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineAt {
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub old_counter: u32,
    pub new_counter: u32,
}

/// A comment's place on the request's diff. `end` is the comment's line; a comment on several lines has `start` too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub path: String,
    /// The file's name before the change: the same as `path` unless it was renamed.
    pub old_path: String,
    pub start: Option<LineAt>,
    pub end: LineAt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A comment on a line (or lines) of the diff.
    Line(Position),
    /// A comment on the request as a whole; the note's place is quoted at the top of its text.
    General,
}

/// One comment, as it will be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanItem {
    pub note: NoteRef,
    pub place: Place,
    /// `src/a.rs:12`, `src/a.rs:10-14`, `src/a.rs:7 (old)`, `src/a.rs:12 (hunk)`, or `note on the request`.
    pub label: String,
    /// The text, whole: what GitLab receives as the comment (the hunk prefix or the quoted place included, the cut notice too).
    pub body: String,
    /// The note was longer than [`BODY_MAX`].
    pub cut: bool,
}

/// Why a note is not in the review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nothing written.
    Empty,
    /// Sent before and written to since: the preview offers "Send again".
    Edited,
    /// Written in a commit's view and not on a line this request's diff has.
    Commit,
    /// Written on uncommitted changes, which are not in the request.
    Uncommitted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsent {
    pub note: NoteRef,
    pub label: String,
    pub why: Why,
    pub reason: String,
}

/// What will be sent, and what will not. Pure: nothing was asked of a forge to make it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewPlan {
    pub forge: Forge,
    pub number: u64,
    pub url: String,
    pub host: String,
    pub title: String,
    pub target_branch: String,
    pub state: RequestState,
    /// The request's head as the details said when the plan was made.
    pub request_head: Option<String>,
    /// The head of the diff the notes were written on.
    pub diff_head: String,
    pub items: Vec<PlanItem>,
    pub unsent: Vec<Unsent>,
    /// Notes that were sent before and are as they were: left out without a line each.
    pub already_sent: usize,
}

/// The notes a plan is made from.
pub struct NoteSet<'a> {
    /// The range's own notes.
    pub own: &'a NotesFile,
    /// The notes written in commit views, moved onto the range's diff where they could be ([`crate::credit::map_notes`], the origin table).
    pub commits: &'a [CommitNote],
    /// The notes written on uncommitted changes (a session of their own: no origin table maps them).
    pub worktree: &'a [Note],
}

/// Why a review is refused before anything is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The request is merged or closed.
    NotOpen(RequestState),
    /// The request's head is not the one the notes were written on.
    HeadMoved { expected: String, actual: Option<String> },
    /// The plan holds no comment.
    Empty,
    /// GitLab has not said which commits a position is placed on (`diff_refs`), as it does not while it is making the request's diff.
    NoDiffRefs,
    /// The person already has unpublished drafts on the request: publishing sends them all.
    Drafts(usize),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NotOpen(RequestState::Merged) => f.write_str("The request is merged, so nothing is sent."),
            Refusal::NotOpen(_) => f.write_str("The request is closed, so nothing is sent."),
            Refusal::HeadMoved { .. } => f.write_str("The request has new commits; refresh first. Nothing is sent."),
            Refusal::Empty => f.write_str("There is no comment to send."),
            Refusal::NoDiffRefs => f.write_str("GitLab has not finished making the request's diff, so a comment cannot be placed on it yet. Nothing is sent; try again in a minute."),
            Refusal::Drafts(n) => write!(
                f,
                "You already have {n} unpublished draft comment{} on this request in GitLab. Publishing sends every draft you have there, so nothing is sent. Publish or discard {} in GitLab first.",
                if *n == 1 { "" } else { "s" },
                if *n == 1 { "it" } else { "them" }
            ),
        }
    }
}

impl ReviewPlan {
    /// What can be known without asking the forge: closed, empty, or written on another head than `expect_head` (the range the person reviewed, which is
    /// also what the notes' lines were placed on) or than the request's.
    pub fn refusal(&self, expect_head: &str) -> Option<Refusal> {
        if self.state != RequestState::Open {
            return Some(Refusal::NotOpen(self.state));
        }
        if self.request_head.as_deref() != Some(expect_head) || self.diff_head != expect_head {
            return Some(Refusal::HeadMoved { expected: expect_head.to_string(), actual: self.request_head.clone() });
        }
        if self.items.is_empty() {
            return Some(Refusal::Empty);
        }
        None
    }

    /// The reference as the app writes it: `!565` on GitLab, `#12` on GitHub.
    pub fn reference(&self) -> String {
        format!("{}{}", if self.forge == Forge::Gitlab { '!' } else { '#' }, self.number)
    }
}

enum Gate {
    Send(String),
    Posted,
    Edited,
    Empty,
}

/// Whether a note goes: sent before (and not chosen again), empty, or what its text is after trimming.
fn gate(note: &Note, again: &[String]) -> Gate {
    if note.posted.is_some() && !again.contains(&note.id) {
        return if note.edited_since_posted() { Gate::Edited } else { Gate::Posted };
    }
    let body = note.body.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.trim();
    if body.is_empty() { Gate::Empty } else { Gate::Send(body.to_string()) }
}

fn capped(text: String) -> (String, bool) {
    if text.len() <= BODY_MAX {
        return (text, false);
    }
    let mut end = BODY_MAX - CUT_NOTICE.len();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}{CUT_NOTICE}", &text[..end]), true)
}

/// Line `i` of `hunk` as GitLab names it, with the counters its diff parser holds there: a context line's two numbers, an added line's new number
/// with the old counter where it stands (the number the next old line has), a removed line's old number with the new counter.
fn line_at(hunk: &Hunk, i: usize) -> Option<LineAt> {
    let (mut old, mut new) = (hunk.old_start, hunk.new_start);
    for (n, line) in hunk.lines.iter().enumerate() {
        if let Some(o) = line.old_no.filter(|_| line.marker != Marker::Add) {
            old = o;
        }
        if let Some(w) = line.new_no.filter(|_| line.marker != Marker::Del) {
            new = w;
        }
        if n == i {
            let kind = match line.marker {
                Marker::Add => Kind::Added,
                Marker::Del => Kind::Removed,
                Marker::Context => Kind::Context,
            };
            return Some(LineAt { kind, old: line.old_no, new: line.new_no, old_counter: old, new_counter: new });
        }
        match line.marker {
            Marker::Context => {
                old += 1;
                new += 1;
            }
            Marker::Add => new += 1,
            Marker::Del => old += 1,
        }
    }
    None
}

fn position(file: &DiffFile, start: Option<LineAt>, end: LineAt) -> Position {
    Position { path: file.path.clone(), old_path: file.old_path.clone().unwrap_or_else(|| file.path.clone()), start, end }
}

/// Where a note sits in the request's diff: its line, its selection, or (a note on a whole hunk) the hunk's first changed line.
fn place_of(note: &Note, file: &DiffFile, hunk: &Hunk) -> Option<Position> {
    if note.scope == NoteScope::Hunk {
        let first = hunk.lines.iter().position(|l| l.marker != Marker::Context)?;
        return Some(position(file, None, line_at(hunk, first)?));
    }
    let first = note.line_idx? as usize;
    let end = note.line_end.map(|e| e as usize).filter(|e| *e > first).map(|e| e.min(hunk.lines.len().saturating_sub(1))).filter(|e| *e > first);
    match end {
        Some(last) => Some(position(file, Some(line_at(hunk, first)?), line_at(hunk, last)?)),
        None => Some(position(file, None, line_at(hunk, first)?)),
    }
}

/// The comments of a review, and the notes left out with their reasons.
///
/// A note whose line (or selection) is in `diff` goes as a comment on it, when `diff` is the request's diff at its head (`diff.head` is the request's
/// `head_sha`): a line on the new side by its new number, a removed line by its old number, an unchanged line by both (GitLab needs both for one), a
/// selection as a `line_range`, a note on a hunk on the hunk's first changed line with [`HUNK_PREFIX`] in front. A note with no place in the diff (its
/// hunk is gone) goes as a comment on the request with its `path:line` quoted at the top, and so does every note when the request's head is not the
/// diff's (the lines cannot be said to be in the request's diff; sending is refused then anyway, see [`ReviewPlan::refusal`]).
/// Text is trimmed and cut at [`BODY_MAX`]; an empty note is left out. A note sent before is left out unless its id is in `again`; one written to since
/// it was sent is listed as such, where the person can choose to send it again as a new comment. A note from a commit's view goes only where
/// [`crate::credit::map_notes`] moved it onto the range; one on uncommitted changes never goes.
pub fn plan_review(change: &ResolvedChange, diff: &DiffIndex, notes: &NoteSet, details: &RequestDetails, again: &[String]) -> ReviewPlan {
    let on_head = !change.worktree && details.head_sha.as_deref() == Some(diff.head.as_str());
    let mut plan = ReviewPlan {
        forge: details.forge,
        number: details.number,
        url: details.url.clone(),
        host: details.host.clone(),
        title: details.title.clone(),
        target_branch: details.target_branch.clone(),
        state: details.state,
        request_head: details.head_sha.clone(),
        diff_head: diff.head.clone(),
        items: Vec::new(),
        unsent: Vec::new(),
        already_sent: 0,
    };
    let mut all: Vec<Note> = notes.own.notes.clone();
    let mut sources: Vec<Source> = vec![Source::Own; all.len()];
    for c in notes.commits.iter().filter(|c| c.mapped) {
        all.push(c.note.clone());
        sources.push(Source::Commit(c.commit.clone()));
    }
    let ordered = order_notes(diff, &all);
    let source_of = |note: &Note| all.iter().position(|n| std::ptr::eq(n, note)).map_or(Source::Own, |i| sources[i].clone());

    let settle = |plan: &mut ReviewPlan, note: &Note, source: Source, file_hunk: Option<(&DiffFile, &Hunk)>| {
        let anchor = anchor_text(&note_anchor(note, file_hunk.map(|(_, h)| h)));
        let reference = NoteRef { id: note.id.clone(), source };
        let body = match gate(note, again) {
            Gate::Send(body) => body,
            Gate::Posted => {
                plan.already_sent += 1;
                return;
            }
            Gate::Edited => {
                let reason = "Sent before and changed since. Include it to post it as a new comment; the first one stays on GitLab.".to_string();
                plan.unsent.push(Unsent { note: reference, label: anchor, why: Why::Edited, reason });
                return;
            }
            Gate::Empty => {
                plan.unsent.push(Unsent { note: reference, label: anchor, why: Why::Empty, reason: "Nothing is written in it.".to_string() });
                return;
            }
        };
        let place = file_hunk.filter(|_| on_head).and_then(|(file, hunk)| place_of(note, file, hunk));
        let (place, label, body) = match place {
            Some(p) => {
                let on_hunk = note.scope == NoteScope::Hunk;
                let label = if on_hunk { format!("{}:{} (hunk)", p.path, p.end.new.or(p.end.old).unwrap_or(0)) } else { anchor };
                (Place::Line(p), label, if on_hunk { format!("{HUNK_PREFIX}\n\n{body}") } else { body })
            }
            None => (Place::General, "note on the request".to_string(), format!("{}\n\n{body}", code_span(&anchor))),
        };
        let (body, cut) = capped(body);
        plan.items.push(PlanItem { note: reference, place, label, body, cut });
    };

    for p in &ordered.placed {
        settle(&mut plan, p.note, source_of(p.note), Some((p.file, p.hunk)));
    }
    for note in &ordered.unanchored {
        settle(&mut plan, note, source_of(note), None);
    }
    for c in notes.commits.iter().filter(|c| !c.mapped) {
        let anchor = anchor_text(&note_anchor(&c.note, None));
        let reference = NoteRef { id: c.note.id.clone(), source: Source::Commit(c.commit.clone()) };
        match gate(&c.note, again) {
            Gate::Posted => plan.already_sent += 1,
            Gate::Empty => {}
            Gate::Edited | Gate::Send(_) => {
                let short = &c.commit[..c.commit.len().min(7)];
                let reason = format!("Written while reading commit {short}, and it is not on an added line the request's diff has, so it cannot be placed there.");
                plan.unsent.push(Unsent { note: reference, label: format!("{anchor} (commit {short})"), why: Why::Commit, reason });
            }
        }
    }
    for note in notes.worktree {
        if matches!(gate(note, &[]), Gate::Empty) {
            continue;
        }
        let reason = "Written on uncommitted changes, which are not in the request. Commit and push them, then write it again.".to_string();
        plan.unsent.push(Unsent { note: NoteRef { id: note.id.clone(), source: Source::Own }, label: anchor_text(&note_anchor(note, None)), why: Why::Uncommitted, reason });
    }
    plan
}

// ---- the calls ---------------------------------------------------------------------------------------------------------------

/// One `glab` call: its arguments and what goes in on stdin (a JSON body), if anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub args: Vec<String>,
    pub body: Option<String>,
}

fn project_path(origin: &Origin, iid: u64) -> (String, String) {
    let (host, path) = gitlab_place(origin);
    (host, format!("projects/{}/merge_requests/{iid}/draft_notes", encode_path(&path)))
}

fn api(host: &str, method: &str, path: String, json: bool) -> Vec<String> {
    let mut args = ["api", "--hostname", host, "--method", method].map(String::from).to_vec();
    if json {
        args.extend(["--input", "-", "--header", "Content-Type: application/json"].map(String::from));
    }
    args.push(path);
    args
}

/// `GET …/draft_notes?per_page=100`: the person's drafts on the request.
pub fn list_call(origin: &Origin, iid: u64) -> Call {
    let (host, path) = project_path(origin, iid);
    Call { args: api(&host, "GET", format!("{path}?per_page=100"), false), body: None }
}

/// `DELETE …/draft_notes/<id>`.
pub fn delete_call(origin: &Origin, iid: u64, draft: u64) -> Call {
    let (host, path) = project_path(origin, iid);
    Call { args: api(&host, "DELETE", format!("{path}/{draft}"), false), body: None }
}

/// `POST …/draft_notes/bulk_publish`, no body.
pub fn publish_call(origin: &Origin, iid: u64) -> Call {
    let (host, path) = project_path(origin, iid);
    Call { args: api(&host, "POST", format!("{path}/bulk_publish"), false), body: None }
}

fn sha1_hex(text: &str) -> String {
    let mut sha = Sha1::new();
    sha.update(text.as_bytes());
    sha.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn lines_of(at: &LineAt) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    match at.kind {
        Kind::Added => m.extend([("new_line".to_string(), json!(at.new))]),
        Kind::Removed => m.extend([("old_line".to_string(), json!(at.old))]),
        Kind::Context => m.extend([("old_line".to_string(), json!(at.old)), ("new_line".to_string(), json!(at.new))]),
    }
    m
}

/// One end of a `line_range`: t3code's `gitLabLineRangeEnd`.
fn range_end(file_hash: &str, at: &LineAt) -> Value {
    let mut end = lines_of(at);
    end.insert("line_code".to_string(), json!(format!("{file_hash}_{}_{}", at.old_counter, at.new_counter)));
    end.insert("type".to_string(), match at.kind {
        Kind::Added => json!("new"),
        Kind::Removed => json!("old"),
        Kind::Context => Value::Null,
    });
    Value::Object(end)
}

/// The body of a draft: `{ "note": … }`, and for a comment on a line `position` (t3code's `submitReview` shape).
fn create_body(item: &PlanItem, refs: &DiffRefs) -> Value {
    let Place::Line(p) = &item.place else { return json!({ "note": item.body }) };
    let mut position = lines_of(&p.end);
    position.insert("base_sha".to_string(), json!(refs.base_sha));
    position.insert("head_sha".to_string(), json!(refs.head_sha));
    position.insert("start_sha".to_string(), json!(refs.start_sha));
    position.insert("position_type".to_string(), json!("text"));
    position.insert("old_path".to_string(), json!(p.old_path));
    position.insert("new_path".to_string(), json!(p.path));
    if let Some(start) = &p.start {
        let hash = sha1_hex(&p.path);
        position.insert("line_range".to_string(), json!({ "start": range_end(&hash, start), "end": range_end(&hash, &p.end) }));
    }
    json!({ "note": item.body, "position": position })
}

/// `POST …/draft_notes` with the comment's JSON on stdin (`--input -` keeps text out of the argument list, and out of logs; the Content-Type
/// `glab` leaves off for `--input` is named, as t3code does).
pub fn create_call(origin: &Origin, iid: u64, item: &PlanItem, refs: &DiffRefs) -> Call {
    let (host, path) = project_path(origin, iid);
    Call { args: api(&host, "POST", path, true), body: Some(create_body(item, refs).to_string()) }
}

// ---- sending -----------------------------------------------------------------------------------------------------------------

/// How far a sending has got, for the person watching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Reading the request and the drafts that are already there.
    Checking,
    /// Making draft `n` of `of`.
    Creating { n: usize, of: usize },
    /// The one publish: from here on it cannot be cancelled.
    Publishing,
}

/// What a failed clean-up left: drafts this call made that are still on the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleanup {
    pub removed: usize,
    /// Drafts that could not be removed, with why.
    pub stuck: Vec<(u64, ForgeError)>,
    /// A draft was made whose id GitLab did not give back: it cannot be removed from here.
    pub unknown: usize,
}

impl Cleanup {
    /// How many drafts of this call are still on GitLab.
    pub fn left(&self) -> usize {
        self.stuck.len() + self.unknown
    }

    fn words(&self) -> String {
        match (self.removed, self.left()) {
            (0, 0) => "No draft had been made.".to_string(),
            (n, 0) => format!("The {} draft{} made so far {} removed again, so nothing is on the request.", n, plural(n), if n == 1 { "was" } else { "were" }),
            (n, left) => format!(
                "{} draft{} made so far {} removed, but {left} could not be: {}. They are private to your account on GitLab: discard {} there (the request's page, Drafts).",
                n,
                plural(n),
                if n == 1 { "was" } else { "were" },
                self.stuck.iter().map(|(id, why)| format!("draft {id} ({why})")).chain((self.unknown > 0).then(|| "one whose id GitLab did not give".to_string())).collect::<Vec<_>>().join("; "),
                if left == 1 { "it" } else { "them" },
            ),
        }
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostError {
    /// Only GitLab can be sent to.
    NotSupported(Forge),
    /// Nothing was asked of the request that writes; nothing is sent.
    Refused(Refusal),
    /// The request or its drafts could not be read first: nothing is sent.
    Read(ForgeError),
    /// Making draft `n` of `of` failed. What this call had made is `cleanup`; nothing was published.
    Create { n: usize, of: usize, cause: ForgeError, cleanup: Cleanup },
    /// The person cancelled before the publish.
    Cancelled { cleanup: Cleanup },
    /// The drafts are made and the publish failed. They stay on GitLab, unpublished and private to the person: `left` of them.
    Publish { cause: ForgeError, left: usize },
}

impl PostError {
    /// Nothing of this review is on GitLab.
    pub fn nothing_on_forge(&self) -> bool {
        match self {
            PostError::NotSupported(_) | PostError::Refused(_) | PostError::Read(_) => true,
            PostError::Create { cleanup, .. } | PostError::Cancelled { cleanup } => cleanup.left() == 0,
            PostError::Publish { .. } => false,
        }
    }

    /// The drafts this review left on GitLab, unpublished.
    pub fn drafts_left(&self) -> usize {
        match self {
            PostError::Create { cleanup, .. } | PostError::Cancelled { cleanup } => cleanup.left(),
            PostError::Publish { left, .. } => *left,
            _ => 0,
        }
    }

    /// One line: what happened.
    pub fn title(&self) -> String {
        match self {
            PostError::NotSupported(_) => "Sending is not available for GitHub".to_string(),
            PostError::Refused(Refusal::HeadMoved { .. }) => "The request has new commits".to_string(),
            PostError::Refused(Refusal::Drafts(_)) => "You have drafts on this request".to_string(),
            PostError::Refused(_) => "Nothing was sent".to_string(),
            PostError::Read(_) => "Nothing was sent".to_string(),
            PostError::Create { .. } | PostError::Cancelled { .. } => match (self.drafts_left(), self) {
                (0, PostError::Cancelled { .. }) => "Cancelled, nothing was sent".to_string(),
                (0, _) => "Nothing was sent".to_string(),
                (left, _) => format!("{left} draft{} left on GitLab", plural(left)),
            },
            PostError::Publish { left, .. } => format!("{left} draft{} left on GitLab, not published", plural(*left)),
        }
    }

    /// What happened and what to do, precisely.
    pub fn explain(&self) -> String {
        match self {
            PostError::NotSupported(forge) => format!("rundr sends reviews to GitLab only. {} is read-only here, so nothing is sent.", if *forge == Forge::Github { "GitHub" } else { "This forge" }),
            PostError::Refused(why) => why.to_string(),
            PostError::Read(why) => format!("Could not read the request first: {why}. Nothing is sent. Try again when the connection is back."),
            PostError::Create { n, of, cause, cleanup } => format!(
                "Making comment {n} of {of} failed: {cause}. {} Nothing was published{}.",
                cleanup.words(),
                if cleanup.left() == 0 { "; your notes are as they were, so send again when ready" } else { "" }
            ),
            PostError::Cancelled { cleanup } => format!("Cancelled before anything was published. {}", cleanup.words()),
            PostError::Publish { cause, left } => format!(
                "All {left} comment{} were made as drafts, but publishing them failed: {cause}. They are still on GitLab, unpublished and visible only to you. Nothing was retried. Open the request and publish them there (Drafts, then Publish review), or discard them. Your notes are not marked as sent.",
                plural(*left)
            ),
        }
    }
}

impl std::fmt::Display for PostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.explain())
    }
}

impl std::error::Error for PostError {}

/// What a review that was sent is: the request, when the sending began, and each comment's note and draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posted {
    pub url: String,
    pub number: u64,
    /// The request's head the comments were placed on.
    pub head_sha: String,
    /// When the sending began ([`crate::store::now_iso`]).
    pub at: String,
    pub results: Vec<Sent>,
}

/// One comment of a sent review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub note: NoteRef,
    pub label: String,
    /// The draft's id on GitLab (it is a published comment now).
    pub draft: u64,
}

impl Posted {
    /// What a sent note is stamped with.
    pub fn mark(&self) -> PostMark {
        PostMark { at: self.at.clone(), url: (!self.url.is_empty()).then(|| self.url.clone()), request_number: self.number, head_sha: self.head_sha.clone() }
    }
}

/// How a sending is run: the time one child may take, a flag that cancels it until the publish begins, and who is told how far it is.
pub struct Run<'a> {
    pub timeout: Duration,
    pub cancel: Option<&'a AtomicBool>,
    pub progress: &'a dyn Fn(Progress),
}

impl Run<'_> {
    /// The ordinary run: [`TIMEOUT`], no cancel, nobody told.
    pub fn quiet() -> Run<'static> {
        Run { timeout: TIMEOUT, cancel: None, progress: &|_| {} }
    }
}

/// The origin of the checkout at `root`: whose project a review of its branch's request is sent to.
pub fn checkout_origin(root: &Path, timeout: Duration) -> Result<Origin, PostError> {
    match origin_of(root, timeout) {
        Ok(Some(origin)) => Ok(origin),
        Ok(None) => Err(PostError::Read(ForgeError::Failed("this checkout has no GitHub or GitLab origin".to_string()))),
        Err(why) => Err(PostError::Read(why)),
    }
}

/// [`submit_review_at`] for the request of the checkout's own `origin` (the repository's `origin` remote's project).
pub fn submit_review(root: &Path, number: u64, plan: &ReviewPlan, expect_head_sha: &str) -> Result<Posted, PostError> {
    let run = Run::quiet();
    let origin = checkout_origin(root, run.timeout)?;
    submit_review_at(root, &origin, number, plan, expect_head_sha, &run)
}

/// Sends `plan` to request `number` of `origin`'s project as one review, or sends nothing.
///
/// Refuses, with nothing sent, unless: the forge is GitLab; the request is open, its head is `expect_head_sha` (the range the person reviewed) and GitLab
/// has said which commits a position is placed on; the plan holds a comment; and the person has no drafts on the request already. Then one draft per
/// comment is made, in the plan's order; if any fails, or the person cancels, every draft this call made is deleted and nothing is published; when all
/// are made, one `bulk_publish`. A failed publish leaves the drafts where they are (they are private to the person) and is never retried here.
pub fn submit_review_at(root: &Path, origin: &Origin, number: u64, plan: &ReviewPlan, expect_head_sha: &str, run: &Run) -> Result<Posted, PostError> {
    if origin.forge != Forge::Gitlab || plan.forge != Forge::Gitlab {
        return Err(PostError::NotSupported(if origin.forge == Forge::Gitlab { plan.forge } else { origin.forge }));
    }
    if let Some(why) = plan.refusal(expect_head_sha) {
        return Err(PostError::Refused(why));
    }
    (run.progress)(Progress::Checking);
    let at = crate::store::now_iso();
    // The request as it is now: open, and still at the head the notes were written on.
    let host = gitlab_place(origin).0;
    let viewed = glab(root, origin, &gitlab_view(origin, number), run.timeout).map_err(PostError::Read)?;
    let mr = details::json(&viewed, "glab").map_err(PostError::Read)?;
    let now = details::gitlab_details(&mr, None, None, None, &host, number).map_err(PostError::Read)?;
    if now.state != RequestState::Open {
        return Err(PostError::Refused(Refusal::NotOpen(now.state)));
    }
    let moved = || PostError::Refused(Refusal::HeadMoved { expected: expect_head_sha.to_string(), actual: now.head_sha.clone() });
    if now.head_sha.as_deref() != Some(expect_head_sha) {
        return Err(moved());
    }
    let Some(refs) = now.diff_refs.clone() else { return Err(PostError::Refused(Refusal::NoDiffRefs)) };
    if refs.head_sha != expect_head_sha {
        return Err(moved());
    }
    // `bulk_publish` publishes every draft the person has on the request: one made in GitLab's page would go out with this review.
    let existing = list_call(origin, number);
    let listed = glab_run(root, origin, &existing.args, run.timeout, None).map_err(PostError::Read)?;
    match serde_json::from_str::<Value>(listed.trim()) {
        Ok(Value::Array(drafts)) if drafts.is_empty() => {}
        Ok(Value::Array(drafts)) => return Err(PostError::Refused(Refusal::Drafts(drafts.len()))),
        _ => return Err(PostError::Read(ForgeError::Failed("glab did not print the request's draft notes".to_string()))),
    }

    let of = plan.items.len();
    let mut made: Vec<(u64, &PlanItem)> = Vec::with_capacity(of);
    for (i, item) in plan.items.iter().enumerate() {
        if run.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(PostError::Cancelled { cleanup: clean_up(root, origin, number, &made, 0, run.timeout) });
        }
        (run.progress)(Progress::Creating { n: i + 1, of });
        let call = create_call(origin, number, item, &refs);
        let created = glab_run(root, origin, &call.args, run.timeout, call.body).and_then(|out| draft_id(&out).ok_or_else(|| ForgeError::Failed(NO_ID.to_string())));
        match created {
            Ok(id) => made.push((id, item)),
            Err(cause) => {
                // A draft whose id was not read may exist and cannot be removed from here; a failed call may not have made one.
                let unknown = usize::from(matches!(&cause, ForgeError::Failed(why) if why == NO_ID));
                return Err(PostError::Create { n: i + 1, of, cause, cleanup: clean_up(root, origin, number, &made, unknown, run.timeout) });
            }
        }
    }
    // The last moment a cancel is heard: the publish is one call that is not taken back.
    if run.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err(PostError::Cancelled { cleanup: clean_up(root, origin, number, &made, 0, run.timeout) });
    }
    (run.progress)(Progress::Publishing);
    let publish = publish_call(origin, number);
    if let Err(cause) = glab_run(root, origin, &publish.args, run.timeout, None) {
        return Err(PostError::Publish { cause, left: made.len() });
    }
    Ok(Posted {
        url: now.url.clone(),
        number,
        head_sha: expect_head_sha.to_string(),
        at,
        results: made.into_iter().map(|(draft, item)| Sent { note: item.note.clone(), label: item.label.clone(), draft }).collect(),
    })
}

const NO_ID: &str = "GitLab did not give the new draft's id";

/// The `id` of the draft a create printed.
fn draft_id(out: &str) -> Option<u64> {
    serde_json::from_str::<Value>(out.trim()).ok()?.get("id")?.as_u64()
}

/// Deletes the drafts `made` by this call.
fn clean_up(root: &Path, origin: &Origin, number: u64, made: &[(u64, &PlanItem)], unknown: usize, timeout: Duration) -> Cleanup {
    let mut cleanup = Cleanup { removed: 0, stuck: Vec::new(), unknown };
    for (id, _) in made {
        let call = delete_call(origin, number, *id);
        match glab_run(root, origin, &call.args, timeout, None) {
            Ok(_) => cleanup.removed += 1,
            Err(why) => cleanup.stuck.push((*id, why)),
        }
    }
    cleanup
}
