//! Where the keyboard goes when an overlay closes, in the window: every scene that opens one, every way of closing it. The keyboard is the opener's again, or rests at
//! the view's root (`host::SINK`: no key reaches a control there), and Enter or Space then does nothing.

use super::machine::Kind;
use crate::change::next::host::SINK;
use crate::settings;
use crate::state::{Host, Overlay, Rundr};
use rune::{AppSpec, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};

thread_local! {
    /// The folder the window of this test keeps its files in; it lives as long as the test's thread.
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("overlay-focus-test");
}

fn state_of(scene: &str) -> Rundr {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.clone()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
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

fn centre(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn press_at(rt: &mut Runtime<Rundr>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 10);
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let e = find(rt, key).unwrap_or_else(|| panic!("{key} is not drawn"));
    let (x, y) = centre(e.rect);
    press_at(rt, x, y);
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

fn dialog_shown(rt: &Runtime<Rundr>) -> bool {
    shown(rt).iter().any(|e| e.role == "dialog")
}

/// The terminal a scene draws, if it draws one: what an overlay is opened over.
fn terminal(rt: &Runtime<Rundr>) -> Option<String> {
    shown(rt).into_iter().filter_map(|e| e.key).find(|k| k.starts_with("rundr-term-"))
}

/// The scenes that open an overlay, and the overlays they open: the first scene of each set of kinds (a dozen scenes draw the New worktree dialog in its states).
fn scenes_that_open_overlays() -> Vec<(&'static str, Vec<Overlay>)> {
    let mut sets: Vec<Vec<Kind>> = Vec::new();
    crate::scenes::SCENES
        .iter()
        .filter_map(|(name, _)| {
            let s = state_of(name);
            let overlays: Vec<Overlay> = s.overlays.iter().cloned().collect();
            let set: Vec<Kind> = overlays.iter().map(Overlay::kind).collect();
            if overlays.is_empty() || sets.contains(&set) {
                return None;
            }
            sets.push(set);
            Some((*name, overlays))
        })
        .collect()
}

/// A window over `scene` with its overlays closed and the keyboard on a terminal where the scene has one, then the scene's overlays opened over that, one by one.
/// The key of the control the keyboard was on, if one.
fn opened_over_an_opener(scene: &str) -> (Runtime<Rundr>, Option<String>) {
    let mut s = state_of(scene);
    let overlays: Vec<Overlay> = s.overlays.iter().cloned().collect();
    s.overlays.clear();
    let mut rt = window_of(s);
    let opener = terminal(&rt);
    if let Some(key) = &opener {
        tap(&mut rt, key);
        assert_eq!(focused(&rt).as_deref(), Some(key.as_str()), "{scene}: a press on the terminal gives it the keyboard");
    }
    for overlay in overlays {
        rt.update(|s, _| s.open_overlay(overlay));
        frames(&mut rt, 8);
    }
    (rt, opener)
}

/// The key of the footer button of the overlay on top that leaves things as they were.
const CANCELS: &[&str] = &[
    "help-close",
    "machines-close",
    "add-machine-close",
    "confirm-cancel",
    "prompt-cancel",
    "peek-close",
    "instructions-cancel",
    "paste-cancel",
    "link-cancel",
    "worktree-cancel",
    "find-close",
    "send-cancel",
    "send-refused-cancel",
    "why-close",
    "tell-cancel",
];

#[derive(Clone, Copy, Debug)]
enum Means {
    Escape,
    Scrim,
    Button,
    Owner,
}

/// Closes every overlay by `means`, one at a time from the top; false when the scene has no such way (the palette has no footer).
fn close_all(rt: &mut Runtime<Rundr>, means: Means) -> bool {
    let mut guard = 0;
    while !rt.state.overlays.is_empty() {
        guard += 1;
        assert!(guard < 6, "{means:?}: an overlay will not close: {:?}", rt.state.overlays.iter().map(|o| o.kind()).collect::<Vec<_>>());
        match means {
            Means::Escape => press(rt, Key::Escape),
            Means::Scrim => press_at(rt, 3.0, 3.0),
            Means::Button => {
                let Some(key) = CANCELS.iter().find(|k| find(rt, k).is_some()) else { return false };
                tap(rt, key);
            }
            Means::Owner => {
                let kind = rt.state.overlays.iter().last().map(|o| o.kind()).unwrap();
                rt.update(|s, _| s.finish_overlay(kind));
                frames(rt, 8);
            }
        }
    }
    true
}

#[test]
fn every_overlay_of_every_scene_gives_the_keyboard_back_by_every_way_it_closes_and_enter_and_space_then_do_nothing() {
    let scenes = scenes_that_open_overlays();
    assert!(scenes.len() >= 10, "the scenes that open an overlay: {:?}", scenes.iter().map(|(n, _)| *n).collect::<Vec<_>>());
    let mut closed = 0;
    let mut problems = Vec::new();
    for (scene, overlays) in &scenes {
        for means in [Means::Escape, Means::Scrim, Means::Button, Means::Owner] {
            let (mut rt, opener) = opened_over_an_opener(scene);
            if !dialog_shown(&rt) {
                problems.push(format!("{scene}: no dialog is drawn for {:?}", overlays.iter().map(|o| o.kind()).collect::<Vec<_>>()));
                continue;
            }
            if !close_all(&mut rt, means) {
                continue;
            }
            closed += 1;
            let at = focused(&rt);
            let fine = match (&at, &opener) {
                (Some(k), Some(o)) => k == o || k == SINK,
                (Some(k), None) => k == SINK,
                (None, _) => true,
            };
            if !fine {
                problems.push(format!("{scene} closed by {means:?}: the keyboard is on {at:?}, not on {opener:?} or the root"));
            }
            let before = world(&rt);
            for key in [Key::Enter, Key::Text(" ".into())] {
                press(&mut rt, key);
            }
            if !rt.state.overlays.is_empty() || world(&rt) != before {
                problems.push(format!("{scene} closed by {means:?}: Enter or Space did something ({:?})", rt.state.overlays.iter().map(|o| o.kind()).collect::<Vec<_>>()));
            }
        }
    }
    assert!(closed >= 30, "ways of closing tried: {closed}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn kinds_are_all_covered_by_some_scene() {
    let seen: std::collections::BTreeSet<String> = scenes_that_open_overlays().iter().flat_map(|(_, os)| os.iter().map(|o| format!("{:?}", o.kind()))).collect();
    // The kinds that no scene opens are opened by a test of their own below, or are reached through a command.
    for kind in [Kind::Palette, Kind::Help, Kind::Machines, Kind::AddMachine, Kind::Confirm, Kind::Peek, Kind::PasteGuard, Kind::LinkConfirm, Kind::FindFiles, Kind::NewWorktree] {
        assert!(seen.contains(&format!("{kind:?}")), "no scene opens {kind:?}: {seen:?}");
    }
}

fn kinds(rt: &Runtime<Rundr>) -> Vec<Kind> {
    rt.state.overlays.iter().map(Overlay::kind).collect()
}

/// A window over `scene` with its overlays closed and the keyboard on the terminal a press gave it.
fn over_terminal(scene: &str) -> (Runtime<Rundr>, String) {
    let mut s = state_of(scene);
    s.overlays.clear();
    let mut rt = window_of(s);
    let term = terminal(&rt).unwrap_or_else(|| panic!("{scene} draws no terminal"));
    tap(&mut rt, &term);
    assert_eq!(focused(&rt).as_deref(), Some(term.as_str()), "a press on the terminal gives it the keyboard");
    (rt, term)
}

#[test]
fn a_confirmation_a_palette_command_asks_goes_back_to_what_the_palette_was_opened_from_not_to_the_palettes_own_field() {
    // The palette's field is gone by the time the confirmation closes: the keyboard used to be handed to a neighbour of it.
    let (mut rt, term) = over_terminal("split");
    rt.update(|s, tx| s.run("app.palette", serde_json::Value::Null, tx));
    frames(&mut rt, 8);
    assert_eq!(kinds(&rt), [Kind::Palette]);
    rt.update(|s, tx| s.choose_palette(crate::views::palette::Pick::Action("space.close".into()), tx));
    frames(&mut rt, 8);
    assert_eq!(kinds(&rt), [Kind::Confirm], "Close space asks first");
    assert_eq!(focused(&rt).as_deref(), Some("confirm-cancel"), "the confirmation opens on Cancel");
    tap(&mut rt, "confirm-cancel");
    assert!(rt.state.overlays.is_empty());
    assert_eq!(focused(&rt).as_deref(), Some(term.as_str()), "the terminal the palette was opened over has the keyboard again");
}

#[test]
fn escape_in_a_confirmation_over_a_terminal_gives_the_terminal_the_keyboard_and_a_space_then_types_into_it_not_into_a_button() {
    let (mut rt, term) = over_terminal("split");
    let ask = Overlay::Confirm { title: "Close space?".into(), detail: "rundr".into(), action: "Close space".into(), command: "space.close".into(), args: serde_json::json!({ "id": "sp1", "confirmed": true }) };
    rt.update(|s, _| s.open_overlay(ask));
    frames(&mut rt, 8);
    press(&mut rt, Key::Escape);
    assert!(rt.state.overlays.is_empty());
    assert_eq!(focused(&rt).as_deref(), Some(term.as_str()));
    let spaces = rt.state.model.spaces.len();
    press(&mut rt, Key::Text(" ".into()));
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.model.spaces.len(), spaces, "nothing was closed");
    assert!(rt.state.overlays.is_empty(), "nothing was asked");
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
fn every_dialogs_cancel_is_a_control_the_keyboard_reaches() {
    // The send preview's Cancel was once unreachable by the keyboard, and hand-built buttons took no focus at all.
    let mut seen = Vec::new();
    for (scene, _) in scenes_that_open_overlays() {
        let (rt, _) = opened_over_an_opener(scene);
        for key in CANCELS {
            if let Some(button) = find(&rt, key) {
                assert!(button.focusable, "{scene}: {key} takes no focus");
                seen.push(*key);
            }
        }
    }
    for key in ["confirm-cancel", "help-close", "machines-close", "add-machine-close", "peek-close", "paste-cancel", "link-cancel"] {
        assert!(seen.contains(&key), "no scene showed {key}: {seen:?}");
    }
}

#[test]
fn the_send_previews_cancel_has_the_keyboard_enter_on_it_sends_nothing_space_closes_it_and_the_keyboard_then_rests_at_the_root() {
    let mut s = state_of("change-send-review");
    s.send = None;
    s.overlays.clear();
    let mut rt = window_of(s);
    rt.update(|s, _| s.change_send_open().expect("the preview opens"));
    frames(&mut rt, 8);
    assert_eq!(kinds(&rt), [Kind::SendReview]);
    assert_eq!(focused(&rt).as_deref(), Some("send-cancel"), "the dialog opens on Cancel");
    press(&mut rt, Key::Enter);
    assert_eq!(kinds(&rt), [Kind::SendReview], "Enter on Cancel is no press: it neither sends nor closes");
    press(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.overlays.is_empty() && rt.state.send.is_none(), "Space on Cancel closes the preview and sends nothing");
    assert!(matches!(focused(&rt).as_deref(), None | Some(SINK)), "nothing held the keyboard before the preview: {:?}", focused(&rt));
    let before = world(&rt);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!((world(&rt), rt.state.overlays.is_empty()), (before, true), "Enter and Space then do nothing");
}

/// A right-press and release at the middle of the element, then the frames the menu needs to open.
fn right_click(rt: &mut Runtime<Rundr>, key: &str) {
    let (x, y) = centre(find(rt, key).unwrap_or_else(|| panic!("{key} is not drawn")).rect);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frames(rt, 30);
}

#[test]
fn a_dialog_a_right_click_menu_opens_gives_the_keyboard_back_to_where_it_was_before_the_menu_by_every_way_it_closes() {
    let mut tried = 0;
    // (the scene, the control right-clicked, the menu's row, the dialog it opens)
    let cases = [("sidebar", "space-sp3", "popup-item-rename", Kind::Prompt), ("sidebar", "space-sp3", "popup-item-close", Kind::Confirm), ("split", "", "popup-item-close", Kind::Confirm)];
    for (scene, target, row, kind) in cases {
        for means in [Means::Escape, Means::Scrim, Means::Button] {
            let mut s = state_of(scene);
            s.overlays.clear();
            let mut rt = window_of(s);
            let target = if target.is_empty() { terminal(&rt).expect("the scene draws a terminal") } else { target.to_owned() };
            let target = target.as_str();
            tap(&mut rt, target);
            let before = focused(&rt);
            right_click(&mut rt, target);
            tap(&mut rt, row);
            if kinds(&rt) != [kind] {
                // The row did not open the dialog in this scene (a terminal's Close runs at once): nothing to say about focus.
                continue;
            }
            // What the dialog will give the keyboard back to was read when the menu opened: where it was before the press that opened the menu moved it.
            let opener = rt.state.overlays.layers().last().map(|l| l.back.clone());
            assert!(matches!(opener, Some(super::machine::Back::To(_) | super::machine::Back::Nothing | super::machine::Back::Root)), "{scene} {target}: the opener is known by now: {opener:?}");
            if !close_all(&mut rt, means) {
                continue;
            }
            tried += 1;
            let at = focused(&rt);
            assert!(at == before || matches!(at.as_deref(), None | Some(SINK)), "{scene} {target} {row} closed by {means:?}: the keyboard is on {at:?}, it was on {before:?} before the menu");
            let world_before = world(&rt);
            press(&mut rt, Key::Text(" ".into()));
            press(&mut rt, Key::Enter);
            assert_eq!((world(&rt), rt.state.overlays.is_empty()), (world_before, true), "{scene} {means:?}: Space and Enter did nothing");
        }
    }
    assert!(tried >= 4, "the menus opened {tried} dialogs to close: the rows are named by the scenes' menus");
}

fn back_of_the_first(rt: &Runtime<Rundr>) -> Option<super::machine::Back> {
    rt.state.overlays.layers().next().map(|l| l.back.clone())
}

#[test]
fn the_opener_is_read_in_the_poll_that_follows_the_press_that_opened_it_before_the_dialog_takes_the_keyboard() {
    use super::machine::Back;
    // A key opens the palette over the terminal that has the keyboard: the handler's follow-up poll reads it before the palette's field takes it.
    let (mut rt, term) = over_terminal("split");
    rt.key(KeyEvent { key: Key::Command('p'), mods: Mods { ctrl: true, shift: true, ..Mods::default() } });
    frames(&mut rt, 8);
    assert_eq!(kinds(&rt), [Kind::Palette]);
    assert_eq!(back_of_the_first(&rt), Some(Back::To(term)), "the terminal held the keyboard when the palette opened");
    // Opened by an update no handler ran (a worker's answer): the poll that comes before the frame that draws it reads it, and the dialog's own button is never the opener.
    let (mut rt, term) = over_terminal("split");
    rt.update(|s, _| s.open_overlay(Overlay::Help));
    frames(&mut rt, 8);
    assert!(dialog_shown(&rt));
    assert_eq!(back_of_the_first(&rt), Some(Back::To(term.clone())));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 4);
    assert!(rt.state.overlays.is_empty());
    assert_eq!(focused(&rt), Some(term), "Escape gives the terminal the keyboard");
}
