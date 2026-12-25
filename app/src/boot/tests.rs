//! The window's side of the start: no terminal's screen is saved, and a key typed before the core's layout is in reaches no terminal.

use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rundr_shell::boot::Snapshot;

/// What a terminal printed is what the person was reading: a token, a diff, a prompt. It is kept on disk by nothing here.
#[test]
fn a_snapshot_keeps_no_terminal_contents() {
    let (rt, _home) = window("needs-you");
    let secret = "sk-the-secret-the-screen-showed";
    for slot in rt.state.panes.terms.values() {
        slot.term.write(format!("\x1b[31m{secret}\x1b[0m\r\n").as_bytes());
    }
    assert!(rt.state.panes.terms.values().any(|t| t.term.screen_text().iter().any(|l| l.contains(secret))), "the screen holds it");
    let saved = Snapshot::capture(&rt.state.model, &rt.state.known.live, 1).expect("spaces");
    let text = serde_json::to_string(&saved).expect("it writes");
    assert!(!text.contains(secret), "the snapshot holds no screen");
    assert!(!text.contains("screen"), "nor a field for one");
}

// ---- keys before the core's layout is in -----------------------------------------------------------------------------------------------------------------------------------------------

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn window(scene: &str) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("boot-{scene}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    (rt, home)
}

/// What the window's key hook does with a key (the test runtime has no hooks of the app's).
fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.state.handle_key(&KeyEvent { key, mods: Mods::default() }, &mut rune::Tx::default(), false);
    rt.frame(1.0 / 60.0);
}

/// The saved window has no terminal to type into: a key goes nowhere, and is not kept to go to whichever terminal has the keyboard when the core answers (which may not be the one the person saw: the
/// layout may have changed from another screen). The person is told: the titlebar's note comes at once.
#[test]
fn a_key_typed_before_the_core_answers_reaches_no_terminal_and_is_not_kept() {
    let (mut rt, _home) = window("boot-preview");
    assert!(!rt.state.boot_live());
    for c in "rm -rf /".chars() {
        press(&mut rt, Key::Text(c.to_string()));
    }
    press(&mut rt, Key::Enter);
    assert!(crate::terms::typed().is_empty(), "nothing was sent into any terminal");
    assert!(rt.state.boot_marked(), "the dropped key is said at once, not after the 300 ms");
    // The core answers: the window is live, its terminals attach. The keys typed before are not replayed.
    rt.state.boot_landed(true);
    rt.state.panes.terms.clear();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.boot_live());
    assert!(crate::terms::typed().is_empty(), "nothing typed before is typed now");
}

/// A command that needs the core is refused while the window is a saved copy, so a press on a tab or a close button in it changes nothing; the window's own commands (Settings) still run.
#[test]
fn only_the_windows_own_commands_run_while_it_is_a_saved_copy() {
    let (mut rt, _home) = window("boot-preview");
    let spaces = rt.state.model.spaces.len();
    let mut tx = rune::Tx::default();
    let tabs: usize = rt.state.model.spaces.iter().map(|s| s.tabs.len()).sum();
    rt.state.run("tab.close", serde_json::json!({ "id": "tab3" }), &mut tx);
    rt.state.run("space.close", serde_json::json!({ "id": "sp1" }), &mut tx);
    assert_eq!(rt.state.model.spaces.len(), spaces, "no space closed");
    assert_eq!(rt.state.model.spaces.iter().map(|s| s.tabs.len()).sum::<usize>(), tabs, "no tab closed");
    assert!(rundr_shell::boot::allowed("app.settings"));
    assert!(!rundr_shell::boot::allowed("tab.close"));
}

/// When the core's layout is not there to replace the saved one (it could not be read), the saved window goes: what is drawn then is what the core has, which is nothing.
#[test]
fn a_saved_window_the_core_did_not_replace_is_not_left_standing() {
    let (mut rt, _home) = window("boot-preview");
    assert!(!rt.state.model.spaces.is_empty());
    rt.state.boot_landed(false);
    assert!(rt.state.model.spaces.is_empty(), "no phantom space survives");
    assert!(rt.state.known.live.is_empty());
    assert!(rt.state.boot_live());
}
