//! Dictation: hold a key (Ctrl+Shift+M, ⌘⇧M on a Mac; `app.dictate`), say it, and the words go where the person is: the focused terminal, or the text field that has the keyboard.
//! Adapted from OpenCode's dictation (`features/dictation`, MIT, `THIRD_PARTY_NOTICES.md`), whose recorder is Hex, a separate app.
//!
//! **rundr starts nothing and installs nothing.** [`hex`] is discovery (Hex's endpoint file, the places it installs to) and the minimal client of its local capture API; when Hex is not
//! installed or not running the person is told so, with where to get it as text. It is off by default (Settings › Terminal › Dictation), and the mic (the focused pane's header,
//! `dictate-mic`) is there only while it is on and Hex is not known to be missing.
//!
//! **One seam.** Everything that talks to Hex is a [`Transport`] (is Hex there? run one dictation on this thread: a command channel in, [`Heard`] out). The window holds one
//! (`Dictation.transport`); tests put a fake in ([`Dictation::with_transport`]) and a scene puts a state in directly. [`machine`] is the pure state machine over it:
//! idle, listening, transcribing, inserting, failed.
//!
//! **Where the words go.** A text field that has the keyboard (the palette, a prompt, the keys help's and the Changes view's search, the ask prompt, the Settings search, "Search in files"):
//! inserted at the caret with a space either side. Otherwise the focused terminal: **pasted through the terminal paste guard** (`Rundr::paste_text`), so several lines, or control
//! characters, into a program that did not ask for bracketed paste are asked about first, as any paste is; one line is typed at once. Never an Enter.

pub mod hex;
mod machine;

use crate::state::{Overlay, Rundr};
use hex::{DOWNLOAD, NOT_INSTALLED, NOT_RUNNING, OUTDATED};
pub use hex::Presence;
pub use machine::{Heard, Phase};
use machine::{Effect, Event, Machine};
use opencode_ui::style::UI_SMALL;
use rune::{El, Key, KeyEvent, TextEdit, Tx, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// OpenCode's microphone (`features/dictation/src/view.rs`, MIT).
pub static MIC: rune::Icon = rune::Icon {
    name: "outline-mic",
    view: 16.0,
    body: r#"<path d="M8 1.5C6.89543 1.5 6 2.39543 6 3.5V8C6 9.10457 6.89543 10 8 10C9.10457 10 10 9.10457 10 8V3.5C10 2.39543 9.10457 1.5 8 1.5Z" stroke="currentColor"/><path d="M3.5 7.5V8C3.5 10.4853 5.51472 12.5 8 12.5C10.4853 12.5 12.5 10.4853 12.5 8V7.5" stroke="currentColor" stroke-linecap="square"/><path d="M8 12.5V14.5" stroke="currentColor" stroke-linecap="square"/>"#,
};

/// What a failed dictation offers, as words (rundr opens and starts nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Hex is not installed: where to get it.
    GetHex,
    /// Hex is installed and not running, or not ready: open it yourself.
    OpenHex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub says: String,
    pub fix: Option<Fix>,
}

impl Problem {
    pub fn says(says: impl Into<String>) -> Problem {
        Problem { says: says.into(), fix: None }
    }

    /// Hex's or the transport's words, with what they call for.
    pub fn of(says: impl Into<String>) -> Problem {
        let says = says.into();
        let fix = match says.as_str() {
            NOT_RUNNING | hex::NO_ENGINE => Some(Fix::OpenHex),
            NOT_INSTALLED | OUTDATED => Some(Fix::GetHex),
            _ => None,
        };
        Problem { says, fix }
    }

    /// What to do about it, as a sentence.
    pub fn hint(&self) -> Option<String> {
        match self.fix? {
            Fix::GetHex => Some(format!("Dictation needs the Hex app. Get it at {DOWNLOAD}")),
            Fix::OpenHex => Some("Open Hex, then try again. rundr does not start it.".to_owned()),
        }
    }
}

/// What the window tells a dictation's thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// Finish: the words come back.
    Stop,
    /// Throw the recording away.
    Cancel,
}

/// The one seam: everything that talks to Hex.
pub trait Transport: Send + Sync {
    /// Where Hex is, by a look at the disk (never starts it).
    fn presence(&self) -> Presence;
    /// Runs one dictation on the calling thread: reports [`Heard::Ready`] once it listens, then the words, until [`Cmd::Stop`] gets them or [`Cmd::Cancel`] (or the sender going away)
    /// throws the recording away, which ends it with nothing.
    fn dictate(&self, cmds: &Receiver<Cmd>, heard: &mut dyn FnMut(Heard));
}

/// How long the microphone stays open after the stop, so a last word said as the key comes up lands.
const TAIL: Duration = Duration::from_millis(350); const CMD_POLL: Duration = Duration::from_millis(250); const BEAT: Duration = Duration::from_secs(3);

/// The real one: the Hex that is running, through its endpoint file.
pub struct Real {
    file: std::path::PathBuf,
    support: std::path::PathBuf,
}

impl Real {
    pub fn new() -> Real {
        let support = hex::support_dir().unwrap_or_default();
        Real { file: hex::endpoint(&support), support }
    }
}

impl Default for Real {
    fn default() -> Self {
        Real::new()
    }
}

impl Transport for Real {
    fn presence(&self) -> Presence {
        hex::presence(&self.file, &self.support)
    }

    fn dictate(&self, cmds: &Receiver<Cmd>, heard: &mut dyn FnMut(Heard)) {
        match self.presence() {
            Presence::Missing => return heard(Heard::Failed(Problem::of(NOT_INSTALLED))),
            Presence::Stopped => return heard(Heard::Failed(Problem::of(NOT_RUNNING))),
            Presence::Running => {}
        }
        let hex = match hex::Hex::connect(&self.file) {
            Ok(h) => h,
            Err(why) => return heard(Heard::Failed(Problem::of(why))),
        };
        let cap = match hex.start() {
            Ok(c) => c,
            Err(why) => return heard(Heard::Failed(Problem::of(why))),
        };
        heard(Heard::Ready);
        let mut beat = Instant::now();
        let mut missed = 0;
        loop {
            match cmds.recv_timeout(CMD_POLL) {
                Ok(Cmd::Stop) => break,
                Ok(Cmd::Cancel) | Err(RecvTimeoutError::Disconnected) => return hex.cancel(&cap),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if beat.elapsed() >= BEAT {
                beat = Instant::now();
                match hex.heartbeat(&cap) {
                    Ok(()) => missed = 0,
                    // Hex ended it (Escape in Hex, or it restarted): there is nothing to finish.
                    Err(code) if code.starts_with("dictation-") => return heard(Heard::Failed(Problem::says("Hex stopped listening"))),
                    Err(_) => {
                        missed += 1;
                        if missed >= 3 {
                            return heard(Heard::Failed(Problem::says("Lost Hex while listening")));
                        }
                    }
                }
            }
        }
        std::thread::sleep(TAIL);
        heard(match hex.finish(&cap) {
            Ok(words) if words.trim().is_empty() => Heard::Failed(Problem::says("Hex heard nothing")),
            Ok(words) => Heard::Words(words),
            Err(why) => Heard::Failed(Problem::of(why)),
        });
    }
}

pub struct Dictation {
    machine: Machine,
    transport: Arc<dyn Transport>,
    /// Where Hex was when last looked for (None: not yet).
    pub presence: Option<Presence>,
    /// The thread of the recording that is on.
    cmd: Option<Sender<Cmd>>,
    /// The key that went down for `app.dictate`: its release is what ends a held recording.
    pressed: Option<Key>,
    /// When the window last asked where Hex is, and whether that is under way.
    checked: Option<Instant>,
    checking: bool,
}

impl Default for Dictation {
    fn default() -> Self {
        Dictation::with_transport(Arc::new(Real::new()))
    }
}

/// How often the window looks again for Hex while dictation is on.
const LOOK_EVERY: Duration = Duration::from_secs(30);

impl Dictation {
    pub fn with_transport(transport: Arc<dyn Transport>) -> Dictation {
        Dictation { machine: Machine::default(), transport, presence: None, cmd: None, pressed: None, checked: None, checking: false }
    }

    /// Where Hex is, as a scene has it: not looked for again (a scene reads nothing of the machine it runs on).
    pub fn pin(&mut self, presence: Presence) {
        self.presence = Some(presence);
        self.checked = Some(Instant::now());
    }

    #[cfg(test)]
    pub fn phase(&self) -> &Phase {
        &self.machine.phase
    }

    /// A key that went down is still held, so its release will be heard.
    pub fn holding(&self) -> bool {
        self.machine.holding()
    }

    /// Puts the machine in `phase` with nothing behind it (a scene's state).
    pub fn force(&mut self, phase: Phase) {
        self.machine.phase = phase;
    }
}

/// A key is the same key coming up as it went down: letters by their letter, any other by equality.
fn same_key(a: &Key, b: &Key) -> bool {
    let letter = |k: &Key| match k {
        Key::Command(c) => Some(c.to_ascii_lowercase()),
        Key::Text(t) if t.chars().count() == 1 => t.chars().next().map(|c| c.to_ascii_lowercase()),
        _ => None,
    };
    match (letter(a), letter(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// The key before the app's own chords: a press of `app.dictate` is noted, and a key held down repeating does not press again.
pub fn note_press(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx, in_terminal: bool) -> Option<bool> {
    if !s.settings.dictation {
        return None;
    }
    let focus = if in_terminal { crate::keys::Focus::Terminal } else { crate::keys::Focus::Global };
    let is_ours = matches!(s.keymap.find(ev, tx, focus), Some(b) if matches!(&b.action, crate::keys::Action::Command(name, _) if name == "app.dictate"));
    if !is_ours {
        return None;
    }
    if tx.key_repeat() {
        return Some(true);
    }
    s.toolbox.dictation.pressed = Some(ev.key.clone());
    None
}

/// The key `app.dictate` was pressed with came up: a hold ends here.
pub fn key_up(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let d = &s.toolbox.dictation;
    if !d.holding() || !d.pressed.as_ref().is_some_and(|k| same_key(k, &ev.key)) {
        return false;
    }
    let now = tx.clock();
    step(s, Event::Release { now });
    true
}

/// `app.dictate`, the mic button: starts listening, or (a press while it listens) stops.
pub fn press(s: &mut Rundr, tx: &mut Tx) {
    if !s.settings.dictation {
        s.toast("Dictation is off", "Turn on Dictation in Settings, under Terminal. It needs the Hex app, installed and running.", false, None);
        return;
    }
    let now = tx.clock();
    let held = s.toolbox.dictation.pressed.take().is_some();
    step(s, Event::Press { now, held });
}

/// Escape while a recording is on throws it away. Whether it was taken.
pub fn escape(s: &mut Rundr) -> bool {
    if !s.toolbox.dictation.machine.busy() {
        return false;
    }
    step(s, Event::Escape);
    true
}

/// What Hex's thread heard (the thread posts it): the attempt it was for is checked by the machine.
pub fn on_heard(s: &mut Rundr, attempt: u64, heard: Heard) {
    step(s, Event::Heard { attempt, heard });
}

/// The poll's turn: a stalled transcription is given up, and where Hex is is looked at again now and then (off the UI thread; nothing is drawn unless it moved).
pub fn poll(s: &mut Rundr, tx: &mut Tx) -> bool {
    if !s.settings.dictation {
        return false;
    }
    let mut changed = false;
    let now = tx.clock();
    if s.toolbox.dictation.machine.tick_due(now) {
        step(s, Event::Tick { now });
        changed = true;
    }
    let d = &mut s.toolbox.dictation;
    let due = d.checked.is_none_or(|at| at.elapsed() >= LOOK_EVERY);
    if due && !d.checking && s.window_active {
        d.checking = true;
        d.checked = Some(Instant::now());
        let transport = Arc::clone(&d.transport);
        s.host.spawn("rundr-hex-presence", move |host| {
            let seen = transport.presence();
            host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                let d = &mut s.toolbox.dictation;
                d.checking = false;
                if d.presence != Some(seen) {
                    d.presence = Some(seen);
                }
            });
        });
    }
    changed
}

/// One step of the machine, and what it asks: Hex's thread started, told to stop or to throw the recording away, the words put in. A recording that failed is a toast.
fn step(s: &mut Rundr, event: Event) {
    let before_failed = matches!(s.toolbox.dictation.machine.phase, Phase::Failed(_));
    let effects = s.toolbox.dictation.machine.step(event);
    for effect in effects {
        match effect {
            Effect::Start(attempt) => start(s, attempt),
            Effect::Stop => {
                if let Some(cmd) = &s.toolbox.dictation.cmd {
                    let _ = cmd.send(Cmd::Stop);
                }
            }
            Effect::Cancel => {
                if let Some(cmd) = s.toolbox.dictation.cmd.take() {
                    let _ = cmd.send(Cmd::Cancel);
                }
            }
            Effect::Insert(words) => {
                s.toolbox.dictation.cmd = None;
                let done = insert(s, &words);
                return step(s, Event::Inserted(done.err()));
            }
        }
    }
    let failed = match &s.toolbox.dictation.machine.phase {
        Phase::Failed(problem) if !before_failed => Some(problem.clone()),
        _ => None,
    };
    if let Some(problem) = failed {
        s.toolbox.dictation.cmd = None;
        let body = [Some(problem.says.clone()), problem.hint()].into_iter().flatten().collect::<Vec<_>>().join("\n");
        s.toast("Dictation failed", body, true, None);
    }
}

/// Hex's thread for `attempt`: it reports through the window's thread.
fn start(s: &mut Rundr, attempt: u64) {
    let (cmd, rx) = mpsc::channel();
    s.toolbox.dictation.cmd = Some(cmd);
    let transport = Arc::clone(&s.toolbox.dictation.transport);
    s.host.spawn("rundr-dictation", move |host| {
        transport.dictate(&rx, &mut |heard| {
            let host = host.clone();
            host.post(move |s: &mut Rundr, _tx: &mut Tx| on_heard(s, attempt, heard));
        });
    });
}

/// The text field that has the keyboard, if one does: the ones a person dictates into (the top dialog's field, the Settings search, the Changes view's search and ask prompt).
fn field(s: &mut Rundr) -> Option<&mut TextEdit> {
    match s.overlays.last() {
        Some(Overlay::Palette) => return Some(&mut s.palette.edit),
        Some(Overlay::Prompt { .. }) => return Some(&mut s.prompt),
        Some(Overlay::Help) => return Some(&mut s.help_search),
        Some(Overlay::FindFiles) => return Some(&mut s.toolbox.find.query),
        Some(_) => return None,
        None => {}
    }
    if s.page.open && s.page.search.focused {
        return Some(&mut s.page.search);
    }
    if s.change_ask_edit.focused {
        return Some(&mut s.change_ask_edit);
    }
    if s.change_edit.focused {
        return Some(&mut s.change_edit);
    }
    None
}

/// The words at the caret of `edit`, replacing a selection, with a space from the text either side.
fn insert_into(edit: &mut TextEdit, words: &str) {
    let (start, end) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let before = edit.text[..start.min(edit.text.len())].chars().next_back().is_some_and(|c| !c.is_whitespace());
    let after = edit.text.get(end..).and_then(|t| t.chars().next()).is_some_and(|c| !c.is_whitespace());
    let mut put = String::new();
    if before {
        put.push(' ');
    }
    put.push_str(words);
    if after {
        put.push(' ');
    }
    edit.insert(&put);
}

/// Puts the words where the person is: a field that has the keyboard, else the focused terminal (through the paste guard).
fn insert(s: &mut Rundr, words: &str) -> Result<(), Problem> {
    let words = words.trim();
    if words.is_empty() {
        return Err(Problem::says("Hex heard nothing"));
    }
    if let Some(edit) = field(s) {
        insert_into(edit, words);
        return Ok(());
    }
    match s.keyboard_key() {
        Some(key) if s.terms.contains_key(&key) => {
            s.paste_text(&key, words);
            Ok(())
        }
        _ => Err(Problem::says("No terminal or text field has the keyboard to dictate into")),
    }
}

/// The status words by the mic: what the machine is doing.
pub fn status(phase: &Phase) -> Option<String> {
    match phase {
        Phase::Idle => None,
        Phase::Listening { ready: false, .. } => Some("Preparing dictation\u{2026}".to_owned()),
        Phase::Listening { .. } => Some("Listening\u{2026}".to_owned()),
        Phase::Transcribing { .. } => Some("Transcribing\u{2026}".to_owned()),
        Phase::Inserting { .. } => Some("Inserting\u{2026}".to_owned()),
        Phase::Failed(p) => Some(p.says.clone()),
    }
}

/// The mic in the focused pane's header, beside its other actions: a mic that starts, a stop while it listens, a spinner while the words come; its words before it. It fades in on the pointer or
/// the keyboard like the other actions, except while a recording is on: that stays in view. Only while dictation is on, and not while Hex is known to be missing (the Settings row says why).
pub fn mic(s: &Rundr, k: &Kit, focused: bool) -> Option<El> {
    let d = &s.toolbox.dictation;
    if !focused || !s.settings.dictation || (d.presence == Some(Presence::Missing) && !d.machine.busy()) {
        return None;
    }
    let mic = mic_in(s, k, &d.machine.phase);
    Some(if d.machine.busy() { mic } else { crate::tokens::motion::reveal(mic) })
}

/// The mic as it is in `phase` (what a story draws side by side).
pub fn mic_in(s: &Rundr, k: &Kit, phase: &Phase) -> El {
    let c = &k.c;
    let words = status(phase).map(|w| {
        let ink = if matches!(phase, Phase::Failed(_)) { c.danger.fg } else { c.text_muted };
        text(w).key("dictate-status").font(UI_SMALL.lh(16.0)).color(ink).single_line().truncate().max_w(160.0)
    });
    let button = match phase {
        Phase::Transcribing { .. } | Phase::Inserting { .. } => row().key("dictate-mic").size(28.0, 28.0).center().child(crate::views::spinner(k, 14.0)),
        phase => {
            let listening = matches!(phase, Phase::Listening { .. });
            let (icon, label): (&'static rune::Icon, &'static str) = if listening { (&ic::STOP, "Stop dictating") } else { (&MIC, "Dictate") };
            let b = IconButton::new(icon).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(|s: &mut Rundr, tx: &mut Tx| press(s, tx)).build(k).key("dictate-mic");
            crate::views::tip_keys(&s.keymap, b, label, Some("app.dictate"))
        }
    };
    row().key("dictate").gap(4.0).center_y().children(words).child(button)
}

#[cfg(test)]
mod tests;
