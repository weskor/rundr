//! The `code` action: JavaScript, run by QuickJS (`rquickjs`) in this process, confined.
//!
//! OpenCode's Code Mode (`packages/core/src/automation/code.ts`, MIT) gives a program `input = { state, now, runs, args, event? }` (also as globals), top-level `await` and `return`,
//! and lets it return nothing or `{ state?, done?, send? }`; its examples run here verbatim. Differences, each on purpose: no model, no `fetch`, no timers, no modules (`import()` fails),
//! no `Date.now()` or `new Date()` but `now` (the clock is `now`: `Date` is fixed to it), `Math.random` seeded from the event's id (deterministic for a given input), and `tools.<ns>.<tool>(...)`
//! is a small fixed catalogue of READ-ONLY helpers ([`CATALOGUE`]), found statically in the program ([`scan`]) and refused when dynamic.
//!
//! Limits ([`LIMITS`]): wall time **2 s**, an operation budget (the interrupt handler is polled every ~10,000 instructions; **500,000 polls**, about 5 billion, which the wall time reaches first on any machine: it is the
//! backstop that does not read a clock), memory **64 MiB** (QuickJS's own
//! allocator: an allocation bomb gets a catchable `out of memory`, the process stays small), a call stack of **512 KiB**, output (the result and the logs) **32 KiB**, **20** tool calls, each answer at most
//! 32 KiB. No file, network, process or environment is reachable: the context has only the language's own objects, and the interrupt and the memory cap apply inside QuickJS's regex engine too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Ctx, Exception, Function, Promise, Runtime, Value};
use serde_json::{Map, Value as Json};

use crate::model::{CodeResult, Event, Ms, iso};

/// The hard limits of one run.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub wall: Duration,
    /// Polls of the interrupt handler (each about 10,000 instructions) before the run is stopped.
    pub polls: u64,
    pub memory: usize,
    pub stack: usize,
    pub output: usize,
    pub tool_calls: usize,
}

pub const LIMITS: Limits = Limits { wall: Duration::from_secs(2), polls: 500_000, memory: 64 << 20, stack: 512 << 10, output: 32 << 10, tool_calls: 20 };

/// The tools a program may call: `(namespace, tool, what it does)`. Every one reads and none writes, posts or runs a process.
pub const CATALOGUE: &[(&str, &str, &str)] = &[
    ("forge", "job_log", "the last lines of the failing job's log: `{ job?: name, lines?: n }` -> text (read-only, capped)"),
    ("forge", "request", "the request the workspace's branch has: `{}` -> `{ request, number, title, state, url, target }`, `state` being `blocked` (failing checks, conflicts or changes requested), `done` (approved) or `idle`; null when it has none"),
    ("forge", "thread", "the thread of the event's comment: `{}` -> `{ file, line, notes: [{ login, body? }] }`; bodies only from allowlisted logins"),
    ("git", "status", "`{}` -> `{ branch, head, target, behindTarget, dirty }`"),
    ("agent", "state", "`{}` -> `{ status, since }` of the workspace's agent"),
];

/// The workspace a script is told it runs in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    pub name: String,
    pub repo: String,
    pub branch: String,
    /// Minutes since the person last typed in the workspace's agent terminal, when known.
    pub away_minutes: Option<u64>,
}

/// What a run is given.
#[derive(Clone, Debug)]
pub struct Input {
    pub state: Json,
    pub now: Ms,
    pub runs: u64,
    pub args: Json,
    pub event: Option<Event>,
    pub space: Space,
    /// What `Math.random` is seeded from: the event's id, else the automation's id and run number.
    pub seed: String,
}

/// A tool call from a program: `(namespace, tool, arguments)`.
pub type ToolFn = Rc<dyn Fn(&str, &str, Json) -> Result<Json, String>>;

/// What a run ended in.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub result: Option<CodeResult>,
    /// `console.log` lines, joined, at most [`Limits::output`] bytes.
    pub logs: Option<String>,
}

/// Why a run failed: never retried, never wakes an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The program does not compile, or a tool call is not static / not in the catalogue.
    Compile(String),
    /// It threw, or a tool failed.
    Error { message: String, logs: Option<String> },
    /// A limit stopped it: wall time, operations, memory, stack, output, tool calls.
    Limit { message: String, logs: Option<String> },
    /// It returned something that is not nothing or `{ state?, done?, send? }`.
    Malformed { message: String, logs: Option<String> },
}

impl Failure {
    /// The words shown as the last output (the logs after them, as OpenCode keeps them): bounded to the output cap.
    pub fn words(&self) -> String {
        let (head, logs) = match self {
            Failure::Compile(m) => (m.clone(), None),
            Failure::Error { message, logs } | Failure::Limit { message, logs } | Failure::Malformed { message, logs } => (message.clone(), logs.clone()),
        };
        bounded(&match logs {
            Some(l) => format!("{head}\n{l}"),
            None => head,
        })
    }
}

/// `text` cut to [`LIMITS`]`.output` bytes at a character boundary, with an ellipsis.
pub fn bounded(text: &str) -> String {
    let max = LIMITS.output;
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max - '\u{2026}'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\u{2026}", &text[..end])
}

// ---- the static scan ------------------------------------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Punct(char),
}

/// Identifiers, strings and punctuation of `code`, comments dropped; template literals are strings whose `${ }` parts are lexed as code.
fn lex(code: &str) -> Vec<Tok> {
    let c: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    // For a template literal: how many `{` are open inside each `${`.
    let mut templates: Vec<usize> = Vec::new();
    let mut i = 0;
    let string = |i: &mut usize, quote: char, out: &mut Vec<Tok>, c: &[char]| {
        let mut s = String::new();
        *i += 1;
        while *i < c.len() && c[*i] != quote {
            if c[*i] == '\\' && *i + 1 < c.len() {
                s.push(c[*i + 1]);
                *i += 2;
                continue;
            }
            s.push(c[*i]);
            *i += 1;
        }
        *i += 1;
        out.push(Tok::Str(s));
    };
    // The text of a template literal from `i` (after the backtick or a closing brace) to its end or its next `${`; true when it ended at a `${`.
    let template_text = |i: &mut usize, c: &[char], out: &mut Vec<Tok>| -> bool {
        let mut s = String::new();
        while *i < c.len() {
            match c[*i] {
                '\\' if *i + 1 < c.len() => {
                    s.push(c[*i + 1]);
                    *i += 2;
                }
                '`' => {
                    *i += 1;
                    out.push(Tok::Str(s));
                    return false;
                }
                '$' if c.get(*i + 1) == Some(&'{') => {
                    *i += 2;
                    out.push(Tok::Str(s));
                    return true;
                }
                ch => {
                    s.push(ch);
                    *i += 1;
                }
            }
        }
        out.push(Tok::Str(s));
        false
    };
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if ch == '"' || ch == '\'' {
            string(&mut i, ch, &mut out, &c);
        } else if ch == '`' {
            i += 1;
            if template_text(&mut i, &c, &mut out) {
                templates.push(0);
            }
        } else if ch == '{' {
            if let Some(depth) = templates.last_mut() {
                *depth += 1;
            }
            out.push(Tok::Punct('{'));
            i += 1;
        } else if ch == '}' {
            match templates.last_mut() {
                Some(0) => {
                    templates.pop();
                    i += 1;
                    if template_text(&mut i, &c, &mut out) {
                        templates.push(0);
                    }
                }
                Some(depth) => {
                    *depth -= 1;
                    out.push(Tok::Punct('}'));
                    i += 1;
                }
                None => {
                    out.push(Tok::Punct('}'));
                    i += 1;
                }
            }
        } else if ch.is_alphanumeric() || ch == '_' || ch == '$' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1;
            }
            out.push(Tok::Ident(c[start..i].iter().collect()));
        } else {
            out.push(Tok::Punct(ch));
            i += 1;
        }
    }
    out
}

/// The tools a program calls, found statically: every `tools.<ns>.<tool>(...)` and `tools["ns"].tool(...)`. A use of `tools` that is not a call of a named tool (it is passed
/// around, indexed by a variable, read through another object) is refused, as OpenCode refuses dynamic tool access; so is a tool that is not in the [`CATALOGUE`].
pub fn scan(code: &str) -> Result<Vec<(String, String)>, String> {
    let toks = lex(code);
    let mut found: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if toks[i] != Tok::Ident("tools".into()) {
            i += 1;
            continue;
        }
        let dynamic = || "dynamic tool access: call tools as tools.<namespace>.<tool>(...), with the names written out".to_owned();
        if i > 0 && toks[i - 1] == Tok::Punct('.') {
            return Err(dynamic());
        }
        // One name: `.name` or `["name"]`.
        let name = |at: usize| -> Option<(String, usize)> {
            match (toks.get(at), toks.get(at + 1)) {
                (Some(Tok::Punct('.')), Some(Tok::Ident(n))) => Some((n.clone(), at + 2)),
                (Some(Tok::Punct('[')), Some(Tok::Str(n))) if toks.get(at + 2) == Some(&Tok::Punct(']')) => Some((n.clone(), at + 3)),
                _ => None,
            }
        };
        let Some((ns, next)) = name(i + 1) else { return Err(dynamic()) };
        let Some((tool, next)) = name(next) else { return Err(dynamic()) };
        if toks.get(next) != Some(&Tok::Punct('(')) {
            return Err(dynamic());
        }
        if !CATALOGUE.iter().any(|(n, t, _)| *n == ns && *t == tool) {
            return Err(format!("unknown tool tools.{ns}.{tool}: the tools are {}", CATALOGUE.iter().map(|(n, t, _)| format!("{n}.{t}")).collect::<Vec<_>>().join(", ")));
        }
        if !found.iter().any(|(n, t)| *n == ns && *t == tool) {
            found.push((ns, tool));
        }
        i = next;
    }
    Ok(found)
}

// ---- the run ----------------------------------------------------------------------------------------------------------------------------------

/// The text before a program's first line, on the same line, so that a position in a message is the program's own line.
const HEAD: &str = "(async function(){";
const FILE: &str = "<program>";

/// OpenCode's `Automation.decodeCodeResult`: nothing, or `{ state?, done?, send? }` with unknown keys an error, a `send` that is one object whose prompt has a word in it, and a
/// `to` that is `{ subagent }` and nothing else.
pub fn decode_result(value: &Json) -> Result<Option<CodeResult>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let Some(object) = value.as_object() else { return Err("An automation must return nothing or { state?, done?, send? }: not an object".into()) };
    if object.get("send").is_some_and(Json::is_null) {
        return Err("An automation must return nothing or { state?, done?, send? }: send is null".into());
    }
    if object.get("done").is_some_and(|d| !d.is_boolean()) {
        return Err("An automation must return nothing or { state?, done?, send? }: done must be true or false".into());
    }
    let result: CodeResult = serde_json::from_value(value.clone()).map_err(|e| format!("An automation must return nothing or {{ state?, done?, send? }}: {e}"))?;
    if let Some(send) = &result.send {
        if send.prompt.trim().is_empty() {
            return Err("An automation must return nothing or { state?, done?, send? }: send.prompt is empty".into());
        }
        if send.to.as_ref().is_some_and(|t| t.subagent.trim().is_empty()) {
            return Err("An automation must return nothing or { state?, done?, send? }: send.to.subagent is empty".into());
        }
    }
    Ok(Some(result))
}

fn position(text: &str) -> Option<(usize, usize)> {
    let at = text.find(&format!("{FILE}:"))? + FILE.len() + 1;
    let rest = &text[at..];
    let line: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = &rest[line.len()..];
    let col: String = after.strip_prefix(':')?.chars().take_while(char::is_ascii_digit).collect();
    Some((line.parse().ok()?, col.parse().ok()?))
}

fn describe(err: CaughtLike) -> String {
    let (message, stack) = (err.message, err.stack);
    let mut out = if message.is_empty() { "Error".to_owned() } else { message };
    if let Some((line, col)) = position(&stack) {
        // The head of the wrapper is on the first line.
        let col = if line == 1 { col.saturating_sub(HEAD.len()).max(1) } else { col };
        out.push_str(&format!("\n    at {FILE}:{line}:{col}"));
    }
    out
}

struct CaughtLike {
    message: String,
    stack: String,
}

fn caught(c: rquickjs::CaughtError<'_>) -> CaughtLike {
    match c {
        rquickjs::CaughtError::Exception(e) => {
            let name = e.get::<_, Option<String>>("name").ok().flatten().filter(|n| !n.is_empty()).unwrap_or_else(|| "Error".to_owned());
            let message = e.message().unwrap_or_default();
            CaughtLike { message: if message.is_empty() { name } else { format!("{name}: {message}") }, stack: e.stack().unwrap_or_default() }
        }
        rquickjs::CaughtError::Value(v) => CaughtLike { message: format!("Thrown: {}", v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| "a value".into())), stack: String::new() },
        rquickjs::CaughtError::Error(e) => CaughtLike { message: e.to_string(), stack: String::new() },
    }
}

/// The JavaScript that sets the globals: `input` and its parts, the seeded `Math.random`, `Date` fixed to `now`, `console.log`, and `tools` for what the program calls.
fn prelude(input: &Input, tools: &[(String, String)]) -> String {
    let mut event = Json::Null;
    if let Some(e) = &input.event {
        let mut o = Map::new();
        o.insert("id".into(), Json::String(crate::text::clean(&e.id, 200)));
        o.insert("timestamp".into(), Json::String(iso(e.time)));
        o.insert("time".into(), Json::from(e.time));
        o.insert("kind".into(), Json::String(e.kind()));
        o.insert("server".into(), Json::String(e.server.clone()));
        o.insert("event".into(), Json::String(e.event.clone()));
        o.insert("data".into(), crate::text::clean_value(&e.data, crate::prompt::STRING_CHARS, crate::prompt::LIST_ITEMS));
        event = Json::Object(o);
    }
    let space = serde_json::json!({ "name": input.space.name, "repo": input.space.repo, "branch": input.space.branch, "awayMinutes": input.space.away_minutes });
    let mut bound = Map::new();
    bound.insert("state".into(), input.state.clone());
    bound.insert("now".into(), Json::from(input.now));
    bound.insert("runs".into(), Json::from(input.runs));
    bound.insert("args".into(), input.args.clone());
    bound.insert("space".into(), space);
    if !event.is_null() {
        bound.insert("event".into(), event);
    }
    let bound = crate::text::canonical(&Json::Object(bound));
    let mut by_ns: Map<String, Json> = Map::new();
    for (ns, tool) in tools {
        if let Some(a) = by_ns.entry(ns.clone()).or_insert_with(|| Json::Array(Vec::new())).as_array_mut() {
            a.push(Json::String(tool.clone()));
        }
    }
    let seed = {
        use sha2::{Digest, Sha256};
        let h = Sha256::digest(input.seed.as_bytes());
        u32::from_le_bytes([h[0], h[1], h[2], h[3]]).max(1)
    };
    format!(
        r#"(function(tool, log) {{
  const bound = {bound};
  for (const k of Object.keys(bound)) globalThis[k] = bound[k];
  if (!('event' in bound)) globalThis.event = undefined;
  globalThis.input = bound;
  let s = {seed} >>> 0;
  Math.random = function() {{ s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; }};
  const NOW = {now}, RealDate = Date;
  function FixedDate(...a) {{ if (!new.target) return new RealDate(NOW).toString(); return a.length ? new RealDate(...a) : new RealDate(NOW); }}
  FixedDate.prototype = RealDate.prototype; FixedDate.now = () => NOW; FixedDate.parse = RealDate.parse; FixedDate.UTC = RealDate.UTC;
  globalThis.Date = FixedDate;
  const text = (v) => typeof v === 'string' ? v : (() => {{ try {{ return JSON.stringify(v); }} catch (e) {{ return String(v); }} }})();
  globalThis.console = {{ log: (...a) => log(a.map(text).join(' ')), info: (...a) => log(a.map(text).join(' ')), warn: (...a) => log(a.map(text).join(' ')), error: (...a) => log(a.map(text).join(' ')) }};
  const catalogue = {tools};
  const t = {{}};
  for (const ns of Object.keys(catalogue)) {{
    t[ns] = {{}};
    for (const name of catalogue[ns]) t[ns][name] = (a) => JSON.parse(tool(ns, name, JSON.stringify(a === undefined ? {{}} : a)));
    Object.freeze(t[ns]);
  }}
  globalThis.tools = Object.freeze(t);
  const ask = (name) => (a) => JSON.parse(tool('ui', name, JSON.stringify(a === undefined ? {{}} : a)));
  globalThis.ui = Object.freeze({{ pick: ask('pick'), input: ask('input') }});
{helpers}
}})"#,
        now = input.now,
        tools = Json::Object(by_ns),
        helpers = crate::helpers::JS,
    )
}

/// Runs `code` once. Never panics on a hostile program: every way it can end is a [`Failure`] or a [`Ran`].
pub fn run(code: &str, input: &Input, tools: ToolFn, limits: &Limits) -> Result<Ran, Failure> {
    let called = scan(code).map_err(Failure::Compile)?;
    let runtime = Runtime::new().map_err(|e| Failure::Compile(format!("the script engine did not start: {e}")))?;
    runtime.set_memory_limit(limits.memory);
    runtime.set_max_stack_size(limits.stack);
    let started = Instant::now();
    let polls = Rc::new(Cell::new(0u64));
    // Time a prompt spent waiting for the person: it is the person's, not the script's (`ui.pick`, `ui.input`).
    let waited: Rc<Cell<Duration>> = Rc::new(Cell::new(Duration::ZERO));
    // 0: running, 1: wall time, 2: operations.
    let stopped = Rc::new(Cell::new(0u8));
    {
        let (polls, stopped, wall, budget, waited) = (polls.clone(), stopped.clone(), limits.wall, limits.polls, waited.clone());
        runtime.set_interrupt_handler(Some(Box::new(move || {
            polls.set(polls.get() + 1);
            if started.elapsed().saturating_sub(waited.get()) > wall {
                stopped.set(1);
                return true;
            }
            if polls.get() > budget {
                stopped.set(2);
                return true;
            }
            false
        })));
    }
    let context = Context::full(&runtime).map_err(|e| Failure::Compile(format!("the script engine did not start: {e}")))?;
    let logs: Rc<RefCell<(Vec<String>, usize)>> = Rc::new(RefCell::new((Vec::new(), 0)));
    let calls = Rc::new(Cell::new(0usize));
    let tool_error: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    let joined = |logs: &Rc<RefCell<(Vec<String>, usize)>>| -> Option<String> {
        let l = logs.borrow();
        (!l.0.is_empty()).then(|| bounded(&l.0.join("\n")))
    };
    let limit_words = |stopped: u8| match stopped {
        1 => Some(format!("Timed out after {} ms", limits.wall.as_millis())),
        2 => Some(format!("Exceeded the operation budget ({} polls of the interrupt, about {} instructions)", limits.polls, limits.polls * 10_000)),
        _ => None,
    };

    let outcome = context.with(|ctx: Ctx<'_>| -> Result<Option<String>, Failure> {
        let tool_calls = calls.clone();
        let cap = limits.tool_calls;
        let tool_error_in = tool_error.clone();
        let waited_in = waited.clone();
        let tool_fn = Function::new(ctx.clone(), move |ctx: Ctx<'_>, ns: String, name: String, args: String| -> rquickjs::Result<String> {
            if tool_calls.get() >= cap {
                *tool_error_in.borrow_mut() = Some(format!("more than {cap} tool calls"));
                return Err(Exception::throw_message(&ctx, &format!("more than {cap} tool calls in one run")));
            }
            tool_calls.set(tool_calls.get() + 1);
            let args: Json = serde_json::from_str(&args).unwrap_or(Json::Null);
            let asked = Instant::now();
            let answer = tools(&ns, &name, args);
            if ns == "ui" {
                waited_in.set(waited_in.get() + asked.elapsed());
            }
            match answer {
                Ok(v) => {
                    let text = v.to_string();
                    if text.len() > LIMITS.output {
                        return Err(Exception::throw_message(&ctx, &format!("tools.{ns}.{name} returned more than {} KiB", LIMITS.output >> 10)));
                    }
                    Ok(text)
                }
                Err(message) => Err(Exception::throw_message(&ctx, &message)),
            }
        })
        .map_err(|e| Failure::Compile(e.to_string()))?;
        let log_sink = logs.clone();
        let output_cap = limits.output;
        let log_fn = Function::new(ctx.clone(), move |line: String| {
            let mut l = log_sink.borrow_mut();
            if l.1 < output_cap {
                l.1 += line.len() + 1;
                l.0.push(line);
            }
        })
        .map_err(|e| Failure::Compile(e.to_string()))?;
        let setup: Function = ctx.eval::<Function, _>(prelude(input, &called)).catch(&ctx).map_err(|e| Failure::Compile(format!("the script engine did not start: {}", caught(e).message)))?;
        setup.call::<_, ()>((tool_fn, log_fn)).catch(&ctx).map_err(|e| Failure::Compile(format!("the script engine did not start: {}", caught(e).message)))?;

        let source = format!("{HEAD}{code}\n}})()");
        let options = options();
        // Every way a run can end badly is one of the limits, a compile error, or an error of the program: said once, whichever step it came from.
        let classify = |c: CaughtLike| -> Failure {
            let lowered = c.message.to_ascii_lowercase();
            if let Some(m) = limit_words(stopped.get()) {
                Failure::Limit { message: m, logs: joined(&logs) }
            } else if lowered.contains("out of memory") {
                Failure::Limit { message: format!("Out of memory (the limit is {} MiB)", limits.memory >> 20), logs: joined(&logs) }
            } else if lowered.contains("stack size") || lowered.contains("stack overflow") {
                Failure::Limit { message: format!("Call stack too deep (the limit is {} KiB)", limits.stack >> 10), logs: joined(&logs) }
            } else if lowered.contains("string too long") || lowered.contains("invalid array length") || lowered.contains("array too long") {
                Failure::Limit { message: format!("{} (a size limit of the engine)", c.message), logs: joined(&logs) }
            } else if let Some(m) = tool_error.borrow().clone() {
                Failure::Limit { message: m, logs: joined(&logs) }
            } else if c.message.starts_with("SyntaxError") {
                Failure::Compile(describe(c))
            } else if lowered.contains("would block") || lowered.contains("dead lock") || lowered.contains("wouldblock") {
                Failure::Error { message: "The program did not finish: it waits for something that cannot happen (no timers, no network)".into(), logs: joined(&logs) }
            } else {
                Failure::Error { message: describe(c), logs: joined(&logs) }
            }
        };
        let promise: Promise = match ctx.eval_with_options::<Promise, _>(source, options).catch(&ctx) {
            Ok(p) => p,
            Err(e) => return Err(classify(caught(e))),
        };
        let value: Value = match promise.finish::<Value>().catch(&ctx) {
            Ok(v) => v,
            Err(e) => return Err(classify(caught(e))),
        };
        match ctx.json_stringify(value).catch(&ctx) {
            Ok(Some(text)) => text.to_string().map(Some).map_err(|e| Failure::Error { message: e.to_string(), logs: joined(&logs) }),
            Ok(None) => Ok(None),
            Err(e) => Err(Failure::Malformed { message: format!("An automation must return nothing or {{ state?, done?, send? }}: the result is not JSON ({})", caught(e).message), logs: joined(&logs) }),
        }
    });
    let text = outcome?;
    let logs = joined(&logs);
    let Some(text) = text else { return Ok(Ran { result: None, logs }) };
    if text.len() > limits.output {
        return Err(Failure::Limit { message: format!("The result is larger than {} KiB", limits.output >> 10), logs });
    }
    let parsed: Json = serde_json::from_str(&text).map_err(|e| Failure::Malformed { message: format!("An automation must return nothing or {{ state?, done?, send? }}: {e}"), logs: logs.clone() })?;
    match decode_result(&parsed) {
        Ok(result) => Ok(Ran { result, logs }),
        Err(message) => Err(Failure::Malformed { message, logs }),
    }
}

/// Checks a program without running it: its tool calls are static and in the catalogue, and it compiles. The tools it calls, on success.
pub fn check(code: &str) -> Result<Vec<(String, String)>, String> {
    let tools = scan(code)?;
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.set_memory_limit(LIMITS.memory);
    runtime.set_max_stack_size(LIMITS.stack);
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    context.with(|ctx: Ctx<'_>| {
        // Compiled inside a function that is never called: a syntax error is reported with its line, and nothing of the program runs.
        let source = format!("(function(){{ return {HEAD}{code}\n}}) }}); 0");
        let options = options();
        match ctx.eval_with_options::<Value, _>(source, options).catch(&ctx) {
            Ok(_) => Ok(tools),
            Err(e) => Err(describe(caught(e))),
        }
    })
}

fn options() -> rquickjs::context::EvalOptions {
    let mut o = rquickjs::context::EvalOptions::default();
    o.strict = false;
    o.filename = Some(FILE.to_owned());
    o
}
