//! The driver of the machine without a window: a host that records what it is asked, and a Hex that is a script. What these hold is that the microphone never stays on: each way a recording
//! can end reaches Hex as a stop or a cancel. Nothing here runs against the real Hex app (its answers are the fake's); the machine's own table is `machine/table_tests.rs`.

use super::*;
use rundr_kernel::host::{Background, ShellHost};
use rundr_settings::{Settings, keys::Keymap};
use rundr_ui::post::Then;
use rune::{Env, Mods, Runtime, el};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// A Hex that reports ready, remembers what the window told it, and answers `Stop` with words.
struct Fake {
    started: AtomicBool,
    told: Mutex<Vec<Cmd>>,
}

impl Transport for Fake {
    fn presence(&self) -> Presence {
        Presence::Running
    }

    fn dictate(&self, cmds: &Receiver<Cmd>, heard: &mut dyn FnMut(Heard)) {
        self.started.store(true, Ordering::SeqCst);
        heard(Heard::Ready);
        let cmd = cmds.recv().unwrap_or(Cmd::Cancel);
        self.told.lock().unwrap().push(cmd);
        if cmd == Cmd::Stop {
            heard(Heard::Words("what was said".to_owned()));
        }
    }
}

struct Host {
    settings: Settings,
    keymap: Keymap,
    dictation: Dictation,
    place: Option<String>,
    toasts: Vec<String>,
    posted: Arc<Mutex<Vec<Then<dyn DictationHost>>>>,
    fake: Arc<Fake>,
}

impl Host {
    fn new() -> Host {
        let fake = Arc::new(Fake { started: AtomicBool::new(false), told: Mutex::new(Vec::new()) });
        let settings = Settings { dictation: true, ..Settings::default() };
        Host { settings, keymap: Keymap::default(), dictation: Dictation::with_transport(fake.clone()), place: Some("pane-1".to_owned()), toasts: Vec::new(), posted: Arc::default(), fake }
    }

    /// The key goes down (its command runs) and Hex has started.
    fn key_down(&mut self, now: f64) {
        self.dictation.noted = Some(Key::Command('m'));
        press_at(self, now);
        assert!(self.dictation.is_recording());
        wait_for("started", || self.fake.started.load(Ordering::SeqCst));
    }

    /// Hex was told `cmd`, and only that.
    fn told(&self, cmd: Cmd) {
        wait_for("hex told", || self.fake.told.lock().unwrap().as_slice() == [cmd]);
    }
}

impl Background for Host {
    fn background(&self, _: &str, work: Box<dyn FnOnce() + Send>) {
        work();
    }
}

impl ShellHost for Host {
    fn toast(&mut self, title: &str, _: &str, _: bool) {
        self.toasts.push(title.to_owned());
    }

    fn seam(&self, _: &str) -> Option<String> {
        None
    }

    fn seams_allowed(&self) -> bool {
        true
    }

    fn dark(&self) -> bool {
        true
    }
}

impl SettingsHost for Host {
    fn settings(&self) -> &Settings {
        &self.settings
    }

    fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    fn settings_changed(&mut self) {}

    fn keymap(&self) -> &Keymap {
        &self.keymap
    }
}

impl DictationHost for Host {
    fn dictation(&self) -> &Dictation {
        &self.dictation
    }

    fn dictation_mut(&mut self) -> &mut Dictation {
        &mut self.dictation
    }

    fn window_active(&self) -> bool {
        true
    }

    fn keyboard_place(&self) -> Option<String> {
        self.place.clone()
    }

    fn input_field(&mut self) -> Option<&mut TextEdit> {
        None
    }

    fn paste_into_terminal(&mut self, _: &str) -> bool {
        true
    }

    fn spawn(&self, _: &str, work: Work<dyn DictationHost>) {
        let posted = Arc::clone(&self.posted);
        std::thread::spawn(move || work(Arc::new(move |then| posted.lock().unwrap().push(then))));
    }
}

fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{what}");
}

fn up(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods::default() }
}

#[test]
fn off_by_default_and_a_press_with_it_off_says_how_to_turn_it_on_and_starts_nothing() {
    assert!(!Settings::default().dictation);
    let mut h = Host::new();
    h.settings.dictation = false;
    press_at(&mut h, 0.0);
    assert_eq!(*h.dictation.phase(), Phase::Idle);
    assert_eq!(h.toasts, ["Dictation is off"]);
    assert!(!h.fake.started.load(Ordering::SeqCst));
    // And the mic is not drawn.
    assert!(mic(&h, rundr_ui::theme::kit(true), true).is_none());
}

#[test]
fn escape_throws_a_recording_away_and_tells_hex() {
    let mut h = Host::new();
    h.key_down(100.0);
    assert!(escape(&mut h));
    h.told(Cmd::Cancel);
    assert_eq!(*h.dictation.phase(), Phase::Idle);
    assert!(!escape(&mut h), "with nothing recording Escape is not its");
}

#[test]
fn a_held_key_records_and_its_release_ends_it_and_tells_hex_to_stop() {
    let mut h = Host::new();
    h.key_down(100.0);
    assert!(h.dictation.holding(), "the key that went down is held");
    assert!(!key_up_at(&mut h, &up(Key::Command('n')), 101.0), "another key's release is not its release");
    assert!(h.dictation.is_recording());
    assert!(key_up_at(&mut h, &up(Key::Text("M".into())), 101.0), "Shift made it a capital: the same key");
    assert!(!h.dictation.is_recording(), "the microphone is off once the key is up");
    h.told(Cmd::Stop);
}

#[test]
fn a_release_with_no_hold_is_not_ours_and_a_tap_leaves_it_recording_until_the_next_press() {
    let mut h = Host::new();
    assert!(!key_up_at(&mut h, &up(Key::Command('m')), 1.0), "nothing is held");
    h.key_down(100.0);
    assert!(key_up_at(&mut h, &up(Key::Command('m')), 100.1));
    assert!(h.dictation.is_recording() && !h.dictation.holding(), "a tap toggles: still on");
    press_at(&mut h, 105.0);
    assert!(!h.dictation.is_recording(), "the second press ends it");
    h.told(Cmd::Stop);
}

#[test]
fn losing_the_windows_focus_quitting_and_turning_dictation_off_each_end_a_recording_and_tell_hex_to_throw_it_away() {
    type Ends = fn(&mut Host);
    let ends: [(&str, Ends); 3] = [
        ("focus lost", |h| blur(h)),
        ("quit", |h| quit(h)),
        ("turned off", |h| {
            h.settings.dictation = false;
            poll(h, &mut Tx::default());
        }),
    ];
    for (what, end) in ends {
        let mut h = Host::new();
        h.key_down(100.0);
        end(&mut h);
        assert_eq!(*h.dictation.phase(), Phase::Idle, "{what}: the microphone is off");
        h.told(Cmd::Cancel);
    }
}

#[test]
fn the_keyboard_leaving_the_place_a_recording_began_in_ends_it() {
    let mut h = Host::new();
    h.key_down(100.0);
    watch(&mut h);
    assert!(h.dictation.is_recording(), "the keyboard has not moved");
    h.place = Some("pane-2".to_owned());
    watch(&mut h);
    assert!(!h.dictation.is_recording());
    h.told(Cmd::Cancel);
}

#[test]
fn a_recording_left_on_ends_at_the_maximum_and_the_person_is_told() {
    let mut h = Host::new();
    h.settings.dictation_max_secs = 60;
    h.key_down(100.0);
    assert!(!tick(&mut h, 159.0));
    assert!(h.dictation.is_recording());
    assert!(tick(&mut h, 160.0));
    assert!(!h.dictation.is_recording());
    h.told(Cmd::Stop);
    assert_eq!(h.toasts, ["Dictation stopped"]);
}

#[test]
fn a_failing_transport_ends_the_recording_and_says_so() {
    let mut h = Host::new();
    h.key_down(100.0);
    on_heard(&mut h, 1, Heard::Failed(Problem::says("Lost Hex while listening")));
    assert!(!h.dictation.is_recording());
    assert_eq!(h.toasts, ["Dictation failed"]);
    h.told(Cmd::Cancel);
}

/// Rune's own loop: with a key held the view listens for releases, and the release rune delivers to the root ends the recording.
#[test]
fn the_release_rune_delivers_ends_a_held_recording() {
    let mut rt = Runtime::new(Host::new(), |h: &Host, _| if h.dictation.holding() { el().on_key_up(key_up::<Host>) } else { el() }, (200.0, 100.0), Env::default());
    rt.frame(1.0 / 60.0);
    // Rune delivers the release of a key it saw go down.
    rt.key(up(Key::Command('m')));
    rt.update(|h, _| h.key_down(0.0));
    for _ in 0..4 {
        rt.frame(0.25);
    }
    assert!(rt.key_up(up(Key::Command('m'))), "the view listens for the release of a held key");
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.dictation.is_recording(), "the release ended it");
    rt.state.told(Cmd::Stop);
}
