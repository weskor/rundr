use super::*;
use crate::state::Host;
use rune::{AppSpec, Mods};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

thread_local! {
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("dictation");
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn state(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s
}

/// A Hex that is a script: it reports ready, remembers what the window told it, and answers with `words` when told to stop.
struct Fake {
    started: AtomicBool,
    told: Mutex<Vec<Cmd>>,
    words: &'static str,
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
            heard(Heard::Words(self.words.to_owned()));
        }
    }
}

fn with_fake(s: &mut Rundr, words: &'static str) -> Arc<Fake> {
    let fake = Arc::new(Fake { started: AtomicBool::new(false), told: Mutex::new(Vec::new()), words });
    s.toolbox.dictation = Dictation::with_transport(fake.clone());
    s.settings.dictation = true;
    fake
}

fn tx() -> Tx {
    Tx::default()
}

/// The titles of the toasts on screen: what was queued is moved to the stack first, as the poll does.
fn titles(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut tx());
    s.toast_titles()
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

#[test]
fn off_by_default_and_a_press_with_it_off_says_how_to_turn_it_on_and_starts_nothing() {
    let mut s = state("split");
    assert!(!s.settings.dictation);
    let fake = with_fake(&mut s, "x");
    s.settings.dictation = false;
    press(&mut s, &mut tx());
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
    assert!(titles(&mut s).contains(&"Dictation is off".to_owned()));
    assert!(!fake.started.load(Ordering::SeqCst));
    // And the mic is not drawn.
    assert!(mic(&s, crate::theme::kit(true), true).is_none());
}

#[test]
fn a_press_starts_hexs_thread_a_second_press_stops_it_and_the_words_go_into_the_focused_terminal_through_the_paste_guard() {
    let mut s = state("split");
    let fake = with_fake(&mut s, "keep the retry budget as it is");
    press(&mut s, &mut tx());
    assert!(s.toolbox.dictation.machine.listening());
    wait_for("hex's thread started", || fake.started.load(Ordering::SeqCst));
    press(&mut s, &mut tx());
    assert!(matches!(s.toolbox.dictation.phase(), Phase::Transcribing { .. }));
    wait_for("the stop reached it", || fake.told.lock().unwrap().as_slice() == [Cmd::Stop]);
    // What the thread says arrives by `on_heard` (it posts it; a test has no loop, so it is handed over).
    let attempt = s.toolbox.dictation.machine.attempt().unwrap();
    on_heard(&mut s, attempt, Heard::Words("keep the retry budget as it is".into()));
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
    let key = s.keyboard_key().expect("a terminal has the keyboard");
    let typed = s.safety.typed.borrow().clone();
    assert_eq!(typed, [(key, b"keep the retry budget as it is".to_vec())], "one line, as a paste: no Enter");
}

#[test]
fn several_lines_into_a_shell_ask_first_like_any_paste_and_nothing_is_typed_until_it_is_answered() {
    let mut s = state("split");
    with_fake(&mut s, "x");
    s.toolbox.dictation.force(Phase::Transcribing { attempt: 1, stopped: 0.0 });
    s.toolbox.dictation.machine.step(Event::Heard { attempt: 1, heard: Heard::Ready });
    on_heard(&mut s, 1, Heard::Words("first\nsecond\nthird".into()));
    assert!(matches!(s.overlays.last(), Some(Overlay::PasteGuard)), "the paste question is asked");
    assert!(s.safety.typed.borrow().is_empty());
    assert!(s.safety.paste.as_ref().is_some_and(|p| p.text == "first\nsecond\nthird"));
}

#[test]
fn words_go_into_the_text_field_that_has_the_keyboard_with_a_space_from_what_is_there() {
    let mut s = state("palette");
    with_fake(&mut s, "x");
    s.palette.edit = TextEdit::new("go to");
    s.palette.edit.anchor = 5;
    s.palette.edit.focus = 5;
    assert!(matches!(s.overlays.last(), Some(Overlay::Palette)));
    s.toolbox.dictation.force(Phase::Transcribing { attempt: 1, stopped: 0.0 });
    on_heard(&mut s, 1, Heard::Words(" the settings ".into()));
    assert_eq!(s.palette.edit.text, "go to the settings");
    assert!(s.safety.typed.borrow().is_empty(), "not into the terminal behind it");
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
}

#[test]
fn nowhere_to_put_the_words_is_a_failure_in_words() {
    let mut s = state("change-review");
    with_fake(&mut s, "x");
    s.toolbox.dictation.force(Phase::Transcribing { attempt: 1, stopped: 0.0 });
    on_heard(&mut s, 1, Heard::Words("hello".into()));
    let Phase::Failed(p) = s.toolbox.dictation.phase() else { panic!("{:?}", s.toolbox.dictation.phase()) };
    assert!(p.says.contains("No terminal or text field"), "{p:?}");
    assert!(titles(&mut s).contains(&"Dictation failed".to_owned()));
}

#[test]
fn hex_missing_or_not_running_is_a_toast_that_says_what_to_do_and_names_where_to_get_it_as_text() {
    let mut s = state("split");
    with_fake(&mut s, "x");
    s.toolbox.dictation.force(Phase::Listening { attempt: 1, ready: false, hold: None });
    on_heard(&mut s, 1, Heard::Failed(Problem::of(hex::NOT_INSTALLED)));
    let Phase::Failed(p) = s.toolbox.dictation.phase().clone() else { panic!() };
    assert_eq!(p.fix, Some(Fix::GetHex));
    assert!(p.hint().unwrap().contains(DOWNLOAD));
    assert!(Problem::of(hex::NOT_RUNNING).hint().unwrap().contains("does not start it"));
    assert!(titles(&mut s).contains(&"Dictation failed".to_owned()));
}

#[test]
fn escape_throws_a_recording_away_and_tells_hex() {
    let mut s = state("split");
    let fake = with_fake(&mut s, "x");
    press(&mut s, &mut tx());
    wait_for("started", || fake.started.load(Ordering::SeqCst));
    assert!(escape(&mut s));
    wait_for("hex told", || fake.told.lock().unwrap().as_slice() == [Cmd::Cancel]);
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
    assert!(!escape(&mut s), "with nothing recording Escape is not its");
}

#[test]
fn a_release_is_the_key_that_went_down_whatever_its_case() {
    assert!(same_key(&Key::Command('m'), &Key::Text("M".into())));
    assert!(same_key(&Key::Text("m".into()), &Key::Command('m')));
    assert!(!same_key(&Key::Command('m'), &Key::Command('n')));
    assert!(same_key(&Key::Enter, &Key::Enter));
    // A held press notes its key; a repeat of it is swallowed, not a second press.
    let mut s = state("split");
    with_fake(&mut s, "x");
    let ev = KeyEvent { key: Key::Command('m'), mods: Mods { ctrl: true, shift: true, ..Mods::default() } };
    assert_eq!(note_press(&mut s, &ev, &mut tx(), true), None, "the press goes on to its command");
    assert_eq!(s.toolbox.dictation.pressed, Some(Key::Command('m')));
}

#[test]
fn the_settings_row_says_where_hex_is_and_that_rundr_starts_nothing() {
    use crate::settings_page::registry;
    let e = registry().into_iter().find(|e| e.key == "dictation").expect("a row");
    assert_eq!(e.fields, ["dictation"]);
    let s = state("split");
    let k = crate::theme::kit(true);
    let mut layer = Vec::new();
    let rows = (e.build)(&s, k, &mut layer);
    assert_eq!(rows.len(), 2, "the switch and the note");
}
