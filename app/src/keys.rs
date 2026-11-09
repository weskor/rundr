//! Key bindings in herdr-app's `keys.json` format, restricted to rundr's commands.
//!
//! ```json
//! {
//!   "global":   { "cmd-t": "tab.new", "cmd-1": "tab.select:1" },
//!   "terminal": { "alt-left": "send:\u001bb", "cmd-c": "terminal.copy" }
//! }
//! ```
//!
//! The shipped defaults are herdr-app's (`assets/keys.macos.json`, or `assets/keys.json`
//! elsewhere). `$RUNDR_HOME/keys.json`, when present, is merged over them: an entry replaces
//! the default for the same key, and the action `"terminal"` frees a key for the program.
//! An action is a command (`pane.split:right`: the value fills its first argument), `send:<text>`
//! (types into the focused terminal) or `terminal`. Sections other than `global` and `terminal`
//! (herdr-app's `layout:` and `mod:` ones) and commands rundr doesn't have are reported, not bound.

use crate::commands;
use rune::{Chord, KeyEvent, Tx};
use std::collections::BTreeMap;

/// The reserved shortcut that sets keys.json and the view aside.
pub const ESCAPE_HATCH: &str = "ctrl-alt-shift-escape";

#[cfg(target_os = "macos")]
const DEFAULTS: &str = include_str!("../assets/keys.macos.json");
#[cfg(not(target_os = "macos"))]
const DEFAULTS: &str = include_str!("../assets/keys.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Global,
    Terminal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A command name and its JSON arguments.
    Command(String, serde_json::Value),
    /// Text typed into the focused terminal.
    Send(String),
    /// The program gets the key: off where this section applies.
    Terminal,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub section: Section,
    /// The action string as written (`pane.split:right`).
    pub text: String,
    pub chord: Chord,
    pub action: Action,
}

#[derive(Clone, Debug, Default)]
pub struct Keymap {
    pub bindings: Vec<Binding>,
}

/// herdr-app's key words as a rune chord: `cmd-shift-]` is `cmd+shift+]`.
pub fn chord_of(keys: &str) -> Result<Chord, String> {
    let lower = keys.to_ascii_lowercase();
    // The key is whatever follows the last separator that isn't part of the key itself: `cmd--`, `ctrl-+`.
    let (mods, key) = match lower.rfind('-') {
        Some(i) if i + 1 == lower.len() && i > 0 => (&lower[..i - 1], "-"),
        Some(0) if lower.len() == 1 => ("", "-"),
        Some(i) => (&lower[..i], &lower[i + 1..]),
        None => ("", lower.as_str()),
    };
    let mut parts: Vec<String> = mods.split('-').filter(|m| !m.is_empty()).map(str::to_owned).collect();
    let key = match key {
        "-" => "minus",
        "+" => "plus",
        "?" => {
            if !parts.iter().any(|p| p == "shift") {
                parts.push("shift".into());
            }
            "/"
        }
        "pgup" => "pageup",
        "pgdn" => "pagedown",
        k => k,
    };
    parts.push(key.to_owned());
    Chord::parse(&parts.join("+")).map_err(|e| format!("{keys}: {e}"))
}

fn action_of(text: &str) -> Result<Action, String> {
    if text == "terminal" {
        return Ok(Action::Terminal);
    }
    if let Some(s) = text.strip_prefix("send:") {
        return Ok(Action::Send(s.to_owned()));
    }
    let (c, args) = commands::parse_action(text)?;
    Ok(Action::Command(c.name.to_owned(), args))
}

/// What herdr-app's defaults say, in rundr's words; `None`: a command rundr hasn't.
fn adapt(action: &str) -> Option<String> {
    match action {
        "layout.toggle:sidebar" => Some("sidebar.toggle".into()),
        a if commands::parse_action(a).is_ok() || a == "terminal" || a.starts_with("send:") => Some(a.to_owned()),
        _ => None,
    }
}

fn sections(text: &str) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

impl Keymap {
    /// herdr-app's shipped keys, minus what rundr doesn't have.
    pub fn defaults() -> Keymap {
        let mut map = BTreeMap::new();
        for (section, keys) in sections(DEFAULTS).expect("assets/keys.json is valid") {
            for (k, a) in keys {
                if let Some(a) = adapt(&a) {
                    map.insert((section.clone(), k), a);
                }
            }
        }
        Keymap::build(map).0
    }

    /// The defaults with a person's keys.json on top; the problems with their file.
    pub fn with_overrides(text: &str) -> (Keymap, Vec<String>) {
        let mut map: BTreeMap<(String, String), String> = BTreeMap::new();
        for (section, keys) in sections(DEFAULTS).expect("assets/keys.json is valid") {
            for (k, a) in keys {
                if let Some(a) = adapt(&a) {
                    map.insert((section.clone(), k), a);
                }
            }
        }
        let mut problems = Vec::new();
        match sections(text) {
            Err(e) => problems.push(e),
            Ok(mine) => {
                for (section, keys) in mine {
                    if section != "global" && section != "terminal" {
                        problems.push(format!("{section}: rundr has the sections global and terminal"));
                        continue;
                    }
                    for (k, a) in keys {
                        if k == ESCAPE_HATCH {
                            problems.push(format!("{ESCAPE_HATCH} is reserved for resetting rundr"));
                        } else if let Err(e) = chord_of(&k).and_then(|_| action_of(&a)) {
                            problems.push(format!("{section}.{k}: {e}"));
                        } else {
                            map.insert((section.clone(), k), a);
                        }
                    }
                }
            }
        }
        let (keymap, more) = Keymap::build(map);
        problems.extend(more);
        (keymap, problems)
    }

    fn build(map: BTreeMap<(String, String), String>) -> (Keymap, Vec<String>) {
        let mut problems = Vec::new();
        let mut bindings = Vec::new();
        for ((section, keys), text) in map {
            let section = if section == "global" { Section::Global } else { Section::Terminal };
            match (chord_of(&keys), action_of(&text)) {
                (Ok(chord), Ok(action)) => {
                    // Off globally: simply not bound.
                    if action == Action::Terminal && section == Section::Global {
                        continue;
                    }
                    bindings.push(Binding { section, text, chord, action });
                }
                (Err(e), _) | (_, Err(e)) => problems.push(e),
            }
        }
        (Keymap { bindings }, problems)
    }

    /// What `ev` is bound to. The terminal section wins where a terminal has the keyboard.
    pub fn find(&self, ev: &KeyEvent, tx: &Tx, in_terminal: bool) -> Option<&Binding> {
        let hit = |s: Section| self.bindings.iter().find(|b| b.section == s && b.chord.matches_tx(ev, tx));
        if in_terminal {
            if let Some(b) = hit(Section::Terminal) {
                return Some(b);
            }
        }
        hit(Section::Global)
    }

    /// The key that runs `action` (`pane.split:right`), as it's drawn on this platform.
    pub fn label_for(&self, action: &str) -> Option<String> {
        let mut of = self.bindings.iter().filter(|b| b.text == action);
        of.clone().find(|b| b.section == Section::Global).or_else(|| of.next()).map(|b| b.chord.label())
    }

    /// Every binding as (section, label, action text), for the keys help.
    pub fn listing(&self) -> Vec<(Section, String, String)> {
        self.bindings.iter().map(|b| (b.section, b.chord.label(), b.text.clone())).collect()
    }
}

/// Reads `$RUNDR_HOME/keys.json` over the defaults.
pub fn load() -> (Keymap, Vec<String>) {
    match std::fs::read_to_string(crate::settings::file("keys.json")) {
        Ok(text) => Keymap::with_overrides(&text),
        Err(_) => (Keymap::defaults(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Key, KeyPlatform, Mods};

    fn ev(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    fn mac(cmd: bool, shift: bool) -> Mods {
        Mods { cmd, logo: cmd, shift, ..Default::default() }
    }

    #[test]
    fn herdr_key_words_become_chords() {
        for (keys, shown) in [
            ("cmd-t", "mod+t"),
            ("ctrl-shift-t", "ctrl+shift+t"),
            ("cmd-shift-]", "mod+shift+]"),
            ("cmd--", "mod+minus"),
            ("ctrl-+", "ctrl+plus"),
            ("alt-left", "alt+left"),
            ("cmd-shift-enter", "mod+shift+enter"),
            ("f2", "f2"),
            ("shift-f2", "shift+f2"),
            ("cmd-alt-shift-left", "mod+alt+shift+left"),
            ("ctrl-shift-?", "ctrl+shift+/"),
            ("ctrl-pageup", "ctrl+pageup"),
        ] {
            let chord = chord_of(keys).unwrap_or_else(|e| panic!("{keys}: {e}"));
            let again = Chord::parse(shown).unwrap();
            assert!(chord.same_keys(&again, KeyPlatform::Mac) || chord.same_keys(&again, KeyPlatform::Linux), "{keys}");
        }
        assert!(chord_of("cmd-nonsense").is_err());
    }

    #[test]
    fn the_shipped_defaults_parse_and_leave_out_mods() {
        let map = Keymap::defaults();
        assert!(map.bindings.len() > 40);
        let texts: Vec<&str> = map.bindings.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"sidebar.toggle") && texts.contains(&"pane.split:right") && texts.contains(&"tab.select:3"));
        assert!(texts.iter().all(|t| !t.starts_with("layout.") && !t.starts_with("mod.")));
        // Every binding runs a known command, types text, or frees a key.
        for b in &map.bindings {
            assert!(matches!(&b.action, Action::Command(n, _) if commands::find(n).is_some()) || matches!(b.action, Action::Send(_)) || b.section == Section::Terminal);
        }
    }

    #[test]
    fn a_persons_file_merges_over_the_defaults_and_reports_what_cannot_bind() {
        let text = r#"{
            "global": {"ctrl-j": "tab.next", "cmd-t": "terminal.open", "ctrl-alt-shift-escape": "app.quit", "ctrl-k": "layout.switch"},
            "layout:x": {"ctrl-l": "tab.next"},
            "terminal": {"cmd-c": "terminal"}
        }"#;
        let (map, problems) = Keymap::with_overrides(text);
        let find = |keys: &str, section| {
            let wanted = chord_of(keys).unwrap();
            map.bindings.iter().find(|b| b.section == section && (b.chord.same_keys(&wanted, KeyPlatform::Mac) || b.chord.same_keys(&wanted, KeyPlatform::Linux)))
        };
        assert_eq!(find("ctrl-j", Section::Global).unwrap().text, "tab.next");
        assert_eq!(find("cmd-t", Section::Global).map(|b| b.text.as_str()), Some("terminal.open"), "an entry replaces the default");
        assert_eq!(find("cmd-c", Section::Terminal).unwrap().action, Action::Terminal);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("reserved")));
        assert!(problems.iter().any(|p| p.contains("layout.switch")));
        assert!(problems.iter().any(|p| p.contains("layout:x")));
        assert!(Keymap::with_overrides("{").1[0].contains("EOF") || !Keymap::with_overrides("{").1.is_empty());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn defaults_match_events_and_show_their_keys() {
        let map = Keymap::defaults();
        let tx = Tx::default();
        let hit = |e: &KeyEvent, term| map.find(e, &tx, term).map(|b| b.text.as_str());
        assert_eq!(hit(&ev(Key::Command('t'), mac(true, false)), false), Some("tab.new"));
        assert_eq!(hit(&ev(Key::Command('d'), mac(true, false)), true), Some("pane.split:right"));
        assert_eq!(hit(&ev(Key::Command('d'), mac(true, true)), true), Some("pane.split:down"));
        assert_eq!(hit(&ev(Key::Command('c'), mac(true, false)), true), Some("terminal.copy"));
        assert_eq!(hit(&ev(Key::Command('c'), mac(true, false)), false), None, "terminal keys only where a terminal has the keyboard");
        assert_eq!(hit(&ev(Key::Text("a".into()), Mods::default()), true), None);
        assert_eq!(map.label_for("pane.split:right").as_deref(), Some("\u{2318}D"));
    }
}
