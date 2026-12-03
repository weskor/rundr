//! The window's layout, in process: a scene's state drawn by rune's runtime at a window size, with the window's
//! own controls as macOS reports them (`ChromeInsets`: the traffic lights at the leading edge, the band's height),
//! read back as rects, and pressed and dragged at points. No GPU and no core.

use super::titlebar::{self, HEIGHT};
use crate::settings;
use crate::state::{Host, RAIL_WIDTH, Rundr, SIDEBAR_MIN, rail_width};
use rune::{AppSpec, ChromeInsets, Env, Runtime, TitlebarAction};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// Where the window's controls are: macOS's traffic lights end 76 points in, and the band is as tall as the app's.
fn mac_insets() -> ChromeInsets {
    let mut insets = ChromeInsets::default();
    insets.leading = 16.0 + 2.0 * rune::Chrome::TRAFFIC_PITCH + rune::Chrome::TRAFFIC_LIGHT;
    insets.height = HEIGHT;
    insets
}

/// What the sidebar is: as the scene has it, folded to the rail, or (a drag past the rail) as narrow as it goes.
#[derive(Clone, Copy)]
enum Sidebar {
    Scene,
    Rail,
}

thread_local! {
    /// The folder the windows of this test keep their files in. Windows write to it after `window` returns (what `Rundr` saves as it goes), so
    /// the guard lives as long as the test's thread, which is the test.
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("window-test");
}

fn window(scene: &str, size: (f32, f32), insets: ChromeInsets, sidebar: Sidebar) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.clone()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, super::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    if matches!(sidebar, Sidebar::Rail) {
        s.ui.sidebar_width = SIDEBAR_MIN;
    }
    // Nothing was written to it (a window under test saves nothing): it only had to be where the state looks.
    let _ = std::fs::remove_dir_all(&home);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, super::view, size, Env::new(true, 1.0), text);
    rt.set_chrome_insets(insets);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

/// Where a press on a bare drag region does not ask for the window's drag at once: on Linux (and other desktop Unix) rune waits until the pointer has
/// travelled 8 points from the press, as GTK and Chromium do, so that a double press reaches the app and zooms instead of being swallowed by the
/// compositor's move grab. macOS and Windows ask at the press.
const DRAG_WAITS_FOR_TRAVEL: bool = cfg!(all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")));

/// What a press at `(x, y)` asks of the window: nothing, or a double press's zoom (the second of two quick presses). A press on a bare drag region
/// asks for a drag at once only where the platform does not wait (`DRAG_WAITS_FOR_TRAVEL`); see [`dragged`].
fn press(rt: &mut Runtime<Rundr>, x: f32, y: f32) -> Option<TitlebarAction> {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    let action = rt.take_titlebar_action();
    rt.pointer_up(x, y);
    action
}

/// What a press at `(x, y)` on a bare drag region asks of the window: a drag. Where the platform waits for the pointer to travel (the press alone
/// asks for nothing, which is asserted), the pointer travels 8 points sideways along the band while the button is down.
fn dragged(rt: &mut Runtime<Rundr>, x: f32, y: f32) -> Option<TitlebarAction> {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    let mut action = rt.take_titlebar_action();
    let mut end = x;
    if DRAG_WAITS_FOR_TRAVEL {
        assert_eq!(action, None, "at ({x}, {y}) the press alone asks for nothing yet");
        end = if x >= 8.0 { x - 8.0 } else { x + 8.0 };
        rt.pointer_move(end, y);
        action = rt.take_titlebar_action();
    }
    rt.pointer_up(end, y);
    action
}

fn centre([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

const SIZE: (f32, f32) = (1000.0, 640.0);

/// The sidebar is the window's whole left side, and the tab strip starts at its right edge: with the sidebar open,
/// as a rail (with and without the traffic lights, which make the rail as wide as they are), at any window size.
#[test]
fn the_sidebar_runs_the_windows_height_and_the_tabs_start_at_its_edge() {
    for (what, insets, sidebar, width) in [
        ("open", ChromeInsets::default(), Sidebar::Scene, 240.0),
        ("open, traffic lights", mac_insets(), Sidebar::Scene, 240.0),
        ("rail", ChromeInsets::default(), Sidebar::Rail, RAIL_WIDTH),
        ("rail, traffic lights", mac_insets(), Sidebar::Rail, rail_width(mac_insets().leading)),
    ] {
        for size in [SIZE, (1280.0, 800.0), (800.0, 460.0)] {
            let rt = window("sidebar", size, insets, sidebar);
            let (side, bar, main, work) = (rect(&rt, "sidebar"), rect(&rt, "titlebar"), rect(&rt, "main"), rect(&rt, "work"));
            assert_eq!(side, [0.0, 0.0, width, size.1], "{what} at {size:?}: the sidebar spans the window top to bottom");
            assert_eq!((bar[0], bar[1], bar[2]), (width, 0.0, size.0 - width), "{what} at {size:?}: the tab strip is right of the sidebar, to the window's right edge");
            assert_eq!((work[0], work[1], work[3]), (width, 0.0, size.1), "{what} at {size:?}: the work column is the rest of the window");
            assert_eq!((main[0], main[1]), (width, bar[3]), "{what} at {size:?}: the panes start under the tab strip");
            // The strip over the sidebar and the strip over the panes are one band.
            assert_eq!(rect(&rt, "sidebar-top")[3], bar[3], "{what} at {size:?}: one band's height");
            assert_eq!(rect(&rt, "sidebar-resize")[1..4], [0.0, 8.0, size.1], "{what} at {size:?}: the resize edge is the window's whole height");
        }
    }
}

/// The test above used to draw a third, small window, 720 by 460; it is 800 by 460 now because a window under 768 points has no sidebar beside the panes (`narrow`): at the
/// old size the window is narrow, the work column is the whole window with the toggle in the titlebar, and the sidebar is the drawer the toggle opens, over the panes, the
/// window's whole height and 240 wide.
#[test]
fn at_720_by_460_the_sidebar_is_a_drawer_the_work_column_is_the_whole_window_and_the_toggle_opens_the_drawer() {
    let size = (720.0, 460.0);
    for (what, insets) in [("plain", ChromeInsets::default()), ("traffic lights", mac_insets())] {
        let mut rt = window("sidebar", size, insets, Sidebar::Scene);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let has = |rt: &Runtime<Rundr>, key: &str| rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some(key));
        assert!(rt.state.narrow.is_narrow(), "{what}: 720 is under the breakpoint");
        assert!(!has(&rt, "sidebar") && !has(&rt, "sidebar-resize") && !has(&rt, "drawer"), "{what}: no sidebar beside the panes, and the drawer is shut");
        let (bar, work) = (rect(&rt, "titlebar"), rect(&rt, "work"));
        assert_eq!(work, [0.0, 0.0, size.0, size.1], "{what}: the work column is the whole window");
        assert!(bar[0] + bar[2] <= size.0 + 0.5 && bar[1] == 0.0, "{what}: the tab strip fits the window");
        let (x, y) = centre(rect(&rt, "titlebar-sidebar-toggle"));
        press(&mut rt, x, y);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rect(&rt, "drawer"), [0.0, 0.0, crate::narrow::DRAWER_W, size.1], "{what}: the toggle opens the sidebar as a drawer over the left edge, the window's whole height");
        assert!(has(&rt, "spaces") && has(&rt, "agents"), "{what}: with the spaces and the agents in it");
        assert_eq!(rect(&rt, "work"), work, "{what}: the work column did not move");
    }
}

/// The rail is 52 points, or as wide as the traffic lights need (their trailing edge and a gap) where there are
/// some; and the strip beside a sidebar that is not there (none now, but a window may be built so) clears the lights.
#[test]
fn the_rail_holds_the_traffic_lights_and_a_missing_sidebar_leaves_them_room() {
    assert_eq!(rail_width(0.0), RAIL_WIDTH);
    assert_eq!(rail_width(76.0), 80.0, "lights 76 points in, a gap of 4");
    assert_eq!(rail_width(30.0), RAIL_WIDTH, "never narrower than the plain rail");
    // The tab strip's own room for the lights: what the sidebar's width leaves over.
    assert_eq!(titlebar::tabs_room(76.0, 268.0), 0.0, "open: the sidebar covers them");
    assert_eq!(titlebar::tabs_room(76.0, 80.0), 0.0, "rail: it covers them");
    assert_eq!(titlebar::tabs_room(76.0, 44.0), 32.0, "a sidebar narrower than the lights: the rest");
    assert_eq!(titlebar::tabs_room(76.0, 0.0), 76.0, "no sidebar: all of it");
    assert_eq!(titlebar::tabs_room(0.0, 0.0), 0.0, "full screen or no lights: none");
}

/// Entering full screen takes the traffic lights away: the rail goes back to its plain width and nothing is reserved.
#[test]
fn without_the_lights_a_rail_is_the_plain_one() {
    let rt = window("sidebar", SIZE, ChromeInsets::default(), Sidebar::Rail);
    assert_eq!(rect(&rt, "sidebar")[2], RAIL_WIDTH);
    assert_eq!(rt.state.lights.get(), 0.0);
    let with = window("sidebar", SIZE, mac_insets(), Sidebar::Rail);
    assert_eq!(with.state.lights.get(), 76.0);
}

/// Window dragging: an empty spot of the sidebar's top strip and of the tab strip moves the window, and a double press
/// there zooms it; a button in either keeps its press; the rest of the sidebar and the panes do not move it.
#[test]
fn the_top_strips_drag_the_window_and_their_buttons_press() {
    for insets in [ChromeInsets::default(), mac_insets()] {
        let mut rt = window("sidebar", SIZE, insets, Sidebar::Scene);
        // Where the traffic lights are (macOS) or would be: bare strip, which AppKit's lights sit over.
        assert_eq!(dragged(&mut rt, 30.0, 22.0), Some(TitlebarAction::Drag), "the sidebar's strip, left of its toggle");
        assert_eq!(dragged(&mut rt, 150.0, 4.0), Some(TitlebarAction::Drag), "the sidebar's strip, above its toggle");
        let tabs = rect(&rt, "tabs");
        assert_eq!(dragged(&mut rt, tabs[0] + tabs[2] - 6.0, 22.0), Some(TitlebarAction::Drag), "the tab strip's empty stretch");
        let bar = rect(&rt, "titlebar");
        assert_eq!(dragged(&mut rt, bar[0] + 4.0, 4.0), Some(TitlebarAction::Drag), "the tab strip's corner at the sidebar's edge");
        // Presses the buttons keep.
        for key in ["sidebar-toggle", "new-tab", "titlebar-changes", "titlebar-files"] {
            let (x, y) = centre(rect(&rt, key));
            assert_eq!(press(&mut rt, x, y), None, "{key} presses");
        }
        // Not drag regions.
        assert_eq!(press(&mut rt, 60.0, 400.0), None, "the sidebar's list");
        assert_eq!(press(&mut rt, 600.0, 400.0), None, "the panes");
        assert_eq!(press(&mut rt, 60.0, HEIGHT + 17.0), None, "the sidebar's head is below the strip: it does not drag");
    }
    // A double press on the strip is the titlebar's double click.
    let mut rt = window("sidebar", SIZE, mac_insets(), Sidebar::Scene);
    let (tabs, bar) = (rect(&rt, "tabs"), rect(&rt, "titlebar"));
    // The strip's empty stretch, and the edge right of the Changes button (the freed space stays a drag region).
    for (x, label) in [(30.0, "the sidebar's strip"), (tabs[0] + tabs[2] - 6.0, "the tab strip"), (bar[0] + bar[2] - 4.0, "the strip right of the Changes button")] {
        rt.pointer_move(x, 22.0);
        let actions: Vec<_> = (0..2)
            .map(|_| {
                rt.pointer_down(x, 22.0);
                let a = rt.take_titlebar_action();
                rt.pointer_up(x, 22.0);
                a
            })
            .collect();
        let first = if DRAG_WAITS_FOR_TRAVEL { None } else { Some(TitlebarAction::Drag) };
        assert_eq!(actions, [first, Some(TitlebarAction::DoubleClick)], "{label}: a double press zooms");
    }
}

/// The Changes tab is a tab of the strip like the others: it takes its press (no window drag, as a real tab does), the strip's empty stretch
/// after the tabs still drags the window and a double press there zooms it, and the tab, the strip and the button keep one row.
#[test]
fn the_changes_tab_takes_its_press_and_the_empty_strip_beside_it_still_drags_the_window() {
    for insets in [ChromeInsets::default(), mac_insets()] {
        let mut rt = window("change-review", (1280.0, 800.0), insets, Sidebar::Scene);
        let (bar, tab, other) = (rect(&rt, "titlebar"), rect(&rt, "t-rundr:changes"), rect(&rt, "t-tab2"));
        assert_eq!((tab[1], tab[3]), (other[1], other[3]), "the same row and height as the real tabs");
        assert!(tab[0] >= other[0] + other[2], "after the last real tab");
        for key in ["t-tab1", "t-tab2", "t-rundr:changes"] {
            let (x, y) = centre(rect(&rt, key));
            assert_eq!(press(&mut rt, x, y), None, "{key} takes its press and does not move the window");
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.change_front().is_some(), "the last press selected the Changes tab");
        // The empty stretch between the new-tab button and the Changes button, and the strip's edge.
        let (plus, bar_end) = (rect(&rt, "new-tab"), bar[0] + bar[2]);
        assert!(element(&rt, "titlebar-changes").fill.a > 0.0, "the Changes button is there beside its tab and is on (a fill) while the view is in front");
        let gap = (plus[0] + plus[2] + bar_end) / 2.0;
        assert_eq!(dragged(&mut rt, gap, 22.0), Some(TitlebarAction::Drag), "the empty strip after the new-tab button drags");
        assert_eq!(dragged(&mut rt, bar[0] + 4.0, 4.0), Some(TitlebarAction::Drag), "the strip's corner drags");
        // Above and below the tab (the strip's band around it) drags too: only the tab takes presses.
        assert_eq!(dragged(&mut rt, tab[0] + tab[2] / 2.0, 3.0), Some(TitlebarAction::Drag), "above the tab");
    }
}

/// The "Open changes" button is a control of the strip: it takes its press (no window drag) and runs the command, the strip beside it still drags, it is
/// the height, spacing and baseline of the tabs' row, and once the view is open it stays, on (the active panel tab's `layer2` fill) while the view is in front:
/// pressing it then shows that tab.
#[test]
fn the_open_changes_button_takes_its_press_opens_the_view_and_stays_on_while_the_tab_is_in_front() {
    for insets in [ChromeInsets::default(), mac_insets()] {
        let mut rt = window("split", SIZE, insets, Sidebar::Scene);
        let (bar, button) = (rect(&rt, "titlebar"), rect(&rt, "titlebar-changes"));
        assert_eq!(button[3], 28.0, "an icon button on the 28 pt grid");
        assert_eq!(button[1] + button[3] / 2.0, bar[3] / 2.0, "centred in the band, on the tabs' axis");
        let tab = rect(&rt, "tabs");
        assert_eq!(tab[1] + tab[3] / 2.0, bar[3] / 2.0, "as the tabs are");
        // The Files button is the last, beside it: a 28 pt icon button too, 8 points from the edge.
        let files = rect(&rt, "titlebar-files");
        assert_eq!((files[2], files[3], files[1] + files[3] / 2.0), (28.0, 28.0, bar[3] / 2.0), "a 28 pt square on the tabs' axis");
        assert!(files[0] >= button[0] + button[2], "after the Changes button");
        assert_eq!(bar[0] + bar[2] - (files[0] + files[2]), 8.0, "8 points from the window's edge, as the cards are from the sidebar's");
        assert_eq!(element(&rt, "titlebar-files").label.as_deref(), Some("Open files"));
        assert_eq!(element(&rt, "titlebar-changes").label.as_deref(), Some("Open changes"), "the way in is named for what it does");
        // Its tooltip: the label, then the keycaps of the key `change.open` has in the live keymap.
        let label = rt.state.keymap.label_for("change.open").expect("change.open has a key");
        let caps = super::keycaps(&label);
        assert!(caps.len() >= 2, "a chord is several caps: {caps:?}");
        assert_eq!(element(&rt, "titlebar-changes").help.as_deref(), Some(format!("Open changes {}", caps.join(" ")).as_str()));
        // Beside it: the strip's empty stretch left of it and the margin right of it drag.
        assert_eq!(dragged(&mut rt, button[0] - 6.0, 22.0), Some(TitlebarAction::Drag), "the strip left of the button");
        assert_eq!(dragged(&mut rt, bar[0] + bar[2] - 4.0, 22.0), Some(TitlebarAction::Drag), "the margin right of the button");
        let (x, y) = centre(button);
        assert!(rt.state.change_front().is_none() && !rt.state.change_open());
        assert_eq!(press(&mut rt, x, y), None, "the button takes the press");
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.change_front().is_some(), "and it opened the view");
        rt.frame(0.5);
        assert!(element(&rt, "titlebar-changes").fill.a > 0.0, "the view is in front: its button is on");
        assert!(element(&rt, "t-rundr:changes").item_selected, "the tab is the selected one");
        let (x, y) = centre(rect(&rt, "titlebar-changes"));
        let (tx, ty) = centre(rect(&rt, "t-tab1"));
        assert_eq!(press(&mut rt, tx, ty), None, "a real tab takes its press");
        (0..60).for_each(|_| _ = rt.frame(1.0 / 60.0));
        assert!(rt.state.change_front().is_none() && element(&rt, "titlebar-changes").fill.a == 0.0, "another tab in front: the button is off but still there");
        assert_eq!(press(&mut rt, x, y), None, "the button takes the press");
        rt.frame(0.5);
        assert!(rt.state.change_front().is_some(), "pressing it shows the open Changes tab again");
    }
}

/// What the palette, machines and settings buttons ran is still one press or key away now they are gone from the titlebar: the palette and
/// settings have their keys (and Settings the sidebar footer's row), Machines is an entry of the palette.
#[test]
fn the_commands_of_the_removed_titlebar_buttons_are_still_reachable() {
    let keymap = crate::keys::Keymap::defaults();
    assert!(keymap.label_for("app.palette").is_some() && keymap.label_for("app.settings").is_some());
    let entries = crate::commands::palette_entries();
    for (title, action) in [("Settings", "app.settings"), ("Machines", "app.machines")] {
        assert!(entries.iter().any(|(t, a)| t == title && a == action), "the palette lists {title}");
    }
    let rt = window("sidebar", SIZE, ChromeInsets::default(), Sidebar::Scene);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("footer-settings")), "the sidebar's footer has Settings");
    for gone in ["palette", "machines", "settings", "tools"] {
        assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some(gone)), "{gone} is not drawn");
    }
}

/// Nothing the person presses or reads sits under the traffic lights or the 4 points around them (the zone rune's
/// `--chrome` checks): not in the open sidebar, not on the rail, and not in the tab strip.
#[test]
fn nothing_sits_under_the_traffic_lights() {
    let lights = rune::Chrome { traffic_lights: Some((16.0, (HEIGHT - rune::Chrome::TRAFFIC_LIGHT) / 2.0)), ..rune::Chrome::DEFAULT };
    let rects = lights.traffic_light_rects().unwrap();
    let m = 4.0;
    let zone = [rects[0][0] - m, rects[0][1] - m, rects[2][0] + rects[2][2] + m, rects[2][1] + rects[2][3] + m];
    for (what, scene, sidebar) in [("open", "sidebar", Sidebar::Scene), ("rail", "sidebar", Sidebar::Rail), ("open, one pane", "pane", Sidebar::Scene), ("rail, agents", "sidebar", Sidebar::Rail)] {
        let rt = window(scene, SIZE, mac_insets(), sidebar);
        for e in rt.elements() {
            let drawn = e.text.is_some() || matches!(e.role, "icon" | "button" | "textbox");
            let v = e.visible;
            let over = drawn && e.opacity > 0.01 && v[2] > 0.0 && v[3] > 0.0 && v[0] < zone[2] && v[0] + v[2] > zone[0] && v[1] < zone[3] && v[1] + v[3] > zone[1];
            assert!(!over, "{what} ({scene}): {} is under the traffic lights at {:?}", e.path, v);
        }
    }
}

/// The text of the first element under `path` that has one.
fn said_under(rt: &Runtime<Rundr>, path: &str) -> Option<String> {
    rt.elements().iter().find(|e| e.path.starts_with(path) && e.path != path && e.text.is_some()).and_then(|e| e.text.clone())
}

fn element(rt: &Runtime<Rundr>, key: &str) -> rune::ElementInfo {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}"))
}

/// The avatar of a space row that is its own entry (Other, a machine's, the flat list): herdr-app's colour for its place in
/// the list and the first letter of its name, 16 points (OpenCode's tile), at the row's leading end.
#[test]
fn a_space_that_is_its_own_entry_has_its_avatar_in_herdr_apps_colour_with_its_letter() {
    let rt = window("avatars", SIZE, ChromeInsets::default(), Sidebar::Scene);
    // Nine spaces notes, api, docs, émile, 日本語, ~, web, ops, ßeta: the hues in order, the home folder's none (the first); each is the theme's own tile of its hue.
    for (id, hue, letter) in [("sp1", "ansi6", "N"), ("sp2", "ansi3", "A"), ("sp4", "ansi5", "\u{c9}"), ("sp6", "ansi6", "~"), ("sp9", "ansi3", "SS")] {
        let avatar = element(&rt, &format!("avatar-{id}"));
        assert_eq!(avatar.fill.hex(), crate::theme::space_mark(hue, true).hex(), "{id}: colour");
        assert_eq!((avatar.rect[2], avatar.rect[3]), (16.0, 16.0), "{id}: 16 points, OpenCode's tile");
        assert_eq!(said_under(&rt, &avatar.path).as_deref(), Some(letter), "{id}: the first letter of the space's name");
        let row = rect(&rt, &format!("space-{id}"));
        assert!(avatar.rect[0] >= row[0] && avatar.rect[0] + 16.0 < row[0] + 30.0, "{id}: at the row's leading end");
    }
}
