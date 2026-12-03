use crate::state::{Host, Rundr};
use rundr_feature_dictation::*;
use crate::state::Overlay;
use rune::{AppSpec, TextEdit, Tx};
use std::time::Duration;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

thread_local! {
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("dictation");
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn state(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    rundr_settings::set_test_home(home);
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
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
fn a_press_starts_hexs_thread_a_second_press_stops_it_and_the_words_go_into_the_focused_terminal_through_the_paste_guard() {
    let mut s = state("split");
    let fake = with_fake(&mut s, "keep the retry budget as it is");
    press(&mut s, &mut tx());
    assert!(matches!(s.toolbox.dictation.phase(), Phase::Listening { .. }));
    wait_for("hex's thread started", || fake.started.load(Ordering::SeqCst));
    press(&mut s, &mut tx());
    assert!(matches!(s.toolbox.dictation.phase(), Phase::Transcribing { .. }));
    wait_for("the stop reached it", || fake.told.lock().unwrap().as_slice() == [Cmd::Stop]);
    // What the thread says arrives by `on_heard` (it posts it; a test has no loop, so it is handed over).
    let attempt = s.toolbox.dictation.attempt().unwrap();
    on_heard(&mut s, attempt, Heard::Words("keep the retry budget as it is".into()));
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
    let key = s.keyboard_key().expect("a terminal has the keyboard");
    let typed = crate::terms::typed();
    assert_eq!(typed, [(key, b"keep the retry budget as it is".to_vec())], "one line, as a paste: no Enter");
}

#[test]
fn several_lines_into_a_shell_ask_first_like_any_paste_and_nothing_is_typed_until_it_is_answered() {
    let mut s = state("split");
    with_fake(&mut s, "x");
    s.toolbox.dictation.force(Phase::Transcribing { attempt: 1, stopped: 0.0 });
    on_heard(&mut s, 1, Heard::Words("first\nsecond\nthird".into()));
    assert!(matches!(s.overlays.last(), Some(Overlay::PasteGuard)), "the paste question is asked");
    assert!(crate::terms::typed().is_empty());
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
    assert!(crate::terms::typed().is_empty(), "not into the terminal behind it");
    assert_eq!(*s.toolbox.dictation.phase(), Phase::Idle);
}
