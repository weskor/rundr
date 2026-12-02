//! The scenes of the "Since" sources (`since-*`, `next-since-*`) and of the notes sent to the agent (`tell-*`, `next-tell-*`): the Changes view over the fixed change of
//! three commits, the working tree read against a snapshot of it (`change::fixture_commits::loaded_since`: no git, no disk of the repository), and the notes of the
//! `change-notes` scene typed into an agent. A scene calls no model and no forge, and nothing is typed anywhere: the agent is a record in the scene's listing.

use super::*;
use crate::change::commits::Source;
use crate::change::fixture_commits::{self, SinceShape};
use crate::change::since::Kind;
use crate::change::{ChangeView, Panel};
use serde_json::json;

/// The change of three commits as All changes, the uncommitted changes and both snapshots known, with the working tree read since the snapshot of `kind` as
/// the space's source and the range parked under it.
fn since_of(s: &mut Rundr, shape: SinceShape, kind: Kind) {
    change_space(s, 3);
    // The load ids of the views made later start after the range's (1) and this one's (2).
    s.change_loads = 2;
    let root = explain_root();
    let mut all = ChangeView::ready(1, fixture_commits::loaded(&root), None);
    all.commits = fixture_commits::commits(&root);
    all.relink();
    all.worktree = fixture_commits::worktree_state(&root);
    all.worktree.since = fixture_commits::since_state(&root, shape);
    let mut v = ChangeView::new(2);
    v.fill(fixture_commits::loaded_since(&root, kind, shape), None);
    v.source = Source::Since(kind);
    v.parked = Some(Box::new(all));
    s.changes.insert("sp1".into(), v);
}

/// Since the agent last stopped: three files changed after the snapshot of 14:02.
pub fn stopped(s: &mut Rundr) {
    since_of(s, SinceShape::Some, Kind::Stopped);
}

/// Since my last look (the snapshot of 12:02).
pub fn look(s: &mut Rundr) {
    since_of(s, SinceShape::Some, Kind::Look);
}

/// Nothing changed since the snapshot: the empty state says so, with the way back.
pub fn nothing(s: &mut Rundr) {
    since_of(s, SinceShape::Nothing, Kind::Stopped);
}

/// A snapshot that was capped: the header's caveat mark says what was left out, and a file over its cap that changed is a row with no lines.
pub fn capped(s: &mut Rundr) {
    since_of(s, SinceShape::Capped, Kind::Stopped);
}

/// All changes with the source picker open: both "Since" rows have the time of their snapshot.
pub fn menu(s: &mut Rundr) {
    change_space(s, 3);
    s.change_loads = 1;
    let root = explain_root();
    let mut v = ChangeView::ready(1, fixture_commits::loaded(&root), None);
    v.commits = fixture_commits::commits(&root);
    v.relink();
    v.worktree = fixture_commits::worktree_state(&root);
    v.worktree.since = fixture_commits::since_state(&root, SinceShape::Some);
    s.changes.insert("sp1".into(), v);
    s.change_commits.open();
}

/// The same with no snapshot recorded yet: both rows say so and are off.
pub fn menu_none(s: &mut Rundr) {
    menu(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.worktree.since = Default::default();
    }
}

pub fn next_stopped(s: &mut Rundr) {
    next_of(s, stopped);
}
pub fn next_look(s: &mut Rundr) {
    next_of(s, look);
}
pub fn next_nothing(s: &mut Rundr) {
    next_of(s, nothing);
}
pub fn next_capped(s: &mut Rundr) {
    next_of(s, capped);
}
pub fn next_menu(s: &mut Rundr) {
    next_of(s, menu);
}
pub fn next_menu_none(s: &mut Rundr) {
    next_of(s, menu_none);
}

// ---- the notes, sent to the agent --------------------------------------------------------------------------------------------------------------

/// Claude Code runs in the space's first terminal.
fn claude(s: &mut Rundr) {
    s.live.insert("t1".to_owned(), json!({ "title": "rundr", "program": { "name": "Claude Code", "key": "claude-code", "icon": "claude", "tint": false, "shell": false, "agent": true } }));
}

/// The two notes of `change-notes` and the preview of sending them to the agent that runs in the space: the exact message, where it goes and the notes it holds.
pub fn tell(s: &mut Rundr) {
    change_notes(s);
    claude(s);
    let _ = s.change_tell_notes_open(None);
}

pub fn next_tell(s: &mut Rundr) {
    next_of(s, tell);
}

/// The same with no agent in the space: the message is copied, and the button says so.
pub fn tell_none(s: &mut Rundr) {
    change_notes(s);
    let _ = s.change_tell_notes_open(None);
}

pub fn next_tell_none(s: &mut Rundr) {
    next_of(s, tell_none);
}

/// One of the two notes was sent, the other not: the card of the sent note says so, and so does the notes' list, which is open.
pub fn sent(s: &mut Rundr) {
    change_notes(s);
    claude(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        let first = v.listed_notes().first().and_then(|&n| v.notes.get(n).map(|note| note.id.clone()));
        if let Some(id) = first {
            v.notes.mark_told(&[id], &rundr_explain::model::TellMark { at: rundr_explain::store::now_iso(), agent: "Claude Code".to_owned() }, 0.0);
        }
        v.panel = Panel::Notes { active: 0 };
    }
}

pub fn next_sent(s: &mut Rundr) {
    next_of(s, sent);
}

/// The same with the list closed, so the diff's cards and their `⋯` menus can be reached: the sent note's card says when and to which agent.
pub fn sent_card(s: &mut Rundr) {
    sent(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.panel = Panel::None;
    }
}

pub fn next_sent_card(s: &mut Rundr) {
    next_of(s, sent_card);
}

/// Every note was sent already: the preview opens with them included, so there is something to see, and says how many were sent.
pub fn tell_again(s: &mut Rundr) {
    sent(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.panel = Panel::None;
        let rest = v.listed_notes().get(1).and_then(|&n| v.notes.get(n).map(|note| note.id.clone()));
        if let Some(id) = rest {
            v.notes.mark_told(&[id], &rundr_explain::model::TellMark { at: rundr_explain::store::now_iso(), agent: "Claude Code".to_owned() }, 0.0);
        }
    }
    let _ = s.change_tell_notes_open(None);
}

pub fn next_tell_again(s: &mut Rundr) {
    next_of(s, tell_again);
}
