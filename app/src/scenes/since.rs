//! The scenes of the "Since" sources (`since-*`) and of the notes sent to the agent (`tell-*`): the Changes view over the fixed change of
//! three commits, the working tree read against a snapshot of it (`rundr_change::fixture_commits::loaded_since`: no git, no disk of the repository), and the notes of the
//! `change-notes` scene typed into an agent. A scene calls no model and no forge, and nothing is sent anywhere: the agent is a record in the scene's listing.

use rundr_core::programs::Program;
use rundr_core::terminal::TerminalRecord;
use super::*;
use rundr_change::commits::Source;
use rundr_change::fixture_commits::{self, SinceShape};
use rundr_git::snapshot::Kind;
use rundr_change::layers::Panel;

/// The change of three commits as All changes, the uncommitted changes and both snapshots known, with the working tree read since the snapshot of `kind` as
/// the space's source and the range parked under it.
fn since_of(s: &mut Rundr, shape: SinceShape, kind: Kind) {
    change_space(s, 3);
    // The load ids of the views made later start after the range's (1) and this one's (2).
    s.changes.loads = 2;
    let root = explain_root();
    let mut all = s.change_view(1, fixture_commits::loaded(&root));
    all.subject.commits = fixture_commits::commits(&root);
    all.relink();
    all.subject.worktree = fixture_commits::worktree_state(&root);
    all.subject.worktree.since = fixture_commits::since_state(&root, shape);
    let mut v = s.change_fresh_view(2);
    v.fill(fixture_commits::loaded_since(&root, kind, shape), None);
    v.subject.source = Source::Since(kind);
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
    s.changes.loads = 1;
    let root = explain_root();
    let mut v = s.change_view(1, fixture_commits::loaded(&root));
    v.subject.commits = fixture_commits::commits(&root);
    v.relink();
    v.subject.worktree = fixture_commits::worktree_state(&root);
    v.subject.worktree.since = fixture_commits::since_state(&root, SinceShape::Some);
    s.changes.insert("sp1".into(), v);
    s.changes.review.commits_pick.open();
}

/// The same with no snapshot recorded yet: both rows say so and are off.
pub fn menu_none(s: &mut Rundr) {
    menu(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.subject.worktree.since = Default::default();
    }
}

// ---- the notes, sent to the agent --------------------------------------------------------------------------------------------------------------

/// A terminal that runs `program`.
fn running(program: Program) -> TerminalRecord {
    TerminalRecord { title: "rundr".into(), program, ..Default::default() }
}

/// Claude Code runs in the space's first terminal.
fn claude(s: &mut Rundr) {
    s.known.live.insert("t1".to_owned(), running(Program { name: "Claude Code".into(), key: "claude-code".into(), icon: Some("claude".into()), agent: true, ..Default::default() }));
}

/// The notes' popover over `change-notes`, which the buttons of "Send to agent" are in: the two notes, and the button named for where one press sends them.
fn notes_list(s: &mut Rundr) {
    change_notes(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.writing.selection = None;
        v.writing.panel = Panel::Notes { active: 0 };
    }
}

/// Claude Code runs in the space: the button says "Send to Claude Code".
pub fn tell(s: &mut Rundr) {
    notes_list(s);
    claude(s);
}

/// The same with no agent in the space: the button says "Copy notes".
pub fn tell_none(s: &mut Rundr) {
    notes_list(s);
}

/// Claude Code and omp run in the space: one press opens the list of agents, and the button says so.
pub fn tell_many(s: &mut Rundr) {
    notes_list(s);
    claude(s);
    s.known.live.insert("t2".to_owned(), running(Program { name: "omp".into(), key: "omp".into(), icon: Some("omp".into()), tint: true, agent: true, ..Default::default() }));
}

/// Claude Code is working and the person's queue runs: the button says "Send when it\u{2019}s idle".
pub fn tell_busy(s: &mut Rundr) {
    notes_list(s);
    claude(s);
    super::automations::report_as(s, "t1", "working", None);
    super::automations::attach_engine(s, "tell-busy", false);
}

/// One of the two notes was sent, the other not: the card of the sent note says so, and so does the notes' list, which is open.
pub fn sent(s: &mut Rundr) {
    change_notes(s);
    claude(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        let first = v.listed_notes().first().and_then(|&n| v.writing.notes.get(n).map(|note| note.id.clone()));
        if let Some(id) = first {
            v.writing.notes.mark_told(&[id], &rundr_explain::model::TellMark { at: rundr_explain::store::now_iso(), agent: "Claude Code".to_owned() }, 0.0);
        }
        v.writing.panel = Panel::Notes { active: 0 };
    }
}

/// The same with the list closed, so the diff's cards and their `⋯` menus can be reached: the sent note's card says when and to which agent.
pub fn sent_card(s: &mut Rundr) {
    sent(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.writing.panel = Panel::None;
    }
}

// ---- what came of the notes sent to an agent ---------------------------------------------------------------------------------------------------

use rundr_automations::sendrec::{End, Kind as SendKind, Record, Seed, State};

/// The first note of `change-notes` was sent to Claude Code (`t1`) and the record of the send is in `state`, `ago_ms` ago, with `changed` files counted since and, where `touched`, its lines among them. The
/// record is in the view (what the card, the list, the Overview and the strip read) and in the ledger (what the Changes tab's dot reads); nothing is written to a disk.
fn recorded(s: &mut Rundr, state: State, ago_ms: i64, changed: Option<u32>, touched: bool) -> Record {
    change_notes(s);
    claude(s);
    let now = rundr_service::system_now();
    let v = s.changes.get_mut("sp1").expect("the view");
    let item = v.tell_items(&[]).into_iter().next().expect("a note");
    let seed = Seed { kind: SendKind::Notes, source: "all changes".to_owned(), base: "b".repeat(40), head: "c".repeat(40), places: vec![item.at.clone()] };
    let mut record = Record::of(seed, "local:/work/rundr", "[rundr] 1 review note on all changes", "t1", "Claude Code", now - ago_ms, Some("d".repeat(40)), state);
    record.changed = changed;
    record.touched = if touched { vec![0] } else { Vec::new() };
    v.sends.kept.insert(record.id.clone());
    v.sends.records = vec![record.clone()];
    s.sends.ledger.keep("sp1", record.clone());
    record
}

/// The note was sent while the agent was working, "when it's idle": "Queued for Claude Code \u{b7} 2nd in line" under it (a message queued earlier goes first), and the Changes list's strip says "2 queued".
pub fn send_queued(s: &mut Rundr) {
    use rundr_automations::held::Origin;
    let record = recorded(s, State::Queued, 20_000, None, false);
    super::automations::report_as(s, "t1", "working", None);
    super::automations::attach_engine(s, "since-queued", false);
    let key = s.model.space("sp1").map(|sp| s.auto_workspace(sp).key).expect("the space");
    super::automations::queue_for(s, &key, "t1", &[("[rundr] src/fold.rs:40-44 (new side, all changes): why?", Origin::Ask { place: "src/fold.rs:40-44".into() }, None), ("[rundr] 1 review note on all changes", Origin::Note { place: "src/review/parse.rs:10".into() }, Some(record.id.clone()))]);
    s.records_push();
}

/// The same with the notes' list open: its strip, "2 queued for Claude Code", with Show.
pub fn send_queued_list(s: &mut Rundr) {
    send_queued(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.writing.panel = Panel::Notes { active: 0 };
    }
}

/// The agent is working on the note's send: the one busy ring and "Claude Code is working on this…" under the note, and the same in the notes list.
pub fn send_working(s: &mut Rundr) {
    recorded(s, State::Working { turn: 3, since: 0 }, 40_000, None, false);
}

/// The turn ended: "Answered 3m ago · 2 files changed since your note", with Show changes and Show.
pub fn send_answered(s: &mut Rundr) {
    let now = rundr_service::system_now();
    recorded(s, State::Answered { end: End::Idle, at: now - 3 * 60_000 }, 5 * 60_000, Some(2), false);
    // The person has looked: only the scenes about the dot leave it unseen.
    let id = s.sends.ledger.all().next().map(|(_, r)| r.id.clone());
    if let Some(id) = id {
        s.sends.ledger.seen("sp1", &id);
    }
}

/// The answer changed the lines the note was on: the note carries the outdated mark, "The code under this note changed".
pub fn send_touched(s: &mut Rundr) {
    let now = rundr_service::system_now();
    recorded(s, State::Answered { end: End::Idle, at: now - 3 * 60_000 }, 5 * 60_000, Some(2), true);
}

/// The same with the notes' list open: each sent note says what became of it in its row.
pub fn send_list(s: &mut Rundr) {
    send_touched(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.writing.panel = Panel::Notes { active: 0 };
    }
}

/// The agent is blocked: "Needs you in the terminal", with Show.
pub fn send_needs_you(s: &mut Rundr) {
    recorded(s, State::NeedsYou { turn: 3 }, 90_000, None, false);
}

/// The core did not see it start (or the agent reports nothing): "Not started".
pub fn send_not_started(s: &mut Rundr) {
    recorded(s, State::NotStarted, 120_000, None, false);
}

/// The terminal ended.
pub fn send_gone(s: &mut Rundr) {
    recorded(s, State::Gone, 600_000, None, false);
}

/// The core cannot say what became of it.
pub fn send_unknown(s: &mut Rundr) {
    recorded(s, State::Unknown, 3_600_000, None, false);
}

/// A question about lines that is going: the line under the toolbar, not on a note.
pub fn send_ask(s: &mut Rundr) {
    let mut record = recorded(s, State::Working { turn: 3, since: 0 }, 20_000, None, false);
    record.kind = SendKind::Ask;
    record.places[0].note = None;
    if let Some(v) = s.changes.get_mut("sp1") {
        v.sends.records = vec![record];
    }
}

/// The Overview: three sends are open (working, needs the person, answered and not looked at), each with what it offers.
pub fn send_overview(s: &mut Rundr) {
    let now = rundr_service::system_now();
    let first = recorded(s, State::Working { turn: 3, since: 0 }, 40_000, None, false);
    let mut blocked = first.clone();
    blocked.id = "blocked".to_owned();
    blocked.state = State::NeedsYou { turn: 3 };
    blocked.places[0].path = "src/fold.rs".to_owned();
    let mut answered = first.clone();
    answered.id = "answered".to_owned();
    answered.state = State::Answered { end: End::Done, at: now - 120_000 };
    answered.changed = Some(1);
    answered.places[0].path = "src/lib.rs".to_owned();
    for r in [&blocked, &answered] {
        s.sends.ledger.keep("sp1", r.clone());
    }
    if let Some(v) = s.changes.get_mut("sp1") {
        v.mode = rundr_change::Mode::Overview;
        v.sends.kept.extend(["blocked".to_owned(), "answered".to_owned()]);
        v.sends.records = vec![first, blocked, answered];
    }
}

/// "Since your note 14:02": the source the status's "Show changes" opens, read against the snapshot taken just before the send, in the picker beside the other two "Since" sources.
pub fn send_source(s: &mut Rundr) {
    since_of(s, SinceShape::Some, Kind::Send);
    if let Some(v) = s.changes.get_mut("sp1") {
        let at = fixture_commits::SNAP_AT;
        if let Some(all) = v.parked.as_deref_mut() {
            all.subject.worktree.since.send = Some(rundr_git::snapshot::Brief { id: "a".repeat(40), kind: Kind::Send, taken_at: at, files: 3, capped: Default::default() });
        }
    }
}

/// The source picker, open, with "Since your note 14:02" beside the other two "Since" rows (the person asked to see changes since a send).
pub fn send_menu(s: &mut Rundr) {
    menu(s);
    if let Some(v) = s.changes.get_mut("sp1") {
        v.subject.worktree.since.send = Some(rundr_git::snapshot::Brief { id: "a".repeat(40), kind: Kind::Send, taken_at: fixture_commits::SNAP_AT + 60_000, files: 2, capped: Default::default() });
    }
}

/// The Changes panel beside the terminals at `panel` points wide (the window is 1280 wide), the first note answered.
fn beside_at(s: &mut Rundr, panel: f32) {
    send_touched(s);
    s.side_put("sp1", crate::scenes::side::beside(rundr_ui::window::Panel::Changes, None, rundr_feature_side::Focus::Panel));
    let terminals = 1280.0 - 240.0 - 24.0 - panel;
    s.ui.side.entry("sp1".to_owned()).or_default().terminal_width = Some(terminals);
    screen(s, "p1", "t1", TESTS);
    focus(s, "p1");
}

pub fn side_352(s: &mut Rundr) {
    beside_at(s, 352.0);
}

pub fn side_480(s: &mut Rundr) {
    beside_at(s, 480.0);
}
