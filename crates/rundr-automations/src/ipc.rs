//! The one channel to a running engine: a Unix socket it owns, JSON lines, one request and one answer each, mode 0600 in a folder that is 0700.
//!
//! The store is the truth and the engine re-reads it, so nothing depends on this channel for correctness; it is for an **immediate answer**: a window's Save is refused or made, a created
//! automation has its id, a held message is sent, the engine says what it is. A client that cannot connect (nothing listens, the lease says no engine runs) does the work over the store itself, or says
//! that the engine is not running ([`crate::engine::Command::needs_engine`]).
//!
//! Chosen over an inbox folder the engine would watch: an inbox has no reply (the window would have to watch a reply folder, and a command line would poll for its answer), leaves stale files after
//! a crash, and needs the engine to watch a folder at all; a socket is "connection refused" when nobody is there.
//!
//! **Who is asking is a claim.** `by: window | cli` is what the caller says it is, and any process of the same user (an agent in a terminal included) can say `window`: the socket is 0600 and so are
//! the store's files, and a process that can reach one can edit the other. What is done about it is not a wall but a guard against doing it by accident: every command that only the window's page
//! may give ([`Command::needs_token`]: activating an automation, approving a shell command, a person's own creation, settings, running or sending a held message) must carry a **session token**.
//! A window gets one by asking the engine ([`Ask::Session`]): the engine writes a fresh random token to a file in a folder only the user can read (`engine/session/`, 0700; the file 0600), the window reads it
//! and deletes it. The token is never in an environment variable (so no terminal rundr starts inherits it) and never on a command line. The command line has no token: what it may still do that
//! activates (`resume`) is printed and needs `--yes` when its input is not a terminal. `docs/automations.md`, "Trust", says what this does and does not stop.
//!
//! The socket lives at `automations/engine/engine.sock`, or, where that path would not fit a socket address (`sun_path` is about 100 bytes), at a short name in `$XDG_RUNTIME_DIR` or the temp folder;
//! the lease says which ([`crate::lease::Record::socket`]).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::{By, Command, Reply};
use crate::lease::{self, Record};
use crate::model::Ms;

/// The longest line either side reads: an automation's whole definition fits many times over.
pub const MAX_LINE: usize = 4 << 20;

fn by_cli() -> By {
    By::Cli
}

/// What a client asks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Ask {
    /// Is anyone there.
    Ping,
    /// What the engine is.
    Status,
    /// Do what was asked ([`Command`]), by the window's page or by the command line (the narrower of the two is the default: see [`Command::allowed_by_cli`]).
    Command {
        command: Box<Command>,
        #[serde(default = "by_cli")]
        by: By,
        /// The window's session ([`Ask::Session`]): what a command only the page may give must carry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// The command line says its user was shown what the command does and agreed (`--yes`, or a typed yes at a terminal).
        #[serde(default)]
        confirmed: bool,
        /// The request id ([`crate::once`]): the same id again is answered with the first answer and nothing is done twice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// A window says which workspaces it shows (by their keys) so the engine, the one poller of merge requests, reads theirs and writes what it found ([`crate::requests`]); it says it again every
    /// [`crate::requests::SAY_EVERY`], and the engine stops after [`crate::requests::WANTED_FOR`] without it. `refresh`: every request is read again now, in full (the window's "Refresh").
    Watch { keys: Vec<String>, refresh: bool },
    /// A session for a window: the engine makes a token and writes it to a file only the user can read; the answer says where (`Answer::session`).
    Session,
    /// A command of the board ([`rundr_board`]): the engine owns the board and the command line is who gives its commands (agents included), so no session is needed. `login`, `profile` and `terminal` are the
    /// caller's word for who it is (`rundr_board::Actor`): the engine decides the actor from them and from the core's record of the terminal. A claim's token is made by the engine; the caller's own is ignored.
    Board {
        command: Box<rundr_board::Command>,
        login: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
        /// The request id ([`crate::once`]): a post, a reply or a create asked again with it lands once.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// A thread of the board, for `rundr board read <id>`.
    BoardRead { task: String },
    /// Who the engine takes a caller to be, for `rundr board whoami`: the same word as [`Ask::Board`]'s, and nothing is written.
    BoardWho {
        login: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
    },
    /// `rundr show`: `terminal` (the caller's `HC_TERMINAL_ID`, if it has one) shows the spec `spec`; the engine checks it and answers [`Reply::Shown`] with the showing's number, or refuses with every issue,
    /// one a line. The host decides whether the core knows the terminal. No session is needed: the engine owns the content and the command line is who gives it (agents included).
    Show {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
        spec: String,
        /// The request id ([`crate::once`]): a show asked again with it answers the same number and shows nothing twice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// What `rundr show --wait` asks, again and again: [`Reply::Waiting`] with what the terminal's content says.
    ShowWait {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
    },
    /// Stop. `handover`: finish the run in flight, take no new one, release the lease and exit (a newer build is taking over); else the same, now.
    Stop { handover: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub ask: Ask,
}

/// What the engine says of itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub record: Record,
    pub core: crate::engine::CoreFact,
    /// Runs begun and not finished.
    pub in_flight: usize,
}

/// One answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Where the token of a new session is ([`Ask::Session`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What the board answered to [`Ask::Board`]: the reply, or the refusal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Result<rundr_board::Reply, rundr_board::Refusal>>,
    /// The thread [`Ask::BoardRead`] asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<rundr_board::Thread>,
    /// Who the engine took the caller of [`Ask::Board`] to be: its actor id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// What [`Ask::BoardWho`] asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whoami: Option<Whoami>,
}

/// Who the engine takes a caller to be: its actor id and name, its terminal, and why (`profile`, `agent`, `unknown_terminal`, `shell` or `no_terminal`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Whoami {
    pub actor: String,
    pub name: String,
    pub terminal: Option<String>,
    pub why: String,
}

impl Answer {
    pub fn done(id: u64) -> Answer {
        Answer { id, ok: true, error: None, reply: None, status: None, session: None, board: None, thread: None, actor: None, whoami: None }
    }

    pub fn failed(id: u64, error: impl Into<String>) -> Answer {
        Answer { id, ok: false, error: Some(error.into()), reply: None, status: None, session: None, board: None, thread: None, actor: None, whoami: None }
    }
}

/// Where the engine's socket is for a store: `engine/engine.sock` when that is short enough for a socket address, else a short name in `$XDG_RUNTIME_DIR` or the temp folder keyed by the store's path.
pub fn socket_path(store_root: &Path) -> PathBuf {
    let own = lease::dir_of(store_root).join("engine.sock");
    if own.as_os_str().len() <= 100 {
        return own;
    }
    let key: String = Sha256::digest(store_root.to_string_lossy().as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect();
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(std::env::temp_dir);
    base.join(format!("rundr-engine-{key}.sock"))
}

/// A line of at most [`MAX_LINE`] bytes: none at the end of the stream.
pub fn read_line(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    let mut limited = (&mut *reader).take(MAX_LINE as u64);
    let n = limited.read_line(&mut line)?;
    if n == 0 {
        return Ok(None);
    }
    Ok(Some(line))
}

/// What the engine lets a command through on: the caller's claim, its token if it has one, and whether the command line was shown what it does and agreed.
/// `valid`: whether a token is one of the engine's live sessions. Pure: every refusal here is a test.
pub fn authorise(by: By, command: &Command, token: Option<&str>, valid: &dyn Fn(&str) -> bool, confirmed: bool) -> Result<(), String> {
    match by {
        By::Window if command.needs_token() => match token {
            Some(t) if valid(t) => Ok(()),
            Some(_) => Err(SESSION_STALE.to_owned()),
            None => Err(NO_SESSION.to_owned()),
        },
        By::Cli if command.activates() && !confirmed => Err("this would start an automation listening and sending: it is shown what it does and needs `--yes` (or a typed yes at a terminal)".to_owned()),
        _ => Ok(()),
    }
}

/// What the engine says to a command that only the window's page may give and that carries no session.
pub const NO_SESSION: &str = "that is the window's to do: it needs the session of a window, and this request has none";
/// … and one whose session the engine does not know (the engine restarted, or the token is not one it made).
pub const SESSION_STALE: &str = "that session is not one this engine made (it may have restarted): the window asks for a new one";

/// The most live sessions an engine keeps: a window that is restarted many times does not fill it, the oldest goes.
pub const SESSIONS_MAX: usize = 16;

/// A fresh token: 32 random bytes from the system, as hexadecimal.
#[cfg(unix)]
pub fn new_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Where the files of sessions are for a store: `engine/session/`.
pub fn session_dir(store_root: &Path) -> PathBuf {
    lease::dir_of(store_root).join("session")
}

/// Writes `token` to a new file in `dir` that only the user can read (the folder 0700, the file 0600, made new: never over a file that is there) and returns its path.
#[cfg(unix)]
pub fn write_session(dir: &Path, token: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let name: String = new_token()?.chars().take(16).collect();
    let path = dir.join(format!("{name}.token"));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    file.write_all(token.as_bytes())?;
    Ok(path)
}

/// Removes what a dead engine's sessions left behind.
pub fn sweep_sessions(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
}

/// What a client sees when it asks.
#[derive(Debug)]
pub enum Error {
    /// Nobody listens: connection refused or no such socket.
    NotRunning,
    /// The engine answered no, with its reason.
    Refused(String),
    /// The call broke (the engine went away mid-call, a line that is not an answer).
    Broken(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotRunning => f.write_str("the automation engine is not running"),
            Error::Refused(why) => f.write_str(why),
            Error::Broken(why) => write!(f, "the automation engine did not answer: {why}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};

    /// The engine's side: makes the folder (0700), takes the socket's place from a dead engine's file and listens, mode 0600.
    pub fn listen(path: &Path) -> std::io::Result<UnixListener> {
        if let Some(dir) = path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    /// A connection to an engine, to ask on.
    pub struct Client {
        reader: BufReader<UnixStream>,
        writer: UnixStream,
        next: u64,
        /// The window's session: sent with every command.
        token: Option<String>,
        /// The command line's user was shown what the command does and agreed.
        confirmed: bool,
        /// Where this client looks for the file of a session ([`session_dir`]).
        root: Option<PathBuf>,
    }

    impl Client {
        pub fn connect(path: &Path, timeout: Duration) -> Result<Client, Error> {
            let stream = UnixStream::connect(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => Error::NotRunning,
                _ => Error::Broken(e.to_string()),
            })?;
            let _ = stream.set_read_timeout(Some(timeout));
            let _ = stream.set_write_timeout(Some(timeout));
            let writer = stream.try_clone().map_err(|e| Error::Broken(e.to_string()))?;
            Ok(Client { reader: BufReader::new(stream), writer, next: 1, token: None, confirmed: false, root: None })
        }

        /// Connects to the engine the lease says runs at `now`, or says it does not.
        pub fn to_running(store_root: &Path, now: Ms, timeout: Duration) -> Result<(Client, Record), Error> {
            let dir = lease::dir_of(store_root);
            let record = match lease::look(&dir, now, &lease::pid_alive) {
                lease::Seen::Running(r) => r,
                _ => return Err(Error::NotRunning),
            };
            let path = record.socket.clone().map(PathBuf::from).unwrap_or_else(|| socket_path(store_root));
            let mut client = Client::connect(&path, timeout)?;
            client.root = Some(store_root.to_owned());
            Ok((client, record))
        }

        /// This client is the window: it asks the engine for a session and carries its token from now on ([`Ask::Session`]).
        pub fn open_session(&mut self) -> Result<(), Error> {
            let answer = self.ask(Ask::Session)?;
            let path = PathBuf::from(answer.session.ok_or_else(|| Error::Broken("the engine gave no session".to_owned()))?);
            let root = self.root.clone().ok_or_else(|| Error::Broken("no store to find the session in".to_owned()))?;
            if path.parent() != Some(session_dir(&root).as_path()) {
                return Err(Error::Broken("the session is not where the engine keeps them".to_owned()));
            }
            let token = std::fs::read_to_string(&path).map_err(|e| Error::Broken(format!("cannot read the session: {e}")))?;
            let _ = std::fs::remove_file(&path);
            self.token = Some(token.trim().to_owned());
            Ok(())
        }

        /// Says which workspaces the window shows, and whether to read them again now ([`Ask::Watch`]).
        pub fn watch(&mut self, keys: Vec<String>, refresh: bool) -> Result<(), Error> {
            self.ask(Ask::Watch { keys, refresh }).map(|_| ())
        }

        /// The window's session, when it has one.
        pub fn token(&self) -> Option<&str> {
            self.token.as_deref()
        }

        /// Carries a session the caller already has.
        pub fn with_token(mut self, token: Option<String>) -> Client {
            self.token = token;
            self
        }

        /// The command line's user saw what the command does and agreed.
        pub fn confirmed(mut self) -> Client {
            self.confirmed = true;
            self
        }

        /// One request, one answer.
        pub fn ask(&mut self, ask: Ask) -> Result<Answer, Error> {
            let id = self.next;
            self.next += 1;
            let mut line = serde_json::to_string(&Request { id, ask }).map_err(|e| Error::Broken(e.to_string()))?;
            line.push('\n');
            self.writer.write_all(line.as_bytes()).map_err(|e| Error::Broken(e.to_string()))?;
            let got = read_line(&mut self.reader).map_err(|e| Error::Broken(e.to_string()))?.ok_or_else(|| Error::Broken("the connection closed".to_owned()))?;
            let answer: Answer = serde_json::from_str(&got).map_err(|e| Error::Broken(format!("not an answer: {e}")))?;
            if answer.ok { Ok(answer) } else { Err(Error::Refused(answer.error.unwrap_or_else(|| "refused".to_owned()))) }
        }

        pub fn command(&mut self, by: By, command: Command) -> Result<Reply, Error> {
            self.command_once(by, command, None)
        }

        /// [`Client::command`] with the request id `request`: asked again with the same id, the engine does it once ([`crate::once`]).
        pub fn command_once(&mut self, by: By, command: Command, request: Option<&str>) -> Result<Reply, Error> {
            Ok(self.ask(Ask::Command { command: Box::new(command), by, token: self.token.clone(), confirmed: self.confirmed, request: request.map(str::to_owned) })?.reply.unwrap_or(Reply::Done))
        }
    }
}

#[cfg(unix)]
pub use unix::{Client, listen};
