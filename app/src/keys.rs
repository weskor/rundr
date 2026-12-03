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



#[cfg(target_os = "macos")]
const DEFAULTS: &str = include_str!("../assets/keys.macos.json");
#[cfg(not(target_os = "macos"))]
const DEFAULTS: &str = include_str!("../assets/keys.json");

use crate::commands;
use rundr_settings::keys::{Action, Binding, ESCAPE_HATCH, Keymap, Section, chord_of, is_sequence_token};
use rundr_settings::seq;
use rune::KeyPlatform;
use std::collections::BTreeMap;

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
    build(map).0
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
    let mut sequences = seq::default_table();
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
                            Some(name) => seq::Act::from_name(name).ok_or_else(|| format!("{a}: no such sequence (the names are in change::keys::ACTS)")),
                            None => seq::Act::of_command(&a).ok_or_else(|| format!("{a} has no form of several keys: bind one key to it")),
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
    let (mut keymap, more) = build(map);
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
    (Keymap { bindings, sequences: seq::default_table() }, problems)
}
/// The commands as the shortcut editor reads them (`rundr_settings::keys::Catalog`): this file's loaders over the window's command table and its palette.
struct Catalog;

impl rundr_settings::keys::Catalog for Catalog {
    fn defaults(&self) -> Keymap {
        defaults()
    }

    fn with_overrides(&self, text: &str) -> (Keymap, Vec<String>) {
        with_overrides(text)
    }

    fn palette_entries(&self) -> Vec<(String, String)> {
        commands::palette_entries()
    }

    fn keyable(&self, action: &str) -> bool {
        commands::parse_action(action).is_ok_and(|(c, _)| c.keyable())
    }
}

/// Puts the window's catalog where the shortcut editor finds it; the window does it before it reads the keys, a test of the editor before it opens one.
pub fn install() {
    rundr_settings::keys::install(&Catalog);
}

/// Reads `$RUNDR_HOME/keys.json` over the defaults.
pub fn load() -> (Keymap, Vec<String>) {
    install();
    match std::fs::read_to_string(rundr_settings::file("keys.json")) {
        Ok(text) => with_overrides(&text),
        Err(_) => (defaults(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_settings::keys::Focus;
    use rune::{Chord, Key, KeyEvent, KeyPlatform, Mods, Tx};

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
        let map = defaults();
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
        let (map, problems) = with_overrides(text);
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
        assert!(with_overrides("{").1[0].contains("EOF") || !with_overrides("{").1.is_empty());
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
        let (map, problems) = with_overrides(r#"{"global": {"j": "tab.next", "ctrl-d": "tab.prev"}}"#);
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
    fn review_11_change_generate_is_refused_on_a_key_in_every_section_so_a_plain_key_never_reaches_it() {
        for section in ["global", "terminal", "change"] {
            for action in ["change.generate", "change.generate:true"] {
                let (map, problems) = with_overrides(&format!(r#"{{"{section}": {{"x": "{action}"}}}}"#));
                assert_eq!(problems.len(), 1, "{section} {action}: {problems:?}");
                assert!(problems[0].starts_with(&format!("{section}.x: change.generate")), "{problems:?}");
                assert!(!map.listing().iter().any(|(_, _, a)| a.starts_with("change.generate")), "{section} {action}: nothing was bound");
            }
        }
        // In the Change view a key the change section does not bind falls through to global: nothing is there to fall to.
        let (map, _) = with_overrides(r#"{"global": {"x": "change.generate"}}"#);
        let tx = Tx::default();
        assert!(map.find(&ev(Key::Text("x".into()), Mods::default()), &tx, Focus::Change).is_none());
        // Every command whose shorthand argument is `confirmed` is held to the same rule; the others are as free as before.
        for c in commands::all().filter(|c| c.args.first().is_some_and(|a| a.name == "confirmed")) {
            let (_, problems) = with_overrides(&format!(r#"{{"global": {{"x": "{}"}}}}"#, c.name));
            assert_eq!(problems.len(), 1, "{}: {problems:?}", c.name);
        }
        let (_, problems) = with_overrides(r#"{"global": {"ctrl-shift-w": "tab.close"}}"#);
        assert!(problems.is_empty(), "closing a tab is still a key a person can move: {problems:?}");
    }

}