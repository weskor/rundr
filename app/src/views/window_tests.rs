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

fn window(scene: &str, size: (f32, f32), insets: ChromeInsets, sidebar: Sidebar) -> Runtime<Rundr> {
    let home = std::env::temp_dir().join(format!("rundr-window-test-{}-{:?}", std::process::id(), std::thread::current().id()));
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

/// What a press at `(x, y)` asks of the window: nothing, a drag, or a double press's zoom (the second of two quick presses).
fn press(rt: &mut Runtime<Rundr>, x: f32, y: f32) -> Option<TitlebarAction> {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    let action = rt.take_titlebar_action();
    rt.pointer_up(x, y);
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
        ("open", ChromeInsets::default(), Sidebar::Scene, 268.0),
        ("open, traffic lights", mac_insets(), Sidebar::Scene, 268.0),
        ("rail", ChromeInsets::default(), Sidebar::Rail, RAIL_WIDTH),
        ("rail, traffic lights", mac_insets(), Sidebar::Rail, rail_width(mac_insets().leading)),
    ] {
        for size in [SIZE, (1280.0, 800.0), (720.0, 460.0)] {
            let rt = window("projects", size, insets, sidebar);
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
    let rt = window("projects", SIZE, ChromeInsets::default(), Sidebar::Rail);
    assert_eq!(rect(&rt, "sidebar")[2], RAIL_WIDTH);
    assert_eq!(rt.state.lights.get(), 0.0);
    let with = window("projects", SIZE, mac_insets(), Sidebar::Rail);
    assert_eq!(with.state.lights.get(), 76.0);
}

/// Window dragging: an empty spot of the sidebar's top strip and of the tab strip moves the window, and a double press
/// there zooms it; a button in either keeps its press; the rest of the sidebar and the panes do not move it.
#[test]
fn the_top_strips_drag_the_window_and_their_buttons_press() {
    for insets in [ChromeInsets::default(), mac_insets()] {
        let mut rt = window("projects", SIZE, insets, Sidebar::Scene);
        // Where the traffic lights are (macOS) or would be: bare strip, which AppKit's lights sit over.
        assert_eq!(press(&mut rt, 30.0, 22.0), Some(TitlebarAction::Drag), "the sidebar's strip, left of its toggle");
        assert_eq!(press(&mut rt, 150.0, 4.0), Some(TitlebarAction::Drag), "the sidebar's strip, above its toggle");
        let tabs = rect(&rt, "tabs");
        assert_eq!(press(&mut rt, tabs[0] + tabs[2] - 6.0, 22.0), Some(TitlebarAction::Drag), "the tab strip's empty stretch");
        let bar = rect(&rt, "titlebar");
        assert_eq!(press(&mut rt, bar[0] + 4.0, 4.0), Some(TitlebarAction::Drag), "the tab strip's corner at the sidebar's edge");
        // Presses the buttons keep.
        for key in ["sidebar-toggle", "new-tab", "palette", "machines", "settings"] {
            let (x, y) = centre(rect(&rt, key));
            assert_eq!(press(&mut rt, x, y), None, "{key} presses");
        }
        // Not drag regions.
        assert_eq!(press(&mut rt, 60.0, 400.0), None, "the sidebar's list");
        assert_eq!(press(&mut rt, 600.0, 400.0), None, "the panes");
        assert_eq!(press(&mut rt, 60.0, HEIGHT + 17.0), None, "the sidebar's head is below the strip: it does not drag");
    }
    // A double press on the strip is the titlebar's double click.
    let mut rt = window("projects", SIZE, mac_insets(), Sidebar::Scene);
    for (x, label) in [(30.0, "the sidebar's strip"), (700.0, "the tab strip")] {
        rt.pointer_move(x, 22.0);
        let actions: Vec<_> = (0..2)
            .map(|_| {
                rt.pointer_down(x, 22.0);
                let a = rt.take_titlebar_action();
                rt.pointer_up(x, 22.0);
                a
            })
            .collect();
        assert_eq!(actions, [Some(TitlebarAction::Drag), Some(TitlebarAction::DoubleClick)], "{label}: a double press zooms");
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
    for (what, scene, sidebar) in [("open", "projects", Sidebar::Scene), ("rail", "projects", Sidebar::Rail), ("open, one pane", "pane", Sidebar::Scene), ("rail, review", "review", Sidebar::Rail)] {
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

/// How many elements whose key starts with `key` are inside the element keyed `row`.
fn inside(rt: &Runtime<Rundr>, row: &str, key: &str) -> usize {
    let path = element(rt, row).path;
    rt.elements().iter().filter(|e| e.path.starts_with(path.as_str()) && e.path != path && e.key.as_deref().is_some_and(|k| k.starts_with(key))).count()
}

/// The x of the name of a row, from the row's own left edge: a row's `label`, or a project header's name (its second child).
fn name_x(rt: &Runtime<Rundr>, row: &str) -> f32 {
    let r = element(rt, row);
    let under = |e: &rune::ElementInfo| e.path.starts_with(r.path.as_str()) && e.path != r.path;
    let label = rt.elements().into_iter().find(|e| under(e) && (e.key.as_deref() == Some("label") || (e.text.is_some() && e.path.ends_with("/#1"))));
    label.unwrap_or_else(|| panic!("no name in {row}")).rect[0] - r.rect[0]
}

/// The avatar of a space row that is its own entry (Other, a machine's, the flat list): herdr-app's colour for its place in
/// the list and the first letter of its name, 18 points, at the row's leading end.
#[test]
fn a_space_that_is_its_own_entry_has_its_avatar_in_herdr_apps_colour_with_its_letter() {
    let rt = window("avatars", SIZE, ChromeInsets::default(), Sidebar::Scene);
    // Nine spaces notes, api, docs, émile, 日本語, ~, web, ops, ßeta: the hues in order, the home folder's none (the first).
    for (id, hex, letter) in [("sp1", "#22a99aff", "N"), ("sp2", "#e3814fff", "A"), ("sp4", "#8b7cf6ff", "\u{c9}"), ("sp6", "#22a99aff", "~"), ("sp9", "#e3814fff", "SS")] {
        let avatar = element(&rt, &format!("avatar-{id}"));
        assert_eq!(avatar.fill.hex(), hex, "{id}: colour");
        assert_eq!((avatar.rect[2], avatar.rect[3]), (18.0, 18.0), "{id}: 18 points, as in herdr-app");
        assert_eq!(said_under(&rt, &avatar.path).as_deref(), Some(letter), "{id}: the first letter of the space's name");
        let row = rect(&rt, &format!("space-{id}"));
        assert!(avatar.rect[0] >= row[0] && avatar.rect[0] + 18.0 < row[0] + 30.0, "{id}: at the row's leading end");
    }
}

/// A project is called by the space the person named, and its header's avatar is that space's: the same colour and letter herdr-app
/// draws for it. The scene is the owner's own sidebar: a main checkout's space named `Payments API`, a repository with only a
/// named worktree space open, one with no named space, two repositories whose spaces are both `Billing`, a lead folder with no space,
/// and two spaces outside any repository.
#[test]
fn a_project_is_named_by_its_space_and_its_header_wears_that_spaces_avatar() {
    let rt = window("names", SIZE, ChromeInsets::default(), Sidebar::Scene);
    // (header key, name, avatar colour: the hue of the space the project is named after, or of the repository's id when no space is open; its letter)
    for (key, name, colour, letter) in [
        ("project-payments-api", "Payments API", "#22a99aff", "C"),
        ("project-storefront-toolkit", "Storefront Toolkit", "#5b8defff", "E"),
        ("project-rundr", "rundr", "#8b7cf6ff", "R"),
        ("project-api", "Billing (api)", "#3fae6aff", "B"),
        ("project-billing-api", "Billing (billing-api)", "#d9649aff", "B"),
        ("project-infra", "infra", "#8b7cf6ff", "I"),
        ("project-ledger", "ledger", "#3fae6aff", "L"),
    ] {
        let header = element(&rt, key);
        assert_eq!(header_name(&rt, &header.path).as_deref(), Some(name), "{key}: the header's name");
        let avatar = element(&rt, &key.replace("project-", "project-avatar-"));
        assert_eq!((avatar.rect[2], avatar.rect[3]), (18.0, 18.0), "{key}: 18 points");
        assert_eq!((avatar.fill.hex().as_str(), said_under(&rt, &avatar.path).as_deref()), (colour, Some(letter)), "{key}: its colour and the name's letter");
    }
    // A row does not say again what its header says: the name appears once, in the header.
    for name in ["Payments API", "Storefront Toolkit"] {
        assert_eq!(rt.elements().iter().filter(|e| e.text.as_deref() == Some(name)).count(), 1, "{name} is on the screen once");
    }
    // The two spaces outside any repository are entries of their own with their own avatars, level with the headers.
    for (id, hex) in [("sp7", "#22a99aff"), ("sp8", "#e3814fff")] {
        assert_eq!(element(&rt, &format!("avatar-{id}")).fill.hex(), hex);
    }
    assert_eq!(element(&rt, "avatar-sp7").rect[0], element(&rt, "project-avatar-payments-api").rect[0], "in the headers' column");
    assert_eq!(name_x(&rt, "space-sp7"), name_x(&rt, "project-rundr"), "and their names start where the headers' do");
}

/// A project with no space open (only a lead folder or work items) has an avatar like the others: the first letter of the name its
/// header shows and one of the six hues, chosen from its repository's id; two such projects differ here. Once a space is open for it
/// the space's colour takes over, and nothing is kept for the project (`space-colors.json` is per space id).
#[test]
fn a_project_with_no_space_has_a_letter_and_a_hue_until_a_space_gives_it_a_colour() {
    let mut rt = window("names", SIZE, ChromeInsets::default(), Sidebar::Scene);
    let look = |rt: &Runtime<Rundr>, key: &str| {
        let a = element(rt, key);
        (a.fill.hex(), said_under(rt, &a.path))
    };
    // `/work/infra/.git` and `/work/ledger/.git` hash to ansi5 (purple) and ansi2 (green).
    assert_eq!(look(&rt, "project-avatar-infra"), ("#8b7cf6ff".to_owned(), Some("I".to_owned())));
    assert_eq!(look(&rt, "project-avatar-ledger"), ("#3fae6aff".to_owned(), Some("L".to_owned())));
    // A space is opened in the repository: its colour (the next one the rule hands out: blue) and the name's letter.
    rt.update(|s, _| {
        s.model.add_space("sp9", "", "/work/infra", rundr_core::model::Tab::new("tab9", "main", "p9", "t9"));
        s.model.folder_info.insert("t9".into(), rundr_core::model::FolderInfo { top: "/work/infra".into(), branch: Some("main".into()), main: "/work/infra".into(), id: "/work/infra/.git".into() });
        s.model.active = Some("sp1".into());
    });
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(look(&rt, "project-avatar-infra"), ("#5b8defff".to_owned(), Some("I".to_owned())), "the space's colour takes over");
    assert_eq!(look(&rt, "project-avatar-ledger"), ("#3fae6aff".to_owned(), Some("L".to_owned())), "the other project keeps its hue");
    // The space gone again: the hue it had before, the same on every build.
    rt.update(|s, _| s.model.spaces.retain(|p| p.id != "sp9"));
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(look(&rt, "project-avatar-infra"), ("#8b7cf6ff".to_owned(), Some("I".to_owned())));
    assert!(rt.state.space_colors.kept.keys().all(|id| rt.state.model.space(id).is_some()), "nothing is kept for a project: only space ids");
}

/// No avatar slot draws an empty square: every avatar the sidebar draws (a space's, a project's, a row with no space's) is a filled
/// square with a letter, in the plain and urgency views of every scene that shows a sidebar; no element has the old empty square's key.
#[test]
fn no_sidebar_scene_has_an_empty_avatar_square() {
    for scene in ["names", "projects", "review", "avatars", "trees", "rail"] {
        let rail = scene == "rail";
        for urgency in [false, true] {
            let mut rt = window(scene, SIZE, ChromeInsets::default(), Sidebar::Scene);
            rt.update(|s, _| s.tracker.sort = if urgency { crate::agents::Sort::Urgency } else { crate::agents::Sort::Project });
            for _ in 0..4 {
                rt.frame(1.0 / 60.0);
            }
            let mut seen = 0;
            for e in rt.elements() {
                let key = e.key.as_deref().unwrap_or_default();
                assert_ne!(key, "no-space", "{scene}: the empty square's key");
                if key.starts_with("avatar-") || key.starts_with("project-avatar-") {
                    seen += 1;
                    assert!(e.fill.hex().ends_with("ff"), "{scene} {key}: filled: {}", e.fill.hex());
                    assert!(said_under(&rt, &e.path).is_some_and(|t| !t.is_empty()), "{scene} {key}: has a letter");
                }
            }
            // The rail draws numbers and marks, no avatar: nothing to be empty there.
            assert_eq!(seen > 0, !rail, "{scene} (urgency {urgency}): avatars drawn {seen}");
        }
    }
}

/// In the urgency view no header carries the project: a work item whose worktree is not open as a space still has an avatar: its
/// project's colour and the first letter of its own name.
#[test]
fn a_row_with_no_space_has_its_projects_colour_and_its_own_letter_in_the_urgency_view() {
    let mut rt = window("projects", SIZE, ChromeInsets::default(), Sidebar::Scene);
    rt.update(|s, _| s.tracker.sort = crate::agents::Sort::Urgency);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let tree = rt.state.tree();
    // (the row without a space, its project's id, the letter of its branch)
    for (item, project, letter) in [("w3", "/work/herdr-core/.git", "F"), ("w5", "/work/customer-portal-frontend/.git", "F")] {
        let avatar = element(&rt, &format!("avatar-item-{item}"));
        let g = tree.groups.iter().find(|g| g.id == project).unwrap();
        let want = match g.space.as_deref() {
            Some(id) => element(&rt, &format!("avatar-{id}")).fill.hex(),
            None => crate::theme::space_mark(g.tone, true).hex(),
        };
        assert_eq!((avatar.fill.hex(), said_under(&rt, &avatar.path).as_deref()), (want, Some(letter)), "{item}");
    }
}

/// The text of a header's name and, when it has one, the part that tells two projects apart, as one string.
fn header_name(rt: &Runtime<Rundr>, header: &str) -> Option<String> {
    let name = rt.elements().iter().find(|e| e.path.starts_with(header) && e.path.ends_with("/#1") && e.text.is_some()).and_then(|e| e.text.clone())?;
    let suffix = rt.elements().iter().find(|e| e.path.starts_with(header) && e.key.as_deref().is_some_and(|k| k.starts_with("project-suffix-"))).and_then(|e| e.text.clone());
    Some(suffix.map_or(name.clone(), |s| format!("{name} {s}")))
}

/// The sidebar `width` points wide (open, so 160 or more), settled.
fn widen(rt: &mut Runtime<Rundr>, width: f32) {
    rt.update(|s, _| s.ui.sidebar_width = width);
    for _ in 0..180 {
        rt.frame(1.0 / 60.0);
    }
}

/// The width of the text of the element `key` (the header's name is its second child, found by its text).
fn text_width(rt: &Runtime<Rundr>, header: &str, wanted: &str) -> f32 {
    let path = element(rt, header).path;
    rt.elements().into_iter().find(|e| e.path.starts_with(path.as_str()) && e.text.as_deref() == Some(wanted)).unwrap_or_else(|| panic!("no {wanted:?} in {header}")).rect[2]
}

/// The name has the room first. At the default 268 points the two real names read in full (as wide as they are in a wide sidebar) with
/// their Start control after them and no status word; where the room is short the part that tells two projects apart is cut before the
/// name; a running lead's status word goes before the name does (its mark stays) and `may merge`, when on, stays.
#[test]
fn a_header_gives_its_name_the_room_first() {
    let mut rt = window("names", SIZE, ChromeInsets::default(), Sidebar::Scene);
    let real = [("project-payments-api", "Payments API"), ("project-storefront-toolkit", "Storefront Toolkit"), ("project-rundr", "rundr")];
    let at_default: Vec<f32> = real.iter().map(|(h, n)| text_width(&rt, h, n)).collect();
    widen(&mut rt, 480.0);
    let natural: Vec<f32> = real.iter().map(|(h, n)| text_width(&rt, h, n)).collect();
    for (((header, name), at), whole) in real.iter().zip(&at_default).zip(&natural) {
        assert!((at - whole).abs() < 0.5, "{name} is cut at the default width: {at} of {whole}");
        assert!(whole > &30.0, "{name}: measured {whole}");
        let start = rect(&rt, &header.replace("project-", "project-start-"));
        let path = element(&rt, header).path;
        let shown = rt.elements().into_iter().find(|e| e.path.starts_with(path.as_str()) && e.text.as_deref() == Some(name)).unwrap();
        assert!(start[0] >= shown.rect[0] + shown.rect[2] + 4.0, "{header}: Start is after the whole name");
    }
    assert!(natural[0] > 120.0, "the real name is wide: {}", natural[0]);
    // No lead, no word: Start says it.
    assert!(rt.elements().iter().all(|e| !e.key.as_deref().is_some_and(|k| k.starts_with("project-status-"))), "no status word on a project with no lead");
    // At 268 again, with the suffix: `Billing (billing-api)` shows in full; at the narrowest open sidebar the suffix is cut, the name is not.
    widen(&mut rt, 268.0);
    let (billing, whole_suffix) = (text_width(&rt, "project-billing-api", "Billing"), {
        let s = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("project-suffix-billing-api")).unwrap();
        s.rect[2]
    });
    widen(&mut rt, 200.0);
    let cut = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("project-suffix-billing-api")).unwrap();
    assert_eq!(text_width(&rt, "project-billing-api", "Billing"), billing, "the name is whole where the suffix is cut");
    assert!(cut.rect[2] < whole_suffix - 1.0, "the suffix is cut first: {} of {whole_suffix}", cut.rect[2]);
}

/// A running lead's status word yields before its name; its mark stays; the `may merge` mark stays when it is on.
#[test]
fn the_status_word_yields_before_the_name_and_may_merge_stays() {
    let mut rt = window("project-settings", (1280.0, 800.0), ChromeInsets::default(), Sidebar::Scene);
    let has = |rt: &Runtime<Rundr>, key: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(key));
    assert!(has(&rt, "project-status-rundr") && has(&rt, "project-maymerge-herdr-core"), "room at the default width");
    widen(&mut rt, 160.0);
    assert!(!has(&rt, "project-status-rundr"), "the word yields where the name needs the room");
    assert!(!has(&rt, "project-status-herdr-core"), "nor does the other project's word fit beside its `may merge`");
    assert!(has(&rt, "project-maymerge-herdr-core"), "may merge stays");
    let name = rt.elements().into_iter().find(|e| e.path.contains("/project-herdr-core/") && e.text.as_deref() == Some("herdr-core")).unwrap();
    let merge = element(&rt, "project-maymerge-herdr-core");
    assert!(merge.rect[0] >= name.rect[0] + name.rect[2] - 0.5, "may merge is after the name, not over it");
}

/// A rename shows up at once, without a restart: the header, and the avatar's letter with it.
#[test]
fn renaming_the_space_a_project_is_named_after_renames_the_project() {
    let mut rt = window("names", SIZE, ChromeInsets::default(), Sidebar::Scene);
    let header = |rt: &Runtime<Rundr>| header_name(rt, &element(rt, "project-payments-api").path);
    assert_eq!(header(&rt).as_deref(), Some("Payments API"));
    rt.update(|s, _| s.model.spaces.iter_mut().find(|p| p.id == "sp1").unwrap().name = "Mesh".into());
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(header(&rt).as_deref(), Some("Mesh"));
    assert_eq!(said_under(&rt, &element(&rt, "project-avatar-payments-api").path).as_deref(), Some("M"), "the avatar's letter follows the name");
    // Un-naming it: the repository folder's name.
    rt.update(|s, _| s.model.spaces.iter_mut().find(|p| p.id == "sp1").unwrap().name = String::new());
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(header(&rt).as_deref(), Some("payments-api"), "no space has a name now: the folder's");
}

/// Under a header every row (the main checkout, a worktree, a work item's) carries the branch icon, 14 points on whole points, and
/// all their names start in one column; the headers and the spaces outside repositories have none and name theirs level with the
/// header's own name; sub-agents hang deeper.
#[test]
fn every_row_under_a_header_has_the_branch_icon_and_the_names_share_one_column() {
    let rt = window("projects", SIZE, ChromeInsets::default(), Sidebar::Scene);
    let rows = ["space-sp1", "space-sp2", "review-w1", "review-w2", "review-w3", "review-w4", "review-w5"];
    for row in rows {
        assert_eq!(inside(&rt, row, "branch"), 1, "{row} carries the branch icon");
        assert_eq!(inside(&rt, row, "avatar-"), 0, "{row}: the project's avatar is the header's, not repeated");
        let icon = rt.elements().into_iter().find(|e| e.path.starts_with(element(&rt, row).path.as_str()) && e.key.as_deref() == Some("branch")).unwrap();
        assert_eq!((icon.rect[2], icon.rect[3]), (14.0, 14.0), "{row}: 14 points");
        assert!(icon.rect.iter().all(|v| v.fract() == 0.0), "{row}: on whole points, so it draws crisp at scale 1: {:?}", icon.rect);
        assert_eq!(name_x(&rt, row), name_x(&rt, "space-sp1"), "{row}: one column of names");
    }
    for header in ["project-rundr", "project-herdr-core", "project-customer-portal-frontend", "project-infra"] {
        assert_eq!(inside(&rt, header, "branch"), 0, "{header} has an avatar, not the icon");
        assert!(name_x(&rt, header) < name_x(&rt, "space-sp1"), "{header}: a row is a level under it");
    }
}
