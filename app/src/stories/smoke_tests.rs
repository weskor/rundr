//! The one smoke test (`stories/smoke_tests.rs`): every registered scene (`scenes::table()`) and every story (`stories::all`) is built and drawn in the dark and the light theme, in this process (no
//! window, no GPU, no spawn), and a panic or an empty frame fails. How the window looks is checked by looking at it (`scripts/look.sh`, `docs/development.md` "Checking a change"); this only says
//! that nothing of what can be looked at is broken beyond drawing. The items are dealt over `SHARDS` tests so they run on every core; they are in the `slow` module, which the
//! `fast` tier of `scripts/test.sh` skips (`--skip slow::`). `scripts/guardrails/tables-check.mjs` counts this test as drawing every scene: it needs `scenes::table()`, `SHARDS` and one
//! `smoke_scenes_<k>` test for each shard.

use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Runtime};

/// The tests the items are dealt over: item `i` is drawn by shard `i % SHARDS`.
const SHARDS: usize = 8;

thread_local! {
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("smoke");
}

/// What is drawn: a scene by name, or a story by name.
#[derive(Clone, Copy)]
enum Item {
    Scene(&'static str, fn(&mut Rundr)),
    Story(&'static str),
}

impl Item {
    fn name(self) -> String {
        match self {
            Item::Scene(name, _) => format!("scene {name}"),
            Item::Story(name) => format!("story {name}"),
        }
    }
}

/// Every scene (but `story`, the stories' own scene, which the stories draw) and every story, in the order of their registers.
fn items() -> Vec<Item> {
    let scenes = crate::scenes::table().iter().filter(|(name, _)| *name != "story").map(|(name, build)| Item::Scene(name, *build));
    scenes.chain(crate::stories::all().into_iter().map(|s| Item::Story(s.name))).collect()
}

/// The window of `item` with rundr's folder at `<scratch>/<again>`: a second render of one scene has a folder of another name, as every `scripts/look.sh` render does.
fn window_in(item: Item, dark: bool, again: &str) -> Runtime<Rundr> {
    crate::scenes::draw_scenes_as_a_run();
    let scratch = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&scratch);
    let home = scratch.join(again);
    std::fs::create_dir_all(&home).unwrap();
    rundr_settings::set_test_home(home);
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    match item {
        Item::Scene(_, build) => build(&mut s),
        Item::Story(name) => crate::stories::start(&mut s, name),
    }
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(dark, 1.0), text);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// Whether something was drawn: words, or fills of a size.
fn empty_frame(rt: &Runtime<Rundr>) -> Option<(usize, usize)> {
    let elements = rt.elements();
    let seen = |e: &&rune::ElementInfo| !e.exiting && e.rect[2] >= 8.0 && e.rect[3] >= 8.0;
    let words = elements.iter().filter(seen).filter(|e| e.text.as_deref().is_some_and(|t| !t.trim().is_empty())).count();
    let fills = elements.iter().filter(seen).filter(|e| e.fill.a > 0.01).count();
    (words == 0 && fills < 3).then_some((words, fills))
}

/// The scenes that once printed the path of their temporary folder ("Saved in /var/tmp/rundr-look-home.X/settings.json", a link's target): two renders of one differed in a line of text, and
/// `scripts/look.sh` comparisons between two runs depend on a scene being the same each time it is drawn.
const REPEATABLE: [&str; 3] = ["files-outside", "settings-machines", "settings-requests"];

/// What a frame shows, as text: each element's place, rect and words.
fn frame_of(rt: &Runtime<Rundr>) -> Vec<String> {
    rt.elements().iter().map(|e| format!("{} {:?} {:?}", e.path, e.rect, e.text)).collect()
}

/// Draws shard `k` of the items; every failure is collected so one run names them all.
fn draw_shard(k: usize) {
    let mut failed = Vec::new();
    for item in items().into_iter().enumerate().filter(|(i, _)| i % SHARDS == k).map(|(_, item)| item) {
        for dark in [true, false] {
            let appearance = if dark { "dark" } else { "light" };
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| window_in(item, dark, ""))) {
                Err(_) => failed.push(format!("{} ({appearance}): panicked", item.name())),
                Ok(rt) => {
                    if let Some((words, fills)) = empty_frame(&rt) {
                        failed.push(format!("{} ({appearance}): an empty frame ({words} texts, {fills} fills)", item.name()));
                    }
                    // Drawn twice more, in folders of other names (as every `scripts/look.sh` render has), the frame is the same.
                    if let Item::Scene(name, _) = item
                        && REPEATABLE.contains(&name)
                        && let Some((a, b)) = frame_of(&window_in(item, dark, "first")).into_iter().zip(frame_of(&window_in(item, dark, "again"))).find(|(a, b)| a != b)
                    {
                        failed.push(format!("{} ({appearance}): drawn twice it differs: {a} / {b}", item.name()));
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "scenes and stories that do not draw:\n{}", failed.join("\n"));
}

mod slow {
    #[test]
    fn smoke_scenes_0() {
        super::draw_shard(0);
    }
    #[test]
    fn smoke_scenes_1() {
        super::draw_shard(1);
    }
    #[test]
    fn smoke_scenes_2() {
        super::draw_shard(2);
    }
    #[test]
    fn smoke_scenes_3() {
        super::draw_shard(3);
    }
    #[test]
    fn smoke_scenes_4() {
        super::draw_shard(4);
    }
    #[test]
    fn smoke_scenes_5() {
        super::draw_shard(5);
    }
    #[test]
    fn smoke_scenes_6() {
        super::draw_shard(6);
    }
    #[test]
    fn smoke_scenes_7() {
        super::draw_shard(7);
    }
}
