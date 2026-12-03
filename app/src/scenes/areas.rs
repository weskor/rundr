//! The areas of the window, for `scripts/look.sh`: which scenes and stories show an area, and which files change what it looks like. `rundr --list-areas` prints the table
//! (`name`, what it is, the path prefixes that select it for `look.sh --changed`) and `rundr --list-area NAME` (or `--all`) the scenes and stories of one, a line each
//! (`scene NAME`, `story NAME`).
//!
//! A scene belongs to the first area (in this order) that names it, so the narrow areas come before the wide ones; a story belongs to the area that names its group. A name
//! is exact, or has `*` for any run of characters. A test holds every scene (but `story`, which the stories draw) and every story to an area, so none is out of `look.sh`'s reach.

pub use rundr_kernel::registry::Area;

/// The areas that come before the features' (a scene belongs to the first area that names it: the narrow ones first).
const FIRST: &[Area] = &[
    Area { name: "terminal", about: "the terminal: paste and link confirmations, find, prompt marks", paths: &["crates/rundr-term/", "crates/features/terminal-safety/", "app/src/term", "app/src/paste.rs"], scenes: &["term-*"], stories: &[] },
    Area { name: "diagrams", about: "the walkthrough's diagrams: the stage, the pan, the caps", paths: &["app/src/change/diagram/", "app/src/change/mermaid", "app/src/change/pan.rs"], scenes: &["*-read-diagram*", "*-overview-diagram"], stories: &[] },
    Area {
        name: "walkthrough",
        about: "the walkthrough: player, steps, read, rest, generating, stale and failed",
        paths: &["app/src/change/walk", "app/src/change/read", "app/src/change/generate/", "app/src/change/plan/", "app/src/change/rest", "app/src/change/steps.rs", "app/src/change/stale.rs", "app/src/speech/"],
        scenes: &["change-walk*", "change-read*", "change-rest", "change-steps*", "change-spaces-steps", "change-generating", "change-plan", "change-stale-walk", "change-auth-failed", "change-replace-confirm", "read-rich-*"],
        stories: &[],
    },
    Area {
        name: "dialogs",
        about: "dialogs, sheets and menus: confirmations, sends, composers, worktree, open in, machines",
        paths: &["crates/rundr-ui/src/dialog.rs", "crates/features/open-in/", "app/src/hosts/", "app/src/open_in", "app/src/requests/", "app/src/overlay/", "app/src/menus.rs", "app/src/machine_add"],
        scenes: &["confirm", "add-machine", "machines", "openin-*", "send-refused-*", "change-compose", "change-send-review", "change-confirm", "change-ask", "change-instructions-dialog", "tell-*"],
        stories: &["Menus and overlays"],
    },
];

/// The areas that follow the features': the window's own tools and pages, then the catch-all `shell`.
const LAST: &[Area] = &[
    Area { name: "settings", about: "the Settings page", paths: &["crates/features/settings/", "app/src/settings_page/", "crates/rundr-settings/", "app/src/theme_picker.rs"], scenes: &["settings*"], stories: &[] },
    Area { name: "automations", about: "the Automations page", paths: &["crates/features/automations-ui/", "app/src/automations", "app/src/scenes/automations.rs", "crates/rundr-automations/"], scenes: &["automations*"], stories: &["Automations"] },
    Area {
        name: "changes",
        about: "the Changes view: review, tree, overview, discussion, notes, since, summary",
        paths: &["app/src/change/", "crates/rundr-explain/", "vendor/opencode/crates/opencode-code-view/"],
        scenes: &["change-*", "overview-rich", "since-*", "requests-*"],
        stories: &["Review"],
    },
    Area {
        name: "shell",
        about: "the window: titlebar, tabs, sidebar, panes, palette, toasts, empty states, agents",
        paths: &["app/src/views/", "app/src/nav", "app/src/spaces.rs", "app/src/narrow", "app/src/drag", "app/src/toasts.rs", "app/src/agents.rs", "app/src/activity.rs", "crates/rundr-ui/", "crates/rundr-core/", "docs/design-system.md"],
        scenes: &["*"],
        stories: &["Controls", "Status"],
    },
];

pub fn register_first(r: &mut crate::hosts::Registry) {
    for area in FIRST {
        r.area(*area);
    }
}

pub fn register_last(r: &mut crate::hosts::Registry) {
    for area in LAST {
        r.area(*area);
    }
}

/// The areas in the order they are tried: the window's first, the features', the window's last.
fn areas() -> &'static [Area] {
    crate::hosts::registry().areas()
}

/// Whether `name` matches `pattern`: exact, with `*` for any run of characters.
fn glob(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else { return rest.is_empty() };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The area a scene belongs to: the first that names it.
pub fn area_of_scene(scene: &str) -> Option<&'static str> {
    areas().iter().find(|a| a.scenes.iter().any(|p| glob(p, scene))).map(|a| a.name)
}

/// The area a story belongs to: the one that names its group.
pub fn area_of_story(group: &str) -> Option<&'static str> {
    areas().iter().find(|a| a.stories.contains(&group)).map(|a| a.name)
}

/// What `--list-areas` prints: a line for each area, tab separated: its name, what it is, the path prefixes.
pub fn list() -> String {
    areas().iter().map(|a| format!("{}\t{}\t{}\n", a.name, a.about, a.paths.join(" "))).collect()
}

/// What `--list-area NAME` prints (`None` for a name that is not an area): `scene NAME` and `story NAME` lines. `--all` is every scene and story.
pub fn items(name: &str) -> Option<String> {
    if name != "--all" && !areas().iter().any(|a| a.name == name) {
        return None;
    }
    let mut out = String::new();
    for (scene, _) in super::table().iter().filter(|(s, _)| *s != "story") {
        if name == "--all" || area_of_scene(scene) == Some(name) {
            out += &format!("scene {scene}\n");
        }
    }
    for story in crate::stories::all() {
        if name == "--all" || area_of_story(story.group) == Some(name) {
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
            assert!(area_of_scene(scene).is_some(), "scene {scene} is in no area: add it to app/src/scenes/areas.rs");
        }
        for story in crate::stories::all() {
            assert!(area_of_story(story.group).is_some(), "story {} (group {}) is in no area", story.name, story.group);
        }
        for area in areas() {
            for pattern in area.scenes {
                assert!(crate::scenes::table().iter().any(|(s, _)| glob(pattern, s)), "area {}: no scene matches {pattern}", area.name);
            }
            for group in area.stories {
                assert!(crate::stories::all().iter().any(|s| s.group == *group), "area {}: no story is in group {group}", area.name);
            }
        }
    }

    #[test]
    fn a_pattern_is_exact_or_has_stars_for_runs() {
        assert!(glob("term-*", "term-find") && !glob("term-*", "terminal"));
        assert!(glob("*-read-diagram*", "change-read-diagram-wide") && glob("*-read-diagram*", "change-read-diagram"));
        assert!(glob("settings", "settings") && !glob("settings", "settings-terminal"));
        assert!(glob("*", "anything"));
    }
}
