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

impl Fake {
    /// A fresh folder `root/bin` holding the fake `claude` (or, with `claude` false, only the tools: no `claude` on its PATH).
    pub fn new(root: &Path, claude: bool) -> Fake {
        let dir = root.join("bin");
        std::fs::create_dir_all(&dir).expect("bin dir");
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

    /// The environment of the generator that finds this fake: the whole `PATH`, and `HOME`.
    pub fn env(&self) -> Vec<(String, String)> {
        let dir = self.dir.display().to_string();
        vec![("PATH".to_owned(), dir.clone()), ("HOME".to_owned(), dir)]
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
