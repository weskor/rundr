//! The window's areas that name no state of it, for `scripts/look.sh`: the tables of the areas that come before and after the features' (`app/src/scenes/areas.rs` registers them with the window's developer-only
//! `perf` area), and how a scene or a story is held to an area. A scene belongs to the first area (in registration order) that names it; a name is exact, or has `*` for any run of characters.

use crate::registry::Area;

/// The areas that come before the features' (a scene belongs to the first area that names it: the narrow ones first).
pub const FIRST: &[Area] = &[
    Area { name: "terminal", about: "the terminal: paste and link confirmations, find, prompt marks", paths: &["crates/rundr-term/", "crates/features/terminal-safety/", "app/src/term", "app/src/paste.rs", "app/src/starts/", "crates/rundr-core/src/start"], scenes: &["term-*"], stories: &[] },
    Area {
        name: "dialogs",
        about: "dialogs, sheets and menus: confirmations, sends, composers, worktree, open in, machines",
        paths: &["crates/rundr-ui/src/dialog.rs", "crates/features/open-in/", "app/src/hosts/", "app/src/open_in", "app/src/requests/", "app/src/overlay/", "app/src/menus.rs", "app/src/machine_add"],
        scenes: &["confirm", "add-machine", "machines", "openin-*", "send-refused-*", "change-compose", "change-send-review", "change-confirm", "change-ask", "change-instructions-dialog", "tell-*"],
        stories: &["Menus and overlays"],
    },
];


/// The areas that follow the features': the window's own tools and pages, then the catch-all `shell`.
pub const LAST: &[Area] = &[
    Area { name: "settings", about: "the Settings page", paths: &["crates/features/settings/", "app/src/settings_page/", "crates/rundr-settings/", "app/src/theme_picker.rs"], scenes: &["settings*"], stories: &[] },
    Area { name: "automations", about: "the Automations page", paths: &["crates/features/automations-ui/", "app/src/automations", "app/src/scenes/automations.rs", "app/src/scenes/automations_pump.rs", "crates/rundr-automations/", "crates/rundr-service/"], scenes: &["automations*"], stories: &["Automations"] },
    Area {
        name: "shell",
        about: "the window: titlebar, tabs, sidebar, panes, palette, toasts, empty states, agents",
        paths: &["app/src/views/", "app/src/nav", "app/src/spaces.rs", "app/src/narrow", "app/src/drag", "app/src/toasts.rs", "app/src/boot/", "app/src/scenes/boot.rs", "app/src/activity.rs", "crates/rundr-ui/", "crates/rundr-core/", "docs/design-system.md"],
        scenes: &["*"],
        stories: &["Controls", "Status", "Pieces"],
    },
];

/// Whether `name` matches `pattern`: exact, with `*` for any run of characters.
pub fn glob(pattern: &str, name: &str) -> bool {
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

/// The area of `areas` a scene belongs to: the first that names it.
pub fn area_of_scene(areas: &[Area], scene: &str) -> Option<&'static str> {
    areas.iter().find(|a| a.scenes.iter().any(|p| glob(p, scene))).map(|a| a.name)
}

/// The area of `areas` a story belongs to: the one that names its group.
pub fn area_of_story(areas: &[Area], group: &str) -> Option<&'static str> {
    areas.iter().find(|a| a.stories.contains(&group)).map(|a| a.name)
}

/// What `--list-areas` prints: a line for each area, tab separated: its name, what it is, the path prefixes.
pub fn list(areas: &[Area]) -> String {
    areas.iter().map(|a| format!("{}\t{}\t{}\n", a.name, a.about, a.paths.join(" "))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_is_exact_or_has_stars_for_runs() {
        assert!(glob("term-*", "term-find") && !glob("term-*", "terminal"));
        assert!(glob("*-read-diagram*", "change-read-diagram-wide") && glob("*-read-diagram*", "change-read-diagram"));
        assert!(glob("settings", "settings") && !glob("settings", "settings-terminal"));
        assert!(glob("*", "anything"));
    }
}
