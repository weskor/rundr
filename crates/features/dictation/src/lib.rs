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
//! inserted at the caret with a space either side. Otherwise the focused terminal: **pasted through the terminal paste guard** (`DictationHost::paste_into_terminal`), so several lines, or control
//! characters, into a program that did not ask for bracketed paste are asked about first, as any paste is; one line is typed at once. Never an Enter.

#![forbid(unsafe_code)]

mod poses;
pub mod hex;
mod machine;
pub mod scenes;

use hex::{DOWNLOAD, NOT_INSTALLED, NOT_RUNNING, OUTDATED};
use rundr_ui::tokens::ty;
pub use hex::Presence;
pub use machine::{Heard, Phase};
use machine::{Effect, Event, Halt, Machine};
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_settings::SettingsHost;
use rundr_ui::post::{Post, Work};
use rundr_ui::story::{Registry, Story};
use rune::{El, Key, KeyEvent, TextEdit, Tx, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// What this feature asks of the window, besides the settings ([`SettingsHost`]: whether dictation is on, the keys, the toast).
pub trait DictationHost: SettingsHost {
    /// The dictation's state, which the window owns.
    fn dictation(&self) -> &Dictation;

    fn dictation_mut(&mut self) -> &mut Dictation;

    /// Whether the window is the one the person is at (active).
    fn window_active(&self) -> bool;

    /// Where the keyboard is: the slot of the terminal that has it, none in a view with no pane. A recording belongs to the place it began in.
    fn keyboard_place(&self) -> Option<String>;

    /// The text field that has the keyboard, if one does: the ones a person dictates into (the top dialog's field, the Settings search, the Changes view's search and ask prompt).
    fn input_field(&mut self) -> Option<&mut TextEdit>;

    /// Pastes `words` into the terminal that has the keyboard, through the paste guard (several lines, or control characters into a program that did not ask for bracketed
    /// paste are asked about first; one line is typed at once). False: no terminal has the keyboard.
    fn paste_into_terminal(&mut self, words: &str) -> bool;

    /// Runs `work` on a thread of its own, named `name`; it is given the way back to the window's thread.
    fn spawn(&self, name: &str, work: Work<dyn DictationHost>);
}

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
    /// The key that went down for `app.dictate` and whose command has not run yet: [`note_press`] to [`press`], within one key event. The hold itself is in the machine's phase.
    noted: Option<Key>,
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
        Dictation { machine: Machine::default(), transport, presence: None, cmd: None, noted: None, checked: None, checking: false }
    }

    /// Where Hex is, as a scene has it: not looked for again (a scene reads nothing of the machine it runs on).
    pub fn pin(&mut self, presence: Presence) {
        self.presence = Some(presence);
        self.checked = Some(Instant::now());
    }

    /// What the dictation is doing.
    pub fn phase(&self) -> &Phase {
        &self.machine.phase
    }

    /// The number of the recording that is on (or whose words are coming), if one is.
    pub fn attempt(&self) -> Option<u64> {
        self.machine.attempt()
    }

    /// A key that went down is still held, so its release will be heard.
    pub fn holding(&self) -> bool {
        self.machine.holding()
    }

    /// The microphone is on: the one thing the mic and the pane header say "recording" by.
    pub fn is_recording(&self) -> bool {
        self.machine.is_recording()
    }

    /// Puts the machine in `phase` with nothing behind it (a scene's state).
    pub fn force(&mut self, phase: Phase) {
        self.machine.phase = phase;
    }
}

/// The key before the app's own chords: a press of `app.dictate` is noted for the command it runs, and a key held down repeating is taken (it presses nothing).
pub fn note_press(s: &mut dyn DictationHost, ev: &KeyEvent, tx: &mut Tx, in_terminal: bool) -> Option<bool> {
    // A key noted by an earlier event whose command never ran (another part of the window took the key) is not this one's.
    s.dictation_mut().noted = None;
    if !s.settings().dictation {
        return None;
    }
    let focus = if in_terminal { rundr_settings::keys::Focus::Terminal } else { rundr_settings::keys::Focus::Global };
    let is_ours = matches!(s.keymap().find(ev, tx, focus), Some(b) if matches!(&b.action, rundr_settings::keys::Action::Command(name, _) if name == "app.dictate"));
    if !is_ours {
        return None;
    }
    if tx.key_repeat() {
        step(s, Event::Repeat);
        return Some(true);
    }
    s.dictation_mut().noted = Some(ev.key.clone());
    None
}

/// A key came up. When it is the one that started the recording, a hold ends here. Whether it was.
pub fn key_up<H: DictationHost>(s: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    key_up_at(s, ev, tx.clock())
}

/// [`key_up`] at the machine's second `now`.
pub fn key_up_at(s: &mut dyn DictationHost, ev: &KeyEvent, now: f64) -> bool {
    let d = s.dictation_mut();
    if d.noted.as_ref().is_some_and(|k| machine::same_key(k, &ev.key)) {
        d.noted = None;
    }
    let ours = d.machine.holds(&ev.key);
    step(s, Event::Release { key: ev.key.clone(), now });
    ours
}

/// `app.dictate`, the mic button: starts listening, or (a press while it listens) stops.
pub fn press(s: &mut dyn DictationHost, tx: &mut Tx) {
    press_at(s, tx.clock());
}

/// [`press`] at the machine's second `now`.
pub fn press_at(s: &mut dyn DictationHost, now: f64) {
    if !s.settings().dictation {
        s.toast("Dictation is off", "Turn on Dictation in Settings, under Terminal. It needs the Hex app, installed and running.", false);
        return;
    }
    let key = s.dictation_mut().noted.take();
    let place = s.keyboard_place();
    step(s, Event::Press { now, key, place });
}

/// The keyboard may have moved (a pane closed, focus went to another pane or view): a recording that began somewhere else ends, for nothing shows it any more. Called after every change of the window.
pub fn watch(s: &mut dyn DictationHost) {
    if s.dictation().is_recording() {
        let place = s.keyboard_place();
        step(s, Event::Moved { place });
    }
}

/// The window lost the keyboard focus: a key's release would go to another program, so a recording ends.
pub fn blur(s: &mut dyn DictationHost) {
    step(s, Event::Halt(Halt::Focus));
}

/// The app is closing: the microphone goes off first.
pub fn quit(s: &mut dyn DictationHost) {
    step(s, Event::Halt(Halt::Quit));
}

/// Escape while a recording is on throws it away. Whether it was taken.
pub fn escape(s: &mut dyn DictationHost) -> bool {
    if !s.dictation().machine.busy() {
        return false;
    }
    step(s, Event::Escape);
    true
}

/// What Hex's thread heard (the thread posts it): the attempt it was for is checked by the machine.
pub fn on_heard(s: &mut dyn DictationHost, attempt: u64, heard: Heard) {
    step(s, Event::Heard { attempt, heard });
}

/// The poll's turn: a stalled transcription is given up, and where Hex is is looked at again now and then (off the UI thread; nothing is drawn unless it moved).
pub fn poll(s: &mut dyn DictationHost, tx: &mut Tx) -> bool {
    if !s.settings().dictation {
        // Turned off while it was recording: the mic is not shown any more, so it goes off.
        if s.dictation().machine.busy() {
            step(s, Event::Halt(Halt::Off));
            return true;
        }
        return false;
    }
    let changed = tick(s, tx.clock());
    let active = s.window_active();
    let d = s.dictation_mut();
    let due = d.checked.is_none_or(|at| at.elapsed() >= LOOK_EVERY);
    if due && !d.checking && active {
        d.checking = true;
        d.checked = Some(Instant::now());
        let transport = Arc::clone(&d.transport);
        s.spawn(
            "rundr-hex-presence",
            Box::new(move |post: Post<dyn DictationHost>| {
                let seen = transport.presence();
                post(Box::new(move |s, _tx| {
                    let d = s.dictation_mut();
                    d.checking = false;
                    if d.presence != Some(seen) {
                        d.presence = Some(seen);
                    }
                }));
            }),
        );
    }
    changed
}

/// One step of the machine, and what it asks: Hex's thread started, told to stop or to throw the recording away, the words put in. A recording that failed is a toast.
fn step(s: &mut dyn DictationHost, event: Event) {
    let before_failed = matches!(s.dictation().machine.phase, Phase::Failed(_));
    let effects = s.dictation_mut().machine.step(event);
    for effect in effects {
        match effect {
            Effect::Start(attempt) => start(s, attempt),
            Effect::Stop => {
                if let Some(cmd) = &s.dictation().cmd {
                    let _ = cmd.send(Cmd::Stop);
                }
            }
            Effect::Cancel => {
                if let Some(cmd) = s.dictation_mut().cmd.take() {
                    let _ = cmd.send(Cmd::Cancel);
                }
            }
            Effect::Limit(secs) => {
                let body = format!("It had been recording for {}, the longest Settings allows, so it stopped. What it heard is being put in.", span(secs));
                s.toast("Dictation stopped", &body, false);
            }
            Effect::Insert(words) => {
                s.dictation_mut().cmd = None;
                let done = insert(s, &words);
                return step(s, Event::Inserted(done.err()));
            }
        }
    }
    let failed = match &s.dictation().machine.phase {
        Phase::Failed(problem) if !before_failed => Some(problem.clone()),
        _ => None,
    };
    if let Some(problem) = failed {
        s.dictation_mut().cmd = None;
        let body = [Some(problem.says.clone()), problem.hint()].into_iter().flatten().collect::<Vec<_>>().join("\n");
        s.toast("Dictation failed", &body, true);
    }
}

/// The clock's turn at the machine's second `now`: a recording that has been on longer than the person's maximum ends, and a stalled transcription is given up. Whether anything changed.
pub fn tick(s: &mut dyn DictationHost, now: f64) -> bool {
    let max = f64::from(s.settings().dictation_max_secs);
    if !s.dictation().machine.tick_due(now, max) {
        return false;
    }
    step(s, Event::Tick { now, max });
    true
}

/// A length of time in words: "2 minutes", "90 seconds".
pub fn span(secs: f64) -> String {
    let secs = secs.round() as u64;
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s} seconds"),
        (1, 0) => "1 minute".to_owned(),
        (m, 0) => format!("{m} minutes"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// Hex's thread for `attempt`: it reports through the window's thread.
fn start(s: &mut dyn DictationHost, attempt: u64) {
    let (cmd, rx) = mpsc::channel();
    s.dictation_mut().cmd = Some(cmd);
    let transport = Arc::clone(&s.dictation().transport);
    s.spawn(
        "rundr-dictation",
        Box::new(move |post: Post<dyn DictationHost>| {
            transport.dictate(&rx, &mut |heard| {
                post(Box::new(move |s, _tx| on_heard(s, attempt, heard)));
            });
        }),
    );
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
fn insert(s: &mut dyn DictationHost, words: &str) -> Result<(), Problem> {
    let words = words.trim();
    if words.is_empty() {
        return Err(Problem::says("Hex heard nothing"));
    }
    if let Some(edit) = s.input_field() {
        insert_into(edit, words);
        return Ok(());
    }
    if s.paste_into_terminal(words) {
        Ok(())
    } else {
        Err(Problem::says("No terminal or text field has the keyboard to dictate into"))
    }
}

/// Where Hex is and what rundr does about it, in words (the Settings row's note): rundr never downloads, installs or starts it.
pub fn hex_words(presence: Option<Presence>) -> String {
    let status = match presence {
        None => "Looking for Hex\u{2026}",
        Some(Presence::Running) => "Hex is running.",
        Some(Presence::Stopped) => "Hex is installed but not running. Open it yourself: rundr does not start it.",
        Some(Presence::Missing) => "Hex was not found on this computer.",
    };
    format!("{status} rundr never downloads, installs or starts Hex. Get Hex at {DOWNLOAD}")
}

/// The status words by the mic: what the machine is doing.
pub fn status(phase: &Phase) -> Option<String> {
    match phase {
        Phase::Idle => None,
        // The microphone may be on from the moment Hex is asked, so this is "recording" from the first: a mic that is on is never shown as anything else.
        Phase::Listening { .. } => Some("Recording\u{2026}".to_owned()),
        Phase::Transcribing { .. } => Some("Transcribing\u{2026}".to_owned()),
        Phase::Inserting { .. } => Some("Inserting\u{2026}".to_owned()),
        Phase::Failed(p) => Some(p.says.clone()),
    }
}

/// The mic in the focused pane's header, beside its other actions: a mic that starts, a stop while it listens, a spinner while the words come; its words before it. It fades in on the pointer or
/// the keyboard like the other actions, except while a recording is on: that stays in view. Only while dictation is on, and not while Hex is known to be missing (the Settings row says why).
pub fn mic<H: DictationHost + 'static>(s: &H, k: &Kit, focused: bool) -> Option<El> {
    let d = s.dictation();
    // A recording that is on is shown whatever else is so: the setting (the poll turns the mic off when it is switched off), where Hex was last seen.
    if !focused || (!d.is_recording() && (!s.settings().dictation || (d.presence == Some(Presence::Missing) && !d.machine.busy()))) {
        return None;
    }
    let mic = mic_in(s, k, &d.machine.phase);
    // What is on, or went wrong, stays in view: only the idle mic waits for the pointer.
    Some(if d.machine.busy() || matches!(d.machine.phase, Phase::Failed(_)) { mic } else { rundr_ui::tokens::motion::reveal(mic) })
}

/// Where the microphone is on, when it is: the slot of the terminal it began in (`DictationHost::keyboard_place`). A tab that holds that pane says so at its end, as the pane's header does, so a recording
/// the person has looked away from is not invisible.
pub fn recording_place<H: DictationHost>(s: &H) -> Option<&str> {
    match s.dictation().phase() {
        Phase::Listening { place, .. } => place.as_deref(),
        _ => None,
    }
}

/// Whether the microphone is on: the pane that has it draws a `danger` rule under its header while it is.
pub fn recording<H: DictationHost>(s: &H) -> bool {
    s.dictation().is_recording()
}

/// The mic as it is in `phase` (what a story draws side by side). A live microphone is a `danger` dot before "Recording…"; a failure says so in `danger` words, with what Hex said.
pub fn mic_in<H: DictationHost + 'static>(s: &H, k: &Kit, phase: &Phase) -> El {
    let c = &k.c;
    let ink = rundr_ui::tokens::colors(k.dark);
    let words = status(phase).map(|w| match phase {
        Phase::Failed(_) => {
            let said = format!("Dictation failed \u{b7} {w}");
            let words = text(said.clone()).key("dictate-status").font(ty::UI_SMALL).color(ink.danger_text).single_line().truncate().max_w(220.0);
            rundr_ui::widgets::tip(words, &said)
        }
        Phase::Listening { .. } => row()
            .key("dictate-status")
            .gap(rundr_ui::tokens::space::S3)
            .center_y()
            .child(el().key("dictate-dot").size(rundr_ui::tokens::space::REC_DOT, rundr_ui::tokens::space::REC_DOT).radius(rundr_ui::tokens::radius::round(rundr_ui::tokens::space::REC_DOT)).fill(ink.danger).a11y_hidden())
            .child(text(w).font(ty::UI_SMALL).color(ink.text).single_line()),
        _ => text(w).key("dictate-status").font(ty::UI_SMALL).color(c.text_muted).single_line().truncate().max_w(160.0),
    });
    let button = match phase {
        Phase::Transcribing { .. } | Phase::Inserting { .. } => row().key("dictate-mic").size(28.0, 28.0).center().child(rundr_ui::widgets::spinner(k, 14.0)),
        phase => {
            let listening = phase.is_recording();
            let (icon, label): (&'static rune::Icon, &'static str) = if listening { (&ic::STOP, "Stop dictating") } else { (&MIC, "Dictate") };
            let b = IconButton::new(icon).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(|s: &mut H, tx: &mut Tx| press(s, tx)).build(k).key("dictate-mic").preserve_focus_on_press(true);
            rundr_settings::keys::tip_keys(s.keymap(), b, label, Some("app.dictate"))
        }
    };
    row().key("dictate").gap(4.0).center_y().children(words).child(button)
}


/// Lists the feature's command, palette entry, scenes, story and area in the window's tables.
pub fn register<H: DictationHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    use rundr_kernel::command::cmd;
    r.command(cmd("app.dictate", &[], "Dictate: hold the key to talk and let go to stop (or press once to start and once to stop); the words from the Hex app (installed and running; Dictation on in Settings) go to the focused terminal, through the paste guard, or the text field that has the keyboard. Escape throws the recording away."));
    r.palette("Dictate", "app.dictate", Some("app.rewind"));
    r.scene("tools-dictation-idle", scenes::idle::<H>);
    r.scene("tools-dictation-listening", scenes::listening::<H>);
    r.scene("tools-dictation-transcribing", scenes::transcribing::<H>);
    r.scene("tools-dictation-failed", scenes::failed::<H>);
    r.story(Story::new("dictation-mic", "Dictation", "Dictation: the mic idle, listening, transcribing, and a failure that says what to do", scenes::dictation_mic::<H>));
    r.area(Area { name: "dictation", about: "dictation: the mic in a pane's header, listening, transcribing, a failure", paths: &["crates/features/dictation/"], scenes: &["tools-dictation-*"], stories: &["Dictation"] });
}

#[cfg(test)]
mod driver_tests;
