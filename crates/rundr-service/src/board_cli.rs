//! `rundr board …`: the command line of the board (`rundr_board::cli` is its grammar and its lines). It reads the snapshot the engine writes (`tasks`, `read <channel>`: no engine needed) and asks the running
//! engine for everything else ([`rundr_automations::ipc::Ask::Board`]); with none running a write fails as the other `rundr automation` commands do. The engine decides who is calling from the caller's
//! word (`--as`, `RUNDR_BOARD_PROFILE`, the terminal `HC_TERMINAL_ID` names); this side keeps the claims.
//!
//! **Claims on disk:** the engine makes a claim's token and answers it once, with the actor it took the caller to be. It is kept in `<rundr home>/board/claims/<task>.<actor>.json` as `{ epoch, token, actor,
//! terminal }`, one file for each task and actor (a claim belongs to an actor, not to a terminal), mode 0600 in a folder of 0700 that is not a link; it is sent with `renew`, `release`, `complete`, `fail`
//! and `block`, and printed nowhere. When it cannot be kept the claim is released at once with the token still in hand.
//!
//! **A claim is asked for once:** a claim attempt has one request id, and an answer that is lost (a timeout, a broken socket) is asked again with the same id on a new connection, for [`Timing::retry_for`]
//! in all; the engine answers the same claim for the same id. When this gives up it says what may have happened.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rundr_automations::cli::Io;
use rundr_automations::ipc::{self, Answer, Ask};
use rundr_automations::lease;
use rundr_automations::store::Store;
use rundr_board::cli::{self, Invocation, StateFilter, Verb};
use rundr_board::{Actor, Command, Refusal, Reply};
use serde::{Deserialize, Serialize};

use crate::board::clean;

const NOT_RUNNING: &str = "the automation engine is not running: start rundr (or `rundr automation serve --ensure`) first";
const OTHER_BUILD: &str = "the running engine is another build of rundr: `rundr automation engine restart`";

/// How long in all a request whose answer is lost is asked again: the engine keeps a claim request's token that long, and a margin.
pub(crate) const RETRY_FOR: Duration = Duration::from_secs(90);

/// How long this command waits for the engine, and how hard it tries.
#[derive(Clone, Copy)]
pub struct Timing {
    /// How long one answer is waited for.
    pub read: Duration,
    /// How long in all a request whose answer is lost is asked again, on new connections, with the same request id.
    pub retry_for: Duration,
    /// Between asks of `claim --ready --wait`, and between tries after a lost answer.
    pub every: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing { read: Duration::from_secs(10), retry_for: RETRY_FOR, every: Duration::from_secs(1) }
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    epoch: u64,
    token: String,
    /// The actor id the engine answered the claim to.
    #[serde(default)]
    actor: String,
    /// The terminal the claim was made from.
    #[serde(default)]
    terminal: Option<String>,
}

/// Who the caller says it is: the profile it is acting as, the terminal it runs in, and the person.
struct Who {
    login: String,
    profile: Option<String>,
    terminal: Option<String>,
}

impl Who {
    fn of(inv: &Invocation, io: &Io) -> Who {
        let env = |k: &str| io.env.get(k).filter(|v| !v.is_empty()).cloned();
        Who { login: env("USER").or_else(|| env("LOGNAME")).unwrap_or_else(|| "user".to_owned()), profile: inv.profile.clone().or_else(|| env("RUNDR_BOARD_PROFILE")), terminal: env("HC_TERMINAL_ID") }
    }

    fn person_id(&self) -> String {
        Actor::person(&clean(&self.login)).id
    }

    /// Whether a claim file may be this caller's: the engine decides who the caller is (from the core's record of its terminal), so this keeps only the files it could be.
    fn may_own(&self, kept: &Kept) -> bool {
        let person = self.person_id();
        match (&self.profile, &self.terminal) {
            (Some(p), _) => match clean(p).as_str() {
                "me" => kept.actor == person,
                p => kept.actor == format!("{person}+{p}"),
            },
            (None, Some(t)) => kept.actor == person || (kept.actor.starts_with(&format!("{person}+")) && kept.terminal.as_deref() == Some(clean(t).as_str())),
            (None, None) => kept.actor == person,
        }
    }

    fn words(&self) -> String {
        self.profile.clone().unwrap_or_else(|| self.terminal.as_ref().map_or_else(|| "yourself".to_owned(), |t| format!("the agent of {t}")))
    }
}

fn claims_dir(home: &Path) -> PathBuf {
    home.join("board").join("claims")
}

fn file_word(word: &str) -> String {
    word.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect()
}

fn keep(home: &Path, task: &str, kept: &Kept) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let dir = claims_dir(home);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    // A folder that was there already is used only if it is a folder of this user's own, not a link into another place.
    if !std::fs::symlink_metadata(&dir)?.file_type().is_dir() {
        return Err(std::io::Error::other(format!("{} is a link, not a folder: claims are not kept through it", dir.display())));
    }
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let path = dir.join(format!("{task}.{}.json", file_word(&kept.actor)));
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    file.write_all(&serde_json::to_vec(kept).map_err(std::io::Error::other)?)?;
    file.sync_all()?;
    std::fs::rename(tmp, path)
}

/// The claim this caller holds on `task`, as its file says: of the files that could be its own, the newest epoch.
fn kept(home: &Path, task: &str, who: &Who) -> Option<(PathBuf, Kept)> {
    let prefix = format!("{task}.");
    std::fs::read_dir(claims_dir(home))
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".json")))
        .filter_map(|e| Some((e.path(), serde_json::from_slice::<Kept>(&std::fs::read(e.path()).ok()?).ok()?)))
        .filter(|(_, k)| who.may_own(k))
        .max_by_key(|(_, k)| k.epoch)
}

fn request_id() -> String {
    format!("board-{}", ipc::new_token().map(|t| t[..24].to_owned()).unwrap_or_default())
}

/// The workspace of the folder the command runs in: its key and its name.
fn workspace_of(store: &Store, cwd: &Path) -> Option<(String, String)> {
    let cwd = cwd.to_string_lossy().into_owned();
    store.known_workspaces().into_iter().filter(|(key, _)| key.split_once(':').is_some_and(|(_, d)| cwd == d || cwd.starts_with(&format!("{}/", d.trim_end_matches('/'))))).max_by_key(|(k, _)| k.len())
}

/// A workspace's name as a channel a person can type: the name the Automations page shows, its spaces and slashes made `-`.
fn channel_of(name: &str) -> Option<String> {
    let word: String = name.split(|c: char| c.is_whitespace() || c == '/').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    (!word.is_empty()).then_some(word)
}

fn say(io: &mut Io, text: &str) {
    if !text.is_empty() {
        let _ = writeln!(io.stdout, "{text}");
    }
}

/// An error, as one line of plain characters: it may quote what another actor wrote.
fn error(io: &mut Io, text: &str) -> i32 {
    let _ = writeln!(io.stderr, "{}", rundr_board::plain::plain(text));
    1
}

/// `rundr board <args>`: its output on `io`, its exit code.
pub fn run(args: &[String], io: &mut Io) -> i32 {
    run_with(args, io, Timing::default(), crate::build_of(env!("CARGO_PKG_VERSION")).built)
}

/// Whether the engine that runs is a build other than this program's (`built`, when its executable was written: what tells two builds of one version apart). The engine decides who is offered
/// what, so a write sent to another build is decided by rules this command line does not know: it is not sent.
fn other_build(store: &Store, now: i64, built: i64) -> bool {
    matches!(lease::look(&lease::dir_of(store.root()), now, &lease::pid_alive), lease::Seen::Running(r) if r.version.built != built)
}

/// [`run`] with the waits of the caller's choosing, and the build this program is (`built`).
pub fn run_with(args: &[String], io: &mut Io, timing: Timing, built: i64) -> i32 {
    let mut inv = match cli::parse(args) {
        Ok(i) => i,
        Err(u) => {
            let _ = writeln!(io.stderr, "{}", u.words);
            return 2;
        }
    };
    let store = Store::at_home(&io.home);
    let dir = lease::dir_of(store.root()).join("board");
    let who = Who::of(&inv, io);
    // A channel left out is the workspace of the folder this runs in, by the name the Automations page shows; the one chosen is said.
    let default = || workspace_of(&store, &io.cwd).and_then(|(_, name)| channel_of(&name));
    match &mut inv.verb {
        Verb::ClaimReady { channel, .. } if channel.is_empty() => match default() {
            Some(c) => {
                let _ = writeln!(io.stderr, "channel: {c}");
                *channel = c;
            }
            None => return error(io, "no workspace here: run this in a workspace's folder, or name a channel"),
        },
        Verb::Tasks { channel: channel @ None, .. } => {
            if let Some(c) = default() {
                let _ = writeln!(io.stderr, "channel: {c} (and below)");
                *channel = Some(format!("{c}/"));
            }
        }
        _ => {}
    }
    // Reads still work against an engine of another build, and say so; a write is refused before it is sent.
    if !matches!(inv.verb, Verb::Help) && other_build(&store, io.now, built) {
        if !matches!(inv.verb, Verb::Whoami | Verb::Tasks { .. } | Verb::Read { .. }) {
            return error(io, OTHER_BUILD);
        }
        let _ = writeln!(io.stderr, "{OTHER_BUILD}");
    }
    match inv.verb.clone() {
        Verb::Help => {
            say(io, cli::HELP.trim_end());
            0
        }
        Verb::Whoami => whoami(io, &store, &inv, &who, &timing),
        Verb::Tasks { channel, state, labels } => read_tasks(io, &store, &dir, channel.as_deref(), &state, &labels, inv.json),
        Verb::Read { target } if !target.bytes().all(|b| b.is_ascii_digit()) => read_tasks(io, &store, &dir, Some(&target), &StateFilter::All, &Default::default(), inv.json),
        Verb::Read { target } => read_thread(io, &store, &inv, &target, &timing),
        verb => write(io, &store, &inv, &who, verb, &timing),
    }
}

fn read_tasks(io: &mut Io, store: &Store, dir: &Path, channel: Option<&str>, state: &StateFilter, labels: &std::collections::BTreeMap<String, String>, json: bool) -> i32 {
    let loaded = match rundr_board::snapshot_file::read(dir) {
        Ok(s) => s,
        Err(e) => return error(io, &format!("the board's snapshot cannot be read: {e}")),
    };
    if let Some(l) = loaded.as_ref().filter(|l| l.trouble.unread > 0) {
        let _ = writeln!(io.stderr, "{} tasks did not read and are left out (written by a newer rundr?): {}", l.trouble.unread, rundr_board::plain::plain(l.trouble.why.as_deref().unwrap_or("")));
    }
    let snapshot = loaded.map(|l| l.value);
    // Without an engine the list is what the engine last wrote: say from when.
    if !matches!(lease::look(&lease::dir_of(store.root()), io.now, &lease::pid_alive), lease::Seen::Running(_)) {
        let as_of = snapshot.as_ref().map_or_else(|| "there is no board yet".to_owned(), |s| format!("as of {}", rundr_automations::model::iso(s.at)));
        let _ = writeln!(io.stderr, "the engine is not running: {as_of}");
    }
    let snapshot = snapshot.unwrap_or(rundr_board::Snapshot { cursor: String::new(), at: io.now, tasks: vec![], omitted: 0 });
    let (text, code) = cli::list(&snapshot, channel, state, labels, json);
    say(io, &text);
    code
}

fn connect(io: &Io, store: &Store, read: Duration) -> Result<ipc::Client, String> {
    match ipc::Client::to_running(store.root(), io.now, read) {
        Ok((client, _)) => Ok(client),
        Err(ipc::Error::NotRunning) => Err(NOT_RUNNING.to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

/// Why an ask got no answer.
enum Lost {
    /// The engine said no.
    Refused(String),
    /// Nothing answered, for as long as this asked: what the last try said.
    Silent(String),
}

/// One ask. An answer that is lost (a timeout, a broken socket) is asked again with the same ask (so, the same request id) on a new connection, until `timing.retry_for` has passed.
fn ask_engine(io: &Io, store: &Store, client: &mut ipc::Client, ask: &Ask, timing: &Timing) -> Result<Answer, Lost> {
    let began = Instant::now();
    let mut last;
    loop {
        match client.ask(ask.clone()) {
            Ok(answer) => return Ok(answer),
            Err(ipc::Error::Refused(why)) if why.starts_with("not a request:") => return Err(Lost::Refused(OTHER_BUILD.to_owned())),
            Err(ipc::Error::Refused(why)) => return Err(Lost::Refused(why)),
            Err(e) => last = e.to_string(),
        }
        loop {
            if began.elapsed() >= timing.retry_for {
                return Err(Lost::Silent(last));
            }
            std::thread::sleep(timing.every.min(timing.retry_for.saturating_sub(began.elapsed())));
            match connect(io, store, timing.read) {
                Ok(c) => {
                    *client = c;
                    break;
                }
                Err(why) => last = why,
            }
        }
    }
}

/// `rundr board whoami`: who the engine takes this caller to be, and why. With no engine, what the command line alone knows.
fn whoami(io: &mut Io, store: &Store, inv: &Invocation, who: &Who, timing: &Timing) -> i32 {
    let source = if inv.profile.is_some() { "--as" } else { "RUNDR_BOARD_PROFILE" };
    let mut client = match connect(io, store, timing.read) {
        Ok(c) => c,
        Err(why) if why == NOT_RUNNING => {
            let word = |v: &Option<String>| v.as_deref().map_or_else(|| "none".to_owned(), |v| rundr_board::plain::plain(v).into_owned());
            say(io, &format!("The engine is not running, so this is only what the command line knows: user {}, profile {} ({source}), terminal {}. Inside a terminal the engine decides who you are (the agent there, or your shell): start rundr and ask again.", rundr_board::plain::plain(&who.login), word(&who.profile), word(&who.terminal)));
            return 0;
        }
        Err(why) => return error(io, &why),
    };
    let ask = Ask::BoardWho { login: who.login.clone(), profile: who.profile.clone(), terminal: who.terminal.clone() };
    let answer = match ask_engine(io, store, &mut client, &ask, timing) {
        Ok(a) => a,
        Err(Lost::Refused(why)) => return error(io, &why),
        Err(Lost::Silent(why)) => return error(io, &format!("the engine did not answer: {why}")),
    };
    let (Some(me), None) = (answer.whoami, &answer.error) else {
        return match answer.board {
            Some(result) => finish(io, inv, &result),
            None => error(io, "the engine did not say who you are"),
        };
    };
    let terminal = me.terminal.clone().or_else(|| who.terminal.clone());
    let at = terminal.as_deref().map(|t| rundr_board::plain::plain(t).into_owned());
    let why = match (me.why.as_str(), &at) {
        ("profile", _) => format!("{source} {}", rundr_board::plain::plain(who.profile.as_deref().unwrap_or(""))),
        ("agent", Some(t)) => format!("the agent in terminal {t}"),
        ("unknown_terminal", Some(t)) => format!("the agent in terminal {t} (the engine has no record of what runs there yet)"),
        ("shell", Some(t)) => format!("your shell in terminal {t}"),
        _ => "no terminal".to_owned(),
    };
    if inv.json {
        say(io, &serde_json::json!({ "actor": me.actor, "name": me.name, "terminal": at, "why": why }).to_string());
    } else {
        say(io, &format!("actor     {}\nname      {}\nterminal  {}\nwhy       {why}", rundr_board::plain::plain(&me.actor), rundr_board::plain::plain(&me.name), at.as_deref().unwrap_or("none")));
    }
    0
}

fn read_thread(io: &mut Io, store: &Store, inv: &Invocation, id: &str, timing: &Timing) -> i32 {
    let mut client = match connect(io, store, timing.read) {
        Ok(c) => c,
        Err(why) => return error(io, &why),
    };
    match ask_engine(io, store, &mut client, &Ask::BoardRead { task: id.to_owned() }, timing) {
        Ok(answer) => match (answer.thread, answer.board) {
            (Some(thread), _) => {
                let (text, code) = cli::thread(&thread, io.now, inv.json);
                say(io, &text);
                code
            }
            (None, Some(result)) => finish(io, inv, &result),
            _ => error(io, "the engine did not say what is in the thread"),
        },
        Err(Lost::Refused(why)) => error(io, &why),
        Err(Lost::Silent(why)) => error(io, &format!("the engine did not answer: {why}")),
    }
}

fn finish(io: &mut Io, inv: &Invocation, result: &Result<Reply, Refusal>) -> i32 {
    let (text, code) = cli::render(inv, result, inv.json);
    if code == 0 {
        say(io, &text);
    } else {
        let _ = writeln!(if inv.json { &mut io.stdout } else { &mut io.stderr }, "{text}");
    }
    code
}

/// The id of the task a claim's file is kept for, and whether the verb ends the claim.
fn claimed(verb: &Verb) -> Option<(&str, bool)> {
    match verb {
        Verb::Renew { id, .. } => Some((id, false)),
        Verb::Release { id } | Verb::Complete { id, .. } | Verb::Fail { id, .. } => Some((id, true)),
        Verb::Block { id, .. } => Some((id, true)),
        _ => None,
    }
}

/// A verb's task id, whether it ends the claim, and the claim file this caller holds for it.
type Held = (String, bool, Option<(PathBuf, Kept)>);

/// Removes the claim files of claims that are over: the snapshot says the task is finished or has had more claims than the file's. Whenever the folder is read.
fn sweep(home: &Path, board: &Path) {
    let Ok(entries) = std::fs::read_dir(claims_dir(home)) else { return };
    let files: Vec<(PathBuf, String, Kept)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let task = name.strip_suffix(".json")?.split('.').next()?.to_owned();
            Some((e.path(), task, serde_json::from_slice::<Kept>(&std::fs::read(e.path()).ok()?).ok()?))
        })
        .collect();
    if files.is_empty() {
        return;
    }
    let Ok(Some(snapshot)) = rundr_board::snapshot_file::read(board) else { return };
    for (path, task, kept) in files {
        if snapshot.value.tasks.iter().find(|t| t.id == task).is_some_and(|t| t.state.is_finished() || t.epoch > kept.epoch) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn write(io: &mut Io, store: &Store, inv: &Invocation, who: &Who, verb: Verb, timing: &Timing) -> i32 {
    sweep(&io.home, &lease::dir_of(store.root()).join("board"));
    let person = Actor::person(&who.login);
    let held = claimed(&verb).map(|(id, ends)| (id.to_owned(), ends, kept(&io.home, id, who)));
    let token_of = |h: &Option<Held>| h.as_ref().and_then(|h| h.2.as_ref()).map(|(_, k)| (k.epoch, k.token.clone()));
    let command = match verb.clone() {
        Verb::Post { channel, text } => Command::Post { channel, text, labels: Default::default(), client_id: None },
        Verb::Reply { id, text } => Command::Reply { id, text, client_id: None },
        Verb::Create { channel, text, labels, needs, assign, key } => Command::TaskCreate { channel, text, labels, needs, assign: assign.map(|a| cli::assignee(&person, &a)), client_id: key },
        Verb::CreateOf { id, needs, assign } => Command::TaskOf { id, needs, assign: assign.map(|a| cli::assignee(&person, &a)) },
        Verb::Claim { id, lease_ms } => Command::Claim { id, lease_ms, token: String::new() },
        Verb::ClaimReady { channel, labels, from, lease_ms, .. } => Command::ClaimReady { channel, labels, from, lease_ms, token: String::new() },
        Verb::Unblock { id } => Command::Unblock { id },
        Verb::Reopen { id } => Command::Reopen { id },
        Verb::Assign { id, to } => Command::Assign { id, to: to.map(|a| cli::assignee(&person, &a)) },
        Verb::Needs { id, needs } => Command::Needs { id, needs },
        Verb::Cancel { id, reason } => Command::Cancel { id, reason },
        Verb::Approve { id } => Command::Approve { id },
        Verb::Renew { id, lease_ms } => match token_of(&held) {
            Some((epoch, token)) => Command::Renew { id, epoch, token, lease_ms },
            None => return not_held(io, store, inv, who, &id),
        },
        Verb::Release { id } => match token_of(&held) {
            Some((epoch, token)) => Command::Release { id, epoch, token },
            None => return not_held(io, store, inv, who, &id),
        },
        Verb::Complete { id, result } => match token_of(&held) {
            Some((epoch, token)) => Command::Complete { id, epoch, token, result },
            None => return not_held(io, store, inv, who, &id),
        },
        Verb::Fail { id, reason } => match token_of(&held) {
            Some((epoch, token)) => Command::Fail { id, epoch, token, reason },
            None => return not_held(io, store, inv, who, &id),
        },
        // A task nobody holds is blocked by its owner, with no claim to show.
        Verb::Block { id, reason, kind } => Command::Block { id, reason, kind, epoch: token_of(&held).map(|k| k.0), token: token_of(&held).map(|k| k.1) },
        Verb::Tasks { .. } | Verb::Read { .. } | Verb::Help | Verb::Whoami => unreachable!("read verbs are answered before"),
    };
    let mut client = match connect(io, store, timing.read) {
        Ok(c) => c,
        Err(why) => return error(io, &why),
    };
    let wait = match &verb {
        Verb::ClaimReady { wait_ms: Some(ms), .. } => Some(Duration::from_millis(*ms as u64)),
        _ => None,
    };
    let making_a_claim = matches!(command, Command::Claim { .. } | Command::ClaimReady { .. });
    let started = Instant::now();
    let (result, actor, timed_out) = loop {
        // One request id for one attempt, kept through the retries of a lost answer.
        let ask = Ask::Board { command: Box::new(command.clone()), login: who.login.clone(), profile: who.profile.clone(), terminal: who.terminal.clone(), request: Some(request_id()) };
        let answer = match ask_engine(io, store, &mut client, &ask, timing) {
            Ok(a) => a,
            Err(Lost::Refused(why)) => return error(io, &why),
            Err(Lost::Silent(why)) if making_a_claim => return error(io, &unsure_claim(&verb, &why, timing)),
            Err(Lost::Silent(why)) => return error(io, &format!("the engine did not answer ({why}) for {} seconds: the command may or may not have been done: look with `rundr board read <id>`", timing.retry_for.as_secs())),
        };
        let actor = answer.actor.clone();
        let result = answer.board.unwrap_or_else(|| Err(Refusal::new("invalid_request", "The engine did not answer this command.")));
        match (&result, wait) {
            (Err(r), Some(limit)) if r.code == "nothing_ready" && started.elapsed() < limit => std::thread::sleep(timing.every.min(limit - started.elapsed())),
            (Err(r), Some(_)) if r.code == "nothing_ready" => break (result, actor, true),
            _ => break (result, actor, false),
        }
    };
    match &result {
        Ok(Reply::Claim { task, claim, .. }) if !matches!(verb, Verb::Renew { .. }) => {
            let kept = Kept { epoch: claim.epoch, token: claim.token.clone(), actor: actor.clone().unwrap_or_default(), terminal: who.terminal.as_deref().map(clean) };
            let saved = match actor {
                Some(_) => keep(&io.home, &task.id, &kept),
                None => Err(std::io::Error::other("the engine did not say who the claim is for")),
            };
            if let Err(e) = saved {
                // The claim is the engine's and held, and this side cannot settle it without the token it holds only now: give it back at once.
                let release = Command::Release { id: task.id.clone(), epoch: kept.epoch, token: kept.token.clone() };
                let ask = Ask::Board { command: Box::new(release), login: who.login.clone(), profile: who.profile.clone(), terminal: who.terminal.clone(), request: Some(request_id()) };
                let released = matches!(ask_engine(io, store, &mut client, &ask, timing), Ok(a) if matches!(a.board, Some(Ok(_))));
                let then = if released { "it was released at once, so it is ready for another agent" } else { "it could not be released either: nobody holds its token, and its lease runs out by itself (15 minutes, or what --lease said; `rundr board tasks` shows it)" };
                return error(io, &format!("task #{} was claimed for you, but its claim could not be kept in {}: {e}; {then}.", task.id, claims_dir(&io.home).display()));
            }
        }
        Ok(_) => {
            if let Some((_, true, Some((path, _)))) = &held {
                let _ = std::fs::remove_file(path);
            }
        }
        Err(r) if r.code == "claim_lost" => {
            // Only the claim the engine says is this caller's is forgotten: a file of another actor is not this caller's to drop.
            if let Some((_, _, Some((path, k)))) = &held
                && actor.as_deref() == Some(k.actor.as_str())
            {
                let _ = std::fs::remove_file(path);
            }
        }
        Err(_) => {}
    }
    if timed_out && inv.json {
        let r = result.as_ref().err();
        let _ = writeln!(io.stdout, "{}", serde_json::json!({ "error": { "code": "nothing_ready", "words": r.map(|r| r.words.clone()), "reason": "timeout" } }));
        return 1;
    }
    finish(io, inv, &result)
}

/// What a claim whose answer never came may have done, and what settles it.
fn unsure_claim(verb: &Verb, why: &str, timing: &Timing) -> String {
    let what = match verb {
        Verb::Claim { id, .. } => format!("task #{id}"),
        _ => "a task".to_owned(),
    };
    format!(
        "the engine did not answer ({why}) for {} seconds, so it is not known whether the claim landed. If it did, {what} is held in your name and nobody has its token, so nothing of yours can settle it: it is ready again when its lease runs out \
         (15 minutes, or what --lease said; while this terminal is working the engine extends it, until it has written nothing for 4 hours), or when its owner ends it with `rundr board tasks cancel <id> \"<reason>\"`. `rundr board tasks --state claimed` shows what is held.",
        timing.retry_for.as_secs()
    )
}

fn not_held(io: &mut Io, store: &Store, inv: &Invocation, who: &Who, id: &str) -> i32 {
    // A task the snapshot shows finished has no claim to hold: say that, not "claim it first".
    let finished = rundr_board::snapshot_file::read(&lease::dir_of(store.root()).join("board")).ok().flatten().and_then(|l| l.value.tasks.into_iter().find(|t| t.id == id)).filter(|t| t.state.is_finished());
    if let Some(t) = finished {
        let refusal = Refusal::new("task_finished", format!("Task #{id} is already {}: there is nothing to settle, and read it for how it ended.", t.state.word()));
        return finish(io, inv, &Err(refusal));
    }
    let refusal = Refusal::new("claim_not_held", format!("You hold no claim on task #{id} as {}: claim it first.", who.words()));
    finish(io, inv, &Err(refusal))
}
