//! The Settings page, in process: rune's runtime draws the window (a scene's state with the page open) at a size, the tests read rects, roles and texts back
//! and press at points, and every change is read back from the `settings.json` it was written to (the folder is the test's own: `settings::TEST_HOME`).
//! The tests of the separate Settings window's rows moved here with them: the same rows, the same assertions.

use super::*;
use crate::settings::{self, ChangeStyle, Settings};
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use rundr_explain::generator::catalogue::{ClaudeState, Model, ProviderEntry, ProviderKind};
use rundr_explain::generator::llm::{ModelCliError, Reason};
use rundr_explain::model::Cli;
use serde_json::{Value, json};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The page at `section`, drawn at `size` over a folder of its own for settings.json and keys.json.
fn window_sized(name: &str, size: (f32, f32), section: Section) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("settings-page-{name}"));
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "settings").expect("the settings scene");
    build(&mut s);
    s.page.section = section;
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    frames(&mut rt, 4);
    (rt, home)
}

/// A window tall enough to hold a whole section, so that every control is on screen and pressable: the Appearance section holds 47 theme cards, and the
/// Shortcuts section a row for every command.
fn window(name: &str, section: Section) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    window_sized(name, (1280.0, if section == Section::Shortcuts { 12000.0 } else { 4500.0 }), section)
}

/// A window whose settings are `settings` and whose offer is `offer`, at `size`, on the Walkthrough section.
fn window_with(name: &str, size: (f32, f32), settings: Settings, offer: Offer) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    let (mut rt, home) = window_sized(name, size, Section::Walkthrough);
    rt.update(|s, _| {
        s.settings = settings;
        s.page.offer = offer;
        let st = s.settings.clone();
        s.page.sync_edits(&st);
    });
    frames(&mut rt, 4);
    (rt, home)
}

fn rect_by_key(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// The first element with `key` inside the row called `row`.
fn rect_in(rt: &Runtime<Rundr>, row: &str, key: &str) -> [f32; 4] {
    let inside = |path: &str| key == row || path.contains(&format!("/{row}/"));
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && inside(&e.path)).unwrap_or_else(|| panic!("no element {key:?} in {row:?}")).rect
}

fn press(rt: &mut Runtime<Rundr>, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

/// Presses the element with `key`.
fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let at = rect_by_key(rt, key);
    press(rt, at);
}

fn texts_in(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    rt.elements().iter().filter(|e| e.path.contains(&format!("/{key}/")) && e.text.is_some()).filter_map(|e| e.text.clone()).collect()
}

fn written(home: &crate::tmp::Tmp) -> Settings {
    Settings::parse(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap()
}

/// A key as the window's own handler gets it (the runtime does not wire the app's `on_key`).
fn key(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) -> bool {
    let ev = KeyEvent { key, mods };
    let mut taken = false;
    rt.update(|s, tx| taken = s.handle_key(&ev, tx, false));
    frames(rt, 2);
    taken
}

fn typed(rt: &mut Runtime<Rundr>, c: char) -> bool {
    key(rt, Key::Text(c.to_string()), Mods::default())
}

// ---- the page --------------------------------------------------------------------------------------------------------------------------

#[test]
fn every_field_of_the_settings_has_a_row_and_every_row_names_fields_that_exist() {
    let value = serde_json::to_value(Settings::default()).unwrap();
    let fields: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    let covered: Vec<&str> = registry().iter().flat_map(|e| e.fields.iter().copied()).collect();
    for field in &fields {
        assert!(covered.contains(&field.as_str()), "{field} is in the settings and no row of the page edits it");
    }
    for field in &covered {
        assert!(fields.iter().any(|f| f == field), "a row names {field}, which is no setting");
    }
}

#[test]
fn developer_is_the_last_section_and_holds_the_frame_rewind_row_and_no_other_tool_row_moved_into_it() {
    assert_eq!(Section::ALL.last(), Some(&Section::Developer));
    let keys = |section: Section| registry().into_iter().filter(|e| e.section == section).map(|e| e.key).collect::<Vec<_>>();
    assert_eq!(keys(Section::Developer), ["dev-rewind"]);
    assert!(keys(Section::Notifications).contains(&"tips") && keys(Section::Terminal).contains(&"dictation"), "tips and dictation stay where a person looks for them");
    assert_eq!(Section::locate("dev-rewind"), Some((Section::Developer, Some("dev-rewind".to_owned()))), "a link to the row opens its section");
    assert_eq!(Section::locate("developer"), Some((Section::Developer, None)));
}

#[test]
fn every_row_is_drawn_in_its_section_and_keyed_as_its_entry_says() {
    for section in Section::ALL {
        if section == Section::Shortcuts {
            continue;
        }
        let (rt, _home) = window(&format!("all-{}", section.id()), section);
        for entry in registry().into_iter().filter(|e| e.section == section && (e.shown)()) {
            assert!(has(&rt, entry.key), "{}: the row {:?} is not drawn", section.title(), entry.key);
        }
        assert!(has(&rt, "settings-title") && has(&rt, "settings-description"), "{} has a title", section.title());
    }
}

#[test]
fn the_rail_has_every_section_and_pressing_one_shows_it_and_back_to_app_closes_the_page() {
    let (mut rt, _home) = window("rail", Section::Appearance);
    for section in Section::ALL {
        assert!(has(&rt, &format!("settings-nav-{}", section.id())), "{}", section.title());
    }
    tap(&mut rt, "settings-nav-requests");
    assert_eq!(rt.state.page.section, Section::Requests);
    assert!(has(&rt, "watch-requests") && !has(&rt, "zoom"));
    tap(&mut rt, "settings-back");
    assert!(!rt.state.page.open, "Back to app returns");
    assert!(!has(&rt, "settings-page"));
}

#[test]
fn the_page_opens_from_the_command_toggles_with_it_and_escape_or_any_tab_or_space_command_returns() {
    let (mut rt, _home) = window("commands", Section::Appearance);
    rt.update(|s, _| s.page.open = false);
    frames(&mut rt, 2);
    assert!(!has(&rt, "settings-page"));
    let run = |rt: &mut Runtime<Rundr>, name: &str, args: Value| {
        rt.update(|s, tx| {
            s.run_as(name, args, true, tx);
        });
        frames(rt, 3);
    };
    run(&mut rt, "app.settings", Value::Null);
    assert!(rt.state.page.open && has(&rt, "settings-page"), "the command opens the page");
    run(&mut rt, "app.settings", Value::Null);
    assert!(!rt.state.page.open, "and again takes the person back");
    run(&mut rt, "app.settings", json!({ "section": "notifications" }));
    assert_eq!((rt.state.page.open, rt.state.page.section), (true, Section::Notifications));
    // Escape: the search first, then the page.
    tap(&mut rt, "settings-search");
    rt.paste("sound");
    frames(&mut rt, 3);
    assert!(!rt.state.page.search.text.is_empty());
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    assert!(rt.state.page.search.text.is_empty() && rt.state.page.open, "Escape clears the search and stays");
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    assert!(!rt.state.page.open, "Escape returns");
    run(&mut rt, "app.settings", Value::Null);
    run(&mut rt, "tab.select", json!({ "index": 1 }));
    assert!(!rt.state.page.open, "going to a tab leaves the page");
    run(&mut rt, "app.settings", Value::Null);
    run(&mut rt, "space.next", Value::Null);
    assert!(!rt.state.page.open, "and so does going to another space");
    run(&mut rt, "app.settings", Value::Null);
    run(&mut rt, "app.zoom_in", Value::Null);
    assert!(rt.state.page.open, "a command that is about the window itself does not");
}

/// Runs the frames of `secs` seconds with the page's reveal polled before each, as the window's `poll` does.
fn settle(rt: &mut Runtime<Rundr>, secs: f32) {
    for _ in 0..(secs * 60.0).ceil() as usize {
        rt.update(|s, tx| {
            s.poll_reveal(tx);
        });
        rt.frame(1.0 / 60.0);
    }
}

fn wash_of(rt: &Runtime<Rundr>, row: &str) -> Option<f32> {
    rt.elements().iter().find(|e| e.key.as_deref() == Some("search-reveal") && e.path.contains(&format!("/{row}-reveal/")) && !e.exiting).map(|e| e.opacity)
}

#[test]
fn a_row_opened_by_name_is_scrolled_to_lit_with_an_accent_wash_that_fades_and_leaves_no_state() {
    let (mut rt, _home) = window_sized("reveal", (1280.0, 700.0), Section::Appearance);
    assert!(wash_of(&rt, "walk-layout").is_none() && matches!(rt.state.page.lit, lit::State::Idle), "nothing is lit to begin with");
    // What the palette's "Settings: Walkthrough layout" runs.
    rt.update(|s, tx| s.run_action("app.settings:walk-layout", tx));
    settle(&mut rt, 0.1);
    assert_eq!(rt.state.page.section, Section::Changes, "its section is shown");
    // The scroll itself is the host's (it runs after the frame); `reveal_page_scrolls_to_the_row` in `app/tests/scrolls.rs` reads it back.
    assert_eq!(rt.state.page.scroll.target(), Some("walk-layout"), "the page was asked to scroll to it");
    let lit = wash_of(&rt, "walk-layout").expect("the wash is behind the row");
    assert!(lit > 0.9, "lit at once, the fade only just begun: {lit}");
    assert!(wash_of(&rt, "change-layout").is_none(), "only that row");
    // It fades over 1.8 s: part of the way, then gone, and the state with it.
    settle(&mut rt, 0.9);
    let part = wash_of(&rt, "walk-layout").expect("still fading");
    assert!(part < 0.9 && part > 0.0, "part way down at 1 s: {part}");
    settle(&mut rt, 1.6);
    assert!(wash_of(&rt, "walk-layout").is_none() && matches!(rt.state.page.lit, lit::State::Idle), "gone by 2.6 s, with nothing kept");
}

#[test]
fn a_row_asked_for_when_the_page_closes_is_not_scrolled_to_the_next_time_it_opens() {
    // The scroll was kept after the page closed, and the page opened again, for anything, scrolled to that row at its first layout.
    let (mut rt, _home) = window_sized("reveal-stale", (1280.0, 700.0), Section::Appearance);
    rt.update(|s, tx| s.run_action("app.settings:walk-layout", tx));
    assert_eq!(rt.state.page.scroll.target(), Some("walk-layout"));
    rt.update(|s, _| s.close_settings());
    assert_eq!((rt.state.page.scroll.target(), matches!(rt.state.page.lit, lit::State::Idle)), (None, true), "closing ends both");
    rt.update(|s, _| s.open_settings(None));
    assert_eq!(rt.state.page.scroll.target(), None, "opened again for nothing in particular: nothing is owed");
}

#[test]
fn enter_in_the_search_and_a_section_pressed_while_it_has_hits_open_the_row_lit() {
    let (mut rt, _home) = window("reveal-search", Section::Appearance);
    tap(&mut rt, "settings-search");
    rt.paste("whitespace");
    frames(&mut rt, 3);
    assert!(key(&mut rt, Key::Enter, Mods::default()));
    settle(&mut rt, 0.1);
    assert_eq!((rt.state.page.section, rt.state.page.search.text.as_str()), (Section::Changes, ""), "its page, the search cleared");
    assert!(wash_of(&rt, "change-hide-whitespace").is_some(), "and the row the search found is lit");
    // The rail's count of a section: pressing the section opens its first hit.
    settle(&mut rt, 2.5);
    tap(&mut rt, "settings-search");
    rt.paste("sound");
    frames(&mut rt, 3);
    tap(&mut rt, "settings-nav-notifications");
    settle(&mut rt, 0.1);
    let first = reveal::hits("sound").into_iter().find(|e| e.section == Section::Notifications).expect("a hit in Notifications").key;
    assert!(wash_of(&rt, first).is_some(), "{first} is lit");
}

#[test]
fn every_row_of_the_page_is_in_the_palette_as_settings_and_its_name_and_opens_it() {
    use crate::views::palette::{Pick, entries, visible};
    let (rt, _home) = window_sized("palette-rows", (1280.0, 700.0), Section::Appearance);
    let all = entries(&rt.state);
    for e in registry().into_iter().filter(|e| (e.shown)()) {
        let action = Pick::Action(format!("app.settings:{}", e.key));
        let found = all.iter().find(|a| a.pick == action).unwrap_or_else(|| panic!("no palette entry opens {}", e.key));
        assert!(found.title.starts_with(&format!("Settings: {}", e.title)) && found.kind == "Setting", "{}", found.title);
    }
    assert!(visible(&all, "", &[]).iter().all(|r| all[r.entry].kind != "Setting"), "an empty palette lists commands, not forty rows of the page");
    let typed = visible(&all, "wrap long lines", &[]);
    let titles: Vec<&str> = typed.iter().filter(|r| r.group == "Settings").map(|r| all[r.entry].title.as_str()).collect();
    assert!(titles.contains(&"Settings: Wrap long lines (Changes)") && titles.contains(&"Settings: Wrap long lines (Files)"), "typing a row's name finds it, the two of one name by their section: {titles:?}");
}

/// The rows the tools and the Changes view's snapshots and rich blocks added (Developer › Frame rewind, Notifications › Tips, Terminal › Dictation, Changes › snapshots,
/// Walkthrough › rich blocks) are in the palette like every other, and typing a row's name finds it and runs `app.settings:<row>`, which opens its section at the row.
#[test]
fn the_rows_the_tools_and_the_snapshots_and_rich_blocks_added_are_found_in_the_palette_by_their_names() {
    use crate::views::palette::{Pick, entries, visible};
    let (mut rt, _home) = window_sized("palette-added-rows", (1280.0, 700.0), Section::Appearance);
    let all = entries(&rt.state);
    let rows = [("dev-rewind", Section::Developer), ("tips", Section::Notifications), ("dictation", Section::Terminal), ("change-snapshots", Section::Changes), ("walk-rich-blocks", Section::Walkthrough)];
    for (key, section) in rows {
        let entry = registry().into_iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no row {key}"));
        assert_eq!(entry.section, section, "{key}");
        let action = Pick::Action(format!("app.settings:{key}"));
        let found = all.iter().find(|a| a.pick == action).unwrap_or_else(|| panic!("no palette entry opens {key}"));
        assert!(found.title.starts_with(&format!("Settings: {}", entry.title)) && found.kind == "Setting", "{}", found.title);
        let typed = visible(&all, entry.title, &[]);
        assert!(typed.iter().any(|r| r.group == "Settings" && all[r.entry].pick == action), "typing {:?} lists the row: {:?}", entry.title, typed.iter().map(|r| all[r.entry].title.as_str()).collect::<Vec<_>>());
        rt.update(|s, tx| {
            s.run("app.settings", serde_json::json!({ "section": key }), tx);
        });
        frames(&mut rt, 4);
        assert_eq!(rt.state.page.section, section, "{key}: the command opens its section");
        assert!(has(&rt, key), "{key}: and the row is drawn");
    }
}

#[test]
fn the_sidebar_is_its_rail_while_the_page_is_open_and_the_page_fills_what_is_left() {
    let (rt, _home) = window_sized("width", (1000.0, 700.0), Section::Appearance);
    assert!(rt.state.rail());
    let page = rect_by_key(&rt, "settings-page");
    let rail = rect_by_key(&rt, "settings-rail");
    assert!(page[0] >= crate::state::RAIL_WIDTH - 1.0, "the page starts right of the sidebar's rail: {page:?}");
    assert!(page[0] + page[2] <= 1000.0 + 0.5);
    assert!((199.0..=241.0).contains(&rail[2]), "{rail:?}");
}

#[test]
fn a_search_finds_rows_across_sections_by_their_words_and_shows_each_with_its_card() {
    let (mut rt, _home) = window("search", Section::Appearance);
    tap(&mut rt, "settings-search");
    rt.paste("watch");
    frames(&mut rt, 3);
    assert!(has(&rt, "watch-requests"), "a row of another section is found");
    assert!(!has(&rt, "zoom") && !has(&rt, "sounds"));
    // The settings.json name finds the row too, and the rail counts the hits.
    rt.update(|s, _| s.page.search = rune::TextEdit::new("allow_posting"));
    frames(&mut rt, 3);
    assert!(has(&rt, "allow-posting"));
    assert!(has(&rt, "settings-nav-requests-count"), "the section that has the hit says how many");
    // Words that are in no row, and a shortcut's title.
    rt.update(|s, _| s.page.search = rune::TextEdit::new("zzzzqq"));
    frames(&mut rt, 3);
    assert!(has(&rt, "settings-none"));
    rt.update(|s, _| s.page.search = rune::TextEdit::new("split right"));
    frames(&mut rt, 3);
    assert!(rt.elements().iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("result-shortcut-pane.split"))), "a command is found by its title");
}

// ---- rows that moved from the Settings page --------------------------------------------------------------------------------------

/// The first element with `key` inside the change style's row (the other controls have segments of the same names).
fn style_rect(rt: &Runtime<Rundr>, key: &str) -> [f32; 4] {
    let inside = |path: &str| key == "change-style" || key == "change-style-words" || path.contains("/change-style/");
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && inside(&e.path)).unwrap_or_else(|| panic!("no element {key:?}")).rect
}

#[test]
fn the_change_style_is_a_segmented_control_of_three_that_fits_its_row_and_shows_the_current_style() {
    let (mut rt, _home) = window("fits", Section::Changes);
    rt.update(|s, _| s.settings.change_style = ChangeStyle::Fill);
    frames(&mut rt, 3);
    let row = style_rect(&rt, "change-style");
    let group = rt.elements().iter().find(|e| e.role == "radiogroup" && e.path.contains("/change-style/")).expect("the segmented control").rect;
    assert!(group[0] + group[2] <= row[0] + row[2] + 0.5, "the control ends inside its row: {group:?} in {row:?}");
    let words = style_rect(&rt, "change-style-words");
    assert!(words[0] + words[2] <= group[0], "and the words before it never run under it: {words:?} {group:?}");
    let labels: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/change-style/") && e.path.contains("/segment")).filter_map(|e| e.text.clone()).collect();
    assert_eq!(labels, ["Fill", "Bars", "Classic"]);
    let (indicator, first) = (style_rect(&rt, "indicator"), style_rect(&rt, "segment0"));
    assert!(indicator.iter().zip(first).all(|(a, b)| (a - b).abs() < 0.5 || a.is_nan()), "{indicator:?} {first:?}");
}

#[test]
fn pressing_a_segment_sets_the_change_style_and_writes_it_to_settings_json_where_the_rows_read_it() {
    let (mut rt, home) = window("press", Section::Changes);
    rt.update(|s, _| s.settings.change_style = ChangeStyle::Fill);
    frames(&mut rt, 3);
    for (key, want, word) in [("segment1", ChangeStyle::Bars, "bars"), ("segment2", ChangeStyle::Classic, "classic"), ("segment0", ChangeStyle::Fill, "fill")] {
        let r = style_rect(&rt, key);
        press(&mut rt, r);
        assert_eq!(rt.state.settings.change_style, want);
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(text.contains(&format!(r#""change_style": "{word}""#)), "{text}");
        assert_eq!(Settings::parse(&text).unwrap().change_style, want, "what the next start reads");
    }
}

#[test]
fn the_changes_view_is_two_picture_cards_that_fit_its_row_and_set_changes_ui_and_write_it() {
    let (mut rt, home) = window("changes-ui", Section::Appearance);
    assert_eq!(rt.state.settings.changes_ui, settings::ChangesUi::Classic, "classic unless it is chosen");
    let row = rect_in(&rt, "changes-ui", "changes-ui");
    let group = rt.elements().iter().find(|e| e.role == "radiogroup" && e.path.contains("/changes-ui/")).expect("the group of cards").rect;
    assert!(group[0] + group[2] <= row[0] + row[2] + 0.5, "the cards end inside their row: {group:?} in {row:?}");
    let words = rect_in(&rt, "changes-ui", "changes-ui-words");
    assert!(words[0] + words[2] <= group[0], "and the words before them never run under them: {words:?} {group:?}");
    // OpenCode's cards (`mode_card.rs`): 120 wide, 78 tall, 10 apart.
    let (first, second) = (rect_in(&rt, "changes-ui", "changes-ui-card-0"), rect_in(&rt, "changes-ui", "changes-ui-card-1"));
    assert_eq!((first[2], first[3], second[2], second[3]), (120.0, 78.0, 120.0, 78.0), "{first:?} {second:?}");
    assert_eq!(second[0] - (first[0] + first[2]), 10.0, "the cards are 10 apart");
    let radios: Vec<(String, bool)> = rt.elements().iter().filter(|e| e.role == "radio" && e.path.contains("/changes-ui/")).map(|e| (e.label.clone().unwrap_or_default(), e.item_selected)).collect();
    assert_eq!(radios, [("Classic".to_owned(), true), ("Next (preview)".to_owned(), false)], "one radio is the chosen one");
    assert_eq!(texts_in(&rt, "changes-ui-words")[0], "Changes view");
    for (n, want, word) in [(1, settings::ChangesUi::Next, "next"), (0, settings::ChangesUi::Classic, "classic")] {
        let r = rect_in(&rt, "changes-ui", &format!("changes-ui-card-{n}"));
        press(&mut rt, r);
        assert_eq!(rt.state.settings.changes_ui, want);
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert!(text.contains(&format!(r#""changes_ui": "{word}""#)), "{text}");
        let checks = rt.elements().iter().filter(|e| e.key.as_deref() == Some("check") && e.path.contains("/changes-ui/") && !e.exiting).count();
        assert_eq!(checks, 1, "the chosen card has the check, and only it");
    }
}

#[test]
fn the_layout_choices_are_picture_cards_too_and_write_their_settings() {
    let (mut rt, home) = window("change-layout", Section::Changes);
    type Chosen = fn(&settings::Settings) -> bool;
    let rows: [(&str, Chosen); 2] = [("change-layout", |s| s.change_layout == settings::ChangeLayout::Split), ("walk-layout", |s| s.walk_layout == settings::WalkLayout::Play)];
    for (key, chosen) in rows {
        let cards: Vec<[f32; 4]> = (0..2).map(|i| rect_in(&rt, key, &format!("{key}-card-{i}"))).collect();
        assert!(cards.iter().all(|c| c[2] == 120.0 && c[3] == 78.0), "{key}: {cards:?}");
        let before = chosen(&rt.state.settings);
        // A press on the card that is not the chosen one chooses it.
        press(&mut rt, cards[usize::from(!before)]);
        assert_eq!(chosen(&rt.state.settings), !before, "{key}: a press on the other card chooses it");
    }
    let on_disk = written(&home);
    assert_eq!((on_disk.change_layout, on_disk.walk_layout), (rt.state.settings.change_layout, rt.state.settings.walk_layout), "what the next start reads");
}

#[test]
fn the_watch_switch_is_on_by_default_fits_its_row_and_pressing_it_writes_settings_json_and_back_again() {
    let (mut rt, home) = window_sized("watch", (1000.0, 1100.0), Section::Requests);
    rt.update(|s, _| s.settings.watch_requests = true);
    frames(&mut rt, 3);
    let row = rect_in(&rt, "watch-requests", "watch-requests");
    let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/watch-requests/")).expect("the switch").clone();
    assert!(switch.rect[0] + switch.rect[2] <= row[0] + row[2] + 0.5, "the switch ends inside its row: {:?} in {row:?}", switch.rect);
    let words = texts_in(&rt, "watch-requests-words");
    assert_eq!(words[0], "Watch requests");
    let widest = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/watch-requests-words/")).map(|e| e.rect[0] + e.rect[2]).fold(0.0, f32::max);
    assert!(widest <= switch.rect[0], "the words end before the switch: {widest} {:?}", switch.rect);
    for want in [false, true] {
        let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/watch-requests/")).expect("the switch").rect;
        press(&mut rt, switch);
        assert_eq!(rt.state.settings.watch_requests, want);
        assert_eq!(written(&home).watch_requests, want, "what the next start reads");
    }
}

#[test]
fn allow_posting_and_the_other_switches_start_where_the_defaults_put_them_and_write_what_is_pressed() {
    let (mut rt, home) = window("posting", Section::Requests);
    rt.update(|s, _| s.settings.allow_posting = false);
    frames(&mut rt, 3);
    let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/allow-posting/")).expect("the switch").rect;
    press(&mut rt, switch);
    assert!(written(&home).allow_posting);
    let (mut rt, home) = window("icons", Section::Appearance);
    let switch = rt.elements().iter().find(|e| e.role == "switch" && e.path.contains("/coloured-file-icons/")).expect("the switch").rect;
    press(&mut rt, switch);
    assert!(!written(&home).coloured_file_icons);
}

// ---- the model rows --------------------------------------------------------------------------------------------------------------------

fn entry(id: &str, kind: ProviderKind, models: &[(&str, &str)]) -> ProviderEntry {
    ProviderEntry {
        id: id.to_owned(),
        kind,
        problem: None,
        tools_off: None,
        models: models.iter().map(|(name, shown)| Model { id: format!("{id}/{name}"), name: (*shown).to_owned(), default: false }).collect(),
    }
}

/// What omp offers in these tests (`models::fixture`) with claude as given.
fn offered(claude: Result<(), ModelCliError>) -> Offer {
    let Offer::Ready(mut found) = models::fixture() else { unreachable!() };
    found.claude = ClaudeState { on_path: claude.is_ok(), ready: claude };
    Offer::Ready(found)
}

fn omp_missing() -> Offer {
    use rundr_explain::generator::catalogue::Catalogue;
    let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
    Offer::Ready(Box::new(Catalogue { omp: Err(error), claude: ClaudeState { on_path: true, ready: Ok(()) } }))
}

fn omp_pick(model: &str) -> Settings {
    Settings { explain_cli: settings::ExplainCli::Omp, explain_model: model.to_owned(), ..Default::default() }
}

#[test]
fn every_row_of_the_walkthrough_model_group_fits_at_the_narrowest_window_for_every_pick_and_state() {
    let claude = Settings { explain_cli: settings::ExplainCli::Claude, explain_model: "sonnet".into(), ..Default::default() };
    let by_hand = Settings { explain_cli: settings::ExplainCli::Omp, ..Default::default() };
    for size in [(720.0, 1700.0), (900.0, 1700.0), (1280.0, 1700.0)] {
        for (what, settings, control) in [
            ("auto", Settings::default(), None),
            ("omp", omp_pick("anthropic/claude-sonnet-5-5"), Some("explain-model-chooser")),
            ("a stored model that is gone", omp_pick("anthropic/a-model-with-a-rather-long-name-that-omp-no-longer-lists"), Some("explain-model-chooser")),
            ("claude", claude.clone(), Some("explain-model-input")),
            ("omp by hand", by_hand.clone(), Some("explain-model-input")),
        ] {
            let (rt, _home) = window_with("fits-rows", size, settings, offered(Ok(())));
            let mut rows = vec![("explain-provider", "explain-provider-words", "explain-provider-chooser")];
            rows.extend(control.map(|c| ("explain-model", "explain-model-words", c)));
            if what != "claude" {
                rows.push(("explain-env", "explain-env-words", "explain-env-input"));
            }
            for (row, words, control) in rows {
                let (r, w, c) = (rect_in(&rt, row, row), rect_in(&rt, row, words), rect_in(&rt, row, control));
                assert!(c[0] + c[2] <= r[0] + r[2] + 0.5, "{what} at {size:?}, {row}: the control ends inside its row: {c:?} in {r:?}");
                assert!(w[0] + w[2] <= c[0] + 0.5, "{what} at {size:?}, {row}: the words end before the control: {w:?} {c:?}");
                assert!(r[0] + r[2] <= size.0, "{what} at {size:?}, {row}: the row is inside the window: {r:?}");
            }
        }
        // The rows under them: reading, and omp that cannot be used (the reason is the whole of its text).
        for (what, offer, row) in [("reading", Offer::Loading, "explain-status"), ("omp missing", omp_missing(), "explain-error")] {
            let (rt, _home) = window_with("fits-state", size, Settings::default(), offer);
            let r = rect_by_key(&rt, row);
            assert!(r[0] + r[2] <= size.0 && r[2] > 100.0, "{what} at {size:?}: {r:?}");
            for e in rt.elements().iter().filter(|e| e.path.contains(&format!("/{row}/")) && e.text.is_some()) {
                assert!(e.rect[0] + e.rect[2] <= r[0] + r[2] + 0.5, "{what} at {size:?}: {:?} ends inside the row {r:?}", e.text);
            }
        }
    }
}

/// The rows of an open chooser whose list rows are keyed `<prefix><id>`: the ids, top to bottom, and the row's rect.
fn options_of(rt: &Runtime<Rundr>, prefix: &str) -> Vec<(String, [f32; 4])> {
    let mut found: Vec<(String, [f32; 4])> = rt.elements().iter().filter_map(|e| e.key.as_deref().and_then(|k| k.strip_prefix(prefix)).map(|id| (id.to_owned(), e.rect))).collect();
    found.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// Presses the `n`th row, top to bottom, of the open chooser whose rows are keyed `prefix` and an id.
fn tap_option(rt: &mut Runtime<Rundr>, prefix: &str, n: usize) {
    let at = options_of(rt, prefix)[n].1;
    press(rt, at);
}

#[test]
fn the_provider_chooser_lists_auto_every_omp_provider_and_claude_code_and_never_lets_a_provider_without_a_login_be_chosen() {
    let (mut rt, home) = window_with("providers", (1280.0, 1500.0), Settings::default(), offered(Ok(())));
    let before = std::fs::read_to_string(home.join("settings.json")).ok();
    tap(&mut rt, "explain-provider-box-value-trigger");
    let listed = options_of(&rt, "explain-provider-box-option-");
    assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "p:anthropic", "p:xai-oauth", "p:openai", "claude-code"]);
    let said = texts_in(&rt, "explain-provider-box-option-p:xai-oauth");
    assert!(said.iter().any(|t| t == "xai-oauth") && said.iter().any(|t| t == "not logged in"), "{said:?}");
    assert!(!texts_in(&rt, "explain-provider-box-option-p:anthropic").iter().any(|t| t == "not logged in"));
    // It cannot be chosen: pressing it changes nothing and writes nothing.
    let xai = listed[2].1;
    press(&mut rt, xai);
    assert_eq!(rt.state.settings.explain_cli, settings::ExplainCli::Auto);
    assert_eq!(std::fs::read_to_string(home.join("settings.json")).ok(), before, "nothing was written");
    // A provider that has a login: omp, and the model is the user's own default when it is on that provider, else the provider's first.
    if options_of(&rt, "explain-provider-box-option-").is_empty() {
        tap(&mut rt, "explain-provider-box-value-trigger");
    }
    let anthropic = options_of(&rt, "explain-provider-box-option-")[1].1;
    press(&mut rt, anthropic);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Omp, "anthropic/claude-sonnet-5-5"));
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains(r#""explain_cli": "omp""#) && file.contains(r#""explain_model": "anthropic/claude-sonnet-5-5""#), "{file}");
    assert_eq!(written(&home), rt.state.settings, "what the next start reads");
    assert!(texts_in(&rt, "explain-provider-chooser").iter().any(|t| t == "anthropic"), "the chooser shows the provider");
    tap(&mut rt, "explain-provider-box-value-trigger");
    let openai = options_of(&rt, "explain-provider-box-option-")[3].1;
    press(&mut rt, openai);
    assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5", "the first model omp lists for it");
    // Claude Code: the cli changes, the alias is empty, and the field for it is there.
    tap(&mut rt, "explain-provider-box-value-trigger");
    let claude = options_of(&rt, "explain-provider-box-option-")[4].1;
    press(&mut rt, claude);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Claude, ""));
    let field = rect_in(&rt, "explain-model", "explain-model-input");
    press(&mut rt, field);
    rt.paste(" sonnet ");
    frames(&mut rt, 3);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Claude, "sonnet"));
    assert_eq!(written(&home), rt.state.settings);
    // Auto again: the two keys are `auto` and nothing.
    tap(&mut rt, "explain-provider-box-value-trigger");
    let auto = options_of(&rt, "explain-provider-box-option-")[0].1;
    press(&mut rt, auto);
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains(r#""explain_cli": "auto""#) && file.contains(r#""explain_model": """#), "{file}");
}

#[test]
fn the_model_chooser_searches_the_providers_models_resolves_provider_default_and_writes_the_model() {
    let (mut rt, home) = window_with("models", (1280.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    let listed = options_of(&rt, "explain-model-box-option-");
    assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["provider-default", "anthropic/claude-opus-5-5", "anthropic/claude-sonnet-5-5"], "provider default first, then omp's own list");
    let default = texts_in(&rt, "explain-model-box-option-provider-default");
    assert!(default.iter().any(|t| t == "Provider default") && default.iter().any(|t| t == "Claude Sonnet 5.5"), "it says what it is now: {default:?}");
    rt.paste("sonn");
    frames(&mut rt, 3);
    assert_eq!(options_of(&rt, "explain-model-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["provider-default", "anthropic/claude-sonnet-5-5"], "the search matches the name and the id");
    tap_option(&mut rt, "explain-model-box-option-", 1);
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
    assert_eq!(written(&home).explain_model, "anthropic/claude-sonnet-5-5");
    // Provider default writes the model it is now (the user's default is on this provider), not a word the file would have to resolve later.
    let (mut rt, home) = window_with("models-default", (1280.0, 1500.0), omp_pick("anthropic/claude-opus-5-5"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    tap_option(&mut rt, "explain-model-box-option-", 0);
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
    assert_eq!(written(&home), rt.state.settings);
    // On a provider the default is not on, it is the first model omp lists.
    let (mut rt, _home) = window_with("models-first", (1280.0, 1500.0), omp_pick("openai/gpt-5.5-mini"), offered(Ok(())));
    tap(&mut rt, "explain-model-box-value-trigger");
    let default = texts_in(&rt, "explain-model-box-option-provider-default");
    assert!(default.iter().any(|t| t == "GPT 5.5"), "{default:?}");
    tap_option(&mut rt, "explain-model-box-option-", 0);
    assert_eq!(rt.state.settings.explain_model, "openai/gpt-5.5");
}

#[test]
fn a_custom_provider_is_listed_as_one_from_your_omp_configuration_can_be_chosen_and_is_never_called_unavailable() {
    let Offer::Ready(mut found) = offered(Ok(())) else { unreachable!() };
    found.omp.as_mut().expect("omp").providers.insert(1, entry("fakecorp", ProviderKind::Custom, &[("claude-fake-9", "Fake 9"), ("claude-fake-10", "Fake 10")]));
    let (mut rt, home) = window_with("custom-provider", (1280.0, 1500.0), Settings::default(), Offer::Ready(found));
    tap(&mut rt, "explain-provider-box-value-trigger");
    let listed = options_of(&rt, "explain-provider-box-option-");
    assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "p:anthropic", "p:fakecorp", "p:xai-oauth", "p:openai", "claude-code"]);
    let said = texts_in(&rt, "explain-provider-box-option-p:fakecorp");
    assert!(said.iter().any(|t| t == "custom provider from your omp configuration"), "{said:?}");
    assert!(!said.iter().any(|t| t == "not logged in"), "{said:?}");
    press(&mut rt, listed[2].1);
    assert_eq!((rt.state.settings.explain_cli, rt.state.settings.explain_model.as_str()), (settings::ExplainCli::Omp, "fakecorp/claude-fake-9"));
    assert_eq!(written(&home), rt.state.settings);
    assert!(texts_in(&rt, "explain-unavailable").is_empty(), "a custom provider's saved model is not unavailable: {:?}", texts_in(&rt, "explain-unavailable"));
    // The built-in provider with no login is still the one that cannot be chosen.
    tap(&mut rt, "explain-provider-box-value-trigger");
    let before = std::fs::read_to_string(home.join("settings.json")).unwrap();
    let blocked = options_of(&rt, "explain-provider-box-option-")[3].1;
    press(&mut rt, blocked);
    assert_eq!(std::fs::read_to_string(home.join("settings.json")).unwrap(), before);
}

#[test]
fn the_environment_row_writes_exact_names_to_explain_env_and_is_not_there_for_claude_code() {
    let (mut rt, home) = window_with("explain-env", (1280.0, 1500.0), Settings::default(), offered(Ok(())));
    assert!(texts_in(&rt, "explain-env-words").iter().any(|t| t == "Environment for custom providers"), "{:?}", texts_in(&rt, "explain-env-words"));
    let field = rect_in(&rt, "explain-env", "explain-env-input");
    press(&mut rt, field);
    rt.paste("MY_VAR, AZURE_CONFIG_DIR HOME not-a-name MY_VAR PI_X");
    frames(&mut rt, 3);
    let want = vec!["MY_VAR".to_owned(), "AZURE_CONFIG_DIR".to_owned()];
    assert_eq!(rt.state.settings.explain_env, want, "exact names only, once each, none of HOME or omp's own");
    assert_eq!(written(&home).explain_env, want);
    let file = std::fs::read_to_string(home.join("settings.json")).unwrap();
    assert!(file.contains("\"explain_env\": [") && file.contains("\"MY_VAR\""), "{file}");
    // An old settings.json (no key) reads as no names; a hand edit is cleaned the same way.
    assert!(Settings::parse(r#"{"explain_cli": "auto"}"#).unwrap().explain_env.is_empty());
    assert_eq!(Settings::parse(r#"{"explain_env": [" A ", "A", "B-C", "OMP_PROFILE", "D_1"]}"#).unwrap().explain_env, ["A", "D_1"]);
    // Claude Code runs no custom provider: the row is not there.
    let claude = Settings { explain_cli: settings::ExplainCli::Claude, explain_model: "sonnet".into(), ..Default::default() };
    let (mut rt, _home) = window_with("explain-env-claude", (1280.0, 1500.0), claude, offered(Ok(())));
    frames(&mut rt, 90);
    let leftover: Vec<String> = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.contains("explain-env"))).map(|e| format!("{:?} {}", e.key, e.path)).collect();
    assert!(leftover.is_empty(), "{leftover:?}");
}

#[test]
fn a_saved_model_that_omp_no_longer_offers_is_shown_as_unavailable_with_why_and_is_never_replaced() {
    let cases = [
        ("a model that is gone", "anthropic/claude-gone", "anthropic/claude-gone (unavailable)", "omp does not list it for anthropic"),
        ("a provider without a login", "xai-oauth/grok-4.7", "Grok 4.7", "no OAuth login for xai-oauth (run `omp login xai-oauth`)"),
        ("a provider that went away", "ghost/x-1", "ghost/x-1 (unavailable)", "omp does not list the provider ghost"),
    ];
    for (what, saved, shown, why) in cases {
        let (mut rt, home) = window_with("unavailable", (1280.0, 1500.0), omp_pick(saved), offered(Ok(())));
        let before = std::fs::read_to_string(home.join("settings.json")).ok();
        let warning = texts_in(&rt, "explain-unavailable").join(" ");
        assert!(warning.contains(&format!("The saved model {saved} is unavailable")) && warning.contains(why) && warning.contains("kept as it is until you choose another"), "{what}: {warning}");
        assert!(texts_in(&rt, "explain-model-chooser").iter().any(|t| t == shown) || texts_in(&rt, "explain-model").iter().any(|t| t == shown), "{what}: the chooser shows {shown:?}: {:?}", texts_in(&rt, "explain-model"));
        // Reading it again (the page opened again) changes nothing it holds.
        rt.update(|s, _| s.page.offer = offered(Ok(())));
        frames(&mut rt, 4);
        assert_eq!(rt.state.settings.explain_model, saved, "{what}: never silently replaced");
        assert_eq!(std::fs::read_to_string(home.join("settings.json")).ok(), before, "{what}: nothing was written");
    }
    // Where omp cannot be used at all the saved model cannot be checked, and stays.
    let (rt, _home) = window_with("unavailable-omp", (1280.0, 1500.0), omp_pick("anthropic/claude-sonnet-5-5"), omp_missing());
    let warning = texts_in(&rt, "explain-unavailable").join(" ");
    assert!(warning.contains("cannot be checked") && warning.contains("kept as it is"), "{warning}");
    assert_eq!(rt.state.settings.explain_model, "anthropic/claude-sonnet-5-5");
}

#[test]
fn a_spinner_row_says_the_list_is_being_read_and_an_error_row_has_the_reason_in_full_and_a_retry_that_reads_again() {
    let (rt, _home) = window_with("reading", (1280.0, 1500.0), Settings::default(), Offer::Loading);
    assert!(texts_in(&rt, "explain-status").iter().any(|t| t.contains("Reading omp\u{2019}s providers and logins")));
    assert!(rt.elements().iter().any(|e| e.path.contains("/explain-status/") && e.role == "progressbar"), "a spinner");
    let (mut rt, _home) = window_with("missing", (1280.0, 1500.0), Settings::default(), omp_missing());
    let error = ModelCliError::of(Cli::Omp, Reason::NotFound, "`omp` is not on PATH (its 3 folders were searched)");
    let shown = texts_in(&rt, "explain-error");
    assert!(shown.iter().any(|t| t == &error.explain()), "the reason, whole: {shown:?}");
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("explain-error-text") && e.role == "text"));
    // Auto and Claude Code stay choosable while omp is out.
    tap(&mut rt, "explain-provider-box-value-trigger");
    assert_eq!(options_of(&rt, "explain-provider-box-option-").iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["auto", "claude-code"]);
    tap_option(&mut rt, "explain-provider-box-option-", 1);
    assert_eq!(rt.state.settings.explain_cli, settings::ExplainCli::Claude);
    // Retry reads again; an answer for an older read is dropped, the one waited for is taken.
    let before = rt.state.page.offer_id;
    tap(&mut rt, "explain-retry");
    assert!(matches!(rt.state.page.offer, Offer::Loading) && rt.state.page.offer_id == before + 1, "the rows go back to the spinner until the answer lands");
    assert!(has(&rt, "explain-status"));
    rt.update(|s, _| s.offer_found(before, offered(Ok(()))));
    assert!(matches!(rt.state.page.offer, Offer::Loading), "an answer for an older read is dropped");
    rt.update(|s, _| s.offer_found(before + 1, offered(Ok(()))));
    assert!(matches!(rt.state.page.offer, Offer::Ready(_)), "the one waited for is taken");
}

#[test]
fn claude_code_says_why_it_cannot_be_used_in_the_chooser_and_a_hand_edited_omp_file_with_no_model_is_kept() {
    let signed_out = ModelCliError::of(Cli::Claude, Reason::NotSubscription, "claude is not logged in");
    let (mut rt, _home) = window_with("claude-detail", (1280.0, 1500.0), Settings::default(), offered(Err(signed_out)));
    tap(&mut rt, "explain-provider-box-value-trigger");
    assert!(texts_in(&rt, "explain-provider-box-option-claude-code").iter().any(|t| t == "not signed in with a subscription"));
    let (mut rt, home) = window_with("by-hand", (1280.0, 1500.0), Settings { explain_cli: settings::ExplainCli::Omp, ..Default::default() }, offered(Ok(())));
    assert!(texts_in(&rt, "explain-provider-chooser").iter().any(|t| t == "omp, your default model"), "{:?}", texts_in(&rt, "explain-provider-chooser"));
    assert!(texts_in(&rt, "explain-model-words").iter().any(|t| t == "Model") && texts_in(&rt, "explain-model").iter().any(|t| t == "Your omp default"));
    frames(&mut rt, 3);
    assert!(!home.join("settings.json").exists() || written(&home).explain_model.is_empty(), "it is shown, not rewritten");
}

#[test]
fn opening_the_page_at_the_walkthrough_model_group_scrolls_to_it() {
    let (mut rt, _home) = window_sized("scroll", (1000.0, 420.0), Section::Appearance);
    rt.update(|s, _| {
        s.open_settings(Some(models::SECTION));
        s.page.offer = offered(Ok(()));
    });
    frames(&mut rt, 120);
    assert_eq!(rt.state.page.section, Section::Walkthrough);
    let top = rect_by_key(&rt, models::SECTION)[1];
    assert!((40.0..380.0).contains(&top), "the group is in view, with room under it: {top}");
    // Opening at a row by its key: the section it is in.
    assert_eq!(Section::locate("accent").map(|(s, _)| s), Some(Section::Appearance));
    assert_eq!(Section::locate("shortcuts"), Some((Section::Shortcuts, None)));
    assert!(Section::locate("nonsense").is_none());
}

// ---- the instructions and the narration -----------------------------------------------------------------------------------------------

#[test]
fn the_instructions_row_has_the_field_its_counter_and_one_line_of_help_and_every_part_fits_the_window_at_every_width() {
    for size in [(720.0, 2000.0), (900.0, 2000.0), (1280.0, 2000.0)] {
        let (rt, _home) = window_sized("instructions-fit", size, Section::Walkthrough);
        let row = rect_by_key(&rt, "explain-instructions-row");
        for key in ["explain-instructions-row-words", walkthrough::INPUT, "explain-instructions-count"] {
            let r = rect_by_key(&rt, key);
            assert!(r[0] >= row[0] - 0.5 && r[0] + r[2] <= row[0] + row[2] + 0.5, "{key} at {size:?} ends inside its row: {r:?} in {row:?}");
        }
        assert!(row[0] + row[2] <= size.0, "the row is inside the window at {size:?}");
        let about = texts_in(&rt, "explain-instructions-row-words").join(" ");
        assert!(about.contains("Emphasis and ordering only") && about.contains("not the layout or which files are covered") && about.contains("A repository can override them"), "{about}");
        let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
        assert_eq!(count.split(' ').nth(1), Some("of"), "{count}");
    }
}

#[test]
fn typing_instructions_writes_the_sanitised_text_to_settings_json_and_the_counter_says_how_much_is_used() {
    let (mut rt, home) = window("typing", Section::Walkthrough);
    rt.update(|s, _| {
        s.page.instructions = rune::TextEdit::new("start with the behaviour changes");
        s.settings.explain_instructions = s.page.instructions.text.clone();
        s.settings_changed();
    });
    frames(&mut rt, 3);
    assert_eq!(written(&home).explain_instructions, "start with the behaviour changes");
    let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
    assert_eq!(count, "32 of 2000");
}

#[test]
fn the_instructions_field_is_cut_at_the_cap_and_what_is_saved_is_cut_the_same() {
    let max = rundr_explain::instructions::MAX_CHARS;
    let (mut rt, home) = window("cap", Section::Walkthrough);
    rt.update(|s, _| {
        s.page.instructions = rune::TextEdit::new("x".repeat(max + 37));
        walkthrough::cap_instructions(s);
        s.settings.explain_instructions = s.page.instructions.text.clone();
        s.settings_changed();
    });
    frames(&mut rt, 3);
    assert_eq!(rt.state.page.instructions.text.chars().count(), max);
    assert_eq!(written(&home).explain_instructions.chars().count(), max);
    let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
    assert_eq!(count, "2000 of 2000");
}

#[test]
fn a_hand_edit_of_the_file_fills_the_fields_when_the_app_reads_it() {
    let (mut rt, home) = window("hand-edit", Section::Walkthrough);
    std::fs::write(home.join("settings.json"), r#"{ "explain_instructions": "  put the tests in the rest  ", "font": "Menlo" }"#).unwrap();
    rt.update(|s, _| s.reload_settings());
    frames(&mut rt, 3);
    assert_eq!(rt.state.page.instructions.text, "put the tests in the rest");
    assert_eq!(rt.state.settings.explain_instructions, "put the tests in the rest");
    assert_eq!(rt.state.page.font.text, "Menlo");
}

#[test]
fn the_kind_rules_row_reads_and_writes_one_rule_a_line() {
    let rules = changes::rules_from_text("legacy/ docs\n*.snap generated\nnot a rule\n\nvendor/ nonsense");
    assert_eq!(rules.iter().map(|r| (r.glob.as_str(), r.kind.word())).collect::<Vec<_>>(), [("legacy/", "docs"), ("*.snap", "generated")]);
    assert_eq!(changes::rules_text(&rules), "legacy/ docs\n*.snap generated");
    let (mut rt, home) = window("kinds", Section::Changes);
    rt.update(|s, _| {
        s.page.kinds = rune::TextEdit::new("docs-site/ docs");
        s.settings.change_kinds = changes::rules_from_text(&s.page.kinds.text);
        s.settings_changed();
    });
    assert_eq!(written(&home).change_kinds.len(), 1);
    assert!(has(&rt, "change-kinds-input"));
}

// ---- appearance ------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_theme_row_shows_all_forty_seven_themes_as_cards_searches_them_and_pressing_one_saves_it() {
    let (mut rt, home) = window("themes", Section::Appearance);
    let ids: Vec<String> = crate::theme::swatches().iter().map(|t| t.id.clone()).collect();
    assert_eq!(ids.len(), 47);
    for id in &ids {
        assert!(has(&rt, &format!("theme-{id}")), "{id} has a card");
    }
    let current = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("theme-")) && e.path.ends_with(&format!("/theme-{}", rt.state.settings.color_theme))).count();
    assert!(current >= 1);
    // The search narrows the cards by every word of a name or an id.
    tap(&mut rt, "theme-search");
    rt.paste("catppuccin");
    frames(&mut rt, 3);
    let cards = rt.elements().iter().filter(|e| e.role == "button" && e.key.as_deref().is_some_and(|k| ids.iter().any(|i| format!("theme-{i}") == k))).count();
    assert!((3..=4).contains(&cards), "{cards}");
    rt.update(|s, _| s.page.theme_search = rune::TextEdit::new("zzzzqq"));
    frames(&mut rt, 3);
    assert!(has(&rt, "theme-none") && !has(&rt, "theme-nord"));
    rt.update(|s, _| s.page.theme_search = rune::TextEdit::new("nord"));
    frames(&mut rt, 3);
    tap(&mut rt, "theme-nord");
    assert_eq!(rt.state.settings.color_theme, "nord");
    assert_eq!(written(&home).color_theme, "nord", "what the next start reads");
    assert_eq!(crate::theme::saved_color_theme(), "nord", "the theme in force is the one the card saved (it is this window's own: the theme is kept per thread)");
    assert_eq!(crate::theme::color_theme(), "nord");
}

#[test]
fn the_appearance_control_next_to_the_themes_is_system_light_or_dark_and_is_written() {
    let (mut rt, home) = window("scheme", Section::Appearance);
    let labels: Vec<String> = rt.elements().iter().filter(|e| e.role == "text" && e.path.contains("/appearance/") && e.path.contains("/segment")).filter_map(|e| e.text.clone()).collect();
    assert_eq!(labels, ["System", "Light", "Dark"]);
    let r = rect_in(&rt, "appearance", "segment1");
    press(&mut rt, r);
    assert_eq!(rt.state.settings.theme, settings::Theme::Light);
    assert_eq!(written(&home).theme, settings::Theme::Light);
}

#[test]
fn an_accent_is_chosen_from_swatches_written_and_changes_the_kit_the_window_is_built_with_and_the_themes_own_comes_back() {
    let (mut rt, home) = window("accent", Section::Appearance);
    let own = crate::theme::kit(true).c.text_accent.hex();
    tap(&mut rt, "accent-green");
    assert_eq!(rt.state.settings.accent, "#3fae6a");
    assert_eq!(written(&home).accent, "#3fae6a");
    assert_ne!(crate::theme::kit(true).c.text_accent.hex(), own, "the kit's accent text follows it");
    assert!(crate::theme::kit(true).c.bg_accent.hex().starts_with("#3fae6a"), "and its accent fill is the colour chosen");
    assert_ne!(crate::theme::pal(false).accent.hex(), "#3fae6a", "on the light ground the accent as text is made to read (4.5:1)");
    tap(&mut rt, "accent-theme");
    assert_eq!(rt.state.settings.accent, "");
    assert_eq!(crate::theme::kit(true).c.text_accent.hex(), own, "the theme's own is back");
    // A hand edit that is not a colour is the theme's.
    assert_eq!(Settings::parse(r#"{"accent": "blue"}"#).unwrap().accent, "");
    assert_eq!(Settings::parse(r##"{"accent": "#ABCDEF"}"##).unwrap().accent, "#abcdef");
}

#[test]
fn zoom_font_size_and_the_terminal_rows_step_write_and_reset() {
    let (mut rt, home) = window("steppers", Section::Appearance);
    rt.update(|s, _| s.settings.zoom = 1.0);
    frames(&mut rt, 2);
    tap(&mut rt, "zoom-up");
    assert!((rt.state.settings.zoom - 1.1).abs() < 1e-4);
    assert!((written(&home).zoom - 1.1).abs() < 1e-4);
    tap(&mut rt, "zoom-reset");
    assert_eq!(rt.state.settings.zoom, 1.0);
    tap(&mut rt, "font-size-up");
    assert_eq!(rt.state.settings.font_size, settings::DEFAULT_FONT + 1.0);
    tap(&mut rt, "font-size-reset");
    assert_eq!(rt.state.settings.font_size, settings::DEFAULT_FONT);
    let (mut rt, home) = window("terminal", Section::Terminal);
    rt.update(|s, _| s.settings.terminal_opacity = 1.0);
    frames(&mut rt, 2);
    tap(&mut rt, "opacity-down");
    assert!((written(&home).terminal_opacity - 0.95).abs() < 1e-4);
    let before = rt.state.settings.terminal_padding;
    tap(&mut rt, "padding-x-up");
    assert_eq!(rt.state.settings.terminal_padding[0], before[0] + 2.0);
    tap(&mut rt, "contrast-up");
    assert_eq!(rt.state.settings.minimum_contrast, 1.5);
    assert_eq!(texts_in(&rt, "contrast-stepper").first().map(String::as_str), Some("1.5"));
    let r = rect_in(&rt, "smoothing", "segment1");
    press(&mut rt, r);
    assert_eq!(written(&home).terminal_smoothing, settings::TextSmoothing::On);
}

#[test]
fn the_code_font_and_the_terminal_font_rows_write_what_is_chosen_and_typed() {
    let (mut rt, home) = window("fonts", Section::Appearance);
    let r = rect_in(&rt, "code-font", "segment1");
    press(&mut rt, r);
    assert_eq!(written(&home).code_font, "OpenMono");
    let field = rect_in(&rt, "font", "font-input");
    press(&mut rt, field);
    rt.paste("OpenMono Nerd Font");
    frames(&mut rt, 3);
    assert_eq!(written(&home).font, "OpenMono Nerd Font");
}

// ---- notifications ---------------------------------------------------------------------------------------------------------------------

#[test]
fn every_kind_of_alert_has_its_row_its_switches_and_a_test_button_that_goes_through_the_seam() {
    use crate::alerts::{Kind, Sent, take_sent};
    let (mut rt, home) = window("notifications", Section::Notifications);
    let _ = take_sent();
    for kind in Kind::ALL {
        let key = format!("alert-{}", kind.id());
        assert!(has(&rt, &key), "{} has a row", kind.title());
        assert!(has(&rt, &format!("{key}-notify")) && has(&rt, &format!("{key}-test")));
        assert_eq!(has(&rt, &format!("{key}-sound")), kind.sound().is_some(), "{}: a sound switch only where the kind has a sound", kind.title());
    }
    assert!(has(&rt, "sounds") && has(&rt, "notifications"));
    // A switch writes what it says and nothing else.
    tap(&mut rt, "alert-finished-sound");
    let saved = written(&home);
    assert_eq!(saved.alert_choice("finished"), crate::settings::AlertChoice { notify: true, sound: false });
    assert_eq!(saved.alert_choice("needs_you"), crate::settings::AlertChoice::default());
    // Test sends the kind's notification (and its sound where it has one), through the seam: nothing is really posted or played, whatever the switches say.
    tap(&mut rt, "alert-needs_you-test");
    let sent = take_sent();
    assert_eq!(sent.first(), Some(&Sent::Sound("blocked")), "{sent:?}");
    assert!(sent.iter().any(|s| matches!(s, Sent::Notification { title, .. } if title == "Claude Code needs you")), "{sent:?}");
    tap(&mut rt, "alert-checks_failed-test");
    let sent = take_sent();
    assert_eq!(sent.len(), 1, "a request's kind has no sound: {sent:?}");
    assert!(matches!(&sent[0], Sent::Notification { title, .. } if title.contains("checks failing")), "{sent:?}");
    tap(&mut rt, "alert-finished-test");
    assert_eq!(take_sent().first(), Some(&Sent::Sound("done")), "Test ignores the switch that turned the sound off");
}

#[test]
fn a_kind_that_is_off_does_not_notify_and_an_old_file_has_every_kind_on() {
    use crate::alerts::{Kind, Sent, take_sent};
    assert!(Settings::parse("{}").unwrap().alert_kinds.is_empty());
    for kind in Kind::ALL {
        assert_eq!(Settings::parse(r#"{"sounds": true}"#).unwrap().alert_choice(kind.id()), crate::settings::AlertChoice::default());
    }
    let (mut rt, _home) = window("kind-off", Section::Notifications);
    let _ = take_sent();
    rt.update(|s, _| {
        s.settings.alert_kinds.insert("finished".into(), crate::settings::AlertChoice { notify: false, sound: false });
        s.alert("t1", rundr_core::model::Alert::Done, false);
    });
    let sent = take_sent();
    assert!(sent.is_empty(), "neither the sound nor the notification of a kind that is off: {sent:?}");
    rt.update(|s, _| {
        s.settings.alert_kinds.clear();
        s.alert("t1", rundr_core::model::Alert::Done, false);
    });
    let sent = take_sent();
    assert!(sent.contains(&Sent::Sound("done")) && sent.iter().any(|s| matches!(s, Sent::Notification { .. })), "{sent:?}");
    rt.update(|s, _| {
        s.settings.notifications = false;
        s.alert("t1", rundr_core::model::Alert::Done, false);
    });
    let sent = take_sent();
    assert_eq!(sent, [Sent::Sound("done")], "the master switch for notifications");
}

// ---- machines --------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_machines_section_lists_this_computer_and_adds_a_machine() {
    let (mut rt, _home) = window("machines", Section::Machines);
    assert!(has(&rt, "machine-row-0"));
    assert!(texts_in(&rt, "machine-row-0-words").iter().any(|t| t == "This computer"));
    tap(&mut rt, "machines-add");
    assert!(rt.state.overlays.iter().any(|o| matches!(o, crate::state::Overlay::AddMachine)), "the Add machine dialog opens");
}

// ---- shortcuts -------------------------------------------------------------------------------------------------------------------------

fn shortcut(id: &str) -> crate::keyedit::Row {
    crate::keyedit::Editor::new(&std::fs::read_to_string(settings::file("keys.json")).unwrap_or_default()).unwrap().row(id).unwrap_or_else(|| panic!("no row {id}"))
}

fn ctrl_event(c: char, shift: bool) -> (Key, Mods) {
    if cfg!(target_os = "macos") { (Key::Text(c.to_string()), Mods { ctrl: true, shift, ..Default::default() }) } else { (Key::Command(c), Mods { cmd: true, ctrl: true, shift, ..Default::default() }) }
}

#[test]
fn the_shortcuts_section_lists_every_group_with_the_real_keys_and_a_search_narrows_it() {
    let (mut rt, _home) = window("shortcuts", Section::Shortcuts);
    for group in crate::keyedit::Group::ALL {
        assert!(has(&rt, &format!("shortcuts-group-{}", group.title())), "{}", group.title());
    }
    let row = rect_by_key(&rt, "shortcut-tab.new");
    assert!(row[2] > 300.0);
    assert!(has(&rt, "shortcut-tab.new-0"), "New tab has its key");
    assert!(has(&rt, "shortcut-seq:next-look-0"), "a sequence act has its key: ] l");
    tap(&mut rt, "shortcuts-search");
    rt.paste("zoom pane");
    frames(&mut rt, 3);
    assert!(has(&rt, "shortcut-pane.zoom") && !has(&rt, "shortcut-tab.new"));
}

#[test]
fn pressing_a_key_records_the_next_one_clash_offers_to_reassign_escape_stops_and_reset_puts_it_back() {
    let (mut rt, home) = window("record", Section::Shortcuts);
    // Escape cancels a recording.
    tap(&mut rt, "shortcut-pane.zoom-0");
    assert_eq!(rt.state.page.shortcuts.recording(), Some("pane.zoom"));
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    assert_eq!(rt.state.page.shortcuts.recording(), None);
    assert!(rt.state.page.open, "Escape stopped the recording, not the page");
    assert!(!home.join("keys.json").exists(), "nothing was written");
    // Record a free key for Zoom pane.
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('y', true);
    assert!(key(&mut rt, k, m));
    assert_eq!(rt.state.page.shortcuts.recording(), None);
    let text = std::fs::read_to_string(home.join("keys.json")).unwrap();
    assert!(text.contains("\"pane.zoom\""), "{text}");
    assert!(rt.state.keymap.listing().iter().any(|(_, label, action)| action == "pane.zoom" && label.to_lowercase().contains('y')), "put to work at once");
    assert!(has(&rt, "shortcut-pane.zoom-reset"), "a changed row can be reset");
    // A key another command has: refused, naming it, with the offer.
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('t', true);
    key(&mut rt, k, m);
    assert!(has(&rt, "shortcut-clash-reassign"), "the clash is offered");
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("New tab")), "{:?}", texts_in(&rt, "shortcut-notice"));
    tap(&mut rt, "shortcut-clash-cancel");
    assert!(!has(&rt, "shortcut-clash-reassign"));
    assert!(shortcut("tab.new").keys.iter().any(|k| k.label.to_lowercase().ends_with("shift+t")) || cfg!(target_os = "macos"), "New tab kept its key");
    // Reassign gives it over.
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('t', true);
    key(&mut rt, k, m);
    tap(&mut rt, "shortcut-clash-reassign");
    assert!(shortcut("tab.new").keys.is_empty(), "New tab lost it");
    // Reset one puts the shipped keys back.
    tap(&mut rt, "shortcut-tab.new-reset");
    assert!(!shortcut("tab.new").keys.is_empty());
    // Reset all sets the file aside and restores every shipped key.
    tap(&mut rt, "shortcuts-reset-all");
    assert!(!home.join("keys.json").exists(), "the file was set aside");
    assert!(rt.state.keymap.listing().iter().any(|(_, _, a)| a == "tab.new"));
    assert!(shortcut("pane.zoom").keys.iter().all(|k| !k.label.to_lowercase().ends_with("shift+y")));
}

#[test]
fn reset_all_says_what_it_did_under_the_bar_where_no_row_could_hold_it() {
    // The line was kept for a row called "" and no row is: the page said nothing.
    let (mut rt, _home) = window("reset-said", Section::Shortcuts);
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('y', true);
    assert!(key(&mut rt, k, m));
    tap(&mut rt, "shortcuts-reset-all");
    assert_eq!(texts_in(&rt, "shortcuts-page-notice"), ["Every shortcut is back to its shipped keys"]);
    assert!(!has(&rt, "shortcut-notice"), "no row carries it");
    // Escape takes the line away before it leaves the page.
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    assert!(!has(&rt, "shortcuts-page-notice") && rt.state.page.open);
}

#[test]
fn a_keys_file_that_cannot_be_written_is_said_under_its_row_and_changes_neither_the_page_nor_the_window() {
    // The failure was written to a line no row showed, the success that followed hid it, and the page kept the key the window never got.
    let (mut rt, home) = window("write-fails", Section::Shortcuts);
    std::fs::create_dir(home.join("keys.json")).unwrap();
    tap(&mut rt, "shortcut-pane.zoom-0");
    let (k, m) = ctrl_event('y', true);
    assert!(key(&mut rt, k, m));
    assert_eq!(rt.state.page.shortcuts.recording(), Some("pane.zoom"), "still recording: the next key tries again");
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("keys.json could not be written")), "{:?}", texts_in(&rt, "shortcut-notice"));
    assert!(!rt.state.keymap.listing().iter().any(|(_, label, a)| a == "pane.zoom" && label.to_lowercase().contains('y')), "the window's keys are as they were");
    let row = rt.state.page.shortcuts.editor.as_ref().and_then(|e| e.row("pane.zoom")).expect("the row");
    assert!(!row.changed && !has(&rt, "shortcut-pane.zoom-reset"), "the page shows the key the window has");
    // Unbinding fails the same way and says so instead of "has one key fewer".
    assert!(key(&mut rt, Key::Escape, Mods::default()));
    tap(&mut rt, "shortcut-pane.zoom-0");
    assert!(key(&mut rt, Key::Backspace, Mods::default()));
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("keys.json could not be written")), "{:?}", texts_in(&rt, "shortcut-notice"));
    assert!(!texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("one key fewer")));
}

#[test]
fn a_sequence_of_the_changes_view_is_recorded_key_by_key_and_works_in_the_view_and_a_single_key_that_starts_one_is_refused() {
    let (mut rt, home) = window("sequence", Section::Shortcuts);
    // `g` starts `g g`: recording goes on for the next key, which completes `g f`.
    tap(&mut rt, "shortcut-change.files-add");
    assert!(typed(&mut rt, 'g'));
    assert_eq!(rt.state.page.shortcuts.recording(), Some("change.files"), "a key that starts a sequence goes on recording");
    let adding = rt.elements().iter().find(|e| e.key.as_deref() == Some("shortcut-change.files-adding")).and_then(|e| e.text.clone());
    assert_eq!(adding.as_deref(), Some("g \u{2026}"), "the keys typed so far are shown");
    typed(&mut rt, 'f');
    assert_eq!(rt.state.page.shortcuts.recording(), None);
    let text = std::fs::read_to_string(home.join("keys.json")).unwrap();
    assert!(text.contains("\"g f\": \"change.files\""), "{text}");
    assert!(rt.state.keymap.sequences.iter().any(|(t, a)| t == &["g", "f"] && *a == crate::change::keys::Act::OpenFiles));
    assert!(crate::change::keys::table().iter().any(|(t, _)| t == &["g", "f"]), "the Changes view's sequencer reads it");
    assert!(crate::change::grammar::rows_for(&rt.state.keymap, true).iter().any(|r| r.keys == "g f"), "and the keys help and the grammar's table follow it");
    // Backspace takes the last key typed off; Escape stops.
    tap(&mut rt, "shortcut-change.grep-add");
    typed(&mut rt, 'g');
    key(&mut rt, Key::Backspace, Mods::default());
    let adding = rt.elements().iter().find(|e| e.key.as_deref() == Some("shortcut-change.grep-adding")).and_then(|e| e.text.clone());
    assert_eq!(adding.as_deref(), Some("Press keys\u{2026}"));
    key(&mut rt, Key::Escape, Mods::default());
    // A single key that starts a sequence is refused, naming the sequence: it would never reach its binding. Enter takes what is typed as it is.
    tap(&mut rt, "shortcut-change.grep-add");
    typed(&mut rt, 'z');
    key(&mut rt, Key::Enter, Mods::default());
    assert!(has(&rt, "shortcut-clash-reassign"), "the clash is offered");
    assert!(texts_in(&rt, "shortcut-notice").iter().any(|t| t.contains("already")), "{:?}", texts_in(&rt, "shortcut-notice"));
    tap(&mut rt, "shortcut-clash-cancel");
    assert!(!std::fs::read_to_string(home.join("keys.json")).unwrap().contains("\"z\""), "nothing was written for it");
}

#[test]
fn a_persons_old_keys_file_loads_and_shows_in_the_editor_and_a_file_that_does_not_read_is_said_and_left_alone() {
    let (mut rt, home) = window("old-keys", Section::Shortcuts);
    std::fs::write(home.join("keys.json"), r#"{"global": {"ctrl-j": "tab.next", "cmd-t": "terminal.open"}}"#).unwrap();
    rt.update(|s, _| s.reload_keys());
    frames(&mut rt, 3);
    assert!(rt.state.keys_problems.is_empty(), "{:?}", rt.state.keys_problems);
    assert!(shortcut("tab.next").keys.iter().any(|k| k.label.to_lowercase().contains('j')), "the person's own key is in the row");
    assert!(shortcut("tab.next").changed);
    assert!(rt.state.keymap.listing().iter().any(|(_, label, action)| action == "tab.next" && label.to_lowercase().contains('j')), "and the window answers to it");
    assert!(has(&rt, "shortcut-tab.next-reset"), "a row the file changed can be reset");
    // A file that does not read is said, and not written over.
    std::fs::write(home.join("keys.json"), "{ nope").unwrap();
    rt.update(|s, _| s.page.shortcuts.editor = None);
    frames(&mut rt, 3);
    assert!(has(&rt, "shortcuts-problem"), "said, not edited");
    assert_eq!(std::fs::read_to_string(home.join("keys.json")).unwrap(), "{ nope", "left alone");
}

#[test]
fn the_page_is_drawn_without_overflow_at_the_three_window_sizes_in_every_section() {
    for size in [(1000.0, 700.0), (1280.0, 800.0), (1600.0, 1000.0)] {
        for section in Section::ALL {
            let (rt, _home) = window_sized(&format!("size-{}", section.id()), size, section);
            let page = rect_by_key(&rt, "settings-page");
            assert!(page[0] + page[2] <= size.0 + 0.5 && page[1] + page[3] <= size.1 + 0.5, "{} at {size:?}: {page:?}", section.title());
            let card = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.ends_with("-card"))).collect::<Vec<_>>();
            for c in card {
                assert!(c.rect[0] + c.rect[2] <= page[0] + page[2] + 0.5, "{} at {size:?}: {:?} {:?}", section.title(), c.key, c.rect);
            }
        }
    }
}
