//! A `gh` and a `glab` that are shell scripts at the front of PATH, for the tests of `forge`: each call is logged (its arguments one by one, the
//! login variables the child saw, what it read on stdin), and what a call prints, exits with or waits for is a file in the shim directory, named
//! by the call's *key* (`glab_list`, `glab_fingerprint`, `gh_graphql`, ...). `key.out.<n>` (and `.exit.<n>`, `.err.<n>`) answers the n-th call of
//! that key, where there is one, instead of `key.out`. The tests of one binary share PATH and the shim, so each holds [`begin`]'s guard.
//! `git` is the real one, run in throwaway repositories.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};

use super::{Temp, temp_dir_until_exit};

const SCRIPT: &str = r#"#!/bin/sh
d=$(dirname "$0")
tool=$(basename "$0")
input=$(cat)
last=
for a in "$@"; do last=$a; done
{
  echo "CALL $tool"; for a in "$@"; do printf 'ARG %s\n' "$a"; done
  echo "ENV $GH_PROMPT_DISABLED $GIT_TERMINAL_PROMPT"
  echo "LOGIN ${GITLAB_HOST-unset}|${GITLAB_TOKEN-unset}|${GITLAB_ACCESS_TOKEN-unset}|${OAUTH_TOKEN-unset}"
  printf 'IN %s\n' "$input"
} >> "$d/calls.log"
case "$tool $1 $2" in
  "gh pr list") key=gh_list;;
  "gh pr view") key=gh_view;;
  "gh api "*)
    case "$last" in
      user) key=gh_user;;
      *) key=gh_graphql;;
    esac;;
  "glab mr list") key=glab_list;;
  "glab mr view") key=glab_view;;
  "glab auth status") key=glab_auth;;
  "glab api "*)
    case "$last" in
      graphql)
        case "$input" in
          *userNotesCount*) key=glab_fingerprint;;
          *discussions\(first*) key=glab_watch_full;;
          *"notes(filter: ONLY_COMMENTS, last: 50)"*) key=glab_watch_lean;;
          *) key=glab_graphql;;
        esac;;
      */draft_notes/bulk_publish) key=glab_publish;;
      */draft_notes/[0-9]*) key=glab_draft_delete;;
      */draft_notes|*/draft_notes\?*)
        case " $* " in
          *" POST "*) key=glab_draft_create;;
          *) key=glab_drafts;;
        esac;;
      *pipelines/*/jobs*) key=glab_jobs;;
      */approvals) key=glab_approvals;;
      */notes\?*) key=glab_notes;;
      */discussions\?*) key=glab_discussions;;
      user) key=glab_user;;
      projects/[0-9]*) key=glab_project;;
      *) key=glab_api;;
    esac;;
  *) echo "unexpected: $tool $*" >&2; exit 99;;
esac
n=$(cat "$d/$key.n" 2>/dev/null || echo 0); n=$((n + 1)); echo $n > "$d/$key.n"
pick() { if [ -f "$d/$key.$1.$n" ]; then echo "$d/$key.$1.$n"; else echo "$d/$key.$1"; fi; }
if [ -f "$d/$key.sleep" ]; then echo $$ > "$d/$key.pid"; exec sleep "$(cat "$d/$key.sleep")"; fi
if [ -f "$d/$key.big" ]; then head -c 9000000 /dev/zero | tr '\0' 'x'; exit 0; fi
if [ -f "$d/$key.bigfirst" ] && [ ! -f "$d/$key.seen" ]; then : > "$d/$key.seen"; head -c 9000000 /dev/zero | tr '\0' 'x'; exit 0; fi
[ -f "$(pick err)" ] && cat "$(pick err)" >&2
[ -f "$(pick out)" ] && cat "$(pick out)"
code=0
[ -f "$(pick exit)" ] && code=$(cat "$(pick exit)")
exit "$code"
"#;

pub struct World {
    pub shim: Temp,
    pub git_only: Temp,
    lock: Mutex<()>,
}

static WORLD: LazyLock<World> = LazyLock::new(|| {
    let shim = temp_dir_until_exit();
    for name in ["gh", "glab"] {
        let path = shim.path.join(name);
        std::fs::write(&path, SCRIPT).expect("write shim");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod shim");
    }
    // A PATH with git and nothing else: gh and glab are not installed.
    let git_only = temp_dir_until_exit();
    std::os::unix::fs::symlink(super::real_git(), git_only.path.join("git")).expect("link git");
    let original = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![shim.path.clone()];
    dirs.extend(std::env::split_paths(&original));
    // SAFETY: every test of the binary forces this LazyLock before it starts a process.
    unsafe { std::env::set_var("PATH", std::env::join_paths(dirs).expect("join PATH")) };
    World { shim, git_only, lock: Mutex::new(()) }
});

/// The lock, and a shim with nothing said and nothing logged.
pub fn begin() -> (&'static World, MutexGuard<'static, ()>) {
    let w = &*WORLD;
    let guard = w.lock.lock().unwrap_or_else(|e| e.into_inner());
    w.reset();
    (w, guard)
}

impl World {
    /// Nothing said, nothing logged, nothing remembered of any host: a new scene inside one test (which holds the guard of [`begin`] already).
    pub fn reset(&self) {
        for entry in std::fs::read_dir(&self.shim.path).expect("shim dir").flatten() {
            if entry.file_name().to_string_lossy().contains('.') {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        rundr_explain::forge::glab::forget_reads(None);
    }
}

/// One call, as the shim logged it.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub tool: String,
    pub args: Vec<String>,
    /// `GH_PROMPT_DISABLED GIT_TERMINAL_PROMPT` as the child saw them.
    pub env: String,
    /// What the child read on stdin.
    pub input: String,
    /// `GITLAB_HOST|GITLAB_TOKEN|GITLAB_ACCESS_TOKEN|OAUTH_TOKEN` as the child saw them (`unset` for a variable that was not there).
    pub login: String,
}

impl Call {
    /// The words the call was for: `mr list`, `api graphql`, `auth status`, `api projects/…`.
    pub fn what(&self) -> String {
        // The options' own values (`--hostname gitlab.com`, `--method GET`) are not words of the call.
        let mut words = Vec::new();
        let mut args = self.args.iter();
        while let Some(arg) = args.next() {
            if ["--hostname", "--method", "--header", "--input", "--output", "-R", "--source-branch", "--per-page", "--page"].contains(&arg.as_str()) {
                args.next();
            } else if !arg.starts_with('-') {
                words.push(arg.clone());
            }
        }
        words.into_iter().take(2).collect::<Vec<_>>().join(" ")
    }
}

impl World {
    /// What `key`'s calls print (the n-th call's, with `n`: see the module).
    pub fn says(&self, key: &str, out: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.out")), out).expect("write out");
        self
    }

    pub fn says_nth(&self, key: &str, n: u32, out: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.out.{n}")), out).expect("write out");
        self
    }

    /// What a call prints: the file `tests/fixtures/glab/<name>`.
    pub fn says_fixture(&self, key: &str, name: &str) -> &Self {
        self.says(key, &fixture(name))
    }

    pub fn fails(&self, key: &str, code: i32, stderr: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.exit")), code.to_string()).expect("write exit");
        std::fs::write(self.shim.path.join(format!("{key}.err")), format!("{stderr}\n")).expect("write err");
        self
    }

    pub fn fails_nth(&self, key: &str, n: u32, code: i32, stderr: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.exit.{n}")), code.to_string()).expect("write exit");
        std::fs::write(self.shim.path.join(format!("{key}.err.{n}")), format!("{stderr}\n")).expect("write err");
        self
    }

    pub fn hangs(&self, key: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.sleep")), "30").expect("write sleep");
        self
    }

    /// The first run of `key` prints more than the 8 MB cap; the runs after it print what `says` set.
    pub fn overflows_first(&self, key: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.bigfirst")), "").expect("write bigfirst");
        self
    }

    /// Every run of `key` prints more than the 8 MB cap.
    pub fn overflows(&self, key: &str) -> &Self {
        std::fs::write(self.shim.path.join(format!("{key}.big")), "").expect("write big");
        self
    }

    /// The calls in the log. An argument (or the stdin) of several lines, as a GraphQL query is, is one argument: the lines after the marked one are its.
    pub fn calls(&self) -> Vec<Call> {
        #[derive(Clone, Copy, PartialEq)]
        enum Open {
            Arg,
            Input,
            Neither,
        }
        let text = std::fs::read_to_string(self.shim.path.join("calls.log")).unwrap_or_default();
        let mut calls: Vec<Call> = Vec::new();
        let mut open = Open::Neither;
        for line in text.lines() {
            if let Some(tool) = line.strip_prefix("CALL ") {
                calls.push(Call { tool: tool.to_string(), args: Vec::new(), env: String::new(), input: String::new(), login: String::new() });
                open = Open::Neither;
            } else if let (Some(arg), Some(call)) = (line.strip_prefix("ARG "), calls.last_mut()) {
                call.args.push(arg.to_string());
                open = Open::Arg;
            } else if let (Some(env), Some(call)) = (line.strip_prefix("ENV "), calls.last_mut()) {
                call.env = env.to_string();
                open = Open::Neither;
            } else if let (Some(login), Some(call)) = (line.strip_prefix("LOGIN "), calls.last_mut()) {
                call.login = login.to_string();
                open = Open::Neither;
            } else if let (Some(input), Some(call)) = (line.strip_prefix("IN "), calls.last_mut()) {
                call.input = input.to_string();
                open = Open::Input;
            } else if let Some(call) = calls.last_mut() {
                let target = match open {
                    Open::Arg => call.args.last_mut(),
                    Open::Input => Some(&mut call.input),
                    Open::Neither => None,
                };
                if let Some(target) = target {
                    target.push('\n');
                    target.push_str(line);
                }
            }
        }
        calls
    }
}

/// `tests/fixtures/glab/<name>`.
pub fn fixture(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "glab", name].iter().collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
