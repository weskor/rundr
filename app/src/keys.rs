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
//! elsewhere), plus rundr's own `change` section. `$RUNDR_HOME/keys.json`, when present, is merged over them: an entry replaces
//! the default for the same key, and the action `"terminal"` frees a key for the program.
//! An action is a command (`pane.split:right`: the value fills its first argument), `send:<text>`
//! (types into the focused terminal) or `terminal`. Sections other than `global`, `terminal` and `change`
//! (herdr-app's `layout:` and `mod:` ones) and commands rundr doesn't have are reported, not bound.
//!
//! The `change` section holds the Change view's single keys (`j`, `ctrl-d`, `/`); its keys that are more than one key
//! (`gg`, `]c`) are `change::keys`'s and are not remappable. Where the view has the keyboard its unmodified keys win over
//! `global`'s; with a modifier held, `global` wins.

use crate::commands;
use rune::{Chord, ChordMod, KeyEvent, KeyPlatform, Tx};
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
    /// The Change view's single keys.
    Change,
}

/// Which part of the window has the keyboard, which decides the sections a key is looked up in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// Nothing that takes keys of its own.
    Global,
    /// A terminal: its `terminal` keys come first.
    Terminal,
    /// The Change view: its `change` keys come first, for keys with no modifier.
    Change,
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

#[derive(Clone, Debug)]
pub struct Keymap {
    pub bindings: Vec<Binding>,
    /// The Change view's keys that are more than one key (`g g`, `] c`, `space f`): the shipped ones with the person's own over them. Not a
    /// `rune::Chord`, which is one key, so they are the sequencer's (`change::keys`).
    pub sequences: Vec<crate::change::keys::Seq>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap { bindings: Vec::new(), sequences: crate::change::keys::default_table() }
    }
}

/// Whether `word` is a key the sequencer can be given in a sequence (`change::keys::token_of`): one character, `space`, `escape`, `enter` or `ctrl-` and one character.
pub fn is_sequence_token(word: &str) -> bool {
    matches!(word, "space" | "escape" | "enter") || word.chars().count() == 1 || word.strip_prefix("ctrl-").is_some_and(|rest| rest.chars().count() == 1)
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

/// Whether command `name` is one a key may never run: `change.generate` (a model run that can replace a file; its bare form is refused
/// too), `change.send` (the way into sending a review to a forge, which only a button or the palette opens, and then only a preview) and any command
/// whose first argument, the one `name:value` sets, is `confirmed`, the answer to a confirmation dialog, which a key could then skip.
fn never_on_a_key(name: &str) -> bool {
    name == "change.generate" || name == "change.send" || commands::find(name).is_some_and(|c| c.args.first().is_some_and(|a| a.name == "confirmed"))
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

    /// The defaults with a person's keys.json on top; the problems with their file. An entry whose action is `none` takes the key off (a default's or
    /// another entry's), which is how a key is freed without giving it to the program. In the `change` section a key of several words (`space f`) is a
    /// sequence, and so is a key written for `seq:<name>` (an act that has no command: `change::keys::ACTS`).
    pub fn with_overrides(text: &str) -> (Keymap, Vec<String>) {
        let mut map: BTreeMap<(String, String), String> = BTreeMap::new();
        for (section, keys) in sections(DEFAULTS).expect("assets/keys.json is valid") {
            for (k, a) in keys {
                if let Some(a) = adapt(&a) {
                    map.insert((section.clone(), k), a);
                }
            }
        }
        let mut sequences = crate::change::keys::default_table();
        let mut problems = Vec::new();
        match sections(text) {
            Err(e) => problems.push(e),
            Ok(mine) => {
                for (section, keys) in mine {
                    if !matches!(section.as_str(), "global" | "terminal" | "change") {
                        problems.push(format!("{section}: rundr has the sections global, terminal and change"));
                        continue;
                    }
                    for (k, a) in keys {
                        let action = action_of(&a);
                        let words: Vec<String> = k.split_whitespace().map(str::to_owned).collect();
                        if k == ESCAPE_HATCH {
                            problems.push(format!("{ESCAPE_HATCH} is reserved for resetting rundr"));
                        } else if a == "none" {
                            if let Ok(chord) = chord_of(&k) {
                                map.retain(|(s, key), _| !(*s == section && chord_of(key).is_ok_and(|c| c.same_keys(&chord, KeyPlatform::current()))));
                            }
                            if section == "change" {
                                sequences.retain(|(tokens, _)| *tokens != words);
                            }
                        } else if section == "change" && (words.len() > 1 || a.starts_with("seq:")) {
                            let act = match a.strip_prefix("seq:") {
                                Some(name) => crate::change::keys::Act::from_name(name).ok_or_else(|| format!("{a}: no such sequence (the names are in change::keys::ACTS)")),
                                None => crate::change::keys::Act::of_command(&a).ok_or_else(|| format!("{a} has no form of several keys: bind one key to it")),
                            };
                            match act {
                                _ if words.is_empty() || words.len() > 4 || !words.iter().all(|w| is_sequence_token(w)) => problems.push(format!("{section}.{k}: a sequence is one to four keys (a character, space, enter, escape or ctrl- and a character) written with spaces between")),
                                Ok(act) => {
                                    sequences.retain(|(tokens, _)| *tokens != words);
                                    sequences.push((words, act));
                                }
                                Err(e) => problems.push(format!("{section}.{k}: {e}")),
                            }
                        } else if let Ok(Action::Command(name, _)) = &action
                            && never_on_a_key(name)
                        {
                            // Generation asks a model and can replace a file, and its `confirmed` is the answer to a dialog; sending a review is
                            // the one write to a forge: the palette and the buttons are the only ways in, never a key, in any section (the Change
                            // view lets a key it does not bind fall through to global). The same goes for any command whose shorthand argument is
                            // `confirmed`.
                            problems.push(format!("{section}.{k}: {name} is never bound to a key; use the palette or its button in the Change view"));
                        } else if let Err(e) = chord_of(&k).and(action) {
                            problems.push(format!("{section}.{k}: {e}"));
                        } else if let Ok(chord) = chord_of(&k) {
                            // An entry takes the key over from whatever else had it in the section, however the two are spelled.
                            map.retain(|(s, key), _| !(*s == section && chord_of(key).is_ok_and(|c| c.same_keys(&chord, KeyPlatform::current()))));
                            map.insert((section.clone(), k), a);
                        }
                    }
                }
            }
        }
        let (mut keymap, more) = Keymap::build(map);
        keymap.sequences = sequences;
        problems.extend(more);
        (keymap, problems)
    }

    fn build(map: BTreeMap<(String, String), String>) -> (Keymap, Vec<String>) {
        let mut problems = Vec::new();
        let mut bindings = Vec::new();
        for ((section, keys), text) in map {
            let section = match section.as_str() {
                "global" => Section::Global,
                "change" => Section::Change,
                _ => Section::Terminal,
            };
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
        (Keymap { bindings, sequences: crate::change::keys::default_table() }, problems)
    }

    /// What `ev` is bound to. The terminal section wins where a terminal has the keyboard. The change section wins over
    /// global where the Change view has it, for a key with no modifier but Shift (`j`, `G`); a key with another modifier
    /// held (`ctrl-d`) is global's if global binds it, and the view's otherwise.
    pub fn find(&self, ev: &KeyEvent, tx: &Tx, focus: Focus) -> Option<&Binding> {
        let hit = |s: Section| self.bindings.iter().find(|b| b.section == s && b.chord.matches_tx(ev, tx));
        match focus {
            Focus::Terminal => hit(Section::Terminal).or_else(|| hit(Section::Global)),
            Focus::Change => {
                let plain = |b: &&Binding| b.chord.mods_on(KeyPlatform::current()).iter().all(|m| *m == ChordMod::Shift);
                self.bindings.iter().filter(plain).find(|b| b.section == Section::Change && b.chord.matches_tx(ev, tx)).or_else(|| hit(Section::Global)).or_else(|| hit(Section::Change))
            }
            Focus::Global => hit(Section::Global),
        }
    }

    /// The key that runs `action` (`pane.split:right`), as it's drawn on this platform.
    pub fn label_for(&self, action: &str) -> Option<String> {
        let mut of = self.bindings.iter().filter(|b| b.text == action);
        // The Walkthrough's commands that are `space` keys have no single key in the keymap: their sequence (`space u`) is the label.
        of.clone().find(|b| b.section == Section::Global).or_else(|| of.next()).map(|b| b.chord.label()).or_else(|| crate::change::keys::sequence_label(action, &self.sequences))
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

    #[cfg(target_os = "macos")]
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

    /// A Ctrl+`c` key press as this platform reports it: off macOS the platform shortcut modifier is Ctrl, so it is a
    /// `Command` key with `cmd` and `ctrl`; on macOS, a typed letter with `ctrl`.
    fn ctrl(c: char, shift: bool) -> KeyEvent {
        if cfg!(target_os = "macos") {
            ev(Key::Text(c.to_string()), Mods { ctrl: true, shift, ..Default::default() })
        } else {
            ev(Key::Command(c), Mods { cmd: true, ctrl: true, shift, ..Default::default() })
        }
    }

    #[test]
    fn the_change_section_wins_over_global_for_keys_without_a_modifier_only() {
        // A person's global keys on `j` (unmodified) and on ctrl-d (modified), both also bound in the change section.
        let (map, problems) = Keymap::with_overrides(r#"{"global": {"j": "tab.next", "ctrl-d": "tab.prev"}}"#);
        assert!(problems.is_empty(), "{problems:?}");
        let tx = Tx::default();
        let found = |e: &KeyEvent, focus| map.find(e, &tx, focus).map(|b| b.text.as_str());
        let j = ev(Key::Text("j".into()), Mods::default());
        assert_eq!(found(&j, Focus::Change), Some("change.move:down"), "where the view has the keyboard its own key wins");
        assert_eq!(found(&j, Focus::Global), Some("tab.next"), "elsewhere global's does");
        assert_eq!(found(&j, Focus::Terminal), Some("tab.next"));
        assert_eq!(found(&ctrl('d', false), Focus::Change), Some("tab.prev"), "with a modifier held, global's wins even in the view");
        // Nothing global on ctrl-u or shift-g: the view's keys.
        assert_eq!(found(&ctrl('u', false), Focus::Change), Some("change.move:half-up"));
        assert_eq!(found(&ev(Key::Text("G".into()), Mods { shift: true, ..Default::default() }), Focus::Change), Some("change.move:bottom"), "Shift alone is not a modifier here");
        // The view's keys are not bound anywhere else.
        assert_eq!(found(&ctrl('u', false), Focus::Global), None);
        assert_eq!(found(&ev(Key::Text("n".into()), Mods::default()), Focus::Global), None);
        assert_eq!(found(&ev(Key::Text("n".into()), Mods::default()), Focus::Terminal), None);
    }

    #[test]
    fn both_shipped_key_files_bind_the_change_section_and_a_free_key_for_change_open() {
        for (name, text, platform) in [("keys.json", include_str!("../assets/keys.json"), KeyPlatform::Linux), ("keys.macos.json", include_str!("../assets/keys.macos.json"), KeyPlatform::Mac)] {
            let all = sections(text).unwrap();
            let change = &all["change"];
            for (keys, action) in change {
                let chord = chord_of(keys).unwrap_or_else(|e| panic!("{name}: {e}"));
                let (command, _) = commands::parse_action(action).unwrap_or_else(|e| panic!("{name}: {keys}: {e}"));
                // The view's keys run the view's commands; `?` (the keys help, in every mode) is the one other command a plain key runs.
                assert!(command.name.starts_with("change.") || (command.name == "app.help" && keys == "?"), "{name}: {keys} runs {}", command.name);
                assert_ne!(chord.key(), rune::ChordKey::Tab, "{name}: Tab is never bound");
            }
            for needed in ["j", "k", "shift-g", "ctrl-d", "ctrl-u", "/", "n", "shift-n", "enter", "1", "2", "q", "escape"] {
                assert!(change.contains_key(needed), "{name}: {needed}");
            }
            let open: Vec<&String> = all["global"].iter().filter(|(_, a)| a.as_str() == "change.open").map(|(k, _)| k).collect();
            assert_eq!(open.len(), 1, "{name}: change.open has one key");
            let chord = chord_of(open[0]).unwrap();
            let same = all["global"].keys().filter(|k| chord_of(k).unwrap().same_keys(&chord, platform)).count();
            assert_eq!(same, 1, "{name}: {} is not used for anything else", open[0]);
        }
        assert!(Keymap::defaults().label_for("change.open").is_some());
        assert!(Keymap::defaults().bindings.iter().any(|b| b.section == Section::Change));
    }

    #[test]
    fn review_11_change_generate_is_refused_on_a_key_in_every_section_so_a_plain_key_never_reaches_it() {
        for section in ["global", "terminal", "change"] {
            for action in ["change.generate", "change.generate:true"] {
                let (map, problems) = Keymap::with_overrides(&format!(r#"{{"{section}": {{"x": "{action}"}}}}"#));
                assert_eq!(problems.len(), 1, "{section} {action}: {problems:?}");
                assert!(problems[0].starts_with(&format!("{section}.x: change.generate")), "{problems:?}");
                assert!(!map.listing().iter().any(|(_, _, a)| a.starts_with("change.generate")), "{section} {action}: nothing was bound");
            }
        }
        // In the Change view a key the change section does not bind falls through to global: nothing is there to fall to.
        let (map, _) = Keymap::with_overrides(r#"{"global": {"x": "change.generate"}}"#);
        let tx = Tx::default();
        assert!(map.find(&ev(Key::Text("x".into()), Mods::default()), &tx, Focus::Change).is_none());
        // Every command whose shorthand argument is `confirmed` is held to the same rule; the others are as free as before.
        for c in commands::COMMANDS.iter().filter(|c| c.args.first().is_some_and(|a| a.name == "confirmed")) {
            let (_, problems) = Keymap::with_overrides(&format!(r#"{{"global": {{"x": "{}"}}}}"#, c.name));
            assert_eq!(problems.len(), 1, "{}: {problems:?}", c.name);
        }
        let (_, problems) = Keymap::with_overrides(r#"{"global": {"ctrl-shift-w": "tab.close"}}"#);
        assert!(problems.is_empty(), "closing a tab is still a key a person can move: {problems:?}");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn defaults_match_events_and_show_their_keys() {
        let map = Keymap::defaults();
        let tx = Tx::default();
        let hit = |e: &KeyEvent, term: bool| map.find(e, &tx, if term { Focus::Terminal } else { Focus::Global }).map(|b| b.text.as_str());
        assert_eq!(hit(&ev(Key::Command('t'), mac(true, false)), false), Some("tab.new"));
        assert_eq!(hit(&ev(Key::Command('d'), mac(true, false)), true), Some("pane.split:right"));
        assert_eq!(hit(&ev(Key::Command('d'), mac(true, true)), true), Some("pane.split:down"));
        assert_eq!(hit(&ev(Key::Command('c'), mac(true, false)), true), Some("terminal.copy"));
        assert_eq!(hit(&ev(Key::Command('c'), mac(true, false)), false), None, "terminal keys only where a terminal has the keyboard");
        assert_eq!(hit(&ev(Key::Text("a".into()), Mods::default()), true), None);
        assert_eq!(map.label_for("pane.split:right").as_deref(), Some("\u{2318}D"));
    }
}
