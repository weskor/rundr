//! The editor's draft: everything the form holds for one automation, as the person is editing it, and what it makes of it: a [`Request`] (the shape of OpenCode's `Automation.create`, so
//! one set of rules, `rundr_automations::definition::validate`, says what is valid), or the list of what is wrong with each field. Pure: no window, no engine, so a table test reads it.
//!
//! The simple conditions are the builder of `rundr_automations::conditions`: ticking some **generates the script** (`conditions::script`), there is one mechanism. A script written by
//! hand is the person's; the builder never rewrites it.

use std::collections::BTreeMap;

use rundr_automations::conditions::{self, Condition};
use rundr_automations::events::{self, CATALOGUE};
use rundr_automations::model::{Action, Definition, Event, Mode, Ms, Request, Scope, Target, Trigger};
use rundr_automations::prompt;
use rundr_automations::timer;
use rune::TextEdit;
use serde_json::{Value, json};

use super::words;
use rundr_ui::when;

/// The five families of triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Event,
    At,
    Every,
    Cron,
    /// "When I run it": never by itself.
    Manual,
}

/// What the automation does: sends a message (an instruction, with simple conditions if ticked), runs a script, or runs a shell command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Message,
    Script,
    Shell,
}

/// Where a message goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Where {
    /// The workspace's agent terminal that already runs.
    Existing,
    /// One agent terminal by address (an automation an agent made names the terminal it was made in).
    Session(String),
    /// A fresh agent of this program in a new tab, each run.
    Fresh(String),
    /// A notification, no agent.
    Notify,
}

/// A review's state, for the "someone reviews" event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Any,
    Approved,
    ChangesRequested,
}

/// The fields of the form that a problem is about, so the view puts it under the right one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Scope,
    Trigger,
    Timer,
    Conditions,
    Instruction,
    Script,
    Args,
    Shell,
    Target,
    Expires,
    Mode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub field: Field,
    pub text: String,
}

/// The six simple conditions, each ticked or not with the text it takes.
#[derive(Clone, Debug)]
pub struct Conds {
    pub job: (bool, TextEdit),
    pub author_in: (bool, TextEdit),
    pub author_not_in: (bool, TextEdit),
    pub label: (bool, TextEdit),
    pub away: (bool, TextEdit),
    pub per_hour: (bool, TextEdit),
}

impl Default for Conds {
    fn default() -> Self {
        let edit = |t: &str| (false, TextEdit::new(t));
        Conds { job: edit(""), author_in: edit(""), author_not_in: edit(""), label: edit(""), away: edit("10"), per_hour: edit("1") }
    }
}

impl Conds {
    pub fn any(&self) -> bool {
        self.job.0 || self.author_in.0 || self.author_not_in.0 || self.label.0 || self.away.0 || self.per_hour.0
    }

    fn list(text: &str) -> Vec<String> {
        text.split([',', ' ', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
    }

    /// The ticked conditions as the builder takes them, or what is wrong with one.
    pub fn conditions(&self) -> Result<Vec<Condition>, String> {
        let mut out = Vec::new();
        if self.job.0 {
            let pattern = self.job.1.text.trim();
            if pattern.is_empty() {
                return Err("Say which job names count: a part of the name".to_owned());
            }
            out.push(Condition::JobMatches { pattern: pattern.to_owned() });
        }
        if self.author_in.0 {
            let logins = Self::list(&self.author_in.1.text);
            if logins.is_empty() {
                return Err("Name at least one login for \u{201c}only these authors\u{201d}".to_owned());
            }
            out.push(Condition::AuthorIn { logins });
        }
        if self.author_not_in.0 {
            let logins = Self::list(&self.author_not_in.1.text);
            if logins.is_empty() {
                return Err("Name at least one login for \u{201c}not these authors\u{201d}".to_owned());
            }
            out.push(Condition::AuthorNotIn { logins });
        }
        if self.label.0 {
            let label = self.label.1.text.trim();
            if label.is_empty() {
                return Err("Say which label the request must have".to_owned());
            }
            out.push(Condition::LabelPresent { label: label.to_owned() });
        }
        if self.away.0 {
            let minutes = whole(&self.away.1.text).ok_or("Away for: a whole number of minutes")?;
            out.push(Condition::AwayFor { minutes: minutes as u32 });
        }
        if self.per_hour.0 {
            let runs = whole(&self.per_hour.1.text).ok_or("At most per hour: a whole number")?;
            out.push(Condition::AtMostPerHour { runs: runs as u32 });
        }
        Ok(out)
    }
}

fn whole(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok().filter(|n| *n > 0 && *n <= 100_000)
}

/// What the form holds.
#[derive(Clone, Debug)]
pub struct Draft {
    /// The automation being edited; none for a new one.
    pub id: Option<String>,
    pub name: TextEdit,
    pub scope: Scope,
    /// A one-workspace automation's folder.
    pub directory: Option<String>,
    pub family: Family,
    /// The kinds of event ticked, `forge.checks.failed`.
    pub kinds: Vec<String>,
    pub review: Review,
    pub idle_minutes: TextEdit,
    pub behind_by: TextEdit,
    pub at: TextEdit,
    pub every: TextEdit,
    pub cron: TextEdit,
    pub tz: TextEdit,
    pub catch_up: bool,
    pub kind: Kind,
    pub instruction: TextEdit,
    pub conds: Conds,
    pub script: TextEdit,
    pub args: TextEdit,
    pub shell: TextEdit,
    /// The person ticked "I approve this exact command" in this session.
    pub shell_approved: bool,
    /// The command the definition was approved for, as it was loaded.
    pub shell_was: Option<String>,
    pub to: Where,
    pub mode: Mode,
    /// The mode was chosen in this editor (pressing "Press Enter"), or the automation already pressed Enter before.
    pub enter_chosen: bool,
    /// After a message was sent: wait for the agent's turn to end and record how it ended.
    pub wait_turn: bool,
    /// A fresh agent tells the workspace's agent when it finishes.
    pub tell_parent: bool,
    pub expires: TextEdit,
    pub max_runs: TextEdit,
    /// The terminal that created it (kept as it is).
    pub session_id: Option<String>,
}

impl Draft {
    /// Send is what the Settings' default put there, not what this person chose: nothing is selected in the editor until it is (only Send is a choice that acts without the person).
    pub fn unchosen(&self) -> bool {
        self.mode == Mode::Send && !self.enter_chosen && matches!(self.kind, Kind::Message | Kind::Script) && self.to != Where::Notify
    }

    /// A new automation: when the agent stops, tell the agent, wait for me (or the default mode the Settings say, which still needs the explicit choice to press Enter).
    pub fn new(directory: Option<String>, default_mode: Mode, zone: &str) -> Draft {
        Draft {
            id: None,
            name: TextEdit::new(""),
            scope: if directory.is_some() { Scope::Workspace } else { Scope::All },
            directory,
            family: Family::Event,
            kinds: vec!["forge.checks.failed".to_owned()],
            review: Review::Any,
            idle_minutes: TextEdit::new("10"),
            behind_by: TextEdit::new("5"),
            at: TextEdit::new("in 10 minutes"),
            every: TextEdit::new("1 hour"),
            cron: TextEdit::new("0 9 * * 1-5"),
            tz: TextEdit::new(zone),
            catch_up: true,
            kind: Kind::Message,
            instruction: TextEdit::new(""),
            conds: Conds::default(),
            script: TextEdit::new(""),
            args: TextEdit::new(""),
            shell: TextEdit::new(""),
            shell_approved: false,
            shell_was: None,
            to: Where::Existing,
            mode: default_mode,
            enter_chosen: false,
            wait_turn: false,
            tell_parent: false,
            expires: TextEdit::new(""),
            max_runs: TextEdit::new(""),
            session_id: None,
        }
    }

    /// The draft of an automation that exists, as the form shows it.
    pub fn of(def: &Definition, zone: &str) -> Draft {
        let mut d = Draft::new(def.directory.clone(), def.mode, zone);
        d.id = Some(def.id.clone());
        d.name = TextEdit::new(def.name.clone());
        d.scope = def.scope;
        d.directory = def.directory.clone();
        d.tz = TextEdit::new(def.tz.clone());
        d.catch_up = def.catch_up;
        d.session_id = def.session_id.clone();
        d.enter_chosen = def.mode == Mode::Send;
        d.wait_turn = def.wait_turn;
        d.tell_parent = def.tell_parent;
        d.expires = TextEdit::new(def.expires.clone().unwrap_or_default());
        d.max_runs = TextEdit::new(def.max_runs.map(|n| n.to_string()).unwrap_or_default());
        match &def.trigger {
            Trigger::Event { server, event, args } => {
                d.family = Family::Event;
                d.kinds = events::kinds(event)
                    .into_iter()
                    .flat_map(|k| if k == "*" { CATALOGUE.iter().filter(|e| e.server == server).map(|e| format!("{server}.{}", e.name)).collect() } else { vec![format!("{server}.{k}")] })
                    .collect();
                let arg = |k: &str| args.as_ref().and_then(|a| a.get(k));
                d.review = match arg("state").and_then(Value::as_str) {
                    Some("approved") => Review::Approved,
                    Some("changes_requested") => Review::ChangesRequested,
                    _ => Review::Any,
                };
                if let Some(n) = arg("minutes").and_then(Value::as_u64) {
                    d.idle_minutes = TextEdit::new(n.to_string());
                }
                if let Some(n) = arg("by").and_then(Value::as_u64) {
                    d.behind_by = TextEdit::new(n.to_string());
                }
            }
            Trigger::At { at, .. } => {
                d.family = Family::At;
                d.at = TextEdit::new(at.clone());
            }
            Trigger::Every { every, .. } => {
                d.family = Family::Every;
                d.every = TextEdit::new(every.clone());
            }
            Trigger::Cron { cron, .. } => {
                d.family = Family::Cron;
                d.cron = TextEdit::new(cron.clone());
            }
            Trigger::Manual => d.family = Family::Manual,
        }
        let to = match &def.action {
            Action::Prompt { prompt, to } => {
                d.kind = Kind::Message;
                d.instruction = TextEdit::new(prompt.clone());
                to.clone()
            }
            Action::Code { code, args, to } => {
                d.kind = Kind::Script;
                d.script = TextEdit::new(code.clone());
                d.args = TextEdit::new(args.as_ref().map(|a| serde_json::to_string_pretty(a).unwrap_or_default()).unwrap_or_default());
                to.clone()
            }
            Action::Shell { command } => {
                d.kind = Kind::Shell;
                d.shell = TextEdit::new(command.clone());
                d.shell_was = def.shell_approved.clone();
                d.shell_approved = def.shell_approved.as_deref() == Some(command.as_str());
                None
            }
        };
        d.to = match to {
            None => Where::Existing,
            Some(Target::Session { session }) => Where::Session(session),
            Some(Target::Subagent { subagent }) => Where::Fresh(subagent),
            Some(Target::Notify { .. }) => Where::Notify,
        };
        d
    }

    /// Everything that matters, as one string: what "has the form changed" compares, and what a test result is stamped with.
    pub fn snapshot(&self) -> String {
        let t = |e: &TextEdit| e.text.clone();
        let c = &self.conds;
        let cond = |(on, edit): &(bool, TextEdit)| format!("{on}:{}", edit.text);
        [
            format!("{:?}", self.id),
            t(&self.name),
            format!("{:?} {:?}", self.scope, self.directory),
            format!("{:?} {:?} {:?}", self.family, self.kinds, self.review),
            [&self.idle_minutes, &self.behind_by, &self.at, &self.every, &self.cron, &self.tz].iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\u{1f}"),
            format!("{} {:?} {:?} {:?}", self.catch_up, self.kind, self.to, self.mode),
            t(&self.instruction),
            [&self.script, &self.args, &self.shell, &self.expires, &self.max_runs].iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\u{1f}"),
            format!("{} {}", self.shell_approved, self.enter_chosen),
            [&c.job, &c.author_in, &c.author_not_in, &c.label, &c.away, &c.per_hour].iter().map(|x| cond(x)).collect::<Vec<_>>().join("\u{1f}"),
        ]
        .join("\u{1e}")
    }

    // ---- the trigger -----------------------------------------------------------------------------------------------------------------------

    /// The server whose kinds are ticked (one trigger names one server's events).
    pub fn server(&self) -> Option<&str> {
        self.kinds.first().and_then(|k| k.split_once('.')).map(|(s, _)| s)
    }

    pub fn ticked(&self, id: &str) -> bool {
        self.kinds.iter().any(|k| k == id)
    }

    /// Ticks or unticks a kind. A trigger names the events of one source: ticking a kind of another source starts the list over with it.
    pub fn tick(&mut self, id: &str) {
        if self.ticked(id) {
            self.kinds.retain(|k| k != id);
            return;
        }
        let server = id.split_once('.').map(|(s, _)| s).unwrap_or("");
        if self.server().is_some_and(|s| s != server) {
            self.kinds.clear();
        }
        self.kinds.push(id.to_owned());
        // Catalogue order, so the saved list reads the same however it was ticked.
        let order = |k: &String| CATALOGUE.iter().position(|e| format!("{}.{}", e.server, e.name) == *k).unwrap_or(usize::MAX);
        self.kinds.sort_by_key(order);
    }

    /// The trigger the form describes, or what is wrong with it.
    pub fn trigger(&self) -> Result<Trigger, Problem> {
        let problem = |field: Field, text: &str| Problem { field, text: text.to_owned() };
        match self.family {
            Family::Event => {
                let Some(server) = self.server() else { return Err(problem(Field::Trigger, "Tick at least one event")) };
                let names: Vec<&str> = self.kinds.iter().filter_map(|k| k.split_once('.').map(|(_, n)| n)).collect();
                let mut args: BTreeMap<String, Value> = BTreeMap::new();
                if names.contains(&"idle") {
                    let n = whole(&self.idle_minutes.text).ok_or_else(|| problem(Field::Trigger, "Idle for: a whole number of minutes"))?;
                    args.insert("minutes".to_owned(), json!(n));
                }
                if names.contains(&"behind") {
                    let n = whole(&self.behind_by.text).ok_or_else(|| problem(Field::Trigger, "Behind by: a whole number of commits"))?;
                    args.insert("by".to_owned(), json!(n));
                }
                if names.contains(&"review.changed") {
                    match self.review {
                        Review::Approved => {
                            args.insert("state".to_owned(), json!("approved"));
                        }
                        Review::ChangesRequested => {
                            args.insert("state".to_owned(), json!("changes_requested"));
                        }
                        Review::Any => {}
                    }
                }
                Ok(Trigger::Event { server: server.to_owned(), event: names.join(","), args: (!args.is_empty()).then_some(args) })
            }
            Family::Manual => Ok(Trigger::Manual),
            Family::At => {
                let at = self.at.text.trim();
                if at.is_empty() {
                    return Err(problem(Field::Timer, "When: a time such as \u{201c}in 10 minutes\u{201d} or 2026-10-27T09:00"));
                }
                Ok(Trigger::At { at: at.to_owned(), tz: self.zone() })
            }
            Family::Every => {
                let every = self.every.text.trim();
                if every.is_empty() {
                    return Err(problem(Field::Timer, "Every: an interval such as \u{201c}5 minutes\u{201d} or \u{201c}2 hours\u{201d}"));
                }
                Ok(Trigger::Every { every: every.to_owned(), tz: self.zone() })
            }
            Family::Cron => {
                let cron = self.cron.text.trim();
                if cron.is_empty() {
                    return Err(problem(Field::Timer, "A cron line of five fields, such as 0 9 * * 1-5"));
                }
                Ok(Trigger::Cron { cron: cron.to_owned(), tz: self.zone() })
            }
        }
    }

    fn zone(&self) -> Option<String> {
        let tz = self.tz.text.trim();
        (!tz.is_empty()).then(|| tz.to_owned())
    }

    // ---- the fields an instruction may name ------------------------------------------------------------------------------------------------

    /// The fields the trigger's events carry: what "Insert a field" offers. (`{clause}` is the old one-liner's: not offered.)
    pub fn fields(&self) -> Vec<(&'static str, &'static str)> {
        match self.trigger() {
            Ok(t) => prompt::fields_for(&t).into_iter().filter(|(n, _)| *n != "clause").collect(),
            Err(_) => Vec::new(),
        }
    }

    // ---- what it makes -----------------------------------------------------------------------------------------------------------------------

    /// The script the form stands for: the one typed, or, for a message with simple conditions, the one they generate.
    pub fn script_text(&self) -> Result<String, String> {
        match self.kind {
            Kind::Script => Ok(self.script.text.clone()),
            Kind::Message => Ok(conditions::script(&self.conds.conditions()?, self.instruction.text.trim())),
            Kind::Shell => Err("a shell command has no script".to_owned()),
        }
    }

    fn target(&self) -> Option<Target> {
        match &self.to {
            Where::Existing => None,
            Where::Session(s) => Some(Target::Session { session: s.clone() }),
            Where::Fresh(p) => Some(Target::Subagent { subagent: p.clone() }),
            Where::Notify => Some(Target::Notify { notify: true }),
        }
    }

    /// The action the form describes.
    pub fn action(&self) -> Result<Action, Problem> {
        let problem = |field: Field, text: String| Problem { field, text };
        match self.kind {
            Kind::Message if !self.conds.any() => Ok(Action::Prompt { prompt: self.instruction.text.trim().to_owned(), to: self.target() }),
            Kind::Message => {
                let conds = self.conds.conditions().map_err(|t| problem(Field::Conditions, t))?;
                if self.instruction.text.trim().is_empty() {
                    return Err(problem(Field::Instruction, "Write what to say to the agent".to_owned()));
                }
                Ok(Action::Code { code: conditions::script(&conds, self.instruction.text.trim()), args: None, to: self.target() })
            }
            Kind::Script => {
                let args = match self.args.text.trim() {
                    "" => None,
                    text => Some(serde_json::from_str::<Value>(text).map_err(|e| problem(Field::Args, format!("Arguments are JSON: {e}")))?),
                };
                Ok(Action::Code { code: self.script.text.clone(), args, to: self.target() })
            }
            Kind::Shell => Ok(Action::Shell { command: self.shell.text.trim().to_owned() }),
        }
    }

    /// The request the form makes, or every problem with it (each under its own field). Nothing here is a guess: the same `validate` that the command line uses has the last word.
    pub fn request(&self) -> Result<Request, Vec<Problem>> {
        let mut problems: Vec<Problem> = Vec::new();
        if self.name.text.trim().is_empty() {
            problems.push(Problem { field: Field::Name, text: "A name is needed: a short label shown in lists".to_owned() });
        }
        if self.scope == Scope::Workspace && self.directory.is_none() {
            problems.push(Problem { field: Field::Scope, text: "Pick the workspace it belongs to".to_owned() });
        }
        let trigger = match self.trigger() {
            Ok(t) => Some(t),
            Err(p) => {
                problems.push(p);
                None
            }
        };
        let action = match self.action() {
            Ok(a) => Some(a),
            Err(p) => {
                problems.push(p);
                None
            }
        };
        if self.unchosen() {
            problems.push(Problem { field: Field::Mode, text: "Pick how it is delivered".to_owned() });
        }
        if let Some(Action::Shell { command }) = &action
            && !self.shell_approved
        {
            problems.push(Problem { field: Field::Shell, text: format!("Approve this exact command to save it: {command}") });
        }
        let (Some(trigger), Some(action)) = (trigger, action) else { return Err(problems) };
        let max_runs = match self.max_runs.text.trim() {
            "" => None,
            text => match text.parse::<u32>().ok().filter(|n| *n > 0) {
                Some(n) => Some(n),
                None => {
                    problems.push(Problem { field: Field::Expires, text: "Stop after: a whole number of runs".to_owned() });
                    None
                }
            },
        };
        let request = Request {
            name: self.name.text.trim().to_owned(),
            trigger,
            action,
            expires: Some(self.expires.text.trim().to_owned()).filter(|e| !e.is_empty()),
            directory: if self.scope == Scope::Workspace { self.directory.clone() } else { None },
            session_id: self.session_id.clone(),
            scope: Some(self.scope),
            mode: Some(self.mode),
            catch_up: matches!(self.family, Family::At | Family::Every | Family::Cron).then_some(self.catch_up),
            max_runs,
            wait_turn: self.wait_turn.then_some(true),
            tell_parent: (self.tell_parent && matches!(self.to, Where::Fresh(_))).then_some(true),
        };
        if let Err(text) = rundr_automations::definition::validate(&request) {
            let field = match &request.action {
                Action::Prompt { .. } if text.contains('{') => Field::Instruction,
                Action::Prompt { .. } => Field::Instruction,
                Action::Code { .. } => Field::Script,
                Action::Shell { .. } => Field::Shell,
            };
            let field = if matches!(request.trigger, Trigger::Event { .. }) && (text.contains("offers no event") || text.contains("takes no argument") || text.contains("needs the argument") || text.contains("must be a positive")) { Field::Trigger } else { field };
            problems.push(Problem { field, text });
        }
        // Times are checked as creating checks them (a past `at`, an interval too short, a cron that does not read, an expiry that does not read).
        if let Err(text) = timer::make(&request.trigger, request.expires.as_deref(), matches!(request.action, Action::Code { .. }), request.catch_up.unwrap_or(true), self.zone().as_deref(), 0) {
            let field = if text.to_lowercase().contains("expire") { Field::Expires } else { Field::Timer };
            if !problems.iter().any(|p| p.text == text) {
                problems.push(Problem { field, text });
            }
        }
        if problems.is_empty() { Ok(request) } else { Err(problems) }
    }

    /// The next three runs of a timer in words, and the zone they are read in; empty for an event trigger or one that does not read.
    pub fn next_runs(&self, now: Ms) -> Vec<String> {
        let Ok(trigger) = self.trigger() else { return Vec::new() };
        let tz = self.zone().unwrap_or_else(rundr_automations::time::system_zone);
        timer::next_runs(&trigger, &tz, now, 3).into_iter().map(|at| format!("{} ({})", words::clock(at, &tz), when::until(at, now))).collect()
    }
}

/// The checkbox rows of the trigger builder: `(id, label, server)` per kind, in the catalogue's order.
pub fn kind_rows() -> Vec<(String, String, &'static str)> {
    CATALOGUE
        .iter()
        .map(|e| {
            let said = words::kind(e.server, e.name, Some(0), Some(0), None);
            let label = words::capital(said.trim_start_matches("when "));
            (format!("{}.{}", e.server, e.name), label, e.server)
        })
        .collect()
}

/// The samples a test can be run on: one per kind of event the trigger offers (the ones ticked first), as events at `now`.
pub fn samples(trigger: Option<&Trigger>, now: Ms) -> Vec<(String, Event)> {
    let mut out: Vec<(String, Event)> = Vec::new();
    if let Some(t) = trigger
        && let Some(e) = events::sample_for(t, now)
    {
        let label = words::capital(&words::trigger(t, "UTC"));
        out.push((label, e));
    }
    for e in events::samples(now) {
        if out.iter().any(|(_, o)| o.kind() == e.kind()) {
            continue;
        }
        let label = words::capital(&words::kind(&e.server, &e.event, e.data["minutes"].as_u64(), e.data["behind"].as_u64(), e.data["state"].as_str()));
        out.push((label, e));
    }
    out
}
