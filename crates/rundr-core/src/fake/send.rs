//! `terminal.send`, `terminal.wait`, `terminal.read`, `terminal.label`, `templates.list` and a template's first message, as herdr-core 0.1.22 does them: measured on a real, isolated core
//! (experiments against an isolated real core; `crates/rundr-core/examples/send_conformance.rs` runs the same scenarios against this and against a real core and compares).
//!
//! * The text is **pasted**: as a bracketed paste when the program has turned mode 2004 on, else raw; `ESC [ 2 0 1 ~` inside it is taken out and nothing else is (a carriage return, an escape and
//!   a Ctrl-C go through as they are). A **paste gap** later (200 ms) Enter is pressed as a separate write.
//! * It waits for the person first: a **draft** (keys since their last Enter, Ctrl-C or Ctrl-U) holds it until the person sends or clears it, and at most `draft_wait` after their last key; with
//!   no draft it waits for **quiet**, `quiet` after their last key (about 0.9 s on the real core; it was sometimes sooner, `exp6.out`). Keys pressed during the delivery are **held**, then delivered after the Enter.
//! * Refusals, in this order: the machine (`machine_unknown`, `unavailable`), `not_found`, `finished`, `invalid_params` (`if` is `idle` or `working`), `blocked` (a program whose status is `blocked`,
//!   unless `force`, and also when `if` is given), `status_mismatch` (`if` is not the status; a program that never reported is "silent", and is never `idle` or `working`).
//! * The answer is `{ status, started, turn }`: the status word when the text went in (null: the program never reported, the core typed anyway), whether it went `working` within
//!   `started_within` (null for a program that does not report), the turn then, and with `wait` how the turn ended (`WaitResult`).
//! * `terminal.wait` returns at once for a status that is not `working`, waits for one for a `working` program, and for a program that never reported until it exits or the timeout (`ended:
//!   false`, `reason: timeout`). A wait from the caller of a send waits for the turn that send started.
//! * A template run (`argv[0]` names a template) starts the template's command with `sh -c` and sends its body, a blank line and the task as the first message once the program has reported,
//!   within `ready_within`; the answer carries `first_message: { sent, started, turn }` or `{ sent: false, reason }`.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::{World, error, split};

/// How long the fake core waits, as herdr-core does. The defaults are the real core's (a draft holds a send 60 s after the last key, a quiet pause is about a second, the two writes of a
/// delivery are 200 ms apart, "started" is looked at for 3 s, a template's agent has a minute to report); a test shortens them ([`Timing::fast`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub draft_wait: Duration,
    pub quiet: Duration,
    pub paste_gap: Duration,
    pub started_within: Duration,
    pub ready_within: Duration,
}

impl Timing {
    /// What herdr-core 0.1.22 does (`draft_wait = 60` in its config).
    pub const REAL: Timing = Timing { draft_wait: Duration::from_secs(60), quiet: Duration::from_millis(900), paste_gap: Duration::from_millis(200), started_within: Duration::from_secs(3), ready_within: Duration::from_secs(60) };

    /// The same rules a hundred times faster, for a test.
    pub const fn fast() -> Timing {
        Timing { draft_wait: Duration::from_millis(300), quiet: Duration::from_millis(10), paste_gap: Duration::from_millis(20), started_within: Duration::from_millis(60), ready_within: Duration::from_millis(600) }
    }
}

impl Default for Timing {
    fn default() -> Timing {
        Timing::fast()
    }
}

/// A template of the fake core (a file in `templates/` of the real one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateFile {
    pub name: String,
    pub description: String,
    /// What `sh -c` runs.
    pub command: String,
    /// The instructions: the first message is this, a blank line and the task.
    pub body: String,
}

/// One `terminal.send` the app made, as it asked.
#[derive(Clone, Debug, PartialEq)]
pub struct SendCall {
    pub terminal: String,
    pub text: String,
    /// `idle` or `working`.
    pub only_if: Option<String>,
    pub force: bool,
    pub wait: bool,
    pub caller: Option<String>,
}

/// What a person's keys did to the draft: Enter, Ctrl-C and Ctrl-U end one, anything else is one.
pub(super) fn draft_after(mut draft: bool, keys: &[u8]) -> bool {
    for k in keys {
        match k {
            b'\r' | b'\n' | 0x03 | 0x15 => draft = false,
            _ => draft = true,
        }
    }
    draft
}

fn status_word(rec: &Map<String, Value>) -> Option<String> {
    rec.get("status").and_then(|s| s["state"].as_str()).map(str::to_owned)
}

/// The text as the core pastes it: its own paste end taken out, nothing else.
fn pasted(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\u{1b}[201~", "");
    if bracketed { [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~"].concat() } else { text.into_bytes() }
}

/// Whether the program has bracketed paste on, as its output says.
fn bracketed(screen: &[u8]) -> bool {
    let text = String::from_utf8_lossy(screen);
    match (text.rfind("\u{1b}[?2004h"), text.rfind("\u{1b}[?2004l")) {
        (Some(on), Some(off)) => on > off,
        (Some(_), None) => true,
        _ => false,
    }
}

/// The screen's bytes as the text a read gives: escape sequences gone, lines as lines, trailing blanks off.
pub(super) fn plain(screen: &[u8]) -> String {
    let text = String::from_utf8_lossy(screen);
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    for n in chars.by_ref() {
                        if n == '\u{7}' {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            c => out.push(c),
        }
    }
    out.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim_end().to_owned()
}

fn lock(shared: &Arc<Mutex<World>>) -> MutexGuard<'_, World> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

fn reply(shared: &Arc<Mutex<World>>, id: &Value, result: Result<Value, Value>) {
    let message = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    };
    lock(shared).send(0, crate::hc::DATA, message.to_string().as_bytes());
}

/// The refusals that need no waiting, in the core's order; the terminal's record when there is none.
fn refusals(w: &World, address: &str, only_if: Option<&str>, force: bool) -> Result<(), Value> {
    if let Some(e) = w.machine_error(split(address).0) {
        return Err(e);
    }
    let t = w.terminals.get(address).ok_or_else(|| error("not_found", &format!("no terminal \"{address}\"")))?;
    if t.record["state"] != "live" {
        return Err(error("finished", &format!("{address} has finished")));
    }
    if let Some(only) = only_if
        && !["idle", "working"].contains(&only)
    {
        return Err(json!({ "code": -32602, "message": format!("unknown variant `{only}`, expected `idle` or `working`"), "data": { "kind": "invalid_params" } }));
    }
    let word = status_word(&t.record);
    if word.as_deref() == Some("blocked") && !force {
        let kind = t.record["status"]["kind"].as_str().map(|k| format!(" ({k})")).unwrap_or_default();
        return Err(error("blocked", &format!("{address} is blocked{kind}")));
    }
    if let Some(only) = only_if
        && word.as_deref() != Some(only)
    {
        return Err(error("status_mismatch", &format!("{address} is {}, not {only}", word.as_deref().unwrap_or("silent"))));
    }
    Ok(())
}

/// `terminal.send`. `None`: the answer comes later, from a thread, when the text went in.
pub(super) fn send(w: &mut World, shared: &Arc<Mutex<World>>, id: &Value, p: &Value) -> Option<Result<Value, Value>> {
    let address = p["terminal"].as_str().unwrap_or_default().to_owned();
    let text = p["text"].as_str().unwrap_or_default().to_owned();
    let only_if = p["if"].as_str().map(str::to_owned);
    let (force, wait) = (p["force"] == true, p["wait"] == true);
    w.sends.push(SendCall { terminal: address.clone(), text: text.clone(), only_if: only_if.clone(), force, wait, caller: p["caller"].as_str().map(str::to_owned) });
    if let Err(e) = refusals(w, &address, only_if.as_deref(), force) {
        return Some(Err(e));
    }
    let (shared, id) = (shared.clone(), id.clone());
    let (caller, timeout) = (p["caller"].as_str().map(str::to_owned), p["timeout"].as_f64());
    std::thread::Builder::new()
        .name("fake-core-send".into())
        .spawn(move || {
            let result = deliver(&shared, &address, &text, wait, timeout, caller);
            reply(&shared, &id, result);
        })
        .ok();
    None
}

/// Waits for the person, pastes, presses Enter, and says how it went in. Runs on its own thread.
fn deliver(shared: &Arc<Mutex<World>>, address: &str, text: &str, wait: bool, timeout: Option<f64>, caller: Option<String>) -> Result<Value, Value> {
    let timing = lock(shared).options.timing;
    // The person first. A draft holds it until the person sends or clears it (the delivery follows at once: measured, `lab/exp2.out` A and C) and at most `draft_wait` after their last key;
    // with no draft it waits for a quiet pause after their last key.
    let mut was_draft = false;
    loop {
        let w = lock(shared);
        let t = w.terminals.get(address).ok_or_else(|| error("not_found", "gone"))?;
        if t.record["state"] != "live" {
            return Err(error("finished", &format!("{address} has finished")));
        }
        let since = t.last_key.map(|k| k.elapsed());
        was_draft |= t.draft;
        let ready = match since {
            None => true,
            Some(s) if t.draft => s >= timing.draft_wait,
            Some(_) if was_draft => true,
            Some(s) => s >= timing.quiet,
        };
        if ready {
            break;
        }
        drop(w);
        std::thread::sleep(Duration::from_millis(2));
    }
    // A person's draft that was just sent or cleared is given a moment to take effect (`exp2.out`: the paste came 0.2 s after their Enter), so the status in the answer is the one after it.
    if was_draft {
        std::thread::sleep(timing.paste_gap);
    }
    // The paste.
    let (status, turn_in) = {
        let mut w = lock(shared);
        let t = w.terminals.get_mut(address).ok_or_else(|| error("not_found", "gone"))?;
        let (status, turn) = (status_word(&t.record), t.record["turn"].as_u64().unwrap_or(0));
        let paste = pasted(text, bracketed(&t.screen));
        t.delivering = true;
        t.last_send = Some((caller.clone(), turn));
        w.input(address, &paste);
        (status, turn)
    };
    std::thread::sleep(timing.paste_gap);
    // Enter, then the keys that were held.
    {
        let mut w = lock(shared);
        let held = w.terminals.get_mut(address).map(|t| {
            t.delivering = false;
            std::mem::take(&mut t.held_keys)
        });
        let mut bytes = vec![b'\r'];
        bytes.extend(held.unwrap_or_default());
        w.input(address, &bytes);
    }
    // Did it start working? (A program that does not report cannot say.)
    let started = status.is_some().then(|| {
        let begun = Instant::now();
        loop {
            let (working, turn) = {
                let w = lock(shared);
                w.terminals.get(address).map_or((false, 0), |t| (status_word(&t.record).as_deref() == Some("working"), t.record["turn"].as_u64().unwrap_or(0)))
            };
            if working || turn > turn_in {
                return true;
            }
            if begun.elapsed() >= timing.started_within {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let mut result = json!({ "status": status, "started": started, "turn": turn_in });
    if wait {
        result["wait"] = wait_for(shared, address, Some((caller, turn_in)), timeout, None)?;
    }
    Ok(result)
}

/// The wait: until the program is not working, or the turn a send started has ended, or the timeout.
fn wait_for(shared: &Arc<Mutex<World>>, address: &str, after_send: Option<(Option<String>, u64)>, timeout: Option<f64>, output: Option<String>) -> Result<Value, Value> {
    let limit = timeout.map_or(Duration::from_secs(180), Duration::from_secs_f64);
    let begun = Instant::now();
    let seen_before = lock(shared).terminals.get(address).map(|t| String::from_utf8_lossy(&t.screen).len()).unwrap_or(0);
    loop {
        let w = lock(shared);
        let t = w.terminals.get(address).ok_or_else(|| error("not_found", &format!("no terminal \"{address}\"")))?;
        let (word, turn) = (status_word(&t.record), t.record["turn"].as_u64().unwrap_or(0));
        let result = |ended: bool, reason: &str| {
            json!({ "terminal": address, "ended": ended, "reason": reason, "status": word, "turn": turn, "children": [], "exit_code": t.record["exit_code"], "signal": Value::Null })
        };
        if t.record["state"] != "live" {
            return Ok(result(true, "exit"));
        }
        if let Some(needle) = &output
            && plain(&t.screen[seen_before.min(t.screen.len())..]).contains(needle.as_str())
        {
            return Ok(result(true, "output"));
        }
        if matches!(word.as_deref(), Some("blocked" | "error")) {
            return Ok(result(true, "status"));
        }
        let turn_over = match &after_send {
            Some((_, sent_in)) => turn > *sent_in,
            None => word.is_some() && word.as_deref() != Some("working"),
        };
        if turn_over {
            return Ok(result(true, "status"));
        }
        if begun.elapsed() >= limit {
            return Ok(result(false, "timeout"));
        }
        drop(w);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// `terminal.wait`.
pub(super) fn wait(w: &mut World, shared: &Arc<Mutex<World>>, id: &Value, p: &Value) -> Option<Result<Value, Value>> {
    let address = p["terminal"].as_str().unwrap_or_default().to_owned();
    if address.is_empty() {
        return Some(Err(error("needs_target", "which terminal?")));
    }
    if let Some(e) = w.machine_error(split(&address).0) {
        return Some(Err(e));
    }
    let Some(t) = w.terminals.get(&address) else { return Some(Err(error("not_found", &format!("no terminal \"{address}\"")))) };
    let after = p["caller"].as_str().and_then(|c| t.last_send.clone().filter(|(who, _)| who.as_deref() == Some(c)));
    let (shared, id) = (shared.clone(), id.clone());
    let (timeout, output) = (p["timeout"].as_f64(), p["output"].as_str().map(str::to_owned));
    std::thread::Builder::new()
        .name("fake-core-wait".into())
        .spawn(move || {
            let result = wait_for(&shared, &address, after, timeout, output);
            reply(&shared, &id, result);
        })
        .ok();
    None
}

/// `terminal.read`: the screen as text.
pub(super) fn read(w: &World, p: &Value) -> Result<Value, Value> {
    let address = p["terminal"].as_str().unwrap_or_default();
    if let Some(e) = w.machine_error(split(address).0) {
        return Err(e);
    }
    let t = w.terminals.get(address).ok_or_else(|| error("not_found", &format!("no terminal \"{address}\"")))?;
    let how = if p["lines"].as_u64().unwrap_or(0) > 0 { "history" } else { "screen" };
    Ok(json!({ "text": plain(&t.screen), "complete": true, "how": how }))
}

/// `terminal.label`: the labels set (an empty value removes one); the terminal's record.
pub(super) fn label(w: &mut World, p: &Value) -> Result<Value, Value> {
    let address = p["terminal"].as_str().unwrap_or_default().to_owned();
    if let Some(e) = w.machine_error(split(&address).0) {
        return Err(e);
    }
    let Some(labels) = p["labels"].as_object() else { return Err(json!({ "code": -32602, "message": "labels is required", "data": { "kind": "invalid_params" } })) };
    let t = w.terminals.get_mut(&address).ok_or_else(|| error("not_found", &format!("no terminal \"{address}\"")))?;
    let mut now = t.record.get("labels").and_then(Value::as_object).cloned().unwrap_or_default();
    for (k, v) in labels {
        match v.as_str() {
            Some("") | None => {
                now.remove(k);
            }
            Some(v) => {
                now.insert(k.clone(), json!(v));
            }
        }
    }
    t.record.insert("labels".into(), Value::Object(now));
    Ok(Value::Object(t.record.clone()))
}

/// `templates.list`.
pub(super) fn templates(w: &World) -> Value {
    let list: Vec<Value> = w.options.templates.iter().map(|t| json!({ "name": t.name, "description": t.description, "command": t.command })).collect();
    json!({ "templates": list })
}

/// What a template run sends first: its body, a blank line and the task.
pub(super) fn first_message(template: &TemplateFile, task: &str) -> String {
    if task.is_empty() { template.body.clone() } else { format!("{}\n\n{task}", template.body) }
}

/// After a template run: waits for the program to report (within `ready_within`), sends the first message, and answers the run.
pub(super) fn after_template_run(shared: &Arc<Mutex<World>>, id: &Value, address: &str, text: &str, answer: Value) {
    let timing = lock(shared).options.timing;
    let begun = Instant::now();
    let ready = loop {
        if lock(shared).terminals.get(address).is_some_and(|t| status_word(&t.record).is_some()) {
            break true;
        }
        if begun.elapsed() >= timing.ready_within {
            break false;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let mut answer = answer;
    if !ready {
        answer["first_message"] = json!({ "sent": false, "reason": format!("{address} did not report within {} s", timing.ready_within.as_secs_f64()) });
        return reply(shared, id, Ok(answer));
    }
    match deliver(shared, address, text, false, None, None) {
        Ok(sent) => answer["first_message"] = json!({ "sent": true, "started": sent["started"], "turn": sent["turn"] }),
        Err(e) => answer["first_message"] = json!({ "sent": false, "reason": e["message"] }),
    }
    reply(shared, id, Ok(answer));
}
