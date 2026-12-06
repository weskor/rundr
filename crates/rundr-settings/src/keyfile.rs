//! Key bindings in herdr-app's `keys.json` format, restricted to rundr's commands: the shipped defaults, a person's file merged over them, and what cannot be bound. The window's command table is a
//! [`Table`] the loaders ask: what an action string names, and which commands a key may never run.
//!
//! ```json
//! {
//!   "global":   { "cmd-t": "tab.new", "cmd-1": "tab.select:1" },
//!   "terminal": { "alt-left": "send:\u001bb", "cmd-c": "terminal.copy" }
//! }
//! ```
//!
//! The shipped defaults are herdr-app's (`assets/keys.macos.json`, or `assets/keys.json` elsewhere), plus rundr's own `change` section; the window hands the text over. A person's file is merged over
//! them: an entry replaces the default for the same key, and the action `"terminal"` frees a key for the program. An action is a command (`pane.split:right`: the value fills its first argument),
//! `send:<text>` (types into the focused terminal) or `terminal`. Sections other than `global`, `terminal` and `change` (herdr-app's `layout:` and `mod:` ones) and commands rundr doesn't have are
//! reported, not bound.
//!
//! The `change` section holds the Change view's single keys (`j`, `ctrl-d`, `/`); its keys that are more than one key (`gg`, `]c`) are the Change view's and are not remappable. Where the view has the
//! keyboard its unmodified keys win over `global`'s; with a modifier held, `global` wins.

use crate::keys::{Action, Binding, ESCAPE_HATCH, Keymap, Section, chord_of, is_sequence_token};
use crate::seq;
use rune::KeyPlatform;
use std::collections::BTreeMap;

/// What the loaders ask of the window's command table.
pub trait Table {
    /// The command an action string names (`pane.split:right`) and its arguments, or why it names none.
    fn parse(&self, action: &str) -> Result<(String, serde_json::Value), String>;

    /// Whether the first argument of command `name`, the one `name:value` sets, is `confirmed`: the answer to a confirmation dialog, which a key could then skip.
    fn confirmed_first(&self, name: &str) -> bool;
}

/// Whether command `name` is one a key may never run: `change.generate` (a model run that can replace a file; its bare form is refused
/// too), `change.send` (the way into sending a review to a forge, which only a button or the palette opens, and then only a preview) and any command
/// whose first argument, the one `name:value` sets, is `confirmed`, the answer to a confirmation dialog, which a key could then skip.
fn never_on_a_key(name: &str, table: &dyn Table) -> bool {
    name == "change.generate" || name == "change.send" || table.confirmed_first(name)
}

fn action_of(text: &str, table: &dyn Table) -> Result<Action, String> {
    if text == "terminal" {
        return Ok(Action::Terminal);
    }
    if let Some(s) = text.strip_prefix("send:") {
        return Ok(Action::Send(s.to_owned()));
    }
    let (name, args) = table.parse(text)?;
    Ok(Action::Command(name, args))
}

/// What herdr-app's defaults say, in rundr's words; `None`: a command rundr hasn't.
fn adapt(action: &str, table: &dyn Table) -> Option<String> {
    match action {
        "layout.toggle:sidebar" => Some("sidebar.toggle".into()),
        a if table.parse(a).is_ok() || a == "terminal" || a.starts_with("send:") => Some(a.to_owned()),
        _ => None,
    }
}

fn sections(text: &str) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// herdr-app's shipped keys, minus what rundr doesn't have.
pub fn defaults(shipped: &str, table: &dyn Table) -> Keymap {
    let mut map = BTreeMap::new();
    for (section, keys) in sections(shipped).expect("assets/keys.json is valid") {
        for (k, a) in keys {
            if let Some(a) = adapt(&a, table) {
                map.insert((section.clone(), k), a);
            }
        }
    }
    build(map, table).0
}

/// The defaults with a person's keys.json on top; the problems with their file. An entry whose action is `none` takes the key off (a default's or
/// another entry's), which is how a key is freed without giving it to the program. In the `change` section a key of several words (`space f`) is a
/// sequence, and so is a key written for `seq:<name>` (an act that has no command: `change::keys::ACTS`).
pub fn with_overrides(shipped: &str, text: &str, table: &dyn Table) -> (Keymap, Vec<String>) {
    let mut map: BTreeMap<(String, String), String> = BTreeMap::new();
    for (section, keys) in sections(shipped).expect("assets/keys.json is valid") {
        for (k, a) in keys {
            if let Some(a) = adapt(&a, table) {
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
                    let action = action_of(&a, table);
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
                        && never_on_a_key(name, table)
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
                        // A terminal with the keyboard asks its own section first: a shipped `terminal` entry that only hands the chord to the program
                        // (`"f6": "terminal"`) would keep it from the person's global binding, so the binding takes that entry with it.
                        if section == "global" {
                            map.retain(|(s, key), text| {
                                !(s == "terminal" && text == "terminal" && chord_of(key).is_ok_and(|c| c.same_keys(&chord, KeyPlatform::current())))
                            });
                        }
                        map.insert((section.clone(), k), a);
                    }
                }
            }
        }
    }
    let (mut keymap, more) = build(map, table);
    keymap.sequences = sequences;
    problems.extend(more);
    (keymap, problems)
}

fn build(map: BTreeMap<(String, String), String>, table: &dyn Table) -> (Keymap, Vec<String>) {
    let mut problems = Vec::new();
    let mut bindings = Vec::new();
    for ((section, keys), text) in map {
        let section = match section.as_str() {
            "global" => Section::Global,
            "change" => Section::Change,
            _ => Section::Terminal,
        };
        match (chord_of(&keys), action_of(&text, table)) {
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
