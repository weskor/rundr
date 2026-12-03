//! A stand-in for the `claude` CLI for the tests that generate a walkthrough: a shell script named `claude` in a temp folder that is the
//! whole `PATH` of the generator (the app's `RUNDR_TEST_CLAUDE_DIR`, or `Rundr::generate_env`), next to symlinks to the two tools it
//! needs. It answers `--help` and `auth status` like a subscription login, and a `-p` call as the mode says: print an answer, fail with
//! exit 1, or hang until it is killed. Every `-p` call is recorded (its arguments in `args`, its prompt in `prompt`, then its pid in `pids`: the
//! pid last, so a test that sees the call counted can read the rest), so a test can say how
//! many times it ran and whether the process is gone. Port of the idea of `crates/rundr-explain/tests/common/fake.rs`.
//!
//! Included by the unit tests of `app/src/change/tests.rs` with `#[path]` and by the integration tests through `mod common`.
#![allow(dead_code)]

use serde_json::{Value, json};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

const SCRIPT: &str = r#"#!/bin/sh
D="${0%/*}"
has() { for a in "$@"; do [ "$a" = "$WANT" ] && return 0; done; return 1; }
WANT=--help
if has "$@"; then
  echo 'Usage: claude [options] [command] [prompt]'
  echo
  echo 'Options:'
  echo '  --allowedTools, --allowed-tools <tools...>'
  echo '      Comma or space-separated list of tool names to allow'
  echo '  -p, --print                           Print response and exit'
  echo '  --tools <tools...>                    Built-in tools to make available: "" for none'
  echo '  --model <model>                       Model for the current session'
  exit 0
fi
if [ "$1" = auth ] && [ "$2" = status ]; then
  echo '{"loggedIn": true, "authMethod": "claude.ai", "apiProvider": "firstParty", "subscriptionType": "max"}'
  exit 0
fi
WANT=-p
if has "$@"; then
  printf '%s\n' "$@" > "$D/args"
  cat > "$D/prompt"
  echo "$$" >> "$D/pids"
  read -r mode < "$D/mode"
  case "$mode" in
    answer) cat "$D/answer"; exit 0 ;;
    exit1) echo "claude: the model is overloaded" >&2; exit 1 ;;
    hang) sleep 1000 & wait ;;
  esac
fi
echo 'fake claude: unexpected arguments' >&2
exit 64
"#;

/// What a `-p` call does.
pub enum Mode {
    /// Prints `text` in the envelope `claude -p --output-format json` prints.
    Answer(String),
    /// Prints a line to stderr and exits 1.
    Exit1,
    /// Never answers; runs until it is killed.
    Hang,
}

pub struct Fake {
    /// The folder to use as the whole `PATH`.
    pub dir: PathBuf,
}

fn tool(name: &str) -> PathBuf {
    let path = std::env::var("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()).unwrap_or_else(|| panic!("the tests need `{name}` on PATH"))
}

impl Drop for Fake {
    /// Ends every model the fake started, with the process group it was started in, before its folder is removed: a test that failed half way
    /// must not leave one running in a folder that is gone.
    fn drop(&mut self) {
        for pid in self.pids().into_iter().chain(self.omp_pids()).filter(|pid| *pid > 1) {
            // SAFETY: kill(2) on a process group of the fake's own; a group that is gone gives ESRCH, which is what is wanted.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
}

impl Fake {
    /// A fresh folder `root/bin` holding the fake `claude` (or, with `claude` false, only the tools: no `claude` on its PATH).
    pub fn new(root: &Path, claude: bool) -> Fake {
        let dir = root.join("bin");
        std::fs::create_dir_all(&dir).expect("bin dir");
        std::fs::create_dir_all(dir.join("tmp")).expect("tmp dir");
        for name in ["cat", "sleep"] {
            let _ = symlink(tool(name), dir.join(name));
        }
        if claude {
            std::fs::write(dir.join("claude"), SCRIPT).expect("write the fake claude");
            std::fs::set_permissions(dir.join("claude"), std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        let fake = Fake { dir };
        fake.set(Mode::Exit1);
        fake
    }

    pub fn set(&self, mode: Mode) {
        let (name, answer) = match mode {
            Mode::Answer(text) => ("answer", Some(envelope_of(&text))),
            Mode::Exit1 => ("exit1", None),
            Mode::Hang => ("hang", None),
        };
        std::fs::write(self.dir.join("mode"), format!("{name}\n")).expect("mode");
        if let Some(answer) = answer {
            std::fs::write(self.dir.join("answer"), answer).expect("answer");
        }
    }

    /// The pids of the `-p` calls so far.
    pub fn pids(&self) -> Vec<i32> {
        std::fs::read_to_string(self.dir.join("pids")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
    }

    /// How many times a model was asked.
    pub fn calls(&self) -> usize {
        self.pids().len()
    }

    /// The prompt of the last call.
    pub fn prompt(&self) -> String {
        std::fs::read_to_string(self.dir.join("prompt")).unwrap_or_default()
    }

    /// The arguments of the last call, one to a line.
    pub fn args(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("args")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// The folder the generator makes its scratch folders in (`TMPDIR` of [`Fake::env`]): nothing may be left in it.
    pub fn tmp(&self) -> PathBuf {
        self.dir.join("tmp")
    }

    /// The names in [`Fake::tmp`]: empty when every scratch folder of every run was removed.
    pub fn left_in_tmp(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.tmp()).map(|d| d.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        names.sort();
        names
    }

    /// The environment of the generator that finds this fake: the whole `PATH`, `HOME` and `TMPDIR`.
    pub fn env(&self) -> Vec<(String, String)> {
        let dir = self.dir.display().to_string();
        vec![("PATH".to_owned(), dir.clone()), ("HOME".to_owned(), dir), ("TMPDIR".to_owned(), self.tmp().display().to_string())]
    }
}

/// The envelope `claude -p --output-format json` prints for a successful answer.
pub fn envelope_of(text: &str) -> String {
    format!("{}\n", json!({ "type": "result", "subtype": "success", "is_error": false, "result": text, "modelUsage": { "claude-fake-1": {} } }))
}

/// False once the process has ended, a zombie nobody has reaped yet included.
pub fn is_alive(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit_once(')').is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z')),
        Err(_) => false,
    }
}

/// Polls until `test` is true; false when `secs` pass first.
pub fn wait_for(secs: f64, mut test: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(secs);
    while !test() {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    true
}

/// An answer that passes every check for `index`: three steps over the first hunks that may be quoted (not a lock file, a binary or a
/// deleted file), each excerpt two lines from the hunk's first added line.
pub fn good_answer(index: &rundr_explain::model::DiffIndex, title: &str) -> Value {
    use rundr_explain::model::{FileStatus, Marker};
    let usable: Vec<&rundr_explain::model::Hunk> = index.files.iter().filter(|f| !f.is_lock && !f.binary && f.status != FileStatus::Deleted).flat_map(|f| &f.hunks).collect();
    assert!(!usable.is_empty(), "good_answer needs a diff with a hunk that may be quoted");
    let steps: Vec<Value> = (0..3)
        .map(|i| {
            let hunk = usable[i % usable.len()];
            let at = hunk.lines.iter().position(|l| l.marker == Marker::Add && !l.text.trim().is_empty()).unwrap_or(0);
            let to = (at + 1).min(hunk.lines.len() - 1);
            let excerpt = hunk.lines[at..=to].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n");
            json!({
                "title": format!("Step {}", i + 1),
                "narration": "The first function now hands every call to the helper, which runs it up to three times before giving up.",
                "hunk": hunk.ref_,
                "excerpt": excerpt,
                "focus": ["first"],
                "edges": [["first", "helper"]],
            })
        })
        .collect();
    json!({
        "title": title,
        "summary": "The first function retries a failing call up to three times.",
        "nodes": [
            { "id": "first", "label": "First", "kind": "module" },
            { "id": "helper", "label": "Helper", "kind": "function", "detail": "Runs the work again after a failure." },
        ],
        "edges": [{ "from": "first", "to": "helper", "label": "calls" }],
        "steps": steps,
    })
}

/// The fake `omp`, for the tests of the Settings' model CLI: `--help` lists the flags a real omp does, `--version` and `token <p> --list` answer
/// as a subscription login, and a `-p` run is either the probe (the fixed prompt: it prints `omp-probe`) or a call, which is recorded
/// (`omp-args`, `omp-prompt`, then `omp-pids`) and does what `omp-mode` says: print `omp-answer` (a stream of `--mode json` events), exit 1 or hang.
const OMP_SCRIPT: &str = r#"#!/bin/sh
D="${0%/*}"
has() { for a in "$@"; do [ "$a" = "$WANT" ] && return 0; done; return 1; }
WANT=--help
if has "$@"; then
  echo 'FLAGS'
  for f in --model=\<value\> --config=\<value\> --mode=\<value\> --no-tools --no-session --no-extensions --no-skills --no-rules --no-context-files --no-title --no-lsp --offline --no-judge --no-spotlight; do
    echo "      $f   Described."
  done
  exit 0
fi
WANT=--version
if has "$@"; then
  echo 'omp/19.1.0'
  exit 0
fi
if [ "$1" = config ]; then
  echo "$@" > "$D/omp-config-args"
  cat "$D/omp-config"
  exit 0
fi
if [ "$1" = models ]; then
  cat "$D/omp-models"
  exit 0
fi
if [ "$1" = token ]; then
  read -r accounts < "$D/omp-accounts"
  if [ "$accounts" = oauth ]; then echo "1. someone@example.com (Org)"; exit 0; fi
  echo "No OAuth accounts found for provider \"$2\"." >&2
  exit 1
fi
WANT=-p
if has "$@"; then
  cat > "$D/omp-in"
  if [ "$(cat "$D/omp-in")" = "Reply with exactly: ok" ]; then cat "$D/omp-probe"; exit 0; fi
  printf '%s\n' "$@" > "$D/omp-args"
  cat "$D/omp-in" > "$D/omp-prompt"
  echo "$$" >> "$D/omp-pids"
  read -r mode < "$D/omp-mode"
  case "$mode" in
    answer) cat "$D/omp-answer"; exit 0 ;;
    exit1) echo "error: omp: the model is overloaded" >&2; exit 1 ;;
    hang) sleep 1000 & wait ;;
  esac
fi
echo 'fake omp: unexpected arguments' >&2
exit 64
"#;

/// What a call of the fake `omp` does.
pub enum OmpMode {
    /// Prints a stream of events that ends in an assistant message with `text`, whose request declared `tools`.
    Answer(String, Vec<&'static str>),
    Exit1,
    Hang,
}

/// The events `omp -p --mode json` prints for one assistant answer; `tools` is what the request declared.
pub fn omp_events(text: &str, tools: &[&str]) -> String {
    let user = json!({ "role": "user", "content": [{ "type": "text", "text": "the prompt" }] });
    let assistant = json!({
        "role": "assistant", "content": [{ "type": "text", "text": text }], "api": "anthropic-messages", "provider": "anthropic", "model": "claude-fake-1",
        "stopReason": "stop", "requestControls": { "messageIndex": 1, "tools": { "declared": tools, "deferred": [], "active": tools } }, "credentialId": 5,
    });
    let lines = [
        json!({ "type": "session", "version": 3, "id": "fake", "cwd": "/nowhere" }),
        json!({ "type": "message_start", "message": user }),
        json!({ "type": "message_end", "message": user }),
        json!({ "type": "message_start", "message": assistant }),
        json!({ "type": "message_end", "message": assistant }),
        json!({ "type": "agent_end", "messages": [user, assistant] }),
    ];
    lines.iter().map(|l| format!("{l}\n")).collect()
}

impl Fake {
    /// Puts a fake `omp` next to the fake `claude` (or alone), with the login it would find under `HOME` (this folder): `.omp/agent/agent.db`.
    pub fn with_omp(self) -> Fake {
        std::fs::write(self.dir.join("omp"), OMP_SCRIPT).expect("write the fake omp");
        std::fs::set_permissions(self.dir.join("omp"), std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let agent = self.dir.join(".omp").join("agent");
        std::fs::create_dir_all(&agent).expect("agent dir");
        std::fs::write(agent.join("agent.db"), "a login").expect("agent.db");
        std::fs::write(self.dir.join("omp-accounts"), "oauth\n").expect("accounts");
        std::fs::write(
            self.dir.join("omp-models"),
            r#"{"models":[{"provider":"anthropic","kind":"chat","id":"claude-fake-1","name":"Claude Fake 1"},{"provider":"anthropic","kind":"chat","id":"claude-fake-2","name":"Claude Fake 2"},{"provider":"xai-oauth","kind":"chat","id":"grok-fake-1","name":"Grok Fake 1"}]}"#,
        )
        .expect("models");
        std::fs::write(self.dir.join("omp-probe"), omp_events("ok", &[])).expect("probe");
        self.omp_default(Some("anthropic/claude-fake-1"));
        self.omp_set(OmpMode::Exit1);
        self
    }

    pub fn omp_set(&self, mode: OmpMode) {
        let (name, answer) = match mode {
            OmpMode::Answer(text, tools) => ("answer", Some(omp_events(&text, &tools))),
            OmpMode::Exit1 => ("exit1", None),
            OmpMode::Hang => ("hang", None),
        };
        std::fs::write(self.dir.join("omp-mode"), format!("{name}\n")).expect("mode");
        if let Some(answer) = answer {
            std::fs::write(self.dir.join("omp-answer"), answer).expect("answer");
        }
    }

    /// `oauth`, or `none` for a provider with no subscription login.
    pub fn omp_accounts(&self, accounts: &str) {
        std::fs::write(self.dir.join("omp-accounts"), format!("{accounts}\n")).expect("accounts");
    }

    /// What the probe's request declares.
    pub fn omp_probe_declares(&self, tools: &[&str]) {
        std::fs::write(self.dir.join("omp-probe"), omp_events("ok", tools)).expect("probe");
    }

    /// The pids of the omp calls that carried a prompt (not the probe).
    pub fn omp_pids(&self) -> Vec<i32> {
        std::fs::read_to_string(self.dir.join("omp-pids")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
    }

    pub fn omp_calls(&self) -> usize {
        self.omp_pids().len()
    }

    pub fn omp_prompt(&self) -> String {
        std::fs::read_to_string(self.dir.join("omp-prompt")).unwrap_or_default()
    }

    pub fn omp_args(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("omp-args")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// What `omp config get modelRoles --json` says: `Some(model)` is the `default` role (the fake's default is `anthropic/claude-fake-1`), `None`
    /// has other roles set and no `default`.
    pub fn omp_default(&self, model: Option<&str>) {
        let roles = match model {
            Some(model) => json!({ "default": model, "smol": "anthropic/claude-smol-1:max" }),
            None => json!({ "smol": "anthropic/claude-smol-1:max" }),
        };
        let text = format!("{}\n", json!({ "key": "modelRoles", "value": roles, "type": "record", "description": "" }));
        std::fs::write(self.dir.join("omp-config"), text).expect("config");
    }

    /// The arguments of the last `omp config` call, on one line (empty when there was none).
    pub fn omp_config_args(&self) -> String {
        std::fs::read_to_string(self.dir.join("omp-config-args")).unwrap_or_default().trim().to_owned()
    }
}
