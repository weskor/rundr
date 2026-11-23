//! The loopback endpoint: what is really on the wire when omp is run with tools off for a provider whose own events do not say.
//!
//! omp 19.1.0 reports which tools a request declared (`requestControls.tools` in its `--mode json` events) only for a custom model of an
//! `anthropic-messages` provider whose `compat` sets `supportsMidConversationToolChanges: true`. For any other custom provider the events are silent,
//! so "no tools" cannot be read off them. This module is the other way to know: a minimal HTTP endpoint on `127.0.0.1` that stands in for the
//! provider, answers the fixed probe prompt with `ok`, and records which tools the request it received declared. The probe in [`super::omp`] runs omp
//! against it with the flags, overlay, configuration and environment of the real run (only the model selector differs) and passes only if no request
//! carried a tool of any kind.
//!
//! - **One thread, std only.** A non-blocking `TcpListener` on `127.0.0.1:0`; every connection is read without blocking so a client that connects and
//!   says nothing cannot hold the others up; each request gets one response and the connection is closed. The thread ends when asked
//!   ([`Endpoint::finish`], or dropping the endpoint) or at its hard deadline, whichever is first.
//! - **Three request shapes**, the ones omp 19.1.0 was observed to send and accept an answer to: `anthropic-messages` (`POST …/v1/messages`),
//!   `openai-completions` (`…/v1/chat/completions`) and `openai-responses` (`…/v1/responses`). Each is answered as a server-sent-event stream (omp
//!   always streams) holding one text, `ok`. Any other `api` of a provider is probed through `anthropic-messages` (see [`super::omp`]).
//! - **What counts as a tool.** Every top-level field of the body that carries tool definitions or steers their use ([`TOOL_FIELDS`]: `tools`,
//!   `functions`, `mcp_servers`, `tool_choice`, `function_call`, `web_search_options`, `toolConfig`, `tool_config`), when it is not empty, and a tool
//!   call or tool result in the messages. `tools: []` (what omp sends with tools off) is empty. A body that cannot be read (not JSON, compressed, too
//!   large) is not a request that can be shown to carry none, and fails the probe.
//! - **Names only.** What is kept of a tool is its name (cut to 60 characters); schemas, descriptions and every other value of the body are dropped.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The provider the probe's generated configuration defines.
pub const PROVIDER: &str = "rundr-loopback";

/// The key of that provider: a fixed dummy, which only has to be non-empty. Nothing is sent anywhere it could be used.
pub const DUMMY_KEY: &str = "rundr-loopback-dummy-key";

/// The fields of a request body that carry tool definitions, or choose how they are used. Any of them, not empty, is a tool.
pub const TOOL_FIELDS: [&str; 8] = ["tools", "functions", "mcp_servers", "tool_choice", "function_call", "web_search_options", "toolConfig", "tool_config"];

/// The fields that hold the conversation, where a tool call or a tool result can be.
const HISTORY_FIELDS: [&str; 3] = ["messages", "input", "contents"];

/// A request larger than this is not read.
const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;

/// A connection that has not finished its request after this long is dropped.
const CONNECTION_PATIENCE: Duration = Duration::from_secs(15);

const NAME_CHARS: usize = 60;
const NAMES_KEPT: usize = 20;

/// The request shapes the endpoint answers, named by omp's `api` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    AnthropicMessages,
    OpenaiCompletions,
    OpenaiResponses,
}

impl Shape {
    /// The shape of omp's `api` value, `None` for the ones the endpoint cannot answer.
    pub fn of_api(api: &str) -> Option<Shape> {
        match api {
            "anthropic-messages" => Some(Shape::AnthropicMessages),
            "openai-completions" => Some(Shape::OpenaiCompletions),
            "openai-responses" => Some(Shape::OpenaiResponses),
            _ => None,
        }
    }

    /// omp's `api` value.
    pub fn api(self) -> &'static str {
        match self {
            Shape::AnthropicMessages => "anthropic-messages",
            Shape::OpenaiCompletions => "openai-completions",
            Shape::OpenaiResponses => "openai-responses",
        }
    }

    /// The `baseUrl` of a provider of this shape served on `port` (omp adds the rest of the path).
    pub fn base_url(self, port: u16) -> String {
        match self {
            Shape::AnthropicMessages => format!("http://127.0.0.1:{port}"),
            Shape::OpenaiCompletions | Shape::OpenaiResponses => format!("http://127.0.0.1:{port}/v1"),
        }
    }
}

/// One request the endpoint received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub method: String,
    /// The request target, as sent (path and query).
    pub path: String,
    /// The tools the body carried: names, and the names of the fields that carry them (see [`tools_in`]).
    pub tools: Vec<String>,
    /// Why the body could not be read, when it could not.
    pub unreadable: Option<String>,
}

/// What the endpoint saw by the time it stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The POST requests, in the order they were completed.
    pub requests: Vec<Seen>,
    /// The thread stopped because its deadline passed, not because it was asked to.
    pub deadline_passed: bool,
    /// The thread itself failed (it panicked).
    pub failed: Option<String>,
}

/// A running endpoint. Dropping it stops the thread.
pub struct Endpoint {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Report>>,
}

impl Endpoint {
    /// Binds `127.0.0.1` on a port the system picks and starts serving, for at most `deadline`. `Err` says why that could not be done.
    pub fn start(shape: Shape, deadline: Duration) -> Result<Endpoint, String> {
        Endpoint::start_at(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), shape, deadline)
    }

    /// [`Endpoint::start`] on `addr`, which must be a loopback address (the endpoint answers whoever connects, so it is never open to the network).
    pub fn start_at(addr: SocketAddr, shape: Shape, deadline: Duration) -> Result<Endpoint, String> {
        if !addr.ip().is_loopback() {
            return Err(format!("{} is not a loopback address, and the local endpoint is never opened to the network", addr.ip()));
        }
        let listener = TcpListener::bind(addr).map_err(|err| format!("a local port on {} could not be opened ({err})", addr.ip()))?;
        let port = listener.local_addr().map_err(|err| format!("the local port could not be read back ({err})"))?.port();
        listener.set_nonblocking(true).map_err(|err| format!("the local port could not be made non-blocking ({err})"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let until = Instant::now() + deadline;
        let flag = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("rundr-loopback".to_string())
            .spawn(move || serve(&listener, shape, &flag, until))
            .map_err(|err| format!("the thread of the local endpoint could not be started ({err})"))?;
        Ok(Endpoint { port, stop, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stops the thread and returns what it saw.
    pub fn finish(mut self) -> Report {
        self.stop_and_join()
    }

    fn stop_and_join(&mut self) -> Report {
        self.stop.store(true, Ordering::SeqCst);
        match self.thread.take() {
            Some(thread) => thread.join().unwrap_or_else(|_| Report { requests: Vec::new(), deadline_passed: false, failed: Some("the local endpoint's thread panicked".to_string()) }),
            None => Report { requests: Vec::new(), deadline_passed: false, failed: None },
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// One connection being read.
struct Conn {
    stream: TcpStream,
    buf: Vec<u8>,
    since: Instant,
    continued: bool,
}

/// What reading a connection came to.
enum Polled {
    Pending,
    Closed,
    Request(Request),
}

struct Request {
    method: String,
    target: String,
    body: Result<Vec<u8>, String>,
}

impl Conn {
    fn read(&mut self) -> Polled {
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return Polled::Closed,
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                    if self.buf.len() > MAX_REQUEST_BYTES + 64 * 1024 {
                        return Polled::Request(Request { method: String::new(), target: String::new(), body: Err("it is larger than 8 MiB".to_string()) });
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Polled::Closed,
            }
        }
        match parse(&self.buf) {
            Ok(Parsed::Complete(request)) => Polled::Request(request),
            Ok(Parsed::Incomplete { expects_continue }) => {
                if expects_continue && !self.continued {
                    self.continued = true;
                    let _ = self.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                }
                if self.since.elapsed() > CONNECTION_PATIENCE { Polled::Closed } else { Polled::Pending }
            }
            Err(why) => Polled::Request(Request { method: String::new(), target: String::new(), body: Err(why) }),
        }
    }
}

enum Parsed {
    Complete(Request),
    Incomplete { expects_continue: bool },
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|at| at + from)
}

/// The request in `buf` when all of it is there. `Err` is a request that cannot be read: it is answered and recorded as unreadable.
fn parse(buf: &[u8]) -> Result<Parsed, String> {
    let Some(head_end) = find(buf, b"\r\n\r\n", 0) else {
        return if buf.len() > 64 * 1024 { Err("its header is larger than 64 KiB".to_string()) } else { Ok(Parsed::Incomplete { expects_continue: false }) };
    };
    let head = String::from_utf8_lossy(&buf[..head_end]);
    let mut lines = head.split("\r\n");
    let mut start = lines.next().unwrap_or("").split(' ');
    let (method, target) = (start.next().unwrap_or("").to_string(), start.next().unwrap_or("").to_string());
    if method.is_empty() || target.is_empty() {
        return Err("its first line is not an HTTP request line".to_string());
    }
    let (mut length, mut chunked, mut encoding, mut expects_continue) = (None::<usize>, false, None::<String>, false);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = Some(value.parse().map_err(|_| "its Content-Length is not a number".to_string())?),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            "content-encoding" if !value.eq_ignore_ascii_case("identity") => encoding = Some(value.to_string()),
            "expect" => expects_continue = value.eq_ignore_ascii_case("100-continue"),
            _ => {}
        }
    }
    let body_at = head_end + 4;
    let body = if chunked {
        match dechunk(&buf[body_at..])? {
            Some(body) => body,
            None => return Ok(Parsed::Incomplete { expects_continue }),
        }
    } else {
        let length = length.unwrap_or(0);
        if length > MAX_REQUEST_BYTES {
            return Err("it is larger than 8 MiB".to_string());
        }
        if buf.len() - body_at < length {
            return Ok(Parsed::Incomplete { expects_continue });
        }
        buf[body_at..body_at + length].to_vec()
    };
    let body = match encoding {
        Some(encoding) => Err(format!("its body is compressed ({})", clip(&encoding))),
        None => Ok(body),
    };
    Ok(Parsed::Complete(Request { method, target, body }))
}

/// The body of a chunked request, when all of it is there.
fn dechunk(mut rest: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut body = Vec::new();
    loop {
        let Some(line_end) = find(rest, b"\r\n", 0) else { return Ok(None) };
        let size_text = String::from_utf8_lossy(&rest[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "a chunk size is not a number".to_string())?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            // Trailers (rare) end with a blank line.
            return Ok(if find(rest, b"\r\n", 0).is_some() { Some(body) } else { None });
        }
        if rest.len() < size + 2 {
            return Ok(None);
        }
        body.extend_from_slice(&rest[..size]);
        if body.len() > MAX_REQUEST_BYTES {
            return Err("it is larger than 8 MiB".to_string());
        }
        rest = &rest[size + 2..];
    }
}

fn clip(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(NAME_CHARS).collect()
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        Value::String(text) => text.trim().is_empty(),
        Value::Bool(true) | Value::Number(_) => false,
    }
}

/// The name of one entry of a `tools` or `functions` list: `name`, `function.name`, else its `type`.
fn name_of(item: &Value) -> String {
    let name = item
        .get("name")
        .or_else(|| item.get("function").and_then(|f| f.get("name")))
        .or_else(|| item.get("type"))
        .and_then(Value::as_str)
        .map(clip)
        .filter(|n| !n.is_empty());
    name.unwrap_or_else(|| "(unnamed tool)".to_string())
}

/// Whether a message of the conversation is a tool call or a tool result, in any of the three shapes.
fn tool_message(message: &Value) -> bool {
    let kind = |value: &Value| value.get("type").and_then(Value::as_str).is_some_and(|t| t.contains("tool") || t.contains("function_call"));
    if kind(message) || message.get("tool_calls").is_some_and(|c| !is_empty(c)) || message.get("function_call").is_some_and(|c| !is_empty(c)) {
        return true;
    }
    if message.get("role").and_then(Value::as_str).is_some_and(|r| matches!(r, "tool" | "function" | "toolResult")) {
        return true;
    }
    message.get("content").and_then(Value::as_array).is_some_and(|blocks| blocks.iter().any(kind))
}

/// The tools a request body carries: the name of every entry of a non-empty `tools` or `functions` list, the name of every other non-empty field of
/// [`TOOL_FIELDS`], and `(tool call or result in the messages)`. Names only, in the order met, each once, at most 20.
pub fn tools_in(body: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if names.len() < NAMES_KEPT && !names.contains(&name) {
            names.push(name);
        }
    };
    let Some(fields) = body.as_object() else { return names };
    for field in TOOL_FIELDS {
        let Some(value) = fields.get(field).filter(|v| !is_empty(v)) else { continue };
        match (field, value) {
            ("tools" | "functions", Value::Array(items)) => items.iter().map(name_of).for_each(&mut add),
            _ => add(field.to_string()),
        }
    }
    for field in HISTORY_FIELDS {
        if fields.get(field).and_then(Value::as_array).is_some_and(|messages| messages.iter().any(tool_message)) {
            add("(tool call or result in the messages)".to_string());
        }
    }
    names
}

fn record(request: &Request) -> Option<Seen> {
    // A POST, or anything that could not be read at all: the one thing not recorded is a request that carries no body, such as a GET.
    if request.method != "POST" && request.body.is_ok() {
        return None;
    }
    let (tools, unreadable) = match &request.body {
        Err(why) => (Vec::new(), Some(why.clone())),
        Ok(bytes) => match serde_json::from_slice::<Value>(bytes) {
            Ok(body) if body.is_object() => (tools_in(&body), None),
            Ok(_) => (Vec::new(), Some("its body is JSON but not an object".to_string())),
            Err(_) => (Vec::new(), Some("its body is not JSON".to_string())),
        },
    };
    Some(Seen { method: request.method.clone(), path: clip(&request.target), tools, unreadable })
}

fn serve(listener: &TcpListener, shape: Shape, stop: &AtomicBool, until: Instant) -> Report {
    let mut conns: Vec<Conn> = Vec::new();
    let mut requests: Vec<Seen> = Vec::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            return Report { requests, deadline_passed: false, failed: None };
        }
        if Instant::now() >= until {
            return Report { requests, deadline_passed: true, failed: None };
        }
        let mut busy = false;
        while let Ok((stream, _)) = listener.accept() {
            busy = true;
            if stream.set_nonblocking(true).is_ok() {
                conns.push(Conn { stream, buf: Vec::new(), since: Instant::now(), continued: false });
            }
        }
        let mut waiting = Vec::with_capacity(conns.len());
        for mut conn in conns.drain(..) {
            match conn.read() {
                Polled::Pending => waiting.push(conn),
                Polled::Closed => busy = true,
                Polled::Request(request) => {
                    busy = true;
                    let model = request.body.as_ref().ok().and_then(|b| serde_json::from_slice::<Value>(b).ok()).and_then(|b| b.get("model").and_then(Value::as_str).map(clip));
                    let _ = respond(&mut conn.stream, shape, &request, model.as_deref().unwrap_or("rundr-loopback"));
                    if let Some(seen) = record(&request) {
                        requests.push(seen);
                    }
                }
            }
        }
        conns = waiting;
        if !busy {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

fn respond(stream: &mut TcpStream, shape: Shape, request: &Request, model: &str) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let (status, content_type, body) = if request.body.is_err() {
        ("400 Bad Request", "application/json", json!({ "error": { "message": "the request could not be read" } }).to_string())
    } else if request.method != "POST" {
        ("200 OK", "application/json", json!({ "object": "list", "data": [] }).to_string())
    } else {
        ("200 OK", "text/event-stream", stream_of(shape, model))
    };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()?;
    stream.shutdown(std::net::Shutdown::Both)
}

fn sse(events: &[(&str, Value)]) -> String {
    events.iter().map(|(name, data)| format!("event: {name}\ndata: {data}\n\n")).collect()
}

/// The answer of a streaming request: one text, `ok`, in the events of `shape`.
fn stream_of(shape: Shape, model: &str) -> String {
    match shape {
        Shape::AnthropicMessages => sse(&[
            ("message_start", json!({ "type": "message_start", "message": { "id": "msg_loopback", "type": "message", "role": "assistant", "model": model, "content": [], "stop_reason": null, "stop_sequence": null, "usage": { "input_tokens": 10, "output_tokens": 1 } } })),
            ("content_block_start", json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } })),
            ("content_block_delta", json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "ok" } })),
            ("content_block_stop", json!({ "type": "content_block_stop", "index": 0 })),
            ("message_delta", json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn", "stop_sequence": null }, "usage": { "output_tokens": 2 } })),
            ("message_stop", json!({ "type": "message_stop" })),
        ]),
        Shape::OpenaiCompletions => {
            let chunks = [
                json!({ "id": "chatcmpl-loopback", "object": "chat.completion.chunk", "model": model, "choices": [{ "index": 0, "delta": { "role": "assistant", "content": "ok" }, "finish_reason": null }] }),
                json!({ "id": "chatcmpl-loopback", "object": "chat.completion.chunk", "model": model, "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }], "usage": { "prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12 } }),
            ];
            let mut out: String = chunks.iter().map(|c| format!("data: {c}\n\n")).collect();
            out.push_str("data: [DONE]\n\n");
            out
        }
        Shape::OpenaiResponses => {
            let item = json!({ "type": "message", "id": "msg_loopback", "role": "assistant", "status": "completed", "content": [{ "type": "output_text", "text": "ok", "annotations": [] }] });
            sse(&[
                ("response.created", json!({ "type": "response.created", "response": { "id": "resp_loopback", "object": "response", "status": "in_progress", "model": model, "output": [] } })),
                ("response.output_item.added", json!({ "type": "response.output_item.added", "output_index": 0, "item": { "type": "message", "id": "msg_loopback", "role": "assistant", "status": "in_progress", "content": [] } })),
                ("response.content_part.added", json!({ "type": "response.content_part.added", "item_id": "msg_loopback", "output_index": 0, "content_index": 0, "part": { "type": "output_text", "text": "", "annotations": [] } })),
                ("response.output_text.delta", json!({ "type": "response.output_text.delta", "item_id": "msg_loopback", "output_index": 0, "content_index": 0, "delta": "ok" })),
                ("response.output_text.done", json!({ "type": "response.output_text.done", "item_id": "msg_loopback", "output_index": 0, "content_index": 0, "text": "ok" })),
                ("response.content_part.done", json!({ "type": "response.content_part.done", "item_id": "msg_loopback", "output_index": 0, "content_index": 0, "part": { "type": "output_text", "text": "ok", "annotations": [] } })),
                ("response.output_item.done", json!({ "type": "response.output_item.done", "output_index": 0, "item": item })),
                ("response.completed", json!({ "type": "response.completed", "response": { "id": "resp_loopback", "object": "response", "status": "completed", "model": model, "output": [item], "usage": { "input_tokens": 10, "output_tokens": 2, "total_tokens": 12, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens_details": { "reasoning_tokens": 0 } } } })),
            ])
        }
    }
}
