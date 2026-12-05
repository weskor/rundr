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
