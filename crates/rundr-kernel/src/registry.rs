//! What a feature lists itself in: its commands, its palette entries, its scenes and stories and its `look.sh` area, from its own `register` function. The window builds one
//! [`Registry`] at start-up, calls each feature's `register`, and reads the command table, the palette, the scene and story lists and the areas from it, so adding a feature
//! adds no line to a table of the window.
//!
//! `scripts/guardrails.sh tables-check` reads the `register` functions of `crates/features/*` as text, as it reads the window's own tables: a command is a
//! `r.command(cmd("name", &[…], "about"))` (or `unkeyed(…)`, `internal(…)`), a palette entry a `r.palette("Title", "action", Some("after"))` and a scene
//! `r.scene("name", build)`.
//!
//! The registry is generic over the window's state type `H` (a scene is a `fn(&mut H)`, a feature's builds are written over its own host traits and registered as `build::<H>`)
//! and over the kind of story `S` the UI foundation defines (`rundr_ui::story::Story`), which the kernel, with no UI in it, only carries.

use crate::command::Command;

/// A palette entry a feature registered: its title, the action it runs and the entry it is listed after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry {
    pub title: &'static str,
    /// An action string: a command's name, or `name:value` (`app.open_in:files`).
    pub action: &'static str,
    /// The action of the entry this one follows, so the palette keeps its order (`None`, or one the palette does not have: at the end).
    pub after: Option<&'static str>,
}

/// An area of the window for `scripts/look.sh`: which scenes and stories show it, and which files change what it looks like (`rundr --list-areas`).
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub name: &'static str,
    pub about: &'static str,
    /// Changing a file under one of these selects the area for `look.sh --changed`.
    pub paths: &'static [&'static str],
    /// The scenes the area shows: a name is exact, or has `*` for any run of characters. A scene belongs to the first area (in registration order) that names it.
    pub scenes: &'static [&'static str],
    /// The groups of `Story::group` the area shows.
    pub stories: &'static [&'static str],
}

/// A scene: a name and the function that puts the window's state in it.
pub type Scene<H> = (&'static str, fn(&mut H));

pub struct Registry<H, S = ()> {
    commands: Vec<Command>,
    palette: Vec<PaletteEntry>,
    scenes: Vec<Scene<H>>,
    stories: Vec<S>,
    areas: Vec<Area>,
    poses: Vec<crate::poses::Pose>,
}

impl<H, S> Default for Registry<H, S> {
    fn default() -> Self {
        Registry { commands: Vec::new(), palette: Vec::new(), scenes: Vec::new(), stories: Vec::new(), areas: Vec::new(), poses: Vec::new() }
    }
}

impl<H, S> Registry<H, S> {
    pub fn new() -> Self {
        Registry::default()
    }

    /// Lists a command.
    pub fn command(&mut self, command: Command) -> &mut Self {
        self.commands.push(command);
        self
    }

    /// Lists a palette entry, `after` the entry whose action it names.
    pub fn palette(&mut self, title: &'static str, action: &'static str, after: Option<&'static str>) -> &mut Self {
        self.palette.push(PaletteEntry { title, action, after });
        self
    }

    /// Lists a scene (`rundr --scene NAME`).
    pub fn scene(&mut self, name: &'static str, build: fn(&mut H)) -> &mut Self {
        self.scenes.push((name, build));
        self
    }

    /// Lists a story (`rundr --story NAME`), after the ones listed before it: the order file (`app/src/stories/ORDER`) says the order.
    pub fn story(&mut self, story: S) -> &mut Self {
        self.stories.push(story);
        self
    }

    /// Lists an area of `look.sh`.
    pub fn area(&mut self, area: Area) -> &mut Self {
        self.areas.push(area);
        self
    }

    /// Lists a pose (`rundr --pose scene@label`): a scene and the input that brings it to a state under the pointer or the keyboard. It belongs to the area of its scene.
    pub fn pose(&mut self, pose: crate::poses::Pose) -> &mut Self {
        self.poses_from(&[pose])
    }

    /// Lists a feature's own poses (its `poses.rs`), beside its scenes.
    pub fn poses_from(&mut self, poses: &[crate::poses::Pose]) -> &mut Self {
        for pose in poses {
            debug_assert!(pose.well_named() && !self.poses.iter().any(|p| p.name() == pose.name()), "pose {} is badly named or listed twice", pose.name());
        }
        self.poses.extend_from_slice(poses);
        self
    }

    /// The poses listed, in the order they were registered.
    pub fn poses(&self) -> &[crate::poses::Pose] {
        &self.poses
    }

    /// The commands listed, in the order they were registered.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The scenes listed, in the order they were registered.
    pub fn scenes(&self) -> &[Scene<H>] {
        &self.scenes
    }

    /// The stories listed, in the order they were registered.
    pub fn stories(&self) -> &[S] {
        &self.stories
    }

    /// The areas listed, in the order they were registered.
    pub fn areas(&self) -> &[Area] {
        &self.areas
    }

    /// The registered entries put into `entries` (`(title, action)`, the window's own): each after the entry its `after` names (and after the registered ones that already
    /// follow it, so entries after the same one keep their registration order); one whose `after` is not there is added at the end.
    pub fn place_palette(&self, entries: &mut Vec<(String, String)>) {
        let mut placed: Vec<&'static str> = Vec::new();
        for e in &self.palette {
            let mut at = e.after.and_then(|after| entries.iter().position(|(_, action)| action == after)).map_or(entries.len(), |i| i + 1);
            while at < entries.len() && placed.contains(&entries[at].1.as_str()) {
                at += 1;
            }
            entries.insert(at, (e.title.to_owned(), e.action.to_owned()));
            placed.push(e.action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(actions: &[&str]) -> Vec<(String, String)> {
        actions.iter().map(|a| (a.to_uppercase(), (*a).to_owned())).collect()
    }

    fn actions(entries: &[(String, String)]) -> Vec<&str> {
        entries.iter().map(|(_, a)| a.as_str()).collect()
    }

    #[test]
    fn an_entry_that_follows_nothing_the_palette_has_goes_last_and_ones_after_the_same_entry_keep_their_order() {
        let mut r: Registry<()> = Registry::new();
        r.palette("One", "x.one", Some("gone")).palette("Two", "x.two", Some("a")).palette("Three", "x.three", Some("a"));
        let mut e = entries(&["a", "b"]);
        r.place_palette(&mut e);
        assert_eq!(actions(&e), ["a", "x.two", "x.three", "b", "x.one"]);
    }
}
