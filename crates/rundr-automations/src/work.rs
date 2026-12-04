//! What a worker thread does for a run ([`crate::run::Effect::Prepare`]): fetch the context a prompt names, read-only and capped, and render it; or run the confined script. It needs no
//! window and no engine: a [`Context`] (the app's seam for forge, git and agent reads) and a [`crate::run::Begin`] give a [`crate::run::Prepared`] or the reason there is none.

use std::rc::Rc;

use serde_json::Value;

use crate::model::{Action, Event, Target};
use crate::prompt::{self, Fetched, LOG_TAIL_CHARS, LOG_TAIL_LINES, PROMPT_MAX};
use crate::run::{Begin, Fail, Outgoing, Prepared, Starter};
use crate::script::{self, Failure, Input, LIMITS, Space};
use crate::text::clean_block;

/// What a run may read, all read-only. Each call blocks (a forge call can take seconds): they run on the worker.
pub trait Context: Asks {
    /// The failing job's log, the last `lines` lines at most. `job`: its name, else the event's first failing job.
    fn log_tail(&self, event: Option<&Event>, job: Option<&str>, lines: usize) -> Result<String, String>;
    /// The thread of the event's comment, as [`crate::sources::forge::thread_view`] makes it (bodies only of allowlisted logins).
    fn thread(&self, event: Option<&Event>) -> Result<Value, String>;
    /// The source of the Changes view that shows what the agent changed, and the names of the files changed since the agent last stopped.
    fn changed(&self) -> Result<(String, Vec<String>), String>;
    /// `{ number, title, state, review, checks }` of the workspace's request.
    fn request(&self) -> Result<Value, String>;
    /// `{ branch, head, ahead, behind, dirty, target, behindTarget }`.
    fn git_status(&self) -> Result<Value, String>;
    /// `{ status, since }` of the workspace's agent.
    fn agent_state(&self) -> Result<Value, String>;
}

/// Where a script's questions go (`ui.pick`, `ui.input`): a context that has no one to ask says so.
pub trait Asks {
    /// Asks the person a question and waits for the answer: its value (`null`: cancelled), or why there is none. Blocks, for as long as the question may wait.
    fn ask(&self, prompt: crate::asking::Prompt) -> Result<Value, String> {
        let _ = prompt;
        Err("this run has no one to ask".to_owned())
    }
}

/// Why a script that was not started by a person may not ask one.
pub fn unattended(kind: &str, by: Starter) -> String {
    let who = match by {
        Starter::Cli => "the command line, which is not known to be a person",
        _ => "its trigger (a timer or an event), and nobody is there",
    };
    format!("ui.{kind} asks a person, and this run was started by {who}: an automation that runs by itself never opens a question. Run it from the palette or with Run now.")
}

fn failed(error: String, what: &str) -> String {
    format!("(could not read {what}: {})", crate::text::clean(&error, 200))
}

/// Prepares one run. `space`: what a script is told of the workspace. `now`: the time of this run.
pub fn prepare(begin: &Begin, space: Space, ctx: Rc<dyn Context>, now: i64) -> Result<Prepared, Fail> {
    match &begin.action {
        Action::Prompt { prompt: template, .. } => {
            // A timer has no event and no data: its prompt is sent as written (OpenCode: the prompt is the message), cleaned like any text that is typed.
            let Some(event) = begin.event.clone() else {
                // A field has nothing to be filled from here: a prompt that names one is not sent as it stands.
                if let Some(words) = prompt::unfilled(template, None, &Fetched::default()) {
                    return Err(Fail::Failed { words });
                }
                let text = clean_block(template, PROMPT_MAX, false);
                return Ok(Prepared { send: Some(Outgoing { text, clause: None, subagent: None }), state: None, done: false, logs: None });
            };
            let needs = prompt::needs(template);
            let mut fetched = Fetched::default();
            if needs.log_tail {
                fetched.log_tail = Some(ctx.log_tail(Some(&event), None, LOG_TAIL_LINES).unwrap_or_else(|e| failed(e, "the job's log")));
            }
            if needs.thread {
                fetched.thread = ctx.thread(Some(&event)).ok();
            }
            if needs.changed {
                match ctx.changed() {
                    Ok((source, files)) => {
                        fetched.since_source = Some(source);
                        fetched.files = Some(files);
                    }
                    Err(e) => fetched.since_source = Some(failed(e, "what changed")),
                }
            }
            // A field the event has no value for, an empty pair of braces, a word that is not a field: the run fails with the reason, and nothing is sent with a placeholder in it.
            if let Some(words) = prompt::unfilled(template, Some(&event), &fetched) {
                return Err(Fail::Failed { words });
            }
            if matches!(begin.to, Some(Target::Notify { .. })) {
                // A notification is not an instruction to an agent: it says the plain, cleaned words, with no data block.
                return Ok(Prepared { send: Some(Outgoing { text: prompt::render_notice(template, &event, &fetched), clause: None, subagent: None }), state: None, done: false, logs: None });
            }
            let text = prompt::render(template, &event, &fetched).map_err(|s| Fail::Skip { words: s.0 })?;
            let clause = prompt::names(template).iter().any(|n| n == "clause").then(|| {
                let reference = event.data.get("request").and_then(Value::as_str).unwrap_or("").to_owned();
                let clause = event.data.get("clause").and_then(Value::as_str).unwrap_or("").to_owned();
                (reference, clause)
            });
            Ok(Prepared { send: Some(Outgoing { text, clause: clause.filter(|(r, c)| !r.is_empty() && !c.is_empty()), subagent: None }), state: None, done: false, logs: None })
        }
        Action::Code { code, args, .. } => {
            let seed = begin.event.as_ref().map(|e| e.id.clone()).unwrap_or_else(|| format!("{}/{}", begin.id, begin.runs));
            let input = Input { state: begin.state.clone().unwrap_or(Value::Null), now, runs: begin.runs, args: args.clone().unwrap_or(Value::Null), event: begin.event.clone(), space, seed };
            let event = begin.event.clone();
            let by = begin.by;
            let tool: script::ToolFn = {
                let ctx = ctx.clone();
                Rc::new(move |ns: &str, name: &str, a: Value| match (ns, name) {
                    ("ui", kind @ ("pick" | "input")) if by != Starter::Person => Err(unattended(kind, by)),
                    ("ui", kind @ ("pick" | "input")) => ctx.ask(crate::asking::Prompt::from_args(kind, &a)?),
                    ("forge", "job_log") => {
                        let lines = a.get("lines").and_then(Value::as_u64).map_or(LOG_TAIL_LINES, |n| (n as usize).clamp(1, 200));
                        let job = a.get("job").and_then(Value::as_str);
                        ctx.log_tail(event.as_ref(), job, lines).map(|t| Value::String(clean_block(&t, LOG_TAIL_CHARS * 2, true)))
                    }
                    ("forge", "request") => ctx.request(),
                    ("forge", "thread") => ctx.thread(event.as_ref()),
                    ("git", "status") => ctx.git_status(),
                    ("agent", "state") => ctx.agent_state(),
                    _ => Err(format!("tools.{ns}.{name} does not exist")),
                })
            };
            match script::run(code, &input, tool, &LIMITS) {
                Ok(ran) => {
                    let (state, done, send) = match ran.result {
                        Some(r) => (r.state, r.done.unwrap_or(false), r.send),
                        None => (None, false, None),
                    };
                    let send = match send {
                        Some(s) => {
                            let text = clean_block(&s.prompt, PROMPT_MAX, false);
                            if s.prompt.len() > PROMPT_MAX {
                                return Err(Fail::Failed { words: Failure::Malformed { message: "send.prompt is larger than 32 KiB".into(), logs: ran.logs.clone() }.words() });
                            }
                            Some(Outgoing { text, clause: None, subagent: s.to.map(|t| t.subagent) })
                        }
                        None => None,
                    };
                    Ok(Prepared { send, state, done, logs: ran.logs })
                }
                Err(f) => Err(Fail::Failed { words: f.words() }),
            }
        }
        Action::Shell { .. } => Err(Fail::Failed { words: "a shell action has nothing to prepare".into() }),
    }
}
