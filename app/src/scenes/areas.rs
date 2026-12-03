//! The areas of the window, for `scripts/look.sh`: which scenes and stories show an area, and which files change what it looks like. `rundr --list-areas` prints the table
//! (`name`, what it is, the path prefixes that select it for `look.sh --changed`) and `rundr --list-area NAME` (or `--all`) the scenes and stories of one, a line each
//! (`scene NAME`, `story NAME`).
//!
//! A scene belongs to the first area (in this order) that names it, so the narrow areas come before the wide ones; a story belongs to the area that names its group. A name
//! is exact, or has `*` for any run of characters. A test holds every scene (but `story`, which the stories draw) and every story to an area, so none is out of `look.sh`'s reach.

pub struct Area {
    pub name: &'static str,
    pub about: &'static str,
    /// Changing a file under one of these selects the area for `look.sh --changed`.
    pub paths: &'static [&'static str],
    pub scenes: &'static [&'static str],
    /// The groups of `stories::Story::group` the area shows.
    pub stories: &'static [&'static str],
}

pub const AREAS: &[Area] = &[
    Area { name: "terminal", about: "the terminal: paste and link confirmations, find, prompt marks", paths: &["crates/rundr-term/", "app/src/term", "app/src/paste.rs"], scenes: &["term-*"], stories: &[] },
    Area { name: "diagrams", about: "the walkthrough's diagrams: the stage, the pan, the caps", paths: &["app/src/change/diagram/", "app/src/change/mermaid", "app/src/change/pan.rs"], scenes: &["*-read-diagram*", "*-overview-diagram"], stories: &[] },
    Area {
        name: "walkthrough",
        about: "the walkthrough: player, steps, read, rest, generating, stale and failed",
        paths: &["app/src/change/walk", "app/src/change/read", "app/src/change/next/walk", "app/src/change/next/read", "app/src/change/generate/", "app/src/change/plan/", "app/src/change/rest", "app/src/change/steps.rs", "app/src/change/stale.rs", "app/src/speech/"],
        scenes: &["change-walk*", "next-walk*", "change-read*", "next-read*", "change-rest", "change-steps*", "change-spaces-steps", "change-generating", "change-plan", "change-stale-walk", "change-auth-failed", "change-replace-confirm", "read-rich-*"],
        stories: &[],
    },
    Area {
        name: "dialogs",
        about: "dialogs, sheets and menus: confirmations, sends, composers, worktree, open in, machines",
        paths: &["crates/rundr-ui/src/dialog.rs", "crates/features/", "app/src/hosts/", "app/src/open_in", "app/src/requests/", "app/src/overlay/", "app/src/menus.rs", "app/src/machine_add"],
        scenes: &["confirm", "add-machine", "machines", "worktree*", "openin-*", "send-refused-*", "change-compose", "next-compose", "next-send", "next-confirm", "next-ask", "next-instructions-dialog", "change-instructions-dialog", "tell-*"],
        stories: &["Menus and overlays"],
    },
    Area { name: "tools", about: "the window's tools: find, tips, rewind, dictation", paths: &["app/src/toolbox/"], scenes: &["tools-*"], stories: &["Tools"] },
    Area { name: "settings", about: "the Settings page", paths: &["app/src/settings_page/", "app/src/settings.rs", "app/src/theme_picker.rs", "app/src/keyedit.rs"], scenes: &["settings*"], stories: &[] },
    Area { name: "automations", about: "the Automations page", paths: &["app/src/autopage/", "app/src/automations", "crates/rundr-automations/"], scenes: &["automations*"], stories: &["Automations"] },
    Area { name: "files", about: "the Files pane", paths: &["app/src/files/"], scenes: &["files-*"], stories: &[] },
    Area {
        name: "changes",
        about: "the Changes view: review, tree, overview, discussion, notes, since, summary",
        paths: &["app/src/change/", "crates/rundr-explain/", "vendor/opencode/crates/opencode-code-view/"],
        scenes: &["change-*", "next-*", "overview-rich", "since-*", "requests-*"],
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
    AREAS.iter().find(|a| a.scenes.iter().any(|p| glob(p, scene))).map(|a| a.name)
}

/// The area a story belongs to: the one that names its group.
pub fn area_of_story(group: &str) -> Option<&'static str> {
    AREAS.iter().find(|a| a.stories.contains(&group)).map(|a| a.name)
}

/// What `--list-areas` prints: a line for each area, tab separated: its name, what it is, the path prefixes.
pub fn list() -> String {
    AREAS.iter().map(|a| format!("{}\t{}\t{}\n", a.name, a.about, a.paths.join(" "))).collect()
}

/// What `--list-area NAME` prints (`None` for a name that is not an area): `scene NAME` and `story NAME` lines. `--all` is every scene and story.
pub fn items(name: &str) -> Option<String> {
    if name != "--all" && !AREAS.iter().any(|a| a.name == name) {
        return None;
    }
    let mut out = String::new();
    for (scene, _) in super::SCENES.iter().filter(|(s, _)| *s != "story") {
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
        for (scene, _) in crate::scenes::SCENES.iter().filter(|(s, _)| *s != "story") {
            assert!(area_of_scene(scene).is_some(), "scene {scene} is in no area: add it to app/src/scenes/areas.rs");
        }
        for story in crate::stories::all() {
            assert!(area_of_story(story.group).is_some(), "story {} (group {}) is in no area", story.name, story.group);
        }
        for area in AREAS {
            for pattern in area.scenes {
                assert!(crate::scenes::SCENES.iter().any(|(s, _)| glob(pattern, s)), "area {}: no scene matches {pattern}", area.name);
            }
            for group in area.stories {
                assert!(crate::stories::all().iter().any(|s| s.group == *group), "area {}: no story is in group {group}", area.name);
            }
        }
    }

    #[test]
    fn a_pattern_is_exact_or_has_stars_for_runs() {
        assert!(glob("term-*", "term-find") && !glob("term-*", "terminal"));
        assert!(glob("*-read-diagram*", "next-read-diagram-wide") && glob("*-read-diagram*", "change-read-diagram"));
        assert!(glob("settings", "settings") && !glob("settings", "settings-terminal"));
        assert!(glob("*", "anything"));
    }
}
