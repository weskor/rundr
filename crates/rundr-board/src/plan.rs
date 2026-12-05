//! `Board::plan`: a command is checked against the board as it stands and turned into the reply and the events to write; nothing is folded, so a refusal and a success both leave the board as
//! it was. The owner of the log appends the events, and folds them once they are on disk. A claim whose lease ran out is seen as it is: the write that finds it writes `task.expired`
//! first, so the board and its log agree on why the task was claimable.

use std::collections::{BTreeMap, BTreeSet};

use crate::actor::{Actor, ActorKind};
use crate::board::{Board, Msg, Task, parse, parse_all, show, token_hash};
use crate::command::{Claim, Command, Outcome, Refusal, Reply};
use crate::event::{Client, Event, Id, MESSAGE_VERSION, Ms};
use crate::machine::{ClaimRec, TaskState};
use crate::offer;

pub const LEASE_DEFAULT: Ms = 15 * 60_000;
pub const LEASE_MIN: Ms = 30_000;
/// The reason of the expiry of a claim whose answer was lost and that was asked again: the claim is the same attempt's, replaced by one whose token the caller gets.
pub const ANSWER_LOST: &str = "answer_lost";
pub const LEASE_MAX: Ms = 60 * 60_000;
const NEEDS_MAX: usize = 20;
const NOTE_MAX: usize = 1000;
const WALK_MAX: usize = 500;

enum Answer {
    /// A message, as it is after the events.
    Message(u64),
    /// A task, as it is after the events.
    Task(u64, Outcome),
    Claim { id: u64, token: String },
}

struct Plan {
    events: Vec<Event>,
    answer: Answer,
}

/// A task as a write sees it: a lapsed claim is already over (and `expire` is the event that says so).
struct Look<'a> {
    t: &'a Task,
    state: TaskState,
    claim: Option<&'a ClaimRec>,
    expire: Option<Event>,
}

fn n(id: u64) -> String {
    format!("#{id}")
}

fn invalid(words: impl Into<String>) -> Refusal {
    Refusal::new("invalid_request", words)
}

fn not_found(id: &str) -> Refusal {
    Refusal::new("message_not_found", format!("There is no message {id:?} on this board: read the channel to find its id."))
}

fn claim_lost(id: u64) -> Refusal {
    Refusal::new("claim_lost", format!("This claim on task {} is over (its lease ran out, or the task moved on): claim it again.", n(id)))
}

fn finished(id: u64, state: TaskState) -> Refusal {
    let way = if state == TaskState::Failed { "its owner can reopen it to try again" } else { "read it for how it ended" };
    Refusal::new("task_finished", format!("Task {} is {}, so this changes nothing: {way}.", n(id), state.word()))
}

fn not_owned(id: u64, owner: &Actor) -> Refusal {
    Refusal::new("task_not_owned", format!("Task {} belongs to {}: only its owner changes it, so ask them or make a task of your own.", n(id), owner.name))
}

fn reserved(key: &str) -> Refusal {
    Refusal::new(
        "reserved_label",
        format!("{key:?} is a reserved label: names under board. are the board's own (a task's state, set by its own writes), and names under rundr. are the engine's."),
    )
}

fn engine_only(by: &Actor) -> Result<(), Refusal> {
    if by.kind == ActorKind::Engine {
        Ok(())
    } else {
        Err(Refusal::new("task_not_owned", "Only rundr's engine extends or ends a claim without its token: renew or release it with the epoch and token your claim answered."))
    }
}

fn invalid_needs(words: impl Into<String>) -> Refusal {
    Refusal::new("invalid_needs", words)
}

fn note(what: &str, text: &str) -> Result<(), Refusal> {
    if text.trim().is_empty() {
        return Err(invalid(format!("The {what} is empty: say it in a sentence.")));
    }
    if text.chars().count() > NOTE_MAX {
        return Err(invalid(format!("The {what} is over {NOTE_MAX} characters: shorten it, and put the rest in a reply.")));
    }
    Ok(())
}

fn text_ok(text: &str) -> Result<(), Refusal> {
    if text.trim().is_empty() { Err(invalid("The text is empty: say what it is.")) } else { Ok(()) }
}

pub(crate) fn channel_ok(channel: &str) -> Result<(), Refusal> {
    if channel.is_empty() || channel.starts_with('/') || channel.ends_with('/') || channel.chars().any(char::is_whitespace) {
        return Err(invalid(format!("{channel:?} is not a channel: use a path of words without spaces, like work or work/web.")));
    }
    Ok(())
}

/// Labels a write may set: none of the board's (`board.`), and the engine's (`rundr.`) only for the engine.
fn labels_ok(keys: impl Iterator<Item = impl AsRef<str>>, engine: bool) -> Result<(), Refusal> {
    for k in keys {
        let k = k.as_ref();
        if k.is_empty() {
            return Err(invalid("A label needs a name: write it as key=value."));
        }
        if k.starts_with("board.") || (!engine && k.starts_with("rundr.")) {
            return Err(reserved(k));
        }
    }
    Ok(())
}

fn lease(ms: Option<Ms>) -> Result<Ms, Refusal> {
    let ms = ms.unwrap_or(LEASE_DEFAULT);
    if !(LEASE_MIN..=LEASE_MAX).contains(&ms) {
        return Err(invalid("A lease is 30 seconds to 1 hour: ask for one in that range, or none for 15 minutes."));
    }
    Ok(ms)
}

/// The agent an assignment names, by its whole actor id.
fn assignee(id: &str) -> Result<Actor, Refusal> {
    Actor::from_id(id).ok_or_else(|| invalid(format!("{id:?} is not an agent's id: write it as local:user:<login>+<profile>, like local:user:wes+fixer, or return the task to the pool.")))
}

fn digest(parts: serde_json::Value) -> String {
    parts.to_string()
}

impl Board {
    /// Checks a command against the board and answers with the reply and the events to append, in order. Changes nothing: not on a refusal, not on success. The owner of the log appends the
    /// events, and `fold`s them once they are on disk, so the board is never ahead of its log. Reads no clock and touches no disk.
    pub fn plan(&self, command: Command, by: &Actor, now: Ms) -> Result<(Reply, Vec<Event>), Refusal> {
        self.plan_for(command, by, None, now)
    }

    /// [`Board::plan`] for a command that came with a request id (the engine's: the command line's, kept through its retries). A claim keeps it, and a claim asked again with the same id by the same actor
    /// is found by it, whichever engine made the claim: when the token it is asked with is not the claim's (a new engine has none of the first life's), that claim is ended as the engine
    /// ([`ANSWER_LOST`], nothing said in the thread) and the task is claimed again, so the caller gets one claim with a token and no second task is taken.
    pub fn plan_for(&self, command: Command, by: &Actor, request: Option<&str>, now: Ms) -> Result<(Reply, Vec<Event>), Refusal> {
        let Plan { mut events, answer } = self.build(&command, by, request, now)?;
        if let Some(done) = events.iter().find_map(|e| if let Event::TaskCompleted { id, .. } = e { parse(id) } else { None }) {
            for w in self.readied_by(done) {
                events.push(Event::TaskReady { at: now, id: show(w) });
            }
        }
        let reply = self.answer(answer, &events, now);
        Ok((reply, events))
    }

    /// `plan`, then `fold` of its events at once: for tests and for tools with no log to write. An engine that keeps a log appends between the two.
    pub fn apply(&mut self, command: Command, by: &Actor, now: Ms) -> Result<(Reply, Vec<Event>), Refusal> {
        let (reply, events) = self.plan(command, by, now)?;
        self.fold(&events);
        Ok((reply, events))
    }

    /// The message `id` as it is once `events` (which start at the next position) are folded.
    fn message_after(&self, id: u64, events: &[Event]) -> crate::command::Message {
        let mut msg = self.msgs.get(&id).cloned();
        for (i, e) in events.iter().enumerate() {
            let pos = self.len + 1 + i as u64;
            match e {
                Event::Labels { id: l, set, remove, .. } if parse(l) == Some(id) => {
                    if let Some(m) = msg.as_mut() {
                        m.labels.extend(set.clone());
                        for k in remove {
                            m.labels.remove(k);
                        }
                    }
                }
                e => {
                    if let Some(new) = Msg::of(e, pos).filter(|_| pos == id) {
                        msg = Some(new);
                    }
                }
            }
        }
        self.message_of(id, &msg.expect("a planned message is there"))
    }

    /// The task `id` and its root as they are once `events` are folded; only the events about `id` are read.
    fn task_after(&self, id: u64, events: &[Event]) -> (Msg, Task) {
        let mut msg = self.msgs.get(&id).cloned();
        let mut task = self.tasks.get(&id).cloned();
        for (i, e) in events.iter().enumerate() {
            let pos = self.len + 1 + i as u64;
            match e {
                Event::Message { .. } => {
                    if let Some(new) = Msg::of(e, pos).filter(|_| pos == id) {
                        msg = Some(new);
                    }
                }
                Event::TaskCreated { at, id: made, needs, assigned, by } if parse(made) == Some(id) => {
                    task = Some(Task::new(*at, by, assigned, needs, self.waits(&parse_all(needs))));
                }
                other if other.task().and_then(|x| parse(x)) == Some(id) => {
                    if let Some(t) = task.as_mut() {
                        t.apply(other, self.waits_for(id, other));
                    }
                }
                _ => {}
            }
        }
        (msg.expect("a planned task has its root"), task.expect("a planned task is there"))
    }

    fn answer(&self, answer: Answer, events: &[Event], now: Ms) -> Reply {
        match answer {
            Answer::Message(id) => Reply::Message { message: self.message_after(id, events) },
            Answer::Task(id, outcome) => {
                let (m, t) = self.task_after(id, events);
                Reply::Task { task: self.row_of(id, &m, &t, Some(now)), outcome }
            }
            Answer::Claim { id, token } => {
                let (m, t) = self.task_after(id, events);
                let until = t.lease().unwrap_or(now);
                Reply::Claim { task: self.row_of(id, &m, &t, Some(now)), claim: Claim { epoch: t.epoch, token, until }, lease_ms: until - now }
            }
        }
    }

    /// What `claim --ready` says when it has nothing for `by`: that, and how many tasks in the channel wait for a person to let them through, so an agent does not go looking for another way.
    fn nothing_ready(&self, channel: &str, labels: &std::collections::BTreeMap<String, String>, by: &Actor, now: Ms) -> String {
        let under = channel.strip_suffix('/').map(|p| format!("{p}/"));
        let (mut others, mut own) = (0u32, 0u32);
        let (mut others_people, mut own_people) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        for (k, t) in &self.tasks {
            let m = &self.msgs[k];
            let in_channel = match &under {
                Some(prefix) => m.channel == prefix[..prefix.len() - 1] || m.channel.starts_with(prefix.as_str()),
                None => m.channel == channel,
            };
            let state = if t.state.lapsed(now) { TaskState::Ready } else { t.state.kind() };
            if in_channel && t.proposed(&m.by, state) && labels.iter().all(|(a, b)| m.labels.get(a) == Some(b)) {
                let person = t.owner.person_id().rsplit(':').next().unwrap_or_default().to_owned();
                if t.owner.id == by.id {
                    own += 1;
                    own_people.insert(person);
                } else {
                    others += 1;
                    others_people.insert(person);
                }
            }
        }
        let mut words = format!("No ready task in {channel} for you.");
        let waits = |count: u32, what: &str, people: std::collections::BTreeSet<String>| {
            let who = people.into_iter().collect::<Vec<_>>().join(" and ");
            match count {
                1 => format!("1 task {what} waits for {who} to let it through"),
                _ => format!("{count} tasks {what} wait for {who} to let them through"),
            }
        };
        for (count, what, people) in [(others, "another agent made", others_people), (own, "you proposed", own_people)] {
            if count > 0 {
                words += &format!(" {}.", waits(count, what, people));
            }
        }
        words
    }

    fn look(&self, id: &str, now: Ms) -> Result<(u64, Look<'_>), Refusal> {
        let key = parse(id).filter(|k| self.msgs.contains_key(k)).ok_or_else(|| not_found(id))?;
        let Some(t) = self.tasks.get(&key) else {
            return Err(Refusal::new("not_a_task", format!("Message {} is no task: make it one with `rundr board tasks create {}`.", n(key), key)));
        };
        let (state, claim, expire) = if t.state.lapsed(now) {
            (TaskState::Ready, None, Some(Event::TaskExpired { at: now, id: show(key), epoch: t.epoch, reason: None }))
        } else {
            (t.state.kind(), t.state.claim(), None)
        };
        Ok((key, Look { t, state, claim, expire }))
    }

    /// The claim is live and is the epoch's: the engine's fence, which has no token.
    fn fenced_epoch<'a>(l: &Look<'a>, id: u64, epoch: u64) -> Result<&'a ClaimRec, Refusal> {
        match l.claim {
            Some(c) if l.t.epoch == epoch => Ok(c),
            _ => Err(claim_lost(id)),
        }
    }

    /// The claim is live, is the epoch's, is the token's, and is `by`'s: the token is a fence against a stale or replaced holder, and the actor that made the claim is the one that settles it.
    fn fenced(l: &Look<'_>, id: u64, epoch: u64, token: &str, by: &Actor) -> Result<(), Refusal> {
        let c = Self::fenced_epoch(l, id, epoch)?;
        if c.hash == token_hash(token) && c.by.id == by.id { Ok(()) } else { Err(claim_lost(id)) }
    }

    fn owner_only(l: &Look<'_>, id: u64, by: &Actor) -> Result<(), Refusal> {
        if by.acts_as(&l.t.owner) { Ok(()) } else { Err(not_owned(id, &l.t.owner)) }
    }

    /// Whether the caller's person sent this client `id` before: its message, or `duplicate_id` when it landed with other content. Ids are the person's own: two people may use one.
    fn landed(&self, by: &Actor, client: &Option<String>, digest: &str) -> Result<Option<u64>, Refusal> {
        let Some(id) = client else { return Ok(None) };
        match self.clients.get(&(by.person_id().to_owned(), id.clone())) {
            None => Ok(None),
            Some((m, d)) if d == digest => Ok(Some(*m)),
            Some(_) => Err(Refusal::new("duplicate_id", format!("The id {id:?} landed with other content: use a new id for a new message, or send the same content again."))),
        }
    }

    /// Prerequisites: tasks that are there and not canceled, and none that closes a cycle through `me` (a task that is being changed).
    fn check_needs(&self, raw: &[Id], me: Option<u64>) -> Result<Vec<u64>, Refusal> {
        if raw.len() > NEEDS_MAX {
            return Err(invalid(format!("A task needs at most {NEEDS_MAX} others: name the ones that matter, and chain the rest.")));
        }
        let mut out: Vec<u64> = Vec::new();
        for r in raw {
            let k = parse(r).ok_or_else(|| invalid_needs(format!("{r:?} is no task id: name a task by its id, as `rundr board tasks` lists it.")))?;
            if Some(k) == me {
                return Err(invalid_needs(format!("Task {} cannot need itself: name another task, or none.", n(k))));
            }
            match self.tasks.get(&k) {
                None => return Err(invalid_needs(format!("{} is no task on this board: name a task by its id, as `rundr board tasks` lists it.", n(k)))),
                Some(t) if t.state.kind() == TaskState::Canceled => {
                    return Err(invalid_needs(format!("Task {} was canceled, so it will never complete: need another task, or none.", n(k))));
                }
                Some(_) => {}
            }
            if !out.contains(&k) {
                out.push(k);
            }
        }
        if let Some(me) = me {
            let mut seen: BTreeSet<u64> = BTreeSet::new();
            let mut stack = out.clone();
            while let Some(k) = stack.pop() {
                if k == me {
                    return Err(invalid_needs(format!("Task {} would wait for itself through the tasks it needs: drop the need that closes the loop.", n(me))));
                }
                if !seen.insert(k) {
                    continue;
                }
                if seen.len() > WALK_MAX {
                    return Err(invalid_needs(format!("Too many tasks stand behind those it would need (over {WALK_MAX}) to be sure of no loop: need fewer, or nearer ones.")));
                }
                if let Some(t) = self.tasks.get(&k).filter(|_| !self.completed(k)) {
                    stack.extend(t.needs.iter().copied());
                }
            }
        }
        Ok(out)
    }

    fn claim_one(&self, id: &str, by: &Actor, token: &str, lease_ms: Option<Ms>, request: Option<&str>, now: Ms) -> Result<Plan, Refusal> {
        let lease = lease(lease_ms)?;
        if token.is_empty() {
            return Err(invalid("A claim needs a token of its own: the caller makes 128 random bits."));
        }
        let (key, l) = self.look(id, now)?;
        if l.state.is_finished() {
            return Err(finished(key, l.state));
        }
        if let Some(a) = l.t.assigned.as_ref().filter(|a| a.id != by.id) {
            return Err(Refusal::new(
                "task_assigned",
                format!("Task {} is assigned to {}: only that profile claims it, or its owner returns it to the pool with `tasks assign {} --pool`.", n(key), a.id, key),
            ));
        }
        let hash = token_hash(token);
        match l.state {
            TaskState::Claimed => {
                let c = l.claim.expect("a live claimed task has its claim");
                if c.hash == hash && c.by.id == by.id {
                    return Ok(Plan { events: vec![], answer: Answer::Claim { id: key, token: token.to_owned() } });
                }
                if c.by.id == by.id && request.is_some() && c.request.as_deref() == request {
                    let ended = Event::TaskExpired { at: now, id: show(key), epoch: l.t.epoch, reason: Some(ANSWER_LOST.to_owned()) };
                    let claimed = Event::TaskClaimed { at: now, id: show(key), epoch: l.t.epoch + 1, until: now + lease, token_hash: hash, by: by.clone(), request: request.map(str::to_owned) };
                    return Ok(Plan { events: vec![ended, claimed], answer: Answer::Claim { id: key, token: token.to_owned() } });
                }
                let who = &c.by.name;
                return Err(Refusal::new("task_claimed", format!("Task {} is claimed by {who}: read it, and claim it once their lease is over or they release it.", n(key))));
            }
            TaskState::Blocked => return Err(Refusal::new("task_blocked", format!("Task {} is held for a person: answer in its thread, and its owner unblocks it.", n(key)))),
            TaskState::Waiting => {
                let on: Vec<String> = l.t.needs.iter().filter(|x| !self.completed(**x)).map(|x| n(*x)).collect();
                return Err(Refusal::new("task_waiting", format!("Task {} waits for {}: claim it once they complete.", n(key), on.join(" "))));
            }
            _ => {}
        }
        let claimed = Event::TaskClaimed { at: now, id: show(key), epoch: l.t.epoch + 1, until: now + lease, token_hash: hash, by: by.clone(), request: request.map(str::to_owned) };
        Ok(Plan { events: l.expire.into_iter().chain([claimed]).collect(), answer: Answer::Claim { id: key, token: token.to_owned() } })
    }

    fn build(&self, command: &Command, by: &Actor, request: Option<&str>, now: Ms) -> Result<Plan, Refusal> {
        let pos = self.len + 1;
        match command {
            Command::Post { channel, text, labels, client_id } => {
                channel_ok(channel)?;
                text_ok(text)?;
                labels_ok(labels.keys(), by.kind == ActorKind::Engine)?;
                let d = digest(serde_json::json!(["post", channel, text, labels]));
                if let Some(m) = self.landed(by, client_id, &d)? {
                    return Ok(Plan { events: vec![], answer: Answer::Message(m) });
                }
                let client = client_id.clone().map(|id| Client { id, digest: d });
                Ok(Plan { events: vec![message(now, channel, None, by, text, labels, client)], answer: Answer::Message(pos) })
            }
            Command::Reply { id, text, client_id } => {
                text_ok(text)?;
                let target = parse(id).and_then(|k| self.msgs.get(&k)).ok_or_else(|| not_found(id))?;
                let root = target.thread;
                let channel = target.channel.clone();
                let d = digest(serde_json::json!(["reply", root, text]));
                if let Some(m) = self.landed(by, client_id, &d)? {
                    return Ok(Plan { events: vec![], answer: Answer::Message(m) });
                }
                let client = client_id.clone().map(|id| Client { id, digest: d });
                Ok(Plan { events: vec![message(now, &channel, Some(show(root)), by, text, &BTreeMap::new(), client)], answer: Answer::Message(pos) })
            }
            Command::Label { id, set, remove, expect } => {
                labels_ok(set.keys().chain(remove.iter()), by.kind == ActorKind::Engine)?;
                labels_ok(expect.keys().filter(|k| k.as_str() != "board.task"), true)?;
                if set.is_empty() && remove.is_empty() {
                    return Err(invalid("A label write sets or removes at least one label."));
                }
                let key = parse(id).filter(|k| self.msgs.contains_key(k)).ok_or_else(|| not_found(id))?;
                for (k, want) in expect {
                    let now_value = if k == "board.task" {
                        self.row(key, Some(now)).map(|r| r.state.word().to_owned())
                    } else {
                        self.msgs[&key].labels.get(k).cloned()
                    };
                    if &now_value != want {
                        return Err(Refusal::new("label_conflict", format!("The label {k:?} is not what the write expected (it is {now_value:?}): read the message and write again.")));
                    }
                }
                let e = Event::Labels { at: now, id: show(key), set: set.clone(), remove: remove.clone(), by: by.clone() };
                Ok(Plan { events: vec![e], answer: Answer::Message(key) })
            }
            Command::TaskCreate { channel, text, labels, needs, assign, client_id } => {
                channel_ok(channel)?;
                text_ok(text)?;
                labels_ok(labels.keys(), by.kind == ActorKind::Engine)?;
                let assigned = assign.as_deref().map(assignee).transpose()?;
                // a retry of a create that landed answers what landed, before today's board is asked whether its needs still stand
                let raw: Vec<String> = needs.iter().map(|r| parse(r).map_or_else(|| r.clone(), show)).collect();
                let d = digest(serde_json::json!(["task", channel, text, labels, raw, assigned.as_ref().map(|a| &a.id)]));
                if let Some(m) = self.landed(by, client_id, &d)? {
                    return Ok(Plan { events: vec![], answer: Answer::Task(m, Outcome::Created) });
                }
                let needs = self.check_needs(needs, None)?;
                let client = client_id.clone().map(|id| Client { id, digest: d });
                let created = Event::TaskCreated { at: now, id: show(pos), needs: needs.iter().map(|k| show(*k)).collect(), assigned, by: by.clone() };
                Ok(Plan { events: vec![message(now, channel, None, by, text, labels, client), created], answer: Answer::Task(pos, Outcome::Created) })
            }
            Command::TaskOf { id, needs, assign } => {
                let key = parse(id).filter(|k| self.msgs.contains_key(k)).ok_or_else(|| not_found(id))?;
                if self.tasks.contains_key(&key) {
                    return Err(Refusal::new("already_a_task", format!("Message {} is a task already: read it with `rundr board read {}`.", n(key), key)));
                }
                if self.msgs[&key].thread != key {
                    return Err(invalid(format!("Message {} is a reply: make a task of the thread it is in, {}.", n(key), n(self.msgs[&key].thread))));
                }
                let assigned = assign.as_deref().map(assignee).transpose()?;
                let needs = self.check_needs(needs, Some(key))?;
                let created = Event::TaskCreated { at: now, id: show(key), needs: needs.iter().map(|k| show(*k)).collect(), assigned, by: by.clone() };
                // a person who makes a task of an agent's post, as themselves, has acted on its text: that lets it through
                let approved = (by.kind == ActorKind::Person && self.msgs[&key].by.kind == ActorKind::Agent).then(|| Event::TaskApproved { at: now, id: show(key), by: by.clone() });
                Ok(Plan { events: [created].into_iter().chain(approved).collect(), answer: Answer::Task(key, Outcome::Created) })
            }
            Command::Claim { id, lease_ms, token } => self.claim_one(id, by, token, *lease_ms, request, now),
            Command::ClaimReady { channel, labels, from, lease_ms, token } => {
                lease(*lease_ms)?;
                if let Some(k) = labels.keys().find(|k| k.starts_with("board.")) {
                    return Err(reserved(k));
                }
                // a retry (the reply was lost) answers the claim it made, never a second task: it is found by its token, or by the request id it was asked with
                let hash = token_hash(token);
                let held = self.leases.iter().map(|(_, id)| *id).find(|id| {
                    let t = &self.tasks[id];
                    !t.state.lapsed(now) && t.state.claim().is_some_and(|c| c.by.id == by.id && (c.hash == hash || (request.is_some() && c.request.as_deref() == request)))
                });
                if let Some(key) = held {
                    return self.claim_one(&show(key), by, token, *lease_ms, request, now);
                }
                let under = channel.strip_suffix('/').map(|p| format!("{p}/"));
                let mut mine = None;
                let mut pool = None;
                for (k, t) in &self.tasks {
                    let m = &self.msgs[k];
                    let in_channel = match &under {
                        Some(prefix) => m.channel == prefix[..prefix.len() - 1] || m.channel.starts_with(prefix.as_str()),
                        None => m.channel == *channel,
                    };
                    if !in_channel || !(t.state.kind() == TaskState::Ready || t.state.lapsed(now)) || !labels.iter().all(|(a, b)| m.labels.get(a) == Some(b)) {
                        continue;
                    }
                    // a task that waits for the person is offered to nobody, its maker included: an agent keeps one for itself with `--for <its own profile>`
                    if t.awaits_person(&m.by) || !offer::instructs(by, &t.owner, &m.by, t.approved, from) {
                        continue;
                    }
                    // an assignment orders and narrows, and never widens: what is kept for the caller comes first, what is kept for another is not offered
                    match &t.assigned {
                        Some(a) if a.id == by.id => {
                            mine.get_or_insert(*k);
                        }
                        Some(_) => {}
                        None => {
                            pool.get_or_insert(*k);
                        }
                    }
                }
                let Some(key) = mine.or(pool) else {
                    return Err(Refusal::new("nothing_ready", self.nothing_ready(channel, labels, by, now)));
                };
                self.claim_one(&show(key), by, token, *lease_ms, request, now)
            }
            Command::Renew { id, epoch, token, lease_ms } => {
                let lease = lease(*lease_ms)?;
                let (key, l) = self.look(id, now)?;
                Self::fenced(&l, key, *epoch, token, by)?;
                let e = Event::TaskRenewed { at: now, id: show(key), epoch: *epoch, until: now + lease, by: by.clone() };
                Ok(Plan { events: vec![e], answer: Answer::Claim { id: key, token: token.clone() } })
            }
            Command::Release { id, epoch, token } => {
                let (key, l) = self.look(id, now)?;
                Self::fenced(&l, key, *epoch, token, by)?;
                Ok(Plan { events: vec![Event::TaskReleased { at: now, id: show(key), epoch: *epoch, by: by.clone() }], answer: Answer::Task(key, Outcome::Released) })
            }
            Command::Complete { id, epoch, token, result } => {
                if let Some(r) = result {
                    note("result", r)?;
                }
                let (key, l) = self.look(id, now)?;
                Self::fenced(&l, key, *epoch, token, by)?;
                let e = Event::TaskCompleted { at: now, id: show(key), epoch: *epoch, result: result.clone().filter(|r| !r.trim().is_empty()), by: by.clone() };
                Ok(Plan { events: vec![e], answer: Answer::Task(key, Outcome::Completed) })
            }
            Command::Fail { id, epoch, token, reason } => {
                note("reason", reason)?;
                let (key, l) = self.look(id, now)?;
                Self::fenced(&l, key, *epoch, token, by)?;
                let e = Event::TaskFailed { at: now, id: show(key), epoch: *epoch, reason: reason.clone(), by: by.clone() };
                Ok(Plan { events: vec![e], answer: Answer::Task(key, Outcome::Failed) })
            }
            Command::Block { id, reason, kind, epoch, token } => {
                note("reason", reason)?;
                if kind.as_deref() == Some("edited") {
                    return Err(invalid("The kind \"edited\" is the board's own: name what the hold is for in words of your own, like needs_input."));
                }
                let (key, l) = self.look(id, now)?;
                let held = match (epoch, token) {
                    (Some(e), Some(t)) => {
                        Self::fenced(&l, key, *e, t, by)?;
                        true
                    }
                    (None, None) => false,
                    _ => return Err(invalid("A hold through a claim carries its epoch and its token, both.")),
                };
                if !held {
                    Self::owner_only(&l, key, by)?;
                    if l.state == TaskState::Claimed {
                        let who = l.claim.map_or("someone", |c| c.by.name.as_str());
                        return Err(Refusal::new("task_claimed", format!("Task {} is claimed by {who}: cancel it to stop the work, or wait for their lease to end.", n(key))));
                    }
                    if l.state.is_finished() {
                        return Err(finished(key, l.state));
                    }
                    if l.state == TaskState::Blocked {
                        return Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) });
                    }
                }
                let e = Event::TaskBlocked { at: now, id: show(key), kind: kind.clone(), reason: reason.clone(), by: by.clone() };
                Ok(Plan { events: l.expire.into_iter().chain([e]).collect(), answer: Answer::Task(key, Outcome::Blocked) })
            }
            Command::Unblock { id } => {
                let (key, l) = self.look(id, now)?;
                Self::owner_only(&l, key, by)?;
                if l.state != TaskState::Blocked {
                    return Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) });
                }
                Ok(Plan { events: vec![Event::TaskUnblocked { at: now, id: show(key), by: by.clone() }], answer: Answer::Task(key, Outcome::Unblocked) })
            }
            Command::Reopen { id } => {
                let (key, l) = self.look(id, now)?;
                Self::owner_only(&l, key, by)?;
                match l.state {
                    TaskState::Failed => Ok(Plan { events: vec![Event::TaskReopened { at: now, id: show(key), by: by.clone() }], answer: Answer::Task(key, Outcome::Reopened) }),
                    s if s.is_finished() => Err(finished(key, s)),
                    _ => Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) }),
                }
            }
            Command::Assign { id, to } => {
                let (key, l) = self.look(id, now)?;
                Self::owner_only(&l, key, by)?;
                if l.state.is_finished() {
                    return Err(finished(key, l.state));
                }
                let assigned = to.as_deref().map(assignee).transpose()?;
                let outcome = if assigned.is_some() { Outcome::Assigned } else { Outcome::Unassigned };
                // a person who hands a task an agent made or wrote to a profile other than its maker has acted on it: that lets it through, as `approve` does
                let lets_through = by.kind == ActorKind::Person && !l.t.approved && l.t.by_agent(&self.msgs[&key].by) && assigned.as_ref().is_some_and(|a| a.id != l.t.owner.id);
                let changed = assigned.as_ref().map(|a| &a.id) != l.t.assigned.as_ref().map(|a| &a.id);
                if !changed && !lets_through {
                    return Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) });
                }
                let approved = Event::TaskApproved { at: now, id: show(key), by: by.clone() };
                let mut events: Vec<Event> = l.expire.into_iter().collect();
                if changed {
                    events.push(Event::TaskAssigned { at: now, id: show(key), assigned, by: by.clone() });
                }
                events.extend(lets_through.then_some(approved));
                Ok(Plan { events, answer: Answer::Task(key, outcome) })
            }
            Command::Needs { id, needs } => {
                let (key, l) = self.look(id, now)?;
                Self::owner_only(&l, key, by)?;
                if l.state.is_finished() {
                    return Err(finished(key, l.state));
                }
                if l.state == TaskState::Claimed {
                    return Err(Refusal::new("task_claimed", format!("Task {} is claimed: wait for the claim to end, or cancel the task, then change what it needs.", n(key))));
                }
                let needs = self.check_needs(needs, Some(key))?;
                let same = needs.iter().collect::<BTreeSet<_>>() == l.t.needs.iter().collect::<BTreeSet<_>>();
                if same {
                    return Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) });
                }
                let e = Event::TaskNeedsChanged { at: now, id: show(key), needs: needs.iter().map(|k| show(*k)).collect(), by: by.clone() };
                Ok(Plan { events: l.expire.into_iter().chain([e]).collect(), answer: Answer::Task(key, Outcome::Set) })
            }
            Command::Cancel { id, reason } => {
                note("reason", reason)?;
                let (key, l) = self.look(id, now)?;
                Self::owner_only(&l, key, by)?;
                if matches!(l.state, TaskState::Completed | TaskState::Canceled) {
                    return Err(finished(key, l.state));
                }
                let e = Event::TaskCanceled { at: now, id: show(key), reason: reason.clone(), by: by.clone() };
                Ok(Plan { events: l.expire.into_iter().chain([e]).collect(), answer: Answer::Task(key, Outcome::Canceled) })
            }
            Command::Approve { id } => {
                let (key, l) = self.look(id, now)?;
                if by.kind != ActorKind::Person || !by.acts_as(&l.t.owner) {
                    return Err(Refusal::new(
                        "task_not_owned",
                        format!("Task {} is for {} to let through: only that person, as themselves and not as a profile, runs `rundr board tasks approve {}`.", n(key), l.t.owner.person_id(), key),
                    ));
                }
                if l.state.is_finished() {
                    return Err(finished(key, l.state));
                }
                // a task no agent made or wrote needs no let-through
                if l.t.approved || !l.t.by_agent(&self.msgs[&key].by) {
                    return Ok(Plan { events: vec![], answer: Answer::Task(key, Outcome::Unchanged) });
                }
                let e = Event::TaskApproved { at: now, id: show(key), by: by.clone() };
                Ok(Plan { events: l.expire.into_iter().chain([e]).collect(), answer: Answer::Task(key, Outcome::Approved) })
            }
            Command::Extend { id, epoch, lease_ms } => {
                engine_only(by)?;
                let lease = lease(*lease_ms)?;
                let (key, l) = self.look(id, now)?;
                // The engine watched the holder's terminal work through time it did not watch itself: a lease that lapsed with no `task.expired` written yet is still the epoch's, and is extended.
                match (l.claim, self.tasks.get(&key)) {
                    (None, Some(t)) if t.epoch == *epoch && t.state.lapsed(now) => {}
                    _ => {
                        Self::fenced_epoch(&l, key, *epoch)?;
                    }
                }
                let e = Event::TaskRenewed { at: now, id: show(key), epoch: *epoch, until: now + lease, by: by.clone() };
                Ok(Plan { events: vec![e], answer: Answer::Task(key, Outcome::Extended) })
            }
            Command::End { id, epoch, reason } => {
                engine_only(by)?;
                note("reason", reason)?;
                let (key, l) = self.look(id, now)?;
                Self::fenced_epoch(&l, key, *epoch)?;
                let e = Event::TaskExpired { at: now, id: show(key), epoch: *epoch, reason: Some(reason.clone()) };
                Ok(Plan { events: vec![e], answer: Answer::Task(key, Outcome::Ended) })
            }
        }
    }
}

fn message(at: Ms, channel: &str, thread: Option<Id>, by: &Actor, text: &str, labels: &BTreeMap<String, String>, client: Option<Client>) -> Event {
    Event::Message { at, channel: channel.to_owned(), thread, by: by.clone(), text: text.to_owned(), labels: labels.clone(), client, version: MESSAGE_VERSION }
}
