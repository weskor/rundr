//! The areas of the window, for `scripts/look.sh`: which scenes and stories show an area, and which files change what it looks like. `rundr --list-areas` prints the table
//! (`name`, what it is, the path prefixes that select it for `look.sh --changed`) and `rundr --list-area NAME` (or `--all`) the scenes and stories of one, a line each
//! (`scene NAME`, `story NAME`).
//!
//! A scene belongs to the first area (in this order) that names it, so the narrow areas come before the wide ones; a story belongs to the area that names its group. A name
//! is exact, or has `*` for any run of characters. A test holds every scene (but `story`, which the stories draw) and every story to an area, so none is out of `look.sh`'s reach.

pub use rundr_kernel::registry::Area;
use rundr_kernel::areas::{area_of_scene, area_of_story};

/// The window's own area that only a developer build has (the other areas of the window are `rundr_kernel::areas`).
#[cfg(feature = "dev")]
const PERF: Area = Area { name: "perf", about: "the stress scenes (`rundr --scene NAME --measure`, `scripts/perf.sh`): a diff of 10,000 lines, 5,000 files, 40 workspaces, a 200 by 60 terminal, 2,000 commands, 300 automations, 400 threads", paths: &["crates/rundr-perf/", "crates/rundr-service/examples/", "app/src/scenes/perf.rs", "crates/rundr-change/src/fixture_stress.rs", "scripts/perf"], scenes: &["perf-*"], stories: &[] };

pub fn register_first(r: &mut crate::hosts::Registry) {
    #[cfg(feature = "dev")]
    r.area(PERF);
    for area in rundr_kernel::areas::FIRST {
        r.area(*area);
    }
}

pub fn register_last(r: &mut crate::hosts::Registry) {
    for area in rundr_kernel::areas::LAST {
        r.area(*area);
    }
    rundr_kernel::poses::window(r);
}

/// The areas in the order they are tried: the window's first, the features', the window's last.
pub fn areas() -> &'static [Area] {
    crate::hosts::registry().areas()
}

/// What `--list-area NAME` prints (`None` for a name that is not an area): `scene NAME`, `pose NAME` and `story NAME` lines. `--all` is every scene and story.
pub fn items(name: &str) -> Option<String> {
    if name != "--all" && !areas().iter().any(|a| a.name == name) {
        return None;
    }
    let mut out = String::new();
    for (scene, _) in super::table().iter().filter(|(s, _)| *s != "story") {
        if name == "--all" || area_of_scene(areas(), scene) == Some(name) {
            out += &format!("scene {scene}\n");
        }
    }
    for pose in crate::hosts::registry().poses().iter().filter(|p| name == "--all" || area_of_scene(areas(), p.scene) == Some(name)) {
        out += &format!("pose {}\n", pose.name());
    }
    for story in crate::stories::all() {
        if name == "--all" || area_of_story(areas(), story.group) == Some(name) {
            out += &format!("story {}\n", story.name);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_and_every_story_is_in_an_area_and_every_pattern_names_something() {
        for (scene, _) in crate::scenes::table().iter().filter(|(s, _)| *s != "story") {
            assert!(area_of_scene(areas(), scene).is_some(), "scene {scene} is in no area: add it to an area in app/src/scenes/areas.rs or, for terminal, dialogs, settings, automations and shell, to FIRST or LAST in crates/rundr-kernel/src/areas.rs");
        }
        for story in crate::stories::all() {
            assert!(area_of_story(areas(), story.group).is_some(), "story {} (group {}) is in no area", story.name, story.group);
        }
        for area in areas() {
            for pattern in area.scenes {
                assert!(crate::scenes::table().iter().any(|(s, _)| rundr_kernel::areas::glob(pattern, s)), "area {}: no scene matches {pattern}", area.name);
            }
            for group in area.stories {
                assert!(crate::stories::all().iter().any(|s| s.group == *group), "area {}: no story is in group {group}", area.name);
            }
        }
    }
}
