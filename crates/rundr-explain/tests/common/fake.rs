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
use serde_json::json;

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

#[derive(Clone, Debug, Default)]
pub struct Scenario {
    pub help_without_tools: bool,
    /// `subscription` when empty.
    pub auth: &'static str,
    pub calls: Vec<Call>,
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
    pub pid: i32,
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

/// Where each basic tool the script needs is, found on the PATH the tests started with.
fn real_tool(name: &str) -> PathBuf {
    let path = std::env::var("PATH").unwrap_or_default();
    find_on_path(name, Some(&path)).unwrap_or_else(|| panic!("the tests need `{name}` on PATH"))
}

/// A fresh bin directory under `root` holding symlinks to git and the basic tools, and the fake `claude` unless
/// told otherwise. Scenario: the default one (a working CLI that has no calls).
pub fn make_bin(root: &Temp, claude: Claude) -> Bin {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = root.path.join(format!("bin-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir(&dir).expect("bin dir");
    symlink(real_git(), dir.join("git")).expect("link git");
    for tool in ["cat", "env", "sleep", "head", "tr", "ls", "mkdir"] {
        symlink(real_tool(tool), dir.join(tool)).unwrap_or_else(|e| panic!("link {tool}: {e}"));
    }
    match claude {
        Claude::Fake => {
            fs::write(dir.join("claude"), SCRIPT).expect("write fake claude");
            fs::set_permissions(dir.join("claude"), fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        Claude::Broken => {
            fs::write(dir.join("claude"), "#!/nonexistent/explain-mr-test-interpreter\n").expect("write broken claude");
            fs::set_permissions(dir.join("claude"), fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        Claude::None => {}
    }
    let bin = Bin { dir };
    bin.set(&Scenario::default());
    bin
}

impl Bin {
    pub fn set(&self, scenario: &Scenario) {
        let s = self.dir.join("scenario");
        let _ = fs::remove_dir_all(&s);
        fs::create_dir_all(&s).expect("scenario dir");
        let write = |name: &str, text: &str| fs::write(s.join(name), format!("{text}\n")).expect("scenario file");
        write("help", if scenario.help_without_tools { "without-tools" } else { "with-tools" });
        write("auth", if scenario.auth.is_empty() { "subscription" } else { scenario.auth });
        write("calls", &scenario.calls.len().max(1).to_string());
        let calls = if scenario.calls.is_empty() { vec![empty()] } else { scenario.calls.clone() };
        for (i, call) in calls.iter().enumerate() {
            let name = |ext: &str| format!("call.{}.{ext}", i + 1);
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

    /// Every invocation so far, in order.
    pub fn records(&self) -> Vec<Record> {
        let rec = self.dir.join("rec");
        let Ok(entries) = fs::read_dir(&rec) else { return Vec::new() };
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
                Record {
                    kind: text("kind"),
                    argv: split(read("argv")),
                    stdin: text("stdin"),
                    env,
                    cwd: PathBuf::from(text("cwd").trim_end()),
                    cwd_entries: text("cwdentries").lines().map(str::to_string).collect(),
                    pid: text("pid").trim().parse().unwrap_or(0),
                }
            })
            .collect()
    }

    /// The `-p` invocations only.
    pub fn prints(&self) -> Vec<Record> {
        self.records().into_iter().filter(|r| r.kind == "print").collect()
    }

    pub fn kinds(&self) -> Vec<String> {
        self.records().into_iter().map(|r| r.kind).collect()
    }

    /// The environment a test hands to the code under test: this directory is the whole PATH.
    pub fn env(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut env = vec![("PATH".to_string(), self.dir.display().to_string()), ("HOME".to_string(), self.dir.display().to_string())];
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
