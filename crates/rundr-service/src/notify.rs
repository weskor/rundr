//! Telling the person with a system notification: the window's ([`post`], with [`on_click`] for where a press on one goes) and the engine's, a process with no window ([`post_desktop`]). On a Mac both are rundr's own
//! when the binary runs from `rundr.app` (`scripts/install-app.sh`); a bare binary has no identity there, so it can only ask `osascript` for a banner, which is Script Editor's: its icon, and a press opens Script Editor.
//! On Linux the engine uses `notify-send`. Where a process cannot post, nothing is lost: what waits for the person is in the store, and the window shows it (the sidebar's marks, the Automations page, "Since you were last here") when it is opened.
//!
//! `RUNDR_NO_NOTIFY` posts nothing; `RUNDR_NOTIFY_LOG` appends `notification<TAB>title<TAB>body` to that file instead of posting (what a test or a lab reads). Which notifications the person wants is Settings›Notifications
//! (`settings.json`), which the app reads and puts behind [`Notifier`]; this crate has no settings.

use std::process::{Command, Stdio};
use std::time::Duration;

/// How long a notification that waits for nobody stays in a list that would keep it for ever (the system's own on a Mac; not on Linux, where this is how long the banner shows).
const GOES_BY: Duration = Duration::from_secs(60 * 60);

/// Where a press on a notification takes the person. Every press brings the window to the front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    /// The window as it is.
    Window,
    /// The agent in this terminal.
    Agent(String),
    /// What the agent in this terminal asks, in the Agent panel.
    Ask(String),
    /// This space.
    Space(String),
}

impl Goes {
    /// As the notification carries it.
    fn pair(&self) -> (&'static str, &str) {
        match self {
            Goes::Window => ("window", ""),
            Goes::Agent(terminal) => ("agent", terminal),
            Goes::Ask(terminal) => ("ask", terminal),
            Goes::Space(space) => ("space", space),
        }
    }

    /// Back from what the notification carried: anything this build does not know is the window.
    fn of(kind: Option<&str>, to: Option<&str>) -> Goes {
        match (kind, to.filter(|t| !t.is_empty())) {
            (Some("agent"), Some(to)) => Goes::Agent(to.to_owned()),
            (Some("ask"), Some(to)) => Goes::Ask(to.to_owned()),
            (Some("space"), Some(to)) => Goes::Space(to.to_owned()),
            _ => Goes::Window,
        }
    }
}

/// A notification of the window's.
pub struct Notice<'a> {
    /// A later one with the same id replaces it.
    pub id: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub goes: Goes,
    /// The notices the system stacks together.
    pub group: &'a str,
    /// It waits for the person (time-sensitive: it breaks through Focus on a Mac; on Linux the server's critical, which has no timeout); every other one goes by itself after an hour where the system would keep it.
    pub urgent: bool,
}

/// Posts the window's notification: the system's own where this process may, else a banner on a Mac.
pub fn post(n: &Notice) {
    if !rune_notify::available() {
        if cfg!(target_os = "macos") {
            let _ = osascript(n.title, n.body);
        }
        return;
    }
    let (kind, to) = n.goes.pair();
    let post = rune_notify::Notification::new(n.id, n.title).body(n.body).info("goes", kind).info("to", to).group(n.group);
    rune_notify::post(&match (n.urgent, cfg!(target_os = "linux")) {
        (true, _) => post.urgency(rune_notify::Urgency::TimeSensitive),
        (false, true) => post,
        (false, false) => post.expires_after(GOES_BY),
    });
}

/// Calls `f` for every press on a notification, on a thread of the system's: where it goes, and the token a Linux desktop gives with it to bring the window to the front. Also starts asking whether this
/// desktop takes notifications: until it has answered, one that is posted is dropped.
pub fn on_click(f: impl Fn(Goes, Option<String>) + Send + Sync + 'static) {
    rune_notify::on_click(move |click| f(Goes::of(click.get("goes"), click.get("to")), click.activation_token().map(str::to_owned)));
    // A Linux desktop shows the name, and the icon `scripts/install-app.sh` put in the theme; a Mac takes both from the bundle.
    let _ = rune_notify::register(&rune_notify::Identity::new("rundr", "rundr").icon_name("rundr"));
    rune_notify::prepare();
}

/// Takes the notification `id` off the system's list (handed to a worker where it would wait for the desktop).
pub fn remove(id: &str) {
    rune_notify::remove(&[id]);
}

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

/// A banner through `osascript` (a Mac binary outside an app bundle cannot post a notification of its own), started and not waited for.
fn osascript(title: &str, body: &str) -> std::io::Result<std::process::Child> {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    Command::new("osascript").args(["-e", &format!("display notification {} with title {}", quote(body), quote(title))]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// Posts a notification as this platform can without a window. Never waits for the system.
pub fn post_desktop(id: &str, title: &str, body: &str) -> Posted {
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
    // From inside `rundr.app` the engine is the app to macOS: the same permission, the same icon, and a press opens the window.
    if cfg!(target_os = "macos") && rune_notify::available() {
        post(&Notice { id, title, body, goes: Goes::Window, group: "", urgent: false });
        return Posted::Yes;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A press must not land on another terminal than the one the notice was about, and one that says nothing known only opens the window.
    #[test]
    fn where_a_press_goes_comes_back_as_it_was_posted() {
        for goes in [Goes::Window, Goes::Agent("mac/t1".into()), Goes::Ask("t2".into()), Goes::Space("sp1".into())] {
            let (kind, to) = goes.pair();
            assert_eq!(Goes::of(Some(kind), Some(to)), goes);
        }
        for (kind, to) in [(None, None), (Some("agent"), None), (Some("agent"), Some("")), (Some("later"), Some("t1"))] {
            assert_eq!(Goes::of(kind, to), Goes::Window);
        }
    }
}
