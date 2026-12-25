//! Where the keyboard goes when the control that has it goes by its own press (design system, "Keyboard: regions, Tab and roving groups"): never to the neighbour Rune picks, which may end
//! or send something (Close pane, another card's Dismiss), but back to the terminal it came from. Each case is driven by keys, as the person does.

use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};

fn window(scene: &str) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    window_sized(scene, 800.0)
}

fn window_sized(scene: &str, height: f32) -> (Runtime<Rundr>, rundr_testkit::tmp::Tmp) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("focus-{scene}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, height), Env::new(true, 1.0), text);
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut rune::Tx| s.handle_key(ev, tx, false));
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut rune::Tx| {
        tx.animated();
        s.poll(tx)
    });
    frames(&mut rt, 40);
    (rt, home)
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn ring(rt: &Runtime<Rundr>) -> String {
    rt.elements().into_iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key).unwrap_or_default()
}

/// The ring is on `key`, as the person's Tab or an arrow would put it.
fn on(rt: &mut Runtime<Rundr>, key: &str) {
    rt.update(|_, tx| tx.focus(key.to_owned(), true));
    frames(rt, 3);
    assert_eq!(ring(rt), key, "the ring is on {key}");
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key: key.clone(), mods: Mods::default() });
    rt.key_up(KeyEvent { key, mods: Mods::default() });
    frames(rt, 3);
}

fn space(rt: &mut Runtime<Rundr>) {
    press(rt, Key::Text(" ".into()));
}

fn pump(rt: &mut Runtime<Rundr>) {
    rt.update(|s, _| {
        s.poll_automations();
    });
    frames(rt, 3);
}

fn in_terminal(rt: &Runtime<Rundr>, what: &str) {
    let at = ring(rt);
    assert!(at.starts_with("rundr-term"), "{what}: the keyboard is back in the terminal, not on {at:?}");
}

/// A held message's Discard, after its question says yes: the strip is gone, and the keyboard was on Close pane's side of the header.
#[test]
fn a_confirmed_discard_gives_the_keyboard_to_the_terminal() {
    let (mut rt, _home) = window("automations-mark");
    on(&mut rt, "held-discard-p2");
    space(&mut rt);
    assert_eq!(ring(&rt), "confirm-cancel", "the question opens on Cancel");
    press(&mut rt, Key::Tab);
    space(&mut rt);
    pump(&mut rt);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("held-discard-p2")), "the strip is gone");
    in_terminal(&rt, "Discard");
}

/// Edit, then Send in its dialog: the engine says yes (in a window it answers from a worker, after the press), the message goes and the Edit button with it.
#[test]
fn a_sent_edit_gives_the_keyboard_to_the_terminal() {
    let (mut rt, _home) = window("automations-mark");
    on(&mut rt, "held-edit-p2");
    space(&mut rt);
    assert!(rt.state.over.overlays.iter().any(|o| matches!(o, crate::state::Overlay::HeldEdit)), "the dialog is open");
    on(&mut rt, "held-edit-send");
    rt.update(|s, tx| s.engine_answered_here("held-send:t2", Ok(()), tx));
    frames(&mut rt, 20);
    assert!(!rt.state.over.overlays.iter().any(|o| matches!(o, crate::state::Overlay::HeldEdit)), "the dialog is closed");
    in_terminal(&rt, "Edit, Send");
}

/// The last queued message sent from the dialog by its key: the dialog closes and the strip's Show goes with the queue.
#[test]
fn the_last_queued_message_sent_gives_the_keyboard_to_the_terminal() {
    let (mut rt, _home) = window("queue-dialog");
    press(&mut rt, Key::Delete);
    pump(&mut rt);
    press(&mut rt, Key::Delete);
    frames(&mut rt, 30);
    assert!(rt.state.delivery.queue.is_none(), "the dialog closed with the queue");
    in_terminal(&rt, "Remove, the last");
}

/// A card's own button, with other cards under it: Rune's neighbour is the next card's Dismiss, one more Space from closing it.
#[test]
fn a_toast_button_and_a_toast_cross_give_the_keyboard_to_the_terminal() {
    for (key, what) in [("toast-copy-details", "a card's button"), ("toast-dismiss", "a card's cross")] {
        let (mut rt, _home) = window("toasts");
        rt.update(|s, _| s.show_queued_toasts());
        frames(&mut rt, 20);
        on(&mut rt, key);
        space(&mut rt);
        frames(&mut rt, 30);
        in_terminal(&rt, what);
    }
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 6);
}

/// Discard by pointer: the question hands the keyboard back to the strip's Discard, which is gone, and the keyboard was nowhere (what was typed next reached no terminal).
#[test]
fn a_discard_confirmed_by_pointer_gives_the_keyboard_to_the_terminal() {
    let (mut rt, _home) = window("automations-mark");
    tap(&mut rt, "held-discard-p2");
    assert_eq!(ring(&rt), "confirm-cancel", "the question opens on Cancel");
    tap(&mut rt, "confirm-ok");
    pump(&mut rt);
    frames(&mut rt, 20);
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("held-discard-p2")), "the strip is gone");
    in_terminal(&rt, "Discard by pointer");
}

/// A long menu ends 16 pt above the window's bottom and no lower, whatever the zoom, the window's height (it was fitted to a window 800 pt high) and where it opens: at a press, or under its
/// trigger (it was fitted as if the trigger stood at the window's top).
#[test]
fn a_long_menu_ends_at_the_windows_margin_at_every_zoom_and_height() {
    let long = || opencode_ui::popup::Menu::new("long").items((0..60).map(|i| opencode_ui::popup::Item::new(format!("i{i}"), format!("Row {i}"))));
    for (zoom, height, anchored) in [(1.0f32, 800.0f32, false), (0.8, 800.0, false), (1.25, 800.0, false), (1.0, 600.0, false), (1.0, 1000.0, false), (1.0, 800.0, true), (1.0, 600.0, true), (0.8, 800.0, true)] {
        let (mut rt, _home) = window_sized("automations-mark", height);
        rt.update(|s, _| s.settings.zoom = zoom);
        frames(&mut rt, 5);
        rt.update(|s, tx| if anchored { s.show_menu(long(), "close-p2", tx, |_, _, _| {}) } else { s.context_menu(long(), [300.0, 100.0], tx, |_, _, _| {}) });
        frames(&mut rt, 20);
        let rect = rt.elements().iter().find(|e| e.key.as_deref() == Some("popup-menu") && !e.exiting).expect("the menu").rect;
        let bottom = rect[1] + rect[3];
        assert!(bottom <= height - 16.0 * zoom && bottom > height - 16.0 * zoom - 28.0 * zoom - 4.0, "at {zoom} in {height} (under its trigger: {anchored}) the menu ends at {bottom}");
    }
}
