//! The words and shapes of an automation, OpenCode's (`packages/schema/src/automation.ts`, MIT; see `THIRD_PARTY_NOTICES.md`): the same field names, tags, status and
//! outcome words, so an OpenCode definition is valid input here wherever the concept exists. What rundr adds is marked **rundr** in the field's comment: `scope`, `mode`,
//! `catchUp`, `maxRuns`, `{ notify }` as a target, `to` on a code action, `workspace`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Milliseconds since the Unix epoch: every time stored or compared here.
pub type Ms = i64;

/// A `state` that is present is `Some`, `null` included: a program may keep `null` as its state, and that is not the same as returning no state.
fn some_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// The files' schema version: a file with a newer one is read as an error, never reset.
pub const VERSION: u32 = 2;

/// The version before the core did the sending: history and state written by it hold messages that were put in a terminal and left there unsent (see [`Run::previous`]).
pub const TYPED_BEFORE: u32 = 2;

fn is_none<T>(v: &Option<T>) -> bool {
    v.is_none()
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// When an automation runs: `at` once, `every` an interval, `cron` a five-field line, or an `event` of a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Trigger {
    /// Once: an instant with an offset, a wall-clock time in `tz` such as "2026-10-27T09:00", or "in 10 minutes".
    At {
        at: String,
        #[serde(default, skip_serializing_if = "is_none")]
        tz: Option<String>,
    },
    /// An interval such as "90 seconds", "5 minutes" or "2 hours".
    Every {
        every: String,
        #[serde(default, skip_serializing_if = "is_none")]
        tz: Option<String>,
    },
    /// A five-field cron line, in `tz`.
    Cron {
        cron: String,
        #[serde(default, skip_serializing_if = "is_none")]
        tz: Option<String>,
    },
    /// Never by itself: when a person runs it (the palette's "Run: <name>", the row's Run now, `rundr automation run`).
    Manual,
    /// An event of one of rundr's sources (`forge`, `agent`, `git`; `rundr automation events [server]` lists them), with the arguments the event takes.
    Event {
        server: String,
        event: String,
        #[serde(default, skip_serializing_if = "is_none")]
        args: Option<BTreeMap<String, Value>>,
    },
}

/// Where a prompt goes. `{ session }`: one agent terminal (its address); `{ subagent }`: a fresh agent of that program in a new terminal tab of the workspace every
/// run, which does not report back; **rundr** `{ notify: true }`: nobody, a notification and a history entry. No `to`: the creating terminal, else the workspace's agent.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Target {
    Session { session: String },
    Subagent { subagent: String },
    Notify { notify: bool },
}

/// `Target`'s input: exactly one of the three keys, nothing else (OpenCode: "Declares a variant field absent, so `{ session, subagent }` fails instead of silently dropping one").
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTarget {
    session: Option<String>,
    subagent: Option<String>,
    notify: Option<bool>,
}

impl<'de> Deserialize<'de> for Target {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Target, D::Error> {
        use serde::de::Error;
        let raw = RawTarget::deserialize(d)?;
        match (raw.session, raw.subagent, raw.notify) {
            (Some(session), None, None) if !session.trim().is_empty() => Ok(Target::Session { session }),
            (None, Some(subagent), None) if !subagent.trim().is_empty() => Ok(Target::Subagent { subagent }),
            (None, None, Some(true)) => Ok(Target::Notify { notify: true }),
            _ => Err(D::Error::custom("a target is exactly one of { session: \"<terminal>\" }, { subagent: \"<agent>\" } or { notify: true }")),
        }
    }
}

/// What an automation does on a trigger.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
    /// Sends `prompt` to the target. An event's data goes in an untrusted block after it; `{field}` names in the text refer to that data.
    Prompt {
        prompt: String,
        #[serde(default, skip_serializing_if = "is_none")]
        to: Option<Target>,
    },
    /// Runs JavaScript with no model: `input = { state, now, runs, args, event?, space }` (also globals); returns nothing or `{ state?, done?, send? }`.
    Code {
        code: String,
        #[serde(default, skip_serializing_if = "is_none")]
        args: Option<Value>,
        /// **rundr**: where the script's `send` goes unless it names a `subagent` itself.
        #[serde(default, skip_serializing_if = "is_none")]
        to: Option<Target>,
    },
    /// A fixed shell command with no model, in the workspace folder. Off unless the Settings switch is on, and approved once by the person.
    Shell { command: String },
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Prompt { .. } => "prompt",
            Action::Code { .. } => "code",
            Action::Shell { .. } => "shell",
        }
    }

    /// The target an action names, if it has one.
    pub fn to(&self) -> Option<&Target> {
        match self {
            Action::Prompt { to, .. } | Action::Code { to, .. } => to.as_ref(),
            Action::Shell { .. } => None,
        }
    }
}

/// What a script may return: nothing, or this. Unknown keys are an error, not stripped (a target a script names that it may not choose must not be dropped silently).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeResult {
    #[serde(default, deserialize_with = "some_null", skip_serializing_if = "is_none")]
    pub state: Option<Value>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub done: Option<bool>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub send: Option<Send>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Send {
    pub prompt: String,
    #[serde(default, skip_serializing_if = "is_none")]
    pub to: Option<SubagentTo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubagentTo {
    pub subagent: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Active,
    Paused,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Fired,
    Late,
    Skipped,
    Disabled,
    Failed,
    Expired,
}

impl Outcome {
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Fired => "fired",
            Outcome::Late => "late",
            Outcome::Skipped => "skipped",
            Outcome::Disabled => "disabled",
            Outcome::Failed => "failed",
            Outcome::Expired => "expired",
        }
    }
}

/// **rundr**: how a prompt is delivered when its moment comes: **Hold for me** (the default) or **Send**. The stored words are the ones older builds wrote (`wait`, `enter`); `hold` and `send` are read too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Mode {
    /// Hold for me: rundr keeps the message until the person sends, edits or discards it; it is shown where they will see it, with Send, Edit and Discard.
    #[default]
    #[serde(rename = "wait", alias = "hold")]
    Hold,
    /// Send: herdr-core delivers the message (`terminal.send`) when the agent is idle, and the agent acts on it without the person.
    #[serde(rename = "enter", alias = "send")]
    Send,
}

/// **rundr**: global (every workspace, each with its own state, cursor, counts and history) or one workspace (OpenCode's way, in `directory`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Workspace,
    All,
}

/// Who made a definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum Source {
    /// The person, in the window.
    User,
    /// One of the automations rundr ships (`defaults`), by its stable key.
    Default { key: String },
    /// Made from the old per-space "Tell the agent" switches.
    Migrated,
    /// An agent through `rundr automation create`, from this terminal.
    Agent { terminal: String, name: String },
}

/// **rundr**: the banner of an automation an agent made: it arrives paused and runs only when the person resumes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Approval {
    pub by: String,
    pub workspace: String,
}

impl Approval {
    /// The line the list shows as its last output until the person resumes it.
    pub fn words(&self) -> String {
        format!("created by {} in {}: review and resume", self.by, self.workspace)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Times {
    pub created: Ms,
    pub updated: Ms,
}

fn default_catch_up() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// An automation as callers describe it (OpenCode's `Automation.CreateInput`): a name, when it runs, what it does, and when it stops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub name: String,
    pub trigger: Trigger,
    pub action: Action,
    /// When it stops for good: an instant, a wall-clock time in `tz`, or "in 8 hours".
    #[serde(default, skip_serializing_if = "is_none")]
    pub expires: Option<String>,
    /// OpenCode's `directory`: where it runs. Defaults to the workspace the caller is in.
    #[serde(default, skip_serializing_if = "is_none")]
    pub directory: Option<String>,
    /// OpenCode's `sessionID`: the terminal that creates it, which is its default recipient.
    #[serde(default, rename = "sessionID", skip_serializing_if = "is_none")]
    pub session_id: Option<String>,
    /// **rundr**: `all` for a global automation.
    #[serde(default, skip_serializing_if = "is_none")]
    pub scope: Option<Scope>,
    /// **rundr**: `wait` (the default) or `enter`.
    #[serde(default, skip_serializing_if = "is_none")]
    pub mode: Option<Mode>,
    /// **rundr**: whether a slot missed while the app was closed runs once at the start (default) or is skipped.
    #[serde(default, skip_serializing_if = "is_none")]
    pub catch_up: Option<bool>,
    /// **rundr**: the automation is done after this many runs.
    #[serde(default, skip_serializing_if = "is_none")]
    pub max_runs: Option<u32>,
    /// **rundr**: after a message went in, wait for the agent's turn to end and record how it ended (`terminal.wait`). No retry: only the fact.
    #[serde(default, skip_serializing_if = "is_none")]
    pub wait_turn: Option<bool>,
    /// **rundr**: a fresh agent (`to: { subagent }`) tells this workspace's agent when it finishes (the core types a note into its parent). Off by default: nothing is sent.
    #[serde(default, skip_serializing_if = "is_none")]
    pub tell_parent: Option<bool>,
}

/// An automation as the definitions file keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub id: String,
    pub name: String,
    pub trigger: Trigger,
    pub action: Action,
    /// As given, a relative time fixed to an instant at creation.
    #[serde(default, skip_serializing_if = "is_none")]
    pub expires: Option<String>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub expires_at: Option<Ms>,
    #[serde(default, skip_serializing_if = "Scope::is_workspace")]
    pub scope: Scope,
    /// The workspace folder of a one-workspace automation; absent for `scope: all`.
    #[serde(default, skip_serializing_if = "is_none")]
    pub directory: Option<String>,
    #[serde(default, rename = "sessionID", skip_serializing_if = "is_none")]
    pub session_id: Option<String>,
    /// The zone `at` and `cron` are read in, fixed at creation.
    pub tz: String,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default = "default_catch_up", skip_serializing_if = "is_true")]
    pub catch_up: bool,
    #[serde(default, skip_serializing_if = "is_none")]
    pub max_runs: Option<u32>,
    /// **rundr**: see [`Request::wait_turn`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub wait_turn: bool,
    /// **rundr**: see [`Request::tell_parent`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub tell_parent: bool,
    /// The status a workspace starts with; a paused definition is paused in every workspace.
    pub status: Status,
    pub source: Source,
    #[serde(default, skip_serializing_if = "is_none")]
    pub approval: Option<Approval>,
    /// The shell command the person approved, exactly. A shell action runs only while its command is this one.
    #[serde(default, skip_serializing_if = "is_none")]
    pub shell_approved: Option<String>,
    pub time: Times,
}

impl Scope {
    fn is_workspace(&self) -> bool {
        *self == Scope::Workspace
    }
}

/// What a workspace changes of a global automation for itself (the global one stays as it is): off, or its own instruction, script, target or mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    pub automation: String,
    pub workspace: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// Replaces the action's prompt or script (the kind must stay the same: a prompt stays a prompt).
    #[serde(default, skip_serializing_if = "is_none")]
    pub action: Option<Action>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub to: Option<Target>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub mode: Option<Mode>,
}

/// The switches of the Settings page that the engine reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// "Run automations": the master switch. Off: nothing runs, nothing is sent, timers wait.
    #[serde(default = "default_true")]
    pub run: bool,
    /// "Catch up missed timers on start": a slot missed while rundr was closed runs once at the start (when its automation also says so); off: it is skipped.
    #[serde(default = "default_true")]
    pub catch_up: bool,
    /// How many runs each workspace's history keeps.
    #[serde(default = "default_history")]
    pub history: usize,
    /// The mode a new automation starts with in the editor. Choosing Send still takes the explicit choice in the editor.
    #[serde(default)]
    pub default_mode: Mode,
    /// Logins whose comment bodies are sent to an agent. Empty by default: otherwise only "comment from <login> on <file>:<line>".
    #[serde(default)]
    pub allowlist: Vec<String>,
    /// "Allow shell actions in automations".
    #[serde(default)]
    pub allow_shell: bool,
    /// "Let agents activate their own automations": prompt and code actions only, never shell, never one that sends.
    #[serde(default)]
    pub agents_activate: bool,
    /// How many tabs started for a fresh agent (`to: { subagent }`) may be open at once in one workspace; past it a run is skipped, with that reason.
    #[serde(default = "default_fresh_tabs")]
    pub fresh_tabs_max: usize,
    /// How many hours a message held for the person (Hold for me) is kept before it expires; it is recorded as expired.
    #[serde(default = "default_held_hours")]
    pub held_hours: u64,
}

fn default_held_hours() -> u64 {
    crate::held::EXPIRES_DEFAULT_HOURS
}

fn default_true() -> bool {
    true
}

/// The tabs a workspace may have open that automations started for a fresh agent, unless the Settings say otherwise.
pub const FRESH_TABS_DEFAULT: usize = 3;

fn default_fresh_tabs() -> usize {
    FRESH_TABS_DEFAULT
}

/// The runs a workspace's history keeps unless the Settings say otherwise.
pub const HISTORY_DEFAULT: usize = 200;

fn default_history() -> usize {
    HISTORY_DEFAULT
}

impl Default for Settings {
    fn default() -> Self {
        Settings { run: true, catch_up: true, history: HISTORY_DEFAULT, default_mode: Mode::Hold, allowlist: Vec::new(), allow_shell: false, agents_activate: false, fresh_tabs_max: FRESH_TABS_DEFAULT, held_hours: crate::held::EXPIRES_DEFAULT_HOURS }
    }
}

/// `automations.json`: the definitions, the per-workspace overrides and the switches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub automations: Vec<Definition>,
    #[serde(default)]
    pub overrides: Vec<Override>,
    /// The defaults that were shipped into this file once (by key): one that was deleted does not come back.
    #[serde(default)]
    pub seeded: Vec<String>,
    /// One-time migrations that ran (`tell`: the old per-space "Tell the agent" switches).
    #[serde(default)]
    pub migrated: Vec<String>,
    /// What rundr last saved of each definition (a hash of its trigger, action, target, mode and scope, by id). A definition that differs, or has none, was changed outside rundr
    /// and is loaded paused until the person resumes it.
    #[serde(default)]
    pub seals: BTreeMap<String, String>,
}

impl Default for File {
    fn default() -> Self {
        File { version: VERSION, settings: Settings::default(), automations: Vec::new(), overrides: Vec::new(), seeded: Vec::new(), migrated: Vec::new(), seals: BTreeMap::new() }
    }
}

/// Why an automation is paused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum Paused {
    /// The person (or the agent that was allowed to) paused it.
    User,
    /// Something stopped it, and the reason is shown: a script that failed three times, an action nobody could take, a missing folder.
    Reason { reason: String },
}

/// An event that waits for an automation to be resumed or delivered: kept, never dropped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Held {
    pub event: Event,
    pub since: Ms,
}

/// What an automation remembers in one workspace. Saved together (state, count, cursor, last output) only after an action was accepted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub status: Status,
    #[serde(default, skip_serializing_if = "is_none")]
    pub paused: Option<Paused>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub next_due_at: Option<Ms>,
    /// A run that could not be settled waits for this time (OpenCode's `retry_at`).
    #[serde(default, skip_serializing_if = "is_none")]
    pub retry_at: Option<Ms>,
    #[serde(default)]
    pub run_count: u64,
    /// Failed runs in a row: the automation pauses at [`crate::run::FAILURES_PAUSE`].
    #[serde(default)]
    pub failures: u32,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_run_at: Option<Ms>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_output: Option<String>,
    #[serde(default, deserialize_with = "some_null", skip_serializing_if = "is_none")]
    pub state: Option<Value>,
    /// The id of the last event handled.
    #[serde(default, skip_serializing_if = "is_none")]
    pub cursor: Option<String>,
    /// The ids handled lately (at most [`crate::run::HANDLED_KEPT`]): an event that comes twice runs once.
    #[serde(default)]
    pub handled: Vec<String>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub held: Option<Held>,
    /// **rundr**: what the request looked like when this automation last listened (`rundr_explain::forge::events::Seen` as JSON): the cursor of a `forge` event watch. A watch that was not
    /// listening (paused, or rundr closed) replays from it on resume or start: what is still true and was not seen is delivered once, marked `replayed`.
    #[serde(default, skip_serializing_if = "is_none")]
    pub watch: Option<Value>,
}

impl Runtime {
    pub fn fresh(status: Status) -> Runtime {
        Runtime {
            status,
            paused: None,
            next_due_at: None,
            retry_at: None,
            run_count: 0,
            failures: 0,
            last_run_at: None,
            last_outcome: None,
            last_output: None,
            state: None,
            cursor: None,
            handled: Vec::new(),
            held: None,
            watch: None,
        }
    }
}

/// `state/<workspace>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub version: u32,
    /// The workspace's key (see [`crate::workspace::Workspace::key`]) and its name when it was last seen.
    pub workspace: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub automations: BTreeMap<String, Runtime>,
    /// Messages held for the person, by terminal (Hold for me): they survive a restart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<Hold>,
    /// **rundr**: the journal. A send or a start that was begun and whose answer is not yet committed, written before the call: an engine that stops between the call and its commit finds these at the
    /// next start and settles each as "may have been sent", never sending it again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inflight: Vec<Flight>,
    /// **rundr**: where the person's queue stands after a message went in, by terminal: the next goes only once the turn it started has ended. Kept beside the journal so that an engine that
    /// restarts between two queued messages does not send both on the same rest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gates: BTreeMap<String, Gate>,
}

/// A message of the person's queue went in on core turn `turn` at `since`: the next one for that terminal waits until that turn has ended, which is the core's record moving to a later turn, or the
/// agent having left rest and come back to it (a program that gives no turns). A message the core did not see start has no such proof, so the wait ends after a fixed time (`engine::holds`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Gate {
    pub turn: u64,
    pub since: Ms,
    pub started: bool,
    /// A look found the agent not at rest since.
    #[serde(default)]
    pub left_rest: bool,
}

/// What a flight is: a message handed to `terminal.send`, or an agent being started for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FlightKind {
    Send,
    Spawn,
}

/// One entry of the journal: what was being done, for which automation, for which event or timer slot, to which terminal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Flight {
    /// The run's ticket in the engine that wrote it (the answer that clears it carries it).
    pub ticket: u64,
    pub automation: String,
    pub kind: FlightKind,
    /// The id of the event the run is for (what is marked handled), or none for a timer's slot.
    #[serde(default, skip_serializing_if = "is_none")]
    pub event: Option<String>,
    /// The timer slot the run is for.
    #[serde(default, skip_serializing_if = "is_none")]
    pub slot: Option<Ms>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub terminal: Option<String>,
    /// The text that was being sent (cut), for the history row.
    #[serde(default)]
    pub text: String,
    pub at: Ms,
}

/// The messages held for one terminal, as saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hold {
    pub terminal: String,
    pub items: Vec<crate::held::Item>,
    /// Why the last send of them failed, while it did (a send that was in flight when rundr closed is a failure that says so).
    #[serde(default, skip_serializing_if = "is_none")]
    pub failed: Option<String>,
}

/// What the core said when a message went in (`terminal.send`'s answer): the status word then, whether the agent started working on it, and the turn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Delivered {
    /// The program's status word when the text went in; none: it never reported, and the core sent anyway.
    #[serde(default, skip_serializing_if = "is_none")]
    pub status: Option<String>,
    /// Whether the agent went `working` within a few seconds; none when it does not report.
    #[serde(default, skip_serializing_if = "is_none")]
    pub started: Option<bool>,
    pub turn: u64,
    /// The text was sent to an agent whose record said `done` (the core has no `if` for it) and the core says it went in on a status that is neither `done` nor `idle`: the agent had turned `working`
    /// (or reported an error) between the look and the send. It was not sent again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub changed: bool,
    /// **rundr**: the call did not come back (the connection to the core was lost while it was made, or the engine stopped between the call and its commit): the text may have gone in. It is never
    /// sent again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub uncertain: bool,
}

impl Delivered {
    /// What the history says of it: "went in when it reported idle; the agent started working (turn 3)".
    pub fn words(&self) -> String {
        if self.uncertain {
            return "may have been sent: the call did not come back, so it is not known whether the text went in. It is not sent again".to_owned();
        }
        let status = self.status.as_deref().map_or("it reports no status".to_owned(), |s| format!("it reported {s}"));
        let started = match self.started {
            Some(true) => "the agent started working",
            Some(false) => "the agent did not start working",
            None => "whether the agent started is not known",
        };
        let changed = if self.changed { " (into a changed state: it was done when rundr looked)" } else { "" };
        format!("went in when {status}{changed}; {started} (turn {})", self.turn)
    }
}

/// How the turn a message started ended (`terminal.wait`): the fact, nothing else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TurnEnd {
    /// False: a check-in, the agent was still working when the wait gave up.
    pub ended: bool,
    /// `status`, `exit`, `timeout`, `not_started`, ...
    pub reason: String,
    pub status: Option<String>,
    pub turn: u64,
}

impl TurnEnd {
    pub fn words(&self) -> String {
        match (self.ended, self.reason.as_str()) {
            (true, "exit") => "its program ended".to_owned(),
            (true, _) => format!("the turn ended: {}", self.status.as_deref().unwrap_or("no status")),
            (false, _) => format!("still {} when the wait gave up ({})", self.status.as_deref().unwrap_or("running"), self.reason),
        }
    }
}

/// One thing an automation did, for `history`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub at: Ms,
    pub automation: String,
    pub name: String,
    pub outcome: Outcome,
    /// The id of the event, or the slot of a timer.
    #[serde(default, skip_serializing_if = "is_none")]
    pub event: Option<String>,
    /// What was sent, to whom, or why nothing was.
    pub output: String,
    /// What was sent or shown, exactly (cut to [`crate::run::HISTORY_TEXT_MAX`]).
    #[serde(default, skip_serializing_if = "is_none")]
    pub sent: Option<String>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub exit: Option<i32>,
    /// The kind of event that made the run (`forge.checks.failed`), or none for a timer's slot.
    #[serde(default, skip_serializing_if = "is_none")]
    pub kind: Option<String>,
    /// The event's data as it was (cut by [`crate::run::HISTORY_DATA_MAX`]): what "last real event" in the Test panel replays.
    #[serde(default, skip_serializing_if = "is_none")]
    pub data: Option<Value>,
    /// The terminal the message was sent to, when one was.
    #[serde(default, skip_serializing_if = "is_none")]
    pub to: Option<String>,
    /// **rundr**: the event was replayed on resume or start (it happened while the automation was not listening and is still true), not seen live.
    #[serde(default, skip_serializing_if = "is_false")]
    pub replayed: bool,
    /// **rundr**: what the core said when the message went in.
    #[serde(default, skip_serializing_if = "is_none")]
    pub delivered: Option<Delivered>,
    /// **rundr**: how the turn the message started ended, when the automation waits for it.
    #[serde(default, skip_serializing_if = "is_none")]
    pub turn_end: Option<TurnEnd>,
    /// **rundr**: a message held for the person (Hold for me), or what the person then did with it (`output` says which).
    #[serde(default, skip_serializing_if = "is_false")]
    pub held: bool,
    /// **rundr**: written by the version before the core did the sending: the message was put in the terminal and left there unsent. Nothing acts on such a row.
    #[serde(default, skip_serializing_if = "is_false")]
    pub previous: bool,
}

/// `history/<workspace>.json`: the last [`Settings::history`] runs, newest last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub version: u32,
    pub workspace: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub runs: Vec<Run>,
}

/// An event of a source: what a script sees as `input.event` (OpenCode: `{ id, timestamp, data }`), with rundr's `kind` (`forge.checks.failed`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Event {
    /// Unique to what happened: the cursor and the dedupe are by it.
    pub id: String,
    pub server: String,
    pub event: String,
    pub time: Ms,
    pub data: Value,
}

impl Event {
    pub fn kind(&self) -> String {
        format!("{}.{}", self.server, self.event)
    }
}

/// An automation as listed for one workspace (OpenCode's `Automation.Info`, times as ISO 8601 in UTC).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: String,
    pub name: String,
    pub directory: String,
    #[serde(default, rename = "sessionID", skip_serializing_if = "is_none")]
    pub session_id: Option<String>,
    pub trigger: Trigger,
    pub tz: String,
    pub action: Action,
    #[serde(default, skip_serializing_if = "is_none")]
    pub expires: Option<String>,
    pub status: Status,
    #[serde(default, skip_serializing_if = "is_none")]
    pub next_due_at: Option<String>,
    pub run_count: u64,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_run_at: Option<String>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub last_output: Option<String>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub state: Option<Value>,
    pub time: InfoTimes,
    /// **rundr**
    pub scope: Scope,
    pub mode: Mode,
    pub workspace: String,
    #[serde(default, skip_serializing_if = "is_none")]
    pub paused: Option<Paused>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub approval: Option<Approval>,
    #[serde(default, skip_serializing_if = "is_none")]
    pub unavailable: Option<String>,
    /// **rundr**: while a message waits for its moment (the person typed a moment ago, the terminal's machine is not connected, a minute has not passed): why, in the engine's words.
    #[serde(default, skip_serializing_if = "is_none")]
    pub waiting: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InfoTimes {
    pub created: String,
    pub updated: String,
}

/// An id for a new automation: `aut_` and a sortable, unique tail.
pub fn new_id(now: Ms) -> String {
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let mut hash = Sha256::new();
    hash.update(now.to_le_bytes());
    hash.update(n.to_le_bytes());
    hash.update(std::process::id().to_le_bytes());
    hash.update(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0).to_le_bytes());
    let tail: String = hash.finalize().iter().take(5).map(|b| format!("{b:02x}")).collect();
    format!("aut_{:011x}{tail}", now.max(0))
}

/// `ms` as ISO 8601 in UTC.
pub fn iso(ms: Ms) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.to_string()).unwrap_or_else(|_| ms.to_string())
}

/// An ISO 8601 time as [`iso`] writes it, back to milliseconds.
pub fn parse_iso(text: &str) -> Option<Ms> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_millisecond())
}
