//! One framed connection to herdr-core through `hc connect`: JSON-RPC on
//! channel 0, terminal byte streams on their own channels.

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const HEADER: usize = 9;
pub const DATA: u8 = 0;
pub const CREDIT: u8 = 1;
pub const CLOSE: u8 = 2;
pub const RESIZE: u8 = 3;
pub const FOCUS: u8 = 4;

pub enum Stream {
    Data(Vec<u8>),
    /// The core ended the stream; the payload says why (e.g. the program exited).
    Closed(Value),
    /// The connection to the core dropped. The program is most likely still
    /// running (cores restart and their programs survive), so reattach later.
    Lost,
}

/// Event streams are lines; DATA frame boundaries can fall anywhere in a line.
#[derive(Default)]
pub struct EventLines {
    pending: Vec<u8>,
    /// The last event applied: older ones were in the snapshot.
    seq: u64,
    /// Every terminal the stream describes, in its order (schema/README.md, Events).
    terminals: Vec<Value>,
}

/// What a push changed.
#[derive(Default)]
pub struct Pushed {
    /// A layout document changed, or events were missed: read them again.
    pub docs: bool,
    pub terminals: bool,
}

impl EventLines {
    /// From `events.subscribe`'s reply: its `seq` and `terminals`.
    pub fn new(snapshot: &Value) -> Self {
        let mut terminals = snapshot["terminals"].as_array().cloned().unwrap_or_default();
        terminals.iter_mut().for_each(crate::listing::clean_record);
        EventLines { pending: Vec::new(), seq: snapshot["seq"].as_u64().unwrap_or(0), terminals }
    }

    /// The live terminals, as `terminal.list` puts them.
    pub fn live(&self) -> Value {
        let live: Vec<&Value> = self.terminals.iter().filter(|t| t["state"] == "live").collect();
        json!({ "terminals": live })
    }

    /// [`EventLines::push_at`] at the time of the system clock.
    pub fn push(&mut self, bytes: &[u8]) -> Pushed {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.push_at(bytes, now)
    }

    /// Applies the events in `bytes` as of `now_ms` (milliseconds since the epoch). A `status` event carries no `status_ms`, so when the word changes it is stamped with `now_ms`, the time the event
    /// was heard (a snapshot's own `status_ms` is the core's).
    pub fn push_at(&mut self, bytes: &[u8], now_ms: u64) -> Pushed {
        self.pending.extend_from_slice(bytes);
        let mut consumed = 0;
        let mut pushed = Pushed::default();
        let lines: Vec<Value> = self
            .pending
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| {
                let line = serde_json::from_slice::<Value>(&self.pending[consumed..i]).unwrap_or_default();
                consumed = i + 1;
                line
            })
            .collect();
        self.pending.drain(..consumed);
        for line in lines {
            let p = &line["params"];
            match line["method"].as_str() {
                Some("missed") => {
                    self.terminals = p["terminals"].as_array().cloned().unwrap_or_default();
                    self.terminals.iter_mut().for_each(crate::listing::clean_record);
                    self.seq = p["seq"].as_u64().unwrap_or(self.seq);
                    pushed.docs = true;
                    pushed.terminals = true;
                }
                Some("event") if p["seq"].as_u64().is_none_or(|s| s > self.seq) => {
                    self.seq = p["seq"].as_u64().unwrap_or(self.seq);
                    if p["type"] == "doc" {
                        pushed.docs = true;
                    } else {
                        pushed.terminals |= self.apply(p, now_ms);
                    }
                }
                _ => {}
            }
        }
        pushed
    }

    /// One event's change to the terminal it names (schema/README.md, Events).
    fn apply(&mut self, p: &Value, now_ms: u64) -> bool {
        let (kind, address, data) = (p["type"].as_str().unwrap_or_default(), &p["terminal"], &p["data"]);
        let at = self.terminals.iter().position(|t| &t["address"] == address);
        let whole = match kind {
            "created" | "restarted" => Some(data),
            "labels" => data.get("record"),
            _ => None,
        };
        if let Some(record) = whole {
            let mut record = record.clone();
            crate::listing::clean_record(&mut record);
            match at {
                Some(i) => self.terminals[i] = record,
                None => self.terminals.push(record),
            }
            return true;
        }
        let Some(i) = at else { return false };
        if kind == "removed" {
            self.terminals.remove(i);
            return true;
        }
        let t = &mut self.terminals[i];
        let word_changed = kind == "status" && t["status"]["state"] != data["status"]["state"];
        let mut set = |keys: &[&str]| keys.iter().for_each(|k| t[*k] = data[*k].clone());
        match kind {
            "finished" | "lost" => {
                set(&["reason", "exit_code", "signal", "finished_ms"]);
                t["state"] = if kind == "lost" { "live" } else { "finished" }.into();
                if kind == "lost" {
                    t["pid"] = Value::Null;
                }
                t.as_object_mut().map(|r| r.remove("foreground"));
            }
            "status" => {
                set(&["status", "records", "reported"]);
                if word_changed {
                    t["status_ms"] = now_ms.into();
                }
            }
            "turn" => set(&["turn"]),
            "title" => {
                set(&["title"]);
                crate::listing::clean_record(t);
            }
            "labels" => set(&["labels"]),
            "keep" => set(&["keep"]),
            "size" => set(&["cols", "rows"]),
            "foreground" => t["foreground"] = data.clone(),
            _ => return false,
        }
        true
    }
}

#[derive(Default)]
struct Routes {
    closed: bool,
    replies: HashMap<u64, mpsc::Sender<Result<Value, Value>>>,
    streams: HashMap<u32, async_channel::Sender<Stream>>,
    /// Frames for a channel whose attach reply hasn't been handled yet.
    early: HashMap<u32, Vec<Stream>>,
    /// Channels that were detached: the frames the core still had in flight for them are dropped, not kept for an attach that never comes.
    detached: std::collections::HashSet<u32>,
}

/// The supported core API generation; a generation change requires a matching app update.
pub const GENERATION: u64 = 1;
/// What the app calls on the core: a core without one of them can't run it.
pub const USES: &[&str] = &["terminal.run", "terminal.list", "terminal.kill", "terminal.label", "terminal.attach", "terminal.keep", "doc.get", "doc.set", "events.subscribe"];

#[derive(Debug)]
pub struct RpcError(pub Value);

impl RpcError {
    pub fn kind(&self) -> Option<&str> { self.0.pointer("/data/kind").and_then(Value::as_str) }
}
impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.get("message").and_then(Value::as_str).unwrap_or("core call failed"))?;
        if let Some(hint) = self.0.pointer("/data/hint").and_then(Value::as_str) { write!(f, " ({hint})")?; }
        Ok(())
    }
}
impl std::error::Error for RpcError {}

pub fn error_kind(error: &anyhow::Error) -> Option<&str> {
    error.downcast_ref::<RpcError>().and_then(RpcError::kind)
}

/// Why a running core can't serve this app.
#[derive(Debug, Clone, PartialEq)]
pub enum Mismatch {
    /// Older than the oldest core this app works with: update the core.
    TooOld { have: String, need: String },
    /// A newer generation than this app speaks: update the app.
    Newer { generation: u64 },
    /// It lacks methods the app calls (an unusual build): update the core.
    Missing(Vec<String>),
}

/// The oldest core this app works with (distribution/core-version).
pub fn core_min() -> &'static str {
    include_str!("../distribution/core-version").trim()
}

fn semver(v: &str) -> (u64, u64, u64) {
    let mut p = v.trim().trim_start_matches("hc ").split(['.', '-']).map(|n| n.parse::<u64>().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// Whether a core's hello says it can serve this app.
pub fn check(hello: &Value) -> Result<(), Mismatch> {
    let generation = hello.get("generation").and_then(Value::as_u64).unwrap_or(0);
    if generation > GENERATION {
        return Err(Mismatch::Newer { generation });
    }
    let have = hello.get("version").and_then(Value::as_str).unwrap_or("0.0.0").to_owned();
    if generation < GENERATION || semver(&have) < semver(core_min()) {
        return Err(Mismatch::TooOld { have, need: core_min().to_owned() });
    }
    let methods: Vec<&str> = hello.get("methods").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let missing: Vec<String> = USES.iter().filter(|m| !methods.contains(m)).map(|m| m.to_string()).collect();
    if missing.is_empty() { Ok(()) } else { Err(Mismatch::Missing(missing)) }
}

pub struct Core {
    /// What the core said when we connected (generation, version, methods).
    pub hello: Value,
    /// Frames for the writer thread: a core that stops reading never blocks the caller (the UI).
    writer: mpsc::Sender<Vec<u8>>,
    routes: Arc<Mutex<Routes>>,
    next_id: AtomicU64,
    child: Mutex<Option<Child>>,
    /// Closes when the connection to the core drops.
    lost: async_channel::Receiver<()>,
}

pub struct Attached {
    pub channel: u32,
    pub stream: async_channel::Receiver<Stream>,
    pub terminal: Value,
}

fn encode(channel: u32, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend_from_slice(&channel.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn read_frame(r: &mut impl Read) -> Option<(u32, u8, Vec<u8>)> {
    let mut h = [0u8; HEADER];
    r.read_exact(&mut h).ok()?;
    let channel = u32::from_le_bytes(h[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(h[5..9].try_into().unwrap()) as usize;
    let mut payload = vec![0; len];
    r.read_exact(&mut payload).ok()?;
    Some((channel, h[4], payload))
}

impl Core {
    /// Connects to the user's core (starting it if needed) and switches to framed mode.
    pub fn connect() -> Result<Arc<Core>> {
        let mut child = crate::spawn::command(crate::core_bin::path())
            .arg("connect")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context("cannot run `hc connect`: is herdr-core installed?")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        Core::over(Some(child), stdin, stdout)
    }

    /// Speaks the framed protocol over any pair of streams: `hc connect`'s pipes, or the other end of a test's own core (`crate::fake`). `child` is ended when the connection is dropped.
    pub fn over(child: Option<Child>, mut stdin: impl Write + Send + 'static, stdout: impl Read + Send + 'static) -> Result<Arc<Core>> {
        let mut reader = BufReader::new(stdout);
        stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"hello\",\"params\":{\"framed\":true}}\n")?;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let hello: Value = serde_json::from_str(&line).context("bad hello reply from core")?;
        if let Some(err) = hello.get("error") {
            bail!("core refused hello: {err}");
        }

        let (writer, frames) = mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new().name("hc-writer".into()).spawn(move || {
            while let Ok(frame) = frames.recv() {
                if stdin.write_all(&frame).is_err() {
                    break;
                }
            }
        })?;

        let routes = Arc::new(Mutex::new(Routes::default()));
        let (lost_tx, lost) = async_channel::bounded::<()>(1);
        let core = Arc::new(Core {
            hello: hello.get("result").cloned().unwrap_or(Value::Null),
            writer,
            routes: routes.clone(),
            next_id: AtomicU64::new(1),
            child: Mutex::new(child),
            lost,
        });
        std::thread::Builder::new().name("hc-reader".into()).spawn(move || {
            let _lost_tx = lost_tx;
            while let Some((channel, kind, payload)) = read_frame(&mut reader) {
                let mut r = routes.lock().unwrap();
                if channel == 0 {
                    let Ok(msg) = serde_json::from_slice::<Value>(&payload) else { continue };
                    let Some(id) = msg.get("id").and_then(Value::as_u64) else { continue };
                    if let Some(tx) = r.replies.remove(&id) {
                        let _ = tx.send(match msg.get("error") {
                            Some(e) => Err(e.clone()),
                            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                        });
                    }
                    continue;
                }
                let item = match kind {
                    DATA => Stream::Data(payload),
                    CLOSE => Stream::Closed(serde_json::from_slice(&payload).unwrap_or(Value::Null)),
                    _ => continue,
                };
                let closing = matches!(item, Stream::Closed(_));
                match r.streams.get(&channel) {
                    Some(tx) => {
                        let _ = tx.try_send(item);
                    }
                    // A channel this side detached: what the core still had in flight for it is dropped.
                    None if r.detached.contains(&channel) => {}
                    None => r.early.entry(channel).or_default().push(item),
                }
                if closing {
                    r.streams.remove(&channel);
                }
            }
            // The core went away: tell every pane, and fail calls still waiting.
            let mut r = routes.lock().unwrap();
            r.closed = true;
            for (_, tx) in r.streams.drain() {
                let _ = tx.try_send(Stream::Lost);
            }
            for (_, tx) in r.replies.drain() {
                let _ = tx.send(Err(json!({"message": "lost the core"})));
            }
        })?;
        Ok(core)
    }

    /// Resolves once the connection to the core is gone.
    pub async fn closed(&self) {
        let _ = self.lost.recv().await;
    }

    /// Writes one frame to the core (the connection's own, not `terminal.send`: that is [`Core::send`]).
    pub fn send_frame(&self, channel: u32, kind: u8, payload: &[u8]) {
        let _ = self.writer.send(encode(channel, kind, payload));
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.call_timeout(method, params, Duration::from_secs(10))
    }

    pub fn call_timeout(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut routes = self.routes.lock().unwrap();
            if routes.closed { bail!("{method}: lost the core"); }
            routes.replies.insert(id, tx);
        }
        let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.send_frame(0, DATA, req.to_string().as_bytes());
        match rx.recv_timeout(timeout) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(anyhow::Error::new(RpcError(e)).context(method.to_owned())),
            Err(_) => {
                self.routes.lock().unwrap().replies.remove(&id);
                Err(anyhow!("{method}: no reply from core"))
            },
        }
    }

    /// Starts a program in a new core terminal and returns its address (`tN`).
    /// Starts a terminal, here or on another machine (`on`: its name in `hc machine ls`).
    pub fn run(&self, argv: Vec<String>, cwd: Option<String>, labels: Value, on: Option<&str>) -> Result<String> {
        let env = json!({"TERM": "xterm-256color", "COLORTERM": "truecolor", "TERM_PROGRAM": "herdr"});
        let r = self.call("terminal.run", json!({"argv": argv, "cwd": cwd, "env": env, "labels": labels, "on": on, "keep": true}))?;
        r.get("address")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("terminal.run returned no address: {r}"))
    }

    /// One subscription includes local and forwarded remote events.
    /// The event stream, and its snapshot (`seq`, `terminals`) to apply it to.
    pub fn subscribe(&self) -> Result<(u32, async_channel::Receiver<Stream>, Value)> {
        let result = self.call("events.subscribe", json!({}))?;
        let channel = result["channel"].as_u64().ok_or_else(|| anyhow!("subscription returned no channel"))? as u32;
        let (tx, rx) = async_channel::unbounded();
        let mut r = self.routes.lock().unwrap();
        for item in r.early.remove(&channel).unwrap_or_default() { let _ = tx.try_send(item); }
        r.streams.insert(channel, tx);
        drop(r);
        self.credit(channel, 1024 * 1024);
        Ok((channel, rx, result))
    }

    pub fn attach(&self, terminal: &str, cols: u16, rows: u16, display: Value) -> Result<Attached> {
        self.attach_with_history(terminal, cols, rows, 2000, display)
    }

    /// [`Core::attach`] with `history` lines of scrollback shown first (none for a viewer that only types).
    pub fn attach_with_history(&self, terminal: &str, cols: u16, rows: u16, history: u32, display: Value) -> Result<Attached> {
        let result = self.call("terminal.attach", json!({"terminal": terminal, "cols": cols, "rows": rows, "history": history, "display": display}))?;
        let channel = result["channel"].as_u64().ok_or_else(|| anyhow!("attach returned no channel"))? as u32;
        let (tx, rx) = async_channel::unbounded();
        let mut r = self.routes.lock().unwrap();
        r.detached.remove(&channel);
        for item in r.early.remove(&channel).unwrap_or_default() {
            let _ = tx.try_send(item);
        }
        r.streams.insert(channel, tx);
        Ok(Attached { channel, stream: rx, terminal: result["terminal"].clone() })
    }

    pub fn input(&self, channel: u32, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.send_frame(channel, DATA, bytes);
        }
    }

    pub fn credit(&self, channel: u32, n: usize) {
        self.send_frame(channel, CREDIT, &(n as u32).to_le_bytes());
    }

    pub fn resize(&self, channel: u32, cols: u16, rows: u16) {
        let mut p = cols.to_le_bytes().to_vec();
        p.extend(rows.to_le_bytes());
        self.send_frame(channel, RESIZE, &p);
    }

    pub fn focus(&self, channel: u32, focused: bool) {
        self.send_frame(channel, FOCUS, &[focused as u8]);
    }

    pub fn detach(&self, channel: u32) {
        let mut r = self.routes.lock().unwrap();
        r.streams.remove(&channel);
        r.early.remove(&channel);
        r.detached.insert(channel);
        drop(r);
        self.send_frame(channel, CLOSE, &[]);
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock()
            && let Some(child) = child.as_mut()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Why the core cannot be used, in words a person can act on.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub title: String,
    /// The raw error or the facts (`muted` mono, behind the sentence).
    pub detail: String,
    /// What to do, one sentence with a full stop.
    pub hint: String,
    /// The command whose running is the fix, shown as a block with a copy button.
    pub command: Option<String>,
    /// What rundr can do about it; none: only trying again.
    pub fix: Option<Fix>,
}

/// What the card's button does about a failure, in place of "Try again".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Install herdr-core (`setup`).
    Install,
    /// Update herdr-core (`setup`).
    Update,
    /// A newer rundr, when one is ready.
    Rundr,
}

/// Why rundr can't use the core it found, from the core's hello.
pub fn mismatch_failure(m: &Mismatch) -> Failure {
    match m {
        Mismatch::TooOld { have, need } => Failure {
            title: "The terminal service is too old".into(),
            detail: format!("herdr-core {have} is running; rundr needs {need} or newer."),
            hint: "Update downloads the newest one from releases.herdr.dev and restarts it. Your terminals keep running.".into(),
            command: None,
            fix: Some(Fix::Update),
        },
        Mismatch::Newer { generation } => Failure {
            title: "rundr is too old for the terminal service".into(),
            detail: format!("The service speaks API generation {generation}; this rundr speaks {}.", GENERATION),
            hint: "Update rundr, then try again.".into(),
            command: None,
            fix: Some(Fix::Rundr),
        },
        Mismatch::Missing(methods) => Failure {
            title: "The terminal service lacks what rundr needs".into(),
            detail: format!("It has no {}.", methods.join(", ")),
            hint: "Update the terminal service to a regular release, then try again.".into(),
            command: None,
            fix: None,
        },
    }
}

/// Why connecting failed, as the view shows it.
pub fn connect_failure(error: &anyhow::Error) -> Failure {
    let detail = format!("{error:#}");
    if detail.contains("is herdr-core installed") || detail.contains("No such file") {
        return missing_failure(crate::setup::can_install());
    }
    Failure {
        title: "Couldn\u{2019}t reach the terminal service".into(),
        detail,
        hint: "Another rundr or an older terminal service may be holding the connection. Run this to check, then try again.".into(),
        command: Some("hc server status".into()),
        fix: None,
    }
}

/// There is no herdr-core on this computer. `install`: rundr can get it (`setup::can_install`).
pub fn missing_failure(install: bool) -> Failure {
    Failure {
        title: "The terminal service isn\u{2019}t installed".into(),
        detail: "No herdr-core (hc) was found on this computer.".into(),
        hint: if install {
            "rundr needs herdr-core to run your terminals. Install downloads it from releases.herdr.dev into ~/.local/bin, with this command.".into()
        } else {
            "rundr needs herdr-core to run your terminals. Install it, or add its folder to HERDR_CORE_DIRS, then try again.".into()
        },
        command: install.then(|| crate::setup::INSTALL.to_owned()),
        fix: install.then_some(Fix::Install),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_event_stream_keeps_the_terminals_as_the_core_has_them() {
        let event = |seq: u64, kind: &str, t: &str, data: Value| {
            format!("{}\n", json!({"method": "event", "params": {"seq": seq, "type": kind, "terminal": t, "data": data}}))
        };
        let rec = |a: &str| json!({"address": a, "state": "live", "title": "", "labels": {}, "status": null});
        let mut lines = EventLines::new(&json!({"seq": 5, "terminals": [rec("t1")]}));
        let addresses = |l: &EventLines| l.live()["terminals"].as_array().unwrap().iter().map(|t| t["address"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(addresses(&lines), ["t1"]);
        assert!(!lines.push(event(5, "title", "t1", json!({"title": "old"})).as_bytes()).terminals, "not newer than the snapshot");
        let got = lines.push(format!("{}{}", event(6, "created", "t2", rec("t2")), event(7, "title", "t1", json!({"title": "hi"}))).as_bytes());
        assert!(got.terminals && !got.docs);
        assert_eq!(addresses(&lines), ["t1", "t2"]);
        assert_eq!(lines.live()["terminals"][0]["title"], "hi");
        // What a program or a stranger names a terminal is made safe where it enters, in every way it enters: a snapshot, an event, the whole record of one, a missed batch.
        let hostile = "\u{202e}gnp\u{1b}\n.exe\u{200b}";
        let mut seen = EventLines::new(&json!({"seq": 0, "terminals": [json!({"address": "t1", "state": "live", "title": hostile, "name": hostile})]}));
        let shown = |l: &EventLines, k: &str| l.live()["terminals"][0][k].as_str().unwrap().to_owned();
        assert_eq!((shown(&seen, "title"), shown(&seen, "name")), ("gnp .exe".into(), "gnp .exe".into()));
        seen.push(event(1, "title", "t1", json!({"title": format!("\u{2733} {hostile}")})).as_bytes());
        assert_eq!(shown(&seen, "title"), "gnp .exe");
        seen.push(event(2, "labels", "t1", json!({"record": {"address": "t1", "state": "live", "title": hostile, "name": hostile}})).as_bytes());
        assert_eq!((shown(&seen, "title"), shown(&seen, "name")), ("gnp .exe".into(), "gnp .exe".into()));
        seen.push(format!("{}\n", json!({"method": "missed", "params": {"seq": 9, "terminals": [{"address": "t1", "state": "live", "title": hostile, "name": hostile}]}})).as_bytes());
        assert_eq!((shown(&seen, "title"), shown(&seen, "name")), ("gnp .exe".into(), "gnp .exe".into()));
        lines.push(event(8, "status", "t2", json!({"status": {"state": "working"}, "records": {}, "reported": true})).as_bytes());
        lines.push(event(9, "foreground", "t2", json!({"pid": 7, "name": "vim", "argv": ["vim"], "cwd": "/src"})).as_bytes());
        assert_eq!(lines.live()["terminals"][1]["status"]["state"], "working");
        assert_eq!(lines.live()["terminals"][1]["foreground"]["cwd"], "/src");
        lines.push(event(10, "finished", "t1", json!({"reason": "exited", "exit_code": 0, "signal": null, "finished_ms": 1})).as_bytes());
        assert_eq!(addresses(&lines), ["t2"], "finished: no longer live");
        lines.push(event(11, "removed", "t2", json!({})).as_bytes());
        assert!(addresses(&lines).is_empty());
        let missed = format!("{}\n", json!({"method": "missed", "params": {"seq": 20, "terminals": [rec("t9")]}}));
        let got = lines.push(missed.as_bytes());
        assert!(got.terminals && got.docs, "missed: everything again");
        assert_eq!(addresses(&lines), ["t9"]);
        assert!(lines.push(format!("{}\n", json!({"method": "event", "params": {"seq": 21, "type": "doc"}})).as_bytes()).docs);
    }

    /// A `status` event carries the program's word but no time; the app is told when it changed by the time the event was heard, and a report that repeats the word (a new message, a progress
    /// figure) is not a change. (The core's own `status_ms`, from a snapshot, is kept until the word moves.)
    #[test]
    fn a_status_event_stamps_the_time_the_word_changed_and_a_repeat_of_the_word_does_not() {
        let event = |seq: u64, status: Value| format!("{}\n", json!({"method": "event", "params": {"seq": seq, "type": "status", "terminal": "t1", "data": {"status": status, "records": {}, "reported": true}}}));
        let record = json!({"address": "t1", "state": "live", "title": "", "labels": {}, "status": {"state": "idle", "app": "claude-code"}, "status_ms": 1_000});
        let mut lines = EventLines::new(&json!({"seq": 0, "terminals": [record]}));
        let at = |lines: &EventLines| (lines.live()["terminals"][0]["status"]["state"].clone(), lines.live()["terminals"][0]["status_ms"].clone());
        assert_eq!(at(&lines), (json!("idle"), json!(1_000)), "the snapshot's own time");
        lines.push_at(event(1, json!({"state": "working", "app": "claude-code"})).as_bytes(), 5_000);
        assert_eq!(at(&lines), (json!("working"), json!(5_000)), "the word changed: stamped when it was heard");
        lines.push_at(event(2, json!({"state": "working", "app": "claude-code", "msg": "still going"})).as_bytes(), 9_000);
        assert_eq!(at(&lines), (json!("working"), json!(5_000)), "the same word again is not a change");
        lines.push_at(event(3, json!({"state": "blocked", "kind": "permission", "app": "claude-code"})).as_bytes(), 12_000);
        assert_eq!(at(&lines), (json!("blocked"), json!(12_000)));
        assert_eq!(lines.live()["terminals"][0]["status"]["kind"], "permission");
    }

    #[test]
    fn document_and_missed_events_survive_arbitrary_frame_boundaries() {
        for line in [b"{\"method\":\"event\",\"params\":{\"type\":\"doc\"}}\n".as_slice(), b"{\"method\":\"missed\",\"params\":{\"terminals\":[]}}\n".as_slice()] {
            for at in 1..line.len() {
                let mut lines = EventLines::default();
                assert!(!lines.push(&line[..at]).docs);
                assert!(lines.push(&line[at..]).docs);
                assert!(lines.pending.is_empty());
            }
            let mut lines = EventLines::default();
            let mut refresh = false;
            for chunk in line.chunks(3) { refresh |= lines.push(chunk).docs; }
            assert!(refresh);
        }
        let mut old = EventLines::default();
        old.push(b"{\"method\":\"mis");
        let mut replacement = EventLines::default();
        assert!(replacement.push(b"{\"method\":\"missed\"}\n").docs);
    }

    #[test]
    fn calls_after_disconnect_fail_without_waiting_for_a_reply() {
        let (writer, _frames) = mpsc::channel();
        let (_lost_tx, lost) = async_channel::bounded(1);
        let child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--help").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let core = Core {
            hello: Value::Null,
            writer,
            routes: Arc::new(Mutex::new(Routes { closed: true, ..Default::default() })),
            next_id: AtomicU64::new(1),
            child: Mutex::new(Some(child)),
            lost,
        };
        let start = std::time::Instant::now();
        assert!(core.call("doc.get", json!({"name":"herdr-app"})).unwrap_err().to_string().contains("lost the core"));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(core.routes.lock().unwrap().replies.is_empty());
    }

    #[test]
    fn what_the_core_still_sends_on_a_detached_channel_is_dropped_not_kept_for_an_attach_that_never_comes() {
        let (core, fake) = crate::fake::start(Default::default()).expect("a fake core");
        let t = core.run(vec!["sh".into(), "-c".into(), "i=0; while [ $i -lt 3000 ]; do echo output; i=$((i+1)); sleep 0.002; done".into()], Some("/".into()), json!({}), None).expect("a terminal that prints for a good while");
        for _ in 0..5 {
            let viewer = core.attach_with_history(&t, 200, 120, 0, json!({})).expect("a viewer");
            core.input(viewer.channel, b"x");
            core.detach(viewer.channel);
        }
        assert!(fake.wait_until(Duration::from_secs(5), |f| f.typed(&t).len() == 5 && f.viewers(&t) == 0));
        std::thread::sleep(Duration::from_millis(150));
        let r = core.routes.lock().unwrap();
        assert!(r.early.is_empty() && r.streams.is_empty(), "nothing is kept for the channels that were detached: {} early, {} streams", r.early.len(), r.streams.len());
    }

    fn hello(generation: u64, version: &str, methods: &[&str]) -> Value {
        json!({ "generation": generation, "version": version, "methods": methods })
    }

    #[test]
    fn a_core_serves_the_app_by_generation_version_and_methods() {
        assert_eq!(check(&hello(1, "9.9.9", USES)), Ok(()));
        assert_eq!(check(&hello(1, "0.0.1", USES)), Err(Mismatch::TooOld { have: "0.0.1".into(), need: core_min().into() }));
        assert_eq!(check(&hello(2, "9.9.9", USES)), Err(Mismatch::Newer { generation: 2 }));
        assert_eq!(check(&hello(1, "9.9.9", &["terminal.run"])), Err(Mismatch::Missing(USES[1..].iter().map(|m| m.to_string()).collect())));
        // 0.10 is newer than 0.9 (numbers, not text).
        assert!(semver("0.10.0") > semver("0.9.3"));
    }
}
