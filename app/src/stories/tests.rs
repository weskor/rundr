use super::*;
use crate::state::Host;
use rune::{AppSpec, Env, Runtime};

thread_local! {
    static HOME: crate::tmp::Tmp = crate::tmp::Tmp::new("stories");
}

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// The window of story `name`, drawn in the theme `dark` says, at 1280 by 800.
fn window(name: &str, dark: bool) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    start(&mut s, name);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(dark, 1.0), text);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

#[test]
fn there_are_at_least_forty_stories_each_named_once_with_a_group_and_a_line_on_what_it_shows() {
    let all = all();
    assert!(all.len() >= 40, "{} stories", all.len());
    let mut names: Vec<&str> = all.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "a name is one story");
    for s in all {
        assert!(s.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{}", s.name);
        assert!(!s.group.is_empty() && s.about.len() > 10, "{}", s.name);
    }
}

#[test]
fn the_order_file_is_the_list_of_stories_in_order() {
    let listed: Vec<&str> = all().iter().map(|s| s.name).collect();
    assert_eq!(ordered(), listed, "app/src/stories/ORDER and the stories differ: edit the file with the story");
    assert_eq!(list().lines().collect::<Vec<_>>(), listed);
}

#[test]
fn every_scene_a_story_starts_from_is_there() {
    for s in all() {
        if let Some(scene) = s.from {
            assert!(crate::scenes::SCENES.iter().any(|(n, _)| *n == scene), "{} starts from {scene}", s.name);
        }
    }
}

#[test]
fn every_story_draws_in_both_themes() {
    for story in all() {
        for dark in [true, false] {
            let name = story.name;
            // A panic in a story names the story and the theme.
            let rt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| window(name, dark))).unwrap_or_else(|_| panic!("story {name} panicked drawing {}", if dark { "dark" } else { "light" }));
            let elements = rt.elements();
            let stage = elements.iter().find(|e| e.key.as_deref() == Some("story-stage")).unwrap_or_else(|| panic!("{name}: no stage"));
            assert!(stage.rect[2] > 100.0 && stage.rect[3] > 20.0, "{name} ({}): an empty stage {:?}", if dark { "dark" } else { "light" }, stage.rect);
            // What a story draws is in the stage, or (a menu, a dialog, a toast) in the window's layer over it. Something was drawn: words, or fills of a size, beyond the window's frame and caption.
            let seen = |e: &&rune::ElementInfo| !e.exiting && !e.path.contains("story-caption") && !matches!(e.key.as_deref(), Some("story-window" | "story-stage" | "story-caption")) && e.rect[2] >= 8.0 && e.rect[3] >= 8.0;
            let (words, fills) = (elements.iter().filter(seen).filter(|e| e.text.as_deref().is_some_and(|t| !t.trim().is_empty())).count(), elements.iter().filter(seen).filter(|e| e.fill.a > 0.01).count());
            assert!(words >= 1 || fills >= 3, "{name} ({}): an empty render ({words} texts, {fills} fills)", if dark { "dark" } else { "light" });
        }
    }
}

#[test]
fn a_story_is_drawn_on_the_neutral_ground_not_on_the_workspace() {
    let rt = window("buttons", true);
    let keys: Vec<String> = rt.elements().iter().filter_map(|e| e.key.clone()).collect();
    assert!(keys.iter().any(|k| k == "story-caption"));
    assert!(!keys.iter().any(|k| k.starts_with("rail") || k == "main-area"), "no workspace around a story");
}

#[test]
fn a_name_that_is_not_a_story_is_refused_with_the_way_to_the_list() {
    let argv = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(rewrite(&argv(&["rundr", "--theme", "dark"])), Ok(None));
    assert_eq!(rewrite(&argv(&["rundr", "--story", "buttons", "--snap", "x.png"])), Ok(Some(argv(&["rundr", "--scene", "story", "--snap", "x.png"]))));
    assert!(rewrite(&argv(&["rundr", "--story", "no-such"])).unwrap_err().contains("--list-stories"));
    assert!(rewrite(&argv(&["rundr", "--story"])).is_err());
}

/// The scroller's story shows both of its states in both themes: the box that overflows holds the 8 pt gutter and the pill's strip, the one that fits keeps its whole width
/// and has neither.
#[test]
fn the_scroller_story_has_a_box_that_overflows_with_its_gutter_and_pill_and_one_that_fits_with_neither() {
    for dark in [true, false] {
        let mut rt = window("scroller", dark);
        // The gutter is learned from the first layout and the view runs again; the rows then settle on the narrower width.
        rt.invalidate();
        for _ in 0..90 {
            rt.frame(1.0 / 60.0);
        }
        let rect = |key: &str| rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect;
        let has = |key: &str| rt.elements().iter().any(|e| !e.exiting && e.key.as_deref() == Some(key));
        let (long, long_rows) = (rect("story-scroller-long"), rect("story-scroller-long-rows"));
        assert_eq!(long[2] - long_rows[2], crate::scrolls::GUTTER, "dark {dark}: the rows give the strip its 8 pt: {long:?} {long_rows:?}");
        assert!(has("story-scroller-long-gutter"));
        let (fits, fits_rows) = (rect("story-scroller-fits"), rect("story-scroller-fits-rows"));
        assert_eq!(fits[2], fits_rows[2], "dark {dark}: a box that fits has its whole width");
        assert!(!has("story-scroller-fits-gutter"));
    }
}
