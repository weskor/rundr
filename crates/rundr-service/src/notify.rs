//! Telling the person from a process with no window: a system notification, where this platform can post one without an app (Linux: `notify-send`; macOS: an `osascript` banner). Where it cannot, nothing is
//! lost: what waits for the person is in the store, and the window shows it (the sidebar's marks, the Automations page, "Since you were last here") when it is opened.
//!
//! `RUNDR_NO_NOTIFY` posts nothing; `RUNDR_NOTIFY_LOG` appends `notification<TAB>title<TAB>body` to that file instead of posting (what a test or a lab reads). Which notifications the person wants is Settings›Notifications
//! (`settings.json`), which the app reads and puts behind [`Notifier`]; this crate has no settings.

use std::process::{Command, Stdio};

/// Which Settings switch a notification belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// "Automation sent or holds a message".
    Typed,
    /// "Automation notice".
    Notice,
    /// "Automation paused".
    Paused,
}

/// Somewhere to post a notification; the app's version asks the Settings first.
pub trait Notifier: Send + Sync {
    fn post(&self, kind: Kind, id: &str, title: &str, body: &str);
}

/// Posts every notification it is given, with the platform's own means ([`post_desktop`]).
pub struct Desktop;

impl Notifier for Desktop {
    fn post(&self, _kind: Kind, id: &str, title: &str, body: &str) {
        post_desktop(id, title, body);
    }
}

/// What [`post_desktop`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posted {
    /// Handed to the system.
    Yes,
    /// Written to the file `RUNDR_NOTIFY_LOG` names.
    Logged,
    /// `RUNDR_NO_NOTIFY` is set.
    Off,
    /// This system has no way to post one without an app.
    No,
}

/// A banner through `osascript` (a Mac app that cannot post a notification of its own), started and not waited for.
pub fn osascript(title: &str, body: &str) -> std::io::Result<std::process::Child> {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    Command::new("osascript").args(["-e", &format!("display notification {} with title {}", quote(body), quote(title))]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// Posts a notification as this platform can without a window. Never waits for the system.
pub fn post_desktop(_id: &str, title: &str, body: &str) -> Posted {
    if let Some(path) = std::env::var_os("RUNDR_NOTIFY_LOG") {
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "notification\t{}\t{}", title.replace(['\t', '\n'], " "), body.replace(['\t', '\n'], " "));
        }
        return Posted::Logged;
    }
    if std::env::var_os("RUNDR_NO_NOTIFY").is_some() {
        return Posted::Off;
    }
    let started = if cfg!(target_os = "macos") {
        osascript(title, body)
    } else if cfg!(unix) {
        Command::new("notify-send").args(["--app-name=rundr", "--", title, body]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    } else {
        return Posted::No;
    };
    match started {
        Ok(mut child) => {
            // Reaped off to the side so no zombie waits for the engine to look.
            let _ = std::thread::Builder::new().name("rundr-notify".into()).spawn(move || {
                let _ = child.wait();
            });
            Posted::Yes
        }
        Err(_) => Posted::No,
    }
}
