//! What rundr sees in a terminal, for trying rundr's tables on a real agent: `rundr automation why [<terminal address>|--space NAME] [--capture FILE] [--fixture FILE]`, and the same answer
//! in the Automations page's "Why isn't it typing?" panel (`why_panel`).
//!
//! rundr's pattern table and the shapes of the agents' input lines are reconstructions: they were never checked against a real Claude Code, Codex, OpenCode or omp. This is how they are checked.
//! `why TERMINAL` reads the terminal as rundr reads it before it types (the core's own paint of its screen, watch-only: it cannot type, take focus or resize) **twice, 400 ms apart**, and prints
//! what the delivery machine's judgement ([`rundr_automations::why`]) makes of it; `--capture FILE` also writes the screen and the report to a file (the one place it writes anything, only with
//! the flag, and it says that the file holds what was on the screen); `--fixture FILE` runs the same judgement over a capture, with no core, so a capture of a real agent becomes a test
//! by being copied into `crates/rundr-automations/src/fixtures/real/` (`docs/automations.md`, "Checking rundr against a real agent").
//!
//! The core is behind [`Source`], so the command is tested in process over a fake one.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rundr_automations::cli::Io;
use rundr_automations::model::Ms;
use rundr_automations::screen::Screen;
use rundr_automations::why::{self as diag, Kind, Observed, Steady};
use rundr_core::hc::Core;
use serde_json::{Value, json};

pub const USAGE: &str = "rundr automation why <terminal address> [--capture FILE]
rundr automation why --space NAME [--capture FILE]
rundr automation why --fixture FILE";

/// What the command needs of the core.
pub trait Source {
    /// The core's list of terminals (`terminal.list`).
    fn listing(&self) -> Result<Value, String>;
    /// The window's layout document (`doc.get herdr-app`): the spaces and what is in them. Null when there is none.
    fn layout(&self) -> Result<Value, String>;
    /// What a watch-only viewer is first painted for `address` at `cols` by `rows`, as bytes.
    fn paint(&self, address: &str, cols: u16, rows: u16) -> Result<Vec<u8>, String>;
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

    fn paint(&self, address: &str, cols: u16, rows: u16) -> Result<Vec<u8>, String> {
        let facts = crate::terms::display_facts(&crate::look::terminal_config(&crate::settings::Settings::default(), true));
        self.0.observe_paint(address, cols, rows, facts).map_err(|e| format!("{e:#}"))
    }
}

/// How rundr tells what a record is: an agent (it reported itself as one), a known agent program that never reported, or something else.
pub fn kind_of(record: &Value) -> Kind {
    if record["program"]["agent"] == true {
        Kind::Agent
    } else if crate::automations::silent_record(record) {
        Kind::Silent
    } else {
        Kind::Other
    }
}

/// A terminal's record (as [`crate::core_sync::shape_listing`] shapes it) and the screen read from it, as what the delivery machine's judgement is given.
pub fn observed(address: &str, record: &Value, workspace: &str, now: Ms, screen: Result<Screen, String>, steady: Steady) -> Observed {
    let text = |p: &str| record.pointer(p).and_then(Value::as_str).map(str::to_owned);
    let word = text("/status").filter(|w| !w.is_empty());
    Observed {
        address: address.to_owned(),
        workspace: workspace.to_owned(),
        kind: kind_of(record),
        program_key: text("/program/key").unwrap_or_default(),
        program: text("/program/name").unwrap_or_default(),
        age: word.as_ref().and_then(|_| record["status_ms"].as_i64()).map(|since| (now - since).max(0)),
        word,
        report_kind: text("/report/kind"),
        reported: record["reported"] == true || record["status"].is_string(),
        screen,
        steady,
        expect: String::new(),
    }
}

/// The two looks the command takes, 400 ms apart (as the machine's are): whether they agree.
pub(crate) fn two_looks(source: &dyn Source, address: &str, cols: u16, rows: u16, pause: Duration) -> (Result<Screen, String>, Steady) {
    let look = || source.paint(address, cols, rows).map(|paint| crate::automations::screen_of(rundr_term::snapshot_of(&paint, cols, rows)));
    let first = look();
    let Ok(first_screen) = &first else { return (first, Steady::NotChecked) };
    std::thread::sleep(pause);
    match look() {
        Ok(second) if second == *first_screen => (first, Steady::Yes),
        Ok(_) => (first, Steady::No),
        Err(_) => (first, Steady::NotChecked),
    }
}

/// A space of the layout document as the window names it, and where its terminals are.
struct Space {
    id: String,
    shown: String,
    folder_name: String,
    terminals: Vec<String>,
}

/// Every space of the window's layout document: its id, the name the window shows for it (its own, else its folder's), and the addresses of its terminals.
fn spaces(layout: &Value) -> Vec<Space> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if let Some(t) = map.get("terminal").and_then(Value::as_str) {
                    out.push(t.to_owned());
                }
                map.values().for_each(|c| walk(c, out));
            }
            Value::Array(items) => items.iter().for_each(|c| walk(c, out)),
            _ => {}
        }
    }
    layout["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|space| {
            let folder_name = space["folder"].as_str().and_then(|f| Path::new(f).file_name()).and_then(|n| n.to_str()).unwrap_or_default().to_owned();
            let shown = space["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| folder_name.clone(), str::to_owned);
            let mut terminals = Vec::new();
            walk(&space["tabs"], &mut terminals);
            Space { id: space["id"].as_str().unwrap_or_default().to_owned(), shown, folder_name, terminals }
        })
        .collect()
}

/// The name of the space `address` is in, or none.
fn workspace_of(layout: &Value, address: &str) -> String {
    spaces(layout).into_iter().find(|s| s.terminals.iter().any(|t| t == address)).map(|s| s.shown).unwrap_or_default()
}

fn flags(args: &[String]) -> Result<(Vec<String>, std::collections::BTreeMap<String, String>), String> {
    let mut positional = Vec::new();
    let mut values = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if !["space", "capture", "fixture"].contains(&name.split('=').next().unwrap_or_default()) {
                return Err(format!("unknown option: --{name}"));
            }
            if let Some((k, v)) = name.split_once('=') {
                values.insert(k.to_owned(), v.to_owned());
            } else {
                i += 1;
                values.insert(name.to_owned(), args.get(i).cloned().ok_or_else(|| format!("--{name} needs a value"))?);
            }
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    Ok((positional, values))
}

/// `rundr automation why …`: prints what rundr sees (and writes a capture where asked). `source` is where the core comes from, opened only when the command needs one: `--fixture` needs none.
pub fn run(args: &[String], io: &mut Io, source: &dyn Fn() -> Result<Box<dyn Source>, String>, pause: Duration) -> i32 {
    use std::io::Write;
    let (positional, values) = match flags(args) {
        Ok(f) => f,
        Err(why) => {
            let _ = writeln!(io.stderr, "{why}\n\n{USAGE}");
            return 2;
        }
    };
    let capture_to = values.get("capture").map(std::path::PathBuf::from);
    // A capture of a file read back: the same judgement, no core.
    if let Some(file) = values.get("fixture") {
        if !positional.is_empty() || values.contains_key("space") || capture_to.is_some() {
            let _ = writeln!(io.stderr, "--fixture takes no terminal, no --space and no --capture\n\n{USAGE}");
            return 2;
        }
        let text = match std::fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) => {
                let _ = writeln!(io.stderr, "cannot read {file}: {e}");
                return 1;
            }
        };
        let observed = match diag::parse(&text) {
            Ok(o) => o,
            Err(why) => {
                let _ = writeln!(io.stderr, "{file}: {why}");
                return 1;
            }
        };
        let _ = write!(io.stdout, "{}", diag::diagnose(observed.clone(), io.now).render());
        if observed.expect.is_empty() {
            return 0;
        }
        return match diag::meets_expectation(&observed) {
            Ok(()) => {
                let _ = writeln!(io.stdout, "\nThe screen reads as the capture says it should ({}).", observed.expect);
                0
            }
            Err(why) => {
                let _ = writeln!(io.stdout, "\nNot as the capture says: {why}.");
                1
            }
        };
    }
    if positional.len() > 1 || (positional.len() == 1) == values.contains_key("space") {
        let _ = writeln!(io.stderr, "give a terminal address or --space NAME\n\n{USAGE}");
        return 2;
    }
    let core = match source() {
        Ok(c) => c,
        Err(why) => {
            let _ = writeln!(io.stderr, "cannot reach the core: {why}");
            return 1;
        }
    };
    let list = match core.listing() {
        Ok(l) => crate::core_sync::shape_listing(&l),
        Err(why) => {
            let _ = writeln!(io.stderr, "cannot list the terminals: {why}");
            return 1;
        }
    };
    let layout = core.layout().unwrap_or(Value::Null);
    let targets: Vec<String> = if let Some(name) = values.get("space") {
        let want = name.to_lowercase();
        let Some(space) = spaces(&layout).into_iter().find(|s| [&s.shown, &s.folder_name, &s.id].iter().any(|n| n.to_lowercase() == want)) else {
            let _ = writeln!(io.stderr, "no space called {name:?} in the window's layout");
            return 1;
        };
        let mut found: Vec<String> = space.terminals.iter().filter(|a| list.get(*a).is_some_and(|r| r["state"] == "live" && kind_of(r) != Kind::Other)).cloned().collect();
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
    if targets.len() > 1 && capture_to.is_some() {
        let _ = writeln!(io.stderr, "--capture writes one terminal's screen: give its address ({})", targets.join(", "));
        return 2;
    }
    let mut code = 0;
    for (n, address) in targets.iter().enumerate() {
        let Some(record) = list.get(address) else {
            let _ = writeln!(io.stderr, "no terminal {address:?} in the core");
            code = 1;
            continue;
        };
        let size = (record["cols"].as_u64().unwrap_or(0) as u16, record["rows"].as_u64().unwrap_or(0) as u16);
        let (screen, steady) = if size.0 > 0 && size.1 > 0 { two_looks(core.as_ref(), address, size.0, size.1, pause) } else { (Err("its size is not known".to_owned()), Steady::NotChecked) };
        let o = observed(address, record, &workspace_of(&layout, address), io.now, screen, steady);
        if n > 0 {
            let _ = writeln!(io.stdout);
        }
        let _ = write!(io.stdout, "{}", diag::diagnose(o.clone(), io.now).render());
        if let Some(file) = &capture_to {
            match std::fs::write(file, diag::capture(&o)) {
                Ok(()) => {
                    let _ = writeln!(io.stdout, "\nWrote {}. It holds what was on this terminal's screen (code, paths, prompts) and its status report: read it before you share it.", file.display());
                }
                Err(e) => {
                    let _ = writeln!(io.stderr, "cannot write {}: {e}", file.display());
                    code = 1;
                }
            }
        }
    }
    code
}

/// How long `rundr why` waits between its two looks at the terminal.
const LOOKS_APART: Duration = Duration::from_millis(400);

/// The command as the binary runs it: the user's core, [`LOOKS_APART`] between the two looks.
pub fn main(args: &[String]) -> i32 {
    let mut io = Io::from_process();
    run(args, &mut io, &|| Core::connect().map(|c| Box::new(CoreSource(c)) as Box<dyn Source>).map_err(|e| format!("{e:#}")), LOOKS_APART)
}
