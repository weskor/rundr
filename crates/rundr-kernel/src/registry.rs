//! What a feature lists itself in: its commands and its palette entries, from its own `register(&mut Registry)` function. The window builds one [`Registry`] at start-up,
//! calls each feature's `register`, and reads the command table and the palette from it, so adding a feature adds no line to a table of the window.
//!
//! `scripts/guardrails.sh tables-check` reads the `register` functions of `crates/features/*` as text, as it reads the window's own tables: a command is a
//! `r.command(cmd("name", &[…], "about"))` (or `unkeyed(…)`, `internal(…)`) and a palette entry a `r.palette("Title", "action", Some("after"))`.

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

#[derive(Default)]
pub struct Registry {
    commands: Vec<Command>,
    palette: Vec<PaletteEntry>,
}

impl Registry {
    pub fn new() -> Registry {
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

    /// The commands listed, in the order they were registered.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Takes the commands out (the window keeps them for its lifetime).
    pub fn into_commands(self) -> Vec<Command> {
        self.commands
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
    fn a_registered_entry_follows_the_one_it_names_and_the_ones_after_it_follow_it_in_order() {
        let mut r = Registry::new();
        r.palette("Open in editor", "x.open", Some("b")).palette("Show in file manager", "x.open:files", Some("x.open"));
        let mut e = entries(&["a", "b", "c"]);
        r.place_palette(&mut e);
        assert_eq!(actions(&e), ["a", "b", "x.open", "x.open:files", "c"]);
    }

    #[test]
    fn an_entry_that_follows_nothing_the_palette_has_goes_last_and_ones_after_the_same_entry_keep_their_order() {
        let mut r = Registry::new();
        r.palette("One", "x.one", Some("gone")).palette("Two", "x.two", Some("a")).palette("Three", "x.three", Some("a"));
        let mut e = entries(&["a", "b"]);
        r.place_palette(&mut e);
        assert_eq!(actions(&e), ["a", "x.two", "x.three", "b", "x.one"]);
    }
}
