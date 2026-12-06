//! The words of herdr-app's key files: what a key spelled there is as a chord.

use super::keys::chord_of;
use rune::{Chord, KeyPlatform};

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

/// The region key is the one chord that reaches the window from inside a terminal, so it must be one a terminal program never gets and the system never takes: both shipped keymaps bind both region commands in
/// `global` to a chord with Ctrl (Cmd on macOS) that the `terminal` section does not hand to the program, and no chord of the macOS file is one of the system's Ctrl+F1 to Ctrl+F8 (macOS takes Ctrl+F6, "Move
/// focus to the floating window", before the window sees it).
#[test]
fn the_region_keys_are_chords_a_terminal_does_not_get_and_macos_does_not_take() {
    use serde_json::Value;
    let files: [(&str, &str, &str); 2] = [("keys.json", include_str!("../../../app/assets/keys.json"), "ctrl"), ("keys.macos.json", include_str!("../../../app/assets/keys.macos.json"), "cmd")];
    for (name, file, modifier) in files {
        let keys: Value = serde_json::from_str(file).expect("the shipped keymap is JSON");
        let section = |s: &str| keys[s].as_object().unwrap_or_else(|| panic!("{name}: no {s} section")).clone();
        let (global, terminal) = (section("global"), section("terminal"));
        for command in ["focus.next_region", "focus.prev_region"] {
            let chords: Vec<&String> = global.iter().filter(|(_, v)| v.as_str() == Some(command)).map(|(k, _)| k).collect();
            let taken = chords.iter().find(|k| k.split('-').any(|m| m == modifier) && !terminal.contains_key(k.as_str()));
            assert!(taken.is_some(), "{name}: {command} has no {modifier} chord in global that a terminal does not take ({chords:?})");
        }
        if modifier == "cmd" {
            for (section, entries) in keys.as_object().expect("sections") {
                for chord in entries.as_object().expect("entries").keys() {
                    let mut parts: Vec<&str> = chord.split('-').collect();
                    let function = parts.pop().and_then(|k| k.strip_prefix('f')).and_then(|n| n.parse::<u8>().ok());
                    let only_ctrl = parts == ["ctrl"] || parts == ["ctrl", "shift"];
                    assert!(!(only_ctrl && function.is_some_and(|n| (1..=8).contains(&n))), "{name} {section}: {chord} is one of macOS's own Ctrl+F1 to Ctrl+F8");
                }
            }
        }
    }
}
