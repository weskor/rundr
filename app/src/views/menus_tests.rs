//! The right-click menus, in process: a secondary press on each surface (the terminal, a space, an agent, a sub-agent, a tab, the Changes tab) opens
//! `opencode-ui`'s drawn menu with the rows it should have. On Linux and anywhere else rune has no pop-up menu, the old `tx.popup_menu` opened nothing at
//! all (a right-click on a space opened no menu): this is the regression test for that, and for the keys, Escape and focus.

use crate::settings;
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

thread_local! {
    /// The folder the window of this test keeps its files in; it lives as long as the test's thread.
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("menus-test");
}

/// A window over `scene` at 1280x800, a few frames in.
fn window(scene: &str) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.clone()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, super::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    // The peek scene has its overlay open over the window, which would take the press; the sub-agent's row is under it.
    s.overlays.clear();
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, super::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The first element whose key is `key`, or starts with `prefix` when `key` ends in `*`.
fn find(rt: &Runtime<Rundr>, key: &str) -> rune::ElementInfo {
    let hit = |k: &str| match key.strip_suffix('*') {
        Some(prefix) => k.starts_with(prefix),
        None => k == key,
    };
    rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(hit) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}"))
}

fn centre(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// A right-press and release at the middle of the element, then the frames the menu needs to open.
fn right_click(rt: &mut Runtime<Rundr>, key: &str) {
    let (x, y) = centre(find(rt, key).rect);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frames(rt, 30);
}

/// The ids of the rows the open menu has, in order.
fn rows(rt: &Runtime<Rundr>) -> Vec<String> {
    let mut rows: Vec<_> = rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| Some((e.rect[1], e.key?.strip_prefix("popup-item-")?.to_owned()))).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, id)| id).collect()
}

fn open(rt: &Runtime<Rundr>) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some("popup-menu") && !e.exiting)
}

fn press(rt: &mut Runtime<Rundr>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt, 12);
}

/// Every surface that has a right-click menu: the scene it is in, the element pressed, and the rows the menu must hold, in order.
#[allow(clippy::type_complexity)]
const SURFACES: &[(&str, &str, &str, &[&str])] = &[
    ("the terminal", "split", "rundr-term-1", &["copy", "paste", "right", "down", "zoom", "close"]),
    ("a space", "sidebar", "space-sp3", &["tab", "change", "rename", "close"]),
    ("an agent", "sidebar", "ag-t2", &["peek", "pin", "kill"]),
    ("a sub-agent", "peek", "sub-t4", &["peek", "keep", "kill"]),
    ("a tab", "sidebar", "t-tab6", &["rename", "settle", "close"]),
    ("the Changes tab", "change-review", "t-rundr:changes", &["close"]),
];

#[test]
fn a_right_click_on_each_surface_opens_a_drawn_menu_with_its_rows() {
    for (what, scene, key, want) in SURFACES {
        let mut rt = window(scene);
        assert!(!open(&rt), "{what}: nothing is open before the press");
        right_click(&mut rt, key);
        assert!(open(&rt), "{what}: the right-click opened no menu (on Linux the platform's pop-up menu opens nothing)");
        let got = rows(&rt);
        // A space whose repository is on this computer has its instructions row too; the rows asked for are all there and in order.
        let kept: Vec<&str> = got.iter().map(String::as_str).filter(|r| want.contains(r)).collect();
        assert_eq!(&kept, want, "{what}: {got:?}");
    }
}

#[test]
fn a_space_with_a_request_has_its_open_request_row_and_a_space_without_one_has_none_and_no_space_has_the_tell_switches() {
    let mut rt = window("requests-native");
    right_click(&mut rt, "space-sp3");
    let got = rows(&rt);
    assert!(got.iter().any(|r| r == "request"), "the space of a request has its row: {got:?}");
    assert!(!got.iter().any(|r| r == "tell" || r == "tell-enter"), "\"Tell the agent\" is an automation now: {got:?}");
    assert!(got.iter().position(|r| r == "rename").unwrap() > got.iter().position(|r| r == "request").unwrap(), "rename and close are after it: {got:?}");
    let mut plain = window("requests-native");
    right_click(&mut plain, "space-sp1");
    assert!(!rows(&plain).iter().any(|r| r == "request"));
}

#[test]
fn the_menu_opens_at_the_press_and_inside_the_window() {
    let mut rt = window("sidebar");
    let at = centre(find(&rt, "space-sp3").rect);
    right_click(&mut rt, "space-sp3");
    let menu = find(&rt, "popup-menu").rect;
    assert!(menu[0] >= at.0 - 1.0 && menu[0] <= at.0 + 8.0 && menu[1] >= at.1 - 1.0 && menu[1] <= at.1 + 8.0, "the corner is at the pointer: menu {menu:?}, press {at:?}");
    assert!(menu[0] + menu[2] <= 1280.0 && menu[1] + menu[3] <= 800.0, "{menu:?}");
}

#[test]
fn the_keys_light_a_row_and_enter_picks_it_and_the_menu_is_gone() {
    let mut rt = window("sidebar");
    assert!(!rt.state.tracker.pins.iter().any(|p| p == "t2"));
    right_click(&mut rt, "ag-t2");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert!(!open(&rt), "a pick closes the menu");
    assert!(rt.state.tracker.pins.iter().any(|p| p == "t2"), "the second row, Pin to the top, ran: {:?}", rt.state.tracker.pins);
}

#[test]
fn escape_closes_it_runs_nothing_and_the_terminal_that_had_the_keyboard_has_it_again() {
    let mut rt = window("split");
    let term = find(&rt, "rundr-term-1");
    let key = term.key.clone().unwrap();
    // A press on the terminal gives it the keyboard; the right-click then opens the menu over it.
    let (x, y) = centre(term.rect);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt, 6);
    assert_eq!(rt.presented_focus_key(), Some(key.as_str()), "the terminal has the keyboard");
    let panes = rt.state.model.active_space().map(|s| s.tabs.len());
    right_click(&mut rt, &key);
    assert!(open(&rt));
    assert_ne!(rt.presented_focus_key(), Some(key.as_str()), "the open menu holds the keyboard");
    press(&mut rt, Key::Escape);
    assert!(!open(&rt), "Escape closes it");
    assert_eq!(rt.presented_focus_key(), Some(key.as_str()), "and the keyboard is the terminal's again");
    assert_eq!(rt.state.model.active_space().map(|s| s.tabs.len()), panes, "nothing ran");
}

#[test]
fn a_press_outside_closes_it_and_a_key_the_menu_does_not_use_closes_it_too() {
    let mut rt = window("sidebar");
    right_click(&mut rt, "space-sp3");
    assert!(open(&rt));
    let (x, y) = centre(find(&rt, "sidebar-toggle").rect);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt, 12);
    assert!(!open(&rt), "a press outside closes it");
    right_click(&mut rt, "space-sp3");
    assert!(open(&rt));
    press(&mut rt, Key::Text("j".into()));
    assert!(!open(&rt), "a key the menu has no use for closes it");
}
