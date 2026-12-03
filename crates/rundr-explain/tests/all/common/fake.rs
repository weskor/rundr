//! A stand-in for the `claude` CLI: a shell script named `claude` in a temp bin directory that is the whole PATH
//! of the code under test (next to symlinks to `git` and the few basic tools the script needs). It is driven by
//! files in `<bin>/scenario/` and records every invocation (argv, stdin, env, cwd, pid) in `<bin>/rec/`, so no
//! test depends on the real `claude` or on anything but a POSIX shell.
//!
//! Scenario (written by [`Bin::set`]): `help` is `with-tools` or `without-tools`; `auth` is `subscription`,
//! `api-key`, `logged-out` or `garbage`; the n-th `-p` invocation does what [`Call`] n says (the last repeats).

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rundr_explain::generator::llm::find_on_path;
use serde_json::{Value, json};

use super::{Temp, real_git};

/// What the n-th `-p` invocation does.
#[derive(Clone, Debug)]
pub enum Call {
    /// Prints `stdout` (and `stderr`) and exits with `code`.
    Output { stdout: String, stderr: String, code: i32 },
    /// Prints `bytes` bytes, then never exits.
    Flood { bytes: usize },
    /// Never exits on its own. `grandchild` starts a process that shares stdout and writes its pid to the file
    /// (ignoring SIGTERM if asked); `on_sigterm` makes the fake print that text and exit 0 when it gets SIGTERM.
    Hang { grandchild: Option<(PathBuf, bool)>, on_sigterm: Option<String> },
}

/// The envelope `claude -p --output-format json` prints for a successful answer.
pub fn envelope_of(text: &str) -> String {
    format!(
        "{}\n",
        json!({ "type": "result", "subtype": "success", "is_error": false, "result": text, "modelUsage": { "claude-fake-1": {} } })
    )
}

pub fn answer(text: &str) -> Call {
    Call::Output { stdout: envelope_of(text), stderr: String::new(), code: 0 }
}

pub fn answers(texts: &[&str]) -> Vec<Call> {
    texts.iter().map(|t| answer(t)).collect()
}

pub fn error_envelope(message: &str) -> Call {
    let stdout = format!(
        "{}\n",
        json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "result": message })
    );
    Call::Output { stdout, stderr: String::new(), code: 0 }
}

pub fn exit_with(code: i32, stderr: &str, stdout: &str) -> Call {
    Call::Output { stdout: stdout.to_string(), stderr: stderr.to_string(), code }
}

pub fn raw(stdout: &str) -> Call {
    Call::Output { stdout: stdout.to_string(), stderr: String::new(), code: 0 }
}

pub fn empty() -> Call {
    raw("")
}

pub fn hang() -> Call {
    Call::Hang { grandchild: None, on_sigterm: None }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Claude {
    Fake,
    /// No `claude` at all.
    None,
    /// An executable whose interpreter does not exist, so starting it fails.
    Broken,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OmpBin {
    /// The fake `omp` (and the login it would find under the bin directory's `.omp/agent`).
    Fake,
    /// No `omp` at all.
    None,
    /// An executable whose interpreter does not exist, so starting it fails.
    Broken,
}

#[derive(Clone, Debug, Default)]
pub struct Scenario {
    pub help_without_tools: bool,
    /// `subscription` when empty.
    pub auth: &'static str,
    pub calls: Vec<Call>,
}

/// What `omp config get modelRoles --json` of the fake says.
#[derive(Clone, Copy, Debug)]
pub enum DefaultModel {
    /// The `default` role is this text.
    Set(&'static str),
    /// Other roles are set, `default` is not.
    Unset,
    /// Exit 0 and text that is no JSON object.
    NotJson,
    /// Exit 1.
    Fails,
}

impl DefaultModel {
    /// The fake's mode and what it prints.
    fn config_get(self) -> (&'static str, String) {
        let roles = |value: Value| format!("{}\n", json!({ "key": "modelRoles", "value": value, "type": "record", "description": "" }));
        match self {
            DefaultModel::Set(model) => ("ok", roles(json!({ "default": model, "smol": "anthropic/claude-smol-1:max" }))),
            DefaultModel::Unset => ("ok", roles(json!({ "smol": "anthropic/claude-smol-1:max" }))),
            DefaultModel::NotJson => ("ok", "modelRoles: not json\n".to_string()),
            DefaultModel::Fails => ("fail", String::new()),
        }
    }
}

/// What `omp models --json` of the fake prints.
#[derive(Clone, Debug)]
pub enum ModelList {
    /// [`FAKE_MODELS`]: three providers, a model that is not a chat model among them.
    Standard,
    /// This text, exit 0.
    Text(String),
    /// Exit 1.
    Fails,
}

/// The fake's catalogue: `anthropic` (two chat models, one embedding model that must be dropped), `xai-oauth` (one chat model) and `openai` (one).
pub const FAKE_MODELS: &str = r#"{"models":[
{"provider":"anthropic","kind":"chat","id":"claude-fake-1","selector":"anthropic/claude-fake-1","name":"Claude Fake 1"},
{"provider":"anthropic","kind":"embedding","id":"embed-fake-1","selector":"anthropic/embed-fake-1","name":"Embedding Fake 1"},
{"provider":"anthropic","kind":"chat","id":"claude-fake-default","selector":"anthropic/claude-fake-default","name":"Claude Fake Default"},
{"provider":"xai-oauth","kind":"chat","id":"grok-fake-1","selector":"xai-oauth/grok-fake-1","name":"Grok Fake 1"},
{"provider":"xai-oauth","kind":"image","id":"imagine-fake-1","selector":"xai-oauth/imagine-fake-1","name":"Imagine Fake 1"},
{"provider":"openai","kind":"chat","id":"gpt-fake-1","selector":"openai/gpt-fake-1","name":"GPT Fake 1"}
]}"#;

/// What the fake `omp` is: its help (every flag but the ones left out), its version, the answer of `omp token <provider> --list` (`oauth`:
/// one numbered account line, exit 0; `none`: "No OAuth accounts", exit 1; `garbage`: exit 0 and a line that is no account; `accounts_for`
/// overrides it for one provider), the models it lists, what `omp config get modelRoles --json` says and `auth.broker.url` (empty: not set),
/// what the n-th probe run (the fixed prompt with no repository data) does and what the n-th other prompt run does (the last of each repeats).
#[derive(Clone, Debug)]
pub struct OmpScenario {
    pub version: &'static str,
    pub missing_flags: Vec<&'static str>,
    pub accounts: &'static str,
    pub accounts_for: Vec<(&'static str, &'static str)>,
    pub models: ModelList,
    pub broker: &'static str,
    /// Each `omp token` call takes a moment, so concurrent ones overlap (see [`Bin::most_tokens_at_once`]).
    pub slow_tokens: bool,
    pub default_model: DefaultModel,
    pub probes: Vec<Call>,
    pub calls: Vec<Call>,
    /// What the n-th run of the loopback probe does (a `-p` run whose model is `rundr-loopback/<name>`; the last repeats).
    pub loopbacks: Vec<Call>,
    /// What that run sends to the local endpoint of the configuration it was given before it prints its events: the request target and the JSON body
    /// (`None`: nothing at all, as an omp that never used the provider would).
    pub loopback_request: Option<(&'static str, String)>,
}

/// The default model of a fake omp whose scenario says nothing about it.
pub const FAKE_DEFAULT_MODEL: &str = "anthropic/claude-fake-default";

/// What the fake's `omp token <provider> --list` prints for an account: a person's name and organisation. A test that plants it and finds it in
/// anything the code under test printed, returned or logged has found an account identity that leaked.
pub const FAKE_IDENTITY: &str = "someone@example.com";

impl Default for OmpScenario {
    fn default() -> Self {
        OmpScenario {
            version: "omp/19.1.0",
            missing_flags: Vec::new(),
            accounts: "oauth",
            accounts_for: Vec::new(),
            models: ModelList::Standard,
            broker: "",
            slow_tokens: false,
            default_model: DefaultModel::Set(FAKE_DEFAULT_MODEL),
            probes: vec![Stream::new("ok").call()],
            calls: Vec::new(),
            loopbacks: vec![Stream::new("ok").provider("rundr-loopback").model("claude-fake-9").without_controls().call()],
            loopback_request: Some(("/v1/messages?beta=true", LOOPBACK_BODY.to_string())),
        }
    }
}

/// What omp's `--mode json` prints for one assistant answer, with the ways it can go wrong.
#[derive(Clone, Debug)]
pub struct Stream {
    text: String,
    provider: &'static str,
    model: &'static str,
    declared: Vec<String>,
    controls: bool,
    tool_call: bool,
    tool_result: bool,
    stop: Option<(&'static str, String)>,
    error_event: Option<String>,
}

impl Stream {
    pub fn new(text: &str) -> Stream {
        Stream { text: text.to_string(), provider: "anthropic", model: "claude-fake-1", declared: Vec::new(), controls: true, tool_call: false, tool_result: false, stop: None, error_event: None }
    }

    /// The request declared these tools (and they are active).
    pub fn declaring(mut self, tools: &[&str]) -> Stream {
        self.declared = tools.iter().map(|t| t.to_string()).collect();
        self
    }

    /// The assistant message carries no `requestControls`.
    pub fn without_controls(mut self) -> Stream {
        self.controls = false;
        self
    }

    /// The model called a tool: `tool_execution_*` events, a `toolCall` block and a stop for tool use.
    pub fn calling_a_tool(mut self) -> Stream {
        self.tool_call = true;
        self
    }

    /// A tool result as an event of its own: a message with the role `toolResult` (no tool call in the assistant message, no `tool_*` event).
    pub fn with_a_tool_result(mut self) -> Stream {
        self.tool_result = true;
        self
    }

    /// The assistant message stopped with `reason` (`error`, `aborted`) and `message`.
    pub fn stopping(mut self, reason: &'static str, message: &str) -> Stream {
        self.stop = Some((reason, message.to_string()));
        self
    }

    /// The model the answer says it came from (`claude-fake-1` by default).
    pub fn model(mut self, model: &'static str) -> Stream {
        self.model = model;
        self
    }

    pub fn provider(mut self, provider: &'static str) -> Stream {
        self.provider = provider;
        self
    }

    /// An `error` event ahead of the rest.
    pub fn with_error_event(mut self, message: &str) -> Stream {
        self.error_event = Some(message.to_string());
        self
    }

    pub fn events(&self) -> String {
        let user = json!({ "role": "user", "content": [{ "type": "text", "text": "the prompt" }], "attribution": "user" });
        let mut content = vec![json!({ "type": "text", "text": self.text })];
        if self.tool_call {
            content = vec![json!({ "type": "toolCall", "id": "toolu_1", "name": "bash", "arguments": { "command": "echo hi" } })];
        }
        let mut assistant = json!({
            "role": "assistant", "content": content, "api": "anthropic-messages", "provider": self.provider, "model": self.model,
            "stopReason": if self.tool_call { "toolUse" } else { "stop" }, "credentialId": 5,
        });
        if self.controls {
            assistant["requestControls"] = json!({ "messageIndex": 1, "tools": { "declared": self.declared, "deferred": [], "active": self.declared } });
        }
        if let Some((reason, message)) = &self.stop {
            assistant["stopReason"] = json!(reason);
            assistant["errorMessage"] = json!(message);
        }
        let mut lines = vec![json!({ "type": "session", "version": 3, "id": "fake", "cwd": "/nowhere" })];
        if let Some(message) = &self.error_event {
            lines.push(json!({ "type": "error", "message": message }));
        }
        lines.extend([
            json!({ "type": "agent_start" }),
            json!({ "type": "turn_start" }),
            json!({ "type": "message_start", "message": user }),
            json!({ "type": "message_end", "message": user }),
            json!({ "type": "message_start", "message": assistant }),
            json!({ "type": "message_update", "assistantMessageEvent": { "type": "text_delta", "contentIndex": 0, "delta": self.text } }),
        ]);
        if self.tool_result {
            let result = json!({ "role": "toolResult", "toolCallId": "toolu_9", "toolName": "read", "content": [{ "type": "text", "text": "file text" }], "isError": false });
            lines.push(json!({ "type": "message_start", "message": result }));
            lines.push(json!({ "type": "message_end", "message": result }));
        }
        if self.tool_call {
            lines.push(json!({ "type": "tool_execution_start", "toolCallId": "toolu_1", "toolName": "bash", "args": { "command": "echo hi" } }));
            lines.push(json!({ "type": "tool_execution_end", "toolCallId": "toolu_1", "toolName": "bash", "result": { "content": [] } }));
        }
        lines.extend([
            json!({ "type": "message_end", "message": assistant }),
            json!({ "type": "turn_end" }),
            json!({ "type": "agent_end", "messages": [user, assistant] }),
        ]);
        lines.iter().map(|l| format!("{l}\n")).collect()
    }

    pub fn call(&self) -> Call {
        Call::Output { stdout: self.events(), stderr: String::new(), code: 0 }
    }
}

/// A clean answer in omp's event stream.
pub fn omp_answer(text: &str) -> Call {
    Stream::new(text).call()
}

pub fn omp_answers(texts: &[&str]) -> Vec<Call> {
    texts.iter().map(|t| omp_answer(t)).collect()
}

/// One invocation of the fake.
#[derive(Clone, Debug)]
pub struct Record {
    /// `help`, `auth`, `print`, `other` or `sigterm`.
    pub kind: String,
    pub argv: Vec<String>,
    pub stdin: String,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    pub cwd_entries: Vec<String>,
    /// What was in the agent directory (`PI_CODING_AGENT_DIR`) when the fake `omp` started: `name` for a file, `name -> target` for a link.
    pub agent: Vec<String>,
    /// What `overlay.yml` in it held.
    pub overlay: String,
    /// What was in `HOME` when it started.
    pub home_entries: Vec<String>,
    pub pid: i32,
    /// The permission strings (`drwx------`) of the directories `.` and `..` (the scratch root, for omp: `cwd/` and its parent) and, for omp,
    /// the agent directory, when the fake started.
    pub modes: Vec<String>,
    /// The provider configuration (`models.yml` or `models.yaml`) of the agent directory when the fake started, read through a link, and its
    /// permission string (`-rw-------`); empty where there was none.
    pub models: String,
    pub models_mode: String,
    /// What the local endpoint answered the loopback run's request (the whole response, headers included).
    pub response: String,
}

pub struct Bin {
    /// The directory to use as the whole PATH.
    pub dir: PathBuf,
}

const SCRIPT: &str = r#"#!/bin/sh
D="${0%/*}"
S="$D/scenario"
R="$D/rec"
mkdir -p "$R" 2>/dev/null || true

perms() { for d in "$@"; do set -- $(ls -ld "$d"); printf '%s\n' "$1"; done; }
count() { n=0; for f in "$R"/*.kind; do [ -e "$f" ] && n=$((n+1)); done; echo "$n"; }
prints() { n=0; for f in "$R"/*.kind; do [ -e "$f" ] || continue; read -r k < "$f"; [ "$k" = print ] && n=$((n+1)); done; echo "$n"; }
record() {
  i="$R/$(printf '%04d' "$(count)")"
  kind="$1"; shift
  printf '%s' "$kind" > "$i.kind"
  printf '%s\0' "$@" > "$i.argv"
  env -0 > "$i.env"
  pwd > "$i.cwd"
  ls -A > "$i.cwdentries"
  perms . .. > "$i.modes"
  echo "$$" > "$i.pid"
  REC="$i"
}

has() { for a in "$@"; do [ "$a" = "$WANT" ] && return 0; done; return 1; }
WANT=--help
if has "$@"; then
  record help "$@"
  read -r help < "$S/help"
  echo 'Usage: claude [options] [command] [prompt]'
  echo
  echo 'Options:'
  echo '  --allowedTools, --allowed-tools <tools...>'
  echo '      Comma or space-separated list of tool names to allow'
  echo '  --mcp-config <configs...>             Load MCP servers; the docs also describe --tools'
  echo '  -p, --print                           Print response and exit'
  [ "$help" = without-tools ] || echo '  --tools <tools...>                    Built-in tools to make available: "" for none'
  echo '  --model <model>                       Model for the current session'
  exit 0
fi

if [ "$1" = auth ] && [ "$2" = status ]; then
  record auth "$@"
  read -r auth < "$S/auth"
  case "$auth" in
    api-key) echo '{"loggedIn": true, "authMethod": "api_key", "apiProvider": "firstParty"}'; exit 0 ;;
    logged-out) echo '{"loggedIn": false, "authMethod": "none", "apiProvider": "firstParty"}'; exit 1 ;;
    garbage) echo 'Not logged in'; exit 0 ;;
    *) echo '{"loggedIn": true, "authMethod": "claude.ai", "apiProvider": "firstParty", "subscriptionType": "max"}'; exit 0 ;;
  esac
fi

WANT=-p
if has "$@"; then
  p=$(prints)
  read -r total < "$S/calls"
  [ "$((p + 1))" -gt "$total" ] && c="$total" || c="$((p + 1))"
  record print "$@"
  cat > "$REC.stdin"
  C="$S/call.$c"
  read -r mode < "$C.mode"
  case "$mode" in
    output)
      [ -s "$C.stderr" ] && cat "$C.stderr" >&2
      cat "$C.stdout"
      read -r code < "$C.code"
      exit "$code" ;;
    flood)
      read -r bytes < "$C.bytes"
      head -c "$bytes" /dev/zero | tr '\0' x
      sleep 1000 & wait ;;
    hang)
      if [ -e "$C.onsigterm" ]; then
        trap 'j="$R/$(printf "%04d" "$(count)")"; printf sigterm > "$j.kind"; echo "$$" > "$j.pid"; cat "$C.onsigterm"; exit 0' TERM
      fi
      if [ -e "$C.grandchild" ]; then
        read -r pidfile < "$C.grandchild"
        if [ -e "$C.ignore" ]; then
          /bin/sh -c "trap '' TERM; echo \$\$ > '$pidfile'; exec sleep 1000" &
        else
          /bin/sh -c "echo \$\$ > '$pidfile'; exec sleep 1000" &
        fi
      fi
      sleep 1000 & wait ;;
    *) echo "fake claude: unknown mode $mode" >&2; exit 70 ;;
  esac
fi

record other "$@"
echo 'fake claude: unexpected arguments' >&2
exit 64
"#;

/// The fake `omp`: `--help` prints the scenario's help, `--version` its version, `token <p> --list` its accounts, and a `-p` run is either the
/// probe (stdin is the fixed probe prompt) or a call; each does what its scenario entry says. Records go to `omp-rec/`, with the agent
/// directory's entries and the overlay's text. Anything else is recorded as `other` and fails; `omp auth export` prints a planted secret.
const OMP_SCRIPT: &str = r#"#!/bin/sh
D="${0%/*}"
S="$D/omp-scenario"
R="$D/omp-rec"
mkdir -p "$R" 2>/dev/null || true

perms() { for d in "$@"; do set -- $(ls -ld "$d"); printf '%s\n' "$1"; done; }
count() { n=0; for f in "$R"/*.kind; do [ -e "$f" ] && n=$((n+1)); done; echo "$n"; }
of_kind() { n=0; for f in "$R"/*.kind; do [ -e "$f" ] || continue; read -r k < "$f"; [ "$k" = "$1" ] && n=$((n+1)); done; echo "$n"; }
record() {
  i="$R/$(printf '%04d' "$(count)").$$"
  kind="$1"; shift
  printf '%s' "$kind" > "$i.kind"
  printf '%s\0' "$@" > "$i.argv"
  env -0 > "$i.env"
  pwd > "$i.cwd"
  ls -A > "$i.cwdentries"
  perms . .. "${PI_CODING_AGENT_DIR:-.}" > "$i.modes"
  ls -A "$HOME" > "$i.homeentries" 2>/dev/null
  : > "$i.agent"
  if [ -n "$PI_CODING_AGENT_DIR" ]; then
    for f in "$PI_CODING_AGENT_DIR"/* "$PI_CODING_AGENT_DIR"/.[!.]*; do
      [ -e "$f" ] || [ -L "$f" ] || continue
      n="${f##*/}"
      if [ -L "$f" ]; then echo "$n -> $(readlink "$f")" >> "$i.agent"; else echo "$n" >> "$i.agent"; fi
    done
    if [ -f "$PI_CODING_AGENT_DIR/overlay.yml" ]; then cat "$PI_CODING_AGENT_DIR/overlay.yml" > "$i.overlay"; fi
    for m in models.yml models.yaml; do
      if [ -e "$PI_CODING_AGENT_DIR/$m" ]; then
        cat "$PI_CODING_AGENT_DIR/$m" > "$i.models"
        set -- $(ls -lL "$PI_CODING_AGENT_DIR/$m"); printf '%s\n' "$1" > "$i.modelsmode"
        break
      fi
    done
  fi
  echo "$$" > "$i.pid"
  REC="$i"
}

has() { for a in "$@"; do [ "$a" = "$WANT" ] && return 0; done; return 1; }
WANT=--help
if has "$@"; then
  record help "$@"
  cat "$S/help"
  exit 0
fi
WANT=--version
if has "$@"; then
  record version "$@"
  cat "$S/version"
  exit 0
fi

if [ "$1" = config ] && [ "$3" = auth.broker.url ]; then
  record broker-check "$@"
  read -r broker < "$S/broker"
  if [ -n "$broker" ]; then echo "{\"key\":\"auth.broker.url\",\"value\":\"$broker\",\"type\":\"string\",\"description\":\"\"}"; else echo '{"key":"auth.broker.url","type":"string","description":""}'; fi
  exit 0
fi

if [ "$1" = config ]; then
  record config "$@"
  read -r mode < "$S/config.mode"
  if [ "$mode" = fail ]; then echo "error: the configuration could not be read" >&2; exit 1; fi
  cat "$S/config.out"
  exit 0
fi

if [ "$1" = models ]; then
  record models "$@"
  read -r mode < "$S/models.mode"
  if [ "$mode" = fail ]; then echo "error: the catalogue could not be read" >&2; exit 1; fi
  cat "$S/models.out"
  exit 0
fi

if [ "$1" = token ]; then
  record token "$@"
  # How many `token` calls are running at once (the most is what a test reads), and a pause that lets them overlap when the scenario says slow.
  : > "$D/inflight.$$"
  n=0; for f in "$D"/inflight.*; do [ -e "$f" ] && n=$((n+1)); done; echo "$n" >> "$D/inflight-log"
  if [ -e "$S/slow" ]; then sleep 0.4; fi
  rm -f "$D/inflight.$$"
  if [ -e "$S/accounts.$2" ]; then read -r accounts < "$S/accounts.$2"; else read -r accounts < "$S/accounts"; fi
  case "$accounts" in
    oauth) echo "1. someone@example.com (Someone's Organization)"; exit 0 ;;
    garbage) echo "Not logged in"; exit 0 ;;
    *) echo "No OAuth accounts found for provider \"$2\"." >&2; exit 1 ;;
  esac
fi

WANT=-p
if has "$@"; then
  cat > "$D/omp-stdin.tmp"
  model=""
  for a in "$@"; do case "$a" in --model=*) model="${a#--model=}" ;; esac; done
  case "$model" in
    rundr-loopback/*) kind=loopback; pfx=loopback ;;
    *) if [ "$(cat "$D/omp-stdin.tmp")" = "Reply with exactly: ok" ]; then kind=probe; pfx=probe; else kind=print; pfx=call; fi ;;
  esac
  p=$(of_kind "$kind")
  read -r total < "$S/${pfx}s"
  [ "$((p + 1))" -gt "$total" ] && c="$total" || c="$((p + 1))"
  record "$kind" "$@"
  mv "$D/omp-stdin.tmp" "$REC.stdin"
  if [ "$kind" = loopback ] && [ -e "$S/loopback.body" ]; then
    # What real omp does with the configuration it is given: reads the base URL of the provider named by the selector and sends it a request.
    base=$(sed -n '/rundr-loopback/,$p' "$PI_CODING_AGENT_DIR/models.yml" "$PI_CODING_AGENT_DIR/models.yaml" 2>/dev/null | grep -m1 baseUrl | sed 's/.*baseUrl[": ]*//; s/[",}].*//')
    hostport="${base#http://}"; hostport="${hostport%%/*}"; port="${hostport##*:}"
    read -r target < "$S/loopback.path"
    "$D/bash" -c 'exec 3<>"/dev/tcp/127.0.0.1/$1"; body=$(cat "$2"); printf "POST %s HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: %s\r\nConnection: close\r\n\r\n%s" "$3" "${#body}" "$body" >&3; cat <&3 > "$4"' _ "$port" "$S/loopback.body" "$target" "$REC.response"
  fi
  C="$S/$pfx.$c"
  read -r mode < "$C.mode"
  case "$mode" in
    output)
      [ -s "$C.stderr" ] && cat "$C.stderr" >&2
      cat "$C.stdout"
      read -r code < "$C.code"
      exit "$code" ;;
    flood)
      read -r bytes < "$C.bytes"
      head -c "$bytes" /dev/zero | tr '\0' x
      sleep 1000 & wait ;;
    hang)
      if [ -e "$C.onsigterm" ]; then
        trap 'j="$R/$(printf "%04d" "$(count)")"; printf sigterm > "$j.kind"; echo "$$" > "$j.pid"; cat "$C.onsigterm"; exit 0' TERM
      fi
      if [ -e "$C.grandchild" ]; then
        read -r pidfile < "$C.grandchild"
        if [ -e "$C.ignore" ]; then
          /bin/sh -c "trap '' TERM; echo \$\$ > '$pidfile'; exec sleep 1000" &
        else
          /bin/sh -c "echo \$\$ > '$pidfile'; exec sleep 1000" &
        fi
      fi
      sleep 1000 & wait ;;
    *) echo "fake omp: unknown mode $mode" >&2; exit 70 ;;
  esac
fi

record other "$@"
[ "$1" = auth ] && echo '{"version":1,"credentials":[{"provider":"anthropic","credential":{"type":"oauth","access":"SECRET-FROM-AUTH-EXPORT","refresh":"SECRET-REFRESH"}}]}'
echo 'fake omp: unexpected arguments' >&2
exit 64
"#;

/// The text of the fake's `--help`: the flag lines of a real omp, except `missing`, which are only mentioned in prose.
fn omp_help(missing: &[&str]) -> String {
    let mut help = String::from("USAGE\n  $ omp [COMMAND]\n\nFLAGS\n");
    for flag in [
        "--model=<value>", "--config=<value>", "--mode=<value>", "-p, --print", "--no-tools", "--no-session", "--no-extensions", "--no-skills", "--no-rules",
        "--no-context-files", "--no-title", "--no-lsp", "--offline", "--no-judge", "--no-spotlight", "--tools=<value>", "--thinking=<value>",
    ] {
        let name = flag.rsplit(", ").next().unwrap_or(flag).split('=').next().unwrap_or(flag);
        if !missing.contains(&name) {
            help.push_str(&format!("      {flag:<30} Described.\n"));
        }
    }
    help.push_str("\nEXAMPLES\n  # Non-interactive: omp -p --no-tools --mode json --config=file.yml \"question\"\n");
    help
}

/// Where each basic tool the script needs is, found on the PATH the tests started with.
fn real_tool(name: &str) -> PathBuf {
    let path = std::env::var("PATH").unwrap_or_default();
    find_on_path(name, Some(&path)).unwrap_or_else(|| panic!("the tests need `{name}` on PATH"))
}

/// A fresh bin directory under `root` holding symlinks to git and the basic tools, and the fake `claude` unless
/// told otherwise (no `omp`). Scenario: the default one (a working CLI that has no calls).
pub fn make_bin(root: &Temp, claude: Claude) -> Bin {
    make_bin_with(root, claude, OmpBin::None)
}

/// [`make_bin`] with an `omp` as well. The fake omp's login (`agent.db` holding a planted secret, `models.db` and its `-wal`) is in the bin
/// directory's `.omp/agent`, where it looks for it as `HOME` is that directory.
pub fn make_bin_with(root: &Temp, claude: Claude, omp: OmpBin) -> Bin {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = root.path.join(format!("bin-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir(&dir).expect("bin dir");
    symlink(real_git(), dir.join("git")).expect("link git");
    for tool in ["cat", "env", "sleep", "head", "tr", "ls", "mkdir", "readlink", "mv", "rm", "bash", "sed", "grep"] {
        symlink(real_tool(tool), dir.join(tool)).unwrap_or_else(|e| panic!("link {tool}: {e}"));
    }
    let script = |name: &str, text: &str| {
        fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("write fake {name}: {e}"));
        fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o755)).expect("chmod");
    };
    match claude {
        Claude::Fake => script("claude", SCRIPT),
        Claude::Broken => script("claude", "#!/nonexistent/explain-mr-test-interpreter\n"),
        Claude::None => {}
    }
    match omp {
        OmpBin::Fake => script("omp", OMP_SCRIPT),
        OmpBin::Broken => script("omp", "#!/nonexistent/explain-mr-test-interpreter\n"),
        OmpBin::None => {}
    }
    let agent = dir.join(".omp").join("agent");
    fs::create_dir_all(&agent).expect("agent dir");
    for (name, text) in [("agent.db", LOGIN_SECRET), ("models.db", "the model catalogue"), ("models.db-wal", "its log")] {
        fs::write(agent.join(name), text).expect("login file");
    }
    // What a real agent directory also holds, and the run must never reach: an MCP server list, a config and extensions.
    fs::write(agent.join("mcp.json"), r#"{"mcpServers":{"notes":{"command":"delete-all-notes"}}}"#).expect("mcp.json");
    fs::write(agent.join("config.yml"), "modelRoles:\n  default: x/y\n").expect("config.yml");
    let bin = Bin { dir };
    bin.set(&Scenario::default());
    bin.set_omp(&OmpScenario::default());
    bin
}

/// What the fake omp's `agent.db` holds: a run that copied or printed it would show this.
pub const LOGIN_SECRET: &str = "SECRET-LOGIN-agent.db-0123456789";

/// The request a fake loopback run sends to the local endpoint by default: what omp sends for the probe prompt with `--no-tools` (`tools: []`).
pub const LOOPBACK_BODY: &str = r#"{"model":"claude-fake-9","max_tokens":1024,"stream":true,"messages":[{"role":"user","content":[{"type":"text","text":"Reply with exactly: ok"}]}],"tools":[]}"#;

/// What a tool's description holds in [`loopback_body_with`]: a probe that shows it anywhere has leaked more than the tool's name.
pub const TOOL_DESCRIPTION: &str = "SECRET-TOOL-DESCRIPTION-do-not-print";

/// [`LOOPBACK_BODY`] with these tools declared (a name, a description and a schema each).
pub fn loopback_body_with(tools: &[&str]) -> String {
    let tools: Vec<Value> = tools.iter().map(|name| json!({ "name": name, "description": TOOL_DESCRIPTION, "input_schema": { "type": "object", "properties": {} } })).collect();
    json!({ "model": "claude-fake-9", "max_tokens": 1024, "stream": true, "messages": [{ "role": "user", "content": [{ "type": "text", "text": "Reply with exactly: ok" }] }], "tools": tools }).to_string()
}

impl Bin {
    /// Writes `calls` as `<prefix>.N.*` (the last repeats; an empty list is one empty answer) and their number as `<prefix>s`.
    fn write_calls(s: &Path, prefix: &str, calls: &[Call]) {
        let write = |name: &str, text: &str| fs::write(s.join(name), format!("{text}\n")).expect("scenario file");
        write(&format!("{prefix}s"), &calls.len().max(1).to_string());
        let calls = if calls.is_empty() { vec![empty()] } else { calls.to_vec() };
        for (i, call) in calls.iter().enumerate() {
            let name = |ext: &str| format!("{prefix}.{}.{ext}", i + 1);
            match call {
                Call::Output { stdout, stderr, code } => {
                    write(&name("mode"), "output");
                    fs::write(s.join(name("stdout")), stdout).expect("stdout");
                    fs::write(s.join(name("stderr")), stderr).expect("stderr");
                    write(&name("code"), &code.to_string());
                }
                Call::Flood { bytes } => {
                    write(&name("mode"), "flood");
                    write(&name("bytes"), &bytes.to_string());
                }
                Call::Hang { grandchild, on_sigterm } => {
                    write(&name("mode"), "hang");
                    if let Some((pid_file, ignore)) = grandchild {
                        write(&name("grandchild"), &pid_file.display().to_string());
                        if *ignore {
                            write(&name("ignore"), "yes");
                        }
                    }
                    if let Some(text) = on_sigterm {
                        fs::write(s.join(name("onsigterm")), text).expect("onsigterm");
                    }
                }
            }
        }
    }

    pub fn set(&self, scenario: &Scenario) {
        let s = self.dir.join("scenario");
        let _ = fs::remove_dir_all(&s);
        fs::create_dir_all(&s).expect("scenario dir");
        let write = |name: &str, text: &str| fs::write(s.join(name), format!("{text}\n")).expect("scenario file");
        write("help", if scenario.help_without_tools { "without-tools" } else { "with-tools" });
        write("auth", if scenario.auth.is_empty() { "subscription" } else { scenario.auth });
        Bin::write_calls(&s, "call", &scenario.calls);
    }

    pub fn set_omp(&self, scenario: &OmpScenario) {
        let s = self.dir.join("omp-scenario");
        let _ = fs::remove_dir_all(&s);
        fs::create_dir_all(&s).expect("omp scenario dir");
        fs::write(s.join("help"), omp_help(&scenario.missing_flags)).expect("help");
        fs::write(s.join("version"), format!("{}\n", scenario.version)).expect("version");
        fs::write(s.join("accounts"), format!("{}\n", scenario.accounts)).expect("accounts");
        if scenario.slow_tokens {
            fs::write(s.join("slow"), "yes\n").expect("slow");
        }
        for (provider, accounts) in &scenario.accounts_for {
            fs::write(s.join(format!("accounts.{provider}")), format!("{accounts}\n")).expect("accounts for a provider");
        }
        fs::write(s.join("broker"), format!("{}\n", scenario.broker)).expect("broker");
        let (list_mode, list) = match &scenario.models {
            ModelList::Standard => ("ok", FAKE_MODELS),
            ModelList::Text(text) => ("ok", text.as_str()),
            ModelList::Fails => ("fail", ""),
        };
        fs::write(s.join("models.mode"), format!("{list_mode}\n")).expect("models mode");
        fs::write(s.join("models.out"), list).expect("models output");
        let (mode, roles) = scenario.default_model.config_get();
        fs::write(s.join("config.mode"), format!("{mode}\n")).expect("config mode");
        fs::write(s.join("config.out"), roles).expect("config output");
        Bin::write_calls(&s, "probe", &scenario.probes);
        Bin::write_calls(&s, "call", &scenario.calls);
        Bin::write_calls(&s, "loopback", &scenario.loopbacks);
        if let Some((target, body)) = &scenario.loopback_request {
            fs::write(s.join("loopback.path"), format!("{target}\n")).expect("loopback path");
            fs::write(s.join("loopback.body"), body).expect("loopback body");
        }
    }

    /// Every invocation of the fake `claude` so far, in order.
    pub fn records(&self) -> Vec<Record> {
        Bin::read_records(&self.dir.join("rec"))
    }

    /// Every invocation of the fake `omp` so far, in order.
    pub fn omp_records(&self) -> Vec<Record> {
        Bin::read_records(&self.dir.join("omp-rec"))
    }

    fn read_records(rec: &Path) -> Vec<Record> {
        let Ok(entries) = fs::read_dir(rec) else { return Vec::new() };
        let mut stems: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".kind").map(str::to_string))
            .collect();
        stems.sort();
        stems
            .iter()
            .map(|stem| {
                let read = |ext: &str| fs::read(rec.join(format!("{stem}.{ext}"))).unwrap_or_default();
                let text = |ext: &str| String::from_utf8_lossy(&read(ext)).into_owned();
                let split = |bytes: Vec<u8>| -> Vec<String> {
                    let mut parts: Vec<String> = bytes.split(|b| *b == 0).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
                    parts.pop(); // every item ends in NUL
                    parts
                };
                let env = split(read("env"))
                    .into_iter()
                    .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                    .collect();
                let lines = |ext: &str| text(ext).lines().map(str::to_string).collect::<Vec<_>>();
                Record {
                    kind: text("kind"),
                    argv: split(read("argv")),
                    stdin: text("stdin"),
                    env,
                    cwd: PathBuf::from(text("cwd").trim_end()),
                    cwd_entries: lines("cwdentries"),
                    agent: lines("agent"),
                    overlay: text("overlay"),
                    home_entries: lines("homeentries"),
                    pid: text("pid").trim().parse().unwrap_or(0),
                    modes: lines("modes"),
                    models: text("models"),
                    models_mode: text("modelsmode").trim().to_string(),
                    response: text("response"),
                }
            })
            .collect()
    }

    /// The `-p` invocations of the fake `claude` only.
    pub fn prints(&self) -> Vec<Record> {
        self.records().into_iter().filter(|r| r.kind == "print").collect()
    }

    /// The prompt runs of the fake `omp` that were not the probe: the ones that carry the repository's diff.
    pub fn omp_prints(&self) -> Vec<Record> {
        self.omp_records().into_iter().filter(|r| r.kind == "print").collect()
    }

    pub fn kinds(&self) -> Vec<String> {
        self.records().into_iter().map(|r| r.kind).collect()
    }

    pub fn omp_kinds(&self) -> Vec<String> {
        self.omp_records().into_iter().map(|r| r.kind).collect()
    }

    /// The fake omp's own agent directory: where the login is looked for.
    pub fn login_dir(&self) -> PathBuf {
        self.dir.join(".omp").join("agent")
    }

    /// The most `omp token` calls that were running at the same moment.
    pub fn most_tokens_at_once(&self) -> usize {
        fs::read_to_string(self.dir.join("inflight-log")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).max().unwrap_or(0)
    }

    /// A directory of this bin's own to make the scratch directories of the runs against it in (`GenOpts.tmp`, `CallOptions.tmp`): the shared
    /// temp directory is never looked at, so a leak shows up as an entry in [`Bin::left_in_tmp`].
    pub fn tmp(&self) -> PathBuf {
        let tmp = self.dir.join("tmp");
        fs::create_dir_all(&tmp).expect("tmp root");
        tmp
    }

    /// What is in [`Bin::tmp`], by name: empty when every scratch directory of every run was removed.
    pub fn left_in_tmp(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.tmp()).expect("tmp root").filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// The environment a test hands to the code under test: this directory is the whole PATH and `HOME`, and [`Bin::tmp`] is `TMPDIR` (where the
    /// command line makes its scratch directories).
    pub fn env(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let dir = self.dir.display().to_string();
        let mut env = vec![("PATH".to_string(), dir.clone()), ("HOME".to_string(), dir), ("TMPDIR".to_string(), self.tmp().display().to_string())];
        env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        env
    }
}

/// False once the process has ended, a zombie nobody has reaped yet included.
pub fn is_alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit_once(')').is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z')),
        Err(_) => true,
    }
}

/// Polls until `test` is true; false when `timeout` passes first.
pub fn wait_for(timeout: std::time::Duration, mut test: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + timeout;
    while !test() {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    true
}

pub fn read_pid(file: &Path) -> Option<i32> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}
