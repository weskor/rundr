//! The shell action: "a fixed shell command on each trigger without a model" (OpenCode, `packages/core/src/automation/shell.ts`, MIT), with OpenCode's rules adapted.
//!
//! * **Off** unless the Settings switch "Allow shell actions in automations" is on (default off), and approved once by the person for this exact command, in the window; any edit to the
//!   command needs approval again ([`crate::model::Definition::shell_approved`]; the engine refuses a command that is not the approved one). Neither an agent nor the command line can approve.
//! * Runs in the **workspace folder**, through the process seam of the crate (`rundr_explain::git::run_tool`: an argument array, a cleaned environment, a cap on output, a timeout that
//!   kills the child), with **no stdin**, a **60 s timeout** ([`TIMEOUT`]) and at most **32 KiB** of output ([`OUTPUT_MAX`]): the history records the command, the exit code and the output tail.
//! * The shell is chosen as OpenCode's `ShellSelect` does for "compat": `$SHELL` when it exists and is not one that cannot take POSIX commands (fish, nu), else the first such shell of
//!   `/etc/shells`, else `/bin/sh`; on Windows PowerShell. It is started with `-c <command>`.
//! * A command still running at the timeout is stopped; it never moves to the background.

use std::path::Path;
use std::time::Duration;

use rundr_explain::git::{GitErrorCode, Overflow, RunOptions, run_tool};

pub const TIMEOUT: Duration = Duration::from_secs(60);
pub const OUTPUT_MAX: usize = 32 * 1024;

/// Shells that do not take a POSIX command line: never chosen.
const DENIED: [&str; 2] = ["fish", "nu"];

fn acceptable(path: &str) -> bool {
    let name = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("");
    !DENIED.contains(&name) && Path::new(path).is_file()
}

/// The shell program and the arguments that precede the command.
pub fn select() -> (String, Vec<String>) {
    if cfg!(windows) {
        return ("powershell.exe".to_owned(), vec!["-NoProfile".to_owned(), "-Command".to_owned()]);
    }
    if let Ok(shell) = std::env::var("SHELL")
        && acceptable(&shell)
    {
        return (shell, vec!["-c".to_owned()]);
    }
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    let found = listed.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).find(|l| acceptable(l));
    (found.unwrap_or("/bin/sh").to_owned(), vec!["-c".to_owned()])
}

/// What a command did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// `None`: it could not be started, timed out or was ended by a signal.
    pub exit: Option<i32>,
    /// The tail of what it printed (and of its error output when it failed), at most [`OUTPUT_MAX`] bytes.
    pub output: String,
}

fn tail(mut text: String) -> String {
    if text.len() > OUTPUT_MAX {
        let mut start = text.len() - OUTPUT_MAX + '\u{2026}'.len_utf8();
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text = format!("\u{2026}{}", &text[start..]);
    }
    text
}

/// Runs `command` in `directory`. Blocks: the app runs it on a worker.
pub fn run(directory: &Path, command: &str) -> Ran {
    let (program, mut args) = select();
    args.push(command.to_owned());
    let options = RunOptions::new(directory).timeout(TIMEOUT).max_bytes(OUTPUT_MAX * 4).overflow(Overflow::Truncate);
    match run_tool(&program, &args, options) {
        Ok(out) => Ran { exit: Some(0), output: tail(crate::text::clean_block(&out.text(), OUTPUT_MAX, true)) },
        Err(e) => {
            let text = format!("{}{}", String::from_utf8_lossy(&e.stdout), e.stderr);
            let text = if text.trim().is_empty() { e.message.clone() } else { text };
            let exit = match e.code {
                GitErrorCode::Exit(n) => Some(n),
                _ => None,
            };
            let note = match e.code {
                GitErrorCode::Timeout => format!("stopped after {} s\n{text}", TIMEOUT.as_secs()),
                _ => text,
            };
            Ran { exit, output: tail(crate::text::clean_block(&note, OUTPUT_MAX, true)) }
        }
    }
}
