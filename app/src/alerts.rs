//! Telling the person an agent needs them or finished while they weren't looking: a sound
//! (herdr-app's, played with whichever MP3-capable player exists), a system notification and
//! a toast. Ported from herdr-app's `sound.rs` and `window.rs` (`alert`).

use crate::state::Rundr;
use rundr_settings::alerts::Kind;
use crate::titles;
use rundr_ui::agent_mark::AgentState;
use rundr_core::model::{Alert, Model};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const DONE: &[u8] = include_bytes!("../assets/sounds/done.mp3");
const BLOCKED: &[u8] = include_bytes!("../assets/sounds/request.mp3");

/// Players that decode MP3, tried in order (never bare `aplay`: it plays MP3 bytes as noise).
const PLAYERS: &[(&str, &[&str])] = &[
    #[cfg(target_os = "macos")]
    ("afplay", &[]),
    ("paplay", &[]),
    ("pw-play", &[]),
    ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
    ("mpg123", &["-q"]),
    ("mpv", &["--no-video", "--really-quiet"]),
];
const PLAYER_LIMIT: Duration = Duration::from_secs(15); const PLAYER_POLL: Duration = Duration::from_millis(25);

/// What a Test sends: the title and body the real thing would have, with a place that is plainly an example.
pub fn sample(kind: Kind) -> (String, String) {
        match kind {
            Kind::NeedsYou => (words(Alert::Blocked, "Claude Code").0, "example space / tab".to_owned()),
            Kind::Finished => (words(Alert::Done, "Claude Code").0, "example space / tab".to_owned()),
            Kind::AutomationTyped => ("example: Pipeline failed sent a message".to_owned(), "A sample notification from Settings".to_owned()),
            Kind::AutomationNotice => ("example: Weekly summary".to_owned(), "A sample notification from Settings".to_owned()),
            Kind::AutomationPaused => ("example: Pipeline failed paused".to_owned(), "A sample notification from Settings".to_owned()),
            _ => {
                let what = match kind {
                    Kind::ChecksFailed => "checks failing",
                    Kind::ChecksPassed => "checks passed",
                    Kind::Comment => "comment from alice",
                    Kind::Review => "review from alice",
                    Kind::Conflicts => "conflicts",
                    _ => "merged",
                };
                (format!("example: !12 {what}"), "A sample notification from Settings".to_owned())
            }
        }
}

/// What went out, as a test or a scene sees it (`RUNDR_NOTIFY_LOG`): nothing real is posted or played then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Notification { title: String, body: String },
    Sound(&'static str),
}

#[cfg(test)]
thread_local! {
    static SENT: std::cell::RefCell<Vec<Sent>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What this test's thread was told to post or play, oldest first, and forgets it.
#[cfg(test)]
pub fn take_sent() -> Vec<Sent> {
    SENT.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// The seam every notification and sound goes through first: in this crate's tests it records and posts nothing; in a scene with `RUNDR_NOTIFY_LOG` set it
/// appends a line to that file (`notification<TAB>title<TAB>body`, `sound<TAB>name`) and posts nothing; anywhere else it lets the real thing happen.
fn seam(sent: Sent) -> bool {
    #[cfg(test)]
    {
        SENT.with(|s| s.borrow_mut().push(sent));
        true
    }
    #[cfg(not(test))]
    {
        let Some(path) = crate::scenes::seam("RUNDR_NOTIFY_LOG") else { return false };
        let line = match &sent {
            Sent::Notification { title, body } => format!("notification\t{title}\t{body}\n"),
            Sent::Sound(name) => format!("sound\t{name}\n"),
        };
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
        true
    }
}

/// The bundled sound for an alert, written once to a temp file players can open.
fn bundled(alert: Alert) -> Result<PathBuf, String> {
    let (name, bytes) = if alert == Alert::Done { ("done", DONE) } else { ("blocked", BLOCKED) };
    let path = std::env::temp_dir().join(format!("rundr-{}-{name}.mp3", std::process::id()));
    if !path.exists() {
        std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(path)
}

/// Plays the alert's sound, off the UI thread. `RUNDR_NO_SOUND` silences it (tests).
pub fn play(alert: Alert) {
    if seam(Sent::Sound(if alert == Alert::Done { "done" } else { "blocked" })) || std::env::var_os("RUNDR_NO_SOUND").is_some() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = bundled(alert).and_then(|p| play_file(&p)) {
            tracing::warn!("alert sound: {e}");
        }
    });
}

#[cfg(not(windows))]
fn play_file(path: &std::path::Path) -> Result<(), String> {
    let mut errors = Vec::new();
    for (program, args) in PLAYERS {
        match run(program, args, path) {
            Ok(()) => return Ok(()),
            Err(e) => errors.push(format!("{program}: {e}")),
        }
    }
    Err(format!("no MP3 player worked ({})", errors.join("; ")))
}

#[cfg(windows)]
fn play_file(_path: &std::path::Path) -> Result<(), String> {
    Err("sounds aren't played on Windows yet".into())
}

#[cfg(not(windows))]
fn run(program: &str, args: &[&str], path: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program)
        .args(args)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("exited with {status}")),
            Ok(None) if start.elapsed() > PLAYER_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("took too long".into());
            }
            Ok(None) => std::thread::sleep(PLAYER_POLL),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// A system notification: the OS's own where the app can post (a bundled app on macOS, a
/// registered one on Windows), else a plain `osascript` banner on macOS.
pub fn notify(id: &str, title: &str, body: &str, agent: &str) {
    if seam(Sent::Notification { title: title.to_owned(), body: body.to_owned() }) || std::env::var_os("RUNDR_NO_NOTIFY").is_some() {
        return;
    }
    if rune_notify::available() {
        rune_notify::post(&rune_notify::Notification::new(id, title).body(body).info("agent", agent));
    } else {
        banner(title, body);
    }
}

/// The plain `osascript` banner for a macOS app that cannot post a notification of its own.
#[cfg(target_os = "macos")]
fn banner(title: &str, body: &str) {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!("display notification {} with title {}", quote(body), quote(title));
    let _ = std::process::Command::new("osascript").args(["-e", &script]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// Other systems have no second way to post one.
#[cfg(not(target_os = "macos"))]
fn banner(_title: &str, _body: &str) {}

/// What the person reads: "Claude Code needs you" and where it is.
pub fn words(alert: Alert, name: &str) -> (String, bool) {
    match alert {
        Alert::Blocked => (format!("{name} needs you"), true),
        Alert::Done => (format!("{name} finished"), false),
    }
}

impl Rundr {
    /// The top of an agent's family: a sub-agent lives where its top agent does.
    pub fn root_agent(&self, addr: &str) -> String {
        let mut cur = addr.to_owned();
        for _ in 0..32 {
            let parent = self.live.get(&cur).and_then(|r| r.get("parent")).and_then(Value::as_str).filter(|p| !p.is_empty() && self.live.contains_key(*p));
            match parent {
                Some(p) => cur = p.to_owned(),
                None => break,
            }
        }
        cur
    }

    /// Tells the person an agent needs them or finished: a sound, a system notification and
    /// a toast (click it to go there) unless they're looking at that agent.
    pub fn alert(&mut self, addr: &str, alert: Alert, looking: bool) {
        let choice = self.settings.alert_choice(Kind::of_alert(alert).id());
        if self.settings.sounds && choice.sound {
            play(alert);
        }
        // Needing the person brings a settled tab back.
        if let Some(ctx) = self.model.pane_of(&self.root_agent(addr)).and_then(|p| self.model.tab_of(&p)).map(|c| c.id.clone())
            && self.model.unsettle(&ctx)
        {
            self.save();
        }
        if looking {
            return;
        }
        let rec = self.live.get(addr);
        let app = self.model.agents.get(addr).and_then(|a| a.app.clone());
        let name = rec
            .and_then(|r| r.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned))
            .or_else(|| app.as_deref().map(titles::agent_name))
            .unwrap_or_else(|| "An agent".into());
        // A sub-agent lives where its top agent does.
        let home = self.root_agent(addr);
        let place = self.model.pane_of(&home).and_then(|pane| {
            let (p, c) = (self.model.space_of(&pane)?, self.model.tab_of(&pane)?);
            let program = rec.map(|r| &r["program"]);
            let title = rec.and_then(|r| r["title"].as_str()).map(titles::shown_title).unwrap_or_default();
            let what = titles::agent_label(&c.name, &Model::tab_name(p, c), program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title);
            // What it is doing, then the space, which never breaks at its hyphen (a non-breaking one).
            Some(format!("{what} \u{b7} {}", self.model.space_name(p, &self.home()).replace('-', "\u{2011}")))
        });
        let (title, _) = words(alert, &name);
        let body = place.unwrap_or_default();
        if self.settings.notifications && choice.notify {
            notify(&format!("agent-{addr}"), &title, &body, addr);
        }
        self.toast_agent(title, body, addr.to_owned(), if alert == Alert::Blocked { AgentState::NeedsYou } else { AgentState::Done });
    }
}

impl Rundr {
    /// Settings › Notifications › Test: sends what the kind sends, as its real thing would (its sound where it has one, a system notification, and a toast saying
    /// so), whatever its switches are. Goes through the same `play` and `notify` as the real alert, and so through their seam.
    pub fn alert_test(&mut self, kind: Kind) {
        let (title, body) = sample(kind);
        if let Some(sound) = kind.sound() {
            play(sound);
        }
        notify(&format!("test-{}", kind.id()), &title, &body, "");
        self.toast(format!("Test sent: {}", kind.title()), "A notification and its sound, as this kind sends them.", false, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_sounds_are_mp3s_written_where_players_can_open_them() {
        for alert in [Alert::Done, Alert::Blocked] {
            let path = bundled(alert).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            // An ID3 tag or an MPEG frame sync.
            assert!(bytes.starts_with(b"ID3") || (bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0), "{path:?}");
            let _ = std::fs::remove_file(path);
        }
    }
}
