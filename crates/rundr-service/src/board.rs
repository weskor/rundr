//! The engine's board: the one owner of the log and the snapshot under `<engine dir>/board/` (`docs/board.md`, "The engine keeps the board"). A command of the command line arrives as [`Ask::Board`];
//! for each, `Board::plan`, then the append to the log, then the fold of exactly the events written (no read of the log), then the answer, then the snapshot: the fold is never ahead of the log, and a
//! failed append answers an error and changes nothing.
//!
//! **Leases follow the agent**: while the holder's terminal is `working` the engine extends the claim's lease (no token: it is the engine, [`Command::Extend`]), at most once a minute for a task; when
//! that terminal is gone from the core it ends the claim at once ([`Command::End`]). An agent that is idle, done or blocked extends nothing, and the lease runs out as it does in the reference.
//! A claim that stalls (the lease ran out, or its terminal is gone) is said once, in the task's thread and as one notification.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use rundr_automations::engine::Reply as Done;
use rundr_automations::ipc::{self, Answer};
use rundr_automations::model::Ms;
use rundr_automations::once::{Class, Table, Verdict};
use rundr_board::store::Log;
use rundr_board::{ANSWER_LOST, Actor, ActorKind, Board, Command, Event, Held, Refusal, Reply, snapshot_file};

use crate::notify::Kind;
use crate::reach::Records;
use crate::run::{Host, Msg};

/// While the holder is working, the lease is extended when less than this is left (and at most once a minute for a task).
const EXTEND_WITHIN: Ms = 10 * 60_000;
const EXTEND_EVERY: Ms = 60_000;
/// A holder's claim is extended for its working terminal only while the holder itself writes (a reply, a renew, the claim): after this long without a write of its own the engine stops extending, and the
/// lease runs out as usual. A hung agent that the core still shows as working does not keep a task for ever.
pub(crate) const HOLDER_SILENCE: Ms = 4 * 60 * 60_000;
/// The words of a claim the engine ends at once.
const GONE: &str = "its terminal is gone";
const AGENT_GONE: &str = "its agent is gone";
/// When the board's log is held by another process, how often the engine tries again.
pub(crate) const REOPEN_EVERY: Ms = 5_000;

/// The board's folder under the engine's.
pub(crate) const FOLDER: &str = "board";
/// After a failed write of expiries: the first wait, doubling to the longest.
const BACKOFF_FIRST: Ms = 5_000;
const BACKOFF_LONGEST: Ms = 60_000;
/// How long a request's token is kept for a retry: as long as the command line retries (`board_cli::RETRY_FOR`) and a margin. The oldest go first, and only when they are this old.
const TOKENS_KEPT_FOR: Ms = crate::board_cli::RETRY_FOR.as_millis() as Ms + 60_000;
/// The labels the engine writes about a claim's place and agent: each is set at a claim or removed from it.
const CLAIM_LABELS: [&str; 3] = ["rundr.folder", "rundr.branch", "rundr.agent"];

/// A write that failed, and when the engine tries again.
struct Failing {
    retry_at: Ms,
    step: Ms,
}

/// What the engine keeps of the board.
pub(crate) struct Keeper {
    dir: PathBuf,
    log: Log,
    board: Board,
    /// The token each claim request was answered with and when, for a retry of the same request within this engine's life (a lost answer). Fresh random bits for each claim, never derived from what a caller chose,
    /// never written. A retry in another engine finds the claim by its request id (`Board::plan_for`) and is given a new token.
    tokens: BTreeMap<String, (String, Ms)>,
    /// The requests of `tokens`, oldest first: what is forgotten by age.
    token_ages: VecDeque<(Ms, String)>,
    /// How long a holder's terminal may be working with no write of the holder's own before the engine stops extending its lease ([`HOLDER_SILENCE`] unless a test sets it).
    silence: Ms,
    /// The requests done (`board/requests-done.json`): a post, a reply or a create asked again lands once.
    done: Table,
    /// When the engine last extended a claim, by task and epoch.
    extended: BTreeMap<(String, u64), Ms>,
    /// When the engine looks at the claims again: the earliest lease end or extension.
    wake: Option<Ms>,
    /// The claims or the terminals changed since the engine looked.
    pub(crate) follow: bool,
    /// When the engine last began to watch: its start, a wake from sleep, the link to herdr-core coming back. A lease that ended before this ended in time the engine did not see.
    resumed: Ms,
    /// The terminals of this machine the engine has itself seen live: a claim whose terminal it never saw is left to its lease.
    seen: BTreeSet<String>,
    /// The last write of the holder of each task's claim: its actor id and when.
    holder: BTreeMap<String, (String, Ms)>,
    /// The log position the snapshot file was written at.
    snapped: Option<String>,
    /// A write of expiries or extensions that failed.
    failing: Option<Failing>,
    /// What was said of a problem, by kind: said again only when it changes.
    told: BTreeMap<&'static str, String>,
}

/// A claim that stalled, said before it is folded (the holder is gone after).
struct Stall {
    id: String,
    who: String,
    lease: Ms,
    reason: Option<String>,
    /// The lease ended before the engine began to watch.
    unwatched: bool,
    /// The holder's terminal was working but the holder wrote nothing for this long, so the engine had stopped extending the lease.
    silent: Option<Ms>,
}

/// What the core says is in a terminal now.
enum Here {
    /// An agent: the app word its profile is made of, and every word the record names it by (its program's key and its report's app), which is what a claim keeps of it.
    Agent { app: String, words: Vec<String> },
    /// A program that is not an agent (a person's shell).
    Person,
    /// The core has no record of it.
    Unknown,
}

fn here(records: &Records, terminal: &str) -> Here {
    match records.live.get(terminal) {
        None => Here::Unknown,
        Some(r) if r["program"]["agent"] == true => {
            let word = |v: Option<&str>| v.map(clean).filter(|a| !a.is_empty());
            let (key, app) = (word(r["program"]["key"].as_str()), word(r.pointer("/report/app").and_then(|a| a.as_str())));
            let mut words: Vec<String> = key.iter().chain(app.iter()).cloned().collect();
            words.dedup();
            let app = words.first().cloned().unwrap_or_else(|| "agent".to_owned());
            Here::Agent { app, words }
        }
        Some(_) => Here::Person,
    }
}

/// What the engine does for a claim at a look.
enum Look {
    /// Leave it to its lease.
    Leave,
    End(&'static str),
    /// The holder's terminal is working and its agent is the claim's.
    Working,
    /// The claim has no reading of its agent: the first one is kept on it (`rundr.agent`).
    Adopt(String),
}

/// What the agent in the terminal now is to the claim.
#[derive(Debug, PartialEq, Eq)]
enum Agent {
    Same,
    Gone,
    Adopt(String),
}

/// Whether the agent in the terminal now is the one the claim was made by: like with like. `kept` is what the engine read of the terminal at the claim (`rundr.agent`: the words the record named the agent by),
/// compared with the words of the same reading now, and the same agent is one that shares a word with it (a record that gains `program.key` after the claim keeps its `report.app`). A claim with no reading is never
/// ended for a different agent, whether a caller named itself (`--as`) or the terminal was unknown at the claim; the first reading of an agent is adopted by the one the engine named `agent-<terminal>` for want of
/// a record. A shell in the terminal ends a claim an agent made (the agent left), and not one a caller named itself: that one may have been made from the shell, and only its terminal going ends it.
fn agent_check(kept: Option<&str>, profile: Option<&str>, terminal: &str, now: &Here) -> Agent {
    let engine_named = profile == Some(format!("agent-{terminal}").as_str());
    match (now, kept) {
        (Here::Unknown, _) => Agent::Same,
        (Here::Person, None) if !engine_named => Agent::Same,
        (Here::Person, _) => Agent::Gone,
        (Here::Agent { words, .. }, Some(kept)) => if kept.split(' ').any(|w| words.iter().any(|x| x == w)) { Agent::Same } else { Agent::Gone },
        (Here::Agent { words, .. }, None) if engine_named => Agent::Adopt(words.join(" ")),
        (Here::Agent { .. }, None) => Agent::Same,
    }
}

fn look(k: &Keeper, records: &Records, h: &Held, now: Ms) -> Look {
    let Some(terminal) = h.by.terminal.as_deref() else { return Look::Leave };
    if !k.seen.contains(terminal) {
        return Look::Leave;
    }
    let Some(record) = records.live.get(terminal).filter(|r| r["state"].as_str().is_none_or(|s| s == "live")) else { return Look::End(GONE) };
    match agent_check(k.board.label(&h.id, "rundr.agent"), h.by.profile(), terminal, &here(records, terminal)) {
        Agent::Gone => return Look::End(AGENT_GONE),
        Agent::Adopt(words) => return Look::Adopt(words),
        Agent::Same => {}
    }
    let silent = k.holder.get(&h.id).filter(|(who, _)| *who == h.by.id).map_or(h.since, |(_, at)| *at);
    if record["status"] == "working" && now - silent < k.silence { Look::Working } else { Look::Leave }
}

impl Keeper {
    pub(crate) fn open(engine_dir: &std::path::Path, now: Ms, silence: Ms) -> Result<Keeper, String> {
        let dir = engine_dir.join(FOLDER);
        let log = Log::open(&dir).map_err(|e| e.to_string())?;
        let events = log.read().map_err(|e| e.to_string())?;
        let mut k = Keeper {
            done: Table::read(&dir),
            dir,
            log,
            board: Board::new(),
            tokens: BTreeMap::new(),
            token_ages: VecDeque::new(),
            silence,
            extended: BTreeMap::new(),
            wake: None,
            follow: true,
            resumed: now,
            seen: BTreeSet::new(),
            holder: BTreeMap::new(),
            snapped: None,
            failing: None,
            told: BTreeMap::new(),
        };
        k.note_writes(&events);
        k.board = Board::replay(events);
        Ok(k)
    }

    pub(crate) fn notes(&self) -> &[String] {
        self.log.notes()
    }

    /// The token of a claim made for `request`: the one the request was answered with before, else fresh bits from the system.
    fn token(&mut self, request: Option<&str>, now: Ms) -> Result<String, String> {
        // Forgotten by age, oldest first: never a claim's token that a retry may still come for.
        while let Some((at, r)) = self.token_ages.front().filter(|(at, _)| now - at > TOKENS_KEPT_FOR).cloned() {
            self.token_ages.pop_front();
            if self.tokens.get(&r).is_some_and(|(_, made)| *made == at) {
                self.tokens.remove(&r);
            }
        }
        if let Some((t, _)) = request.and_then(|r| self.tokens.get(r)) {
            return Ok(t.clone());
        }
        let mut token = ipc::new_token().map_err(|e| format!("no random bits from the system: {e}"))?;
        token.truncate(32);
        if let Some(r) = request {
            self.tokens.insert(r.to_owned(), (token.clone(), now));
            self.token_ages.push_back((now, r.to_owned()));
        }
        Ok(token)
    }

    fn stalls(&self, events: &[Event], records: &Records, now: Ms) -> Vec<Stall> {
        let held = self.board.held();
        events
            .iter()
            .filter_map(|e| {
                let Event::TaskExpired { id, epoch, reason, .. } = e else { return None };
                // A claim ended because its answer was lost is replaced by the claim the caller gets: nothing stalled.
                if reason.as_deref() == Some(ANSWER_LOST) {
                    return None;
                }
                let h = held.iter().find(|h| &h.id == id && h.epoch == *epoch)?;
                let wrote = self.holder.get(&h.id).filter(|(who, _)| *who == h.by.id).map_or(h.since, |(_, at)| *at);
                let working = h.by.terminal.as_deref().and_then(|t| records.live.get(t)).is_some_and(|r| r["status"] == "working");
                let silent = (reason.is_none() && working && now - wrote >= self.silence).then_some(self.silence);
                Some(Stall { id: id.clone(), who: h.by.profile().map_or_else(|| h.by.name.clone(), str::to_owned), lease: (h.until - h.since).max(0), reason: reason.clone(), unwatched: h.until <= self.resumed, silent })
            })
            .collect()
    }

    /// What the holders wrote, for the engine's cap on extending ([`HOLDER_SILENCE`]).
    fn note_writes(&mut self, events: &[Event]) {
        for e in events {
            match e {
                Event::TaskClaimed { at, id, by, .. } => {
                    self.holder.insert(id.clone(), (by.id.clone(), *at));
                }
                Event::TaskRenewed { at, id, by, .. } if by.kind != ActorKind::Engine => {
                    self.holder.insert(id.clone(), (by.id.clone(), *at));
                }
                Event::Message { at, thread: Some(t), by, .. } if by.kind != ActorKind::Engine => {
                    if let Some(w) = self.holder.get_mut(t).filter(|w| w.0 == by.id) {
                        w.1 = *at;
                    }
                }
                _ => {}
            }
        }
    }

    /// Appends, then folds exactly the events written: this process is the log's one writer, so there is nothing else on disk, and no read of the file is needed (or can fail) after the events are in it.
    fn write(&mut self, events: &[Event]) -> Result<(), String> {
        self.log.append(events).map_err(|e| format!("the board's log could not be written, so nothing was done: {e}"))?;
        self.board.fold(events);
        self.note_writes(events);
        self.follow = true;
        Ok(())
    }

    /// Whether `text` is news for a kind of problem: said once until it changes, and again after the problem has been gone.
    fn news(&mut self, kind: &'static str, text: &str) -> bool {
        if self.told.get(kind).is_some_and(|t| t == text) {
            return false;
        }
        self.told.insert(kind, text.to_owned());
        true
    }
}

/// An age in the engine's words ("15 minutes", "4 hours"); one of the four ways the app says an age, each for its own surface (`rundr_board::cli::span`).
fn span(ms: Ms) -> String {
    let minutes = (ms + 30_000) / 60_000;
    match minutes {
        0 => format!("{} seconds", ms / 1000),
        1 => "1 minute".to_owned(),
        n if n >= 120 && n % 60 == 0 => format!("{} hours", n / 60),
        n => format!("{n} minutes"),
    }
}

/// Characters a profile may have: it is part of an actor id and of a file name.
pub(crate) fn clean(word: &str) -> String {
    word.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect::<String>().to_lowercase()
}

fn class(command: &Command) -> Class {
    match command {
        Command::Post { .. } | Command::Reply { .. } | Command::TaskCreate { .. } | Command::TaskOf { .. } => Class::Makes,
        _ => Class::Repeat,
    }
}

impl Host {
    /// Says what the log's open dropped, or why there is no board.
    pub(crate) fn board_started(&self) {
        match &self.board {
            Ok(k) => {
                for note in k.notes() {
                    self.said("board", note);
                }
                self.said("board", &format!("{} events in {}", k.board.cursor(), k.dir.display()));
            }
            Err(why) => self.said("error", &format!("the board is not kept: {why}; the engine tries again every {} seconds", REOPEN_EVERY / 1000)),
        }
    }

    /// The claims or the terminals changed: the next turn looks at them. Which terminals of this machine have been live is learned here, at every change.
    pub(crate) fn board_changed(&mut self) {
        if let Ok(k) = &mut self.board {
            k.follow = true;
            for (address, record) in &self.records.live {
                if !address.contains('/') && record["state"].as_str().is_none_or(|s| s == "live") && !k.seen.contains(address) {
                    k.seen.insert(address.clone());
                }
            }
        }
    }

    /// The engine began to watch again (the machine woke, the link to herdr-core came back): a lease that ended before now ended in time it did not see, and is looked at only after the working holders' claims are extended.
    pub(crate) fn board_resumed(&mut self, now: Ms) {
        if let Ok(k) = &mut self.board {
            k.resumed = now;
            k.follow = true;
        }
    }

    /// When the board wants the engine awake: a lease's end, the next time a working holder's claim is extended, a failed write's retry, or the board's log being tried again.
    pub(crate) fn board_wake(&self) -> Option<Ms> {
        match &self.board {
            Ok(k) => k.wake,
            Err(_) => Some(self.board_retry),
        }
    }

    /// The actor a caller is, from its word and the core's record of its terminal: with `--as me` the person, anywhere; with another profile that profile of the person; else in a herdr terminal the agent
    /// there (`<app>-<terminal>`), or the person when the program there is not an agent (their own shell).
    fn board_actor(&self, login: &str, profile: Option<&str>, terminal: Option<&str>) -> Result<Actor, Refusal> {
        self.board_actor_why(login, profile, terminal).map(|(actor, _)| actor)
    }

    /// [`Host::board_actor`] and why: `profile` (the caller said), `agent` (the core's record of the terminal holds an agent), `unknown_terminal` (it has no record), `shell` (the program there is not an agent) or `no_terminal`.
    fn board_actor_why(&self, login: &str, profile: Option<&str>, terminal: Option<&str>) -> Result<(Actor, &'static str), Refusal> {
        let login = clean(login);
        if login.is_empty() {
            return Err(Refusal::new("invalid_request", "The engine was not told who is calling: no login."));
        }
        let terminal = terminal.map(clean).filter(|t| !t.is_empty());
        if let Some(p) = profile {
            let p = clean(p);
            return match p.as_str() {
                "" => Err(Refusal::new("invalid_request", "A profile is letters, digits, - _ and . only.")),
                "me" => Ok((Actor::person(&login), "profile")),
                _ => Ok((Actor::agent(&login, &p, terminal), "profile")),
            };
        }
        let Some(t) = terminal else { return Ok((Actor::person(&login), "no_terminal")) };
        Ok(match here(&self.records, &t) {
            Here::Person => (Actor::person(&login), "shell"),
            Here::Agent { app, .. } => (Actor::agent(&login, &format!("{app}-{t}"), Some(t)), "agent"),
            Here::Unknown => (Actor::agent(&login, &format!("agent-{t}"), Some(t)), "unknown_terminal"),
        })
    }

    /// `rundr board whoami`: who the engine takes the caller to be, and why.
    pub(crate) fn board_who(&self, login: &str, profile: Option<&str>, terminal: Option<&str>) -> Answer {
        match self.board_actor_why(login, profile, terminal) {
            Ok((actor, why)) => {
                let mut a = Answer::done(0);
                a.actor = Some(actor.id.clone());
                a.whoami = Some(ipc::Whoami { actor: actor.id, name: actor.name, terminal: actor.terminal, why: why.to_owned() });
                a
            }
            Err(r) => board_answer(Err(r), None),
        }
    }

    /// One board command from the socket.
    pub(crate) fn board_ask(&mut self, command: Command, login: &str, profile: Option<&str>, terminal: Option<&str>, request: Option<&str>, now: Ms) -> Answer {
        // The engine looks at the claims before it plans anything: a lapsed lease of a working holder is extended before a caller's claim can take it.
        if self.core.is_some() && self.board_due(now) {
            self.board_follow(now);
        }
        let by = match self.board_actor(login, profile, terminal) {
            Ok(by) => by,
            Err(r) => return board_answer(Err(r), None),
        };
        let Ok(k) = &mut self.board else { return Answer::failed(0, format!("the board is not available: {}", self.board.as_ref().err().map_or("", String::as_str))) };
        let request = request.filter(|r| !r.is_empty());
        let class = class(&command);
        if let Some(id) = request {
            k.done.prune(now);
            match k.done.check(id, class) {
                Verdict::Replay(Done::Board { answer }) => return board_answer(Ok(*answer), Some(&by)),
                Verdict::Replay(_) => {}
                Verdict::Refuse(why) => return Answer::failed(0, why),
                Verdict::Run => {}
            }
            if class == Class::Makes {
                k.done.begin(id, now);
                if let Err(e) = k.done.write(&k.dir) {
                    return Answer::failed(0, format!("the request could not be written down, so nothing was done: {e}"));
                }
            }
        }
        let command = match self.fill(command, request, now) {
            Ok(c) => c,
            Err(why) => return Answer::failed(0, why),
        };
        let renewing = matches!(command, Command::Renew { .. });
        let result = self.board_commit(&command, &by, request, now, true);
        let answer = match result {
            Ok((reply, events)) => {
                // A new claim (not a renew, not a retry that answers the claim it made) says what the engine knows of where and with what it works: one write, none when nothing would change.
                if let Reply::Claim { task, .. } = &reply
                    && !renewing
                    && events.iter().any(|e| matches!(e, Event::TaskClaimed { .. }))
                {
                    self.board_labels(&task.id, &by, profile.is_none(), now);
                }
                if let (Some(id), Ok(k)) = (request, &mut self.board) {
                    // A claim's answer holds its token: the done list never keeps one (a retry of a claim is answered by the board, with the token the request was answered with).
                    if matches!(reply, Reply::Claim { .. }) {
                        k.done.forget(id);
                    } else {
                        k.done.finish(id, &Done::Board { answer: Box::new(reply.clone()) }, now);
                    }
                    let _ = k.done.write(&k.dir);
                }
                Ok(reply)
            }
            Err(Failed::Refused(r)) => {
                self.board_forget(request);
                Err(r)
            }
            Err(Failed::Io(why)) => {
                self.board_forget(request);
                return Answer::failed(0, why);
            }
        };
        board_answer(answer, Some(&by))
    }

    /// A request that did nothing is not remembered, and nor is the token it would have had.
    fn board_forget(&mut self, request: Option<&str>) {
        if let (Some(id), Ok(k)) = (request, &mut self.board) {
            k.done.forget(id);
            k.tokens.remove(id);
            let _ = k.done.write(&k.dir);
        }
    }

    /// A claim's token is the engine's to make, whatever the caller sent.
    fn fill(&mut self, mut command: Command, request: Option<&str>, now: Ms) -> Result<Command, String> {
        let Ok(k) = &mut self.board else { return Ok(command) };
        if let Command::Claim { token, .. } | Command::ClaimReady { token, .. } = &mut command {
            *token = k.token(request, now)?;
        }
        Ok(command)
    }

    /// `plan`, `append`, `fold`, the stall said, the snapshot.
    fn board_commit(&mut self, command: &Command, by: &Actor, request: Option<&str>, now: Ms, announce: bool) -> Result<(Reply, Vec<Event>), Failed> {
        let Ok(k) = &mut self.board else { return Err(Failed::Io("the board is not available".to_owned())) };
        let (reply, events) = k.board.plan_for(command.clone(), by, request, now).map_err(Failed::Refused)?;
        self.board_write(events.clone(), now, announce).map_err(Failed::Io)?;
        Ok((reply, events))
    }

    fn board_write(&mut self, events: Vec<Event>, now: Ms, announce: bool) -> Result<(), String> {
        let Ok(k) = &mut self.board else { return Err("the board is not available".to_owned()) };
        let stalls = k.stalls(&events, &self.records, now);
        k.write(&events)?;
        self.board_snapshot(now);
        if announce {
            for stall in stalls {
                self.stalled(stall, now);
            }
        }
        Ok(())
    }

    /// The snapshot file, written when the board moved since the last one (and stamped then).
    fn board_snapshot(&mut self, now: Ms) {
        let Ok(k) = &mut self.board else { return };
        let cursor = k.board.cursor();
        if k.snapped.as_deref() == Some(cursor.as_str()) {
            return;
        }
        match snapshot_file::write(&k.dir, &k.board.snapshot(now)) {
            Ok(()) => {
                k.snapped = Some(cursor);
                k.told.remove("snapshot");
                self.places_stale = true;
            }
            Err(e) => {
                let text = format!("cannot write the board's snapshot: {e}");
                if k.news("snapshot", &text) {
                    self.said("error", &text);
                }
            }
        }
    }

    /// A claim stalled: one reply in the task's thread as the engine, and one notification.
    fn stalled(&mut self, stall: Stall, now: Ms) {
        let text = match &stall.reason {
            None if stall.silent.is_some() => format!("{} was working but wrote nothing for {}: rundr stopped extending its lease", stall.who, span(stall.silent.unwrap_or_default())),
            None if stall.unwatched => format!("{}'s lease ended while rundr was not watching (the machine was asleep, rundr was stopped or herdr-core was out of reach), and its agent was not working when rundr looked", stall.who),
            None => format!("{}'s lease ran out after {} without activity", stall.who, span(stall.lease)),
            Some(why) => format!("{}'s {}", stall.who, why.strip_prefix("its ").unwrap_or(why)),
        };
        let reply = Command::Reply { id: stall.id.clone(), text: text.clone(), client_id: None };
        match self.board_commit(&reply, &Actor::engine(), None, now, false) {
            Ok(_) => {}
            Err(Failed::Refused(r)) => self.said("error", &format!("the board's task {} stalled but the engine could not say so in its thread: {}", stall.id, r.words)),
            Err(Failed::Io(why)) => self.said("error", &why),
        }
        self.said("board", &format!("task {}: {text}", stall.id));
        self.notify(Kind::Notice, &format!("board-{}", stall.id), "A task on the board stalled", &format!("Task #{}: {text}", stall.id));
    }

    /// What the engine knows of where and with what a claim works, on the task, under the labels only the engine writes: the folder and branch of the holder's terminal (for a terminal of this machine only: the
    /// layout the engine reads is this machine's) and `rundr.agent`, what the record of that terminal named its agent by at the claim (only for a holder the engine itself named from the terminal, `derived`).
    /// It sets what it knows and removes what it does not, so an earlier claim's place is never this claim's; no write when nothing changes.
    fn board_labels(&mut self, task: &str, by: &Actor, derived: bool, now: Ms) {
        let mut set = BTreeMap::new();
        if let Some(terminal) = by.terminal.as_deref().filter(|t| !t.contains('/') && self.records.live.contains_key(*t)) {
            match self.found.iter().find(|f| f.space.terminals.iter().any(|t| t == terminal)) {
                Some(f) => {
                    set.insert("rundr.folder".to_owned(), f.ws.directory.clone());
                    if !f.ws.branch.is_empty() {
                        set.insert("rundr.branch".to_owned(), f.ws.branch.clone());
                    }
                }
                None => {
                    if let Some(cwd) = self.records.live.get(terminal).and_then(|r| r.pointer("/foreground/cwd").or_else(|| r.get("cwd"))).and_then(|c| c.as_str()).filter(|c| !c.is_empty()) {
                        set.insert("rundr.folder".to_owned(), cwd.to_owned());
                    }
                }
            }
            if let (true, Here::Agent { words, .. }) = (derived, here(&self.records, terminal)) {
                set.insert("rundr.agent".to_owned(), words.join(" "));
            }
        }
        let Ok(k) = &self.board else { return };
        let remove: Vec<String> = CLAIM_LABELS.iter().filter(|key| !set.contains_key(**key) && k.board.label(task, key).is_some()).map(|key| (*key).to_owned()).collect();
        set.retain(|key, value| k.board.label(task, key) != Some(value.as_str()));
        if set.is_empty() && remove.is_empty() {
            return;
        }
        self.board_label(task, set, remove, now);
    }

    fn board_label(&mut self, task: &str, set: BTreeMap<String, String>, remove: Vec<String>, now: Ms) {
        let label = Command::Label { id: task.to_owned(), set, remove, expect: BTreeMap::new() };
        match self.board_commit(&label, &Actor::engine(), None, now, false) {
            Ok(_) => {}
            Err(Failed::Refused(r)) => self.said("error", &format!("the board's task {task}: the folder could not be written: {}", r.words)),
            Err(Failed::Io(why)) => self.said("error", &why),
        }
    }

    /// A thread, for `rundr board read <id>`.
    pub(crate) fn board_read(&self, id: &str) -> Answer {
        let Ok(k) = &self.board else { return Answer::failed(0, "the board is not available") };
        match k.board.thread(id) {
            Some(t) => {
                let mut a = Answer::done(0);
                a.thread = Some(t);
                a
            }
            None => board_answer(Err(Refusal::new("message_not_found", format!("There is no message {id:?} on this board: read the channel to find its id."))), None),
        }
    }

    /// The board's log was held by another process (a handover not finished, an engine that lost its lease): tries again.
    fn board_reopen(&mut self, now: Ms) {
        self.board_retry = now + REOPEN_EVERY;
        match Keeper::open(&self.dir, now, self.cfg.timing.board_silence) {
            Ok(k) => {
                self.board = Ok(k);
                self.board_changed();
                self.said("board", "the board is kept again");
                self.board_started();
            }
            Err(why) => {
                // Said once, until it is another reason.
                if self.board.as_ref().err() != Some(&why) {
                    self.said("error", &format!("the board is not kept: {why}; the engine tries again every {} seconds", REOPEN_EVERY / 1000));
                }
                self.board = Err(why);
            }
        }
    }

    /// A write of the engine's own failed: the next try is later (5 s, doubling to a minute), and the error is said once until it changes.
    fn board_failed(&mut self, now: Ms, why: &str) {
        let Ok(k) = &mut self.board else { return };
        let step = k.failing.as_ref().map_or(BACKOFF_FIRST, |f| (f.step * 2).min(BACKOFF_LONGEST));
        k.failing = Some(Failing { retry_at: now + step, step });
        if k.news("write", why) {
            self.said("error", why);
        }
    }

    /// What is due. First the claims of working holders are extended (the lapsed ones too: time the engine did not watch ends no lease) and the claims of gone terminals and agents ended, and only then the leases
    /// that ran out are expired. With no view of herdr-core it ends and expires nothing.
    pub(crate) fn board_follow(&mut self, now: Ms) {
        if self.board.is_err() {
            self.board_reopen(now);
            return;
        }
        let connected = self.core.is_some();
        let Ok(k) = &mut self.board else { return };
        k.follow = false;
        if !connected {
            k.wake = None;
            return;
        }
        if let Some(f) = &k.failing
            && now < f.retry_at
        {
            k.wake = Some(f.retry_at);
            return;
        }
        let mut writes: Vec<Command> = Vec::new();
        for h in k.board.held() {
            match look(k, &self.records, &h, now) {
                Look::End(reason) => writes.push(Command::End { id: h.id, epoch: h.epoch, reason: reason.to_owned() }),
                Look::Adopt(words) => writes.push(Command::Label { id: h.id, set: BTreeMap::from([("rundr.agent".to_owned(), words)]), remove: vec![], expect: BTreeMap::new() }),
                Look::Working if extend_at(k, &h) <= now => {
                    k.extended.insert((h.id.clone(), h.epoch), now);
                    writes.push(Command::Extend { id: h.id, epoch: h.epoch, lease_ms: None });
                }
                Look::Working | Look::Leave => {}
            }
        }
        let mut failed = None;
        for command in writes {
            match self.board_commit(&command, &Actor::engine(), None, now, true) {
                Ok(_) | Err(Failed::Refused(_)) => {}
                Err(Failed::Io(why)) => {
                    failed = Some(why);
                    break;
                }
            }
        }
        if failed.is_none() {
            let Ok(k) = &mut self.board else { return };
            let lapsed = k.board.due(now);
            if !lapsed.is_empty()
                && let Err(why) = self.board_write(lapsed, now, true)
            {
                failed = Some(why);
            }
        }
        if let Some(why) = failed {
            self.board_failed(now, &why);
        } else if let Ok(k) = &mut self.board {
            k.failing = None;
            k.told.remove("write");
        }
        let Ok(k) = &mut self.board else { return };
        k.wake = match &k.failing {
            Some(f) => Some(f.retry_at),
            None => {
                let mut wake = k.board.next_due();
                for h in k.board.held() {
                    if matches!(look(k, &self.records, &h, now), Look::Working) {
                        let at = extend_at(k, &h);
                        wake = Some(wake.map_or(at, |w| w.min(at)));
                    }
                }
                wake
            }
        };
        let held = k.board.held();
        k.extended.retain(|(id, epoch), _| held.iter().any(|h| &h.id == id && h.epoch == *epoch));
        self.board_snapshot(now);
    }

    /// The places are looked at when the board's snapshot moved or when their own time came; the read itself runs on a worker and comes back as [`Msg::Places`]. Only a task with `rundr.folder`
    /// has a place, and that label is written for a terminal of this machine alone: no folder of another machine is read as a local path.
    pub(crate) fn places_turn(&mut self, now: Ms) {
        let Ok(k) = &self.board else { return };
        if !(self.places_stale || self.places.wake().is_some_and(|w| w <= now)) {
            return;
        }
        self.places_stale = false;
        let tasks = k.board.snapshot(now).tasks;
        let tx = self.tx.clone();
        self.places.look(now, &tasks, &*self.cfg.log, move |landed| {
            let _ = tx.send(Msg::Places(landed));
        });
    }

    /// When the places want the engine awake: never while there is no board to read the tasks from.
    pub(crate) fn places_wake(&self) -> Option<Ms> {
        self.board.as_ref().ok().and_then(|_| self.places.wake())
    }

    /// Whether the board has something to look at.
    pub(crate) fn board_due(&self, now: Ms) -> bool {
        match &self.board {
            Ok(k) => k.follow || k.wake.is_some_and(|w| w <= now),
            Err(_) => self.board_retry <= now,
        }
    }
}

/// When a working holder's claim is extended next: once less than [`EXTEND_WITHIN`] is left (a lapsed lease is that too), and a minute after the last time.
fn extend_at(k: &Keeper, h: &Held) -> Ms {
    let soon = h.until - EXTEND_WITHIN;
    k.extended.get(&(h.id.clone(), h.epoch)).map_or(soon, |last| (last + EXTEND_EVERY).max(soon))
}

enum Failed {
    Refused(Refusal),
    Io(String),
}

/// The answer to a board command: the reply or the refusal, and the actor the engine took the caller to be (the command line keeps a claim under it).
fn board_answer(result: Result<Reply, Refusal>, by: Option<&Actor>) -> Answer {
    let mut a = Answer::done(0);
    a.board = Some(result);
    a.actor = by.map(|b| b.id.clone());
    a
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
