//! What rundr sees in a terminal: `rundr automation why [<terminal address>|--space NAME]`, and the same answer in the Automations page's "Why isn't it sending?" panel (`why_panel`).
//!
//! The core's facts come first (what herdr-core's own record says: the status word, its age, whether the terminal ever reported, and so whether `terminal.send --if idle` would be attempted); the
//! screen guard comes second (the one extra thing an unattended send reads off the visible screen). The screen is read once with `terminal.read` (lines 0: the visible screen only, which touches
//! nothing and types nothing). Nothing is written anywhere.
//!
//! The core is behind [`Source`], so the command is tested in process over a fake one.

use std::collections::HashMap;
use std::sync::Arc;

use crate::Programs;
use rundr_automations::cli::Io;
use rundr_automations::model::Ms;
use rundr_automations::why::{self as diag, Kind, Observed};
use rundr_automations::why_layout::{USAGE, flags, spaces, workspace_of};
use rundr_core::hc::Core;
use serde_json::{Value, json};

/// What the command needs of the core.
pub trait Source {
    /// The core's list of terminals (`terminal.list`).
    fn listing(&self) -> Result<Value, String>;
    /// The window's layout document (`doc.get herdr-app`): the spaces and what is in them. Null when there is none.
    fn layout(&self) -> Result<Value, String>;
    /// The visible screen of `address` as text (`terminal.read`, lines 0).
    fn screen(&self, address: &str) -> Result<String, String>;
}

/// The user's core.
pub struct CoreSource(pub Arc<Core>);

impl Source for CoreSource {
    fn listing(&self) -> Result<Value, String> {
        self.0.call("terminal.list", json!({})).map_err(|e| format!("{e:#}"))
    }

    fn layout(&self) -> Result<Value, String> {
        self.0.call("doc.get", json!({ "name": "herdr-app" })).map(|r| r["value"].clone()).map_err(|e| format!("{e:#}"))
    }

    fn screen(&self, address: &str) -> Result<String, String> {
        self.0.read(address, 0).map(|r| r.text).map_err(|e| e.to_string())
    }
}

/// What the command takes from the window: what rundr knows of programs, and the sentence about the engine that comes first (whether one runs, and the words that say so).
pub struct Hooks {
    pub programs: Programs,
    pub engine: fn() -> (bool, String),
}

/// How rundr tells what a record is: an agent (it reported itself as one), a known agent program (`known`) that never reported, or something else.
pub fn kind_of(record: &Value, known: &[(String, String)]) -> Kind {
    if record["program"]["agent"] == true {
        Kind::Agent
    } else if crate::reach::silent_record(record, known) {
        Kind::Silent
    } else {
        Kind::Other
    }
}

/// A terminal's record (as [`Programs::shape`] shapes it) and the screen read from it, as what the judgement is given.
pub fn observed(address: &str, record: &Value, workspace: &str, now: Ms, screen: Result<String, String>, known: &[(String, String)]) -> Observed {
    let text = |p: &str| record.pointer(p).and_then(Value::as_str).map(str::to_owned);
    let word = text("/status").filter(|w| !w.is_empty());
    Observed {
        address: address.to_owned(),
        workspace: workspace.to_owned(),
        kind: kind_of(record, known),
        program_key: text("/program/key").unwrap_or_default(),
        program: text("/program/name").unwrap_or_default(),
        age: word.as_ref().and_then(|_| record["status_ms"].as_i64()).map(|since| (now - since).max(0)),
        word,
        report_kind: text("/report/kind"),
        reported: record["reported"] == true || record["status"].is_string(),
        screen,
    }
}

/// The core's terminals as the window shapes them, by address.
fn shaped(list: &Value, programs: &Programs) -> HashMap<String, Value> {
    let mut live = HashMap::new();
    for t in list.get("terminals").and_then(Value::as_array).into_iter().flatten() {
        let Some(mut obj) = t.as_object().cloned() else { continue };
        (programs.shape)(&mut obj);
        if let Some(a) = obj.get("address").and_then(Value::as_str) {
            live.insert(a.to_owned(), Value::Object(obj));
        }
    }
    live
}

/// `rundr automation why …`: prints what rundr sees. `source` is where the core comes from.
pub fn run(args: &[String], io: &mut Io, source: &dyn Fn() -> Result<Box<dyn Source>, String>, hooks: &Hooks) -> i32 {
    use std::io::Write;
    let (positional, values) = match flags(args) {
        Ok(f) => f,
        Err(why) => {
            let _ = writeln!(io.stderr, "{why}\n\n{USAGE}");
            return 2;
        }
    };
    if positional.len() > 1 || (positional.len() == 1) == values.contains_key("space") {
        let _ = writeln!(io.stderr, "give a terminal address or --space NAME\n\n{USAGE}");
        return 2;
    }
    // The first fact: whether the engine that would send runs at all.
    let (running, engine) = (hooks.engine)();
    let _ = writeln!(io.stdout, "Automation engine: {engine}");
    if !running {
        // The same verdict the Automations page gives (`rundr_automations::listening`): nothing is listening.
        let _ = writeln!(io.stdout, "Not listening: the engine is not running, so no automation fires (timers, forge, git and agent events) and no held or waiting message is sent until it is started.");
    }
    let _ = writeln!(io.stdout);
    let core = match source() {
        Ok(c) => c,
        Err(why) => {
            let _ = writeln!(io.stderr, "cannot reach the core: {why}");
            return 1;
        }
    };
    let list = match core.listing() {
        Ok(l) => shaped(&l, &hooks.programs),
        Err(why) => {
            let _ = writeln!(io.stderr, "cannot list the terminals: {why}");
            return 1;
        }
    };
    let layout = core.layout().unwrap_or(Value::Null);
    let known = (hooks.programs.known)();
    let targets: Vec<String> = if let Some(name) = values.get("space") {
        let want = name.to_lowercase();
        let Some(space) = spaces(&layout).into_iter().find(|s| [&s.shown, &s.folder_name, &s.id].iter().any(|n| n.to_lowercase() == want)) else {
            let _ = writeln!(io.stderr, "no space called {name:?} in the window's layout");
            return 1;
        };
        let mut found: Vec<String> = space.terminals.iter().filter(|a| list.get(*a).is_some_and(|r| r["state"] == "live" && kind_of(r, &known) != Kind::Other)).cloned().collect();
        found.sort();
        found.dedup();
        if found.is_empty() {
            let _ = writeln!(io.stderr, "no agent terminal in {}: nothing in it reported itself as an agent or runs a known agent program", space.shown);
            return 1;
        }
        found
    } else {
        vec![positional[0].clone()]
    };
    let mut code = 0;
    for (n, address) in targets.iter().enumerate() {
        let Some(record) = list.get(address) else {
            let _ = writeln!(io.stderr, "no terminal {address:?} in the core");
            code = 1;
            continue;
        };
        let o = observed(address, record, &workspace_of(&layout, address), io.now, core.screen(address), &known);
        if n > 0 {
            let _ = writeln!(io.stdout);
        }
        let _ = write!(io.stdout, "{}", diag::diagnose(o).render());
    }
    code
}

/// The command as the binary runs it: the user's core.
pub fn main(args: &[String], hooks: &Hooks) -> i32 {
    let mut io = Io::from_process();
    run(args, &mut io, &|| Core::connect().map(|c| Box::new(CoreSource(c)) as Box<dyn Source>).map_err(|e| format!("{e:#}")), hooks)
}

#[cfg(test)]
#[path = "why_tests.rs"]
mod tests;
