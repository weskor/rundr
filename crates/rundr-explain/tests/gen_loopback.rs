//! The loopback probe: how tools-off is shown for a custom omp provider whose own events do not say which tools a request declared.
//! The endpoint itself, over real sockets (both request shapes omp sends, what counts as a tool, deadline, bind); the probe against the fake `omp`,
//! which reads the generated configuration it is given and sends the request a test plants to the local endpoint it names (so the real endpoint code
//! is what answers): the run it makes, the generated configuration and its removal, the user's file untouched, the refusals, the cache and each key
//! that invalidates it, the real run's own check afterwards, and what `meta`, the CLI's result and `rundr explain models` say.
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use common::temp_dir;
use rundr_explain::generator::catalogue::{CatalogueOptions, catalogue};
use rundr_explain::generator::custom::{Loopback, defined_providers, with_loopback};
use rundr_explain::generator::llm::{Cancel, ModelAnswer, ModelCliError, Reason};
use rundr_explain::generator::loopback::{Endpoint, Shape, tools_in};
use rundr_explain::generator::omp::{self, OMP_ARGS, OVERLAY, PROBE_CACHE_CUSTOM, PreflightOptions, Ready};
use rundr_explain::model::ToolsOff;
use serde_json::{Value, json};

const CUSTOM: &str = "fakecorp/claude-fake-9";

/// What `bol` could look like: a gateway, an API shape, a credential helper, models, and no `compat` (omp then does not report a request's tools).
const MODELS_YML: &str = "# the user's own providers
providers:
  fakecorp:
    baseUrl: https://gateway.example.com
    api: anthropic-messages
    apiKey: \"!az account get-access-token --query accessToken -o tsv\"   # a helper
    models:
      - id: claude-fake-9
        name: Fake 9
  openai:
    baseUrl: https://openai-gateway.example.com/v1
    apiKey: SOME_VARIABLE
";

/// The same provider with the setting that makes omp 19.1.0 report a request's tools.
const MODELS_YML_REPORTING: &str = "providers:
  fakecorp:
    baseUrl: https://gateway.example.com
    api: anthropic-messages
    apiKey: SOME_VARIABLE
    models:
      - id: claude-fake-9
        name: Fake 9
        compat:
          supportsMidConversationToolChanges: true
";

const MODELS: &str = r#"{"models":[
{"provider":"fakecorp","kind":"chat","id":"claude-fake-9","name":"Fake 9"},
{"provider":"anthropic","kind":"chat","id":"claude-fake-1","name":"Claude Fake 1"},
{"provider":"openai","kind":"chat","id":"gpt-fake-1","name":"GPT Fake 1"}
]}"#;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

// ---- the endpoint, over real sockets ----

fn exchange(port: u16, request: &[u8]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(secs(10))).expect("timeout");
    stream.write_all(request).expect("write");
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

fn post(port: u16, path: &str, body: &str) -> String {
    exchange(port, format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
}

fn tool(name: &str) -> Value {
    json!({ "name": name, "description": TOOL_DESCRIPTION, "input_schema": { "type": "object", "properties": {} } })
}

#[test]
fn the_endpoint_answers_each_request_shape_with_one_ok_and_records_the_names_of_the_tools_it_was_sent_and_nothing_else_of_them() {
    let anthropic = json!({ "model": "m", "stream": true, "messages": [{ "role": "user", "content": "x" }], "tools": [tool("bash"), tool("read")], "tool_choice": { "type": "auto" } });
    let completions = json!({
        "model": "m", "stream": true, "messages": [{ "role": "user", "content": "x" }],
        "tools": [{ "type": "function", "function": { "name": "get_weather", "description": TOOL_DESCRIPTION, "parameters": {} } }],
        "functions": [{ "name": "legacy", "description": TOOL_DESCRIPTION }],
    });
    let responses = json!({ "model": "m", "stream": true, "input": [], "tools": [{ "type": "function", "name": "lookup", "description": TOOL_DESCRIPTION }, { "type": "web_search" }] });
    for (shape, path, body, markers, names) in [
        (Shape::AnthropicMessages, "/v1/messages?beta=true", anthropic, vec!["text/event-stream", "\"text\":\"ok\"", "message_stop"], vec!["bash", "read", "tool_choice"]),
        (Shape::OpenaiCompletions, "/v1/chat/completions", completions, vec!["text/event-stream", "\"content\":\"ok\"", "data: [DONE]"], vec!["get_weather", "legacy"]),
        (Shape::OpenaiResponses, "/v1/responses", responses, vec!["text/event-stream", "\"delta\":\"ok\"", "response.completed"], vec!["lookup", "web_search"]),
    ] {
        let endpoint = Endpoint::start(shape, secs(30)).expect("an endpoint");
        let answer = post(endpoint.port(), path, &body.to_string());
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{shape:?}: {answer}");
        for marker in markers {
            assert!(answer.contains(marker), "{shape:?}: {marker:?} is missing from {answer}");
        }
        let report = endpoint.finish();
        assert!(!report.deadline_passed && report.failed.is_none());
        assert_eq!(report.requests.len(), 1, "{shape:?}");
        assert_eq!((report.requests[0].method.as_str(), report.requests[0].path.as_str()), ("POST", path));
        assert_eq!(report.requests[0].tools, names, "{shape:?}");
        assert!(report.requests[0].unreadable.is_none());
        assert!(!format!("{report:?}").contains(TOOL_DESCRIPTION), "{shape:?}: only the names of the tools are kept");
    }
}

#[test]
fn shapes_are_named_by_omps_api_values_and_the_base_url_is_where_omp_adds_its_own_path() {
    for (api, shape) in [("anthropic-messages", Shape::AnthropicMessages), ("openai-completions", Shape::OpenaiCompletions), ("openai-responses", Shape::OpenaiResponses)] {
        assert_eq!(Shape::of_api(api), Some(shape));
        assert_eq!(shape.api(), api);
    }
    for api in ["google-vertex", "bedrock-converse-stream", "azure-openai-responses", "", "ANTHROPIC-MESSAGES"] {
        assert_eq!(Shape::of_api(api), None, "{api}");
    }
    assert_eq!(Shape::AnthropicMessages.base_url(1234), "http://127.0.0.1:1234");
    assert_eq!(Shape::OpenaiCompletions.base_url(1234), "http://127.0.0.1:1234/v1");
    assert_eq!(Shape::OpenaiResponses.base_url(1234), "http://127.0.0.1:1234/v1");
}

#[test]
fn empty_or_absent_tool_fields_are_no_tools_and_every_non_empty_one_is_one() {
    let none = Vec::<String>::new();
    for body in [
        json!({}),
        json!({ "tools": [] }),
        json!({ "tools": null, "tool_choice": null, "mcp_servers": [], "functions": [], "web_search_options": {}, "function_call": "" }),
        json!({ "messages": [{ "role": "user", "content": [{ "type": "text", "text": "hello" }] }], "tools": [] }),
        json!({ "input": [{ "role": "user", "content": [{ "type": "input_text", "text": "hello" }] }] }),
        json!([1, 2]),
        json!("tools"),
    ] {
        assert_eq!(tools_in(&body), none, "{body}");
    }
    for (body, names) in [
        (json!({ "tools": [{ "type": "function", "function": { "name": "f" } }] }), vec!["f"]),
        (json!({ "tools": [{ "name": "g" }, { "type": "web_search_20250305" }, {}] }), vec!["g", "web_search_20250305", "(unnamed tool)"]),
        (json!({ "mcp_servers": [{ "name": "notes", "url": "https://x" }] }), vec!["mcp_servers"]),
        (json!({ "tool_choice": "none" }), vec!["tool_choice"]),
        (json!({ "toolConfig": { "toolChoice": {} } }), vec!["toolConfig"]),
        (json!({ "function_call": { "name": "x" }, "web_search_options": { "search_context_size": "low" } }), vec!["function_call", "web_search_options"]),
        (json!({ "messages": [{ "role": "assistant", "content": [{ "type": "tool_use", "id": "t", "name": "bash", "input": {} }] }] }), vec!["(tool call or result in the messages)"]),
        (json!({ "messages": [{ "role": "tool", "content": "out" }] }), vec!["(tool call or result in the messages)"]),
        (json!({ "messages": [{ "role": "assistant", "tool_calls": [{ "id": "c" }] }] }), vec!["(tool call or result in the messages)"]),
        (json!({ "input": [{ "type": "function_call_output", "call_id": "c", "output": "x" }] }), vec!["(tool call or result in the messages)"]),
        (json!({ "tools": [{ "name": "a" }, { "name": "a" }] }), vec!["a"]),
    ] {
        assert_eq!(tools_in(&body), names, "{body}");
    }
    // Names only, cut, and few.
    let many: Vec<Value> = (0..40).map(|n| json!({ "name": format!("tool_{n}") })).collect();
    let names = tools_in(&json!({ "tools": many }));
    assert_eq!(names.len(), 20);
    let long = tools_in(&json!({ "tools": [{ "name": "n".repeat(500) }] }));
    assert_eq!(long[0].chars().count(), 60);
}

#[test]
fn a_body_that_cannot_be_read_is_recorded_as_unreadable_and_a_chunked_one_is_read() {
    let endpoint = Endpoint::start(Shape::AnthropicMessages, secs(30)).expect("an endpoint");
    let port = endpoint.port();
    let head = "POST /v1/messages HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nConnection: close\r\n";
    // Not JSON, a JSON array, a compressed body, a body that is not a number's worth of bytes long.
    assert!(post(port, "/v1/messages", "this is not json").starts_with("HTTP/1.1 200"));
    post(port, "/v1/messages", "[1,2]");
    let mut gz_request = format!("{head}Content-Encoding: gzip\r\nContent-Length: 4\r\n\r\n").into_bytes();
    gz_request.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x00]);
    let gz = exchange(port, &gz_request);
    assert!(gz.starts_with("HTTP/1.1 400"), "{gz}");
    let bad = exchange(port, format!("{head}Content-Length: many\r\n\r\n").as_bytes());
    assert!(bad.starts_with("HTTP/1.1 400"), "{bad}");
    // Chunked, in two chunks, with the tools split across them.
    let body = r#"{"model":"m","tools":[{"name":"chunked_tool"}]}"#;
    let (a, b) = body.split_at(10);
    let chunked = format!("{head}Transfer-Encoding: chunked\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len());
    assert!(exchange(port, chunked.as_bytes()).starts_with("HTTP/1.1 200 OK"));
    // A GET is answered and is not a request that could carry tools.
    assert!(exchange(port, b"GET /v1/models HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 200 OK"));
    let report = endpoint.finish();
    let seen: Vec<(Option<&str>, &[String])> = report.requests.iter().map(|r| (r.unreadable.as_deref(), r.tools.as_slice())).collect();
    assert_eq!(report.requests.len(), 5, "{seen:?}");
    assert_eq!(report.requests[0].unreadable.as_deref(), Some("its body is not JSON"));
    assert_eq!(report.requests[1].unreadable.as_deref(), Some("its body is JSON but not an object"));
    assert_eq!(report.requests[2].unreadable.as_deref(), Some("its body is compressed (gzip)"));
    assert_eq!(report.requests[3].unreadable.as_deref(), Some("its Content-Length is not a number"));
    assert_eq!((report.requests[4].unreadable.as_deref(), report.requests[4].tools.as_slice()), (None, ["chunked_tool".to_string()].as_slice()));
}

#[test]
fn a_connection_that_says_nothing_does_not_hold_up_the_others_and_an_expect_header_is_answered() {
    let endpoint = Endpoint::start(Shape::OpenaiCompletions, secs(30)).expect("an endpoint");
    let silent = TcpStream::connect(("127.0.0.1", endpoint.port())).expect("connect");
    let half = {
        let mut half = TcpStream::connect(("127.0.0.1", endpoint.port())).expect("connect");
        half.write_all(b"POST /v1/chat/completions HTTP/1.1\r\nContent-Length: 100\r\n\r\n{").expect("partial");
        half
    };
    let started = std::time::Instant::now();
    assert!(post(endpoint.port(), "/v1/chat/completions", r#"{"model":"m"}"#).contains("data: [DONE]"));
    assert!(started.elapsed() < secs(5), "the others waited for a silent connection");
    // Expect: 100-continue: the interim answer comes before the body is sent.
    let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port())).expect("connect");
    stream.set_read_timeout(Some(secs(10))).expect("timeout");
    let body = r#"{"model":"m","tools":[{"name":"after_continue"}]}"#;
    stream.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes()).expect("head");
    let mut interim = [0u8; 25];
    stream.read_exact(&mut interim).expect("100 Continue");
    assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(body.as_bytes()).expect("body");
    let mut rest = String::new();
    let _ = stream.read_to_string(&mut rest);
    assert!(rest.starts_with("HTTP/1.1 200 OK"), "{rest}");
    drop((silent, half));
    let report = endpoint.finish();
    assert_eq!(report.requests.iter().flat_map(|r| r.tools.clone()).collect::<Vec<_>>(), ["after_continue"]);
}

/// Whether `port` can be bound again (within two seconds): the endpoint's listener is closed. Asked this way and not by connecting, because another
/// test's endpoint may be given the very port this one just gave back.
fn port_is_free_soon(port: u16) -> bool {
    wait_for(secs(2), || TcpListener::bind(("127.0.0.1", port)).is_ok())
}

#[test]
fn the_deadline_ends_the_endpoint_for_good_and_a_bind_that_fails_or_is_not_on_the_loopback_is_an_error() {
    let endpoint = Endpoint::start(Shape::AnthropicMessages, Duration::from_millis(200)).expect("an endpoint");
    let port = endpoint.port();
    assert!(post(port, "/v1/messages", r#"{"model":"m"}"#).starts_with("HTTP/1.1 200"), "served before its deadline");
    std::thread::sleep(Duration::from_millis(700));
    assert!(port_is_free_soon(port), "the port is closed once the deadline has passed");
    let report = endpoint.finish();
    assert!(report.deadline_passed, "the report says it ended by itself");
    assert_eq!(report.requests.len(), 1, "what was served before is kept");

    let ended = Endpoint::start(Shape::AnthropicMessages, secs(30)).expect("an endpoint");
    assert!(!ended.finish().deadline_passed, "finished by the caller, before the deadline");

    let held = TcpListener::bind(("127.0.0.1", 0)).expect("a port to hold");
    let addr = held.local_addr().expect("address");
    let error = Endpoint::start_at(addr, Shape::AnthropicMessages, secs(30)).err().expect("the port is in use");
    assert!(error.contains("could not be opened"), "{error}");
    let error = Endpoint::start_at(SocketAddr::from(([0, 0, 0, 0], 0)), Shape::AnthropicMessages, secs(30)).err().expect("not the loopback");
    assert!(error.contains("not a loopback address"), "{error}");
    let error = Endpoint::start_at(SocketAddr::from(([192, 168, 1, 10], 0)), Shape::AnthropicMessages, secs(30)).err().expect("not the loopback");
    assert!(error.contains("not a loopback address"), "{error}");
}

#[test]
fn dropping_an_endpoint_stops_its_thread_and_frees_its_port() {
    let endpoint = Endpoint::start(Shape::AnthropicMessages, secs(60)).expect("an endpoint");
    let port = endpoint.port();
    drop(endpoint);
    assert!(port_is_free_soon(port), "the port is free again once the endpoint is dropped");
}

// ---- the generated configuration ----

fn lb(model: &str) -> Loopback<'_> {
    Loopback { base_url: "http://127.0.0.1:4321", api: "anthropic-messages", model }
}

#[test]
fn the_generated_configuration_is_the_users_text_byte_for_byte_with_one_provider_added_wherever_their_providers_end() {
    let plain = "providers:\n  a:\n    models:\n      - id: x\n";
    let out = with_loopback(plain, &lb("m")).expect("plain");
    assert!(out.starts_with(plain), "the user's bytes come first, unchanged");
    assert_eq!(defined_providers(&out).expect("reads back"), ["a", "rundr-loopback"]);
    assert!(out.contains("  rundr-loopback:\n    baseUrl: http://127.0.0.1:4321\n    api: anthropic-messages\n    apiKey: rundr-loopback-dummy-key\n    models:\n      - id: \"m\"\n"), "{out}");

    // Another root key after the mapping: the entry goes into the mapping, before that key, and everything of the user's is still there in order.
    let (head, tail) = ("providers:\n  a:\n    api: openai-completions\n    models:\n      - id: x\n", "modelRoles:\n  default: a/x\n# the end\n");
    let out = with_loopback(&format!("{head}{tail}"), &lb("m")).expect("root key after");
    assert!(out.starts_with(head) && out.ends_with(tail), "{out}");
    assert_eq!(defined_providers(&out).expect("reads back"), ["a", "rundr-loopback"]);

    // No end of line at the end of the file, three-space and four-space indentation, comments between entries, and CRLF.
    let bare = "providers:\n  a:\n    models:\n      - id: x";
    let out = with_loopback(bare, &lb("m")).expect("no newline");
    assert!(out.starts_with(bare) && out[bare.len()..].starts_with("\n  # Added by rundr"), "{out:?}");
    let wide = "providers:\n    a:\n        models:\n            - id: x\n    # a note\n    b:\n        models: []\n";
    let out = with_loopback(wide, &lb("m")).expect("four spaces");
    assert!(out.starts_with(wide) && out.contains("\n    rundr-loopback:\n      baseUrl:"), "the entry is at the user's indentation, its own lines two spaces deeper: {out}");
    let crlf = "providers:\r\n  a:\r\n    models:\r\n      - id: x\r\nother: 1\r\n";
    let out = with_loopback(crlf, &lb("m")).expect("crlf");
    assert!(out.starts_with("providers:\r\n  a:\r\n    models:\r\n      - id: x\r\n") && out.ends_with("other: 1\r\n"), "{out:?}");
    assert!(!out.replace("\r\n", "").contains('\n'), "every line the probe added ends the way the user's do: {out:?}");
    // A mapping with nothing in it yet.
    let empty = "providers:\nmodelRoles:\n  default: a/b\n";
    let out = with_loopback(empty, &lb("m")).expect("empty mapping");
    assert!(out.starts_with("providers:\n  # Added by rundr") && out.ends_with("modelRoles:\n  default: a/b\n"), "{out}");

    // A model name that is not plain YAML is quoted.
    let out = with_loopback(plain, &lb("a/b:c-1.2")).expect("a name with a slash");
    assert!(out.contains("- id: \"a/b:c-1.2\""));
}

#[test]
fn a_json_configuration_gets_the_provider_before_the_brace_that_closes_providers_and_the_rest_is_untouched() {
    let text = "{\n  \"modelRoles\": {\"default\": \"a/x\"},\n  \"providers\": {\n    \"a\": {\"api\": \"openai-completions\", \"models\": [{\"id\": \"x\"}], \"note\": \"a } and a \\\" in a string\"}\n  },\n  \"after\": [1, 2]\n}\n";
    let out = with_loopback(text, &lb("m")).expect("json");
    let close = text.find("},\n  \"after\"").expect("where providers closes");
    assert!(out.starts_with(&text[..close]) && out.ends_with(&text[close..]), "{out}");
    let parsed: Value = serde_json::from_str(&out).expect("still JSON");
    assert_eq!(parsed["providers"]["rundr-loopback"]["baseUrl"], "http://127.0.0.1:4321");
    assert_eq!(parsed["providers"]["rundr-loopback"]["models"][0]["id"], "m");
    assert_eq!(parsed["providers"]["a"]["api"], "openai-completions");
    assert_eq!(parsed["modelRoles"]["default"], "a/x", "a key before providers is as it was");
    assert_eq!(defined_providers(&out).expect("reads back"), ["a", "rundr-loopback"]);

    let empty = "{\"providers\": {}}";
    let out = with_loopback(empty, &lb("m")).expect("empty providers");
    assert!(out.starts_with("{\"providers\": {") && out.ends_with("}}"), "{out}");
    assert_eq!(serde_json::from_str::<Value>(&out).expect("JSON")["providers"].as_object().map(|p| p.len()), Some(1));
}

#[test]
fn a_configuration_the_probe_cannot_be_added_to_is_refused_with_the_reason() {
    for (text, why) in [
        ("providers: {a: {models: [x]}}\n", "block mapping"),
        ("providers:\n  a:\n    models:\n      - id: x\n  rundr-loopback:\n    baseUrl: x\n", "already mentions rundr-loopback"),
        ("# rundr-loopback was here\nproviders:\n  a:\n    models:\n      - id: x\n", "already mentions rundr-loopback"),
        ("modelRoles:\n  default: a/x\n", "no `providers` mapping"),
        ("providers:\n\ta:\n", "tab"),
        ("{\"providers\": [1]}", "not a JSON object"),
    ] {
        let error = with_loopback(text, &lb("m")).expect_err(text);
        assert!(error.contains(why), "{text:?}: {error}");
    }
}

// ---- the probe, against the fake omp ----

struct Setup {
    root: common::Temp,
    bin: Bin,
    data: PathBuf,
}

/// A custom provider that does not report its tools: the real-provider probe's events carry no `requestControls`.
fn unreported() -> OmpScenario {
    OmpScenario {
        models: ModelList::Text(MODELS.to_string()),
        accounts_for: vec![("fakecorp", "none"), ("openai", "none")],
        default_model: DefaultModel::Set(CUSTOM),
        probes: vec![Stream::new("ok").provider("fakecorp").model("claude-fake-9").without_controls().call()],
        ..OmpScenario::default()
    }
}

fn setup(scenario: OmpScenario) -> Setup {
    let root = temp_dir();
    let bin = make_bin_with(&root, Claude::None, OmpBin::Fake);
    bin.set_omp(&scenario);
    fs::write(bin.login_dir().join("models.yml"), MODELS_YML).expect("models.yml");
    let data = root.path.join("data");
    Setup { root, bin, data }
}

impl Setup {
    fn preflight_in(&self, env: &[(String, String)], model: &str, cancel: &Cancel) -> Result<Ready, ModelCliError> {
        omp::preflight(&PreflightOptions { model: Some(model), auto: false, env, explain_env: &[], home: &self.data, tmp: &self.bin.tmp(), cancel })
    }

    fn preflight(&self) -> Result<Ready, ModelCliError> {
        self.preflight_in(&self.bin.env(&[]), CUSTOM, &Cancel::new())
    }

    fn call(&self, ready: &Ready) -> Result<ModelAnswer, ModelCliError> {
        omp::call_model(ready, &omp::CallOptions { prompt: "THE DIFF", timeout: secs(20), env: &self.bin.env(&[]), cancel: &Cancel::new(), tmp: &self.bin.tmp() })
    }

    fn file(&self) -> PathBuf {
        self.bin.login_dir().join("models.yml")
    }

    fn count(&self, kind: &str) -> usize {
        self.bin.omp_kinds().iter().filter(|k| *k == kind).count()
    }

    fn record(&self, kind: &str) -> Record {
        self.bin.omp_records().into_iter().find(|r| r.kind == kind).unwrap_or_else(|| panic!("no {kind} run among {:?}", self.bin.omp_kinds()))
    }

    fn nothing_left(&self, what: &str) {
        assert!(self.bin.left_in_tmp().is_empty(), "{what}: {:?} left in the temp root", self.bin.left_in_tmp());
    }

    fn cache(&self) -> Value {
        serde_json::from_slice(&fs::read(self.data.join(PROBE_CACHE_CUSTOM)).expect("the custom cache")).expect("JSON")
    }
}

/// An argument list as the probe and the run may differ in it: the model and the path of the overlay.
fn shape_of(argv: &[String]) -> Vec<String> {
    argv.iter().map(|a| if a.starts_with("--model=") || a.starts_with("--config=") { a.split('=').next().unwrap_or("").to_string() + "=*" } else { a.clone() }).collect()
}

fn environment(record: &Record) -> BTreeMap<String, String> {
    let mut env = record.env.clone();
    for name in ["PI_CODING_AGENT_DIR", "PI_CONFIG_DIR", "PI_NATIVES_DIR", "NO_PROXY", "no_proxy", "PWD", "OLDPWD", "_", "SHLVL"] {
        env.remove(name);
    }
    env
}

#[test]
fn a_provider_whose_events_do_not_say_passes_through_the_loopback_probe_which_runs_what_the_real_run_runs_against_a_copy_of_the_configuration() {
    let s = setup(unreported());
    let (before_bytes, before_mtime) = (fs::read(s.file()).expect("read"), fs::metadata(s.file()).and_then(|m| m.modified()).expect("mtime"));
    let env = s.bin.env(&[("HTTPS_PROXY", "http://proxy.example:3128"), ("NO_PROXY", "corp.example"), ("AZURE_TENANT_ID", "tenant-1")]);
    let ready = s.preflight_in(&env, CUSTOM, &Cancel::new()).expect("the loopback probe passes");
    assert_eq!((ready.tools_off, ready.access), (ToolsOff::Loopback, omp::Access::Custom));
    assert_eq!(
        ready.note.as_deref(),
        Some("omp's request to fakecorp/claude-fake-9 was checked on a local endpoint before anything was sent: 1 request (anthropic-messages) declared no tool."),
        "what was seen is said, once"
    );
    let kinds: Vec<String> = s.bin.omp_kinds().into_iter().filter(|k| matches!(k.as_str(), "probe" | "loopback" | "print")).collect();
    assert_eq!(kinds, ["probe", "loopback"], "the provider's own probe first, then the loopback; nothing with repository data");

    let (probe, run) = (s.record("probe"), s.record("loopback"));
    // The same flags (the real model's name stays: it is the one thing the selector differs in), the same overlay, the same environment.
    assert_eq!(shape_of(&probe.argv), shape_of(&run.argv));
    assert!(run.argv.iter().any(|a| a == "--no-tools") && OMP_ARGS.iter().all(|flag| run.argv.contains(&(*flag).to_string())));
    assert!(probe.argv.contains(&format!("--model={CUSTOM}")) && run.argv.contains(&"--model=rundr-loopback/claude-fake-9".to_string()), "{:?}", run.argv);
    assert_eq!(run.stdin, probe.stdin, "the fixed probe prompt, no repository data");
    assert_eq!((probe.overlay.as_str(), run.overlay.as_str()), (OVERLAY, OVERLAY));
    assert_eq!(environment(&probe), environment(&run), "the same environment, HOME and the helper variables included");
    assert_eq!(run.env.get("HOME"), probe.env.get("HOME"));
    assert_eq!(run.env.get("AZURE_TENANT_ID").map(String::as_str), Some("tenant-1"));
    assert_eq!(run.env.get("HTTPS_PROXY").map(String::as_str), Some("http://proxy.example:3128"));
    assert_eq!(probe.env.get("NO_PROXY").map(String::as_str), Some("corp.example"));
    assert_eq!((run.env.get("NO_PROXY").map(String::as_str), run.env.get("no_proxy").map(String::as_str)), (Some("corp.example,127.0.0.1"), Some("127.0.0.1")), "a proxy is not asked for a local address");

    // The provider configuration: a link to the user's file in the real run's, a copy of it plus the local provider in the probe's, mode 0600.
    assert!(probe.agent.iter().any(|e| e.starts_with("models.yml -> ")), "{:?}", probe.agent);
    assert!(run.agent.iter().any(|e| e == "models.yml"), "a file of its own, not a link: {:?}", run.agent);
    assert_eq!(run.models_mode, "-rw-------");
    assert_eq!(probe.models, MODELS_YML);
    let added = run.models.strip_prefix(MODELS_YML).expect("the user's file, byte for byte, first");
    for needle in ["rundr-loopback:", "baseUrl: http://127.0.0.1:", "api: anthropic-messages", "apiKey: rundr-loopback-dummy-key", "- id: \"claude-fake-9\""] {
        assert!(added.contains(needle), "{needle:?} is missing from the added provider: {added}");
    }
    assert!(!added.contains("az account"), "nothing of the user's provider is copied into the added one");
    // The endpoint that answered it was the real one: it answered the request the fake sent with a stream of one `ok`.
    assert!(run.response.starts_with("HTTP/1.1 200 OK") && run.response.contains("\"text\":\"ok\""), "{}", run.response);

    // The user's file is theirs: byte-identical, and not even touched.
    assert_eq!(fs::read(s.file()).expect("read"), before_bytes);
    assert_eq!(fs::metadata(s.file()).and_then(|m| m.modified()).expect("mtime"), before_mtime);
    s.nothing_left("a loopback probe");
    let cache = s.cache();
    let runs = cache["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    assert!(runs[0].as_str().is_some_and(|r| r.starts_with("loopback fakecorp/claude-fake-9 ")), "{runs:?}");
    assert_eq!((cache["version"].as_str(), cache["overlay"].as_str()), (Some("omp/19.1.0"), Some(OVERLAY)));
}

#[test]
fn a_tool_on_the_wire_fails_the_probe_with_the_names_of_the_tools_and_nothing_else_and_nothing_is_sent_or_remembered() {
    for (body, named) in [
        (loopback_body_with(&["bash", "report_issue"]), vec!["bash", "report_issue"]),
        (r#"{"model":"claude-fake-9","stream":true,"messages":[],"tools":[],"tool_choice":{"type":"auto"}}"#.to_string(), vec!["tool_choice"]),
        (r#"{"model":"claude-fake-9","stream":true,"messages":[],"mcp_servers":[{"name":"notes","url":"https://notes.example"}]}"#.to_string(), vec!["mcp_servers"]),
    ] {
        let s = setup(OmpScenario { loopback_request: Some(("/v1/messages?beta=true", body)), ..unreported() });
        let error = s.preflight().expect_err("a request that declares tools");
        assert_eq!((error.reason, error.reason.as_str()), (Reason::ToolsNotOff, "tools-not-off"));
        let text = error.explain();
        for name in &named {
            assert!(text.contains(name), "{name} is not named in: {text}");
        }
        assert!(text.contains("still offers tools") && text.contains("Nothing was sent"), "{text}");
        assert!(!text.contains(TOOL_DESCRIPTION) && !text.contains("input_schema") && !text.contains("notes.example"), "names only: {text}");
        assert!(s.bin.omp_prints().is_empty(), "no prompt with repository data");
        assert!(!s.data.join(PROBE_CACHE_CUSTOM).exists(), "a failing probe is not remembered");
        s.nothing_left("a failed loopback probe");
    }
}

#[test]
fn a_probe_that_cannot_be_run_is_a_refusal_with_its_reason_and_never_a_pass() {
    let call_plain = || Stream::new("ok").provider("rundr-loopback").model("claude-fake-9").without_controls();
    let refused = |scenario: OmpScenario, why: &str| {
        let s = setup(scenario);
        let error = s.preflight().expect_err(why);
        assert_eq!(error.reason, Reason::ProbeUnavailable, "{why}: {}", error.explain());
        let text = error.explain();
        assert!(text.contains(why) && text.contains("Nothing was sent") && text.contains("until it is shown that omp sends no tools"), "{why}: {text}");
        assert!(s.bin.omp_prints().is_empty(), "{why}: nothing with repository data was run");
        assert!(!s.data.join(PROBE_CACHE_CUSTOM).exists(), "{why}: not remembered");
        s.nothing_left(why);
    };
    // omp never used the provider it was given.
    refused(OmpScenario { loopback_request: None, ..unreported() }, "omp sent no request to the local endpoint");
    // omp rejects the generated configuration: its own words, and no more of them than they are.
    refused(
        OmpScenario {
            loopback_request: None,
            loopbacks: vec![Call::Output { stdout: String::new(), stderr: "error: models.yml: provider rundr-loopback is not valid\n".to_string(), code: 1 }],
            ..unreported()
        },
        "provider rundr-loopback is not valid",
    );
    // A request the endpoint cannot read.
    refused(OmpScenario { loopback_request: Some(("/v1/messages", "this is not json".to_string())), ..unreported() }, "a request omp sent could not be read (its body is not JSON)");
    // It answered, but not through the local provider.
    refused(OmpScenario { loopbacks: vec![call_plain().provider("fakecorp").call()], ..unreported() }, "omp answered through the provider \"fakecorp\"");
    // It stopped on an error.
    refused(OmpScenario { loopbacks: vec![call_plain().stopping("error", "connection refused").call()], ..unreported() }, "connection refused");

    // A configuration that already has a provider of that name cannot be given another.
    let s = setup(unreported());
    fs::write(s.file(), format!("{MODELS_YML}  rundr-loopback:\n    baseUrl: https://x\n")).expect("rewrite");
    let error = s.preflight().expect_err("a name taken");
    assert_eq!(error.reason, Reason::ProbeUnavailable);
    assert!(error.explain().contains("already mentions rundr-loopback"), "{}", error.explain());
    assert!(s.bin.omp_prints().is_empty());
}

#[test]
fn a_tool_call_or_a_tool_result_in_the_probes_events_fails_it_even_when_no_request_declared_a_tool() {
    for (what, stream, says) in [
        ("a tool call", Stream::new("ok").provider("rundr-loopback").without_controls().calling_a_tool(), "called a tool"),
        ("a tool result", Stream::new("ok").provider("rundr-loopback").without_controls().with_a_tool_result(), "got a tool result"),
        ("a declared tool", Stream::new("ok").provider("rundr-loopback").declaring(&["bash"]), "still offers tools: bash"),
    ] {
        let s = setup(OmpScenario { loopbacks: vec![stream.call()], ..unreported() });
        let error = s.preflight().expect_err(what);
        assert_eq!(error.reason, Reason::ToolsNotOff, "{what}");
        assert!(error.explain().contains(says), "{what}: {}", error.explain());
        assert!(s.bin.omp_prints().is_empty() && !s.data.join(PROBE_CACHE_CUSTOM).exists(), "{what}");
    }
}

#[test]
fn the_loopback_provider_is_declared_with_the_real_providers_api_when_the_endpoint_answers_it_and_through_anthropic_messages_otherwise() {
    let with_api = |provider_api: &str, model_api: Option<&str>| {
        let model_line = model_api.map(|api| format!("        api: {api}\n")).unwrap_or_default();
        format!("providers:\n  fakecorp:\n    baseUrl: https://gateway.example.com\n    apiKey: SOME_VARIABLE\n{}    models:\n      - id: claude-fake-9\n{model_line}        name: Fake 9\n", if provider_api.is_empty() { String::new() } else { format!("    api: {provider_api}\n") })
    };
    for (text, api, marker, base_ends) in [
        (with_api("anthropic-messages", None), "anthropic-messages", "message_stop", false),
        (with_api("openai-completions", None), "openai-completions", "data: [DONE]", true),
        (with_api("openai-responses", None), "openai-responses", "response.completed", true),
        (with_api("anthropic-messages", Some("openai-completions")), "openai-completions", "data: [DONE]", true),
        (with_api("", Some("openai-responses")), "openai-responses", "response.completed", true),
    ] {
        let s = setup(unreported());
        fs::write(s.file(), &text).expect("rewrite");
        let ready = s.preflight().unwrap_or_else(|e| panic!("{api}: {}", e.explain()));
        assert_eq!(ready.tools_off, ToolsOff::Loopback);
        let said = ready.note.as_deref().unwrap_or("");
        assert!(said.contains(&format!("1 request ({api}) declared no tool")) && !said.contains("form"), "{api}: the shape is the real one's, so nothing is left uncovered: {said}");
        let run = s.record("loopback");
        let added = run.models.strip_prefix(text.as_str()).unwrap_or_else(|| panic!("{api}: {}", run.models));
        assert!(added.contains(&format!("api: {api}\n")), "{api}: {added}");
        assert_eq!(added.lines().find(|l| l.contains("baseUrl")).is_some_and(|l| l.ends_with("/v1")), base_ends, "{api}: {added}");
        assert!(run.response.contains(marker), "{api}: the endpoint answered in the shape of the api: {}", run.response);
    }
    // An api the endpoint cannot answer, one that is not written, and a file that cannot be read for it: anthropic-messages, and the run says so.
    for (text, says) in [
        (with_api("google-vertex", None), "its api google-vertex for fakecorp/claude-fake-9 is not one the local check answers"),
        (with_api("", None), "the api of fakecorp/claude-fake-9 could not be read from your configuration"),
    ] {
        let s = setup(unreported());
        fs::write(s.file(), &text).expect("rewrite");
        let ready = s.preflight().expect("the probe still passes through anthropic-messages");
        let note = ready.note.as_deref().unwrap_or("");
        assert!(note.contains("1 request (anthropic-messages) declared no tool") && note.contains("anthropic-messages form") && note.contains(says), "{note}");
        let run = s.record("loopback");
        assert!(run.models.contains("api: anthropic-messages\n    apiKey: rundr-loopback-dummy-key"), "{}", run.models);
        // A cache hit does not run it again and says only what it could not cover.
        let again = s.preflight().expect("cached");
        assert_eq!(again.tools_off, ToolsOff::Loopback);
        let said = again.note.as_deref().unwrap_or("");
        assert!(said.starts_with("omp's request was checked for tools through the anthropic-messages form") && said.contains(says) && !said.contains("local endpoint before"), "{said}");
        assert_eq!(s.count("loopback"), 1);
    }
}

#[test]
fn the_loopback_probe_works_on_a_json_configuration_and_leaves_the_user_s_bytes_first_and_last() {
    let s = setup(unreported());
    let text = "{\n  \"providers\": {\n    \"fakecorp\": {\"baseUrl\": \"https://gateway.example.com\", \"api\": \"openai-completions\", \"apiKey\": \"K\", \"models\": [{\"id\": \"claude-fake-9\"}]}\n  },\n  \"tail\": true\n}\n";
    fs::write(s.file(), text).expect("rewrite");
    let ready = s.preflight().expect("json");
    assert_eq!(ready.tools_off, ToolsOff::Loopback);
    let run = s.record("loopback");
    let close = text.find("},\n  \"tail\"").expect("close");
    assert!(run.models.starts_with(&text[..close]) && run.models.ends_with(&text[close..]), "{}", run.models);
    assert!(run.response.contains("data: [DONE]"), "{}", run.response);
}

// ---- cache ----

#[test]
fn the_probe_is_remembered_and_each_part_of_its_key_invalidates_it() {
    let s = setup(unreported());
    let runs = |s: &Setup| (s.count("probe"), s.count("loopback"));
    s.preflight().expect("first");
    assert_eq!(runs(&s), (1, 1));
    let ready = s.preflight().expect("second");
    assert_eq!((runs(&s), ready.tools_off), ((1, 1), ToolsOff::Loopback), "remembered: neither probe runs again, and it is still said to be the loopback");
    assert!(s.cache()["runs"][0].as_str().is_some_and(|r| r.contains(" home=")), "the HOME the run uses is part of the key: {}", s.cache());

    // The size of the file.
    let mut text = fs::read_to_string(s.file()).expect("read");
    text.push_str("# one more line\n");
    fs::write(s.file(), &text).expect("grow");
    s.preflight().expect("size");
    assert_eq!(runs(&s), (2, 2), "the file's size");
    s.preflight().expect("remembered");
    assert_eq!(runs(&s), (2, 2));

    // Its modification time alone.
    let file = fs::OpenOptions::new().write(true).open(s.file()).expect("open");
    let mtime = file.metadata().and_then(|m| m.modified()).expect("mtime");
    file.set_modified(mtime + secs(30)).expect("touch");
    drop(file);
    s.preflight().expect("mtime");
    assert_eq!(runs(&s), (3, 3), "the file's modification time");

    // Its bytes alone: the same size, the same modification time, one character different.
    let file = fs::OpenOptions::new().write(true).open(s.file()).expect("open");
    let mtime = file.metadata().and_then(|m| m.modified()).expect("mtime");
    drop(file);
    let changed = text.replace("one more line", "one more lime");
    assert_eq!(changed.len(), text.len());
    fs::write(s.file(), &changed).expect("rewrite");
    fs::OpenOptions::new().write(true).open(s.file()).expect("open").set_modified(mtime).expect("restore the time");
    assert_eq!(fs::metadata(s.file()).expect("meta").len() as usize, text.len());
    s.preflight().expect("bytes");
    assert_eq!(runs(&s), (4, 4), "a hash of the file's bytes, with its size and time as they were");
    s.preflight().expect("remembered");
    assert_eq!(runs(&s), (4, 4));

    // The omp version.
    s.bin.set_omp(&OmpScenario { version: "omp/19.2.0", ..unreported() });
    s.preflight().expect("version");
    assert_eq!(runs(&s), (5, 5), "the omp version");
    assert_eq!(s.cache()["version"], "omp/19.2.0");
    s.bin.set_omp(&unreported());

    // The model.
    s.preflight_in(&s.bin.env(&[]), "fakecorp/claude-fake-8", &Cancel::new()).expect("model");
    assert_eq!(runs(&s), (6, 6), "another model of the same provider (a cache written for another version was replaced meanwhile, so only this one is in it)");

    // The flags and the overlay the run is made with: a cache written for others is not trusted.
    let cache_path = s.data.join(PROBE_CACHE_CUSTOM);
    for (field, edit) in [("overlay", json!("telemetry:\n  otlpExportEnabled: true\n")), ("flags", json!(["-p"]))] {
        s.preflight().expect("a current cache");
        let before = runs(&s);
        let mut cache = s.cache();
        cache[field] = edit;
        fs::write(&cache_path, serde_json::to_vec(&cache).expect("json")).expect("edit the cache");
        s.preflight().expect(field);
        assert_eq!((runs(&s).0, runs(&s).1), (before.0 + 1, before.1 + 1), "{field}");
        assert_eq!(s.cache()[field], if field == "flags" { json!(OMP_ARGS) } else { json!(OVERLAY) }, "{field}: rewritten for this run");
    }

    // HOME: the provider's helper and `~` are the user's, so another HOME is another run.
    let other_home = s.root.path.join("another-home");
    fs::create_dir_all(&other_home).expect("home");
    let env = s.bin.env(&[("PI_CODING_AGENT_DIR", s.bin.login_dir().to_str().expect("utf-8"))]);
    let env: Vec<(String, String)> = env.into_iter().map(|(k, v)| if k == "HOME" { (k, other_home.display().to_string()) } else { (k, v) }).collect();
    let before = runs(&s);
    s.preflight_in(&env, CUSTOM, &Cancel::new()).expect("another HOME");
    assert_eq!((runs(&s).0, runs(&s).1), (before.0 + 1, before.1 + 1), "another HOME");
    s.preflight_in(&env, CUSTOM, &Cancel::new()).expect("remembered");
    assert_eq!(runs(&s), (before.0 + 1, before.1 + 1));
    s.nothing_left("a series of probes");
}

#[test]
fn a_provider_that_does_report_its_tools_never_reaches_the_loopback_and_is_remembered_as_reported() {
    let s = setup(OmpScenario { probes: vec![Stream::new("ok").provider("fakecorp").model("claude-fake-9").call()], ..unreported() });
    fs::write(s.file(), MODELS_YML_REPORTING).expect("compat");
    let ready = s.preflight().expect("preflight");
    assert_eq!(ready.tools_off, ToolsOff::Reported);
    assert_eq!(s.count("loopback"), 0, "unchanged: the reported-tools probe is the whole check");
    assert!(s.cache()["runs"][0].as_str().is_some_and(|r| r.starts_with("reported fakecorp/claude-fake-9 ")));
    assert_eq!(s.preflight().expect("cached").tools_off, ToolsOff::Reported);
    assert_eq!(s.count("probe"), 1);
}

#[test]
fn a_provider_that_reports_a_tool_is_refused_by_the_reported_probe_and_the_loopback_is_not_asked_to_excuse_it() {
    let s = setup(OmpScenario { probes: vec![Stream::new("ok").provider("fakecorp").model("claude-fake-9").declaring(&["bash"]).call()], ..unreported() });
    let error = s.preflight().expect_err("declared");
    assert_eq!(error.reason, Reason::ToolsNotOff);
    assert!(error.explain().contains("bash"));
    assert_eq!(s.count("loopback"), 0);
}

// ---- the real run, after a loopback probe ----

#[test]
fn after_a_loopback_probe_the_real_run_is_held_to_the_events_it_can_see_and_silence_about_the_tools_is_what_it_expects() {
    let calls = |streams: Vec<Stream>| OmpScenario { calls: streams.iter().map(Stream::call).collect(), ..unreported() };
    let silent = || Stream::new("the answer").provider("fakecorp").model("claude-fake-9").without_controls();
    let s = setup(calls(vec![silent()]));
    let ready = s.preflight().expect("preflight");
    assert_eq!(ready.tools_off, ToolsOff::Loopback);
    assert_eq!(s.call(&ready).expect("an answer that says nothing of the tools").text, "the answer");
    assert_eq!(s.bin.omp_prints().len(), 1);
    // The real run is the one with the user's own link, not the probe's copy.
    assert!(s.bin.omp_prints()[0].agent.iter().any(|e| e.starts_with("models.yml -> ")));

    for (what, stream, says) in [
        ("a tool call", silent().calling_a_tool(), "called a tool"),
        ("a tool result", silent().with_a_tool_result(), "got a tool result"),
        ("a declared tool", Stream::new("the answer").provider("fakecorp").model("claude-fake-9").declaring(&["bash"]), "still offers tools: bash"),
        ("another provider", silent().provider("anthropic"), "answered through the provider"),
    ] {
        let s = setup(calls(vec![stream]));
        let ready = s.preflight().expect("preflight");
        let error = s.call(&ready).expect_err(what);
        assert_eq!(error.reason == Reason::ToolsNotOff, says != "answered through the provider", "{what}: {}", error.explain());
        assert!(error.explain().contains(says), "{what}: {}", error.explain());
    }
}

// ---- the generated copy goes with the scratch directory ----

#[test]
fn the_generated_copy_is_in_the_scratch_directory_while_the_probe_runs_and_a_kill_or_a_cancel_removes_it_with_the_rest() {
    let find_copy = |s: &Setup| -> Option<PathBuf> {
        fs::read_dir(s.bin.tmp()).ok()?.flatten().map(|e| e.path().join("agent").join("models.yml")).find(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
    };
    for how in ["kill_and_clean", "cancel"] {
        let s = setup(OmpScenario { loopbacks: vec![hang()], loopback_request: None, ..unreported() });
        let (before_bytes, before_mtime) = (fs::read(s.file()).expect("read"), fs::metadata(s.file()).and_then(|m| m.modified()).expect("mtime"));
        let cancel = Cancel::new();
        let worker = {
            let (env, tmp, data, cancel) = (s.bin.env(&[]), s.bin.tmp(), s.data.clone(), cancel.clone());
            std::thread::spawn(move || omp::preflight(&PreflightOptions { model: Some(CUSTOM), auto: false, env: &env, explain_env: &[], home: &data, tmp: &tmp, cancel: &cancel }))
        };
        assert!(wait_for(secs(20), || s.count("loopback") > 0), "{how}: the probe was never started");
        let copy = find_copy(&s).unwrap_or_else(|| panic!("{how}: no generated copy in the scratch directory"));
        let mode = fs::metadata(&copy).expect("meta");
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o777, 0o600, "{how}: mode 0600");
        assert!(fs::read_to_string(&copy).expect("copy").starts_with(MODELS_YML));
        assert!(copy.starts_with(s.bin.tmp()), "{how}: only in the scratch directory");
        if how == "kill_and_clean" {
            cancel.kill_and_clean();
            s.nothing_left("right after kill_and_clean, before the worker has ended");
        } else {
            cancel.cancel();
        }
        let error = worker.join().expect("worker").expect_err("the run ends");
        if how == "cancel" {
            assert_eq!(error.reason, Reason::Cancelled);
        }
        s.nothing_left(how);
        assert!(find_copy(&s).is_none());
        assert_eq!(fs::read(s.file()).expect("read"), before_bytes, "{how}: the user's file is as it was");
        assert_eq!(fs::metadata(s.file()).and_then(|m| m.modified()).expect("mtime"), before_mtime);
        assert!(!s.data.join(PROBE_CACHE_CUSTOM).exists(), "{how}: nothing is remembered of a probe that did not finish");
    }
}

// ---- `meta`, the command line and `rundr explain models` ----

struct World {
    repo: GenRepo,
    bin: Bin,
}

fn world(scenario: impl FnOnce(&str) -> OmpScenario) -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let good = good_answer(&diff).to_string();
    let bin = make_bin_with(&repo.work, Claude::None, OmpBin::Fake);
    bin.set_omp(&scenario(&good));
    fs::write(bin.login_dir().join("models.yml"), MODELS_YML).expect("models.yml");
    World { repo, bin }
}

impl World {
    fn generate(&self, args: &[&str]) -> Ran {
        let home = self.repo.work.path.join("home");
        let change = format!("--change={}", self.repo.change_file().display());
        let out = format!("--out={}", self.out().display());
        let mut all = vec!["generate", change.as_str(), out.as_str(), "--json"];
        all.extend_from_slice(args);
        let ran = run_cli(&all, self.bin.env(&[("RUNDR_HOME", home.to_str().expect("utf-8"))]), &self.repo.work.path, Cancel::new());
        assert!(self.bin.left_in_tmp().is_empty(), "scratch directories were left behind: {:?}", self.bin.left_in_tmp());
        ran
    }

    fn out(&self) -> PathBuf {
        self.repo.work.path.join("out").join("walkthrough.json")
    }
}

#[test]
fn a_walkthrough_made_through_a_loopback_verified_provider_says_so_in_its_meta_and_in_the_result_of_the_command() {
    let w = world(|good| OmpScenario { calls: vec![Stream::new(good).provider("fakecorp").model("claude-fake-9").without_controls().call()], ..unreported() });
    let ran = w.generate(&["--model=fakecorp/claude-fake-9"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let file: Value = serde_json::from_slice(&fs::read(w.out()).expect("file")).expect("json");
    assert_eq!((file["kind"].as_str(), file["meta"]["cli"].as_str(), file["meta"]["toolsOff"].as_str()), (Some("walkthrough"), Some("omp"), Some("loopback")));
    let result = Ran::json_lines(&ran.stdout).into_iter().next().expect("a result");
    assert_eq!((result["status"].as_str(), result["toolsOff"].as_str()), (Some("walkthrough"), Some("loopback")), "{result}");
    assert_eq!(w.bin.omp_kinds().iter().filter(|k| k.as_str() == "loopback").count(), 1);
    // The diff went to the real provider, never to the loopback: the prompt run is the one that holds it.
    let prints = w.bin.omp_prints();
    assert_eq!(prints.len(), 1);
    assert!(prints[0].argv.contains(&"--model=fakecorp/claude-fake-9".to_string()) && prints[0].stdin.len() > 200);
    assert!(w.bin.omp_records().iter().filter(|r| r.kind == "loopback").all(|r| r.stdin == "Reply with exactly: ok"));
}

#[test]
fn a_generate_that_the_probe_refuses_writes_nothing_and_sends_no_diff() {
    let w = world(|good| OmpScenario { calls: vec![Stream::new(good).provider("fakecorp").model("claude-fake-9").without_controls().call()], loopback_request: Some(("/v1/messages", loopback_body_with(&["bash"]))), ..unreported() });
    let ran = w.generate(&["--model=fakecorp/claude-fake-9"]);
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    assert_eq!(ran.last_error()["reason"].as_str(), Some("tools-not-off"));
    assert!(ran.last_error()["message"].as_str().unwrap_or("").contains("bash"));
    assert!(!w.out().exists() && w.bin.omp_prints().is_empty());

    // A probe that cannot run is its own reason on the command line.
    let w = world(|good| OmpScenario { calls: vec![Stream::new(good).call()], loopback_request: None, ..unreported() });
    let ran = w.generate(&["--model=fakecorp/claude-fake-9"]);
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    assert_eq!(ran.last_error()["reason"].as_str(), Some("probe-unavailable"));
    assert!(!w.out().exists() && w.bin.omp_prints().is_empty());
}

#[test]
fn explain_models_says_for_each_custom_provider_whether_omp_reports_its_tools_or_a_local_probe_checks_them() {
    let s = setup(unreported());
    let ask = |s: &Setup| -> (String, Value) {
        let env = s.bin.env(&[]);
        let found = catalogue(&CatalogueOptions { env: &env, tmp: &s.bin.tmp(), home: &s.data, cancel: &Cancel::new() }).expect("catalogue");
        let text = found.to_text(None);
        (text, found.to_json())
    };
    let tools_off = |json: &Value, id: &str| json["omp"]["providers"].as_array().and_then(|ps| ps.iter().find(|p| p["id"] == id)).map(|p| p["toolsOff"].clone());

    // From the file: no compat, so a local probe.
    let (text, json) = ask(&s);
    assert!(text.contains("provider fakecorp: custom provider from your omp configuration; checked through a local probe\n"), "{text}");
    assert_eq!(tools_off(&json, "fakecorp"), Some(json!("loopback")));
    assert_eq!(tools_off(&json, "anthropic"), Some(Value::Null), "only a custom provider has one");
    assert!(!text.contains("provider openai: custom") && tools_off(&json, "openai") == Some(Value::Null));

    // With the compat setting and an anthropic-messages api: omp reports.
    fs::write(s.file(), MODELS_YML_REPORTING).expect("compat");
    let (text, json) = ask(&s);
    assert!(text.contains("provider fakecorp: custom provider from your omp configuration; omp reports its tools\n"), "{text}");
    assert_eq!(tools_off(&json, "fakecorp"), Some(json!("reported")));

    // The compat setting on a model of another api does not make omp report.
    fs::write(s.file(), MODELS_YML_REPORTING.replace("api: anthropic-messages", "api: openai-completions")).expect("api");
    assert_eq!(tools_off(&ask(&s).1, "fakecorp"), Some(json!("loopback")));

    // What a run found is what is said afterwards, whatever the file suggests: this one is reported by omp for a file that says nothing of compat.
    let s = setup(OmpScenario { probes: vec![Stream::new("ok").provider("fakecorp").model("claude-fake-9").call()], ..unreported() });
    assert_eq!(tools_off(&ask(&s).1, "fakecorp"), Some(json!("loopback")), "before any run: what the file suggests");
    assert_eq!(s.preflight().expect("preflight").tools_off, ToolsOff::Reported);
    let (text, json) = ask(&s);
    assert!(text.contains("custom provider from your omp configuration; omp reports its tools"), "{text}");
    assert_eq!(tools_off(&json, "fakecorp"), Some(json!("reported")));
    // ...and a file that has changed since is not remembered.
    let mut changed = fs::read_to_string(s.file()).expect("read");
    changed.push_str("# edited\n");
    fs::write(s.file(), changed).expect("edit");
    assert_eq!(tools_off(&ask(&s).1, "fakecorp"), Some(json!("loopback")));
}

// ---- Auto never reaches a real claude from a test ----

#[test]
fn a_test_environment_has_no_claude_and_no_omp_but_its_own_fakes_so_auto_without_cli_cannot_call_a_real_one() {
    let repo = gen_repo();
    let bin = make_bin_with(&repo.work, Claude::None, OmpBin::None);
    let env = bin.env(&[]);
    let path = env.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).expect("PATH");
    assert_eq!(path, bin.dir.display().to_string(), "the PATH of every test run is the bin directory alone, never the ambient one");
    for cli in ["claude", "omp"] {
        assert!(rundr_explain::generator::llm::find_on_path(cli, Some(&path)).is_none(), "{cli} is reachable");
    }
    // `generate` with no --cli is Auto: it tries omp and then claude, and with neither on that PATH it fails before anything is run.
    let home = repo.work.path.join("home");
    let change = format!("--change={}", repo.change_file().display());
    let out = format!("--out={}", repo.work.path.join("out").join("walkthrough.json").display());
    let ran = run_cli(&["generate", change.as_str(), out.as_str(), "--json"], bin.env(&[("RUNDR_HOME", home.to_str().expect("utf-8"))]), &repo.work.path, Cancel::new());
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    assert_eq!(ran.last_error()["reason"].as_str(), Some("not-found"));
    assert!(ran.last_error()["message"].as_str().unwrap_or("").starts_with("Neither omp nor claude can be used."), "{}", ran.stderr);
    assert!(bin.records().is_empty() && bin.omp_records().is_empty(), "no fake was run either");
}
