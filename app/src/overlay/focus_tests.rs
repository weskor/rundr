//! Where the keyboard goes when an overlay closes, in the window: every scene that opens one, every way of closing it. The keyboard is the opener's again, or rests at
//! the view's root (`host::SINK`: no key reaches a control there), and Enter or Space then does nothing.

use rundr_feature_review::traits::*;
use super::machine::Kind;
use crate::change::host::SINK;
use crate::state::{Host, Overlay, Rundr};
use rune::{AppSpec, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};

thread_local! {
    /// The folder the window of this test keeps its files in; it lives as long as the test's thread.
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("overlay-focus-test");
}

fn state_of(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    rundr_settings::set_test_home(home.clone());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s
}

/// The window as the app runs it, with the overlays' turn as its poll: a window under test has no poll unless it is set, and the runtime runs it before a frame and again after any
/// handler. The app's whole `poll` is not used: the scenes' synthetic state (a send that was refused, with no send machine behind it) is let go of by the sends' own turn.
fn window_of(s: Rundr) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut rune::Tx| s.overlays_turn(tx));
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn shown(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements().into_iter().filter(|e| !e.exiting).collect()
}

fn find(rt: &Runtime<Rundr>, key: &str) -> Option<ElementInfo> {
    shown(rt).into_iter().find(|e| e.key.as_deref() == Some(key))
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 10);
}

fn focused(rt: &Runtime<Rundr>) -> Option<String> {
    rt.presented_focus_key().map(str::to_owned)
}

/// What a stray key could change: the spaces and tabs, and the focused space.
fn world(rt: &Runtime<Rundr>) -> (usize, usize, Option<String>) {
    let m = &rt.state.model;
    (m.spaces.len(), m.spaces.iter().map(|s| s.tabs.len()).sum(), m.active.clone())
}

fn kinds(rt: &Runtime<Rundr>) -> Vec<Kind> {
    rt.state.overlays.iter().map(Overlay::kind).collect()
}

#[test]
fn an_opener_that_goes_while_the_dialog_is_open_leaves_the_keyboard_at_the_root_not_on_a_neighbour_that_acts_on_space() {
    let mut rt = window_of({
        let mut s = state_of("sidebar");
        s.overlays.clear();
        s
    });
    rt.update(|_, tx| tx.focus("space-sp3", false));
    frames(&mut rt, 6);
    assert_eq!(focused(&rt).as_deref(), Some("space-sp3"), "a space's row has the keyboard");
    let ask = Overlay::Confirm { title: "Close space?".into(), detail: String::new(), action: "Close space".into(), command: "space.close".into(), args: serde_json::json!({ "id": "sp3", "confirmed": true }) };
    rt.update(|s, _| s.open_overlay(ask));
    frames(&mut rt, 8);
    // The space the dialog was opened from is closed, by someone else's press, while the dialog is up: its row is gone from the window.
    rt.update(|s, _| s.model.spaces.retain(|sp| sp.id != "sp3"));
    frames(&mut rt, 8);
    assert!(find(&rt, "space-sp3").is_none(), "the row is gone");
    press(&mut rt, Key::Escape);
    assert!(rt.state.overlays.is_empty());
    assert!(matches!(focused(&rt).as_deref(), None | Some(SINK)), "the keyboard is at the root: {:?}", focused(&rt));
    let before = world(&rt);
    press(&mut rt, Key::Text(" ".into()));
    press(&mut rt, Key::Enter);
    assert_eq!((world(&rt), rt.state.overlays.is_empty()), (before, true), "Space and Enter did nothing");
}

#[test]
fn the_send_previews_cancel_has_the_keyboard_enter_on_it_sends_nothing_space_closes_it_and_the_keyboard_then_rests_at_the_root() {
    let mut s = state_of("change-send-review");
    s.changes.review.send = None;
    s.overlays.clear();
    let mut rt = window_of(s);
    rt.update(|s, _| s.change_send_open().expect("the preview opens"));
    frames(&mut rt, 8);
    assert_eq!(kinds(&rt), [Kind::SendReview]);
    assert_eq!(focused(&rt).as_deref(), Some("send-cancel"), "the dialog opens on Cancel");
    press(&mut rt, Key::Enter);
    assert_eq!(kinds(&rt), [Kind::SendReview], "Enter on Cancel is no press: it neither sends nor closes");
    press(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.overlays.is_empty() && rt.state.changes.review.send.is_none(), "Space on Cancel closes the preview and sends nothing");
    assert!(matches!(focused(&rt).as_deref(), None | Some(SINK)), "nothing held the keyboard before the preview: {:?}", focused(&rt));
    let before = world(&rt);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!((world(&rt), rt.state.overlays.is_empty()), (before, true), "Enter and Space then do nothing");
}

