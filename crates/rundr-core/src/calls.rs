//! Typed calls to herdr-core's own delivery: [`Core::send`] (`terminal.send`), [`Core::start`] and [`Core::run_template`] (`terminal.run`, with a template and its task for a fresh agent),
//! [`Core::wait`] (`terminal.wait`), [`Core::label`] (`terminal.label`), [`Core::read`] (`terminal.read`) and [`Core::templates`] (`templates.list`), with the results and the errors as the core's
//! schema gives them (`hc schema`, herdr-core 0.1.22).
//!
//! The core is what puts text into an agent: it pastes it (as a bracketed paste when the program turned that on, else raw), presses Enter after a person sends or clears their draft (at most
//! `draft_wait` seconds, 60 by default, after their last key) or otherwise after a short quiet, holds keys pressed during the delivery and delivers them after, and refuses a program that is
//! blocked unless `force`. It sees every client's keystrokes; rundr does not. What it does **not** do (measured on an isolated real core): it does not take control
//! characters out of the text (only the paste-end sequence), so a caller that has text from a template, a script or a forge makes it one plain line first.
//!
//! A method an older core does not have is [`CoreError::Missing`]: "herdr-core 0.1.20 does not have terminal.send: update it". Nothing here is for the user's own typing.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use crate::hc::{Core, RpcError, core_min};

/// What the status of the program has to be for `terminal.send` to type (`if`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum If {
    Idle,
    Working,
}

impl If {
    fn word(self) -> &'static str {
        match self {
            If::Idle => "idle",
            If::Working => "working",
        }
    }
}

/// The options of `terminal.send`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SendOptions {
    /// Only type when the status is exactly this (the core answers `status_mismatch`, and `blocked` for a program that is blocked).
    pub only_if: Option<If>,
    /// Type even if the program is blocked. rundr's own code never sets it: a blocked program is a refusal the person sees.
    pub force: bool,
    /// Then wait for the turn this send started.
    pub wait: bool,
    /// With `wait`: seconds before the wait checks in (the core's default: its `wait_timeout`, else 180).
    pub timeout: Option<f64>,
    /// Who sends (a terminal's address makes the core wrap the text in `<hc from="…">` tags: rundr sends as no terminal); a bare `wait` from the same caller waits for this send's turn.
    pub caller: Option<String>,
}

/// How a wait ended (`WaitResult`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaitResult {
    pub terminal: String,
    /// False on a timeout: a check-in, the terminal is still running.
    pub ended: bool,
    /// `status`, `exit`, `output`, `timeout`, `not_started`, `children`, `message`.
    pub reason: String,
    /// The word the program reported (the current one on a timeout).
    pub status: Option<String>,
    pub turn: u64,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub from: Option<String>,
    pub children: Vec<WaitResult>,
}

/// What `terminal.send` answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SendResult {
    /// The program's status word when the text went in (none: it never said, and the core typed anyway).
    pub status: Option<String>,
    /// Whether it went `working` within a few seconds; none when the program does not report.
    pub started: Option<bool>,
    /// The turn when the text went in.
    pub turn: u64,
    /// With `wait`: how that turn ended.
    pub wait: Option<WaitResult>,
}

/// Why the core refused a call (`data.kind`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    NotFound,
    MachineUnknown,
    /// The terminal's program has ended.
    Finished,
    /// The terminal's machine is not connected.
    Unavailable,
    /// The program is blocked (a dialog): typing would answer it.
    Blocked,
    /// `if` did not match the program's status.
    StatusMismatch,
    InvalidParams,
    Config,
    Cancelled,
    NameTaken,
    SpawnFailed,
    InvalidTemplate,
    NeedsTarget,
    Other(String),
}

impl Kind {
    fn of(kind: &str) -> Kind {
        match kind {
            "not_found" => Kind::NotFound,
            "machine_unknown" => Kind::MachineUnknown,
            "finished" => Kind::Finished,
            "unavailable" => Kind::Unavailable,
            "blocked" => Kind::Blocked,
            "status_mismatch" => Kind::StatusMismatch,
            "invalid_params" => Kind::InvalidParams,
            "config" => Kind::Config,
            "cancelled" => Kind::Cancelled,
            "name_taken" => Kind::NameTaken,
            "spawn_failed" => Kind::SpawnFailed,
            "invalid_template" => Kind::InvalidTemplate,
            "needs_target" => Kind::NeedsTarget,
            other => Kind::Other(other.to_owned()),
        }
    }
}

/// Why a typed call did not give an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreError {
    /// The core does not have this method: it is older than rundr needs.
    Missing { method: String, have: String },
    /// The core answered with an error of its own.
    Refused { kind: Kind, message: String, hint: Option<String> },
    /// The connection to the core dropped, or it did not answer in time.
    Lost(String),
}

impl CoreError {
    /// The kind of a refusal.
    pub fn kind(&self) -> Option<&Kind> {
        match self {
            CoreError::Refused { kind, .. } => Some(kind),
            _ => None,
        }
    }

    fn of(error: anyhow::Error) -> CoreError {
        match error.downcast_ref::<RpcError>() {
            Some(rpc) => CoreError::Refused {
                kind: rpc.kind().map_or_else(|| Kind::Other(String::new()), Kind::of),
                message: rpc.0.get("message").and_then(Value::as_str).unwrap_or("core call failed").to_owned(),
                hint: rpc.0.pointer("/data/hint").and_then(Value::as_str).map(str::to_owned),
            },
            None => CoreError::Lost(format!("{error:#}")),
        }
    }
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoreError::Missing { method, have } => write!(f, "herdr-core {have} does not have {method}: update it (rundr needs {} or newer)", core_min()),
            CoreError::Refused { message, hint: Some(hint), .. } => write!(f, "{message} ({hint})"),
            CoreError::Refused { message, hint: None, .. } => f.write_str(message),
            CoreError::Lost(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for CoreError {}

/// A template of the core (`templates.list`): a role with its command and instructions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub description: String,
    pub command: String,
    /// Set when the file cannot be used.
    pub error: Option<String>,
}

/// Whether the first message of a template run went in (`FirstMessage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirstMessage {
    pub sent: bool,
    /// Why it was not sent.
    pub reason: Option<String>,
    pub started: Option<bool>,
    pub turn: Option<u64>,
}

/// What `terminal.run` is given besides the program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// The program and its arguments, or a template's name and its task.
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub labels: BTreeMap<String, String>,
    /// A name, unique among live terminals (1-32 of `a-z 0-9 - _ .`).
    pub name: Option<String>,
    /// Another machine's name (`hc machine ls`).
    pub on: Option<String>,
    /// The terminal it is a child of; none: no parent.
    pub parent: Option<String>,
    /// Do not type notes about it into its parent.
    pub no_notify: bool,
    /// Replace a lost program with a shell in place (`keep`), never re-running the command. A terminal of the person's own work is kept; the automation engine's is not (a crash is a finished terminal, started again by
    /// the next `--ensure`, never a shell that looks like a running engine).
    pub keep: bool,
    /// More environment for the program (on top of the terminal identity every terminal gets).
    pub env: BTreeMap<String, String>,
    /// Wait until it is not working and return how.
    pub wait: bool,
    pub timeout: Option<f64>,
}

/// What `terminal.run` answers: the new terminal's address, and for a template run whether the first message went in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Started {
    pub address: String,
    pub template: Option<String>,
    pub first_message: Option<FirstMessage>,
    /// With `wait`: how the wait ended.
    pub wait: Option<WaitResult>,
    /// The whole record, as the core gave it.
    pub record: Value,
}

/// What `terminal.wait` is given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaitOptions {
    /// Seconds before it checks in.
    pub timeout: Option<f64>,
    /// For programs, not agents: end when the output printed after the wait began contains this.
    pub output: Option<String>,
    /// The caller of a send, to wait for that send's turn.
    pub caller: Option<String>,
}

/// What `terminal.read` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub text: String,
    /// False when part of what was asked for may be missing.
    pub complete: bool,
    /// `screen`, `history` or `stitched`.
    pub how: String,
    /// Why only the screen: `working`, `blocked` or `error`.
    pub why: Option<String>,
}

/// A send, a wait or a start may take as long as the core's draft wait and its wait timeout; the call is given generous time on top, so that an answer that comes late is never lost for a retry.
const PATIENCE: Duration = Duration::from_secs(300);

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn wait_of(v: &Value) -> Option<WaitResult> {
    if !v.is_object() {
        return None;
    }
    Some(WaitResult {
        terminal: opt_str(v, "terminal").unwrap_or_default(),
        ended: v["ended"].as_bool().unwrap_or(false),
        reason: opt_str(v, "reason").unwrap_or_default(),
        status: opt_str(v, "status"),
        turn: v["turn"].as_u64().unwrap_or(0),
        exit_code: v["exit_code"].as_i64().map(|c| c as i32),
        signal: v["signal"].as_i64().map(|c| c as i32),
        from: opt_str(v, "from"),
        children: v["children"].as_array().into_iter().flatten().filter_map(wait_of).collect(),
    })
}

impl Core {
    /// Whether the core said it has `method` when it connected.
    pub fn has(&self, method: &str) -> bool {
        self.hello.get("methods").and_then(Value::as_array).is_some_and(|m| m.iter().any(|n| n == method))
    }

    /// The core's version, as it said in its hello.
    pub fn version(&self) -> String {
        opt_str(&self.hello, "version").unwrap_or_else(|| "unknown".to_owned())
    }

    /// `Ok` when the core has `method`; else [`CoreError::Missing`], which says to update the core and to what.
    pub fn require(&self, method: &str) -> Result<(), CoreError> {
        if self.has(method) { Ok(()) } else { Err(CoreError::Missing { method: method.to_owned(), have: self.version() }) }
    }

    /// `terminal.send`: pastes `text` into the terminal and presses Enter, the core deciding when (after a person's draft, a quiet pause), and answers how it went in. Blocks until it did (a core
    /// call that may wait for a person's draft: up to the core's `draft_wait` and more), so it belongs on a worker.
    pub fn send(&self, terminal: &str, text: &str, options: &SendOptions) -> Result<SendResult, CoreError> {
        self.require("terminal.send")?;
        let mut params = json!({ "terminal": terminal, "text": text, "force": options.force, "wait": options.wait });
        if let Some(only) = options.only_if {
            params["if"] = json!(only.word());
        }
        if let Some(t) = options.timeout {
            params["timeout"] = json!(t);
        }
        if let Some(caller) = &options.caller {
            params["caller"] = json!(caller);
        }
        let wait_for = options.timeout.map_or(Duration::ZERO, Duration::from_secs_f64);
        let v = self.call_timeout("terminal.send", params, PATIENCE + wait_for).map_err(CoreError::of)?;
        Ok(SendResult { status: opt_str(&v, "status"), started: v["started"].as_bool(), turn: v["turn"].as_u64().unwrap_or(0), wait: wait_of(&v["wait"]) })
    }

    /// `terminal.run`: starts a program, or a template with its task (`argv` is the template's name and the task), in a new terminal. For a template the core sends its body and the task as the first
    /// message once the agent is ready (up to a minute) and says whether it did ([`Started::first_message`]). Blocks for as long as that takes.
    pub fn start(&self, start: &Start) -> Result<Started, CoreError> {
        self.require("terminal.run")?;
        let mut env = json!({"TERM": "xterm-256color", "COLORTERM": "truecolor", "TERM_PROGRAM": "herdr"});
        for (key, value) in &start.env {
            env[key] = json!(value);
        }
        let mut params = json!({ "argv": start.argv, "cwd": start.cwd, "env": env, "labels": start.labels, "on": start.on, "keep": start.keep, "no_notify": start.no_notify, "wait": start.wait });
        match &start.parent {
            Some(parent) => params["parent"] = json!(parent),
            None => params["no_parent"] = json!(true),
        }
        if let Some(name) = &start.name {
            params["name"] = json!(name);
        }
        if let Some(t) = start.timeout {
            params["timeout"] = json!(t);
        }
        let wait_for = start.timeout.map_or(Duration::ZERO, Duration::from_secs_f64);
        let v = self.call_timeout("terminal.run", params, PATIENCE + wait_for).map_err(CoreError::of)?;
        let address = opt_str(&v, "address").ok_or_else(|| CoreError::Lost(format!("terminal.run returned no address: {v}")))?;
        let first_message = v.get("first_message").filter(|f| f.is_object()).map(|f| FirstMessage { sent: f["sent"].as_bool().unwrap_or(false), reason: opt_str(f, "reason"), started: f["started"].as_bool(), turn: f["turn"].as_u64() });
        Ok(Started { address, template: opt_str(&v, "template"), first_message, wait: wait_of(&v["wait"]), record: v })
    }

    /// [`Core::start`] with a template by name and its task: the core starts the template's command and sends its body plus `task` as the first message once the agent is ready.
    pub fn run_template(&self, template: &str, task: &str, mut start: Start) -> Result<Started, CoreError> {
        start.argv = vec![template.to_owned(), task.to_owned()];
        self.start(&start)
    }

    /// `terminal.wait`: until the program is not working (any word but `working`, or it ended), or the turn the caller's last send started has ended; a timeout is a check-in (`ended: false`).
    pub fn wait(&self, terminal: &str, options: &WaitOptions) -> Result<WaitResult, CoreError> {
        self.require("terminal.wait")?;
        let mut params = json!({ "terminal": terminal });
        if let Some(t) = options.timeout {
            params["timeout"] = json!(t);
        }
        if let Some(o) = &options.output {
            params["output"] = json!(o);
        }
        if let Some(c) = &options.caller {
            params["caller"] = json!(c);
        }
        let wait_for = options.timeout.map_or(Duration::ZERO, Duration::from_secs_f64);
        let v = self.call_timeout("terminal.wait", params, PATIENCE + wait_for).map_err(CoreError::of)?;
        wait_of(&v).ok_or_else(|| CoreError::Lost(format!("terminal.wait returned no result: {v}")))
    }

    /// `terminal.label`: sets labels (`key=value`; an empty value removes the label). Answers the terminal's record.
    pub fn label(&self, terminal: &str, labels: &[(&str, &str)]) -> Result<Value, CoreError> {
        self.require("terminal.label")?;
        let labels: BTreeMap<&str, &str> = labels.iter().copied().collect();
        self.call("terminal.label", json!({ "terminal": terminal, "labels": labels })).map_err(CoreError::of)
    }

    /// `terminal.read`: the screen plus `lines` of history, as text. With `lines` 0 it only reads the visible screen, which touches nothing.
    pub fn read(&self, terminal: &str, lines: u32) -> Result<Read, CoreError> {
        self.require("terminal.read")?;
        let v = self.call("terminal.read", json!({ "terminal": terminal, "lines": lines })).map_err(CoreError::of)?;
        Ok(Read { text: opt_str(&v, "text").unwrap_or_default(), complete: v["complete"].as_bool().unwrap_or(false), how: opt_str(&v, "how").unwrap_or_default(), why: opt_str(&v, "why") })
    }

    /// `templates.list`: the roles the core has.
    pub fn templates(&self) -> Result<Vec<Template>, CoreError> {
        self.require("templates.list")?;
        let v = self.call("templates.list", json!({})).map_err(CoreError::of)?;
        Ok(v["templates"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| Template { name: opt_str(t, "name").unwrap_or_default(), description: opt_str(t, "description").unwrap_or_default(), command: opt_str(t, "command").unwrap_or_default(), error: opt_str(t, "error") })
            .collect())
    }

    /// One terminal's record as the core has it (`terminal.get`).
    pub fn get(&self, terminal: &str) -> Result<Value, CoreError> {
        self.call("terminal.get", json!({ "terminal": terminal })).map_err(CoreError::of)
    }
}
