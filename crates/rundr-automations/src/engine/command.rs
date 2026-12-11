//! The commands a window, the command line and an agent give the engine, as data: one enum, one answer, whether the engine runs them in its own loop (it is up: they arrive on its socket,
//! [`crate::ipc`]) or a short-lived writer engine runs them over the store (it is not up: the store is the truth and the engine picks the change up when it starts).
//!
//! Every command reloads the definitions file first (what another process wrote is never overwritten), then does what the person asked and answers at once. What the change sets going (a run, a send, a
//! timer) is the [`Output`]s that come back with the answer: the host carries them out.

use serde::{Deserialize, Serialize};

use super::{Created, Engine, HeldAction, Input, Output, Tell};
use crate::model::{Definition, Event, Ms, Override, Request, Settings, Source};
use crate::workspace::Workspace;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// A new automation. `directory`/`workspace_name`: the workspace the caller is in. A person's start active unless `paused`; an agent's arrive paused.
    Create { request: Request, source: Source, directory: Option<String>, workspace_name: String, paused: bool },
    Update { id: String, request: Request, source: Source, workspace_name: String },
    Duplicate { id: String },
    Delete { id: String },
    /// `workspace`: only in that workspace; none: the definition (every workspace).
    Pause { id: String, workspace: Option<String> },
    Resume { id: String, workspace: Option<String> },
    /// The exact command of a shell action is approved: only a person in the window ever sends this.
    ApproveShell { id: String },
    SetOverride { ov: Override },
    ApplySettings { settings: Settings },
    RestoreDefaults,
    /// Run it now, for real, on a sample event. Needs an engine that runs.
    RunNow { id: String, workspace: String, event: Option<Event> },
    /// Ask for a waiting message now (a message waiting for its minute goes at the next look). Needs an engine that runs.
    DeliverNow { workspace: String },
    SkipWaiting { id: String, workspace: String },
    ForgetWorkspace { workspace: String },
    /// What the person did with a held message. Needs an engine that runs.
    Held { workspace: String, terminal: String, action: HeldAction },
    /// The person queues a message for a terminal: it goes by itself when the agent is idle, one at a time, in order. Needs an engine that runs.
    Queue { workspace: String, terminal: String, text: String, origin: crate::held::Origin, record: Option<String> },
    /// An automation listens again from its cursor: what it missed and is still true is delivered once.
    Replay { id: String },
    /// Read the store again (something wrote a file the engine does not watch).
    Refresh,
    /// A person answers a question a script asked (`ui.pick`, `ui.input`): `value` is the id of the choice (a list of them for a pick of several) or the text; none: Esc, the script gets `null`. The first answer
    /// wins. Needs an engine that runs, and the window's session: the command line cannot answer for a person.
    Answer { prompt: String, value: Option<serde_json::Value> },
    /// The person answers what a terminal shows in the Agent panel (docs/agent-panel.md): the showing numbered `seq` of `terminal`. Checked against the spec it answers; one that was replaced or answered
    /// already is refused. Needs an engine that runs (it keeps what is shown), and the window's session: the command line cannot answer for a person.
    ShowAnswer { terminal: String, seq: u64, answer: rundr_show::Answer },
    /// What a terminal shows in the Agent panel is taken away (the panel's close). Needs an engine that runs.
    ShowClear { terminal: String },
    /// The person is at the keyboard in a workspace (what `awayFor` reads).
    Present { workspace: String },
    /// Carry the old per-space "Tell the agent" switches over, once.
    MigrateTell { tells: Vec<Tell> },
}

/// Who is asking: the window's page (the person), or the command line (a person's shell, or an agent in a terminal: `rundr automation …`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Window,
    Cli,
}

impl Command {
    /// Whether the command can only be done by an engine that runs: it needs a core, a terminal or a run in flight.
    pub fn needs_engine(&self) -> bool {
        matches!(self, Command::RunNow { .. } | Command::DeliverNow { .. } | Command::SkipWaiting { .. } | Command::Held { .. } | Command::Queue { .. } | Command::Replay { .. } | Command::Present { .. } | Command::Answer { .. } | Command::ShowAnswer { .. } | Command::ShowClear { .. })
    }

    /// Whether a window must carry a session to give it ([`crate::ipc::authorise`]): everything the command line cannot do, but what only tells the engine something harmless (the person is here, a
    /// re-read) and what the command line does too.
    pub fn needs_token(&self) -> bool {
        (!self.allowed_by_cli() && !matches!(self, Command::Present { .. })) || matches!(self, Command::Resume { .. })
    }

    /// Whether the command starts an automation working (the command line shows what it will do and needs `--yes` when it has no terminal).
    pub fn activates(&self) -> bool {
        matches!(self, Command::Resume { .. } | Command::RunNow { .. })
    }

    /// What the command line may ask: create (an agent's automation arrives paused), pause, resume (not what waits for the person's review), delete, a re-read, and to take away what its own terminal
    /// shows in the Agent panel (`rundr show --clear`). Everything else is the window's page: approving a shell command, a person's own creation, Settings, overrides, running one, sending a held
    /// message, answering what an agent shows.
    pub fn allowed_by_cli(&self) -> bool {
        matches!(self, Command::Create { source: Source::Agent { .. }, .. } | Command::Pause { .. } | Command::Resume { .. } | Command::Delete { .. } | Command::Refresh | Command::ShowClear { .. })
    }
}

/// What a command answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    Done,
    /// The definition a create, an update or a duplicate made.
    Created { definition: Box<Definition> },
    /// What the board answered to a write that made something (a post, a reply, a task): the done list keeps it so a retry is answered with it ([`crate::ipc::Ask::Board`]).
    Board { answer: Box<rundr_board::Reply> },
    /// The number of the showing a show made ([`crate::ipc::Ask::Show`]): the done list keeps it so a retry is answered with it.
    Shown { seq: u64 },
    /// What a terminal's content says to `rundr show --wait` ([`crate::ipc::Ask::ShowWait`]).
    Waiting { wait: rundr_show::Wait },
}

impl Engine {
    /// Does what `command` says at `now`. The answer, and what the change sets going.
    pub fn command(&mut self, by: By, command: Command, now: Ms) -> Result<(Reply, Vec<Output>), String> {
        if by == By::Cli {
            // `rundr automation run`: only an automation a person set to "When I run it" (and activated), and it is shown what it does first ([`Command::activates`]).
            let manual_run = matches!(&command, Command::RunNow { id, .. } if self.definition(id).is_some_and(|d| d.trigger == crate::model::Trigger::Manual));
            if !command.allowed_by_cli() && !manual_run {
                return Err("that is the Automations page's to do in rundr's window: the command line only creates (paused), pauses, resumes, deletes and lists".to_owned());
            }
            if let Command::Resume { id, .. } = &command {
                self.reload_if_changed();
                if let Some(why) = self.resume_refusal_for_cli(id) {
                    return Err(why);
                }
            }
        }
        let created = |c: Created| (Reply::Created { definition: Box::new(c.definition) }, c.outputs);
        let done = |outs: Vec<Output>| (Reply::Done, outs);
        Ok(match command {
            Command::Create { request, source, directory, workspace_name, paused } => created(self.create(request, source, directory.as_deref(), &workspace_name, paused, now)?),
            Command::Update { id, request, source, workspace_name } => created(self.update(&id, request, source, &workspace_name, now)?),
            Command::Duplicate { id } => created(self.duplicate(&id, now)?),
            Command::Delete { id } => done(self.delete(&id, now)?),
            Command::Pause { id, workspace } => done(self.pause(&id, workspace.as_deref(), now)?),
            Command::Resume { id, workspace } => done(self.resume(&id, workspace.as_deref(), now)?),
            Command::ApproveShell { id } => {
                self.approve_shell(&id, now)?;
                done(Vec::new())
            }
            Command::SetOverride { ov } => done(self.set_override(ov, now)?),
            Command::ApplySettings { settings } => done(self.apply_settings(settings, now)?),
            Command::RestoreDefaults => done(self.restore_defaults(now)?),
            Command::RunNow { id, workspace, event } => done(self.run_now(by, &id, &workspace, event, now)?),
            Command::Answer { prompt, value } => done(self.answer_prompt(&prompt, value, now)?),
            Command::ShowAnswer { terminal, seq, answer } => {
                self.show.answer(&terminal, seq, answer).map_err(|why| why.words())?;
                done(Vec::new())
            }
            Command::ShowClear { terminal } => {
                self.show.clear(&terminal);
                done(Vec::new())
            }
            Command::DeliverNow { workspace } => done(self.deliver_now(&workspace, now)),
            Command::SkipWaiting { id, workspace } => done(self.skip_waiting(&id, &workspace, now)?),
            Command::ForgetWorkspace { workspace } => done(self.forget_workspace(&workspace, now)?),
            Command::Held { workspace, terminal, action } if self.editing_refusal(&workspace, &terminal, &action).is_some() => return Err(self.editing_refusal(&workspace, &terminal, &action).unwrap_or_default().to_owned()),
            Command::Held { workspace, terminal, action } if action.asked().is_some_and(|asked| !self.held_is(&workspace, &terminal, asked)) => return Err(action.changed_words().to_owned()),
            Command::Held { workspace, terminal, action } => done(self.handle(Input::Held { workspace, terminal, now, action })),
            Command::Queue { workspace, terminal, text, origin, record } => done(self.handle(Input::Queue { workspace, terminal, now, text, origin, record })),
            Command::Replay { id } => {
                self.reload_if_changed();
                let mut out = Vec::new();
                self.replay_all(&id, now, &mut out);
                done(out)
            }
            Command::Refresh => done(self.refresh(now)),
            Command::Present { workspace } => done(self.handle(Input::Present { workspace, now })),
            Command::MigrateTell { tells } => done(self.migrate_tell(&tells, now)?),
        })
    }

    /// [`Engine::command`] once for the request id `request` ([`crate::once`]): a command whose id was done before is answered with the first answer and nothing is done again; one that makes, types or runs
    /// something is written down as begun before it is done and as done after (a retry of one that was begun and never finished is answered "it may have been made / sent" and does nothing); one that was
    /// refused is forgotten. No id: the command is done as it is (the engine's own, a reader's).
    pub fn command_once(&mut self, by: By, command: Command, request: Option<&str>, now: Ms) -> Result<(Reply, Vec<Output>), String> {
        use crate::once::{Class, Table, Verdict, class};
        let Some(id) = request.filter(|r| !r.is_empty()).filter(|_| !self.reader) else { return self.command(by, command, now) };
        let dir = crate::lease::dir_of(self.store.root());
        let class = class(&command);
        let table = self.once.get_or_insert_with(|| Table::read(&dir));
        table.prune(now);
        match table.check(id, class) {
            Verdict::Replay(reply) => return Ok((reply, Vec::new())),
            Verdict::Refuse(why) => return Err(why.to_owned()),
            Verdict::Run => {}
        }
        if class != Class::Repeat {
            table.begin(id, now);
            table.write(&dir).map_err(|e| format!("the request could not be written down, so nothing was done: {e}"))?;
        }
        let result = self.command(by, command, now);
        let table = self.once.get_or_insert_with(|| Table::read(&dir));
        match &result {
            Ok((reply, _)) => table.finish(id, reply, now),
            Err(_) => table.forget(id),
        }
        // A write that fails here leaves what was written before (a begun id: a retry is answered "may have been"); a command that is repeatable is simply done again.
        let _ = table.write(&dir);
        result
    }

    /// The workspaces a command line or a window gives a writer engine that is not the running one (what a per-workspace pause or a held message needs to find): each as the engine knows it.
    pub fn with_workspaces(&mut self, list: Vec<Workspace>, now: Ms) {
        let _ = self.handle(Input::Workspaces { now, list });
    }
}
