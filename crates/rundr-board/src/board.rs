//! The board: the fold of one log. `Board::plan` (in `plan`) checks a command against the board and answers with the events to write, changing nothing; the owner appends them to the log and
//! only then `fold`s what is on disk, so the board is never ahead of its log. `Board::due` is the same for leases that ran out.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use crate::actor::{Actor, ActorKind};
use crate::command::{Hold, Message, Snapshot, TaskRow, Thread};
use crate::event::{Client, Event, Id, Ms};
use crate::machine::{self, ClaimRec, Effect, State, TaskState};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Msg {
    pub channel: String,
    /// The root of its thread: its own id for a root.
    pub thread: u64,
    pub by: Actor,
    pub text: String,
    pub labels: BTreeMap<String, String>,
    pub at: Ms,
    pub version: u32,
}

impl Msg {
    /// The message a `message` event makes at position `pos`; none for another event.
    pub fn of(event: &Event, pos: u64) -> Option<Msg> {
        let Event::Message { at, channel, thread, by, text, labels, version, .. } = event else { return None };
        let root = thread.as_deref().and_then(parse).unwrap_or(pos);
        Some(Msg { channel: channel.clone(), thread: root, by: by.clone(), text: text.clone(), labels: labels.clone(), at: *at, version: *version })
    }
}

/// A task: who owns it and what it needs, with the epoch of its claims (the fence). Its state carries the claim, the hold and how it ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Task {
    pub owner: Actor,
    pub assigned: Option<Actor>,
    pub needs: Vec<u64>,
    pub state: State,
    /// Raised by each claim.
    pub epoch: u64,
    /// A person let it through (`task.approved`, or their own `assign` of it to a profile): a task an agent made reaches other agents only so.
    pub approved: bool,
    pub created_at: Ms,
    pub changed_at: Ms,
    /// When the live claim was made (its `task.claimed`): a renewal, an assignment or any other change does not move it. Meaningful only while the task is claimed.
    pub claimed_at: Ms,
}

pub(crate) fn parse_all(ids: &[Id]) -> Vec<u64> {
    ids.iter().filter_map(|x| parse(x)).collect()
}

impl Task {
    pub fn new(at: Ms, by: &Actor, assigned: &Option<Actor>, needs: &[Id], waits: bool) -> Task {
        Task {
            owner: by.clone(),
            assigned: assigned.clone(),
            needs: parse_all(needs),
            state: if waits { State::Waiting } else { State::Ready },
            epoch: 0,
            approved: false,
            created_at: at,
            changed_at: at,
            claimed_at: at,
        }
    }

    pub fn lease(&self) -> Option<Ms> {
        self.state.claim().map(|c| c.until)
    }

    /// Whether an agent is behind the task: it made the message a task or wrote its text (`author`).
    pub fn by_agent(&self, author: &Actor) -> bool {
        self.owner.kind == ActorKind::Agent || author.kind == ActorKind::Agent
    }

    /// Whether the task waits for the person, whatever it is doing: an agent is behind it, nobody let it through, and it is not kept for the agent that made it a task.
    pub fn awaits_person(&self, author: &Actor) -> bool {
        self.by_agent(author) && !self.approved && self.assigned.as_ref().is_none_or(|a| a.id != self.owner.id)
    }

    /// Whether the task waits for the person and `state` (as it reads now) is `ready` or `waiting`: what the list and the page call proposed.
    pub fn proposed(&self, author: &Actor, state: TaskState) -> bool {
        self.awaits_person(author) && matches!(state, TaskState::Ready | TaskState::Waiting)
    }

    fn live(&self, epoch: u64) -> bool {
        self.epoch == epoch && self.state.kind() == TaskState::Claimed
    }

    /// One fact of the log about this task: a fact the task has moved on from, or from a claim that is over, changes nothing. `waits` says whether a task the new (or present) needs
    /// names has not completed; the board knows it, the task does not.
    pub fn apply(&mut self, event: &Event, waits: bool) -> Vec<Effect> {
        let before = self.state.kind();
        let mut effects = vec![];
        match event {
            Event::TaskAssigned { at, assigned, .. } if before.is_open() => {
                self.assigned = assigned.clone();
                self.changed_at = *at;
            }
            Event::TaskApproved { .. } => self.approved = true,
            Event::TaskNeedsChanged { at, needs, .. } if before.is_open() && before != TaskState::Claimed => {
                self.needs = parse_all(needs);
                self.changed_at = *at;
                effects = machine::step(&mut self.state, machine::Event::Needs { waits });
            }
            Event::TaskReady { .. } => effects = machine::step(&mut self.state, machine::Event::Satisfied),
            Event::TaskClaimed { at, epoch, until, token_hash, by, request, .. } => {
                let claim = ClaimRec { by: by.clone(), until: *until, hash: token_hash.clone(), request: request.clone() };
                effects = machine::step(&mut self.state, machine::Event::Claim { claim });
                if before != TaskState::Claimed && self.state.kind() == TaskState::Claimed {
                    self.epoch = *epoch;
                    self.claimed_at = *at;
                }
            }
            Event::TaskRenewed { at, epoch, until, .. } if self.live(*epoch) => {
                if let State::Claimed { claim } = &mut self.state {
                    claim.until = *until;
                    self.changed_at = *at;
                }
            }
            Event::TaskReleased { epoch, .. } | Event::TaskExpired { epoch, .. } if self.live(*epoch) => effects = machine::step(&mut self.state, machine::Event::Released),
            Event::TaskCompleted { epoch, result, .. } if self.live(*epoch) => effects = machine::step(&mut self.state, machine::Event::Complete { result: result.clone() }),
            Event::TaskFailed { epoch, reason, .. } if self.live(*epoch) => effects = machine::step(&mut self.state, machine::Event::Fail { reason: reason.clone() }),
            Event::TaskBlocked { kind, reason, .. } => {
                effects = machine::step(&mut self.state, machine::Event::Block { hold: Hold { kind: kind.clone(), reason: reason.clone() } });
            }
            Event::TaskUnblocked { .. } => effects = machine::step(&mut self.state, machine::Event::Unblock { waits }),
            Event::TaskCanceled { reason, .. } => effects = machine::step(&mut self.state, machine::Event::Cancel { reason: reason.clone() }),
            Event::TaskReopened { .. } => effects = machine::step(&mut self.state, machine::Event::Reopen),
            _ => {}
        }
        if self.state.kind() != before {
            self.changed_at = event.at();
        }
        effects
    }
}

/// A task finished longer ago than this is left out of the snapshot (30 days).
pub const OMITTED_AFTER: Ms = 30 * 24 * 60 * 60_000;

/// The hash a claim keeps of its token.
pub(crate) fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A live claim, as the engine that follows the holder's terminal reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: Id,
    pub epoch: u64,
    pub by: Actor,
    /// When the lease ends.
    pub until: Ms,
    /// When the claim, or its last renewal, was written.
    pub since: Ms,
}

/// Everything the log says. Equal boards are what a replay of equal logs makes; the table test holds a live board to its replay.
#[derive(Debug, Default, PartialEq)]
pub struct Board {
    /// Events folded: the position of the last one.
    pub(crate) len: u64,
    pub(crate) msgs: BTreeMap<u64, Msg>,
    /// Root -> its replies, oldest first.
    pub(crate) replies: BTreeMap<u64, Vec<u64>>,
    pub(crate) tasks: BTreeMap<u64, Task>,
    /// A task -> the tasks that need it.
    pub(crate) waiters: BTreeMap<u64, BTreeSet<u64>>,
    /// The live claims by lease end: what `due` and `next_due` read.
    pub(crate) leases: BTreeSet<(Ms, u64)>,
    /// What a client's `id` landed with, by the person that sent it and the id: (the message, the digest of its content).
    pub(crate) clients: BTreeMap<(String, String), (u64, String)>,
}

pub(crate) fn parse(id: &str) -> Option<u64> {
    let id = id.strip_prefix('#').unwrap_or(id);
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn show(id: u64) -> Id {
    id.to_string()
}

impl Board {
    pub fn new() -> Board {
        Board::default()
    }

    /// The fold: a board is what its log says.
    pub fn replay(events: impl IntoIterator<Item = Event>) -> Board {
        let mut board = Board::new();
        for event in events {
            board.fold_one(&event);
        }
        board
    }

    /// Where the board stands in its log: the position of the last event folded, as `Log::since` takes it. Opaque, like an id.
    pub fn cursor(&self) -> String {
        show(self.len)
    }

    pub(crate) fn completed(&self, id: u64) -> bool {
        self.tasks.get(&id).is_some_and(|t| matches!(t.state, State::Completed { .. }))
    }

    /// Whether a task it needs has not completed.
    pub(crate) fn waits(&self, needs: &[u64]) -> bool {
        needs.iter().any(|n| !self.completed(*n))
    }

    /// What a task event needs of the board: whether the needs it sets (or the task has, for an unblock) wait for a task that has not completed.
    pub(crate) fn waits_for(&self, task: u64, event: &Event) -> bool {
        match event {
            Event::TaskNeedsChanged { needs, .. } => self.waits(&parse_all(needs)),
            Event::TaskUnblocked { .. } => self.tasks.get(&task).is_some_and(|t| self.waits(&t.needs)),
            _ => false,
        }
    }

    fn set_waiters(&mut self, id: u64, old: &[u64], new: &[u64]) {
        for n in old {
            if let Some(set) = self.waiters.get_mut(n) {
                set.remove(&id);
            }
        }
        for n in new {
            self.waiters.entry(*n).or_default().insert(id);
        }
    }

    /// Folds events that are on disk, in order. A fact that refers to what is not there, or that a task has moved on from, changes nothing (a log read from outside is trusted no further);
    /// an event this build does not know keeps its position.
    pub fn fold(&mut self, events: &[Event]) {
        for event in events {
            self.fold_one(event);
        }
    }

    fn fold_one(&mut self, event: &Event) {
        self.len += 1;
        let pos = self.len;
        match event {
            Event::Message { by, thread, client, .. } => {
                if let Some(t) = thread
                    && !parse(t).is_some_and(|r| self.msgs.get(&r).is_some_and(|m| m.thread == r))
                {
                    return;
                }
                let Some(msg) = Msg::of(event, pos) else { return };
                if msg.thread != pos {
                    self.replies.entry(msg.thread).or_default().push(pos);
                }
                self.msgs.insert(pos, msg);
                if let Some(Client { id, digest }) = client {
                    self.clients.entry((by.person_id().to_owned(), id.clone())).or_insert((pos, digest.clone()));
                }
            }
            Event::Labels { id, set, remove, .. } => {
                if let Some(m) = parse(id).and_then(|n| self.msgs.get_mut(&n)) {
                    m.labels.extend(set.clone());
                    for k in remove {
                        m.labels.remove(k);
                    }
                }
            }
            Event::TaskCreated { at, id, needs, assigned, by } => {
                let Some(n) = parse(id).filter(|n| self.msgs.get(n).is_some_and(|m| m.thread == *n) && !self.tasks.contains_key(n)) else { return };
                let task = Task::new(*at, by, assigned, needs, self.waits(&parse_all(needs)));
                self.set_waiters(n, &[], &task.needs);
                self.tasks.insert(n, task);
            }
            Event::Unknown => {}
            other => {
                let Some(n) = other.task().and_then(|id| parse(id)).filter(|n| self.tasks.contains_key(n)) else { return };
                let waits = self.waits_for(n, other);
                let t = self.tasks.get_mut(&n).expect("checked");
                let (lease, needs) = (t.lease(), t.needs.clone());
                t.apply(other, waits);
                let (now_lease, now_needs) = (t.lease(), t.needs.clone());
                if lease != now_lease {
                    if let Some(until) = lease {
                        self.leases.remove(&(until, n));
                    }
                    if let Some(until) = now_lease {
                        self.leases.insert((until, n));
                    }
                }
                if needs != now_needs {
                    self.set_waiters(n, &needs, &now_needs);
                }
            }
        }
    }

    /// Lapsed leases: the `task.expired` of each, ordered by lease end then id, for the owner of the log to append and fold. Nothing arms a timer; `next_due` says when to look.
    pub fn due(&self, now: Ms) -> Vec<Event> {
        self.leases
            .iter()
            .take_while(|(_, id)| self.tasks[id].state.lapsed(now))
            .map(|(_, id)| Event::TaskExpired { at: now, id: show(*id), epoch: self.tasks[id].epoch, reason: None })
            .collect()
    }

    /// Every live claim (a lapsed one that nothing has written an expiry for included), by lease end.
    pub fn held(&self) -> Vec<Held> {
        self.leases
            .iter()
            .filter_map(|(until, id)| {
                let t = self.tasks.get(id)?;
                Some(Held { id: show(*id), epoch: t.epoch, by: t.state.claim()?.by.clone(), until: *until, since: t.changed_at })
            })
            .collect()
    }

    /// The earliest lease end, for the engine's timer.
    pub fn next_due(&self) -> Option<Ms> {
        self.leases.first().map(|(until, _)| *until)
    }

    /// The tasks that waited for `id` and have nothing else to wait for once it has completed.
    pub(crate) fn readied_by(&self, id: u64) -> Vec<u64> {
        let Some(set) = self.waiters.get(&id) else { return vec![] };
        set.iter().copied().filter(|w| self.tasks.get(w).is_some_and(|t| t.state.kind() == TaskState::Waiting && t.needs.iter().all(|n| *n == id || self.completed(*n)))).collect()
    }

    pub(crate) fn message_of(&self, id: u64, m: &Msg) -> Message {
        let mut labels = m.labels.clone();
        if let Some(t) = self.tasks.get(&id) {
            labels.insert("board.task".to_owned(), t.state.kind().word().to_owned());
        }
        Message { id: show(id), channel: m.channel.clone(), thread: show(m.thread), by: m.by.clone(), text: m.text.clone(), labels, at: m.at, version: m.version }
    }

    pub(crate) fn message(&self, id: u64) -> Option<Message> {
        Some(self.message_of(id, self.msgs.get(&id)?))
    }

    /// A task's row. With `now`, a claim whose lease has run out reads as it is claimable: `ready`, held by no one.
    pub(crate) fn row_of(&self, id: u64, m: &Msg, t: &Task, now: Option<Ms>) -> TaskRow {
        let lapsed = now.is_some_and(|now| t.state.lapsed(now));
        let state = if lapsed { TaskState::Ready } else { t.state.kind() };
        let replies = self.replies.get(&id);
        let mut labels = m.labels.clone();
        labels.insert("board.task".to_owned(), state.word().to_owned());
        let claim = t.state.claim().filter(|_| !lapsed);
        TaskRow {
            id: show(id),
            channel: m.channel.clone(),
            title: m.text.lines().next().unwrap_or("").to_owned(),
            state,
            owner: t.owner.clone(),
            assigned: t.assigned.clone(),
            holder: claim.map(|c| c.by.clone()),
            until: claim.map(|c| c.until),
            needs: t.needs.iter().map(|n| show(*n)).collect(),
            waiting_on: t.needs.iter().filter(|n| !self.completed(**n)).map(|n| show(*n)).collect(),
            hold: t.state.hold().cloned(),
            outcome: t.state.outcome().map(str::to_owned),
            labels,
            created_at: t.created_at,
            changed_at: t.changed_at,
            claimed_at: claim.map(|_| t.claimed_at),
            last_post_at: replies.and_then(|r| r.last()).and_then(|r| self.msgs.get(r)).map_or(m.at, |r| r.at),
            replies: replies.map_or(0, |r| r.len() as u32),
            epoch: t.epoch,
            proposed: t.proposed(&m.by, state),
            text_by: (m.by.id != t.owner.id).then(|| m.by.clone()),
        }
    }

    pub(crate) fn row(&self, id: u64, now: Option<Ms>) -> Option<TaskRow> {
        Some(self.row_of(id, self.msgs.get(&id)?, self.tasks.get(&id)?, now))
    }

    /// Every task, oldest first, as of `now`, except those finished more than [`OMITTED_AFTER`] ago: the log keeps them (`thread` still answers them), the snapshot counts them in `omitted`.
    pub fn snapshot(&self, now: Ms) -> Snapshot {
        let old = |t: &Task| t.state.kind().is_finished() && now - t.changed_at > OMITTED_AFTER;
        let omitted = self.tasks.values().filter(|t| old(t)).count();
        Snapshot { cursor: self.cursor(), at: now, tasks: self.tasks.iter().filter(|(_, t)| !old(t)).filter_map(|(id, _)| self.row(*id, Some(now))).collect(), omitted }
    }

    /// The value of a label of message `id`, as the log has it.
    pub fn label(&self, id: &str, key: &str) -> Option<&str> {
        self.msgs.get(&parse(id)?)?.labels.get(key).map(String::as_str)
    }

    /// A thread: its root, its replies oldest first and, for a task, the task view as the log has it (a lapsed lease is seen by `until`).
    pub fn thread(&self, id: &str) -> Option<Thread> {
        let n = parse(id)?;
        let root = self.message(self.msgs.get(&n)?.thread)?;
        let root_id = parse(&root.id)?;
        let replies = self.replies.get(&root_id).map(|r| r.iter().filter_map(|x| self.message(*x)).collect()).unwrap_or_default();
        Some(Thread { root, replies, task: self.row(root_id, None) })
    }
}
