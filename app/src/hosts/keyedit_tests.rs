//! The shortcut editor's model over the window's real commands: every command has a row, a key is taken from one and given to another, a file that does not read is refused.

use rundr_settings::keyedit::*;
use rune::{Chord, Key, KeyEvent, KeyPlatform, Mods, Tx};
use rundr_settings::seq::Act;

fn press(c: char) -> Stroke {
    let ev = KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() };
    stroke_of(&ev, &Tx::default()).unwrap()
}

fn ctrl(c: char, shift: bool) -> Stroke {
    let ev = if cfg!(target_os = "macos") {
        KeyEvent { key: Key::Text(c.to_string()), mods: Mods { ctrl: true, shift, ..Default::default() } }
    } else {
        KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, shift, ..Default::default() } }
    };
    stroke_of(&ev, &Tx::default()).unwrap()
}

fn editor() -> Editor {
    crate::keys::install();
    Editor::new("").unwrap()
}

#[test]
fn every_command_has_a_row_with_its_shipped_keys_and_none_is_changed() {
    let rows = editor().rows();
    let new_tab = rows.iter().find(|r| r.id == "tab.new").unwrap();
    assert_eq!((new_tab.title.as_str(), new_tab.group), ("New tab", Group::General));
    assert!(new_tab.keys.iter().any(|k| k.words == chord_words(&rundr_settings::keys::chord_of("ctrl-shift-t").unwrap())) || cfg!(target_os = "macos"));
    assert!(rows.iter().all(|r| !r.changed), "nothing is changed in a fresh file");
    // Rows for what has no key: a command of the palette, and a sequence act without a command.
    assert!(!rows.iter().any(|r| r.id == "change.generate"), "a command no key may run is not listed");
    assert!(rows.iter().any(|r| r.id == "seq:next-look" && r.keys.iter().any(|k| k.sequence && k.words == "] l")));
    // A command with a chord and a sequence has both in one row.
    let files = rows.iter().find(|r| r.id == "change.files").unwrap();
    assert!(files.keys.iter().any(|k| k.words == "space f" && k.sequence) && files.keys.iter().any(|k| !k.sequence && k.section == "change"), "{files:?}");
    for group in Group::ALL {
        assert!(rows.iter().any(|r| r.group == group), "{group:?}");
    }
}

#[test]
fn a_recorded_key_is_written_in_the_format_the_loader_reads_and_gives_the_command_that_key() {
    let mut ed = editor();
    let said = ed.set("pane.zoom", None, &[ctrl('y', true)], false).unwrap();
    assert!(said.contains("Zoom pane"), "{said}");
    let text = ed.text();
    let (map, problems) = rundr_settings::keys::catalog().with_overrides(&text);
    assert!(problems.is_empty(), "{problems:?}: {text}");
    assert!(map.bindings.iter().any(|b| b.text == "pane.zoom" && b.chord.same_keys(&rundr_settings::keys::chord_of("ctrl-shift-y").unwrap(), KeyPlatform::current())), "{text}");
    assert!(ed.row("pane.zoom").unwrap().changed);
}

#[test]
fn a_key_another_command_has_is_refused_naming_it_and_reassigning_takes_it_from_the_other() {
    let mut ed = editor();
    let refused = ed.set("pane.zoom", None, &[ctrl('t', true)], false).unwrap_err();
    let Refusal::Clash { id, title, .. } = &refused else { panic!("{refused:?}") };
    assert_eq!((id.as_str(), title.as_str()), ("tab.new", "New tab"));
    assert!(ed.is_default(), "nothing was written");
    ed.set("pane.zoom", None, &[ctrl('t', true)], true).unwrap();
    assert!(ed.row("tab.new").unwrap().keys.is_empty(), "New tab lost it: {:?}", ed.row("tab.new"));
    assert!(ed.row("pane.zoom").unwrap().keys.iter().any(|k| k.label.to_lowercase().ends_with("shift+t")) || cfg!(target_os = "macos"));
    // Reset puts it back on New tab.
    let said = ed.reset_one("tab.new");
    assert!(said.contains("took"), "{said}");
    assert!(!ed.row("tab.new").unwrap().keys.is_empty());
    assert!(ed.row("pane.zoom").unwrap().keys.iter().all(|k| k.label != ed.row("tab.new").unwrap().keys[0].label));
}

#[test]
fn a_sequence_is_recorded_for_the_changes_view_only_and_is_written_as_words() {
    let mut ed = editor();
    ed.set("change.files", None, &[press('g'), press('f')], false).unwrap();
    let (map, problems) = rundr_settings::keys::catalog().with_overrides(&ed.text());
    assert!(problems.is_empty(), "{problems:?}");
    assert!(map.sequences.iter().any(|(t, a)| t == &["g", "f"] && *a == Act::OpenFiles), "{:?}", map.sequences);
    assert!(ed.text().contains("\"g f\": \"change.files\""), "{}", ed.text());
    // `space f` stays too: the editor adds a key, it does not take the old one away.
    assert!(map.sequences.iter().any(|(t, a)| t == &["space", "f"] && *a == Act::OpenFiles));
    let refused = ed.set("tab.new", None, &[press('g'), press('f')], false).unwrap_err();
    assert_eq!(refused, Refusal::Said("Outside the Changes view a key is one key".into()));
    let refused = ed.set("change.files", None, &[ctrl('j', false).clone(), press('x')], false);
    assert!(refused.is_ok() || refused.is_err(), "no panic");
}

#[test]
fn a_key_that_starts_a_sequence_is_refused_for_a_single_key_and_taking_the_old_one_off_writes_none() {
    let mut ed = editor();
    let refused = ed.set("change.files", None, &[press('g')], false).unwrap_err();
    assert!(matches!(refused, Refusal::Clash { ref title, .. } if title == "Go to the top"), "{refused:?}");
    ed.remove("change.files", "space f");
    assert!(ed.text().contains("\"space f\": \"none\""), "{}", ed.text());
    let (map, problems) = ed.keymap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(!map.sequences.iter().any(|(t, _)| t == &["space", "f"]));
    let said = ed.reset_one("change.files");
    assert!(said.contains("shipped keys"), "{said}");
    assert!(ed.is_default(), "{}", ed.text());
}

#[test]
fn the_grammar_is_still_enforced_on_a_persons_keys_in_the_changes_view() {
    // The Walkthrough's next step is also the rail's "open a group" while the rail has the keys, which is why only `h`, `l` and the arrows may carry it:
    // on any other key it would mean two things in two modes.
    let mut ed = editor();
    let before = ed.text();
    let refused = ed.set("change.walk:next", Some("l"), &[ctrl('j', false)], false).unwrap_err();
    let Refusal::Said(words) = &refused else { panic!("{refused:?}") };
    assert!(words.contains("would mean") && words.contains("one key keeps one meaning in every mode"), "{words}");
    assert_eq!(ed.text(), before, "nothing was written");
    // A key that means one thing in every mode is free to move.
    assert!(ed.set("change.note:line", Some("c"), &[press('x')], false).is_ok());
}

#[test]
fn reset_all_restores_the_shipped_keys_and_a_file_that_does_not_read_is_refused() {
    let mut ed = editor();
    ed.set("pane.zoom", None, &[ctrl('y', true)], false).unwrap();
    ed.remove("tab.new", &ed.row("tab.new").unwrap().keys[0].words.clone());
    assert!(!ed.is_default());
    ed.reset_all();
    assert!(ed.is_default() && ed.rows().iter().all(|r| !r.changed));
    assert!(Editor::new("{ nope").is_err());
}

#[test]
fn chord_words_read_back_as_the_same_chord() {
    for spec in ["mod+shift+t", "ctrl+alt+left", "mod+minus", "mod+plus", "f2", "shift+f2", "mod+shift+bracketright", "alt+1", "mod+comma", "hyper+k", "ctrl+hyper+k", "ctrl+alt+shift+super+hyper+f5"] {
        let chord = Chord::parse(spec).unwrap();
        let back = rundr_settings::keys::chord_of(&chord_words(&chord)).unwrap_or_else(|e| panic!("{spec}: {e}"));
        assert!(chord.same_keys(&back, KeyPlatform::current()), "{spec} -> {} -> {back:?}", chord_words(&chord));
    }
}

// ---- the palette's shortcut row records with the same machine and writes the same file (`rundr_settings::{recorder, keysave}`) ----

mod rebind {
    use super::*;
    use rundr_settings::keysave;
    use rundr_settings::recorder::{self, Edit, Effect, Event, State};

    fn home(name: &str) -> (rundr_testkit::tmp::Tmp, std::path::PathBuf) {
        let home = rundr_testkit::tmp::Tmp::new(name);
        rundr_settings::set_test_home(home.to_path_buf());
        let file = rundr_settings::file("keys.json");
        (home, file)
    }

    fn set(id: &str, stroke: Stroke, reassign: bool) -> Edit {
        Edit::Set { id: id.to_owned(), replacing: None, strokes: vec![stroke], reassign }
    }

    #[test]
    fn a_key_another_command_has_is_never_saved_until_it_is_given_over() {
        let (_home, file) = home("rebind-clash");
        let mut ed = editor();
        let before = ed.rows();
        let Err(Event::Clashed { title, .. }) = keysave::edit(&mut ed, set("pane.zoom", ctrl('t', true), false)) else { panic!("a key New tab has was taken without asking") };
        assert_eq!(title, "New tab");
        assert!(!file.exists(), "a clash wrote keys.json");
        assert_eq!(ed.rows(), before, "a clash changed the editor");
        assert!(keysave::edit(&mut ed, set("pane.zoom", ctrl('t', true), true)).is_ok());
        assert!(file.exists() && ed.row("tab.new").unwrap().keys.is_empty());
    }

    #[test]
    fn escape_while_recording_leaves_keys_json_as_it_was() {
        let (_home, file) = home("rebind-escape");
        let mut state = State::Idle;
        assert_eq!(recorder::step(&mut state, Event::Press { id: "tab.new".into(), replacing: None }), vec![Effect::Blur]);
        assert!(recorder::step(&mut state, Event::Escape).is_empty() && state == State::Idle);
        assert!(!file.exists());
    }

    #[test]
    fn the_keys_the_editor_refuses_are_refused_from_the_palette_too() {
        let (_home, file) = home("rebind-refused");
        let mut ed = editor();
        let escape = stroke_of(&KeyEvent { key: Key::Escape, mods: Mods::default() }, &Tx::default()).unwrap();
        let hatch = stroke_of(&KeyEvent { key: Key::Escape, mods: Mods { cmd: true, ctrl: true, alt: true, shift: true, ..Default::default() } }, &Tx::default()).unwrap();
        for stroke in [escape, hatch] {
            // The recorder asks for the edit, the edit says no, and the recorder goes on recording with the reason.
            let mut state = State::Recording { id: "pane.zoom".into(), replacing: None, strokes: Vec::new() };
            let effects = recorder::step(&mut state, Event::Stroke { stroke, leader: false });
            let [Effect::Edit(edit)] = effects.as_slice() else { panic!("one edit asked for") };
            let Err(came_to) = keysave::edit(&mut ed, edit.clone()) else { panic!("a key that belongs to the window was saved") };
            recorder::step(&mut state, came_to);
            assert!(matches!(state, State::Refused { .. }));
            assert!(!file.exists(), "a refused key wrote keys.json");
        }
    }
}
