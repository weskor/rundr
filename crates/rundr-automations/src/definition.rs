//! Making a definition from a request (OpenCode's `Automation.create`, without a server): validating the trigger, the action and the words of both, fixing a relative time, choosing the status
//! it starts with. Used by the window, the CLI and the defaults, so one set of rules says what a valid automation is.

use std::collections::BTreeMap;

use crate::events;
use crate::model::{Action, Approval, Definition, Mode, Ms, Override, Request, Scope, Settings, Source, Status, Target, Times, Trigger, new_id};
use crate::prompt;
use crate::script;
use crate::timer;

/// Why a definition that was changed outside rundr is paused (the definitions file was edited by hand, or an automation was put into it without rundr).
pub const OUTSIDE: &str = "changed outside rundr: review and resume";

/// What rundr last saved of a definition, as a hash: its trigger, action (the instruction, script or command, and the target), mode, scope and folder. The name, the expiry and the counts are not in it:
/// a change to them cannot make an agent do something else.
pub fn seal(def: &Definition) -> String {
    use sha2::{Digest, Sha256};
    let mut parts = serde_json::json!({ "trigger": def.trigger, "action": def.action, "mode": def.mode, "scope": def.scope, "directory": def.directory });
    // What the core does for a fresh agent and after a send is part of what the automation does; left out while off, so every seal made before they existed still holds.
    for (key, on) in [("waitTurn", def.wait_turn), ("tellParent", def.tell_parent)] {
        if on {
            parts[key] = serde_json::json!(true);
        }
    }
    let hash = Sha256::digest(crate::text::canonical(&parts).as_bytes());
    hash.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// The key of a workspace's override in [`crate::model::File::seals`].
pub fn override_key(ov: &Override) -> String {
    format!("override/{}@{}", ov.automation, ov.workspace)
}

/// What rundr last saved of an override: the instruction or script, the target and the mode it puts in place of the global ones (switching it off changes nothing an agent does, so it is not in it).
pub fn override_seal(ov: &Override) -> String {
    use sha2::{Digest, Sha256};
    let parts = serde_json::json!({ "action": ov.action, "to": ov.to, "mode": ov.mode });
    let hash = Sha256::digest(crate::text::canonical(&parts).as_bytes());
    hash.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// The definitions of `file` that are not what rundr last saved: changed by hand, or put in by something that is not rundr (a definition or an override with no seal, or a different one).
pub fn flagged_in(file: &crate::model::File) -> std::collections::BTreeSet<String> {
    let mut flagged = std::collections::BTreeSet::new();
    for def in &file.automations {
        if file.seals.get(&def.id) != Some(&seal(def)) {
            flagged.insert(def.id.clone());
        }
    }
    for ov in &file.overrides {
        if file.seals.get(&override_key(ov)) != Some(&override_seal(ov)) {
            flagged.insert(ov.automation.clone());
        }
    }
    flagged
}

/// What a listing says of a definition that waits because it was changed outside rundr.
pub fn mark_outside(info: &mut crate::model::Info) {
    info.status = Status::Paused;
    info.paused = Some(crate::model::Paused::Reason { reason: OUTSIDE.to_owned() });
    info.last_output = Some(OUTSIDE.to_owned());
}

/// The prompt of an action, or the script, as the words a list shows.
pub fn action_words(action: &Action) -> String {
    let clip = |t: &str| {
        let t = t.trim();
        if t.chars().count() > 80 { format!("{}\u{2026}", t.chars().take(79).collect::<String>()) } else { t.to_owned() }
    };
    match action {
        Action::Prompt { prompt, to } => format!("prompt {}: {:?}", to_words(to.as_ref()), clip(prompt)),
        Action::Code { code, .. } => format!("code: {:?}", clip(code.lines().find(|l| !l.trim().is_empty()).unwrap_or(""))),
        Action::Shell { command } => format!("shell: {:?}", clip(command)),
    }
}

pub fn to_words(to: Option<&Target>) -> String {
    match to {
        None => "the creating terminal".to_owned(),
        Some(Target::Session { session }) => format!("terminal {session}"),
        Some(Target::Subagent { subagent }) => format!("a new {subagent} agent in a new tab"),
        Some(Target::Notify { .. }) => "a notification".to_owned(),
    }
}

pub fn trigger_words(trigger: &Trigger) -> String {
    match trigger {
        Trigger::At { at, .. } => format!("at {at}"),
        Trigger::Every { every, .. } => format!("every {every}"),
        Trigger::Cron { cron, .. } => format!("cron \"{cron}\""),
        Trigger::Event { server, event, .. } => format!("on {server} {event}"),
        Trigger::Manual => "when you run it".to_owned(),
    }
}

/// Checks everything about a request that does not depend on a clock or a workspace: the words of the trigger, the action's parts, the prompt's fields, the script's tools and syntax.
pub fn validate(request: &Request) -> Result<(), String> {
    if request.name.trim().is_empty() {
        return Err("A name is needed: a short label shown in lists".into());
    }
    if let Trigger::Event { server, event, args } = &request.trigger {
        events::check(server, event, args.as_ref())?;
    }
    match &request.action {
        Action::Prompt { prompt: text, to } => {
            if text.trim().is_empty() {
                return Err("The prompt is empty".into());
            }
            check_to(to.as_ref())?;
            check_fields(text, &request.trigger)?;
        }
        Action::Code { code, to, .. } => {
            if code.trim().is_empty() {
                return Err("The code is empty".into());
            }
            check_to(to.as_ref())?;
            script::check(code)?;
        }
        Action::Shell { command } => {
            if command.trim().is_empty() {
                return Err("The command is empty".into());
            }
        }
    }
    Ok(())
}

fn check_to(to: Option<&Target>) -> Result<(), String> {
    match to {
        Some(Target::Subagent { subagent }) if subagent.contains(char::is_whitespace) => Err(format!("{subagent:?} is not the name of an agent program")),
        _ => Ok(()),
    }
}

/// A pair of braces in a prompt that is shaped like a field (`{}`, `{login}`, `{Login}`) is a field: an empty pair or a word that is not one is an error, with the fields offered, and nothing with a
/// placeholder in it is ever sent. Fields that need an event need an event trigger, and a field must be one the trigger's source has (`{job}` is not in an agent's event).
fn check_fields(text: &str, trigger: &Trigger) -> Result<(), String> {
    let is_event = matches!(trigger, Trigger::Event { .. });
    if let Some(problem) = prompt::brace_problems(text) {
        return Err(problem);
    }
    for name in prompt::names(text) {
        if !is_event {
            // Timers have no event data; a field would stay empty.
            return Err(format!("{{{name}}} needs an event trigger: a timer has no event data"));
        }
        let valid = prompt::fields_for(trigger);
        if !valid.iter().any(|(n, _)| *n == name) {
            return Err(format!("{{{name}}} is not in this trigger's events: its fields are {}", valid.iter().map(|(n, _)| format!("{{{n}}}")).collect::<Vec<_>>().join(", ")));
        }
    }
    Ok(())
}

/// Who is creating, and where.
pub struct Maker<'a> {
    pub source: Source,
    /// The workspace the caller is in (its folder), for a request with no `directory`.
    pub directory: Option<&'a str>,
    pub workspace_name: &'a str,
    pub default_tz: Option<&'a str>,
    pub now: Ms,
}

/// The definition for `request`. An automation an agent makes arrives paused, with the approval banner, unless the Settings let agents activate their own and it is a prompt or code action
/// that does not press Enter; a shell action is never active from an agent or the CLI. The person's own start active, except where `paused` is asked for.
pub fn make(request: Request, maker: &Maker<'_>, settings: &Settings, paused: bool) -> Result<Definition, String> {
    validate(&request)?;
    let code = matches!(request.action, Action::Code { .. });
    let catch_up = request.catch_up.unwrap_or(true);
    let made = timer::make(&request.trigger, request.expires.as_deref(), code, catch_up, maker.default_tz, maker.now)?;
    let scope = request.scope.unwrap_or_default();
    let directory = match scope {
        Scope::All => None,
        Scope::Workspace => Some(request.directory.clone().or_else(|| maker.directory.map(str::to_owned)).ok_or_else(|| "A directory is needed: the workspace folder it runs in".to_owned())?),
    };
    if let Some(d) = &directory
        && !(d.starts_with('/') || d.chars().nth(1) == Some(':'))
    {
        return Err(format!("Directory must be an absolute path: {d}"));
    }
    let mode = request.mode.unwrap_or(Mode::Hold);
    let from_agent = matches!(maker.source, Source::Agent { .. });
    let may_activate = settings.agents_activate && !matches!(request.action, Action::Shell { .. }) && mode != Mode::Send;
    let status = if paused || (from_agent && !may_activate) { Status::Paused } else { Status::Active };
    let approval = (from_agent && status == Status::Paused).then(|| Approval {
        by: match &maker.source {
            Source::Agent { name, terminal } if !name.is_empty() => format!("{name} ({terminal})"),
            Source::Agent { terminal, .. } => format!("an agent in terminal {terminal}"),
            _ => String::new(),
        },
        workspace: maker.workspace_name.to_owned(),
    });
    Ok(Definition {
        id: new_id(maker.now),
        name: request.name.trim().to_owned(),
        trigger: made.trigger,
        action: request.action,
        expires: request.expires,
        expires_at: made.expires_at,
        scope,
        directory,
        session_id: request.session_id.or_else(|| if let Source::Agent { terminal, .. } = &maker.source { Some(terminal.clone()) } else { None }),
        tz: made.tz,
        mode,
        catch_up,
        max_runs: request.max_runs,
        wait_turn: request.wait_turn.unwrap_or(false),
        tell_parent: request.tell_parent.unwrap_or(false),
        status,
        source: maker.source.clone(),
        approval,
        shell_approved: None,
        time: Times { created: maker.now, updated: maker.now },
    })
}

/// A map of the arguments of an event trigger, for the defaults.
pub fn args(pairs: &[(&str, serde_json::Value)]) -> Option<BTreeMap<String, serde_json::Value>> {
    if pairs.is_empty() { None } else { Some(pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()) }
}
