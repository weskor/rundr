//! A core of our own for tests: the framed protocol of `hc connect` (a hello line, then JSON-RPC on channel 0 and a byte stream per attached terminal on the others) served in process over
//! pipes, with a small world of terminals behind it. A test connects a [`Core`] to it ([`start`]) and reads back what the app did: what was typed into a terminal, what size it had, who was
//! attached, which programs were started with which argv, folder and labels.
//!
//! It is as faithful to herdr-core 0.1.22 as was measured against a real, isolated core (the measurements are in the notes of the work that added it):
//!
//! * a terminal nobody views is [`DEFAULT_SIZE`] (200 by 120); a viewer sets it to its own size; with several viewers it is the smallest of them (a viewer at the terminal's own size changes
//!   nothing, a smaller one shrinks it for everybody until it leaves);
//! * input on a viewer's channel reaches the program as typed; a viewer that detaches right after its input loses nothing;
//! * channels are numbered upward on a connection and never reused;
//! * a program that reports itself (OSC 7501, here [`Options::report`] once its output has shown [`Options::ready`]) gets a `status` event with `app` set: that is what makes it an agent in the app;
//! * `terminal.send`, `terminal.wait`, `terminal.read`, `terminal.label`, `templates.list` and a template's first message behave as `fake/send.rs` says (draft wait, quiet pause, held keys, the
//!   refusals, the answer's fields): measured on a real core, and compared with it by `examples/send_conformance.rs`.
//!
//! Programs really run (`terminal.run` starts `argv` with piped input and output; which program may run is the rule of `fake/program.rs`: a stub on [`Options::path`], a folder the test owns, a few system programs, never the caller's `PATH`), so a fake agent script on a path of the test's own proves a whole path:
//! the argv, folder and environment it was started with and the exact bytes it was typed. A terminal on another machine (`machine/tN`) is a record and a recorder of its input only.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{Map, Value, json};

use crate::hc::{CLOSE, CREDIT, Core, DATA, FOCUS, RESIZE, USES};

mod program;
mod send;
pub use send::{SendCall, TemplateFile, Timing};

/// What the fake core calls itself in its hello (`build`): a string no real core says, and the one a release build is searched for to show that none of this module is in it (`docs/architecture.md`).
pub const MARK: &str = "rundr-fake-core-7f3a9c41";

/// The other methods a real core has that the fake serves.
const HAS: &[&str] = &["terminal.get", "terminal.send", "terminal.wait", "terminal.read", "templates.list"];

/// What a terminal nobody views measures (herdr-core 0.1.22).
pub const DEFAULT_SIZE: (u16, u16) = (200, 120);

/// How soon the fake core handles `terminal.run`: a slow core (a remote machine dialling, a core under load) and one that never answers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RunReply {
    /// At once.
    #[default]
    Now,
    /// After this long: the terminal is made then, and answered then.
    After(Duration),
    /// Never: the call is not handled.
    Never,
}

/// How the fake core behaves.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// How soon `terminal.run` is handled ([`Fake::set_run_reply`] changes it while the core runs).
    pub run_reply: RunReply,
    /// Folders the program a terminal runs is found in (the fake agent's own stubs, any name, `claude` too), and the whole `PATH` of the programs it starts, with the system's `/usr/bin:/bin` (`fake/program.rs`).
    pub path: Vec<PathBuf>,
    /// Output that tells the program is up: after it the terminal reports itself as `report` (an agent's own 7501 report). Empty: never.
    pub ready: String,
    /// The agent's name in its report (`claude`); none: no report is made.
    pub report: Option<String>,
    /// Machines (`hc machine ls`) that exist, for `terminal.run` with `on` and for addresses `machine/tN`.
    pub machines: Vec<String>,
    /// More environment for the programs it starts (the fake agent's log file).
    pub env: Vec<(String, String)>,
    /// How long the core waits for a person's draft, a quiet pause, and so on ([`Timing::fast`] by default; [`Timing::REAL`] is what herdr-core does).
    pub timing: Timing,
    /// The templates the core has (`templates.list`; `terminal.run` with one's name starts its command and sends its first message).
    pub templates: Vec<TemplateFile>,
    /// The version the core says in its hello (default `0.1.22`).
    pub version: Option<String>,
    /// Methods this core does not have: left out of its hello, and answered with `not_found` (a core older than the app needs).
    pub lacks: Vec<String>,
}

/// One `terminal.run` the app made.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub address: String,
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub labels: Value,
    pub on: Option<String>,
    pub name: Option<String>,
    /// The parent terminal it was started under (none: `no_parent`, or not given).
    pub parent: Option<String>,
    pub no_notify: bool,
    /// The template it was started from, and the first message the core sent for it.
    pub template: Option<String>,
    pub first: Option<String>,
}

struct Chan {
    /// The address of the terminal a viewer is on; none for the event stream.
    terminal: Option<String>,
    size: (u16, u16),
}

/// A test's own program behind a terminal: what it is typed, it answers with what it then paints.
type Program = Box<dyn FnMut(&[u8]) -> Vec<u8> + Send>;

struct Term {
    record: Map<String, Value>,
    viewers: Vec<u32>,
    /// The sizes the program was given, one per change.
    sizes: Vec<(u16, u16)>,
    typed: Vec<u8>,
    screen: Vec<u8>,
    focus_frames: usize,
    stdin: Option<ChildStdin>,
    child: Option<Child>,
    /// A program of the test's own behind the terminal: what it is typed (the bytes of an input frame) answers with the screen it paints then (empty: it paints nothing).
    agent: Option<Program>,
    /// When a person last pressed a key (any viewer's input), and whether they have a draft (keys since their last Enter, Ctrl-C or Ctrl-U).
    last_key: Option<Instant>,
    draft: bool,
    /// A `terminal.send` is between its paste and its Enter: keys pressed now are held until after it.
    delivering: bool,
    held_keys: Vec<u8>,
    /// Who the last send was from and the turn it went in on: a wait from the same caller waits for that turn.
    last_send: Option<(Option<String>, u64)>,
}

struct World {
    options: Options,
    terminals: BTreeMap<String, Term>,
    counters: HashMap<Option<String>, u64>,
    down: BTreeMap<String, String>,
    channels: HashMap<u32, Chan>,
    next_channel: u32,
    events: Option<u32>,
    seq: u64,
    runs: Vec<Run>,
    sends: Vec<SendCall>,
    attaches: usize,
    /// Viewers owed the paint of their terminal, sent right after the reply that opened them.
    painted_pending: std::collections::HashSet<u32>,
    out: Arc<Mutex<Box<dyn Write + Send>>>,
    /// The time reports are stamped with, when the test pinned its own ([`Fake::set_clock`]); else the system clock.
    clock: Option<i64>,
    /// The layout document (`doc.get` name `herdr-app`) and its version: none until a test sets one ([`Fake::set_document`]).
    document: Option<(u64, Value)>,
}

/// The test's side of the fake core: what it was asked, and the levers (a machine that goes down, an agent that reports). The programs the fake core started are ended when the last copy of
/// this is dropped, a panicking test included: none outlives its test.
#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    _reaper: Arc<Reaper>,
}

struct Reaper(Arc<Mutex<World>>);

impl Drop for Reaper {
    fn drop(&mut self) {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for t in w.terminals.values_mut() {
            t.stdin = None;
            if let Some(child) = t.child.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

fn frame(channel: u32, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + payload.len());
    out.extend_from_slice(&channel.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn error(kind: &str, message: &str) -> Value {
    json!({ "code": -32000, "message": message, "data": { "kind": kind } })
}

fn split(address: &str) -> (Option<&str>, &str) {
    match address.split_once('/') {
        Some((m, a)) => (Some(m), a),
        None => (None, address),
    }
}

/// Connects a [`Core`] to a fresh fake core.
pub fn start(options: Options) -> Result<(Arc<Core>, Fake)> {
    let (client_in, server_out) = std::io::pipe()?;
    let (server_in, client_out) = std::io::pipe()?;
    let out: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(server_out)));
    let world = world(options, out.clone());
    let served = world.clone();
    std::thread::Builder::new().name("fake-core".into()).spawn(move || serve(served, server_in, out))?;
    let core = Core::over(None, client_out, client_in)?;
    Ok((core, Fake { world: world.clone(), _reaper: Arc::new(Reaper(world)) }))
}

/// Serves a fresh fake core on this process's stdin and stdout, as `hc connect` does, until the other side goes (`examples/fake_hc.rs`: a whole rundr tried with no core of anyone's).
pub fn serve_stdio(options: Options) {
    let out: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(std::io::stdout())));
    let world = world(options, out.clone());
    let _reaper = Reaper(world.clone());
    serve(world, std::io::stdin(), out);
}

fn world(options: Options, out: Arc<Mutex<Box<dyn Write + Send>>>) -> Arc<Mutex<World>> {
    Arc::new(Mutex::new(World {
        options,
        terminals: BTreeMap::new(),
        counters: HashMap::new(),
        down: BTreeMap::new(),
        channels: HashMap::new(),
        next_channel: 1,
        events: None,
        seq: 0,
        runs: Vec::new(),
        sends: Vec::new(),
        attaches: 0,
        painted_pending: Default::default(),
        out,
        clock: None,
        document: None,
    }))
}

fn serve(world: Arc<Mutex<World>>, input: impl Read, out: Arc<Mutex<Box<dyn Write + Send>>>) {
    let mut reader = BufReader::new(input);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let (version, lacks) = {
        let w = world.lock().unwrap_or_else(|e| e.into_inner());
        (w.options.version.clone().unwrap_or_else(|| "0.1.22".to_owned()), w.options.lacks.clone())
    };
    let methods: Vec<&str> = USES.iter().chain(HAS).copied().filter(|m| !lacks.iter().any(|l| l == m)).collect();
    let hello = json!({ "jsonrpc": "2.0", "id": 0, "result": { "generation": crate::hc::GENERATION, "version": version, "build": MARK, "methods": methods, "features": ["framed", "attach", "events"] } });
    if writeln!(out.lock().unwrap_or_else(|e| e.into_inner()), "{hello}").is_err() {
        return;
    }
    loop {
        let mut head = [0u8; 9];
        if reader.read_exact(&mut head).is_err() {
            return;
        }
        let channel = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        let len = u32::from_le_bytes([head[5], head[6], head[7], head[8]]) as usize;
        let mut payload = vec![0; len];
        if reader.read_exact(&mut payload).is_err() {
            return;
        }
        let mut w = world.lock().unwrap_or_else(|e| e.into_inner());
        if channel == 0 {
            let Ok(request) = serde_json::from_slice::<Value>(&payload) else { continue };
            let method = request["method"].as_str().unwrap_or_default();
            let outcome = if w.options.lacks.iter().any(|m| m == method) { Some(Err(error("not_found", &format!("unknown method {method}")))) } else { call(&mut w, &world, &request["id"], method, &request["params"]) };
            // A call that waits (a send for a person's draft, a wait) is answered later, from its own thread.
            if let Some(outcome) = outcome {
                let reply = match outcome {
                    Ok(result) => json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }),
                    Err(e) => json!({ "jsonrpc": "2.0", "id": request["id"], "error": e }),
                };
                w.send(0, DATA, reply.to_string().as_bytes());
            }
            w.first_paint();
        } else {
            w.on_frame(channel, head[4], &payload);
        }
    }
}

impl World {
    /// Milliseconds since the epoch, as the core stamps `status_ms`.
    fn now_ms(&self) -> i64 {
        self.clock.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64))
    }

    fn send(&self, channel: u32, kind: u8, payload: &[u8]) {
        let _ = self.out.lock().unwrap_or_else(|e| e.into_inner()).write_all(&frame(channel, kind, payload));
    }

    fn emit(&mut self, kind: &str, terminal: &str, data: Value) {
        self.seq += 1;
        let Some(channel) = self.events else { return };
        let line = json!({ "method": "event", "params": { "seq": self.seq, "type": kind, "terminal": terminal, "data": data } });
        self.send(channel, DATA, format!("{line}\n").as_bytes());
    }

    /// A `doc` event: the layout document changed, read it again.
    fn emit_doc(&mut self) {
        self.seq += 1;
        let Some(channel) = self.events else { return };
        let line = json!({ "method": "event", "params": { "seq": self.seq, "type": "doc" } });
        self.send(channel, DATA, format!("{line}\n").as_bytes());
    }

    /// The paint a new viewer is owed, sent right after its attach reply.
    fn first_paint(&mut self) {
        let pending: Vec<u32> = self.painted_pending.drain().collect();
        for channel in pending {
            let screen = self.channels.get(&channel).and_then(|c| c.terminal.as_ref()).and_then(|t| self.terminals.get(t)).map(|t| t.screen.clone());
            if let Some(screen) = screen {
                self.send(channel, DATA, &screen);
            }
        }
    }

    fn on_frame(&mut self, channel: u32, kind: u8, payload: &[u8]) {
        let Some(address) = self.channels.get(&channel).and_then(|c| c.terminal.clone()) else {
            if kind == CLOSE {
                self.channels.remove(&channel);
            }
            return;
        };
        match kind {
            DATA => {
                // A viewer's input is a person's keys: they make or end a draft, and while a send is between its paste and its Enter they are held until after it.
                let Some(t) = self.terminals.get_mut(&address) else { return };
                t.last_key = Some(Instant::now());
                t.draft = send::draft_after(t.draft, payload);
                if t.delivering {
                    t.held_keys.extend_from_slice(payload);
                } else {
                    self.input(&address, payload);
                }
            }
            CLOSE => {
                self.channels.remove(&channel);
                if let Some(t) = self.terminals.get_mut(&address) {
                    t.viewers.retain(|c| *c != channel);
                }
                self.resize(&address);
            }
            RESIZE if payload.len() == 4 => {
                if let Some(c) = self.channels.get_mut(&channel) {
                    c.size = (u16::from_le_bytes([payload[0], payload[1]]), u16::from_le_bytes([payload[2], payload[3]]));
                }
                self.resize(&address);
            }
            FOCUS => {
                if let Some(t) = self.terminals.get_mut(&address) {
                    t.focus_frames += 1;
                }
            }
            CREDIT => {}
            _ => {}
        }
    }

    /// `bytes` reach the program as typed (recorded, written to its input, answered by a program of the test's own, shown to the viewers).
    fn input(&mut self, address: &str, bytes: &[u8]) {
        let mut repaint: Option<(Vec<u8>, Vec<u32>)> = None;
        if let Some(t) = self.terminals.get_mut(address) {
            t.typed.extend_from_slice(bytes);
            if let Some(stdin) = t.stdin.as_mut() {
                let _ = stdin.write_all(bytes);
                let _ = stdin.flush();
            }
            if let Some(agent) = t.agent.as_mut() {
                let paint = agent(bytes);
                if !paint.is_empty() {
                    t.screen = paint.clone();
                    repaint = Some((paint, t.viewers.clone()));
                }
            }
        }
        if let Some((paint, viewers)) = repaint {
            for c in viewers {
                self.send(c, DATA, &paint);
            }
        }
    }

    /// The terminal is as small as its smallest viewer, and [`DEFAULT_SIZE`] with none.
    fn resize(&mut self, address: &str) {
        let Some(t) = self.terminals.get(address) else { return };
        let want = t.viewers.iter().filter_map(|c| self.channels.get(c)).map(|c| c.size).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).unwrap_or(DEFAULT_SIZE);
        let have = (t.record["cols"].as_u64().unwrap_or(0) as u16, t.record["rows"].as_u64().unwrap_or(0) as u16);
        if want == have {
            return;
        }
        if let Some(t) = self.terminals.get_mut(address) {
            t.record.insert("cols".into(), want.0.into());
            t.record.insert("rows".into(), want.1.into());
            t.sizes.push(want);
        }
        self.emit("size", address, json!({ "cols": want.0, "rows": want.1 }));
    }

    fn machine_error(&self, machine: Option<&str>) -> Option<Value> {
        let m = machine?;
        if let Some(why) = self.down.get(m) {
            return Some(error("unavailable", why));
        }
        (!self.options.machines.iter().any(|k| k == m)).then(|| error("machine_unknown", &format!("no machine {m}")))
    }

    fn live(&self) -> Vec<Value> {
        self.terminals.values().filter(|t| t.record["state"] == "live").map(|t| Value::Object(t.record.clone())).collect()
    }
}

/// What a terminal's record looks like (the fields the app reads).
fn record(address: &str, argv: &[String], cwd: Option<&str>, labels: &Value, keep: bool) -> Map<String, Value> {
    let name = argv.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_owned()).unwrap_or_default();
    let mut r = Map::new();
    for (k, v) in [
        ("address", json!(address)),
        ("argv", json!(argv)),
        ("cols", json!(DEFAULT_SIZE.0)),
        ("rows", json!(DEFAULT_SIZE.1)),
        ("cwd", json!(cwd)),
        ("labels", labels.clone()),
        ("state", json!("live")),
        ("status", Value::Null),
        ("records", json!({})),
        ("reported", json!(false)),
        ("title", json!("")),
        ("turn", json!(0)),
        ("keep", json!(keep)),
        ("exit_code", Value::Null),
        ("reason", Value::Null),
        ("foreground", json!({ "argv": argv, "cwd": cwd, "name": name, "pid": 1 })),
    ] {
        r.insert(k.into(), v);
    }
    r
}

/// One call. `None`: the answer comes later, from a thread of its own (a send that waits for a person's draft, a wait, a template's first message).
fn call(w: &mut MutexGuard<'_, World>, shared: &Arc<Mutex<World>>, id: &Value, method: &str, p: &Value) -> Option<Result<Value, Value>> {
    match method {
        "terminal.send" => send::send(w, shared, id, p),
        "terminal.wait" => send::wait(w, shared, id, p),
        "terminal.run" => match w.options.run_reply {
            RunReply::Now => run(w, shared, id, p),
            RunReply::Never => None,
            RunReply::After(delay) => {
                let (shared, id, p) = (shared.clone(), id.clone(), p.clone());
                std::thread::Builder::new()
                    .name("fake-core-slow-run".into())
                    .spawn(move || {
                        std::thread::sleep(delay);
                        let mut w = shared.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(outcome) = run(&mut w, &shared, &id, &p) {
                            let reply = match outcome {
                                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                                Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
                            };
                            w.send(0, DATA, reply.to_string().as_bytes());
                        }
                    })
                    .ok();
                None
            }
        },
        other => Some(call_now(w, shared, other, p)),
    }
}

fn call_now(w: &mut MutexGuard<'_, World>, _shared: &Arc<Mutex<World>>, method: &str, p: &Value) -> Result<Value, Value> {
    match method {
        "events.subscribe" => {
            let channel = w.next_channel;
            w.next_channel += 1;
            w.events = Some(channel);
            Ok(json!({ "channel": channel, "seq": w.seq, "terminals": w.live() }))
        }
        "terminal.list" => Ok(json!({ "terminals": w.live() })),
        "terminal.get" => {
            let address = p["terminal"].as_str().unwrap_or_default();
            if let Some(e) = w.machine_error(split(address).0) {
                return Err(e);
            }
            w.terminals.get(address).map(|t| Value::Object(t.record.clone())).ok_or_else(|| error("not_found", &format!("no terminal \"{address}\"")))
        }
        "terminal.read" => send::read(w, p),
        "terminal.label" => send::label(w, p),
        "templates.list" => Ok(send::templates(w)),
        "terminal.attach" => {
            let address = p["terminal"].as_str().unwrap_or_default().to_owned();
            if let Some(e) = w.machine_error(split(&address).0) {
                return Err(e);
            }
            let t = w.terminals.get(&address).ok_or_else(|| error("not_found", "not_found"))?;
            if t.record["state"] != "live" {
                return Err(error("finished", "finished"));
            }
            let record = Value::Object(t.record.clone());
            let channel = w.next_channel;
            w.next_channel += 1;
            w.attaches += 1;
            let size = (p["cols"].as_u64().unwrap_or(80) as u16, p["rows"].as_u64().unwrap_or(24) as u16);
            w.channels.insert(channel, Chan { terminal: Some(address.clone()), size });
            if let Some(t) = w.terminals.get_mut(&address) {
                t.viewers.push(channel);
            }
            w.resize(&address);
            w.painted_pending.insert(channel);
            Ok(json!({ "channel": channel, "terminal": record, "resize_notifications": false, "automatic_input": false }))
        }
        "terminal.kill" => {
            let address = p["terminal"].as_str().unwrap_or_default().to_owned();
            w.finish(&address, "killed", None);
            Ok(json!({ "ok": true }))
        }
        "terminal.keep" => Ok(json!({ "ok": true })),
        "doc.get" => Ok(w.document.as_ref().map_or_else(|| json!({ "version": 0, "value": Value::Null }), |(version, value)| json!({ "version": version, "value": value }))),
        "doc.set" => Ok(json!({ "version": 1 })),
        other => Err(error("not_found", &format!("the fake core has no {other}"))),
    }
}

fn run(w: &mut MutexGuard<'_, World>, shared: &Arc<Mutex<World>>, id: &Value, p: &Value) -> Option<Result<Value, Value>> {
    let mut argv: Vec<String> = p["argv"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
    let on = p["on"].as_str().map(str::to_owned);
    if let Some(e) = w.machine_error(on.as_deref()) {
        return Some(Err(e));
    }
    if let Some(name) = p["name"].as_str()
        && w.terminals.values().any(|t| t.record["state"] == "live" && t.record["name"] == name)
    {
        return Some(Err(error("name_taken", &format!("a live terminal is already named \"{name}\""))));
    }
    // `argv[0]` names a template: its command (`sh -c`) runs, and its body and the task are the first message once the program has reported.
    let template = argv.first().and_then(|first| w.options.templates.iter().find(|t| &t.name == first)).cloned();
    let first = template.as_ref().map(|t| send::first_message(t, &argv[1..].join(" ")));
    if let Some(t) = &template {
        argv = vec!["sh".into(), "-c".into(), t.command.clone()];
    }
    // The next free address on that machine (a test may have put terminals of its own there).
    let address = loop {
        let n = w.counters.entry(on.clone()).or_insert(0);
        *n += 1;
        let local = format!("t{n}");
        let candidate = match &on {
            Some(m) => format!("{m}/{local}"),
            None => local,
        };
        if !w.terminals.contains_key(&candidate) {
            break candidate;
        }
    };
    let cwd = p["cwd"].as_str().map(str::to_owned);
    let labels = p["labels"].clone();
    // The wrapper rundr starts an agent in (`$SHELL -ic '"$@"; exec $SHELL -i' $SHELL <agent> <first message>`, or `sh -c …` on another machine; fish has its own script): what runs is what follows it.
    let payload: Vec<String> = if argv.len() > 4 && matches!(argv[1].as_str(), "-ic" | "-c") { argv[4..].to_vec() } else { argv.clone() };
    let mut rec = record(&address, &payload, cwd.as_deref(), &labels, p["keep"] == true);
    let mut term = Term { record: Map::new(), viewers: Vec::new(), sizes: Vec::new(), typed: Vec::new(), screen: Vec::new(), focus_frames: 0, stdin: None, child: None, agent: None, last_key: None, draft: false, delivering: false, held_keys: Vec::new(), last_send: None };
    if on.is_none() && !payload.is_empty() {
        // The program is found by the rule in `fake/program.rs` (a stub of the test's, a folder it owns, a listed system program), never on the caller's `PATH`: a name nobody has is the core's "not found".
        let Some(program) = program::Search::of(&w.options.path).resolve(&payload[0]) else {
            return Some(Err(error("spawn_failed", &format!("{}: not found", payload[0]))));
        };
        let mut command = Command::new(program);
        command.args(&payload[1..]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(dir) = cwd.as_deref().filter(|d| std::path::Path::new(d).is_dir()) {
            command.current_dir(dir);
        }
        // Its environment: the caller's without what could make a stray tool act for the person, a `PATH` of the stubs and the system folders, and the temp dir as `HOME` (`Options::env` says otherwise).
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(program::scrubbed) {
                command.env_remove(name);
            }
        }
        if let Some(path) = program::path_of(&w.options.path) {
            command.env("PATH", path);
        }
        command.env("HOME", std::env::temp_dir());
        for (k, v) in p["env"].as_object().into_iter().flatten() {
            if let (true, Some(v)) = (k != "PATH" && k != "HOME" && !program::scrubbed(k), v.as_str()) {
                command.env(k, v);
            }
        }
        for (k, v) in &w.options.env {
            command.env(k, v);
        }
        command.env("HC_TERMINAL_ID", &address);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return Some(Err(error("spawn_failed", &format!("{}: {e}", payload[0])))),
        };
        term.stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            let (shared, address) = (shared.clone(), address.clone());
            std::thread::Builder::new().name("fake-core-program".into()).spawn(move || output(shared, address, stdout)).ok();
        }
        rec.insert("pid".into(), json!(child.id()));
        term.child = Some(child);
    }
    let parent = p["parent"].as_str().map(str::to_owned);
    let name = p["name"].as_str().map(str::to_owned);
    let no_notify = p["no_notify"] == true;
    rec.insert("name".into(), json!(name));
    rec.insert("parent".into(), json!(parent));
    rec.insert("notify".into(), json!(parent.is_some() && !no_notify));
    rec.insert("template".into(), json!(template.as_ref().map(|t| t.name.clone())));
    term.record = rec;
    let shown = Value::Object(term.record.clone());
    w.terminals.insert(address.clone(), term);
    w.runs.push(Run { address: address.clone(), argv: payload, cwd, labels, on, name, parent, no_notify, template: template.as_ref().map(|t| t.name.clone()), first: first.clone() });
    w.emit("created", &address, shown.clone());
    match first {
        // The first message goes in once the program has reported; the run is answered then.
        Some(text) => {
            let (shared, id, address) = (shared.clone(), id.clone(), address.clone());
            std::thread::Builder::new().name("fake-core-first".into()).spawn(move || send::after_template_run(&shared, &id, &address, &text, shown)).ok();
            None
        }
        None => Some(Ok(shown)),
    }
}

/// A program's output: shown to the viewers, and once it has shown what [`Options::ready`] says, reported as the agent it is.
fn output(shared: Arc<Mutex<World>>, address: String, mut stdout: impl Read) {
    let mut buf = [0u8; 4096];
    loop {
        let n = match stdout.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut w = shared.lock().unwrap_or_else(|e| e.into_inner());
        {
            let Some(t) = w.terminals.get_mut(&address) else { return };
            t.screen.extend_from_slice(&buf[..n]);
        }
        let viewers = w.terminals[&address].viewers.clone();
        let (ready, report) = (w.options.ready.clone(), w.options.report.clone());
        let up = !ready.is_empty() && String::from_utf8_lossy(&w.terminals[&address].screen).contains(&ready);
        for c in viewers {
            w.send(c, DATA, &buf[..n]);
        }
        if let (true, Some(app)) = (up, report) {
            let at = w.now_ms();
            let t = w.terminals.get_mut(&address).expect("checked");
            if t.record["reported"] != true {
                let status = json!({ "state": "idle", "app": app });
                t.record.insert("status".into(), status.clone());
                t.record.insert("status_ms".into(), json!(at));
                t.record.insert("reported".into(), json!(true));
                w.emit("status", &address, json!({ "status": status, "records": {}, "reported": true }));
            }
        }
    }
    let mut w = shared.lock().unwrap_or_else(|e| e.into_inner());
    let code = w.terminals.get_mut(&address).and_then(|t| t.child.as_mut()).and_then(|c| c.wait().ok()).and_then(|s| s.code());
    w.finish(&address, "exited", code);
}

impl World {
    fn finish(&mut self, address: &str, reason: &str, code: Option<i32>) {
        let Some(t) = self.terminals.get_mut(address) else { return };
        if t.record["state"] != "live" {
            return;
        }
        t.record.insert("state".into(), "finished".into());
        t.record.insert("reason".into(), reason.into());
        t.record.insert("exit_code".into(), json!(code));
        t.stdin = None;
        if let Some(child) = t.child.as_mut() {
            let _ = child.kill();
        }
        let viewers = std::mem::take(&mut t.viewers);
        for c in viewers {
            self.send(c, CLOSE, json!({ "reason": reason }).to_string().as_bytes());
            self.channels.remove(&c);
        }
        self.emit("finished", address, json!({ "reason": reason, "exit_code": code, "signal": Value::Null, "finished_ms": 1 }));
    }
}

impl Fake {
    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every byte typed into the terminal through any viewer, in order.
    pub fn typed(&self, address: &str) -> Vec<u8> {
        self.world().terminals.get(address).map(|t| t.typed.clone()).unwrap_or_default()
    }

    /// The terminal's size now.
    pub fn size(&self, address: &str) -> (u16, u16) {
        self.world().terminals.get(address).map(|t| (t.record["cols"].as_u64().unwrap_or(0) as u16, t.record["rows"].as_u64().unwrap_or(0) as u16)).unwrap_or_default()
    }

    /// Every size the program was given since it started, one per change (a resize is a SIGWINCH).
    pub fn size_changes(&self, address: &str) -> Vec<(u16, u16)> {
        self.world().terminals.get(address).map(|t| t.sizes.clone()).unwrap_or_default()
    }

    /// How many viewers are attached to it now.
    pub fn viewers(&self, address: &str) -> usize {
        self.world().terminals.get(address).map_or(0, |t| t.viewers.len())
    }

    /// How many `terminal.attach` calls were made, ever.
    pub fn attaches(&self) -> usize {
        self.world().attaches
    }

    /// How many focus frames viewers sent for it, ever.
    pub fn focus_frames(&self, address: &str) -> usize {
        self.world().terminals.get(address).map_or(0, |t| t.focus_frames)
    }

    /// Every `terminal.run` the app made, in order.
    pub fn runs(&self) -> Vec<Run> {
        self.world().runs.clone()
    }

    /// Every `terminal.send` the app made, in order, as it asked (what `if` it gave, whether it forced).
    pub fn sends(&self) -> Vec<SendCall> {
        self.world().sends.clone()
    }

    /// The program in `address` is blocked on a dialog (`kind`: `permission`, `question` or `auth`).
    pub fn block(&self, address: &str, app: &str, kind: &str) {
        let mut w = self.world();
        let status = json!({ "state": "blocked", "app": app, "kind": kind });
        let at = w.now_ms();
        if let Some(t) = w.terminals.get_mut(address) {
            t.record.insert("status".into(), status.clone());
            t.record.insert("status_ms".into(), json!(at));
            t.record.insert("reported".into(), json!(true));
        }
        w.emit("status", address, json!({ "status": status, "records": {}, "reported": true }));
    }

    /// The layout document `doc.get` answers with (the spaces a window would have made), and its version goes up; a `doc` event tells the subscriber.
    pub fn set_document(&self, value: Value) {
        let mut w = self.world();
        let version = w.document.as_ref().map_or(0, |(v, _)| *v) + 1;
        w.document = Some((version, value));
        w.emit_doc();
    }

    /// The terminal ends (its program exited with code 0): the core no longer lists it as live, and says it finished.
    pub fn end_terminal(&self, address: &str) {
        self.world().finish(address, "exited", Some(0));
    }

    /// The live terminals as `terminal.list` answers.
    pub fn live(&self) -> Value {
        json!({ "terminals": self.world().live() })
    }

    /// A terminal that exists without a program of its own (a remote one, or an agent already running): its record, as `terminal.list` has it.
    pub fn add_terminal(&self, address: &str, argv: &[&str], cwd: &str, labels: Value) {
        let mut w = self.world();
        let argv: Vec<String> = argv.iter().map(|a| (*a).to_owned()).collect();
        let rec = record(address, &argv, Some(cwd), &labels, true);
        let term = Term { record: rec, viewers: Vec::new(), sizes: Vec::new(), typed: Vec::new(), screen: Vec::new(), focus_frames: 0, stdin: None, child: None, agent: None, last_key: None, draft: false, delivering: false, held_keys: Vec::new(), last_send: None };
        let shown = Value::Object(term.record.clone());
        w.terminals.insert(address.to_owned(), term);
        w.emit("created", address, shown);
    }

    /// The program in `address` reports itself (an agent's OSC 7501 report): `app` and `state` (`idle`, `working`, `blocked`).
    pub fn report(&self, address: &str, app: &str, state: &str) {
        let mut w = self.world();
        let status = json!({ "state": state, "app": app });
        let at = w.now_ms();
        if let Some(t) = w.terminals.get_mut(address) {
            // The turn goes up each time the status leaves `working`.
            if t.record["status"]["state"] == "working" && state != "working" {
                let turn = t.record["turn"].as_u64().unwrap_or(0) + 1;
                t.record.insert("turn".into(), json!(turn));
            }
            t.record.insert("status".into(), status.clone());
            t.record.insert("status_ms".into(), json!(at));
            t.record.insert("reported".into(), json!(true));
        }
        w.emit("status", address, json!({ "status": status, "records": {}, "reported": true }));
    }

    /// How soon `terminal.run` is handled from now on: a core that has become slow, or one that never answers.
    pub fn set_run_reply(&self, reply: RunReply) {
        self.world().options.run_reply = reply;
    }

    /// The time the core stamps a report with (`status_ms`): this, instead of the system clock, from now on (a test that pins its own clock).
    pub fn set_clock(&self, ms: i64) {
        self.world().clock = Some(ms);
    }

    /// A program of the test's own behind `address`: its screen is `first` (what a viewer is painted), and what is typed into the terminal goes to `on_input`, which answers with the screen it
    /// paints then (empty: none). Viewers are sent the new screen.
    pub fn drive(&self, address: &str, first: Vec<u8>, on_input: impl FnMut(&[u8]) -> Vec<u8> + Send + 'static) {
        let mut w = self.world();
        let viewers = match w.terminals.get_mut(address) {
            Some(t) => {
                t.screen = first.clone();
                t.agent = Some(Box::new(on_input));
                t.viewers.clone()
            }
            None => return,
        };
        for c in viewers {
            w.send(c, DATA, &first);
        }
    }

    /// The screen of `address` is `paint` from now on (a program that repainted on its own): viewers are sent it, and a viewer that comes is painted with it.
    pub fn paint(&self, address: &str, paint: Vec<u8>) {
        let mut w = self.world();
        let viewers = match w.terminals.get_mut(address) {
            Some(t) => {
                t.screen = paint.clone();
                t.viewers.clone()
            }
            None => return,
        };
        for c in viewers {
            w.send(c, DATA, &paint);
        }
    }

    /// A machine whose connection is down: every call that names it fails with `why`.
    pub fn machine_down(&self, machine: &str, why: &str) {
        self.world().down.insert(machine.to_owned(), why.to_owned());
    }

    pub fn machine_up(&self, machine: &str) {
        self.world().down.remove(machine);
    }

    /// Waits (up to `limit`) until `done` holds of the fake's world: what a test asks of a program that runs on its own threads.
    pub fn wait_until(&self, limit: Duration, done: impl Fn(&Fake) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < limit {
            if done(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done(self)
    }

    /// The program's screen so far, as text.
    pub fn screen(&self, address: &str) -> String {
        self.world().terminals.get(address).map(|t| String::from_utf8_lossy(&t.screen).into_owned()).unwrap_or_default()
    }

    /// The machines a test named, for the app's machine list.
    pub fn machines(&self) -> BTreeSet<String> {
        self.world().options.machines.iter().cloned().collect()
    }
}

