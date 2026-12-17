//! Telling the person an agent needs them or finished while they weren't looking: a sound
//! (herdr-app's, played with whichever MP3-capable player exists), a system notification and
//! a toast. Ported from herdr-app's `sound.rs` and `window.rs` (`alert`).

use crate::state::Rundr;
use rundr_settings::alerts::{Kind, sample, words};
use rundr_ui::agent_mark::AgentState;
use rundr_core::listing;
use rundr_core::model::{Alert, Posted};
use std::sync::Mutex;
use std::time::Duration;

/// How long a notification that waits for nobody stays in a list that would keep it for ever (the system's own on a Mac; not on Linux, where this is how long the banner shows).
const GOES_BY: Duration = Duration::from_secs(60 * 60);

/// What went out, as a test or a scene sees it (`RUNDR_NOTIFY_LOG`): nothing real is posted, removed, played or asked for then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Notification { id: String, title: String, body: String, group: String, urgent: bool },
    Sound(&'static str),
    /// A notification taken off the system's list: the id it was posted with.
    Removed(String),
    /// The window asked to be noticed.
    Attention,
}

#[cfg(test)]
thread_local! {
    static SENT: std::cell::RefCell<Vec<Sent>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What this test's thread was told to post, remove, ask for or play, oldest first, and forgets it.
#[cfg(test)]
pub fn take_sent() -> Vec<Sent> {
    SENT.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// The seam everything the person is told through goes through first: in this crate's tests it records and does nothing; in a scene with `RUNDR_NOTIFY_LOG` set it
/// appends a line to that file (`notification<TAB>title<TAB>body`, `sound<TAB>name`, `removed<TAB>id`, `attention`) and does nothing; anywhere else it lets the real thing happen.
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
            Sent::Notification { title, body, .. } => format!("notification\t{title}\t{body}\n"),
            Sent::Sound(name) => format!("sound\t{name}\n"),
            Sent::Removed(id) => format!("removed\t{id}\n"),
            Sent::Attention => "attention\n".to_owned(),
        };
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
        true
    }
}

/// `RUNDR_NO_NOTIFY`: nothing is posted, taken back or asked for.
fn quiet() -> bool {
    std::env::var_os("RUNDR_NO_NOTIFY").is_some()
}

/// Plays the alert's sound, off the UI thread. `RUNDR_NO_SOUND` silences it (tests).
pub fn play(alert: Alert) {
    if seam(Sent::Sound(if alert == Alert::Done { "done" } else { "blocked" })) || std::env::var_os("RUNDR_NO_SOUND").is_some() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = rundr_core::sound::play_alert(alert) {
            tracing::warn!("alert sound: {e}");
        }
    });
}

/// A system notification: the OS's own where the app can post (a bundled app on macOS, a registered one on Windows), else a plain `osascript` banner on macOS. One that is `urgent` waits for
/// the person (time-sensitive: it breaks through Focus on a Mac; on Linux the server's critical, which has no timeout) and every other one goes by itself after an hour where the system would keep it.
pub fn notify(id: &str, title: &str, body: &str, agent: &str, group: &str, urgent: bool) {
    if seam(Sent::Notification { id: id.to_owned(), title: title.to_owned(), body: body.to_owned(), group: group.to_owned(), urgent }) || quiet() {
        return;
    }
    if rune_notify::available() {
        let n = rune_notify::Notification::new(id, title).body(body).info("agent", agent).group(group);
        let n = match (urgent, cfg!(target_os = "linux")) {
            (true, _) => n.urgency(rune_notify::Urgency::TimeSensitive),
            (false, true) => n,
            (false, false) => n.expires_after(GOES_BY),
        };
        rune_notify::post(&n);
    } else if cfg!(target_os = "macos") {
        let _ = rundr_service::notify::osascript(title, body);
    }
}

/// Takes the notification `id` off the system's list (the crate hands it to its own worker where it would wait for the desktop).
fn remove(id: &str) {
    if seam(Sent::Removed(id.to_owned())) || quiet() {
        return;
    }
    rune_notify::remove(&[id]);
}

/// The window the person is in, to ask for its attention from any thread (`window_is`). One handle is enough: rundr has one native window (every space, tab and float lives inside it), and Rune calls `on_window`
/// again for the same window after a Wayland close or a GPU release, `window_gone` before each teardown.
static WINDOW: Mutex<Option<rune::WindowHandle>> = Mutex::new(None);

/// The native window exists (again): where the attention requests go.
pub fn window_is(window: &rune::WindowHandle) {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(window.clone());
}

/// The native window is about to be destroyed or released: no request goes to a handle that is dead.
pub fn window_gone(_: &rune::WindowHandle) {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Asks the platform to mark the window: once, the platform clears it when the window is focused (the Dock icon bounces once on a Mac; Hyprland marks the window urgent). Never in a scene.
fn attention() {
    if seam(Sent::Attention) || quiet() || crate::scenes::requested() {
        return;
    }
    if let Some(window) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        window.request_attention(Some(rune::Attention::Informational));
    }
}

impl Rundr {
    /// What the window calls the agent in terminal `addr` (`listing::agent_display_name`).
    pub fn agent_display_name(&self, addr: &str) -> String { listing::agent_display_name(&self.live, &self.model.agents, addr) }

    /// The top of an agent's family: a sub-agent lives where its top agent does.
    pub fn root_agent(&self, addr: &str) -> String { listing::root_agent(&self.live, addr) }

    /// Tells the person an agent needs them or finished: a sound, a system notification and
    /// a toast (click it to go there) unless they're looking at that agent. A notification is of the `posted` kind, and an agent that is blocked or asks
    /// also asks the window for attention when it is not in front and the kind's notification is on.
    pub fn alert(&mut self, addr: &str, alert: Alert, looking: bool, posted: Posted) {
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
        let name = self.agent_display_name(addr);
        let place = listing::alert_place(&self.model, &self.live, &self.home(), addr);
        let (title, _) = words(alert, &name);
        let (body, notification, space) = place.unwrap_or_default();
        if self.settings.notifications && choice.notify {
            notify(&posted.id(addr), &title, &notification, addr, &listing::space_group(&space), alert == Alert::Blocked);
            self.model.note_posted(addr, posted);
            if alert == Alert::Blocked && !self.window_active {
                attention();
            }
        }
        self.toast_agent(title, body, addr.to_owned(), if alert == Alert::Blocked { AgentState::NeedsYou } else { AgentState::Done });
    }

    /// The person has come to the terminals `looking` (the ones on screen in the window they are at) and, for an ask, to the Agent panel's content `in_panel`: what the system's list holds
    /// for them goes, and nothing for another terminal or that this window did not post.
    pub fn looked_at(&mut self, looking: &[String], in_panel: Option<&str>) {
        let ids = self.model.take_looked_at(looking, in_panel);
        remove_all(&ids);
    }

    /// The ask of `terminal` was answered, cleared, replaced or ended: its notice goes.
    pub fn ask_over(&mut self, terminal: &str) {
        remove_all(&self.model.take_ask(terminal).into_iter().collect::<Vec<_>>());
    }

    /// An agent that needed the person went on by itself: its status notice goes (before the alert of the same change, which may replace it).
    pub fn status_over(&mut self, addr: &str) {
        remove_all(&self.model.take_ended(addr).into_iter().collect::<Vec<_>>());
    }

    /// The core no longer lists some terminals: their notices go.
    pub fn notices_gone(&mut self) {
        let live = &self.live;
        let ids = self.model.take_gone(|a| live.contains_key(a));
        remove_all(&ids);
    }

    /// The window is closing: every notice it posted and that is still on the list goes (a send to the crate's worker, or the system's call; nothing waits).
    pub fn notices_close(&mut self) {
        let ids = self.model.take_all();
        remove_all(&ids);
    }
}

fn remove_all(ids: &[String]) {
    ids.iter().for_each(|id| remove(id));
}

impl Rundr {
    /// Settings › Notifications › Test: sends what the kind sends, as its real thing would (its sound where it has one, a system notification, and a toast saying
    /// so), whatever its switches are. Goes through the same `play` and `notify` as the real alert, and so through their seam.
    pub fn alert_test(&mut self, kind: Kind) {
        let (title, body) = sample(kind);
        if let Some(sound) = kind.sound() {
            play(sound);
        }
        notify(&format!("test-{}", kind.id()), &title, &body, "", "", false);
        self.toast(format!("Test sent: {}", kind.title()), "A notification and its sound, as this kind sends them.", false, None);
    }
}
