//! Getting herdr-core for a person who has none, and a newer one when theirs is too old. rundr carries no core of its own: both are herdr's own way, the one its README gives. Only a press starts it.
//!
//! - **Install** is herdr's installer ([`INSTALL`]): it downloads the release for this computer, checks its checksum (on a Mac also its signature) and puts it in `~/.local/bin`.
//! - **Update** is `hc update`: it swaps the program and restarts the core, and the terminals keep running.
//!
//! Both do nothing to a core that is there and new enough, so a person who did it by hand meanwhile loses nothing by the press. Everything here waits: a worker calls it, never the window's thread.

use crate::hc::{Failure, Fix};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const INSTALLER: &str = "https://releases.herdr.dev/core/install.sh";

/// What Install does, as a person would type it.
pub const INSTALL: &str = "curl -fsSL https://releases.herdr.dev/core/install.sh | sh";

const UPDATE: &str = "hc update";

/// Long enough for a slow line (the download is about 4 MB), and an end for one that has stopped.
const PATIENCE: Duration = Duration::from_secs(10 * 60);

/// Whether rundr can install herdr-core here: herdr's installer is for Linux and macOS, and a person who names the folders to look in (`HERDR_CORE_DIRS`) would not get what it installs.
pub fn can_install() -> bool {
    cfg!(any(target_os = "linux", target_os = "macos")) && std::env::var_os("HERDR_CORE_DIRS").is_none()
}

/// Does what the card's button says, and returns when it is done: then connecting is worth another try.
pub fn run(fix: Fix) -> Result<(), Failure> {
    match fix {
        Fix::Install => install().map_err(|why| failed(fix, why)),
        Fix::Update => {
            let mut update = crate::spawn::command(crate::core_bin::path());
            update.args(["--json", "update"]);
            wait(update, PATIENCE).map(drop).map_err(|why| failed(fix, why))
        }
        Fix::Rundr => Ok(()),
    }
}

fn install() -> Result<(), String> {
    if crate::core_bin::find(None).is_some() {
        return Ok(());
    }
    // The whole script first, and only then a shell for it: one that was cut off half-way is never run.
    let mut fetch = crate::spawn::command("curl");
    fetch.args(["-fsSL", "--retry", "2", "--connect-timeout", "10", "--max-time", "60", INSTALLER]);
    let script = wait(fetch, PATIENCE)?;
    let mut shell = crate::spawn::command("sh");
    shell.arg("-c").arg(script);
    wait(shell, PATIENCE)?;
    match crate::core_bin::find(None) {
        Some(_) => Ok(()),
        None => Err("The installer finished, but no herdr-core was found.".into()),
    }
}

/// The card after a fix that did not work. Its button is "Try again", which looks for the core and leads back to the fix when it is still needed.
pub fn failed(fix: Fix, why: String) -> Failure {
    let (what, command) = if fix == Fix::Install { ("install", INSTALL) } else { ("update", UPDATE) };
    Failure {
        title: format!("Couldn\u{2019}t {what} the terminal service"),
        detail: why,
        hint: "Try again, or run this in a terminal to see more. It needs an internet connection.".into(),
        command: Some(command.into()),
        fix: None,
    }
}

/// Runs `cmd` to its end and returns what it printed, or why it did not work in a line or two. After `patience` it is ended with everything it started.
fn wait(mut cmd: Command, patience: Duration) -> Result<String, String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("It needs {name}, which was not found on this computer."),
        _ => format!("Cannot run {name}: {e}"),
    })?;
    let (out, err) = (read(child.stdout.take()), read(child.stderr.take()));
    let deadline = Instant::now() + patience;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                // SAFETY: a signal to the group this child leads; it has not been waited for, so the number is still its own.
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err("It took too long, so rundr stopped it.".into());
            }
        }
    };
    // Not to the pipes' end: a core that was started on the way may hold them for as long as it runs.
    let said = |pipe: mpsc::Receiver<String>| pipe.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    if status.success() {
        return Ok(said(out));
    }
    Err(reason(&said(err)).unwrap_or_else(|| format!("{name} ended with {status}.")))
}

/// All of `pipe` as text, once it has closed.
fn read(pipe: Option<impl std::io::Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    rx
}

/// What an error output says, for a person: `hc`'s own message and what it advises, else the last two lines, at most 300 characters.
fn reason(err: &str) -> Option<String> {
    let last = err.lines().rev().find(|l| !l.trim().is_empty())?;
    let told = serde_json::from_str::<serde_json::Value>(last).ok().and_then(|v| {
        let (message, hint) = (v["error"]["message"].as_str()?.to_owned(), v["error"]["hint"].as_str().unwrap_or_default().to_owned());
        Some(if hint.is_empty() { message } else { format!("{message}: {hint}") })
    });
    let text = told.unwrap_or_else(|| {
        let mut lines: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).rev().take(2).collect();
        lines.reverse();
        lines.join(" ")
    });
    Some(text.chars().filter(|c| !c.is_control()).take(300).collect())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[test]
    fn a_step_that_fails_says_why_in_its_own_words() {
        assert_eq!(wait(sh("echo script"), PATIENCE).unwrap(), "script\n");
        let why = |script: &str| wait(sh(script), PATIENCE).unwrap_err();
        assert_eq!(why("echo 'hc: needs curl' >&2; exit 1"), "hc: needs curl");
        assert_eq!(why(r#"echo '{"error":{"code":"refused","message":"hc belongs to homebrew","hint":"brew upgrade herdr-core"}}' >&2; exit 1"#), "hc belongs to homebrew: brew upgrade herdr-core");
        assert!(why("exit 3").contains('3'), "one that says nothing has its exit code");
        assert!(wait(Command::new("/nowhere/hc"), PATIENCE).unwrap_err().contains("needs /nowhere/hc"));
    }

    /// A core that is started on the way keeps the pipes it was given: the step is over when its own program is.
    #[test]
    fn a_program_left_running_does_not_hold_the_step_and_a_step_that_hangs_ends_with_all_it_started() {
        let begun = Instant::now();
        let pid = wait(sh("sleep 20 >/dev/null & echo $!"), PATIENCE).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(10), "it waited for the program left behind");
        let _ = Command::new("kill").arg(pid.trim()).status();

        let folder = rundr_testkit::tmp::Tmp::new("setup-hang");
        let file = folder.join("pid");
        assert!(wait(sh(&format!("sleep 20 & echo $! > '{}'; wait", file.display())), Duration::from_millis(500)).unwrap_err().contains("too long"));
        let pid = std::fs::read_to_string(file).unwrap();
        let alive = || Command::new("kill").args(["-0", pid.trim()]).stderr(Stdio::null()).status().unwrap().success();
        let end = Instant::now() + Duration::from_secs(5);
        while alive() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(), "what it started is still running");
    }
}
