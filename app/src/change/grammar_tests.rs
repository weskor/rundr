//! The keyboard grammar (`grammar.rs`): a key means one thing wherever it does anything, the table is built from the real bindings, every sequence is
//! reachable where it is bound, and the footers show only keys the place has.

use super::grammar::{self, Place, Row, feeds, groups, honours, walk_key};
use super::keys::{Act, BINDINGS};
use super::tests::{press, scene};
use crate::keys::{Keymap, chord_of};
use crate::settings::WalkLayout;
use rune::Tx;
use std::collections::BTreeSet;

fn table() -> Vec<Row> {
    grammar::rows(&Keymap::defaults())
}

/// A keymap key as the table spells it.
fn label(key: &str) -> String {
    chord_of(key).unwrap().label()
}

fn places_of(table: &[Row], keys: &str) -> Vec<Place> {
    table.iter().filter(|r| r.keys == keys).map(|r| r.place).collect()
}

/// The keys that are allowed two meanings, with the reason: `h`, `l` and the arrows are the steps' previous and next in the Walkthrough, and open and
/// close a group of The rest in Review while the steps rail has the keys (they move in the list that has them, as `j` and `k` do).
const TWO_MEANINGS: [&str; 4] = ["h", "l", "left", "right"];

#[test]
fn no_key_has_two_meanings_across_the_places() {
    let table = table();
    let allowed: Vec<String> = TWO_MEANINGS.iter().map(|k| label(k)).collect();
    let keys: BTreeSet<&str> = table.iter().map(|r| r.keys.as_str()).collect();
    for key in keys {
        let meanings: BTreeSet<&str> = table.iter().filter(|r| r.keys == key).map(|r| r.about).collect();
        if allowed.iter().any(|a| a == key) {
            assert!(meanings.len() > 1, "{key} is in the list of keys with two meanings and has one: take it off the list");
        } else {
            assert_eq!(meanings.len(), 1, "{key} means more than one thing across the modes: {meanings:?}");
        }
    }
}

#[test]
fn the_table_is_built_from_the_real_bindings_and_says_where_each_key_is_bound() {
    let table = table();
    let at = |key: &str| places_of(&table, &label(key));
    let seq = |keys: &str| places_of(&table, keys);
    let all = Place::ALL.to_vec();
    // The leader is never play or pause: `space` alone is nothing in any place.
    assert!(places_of(&table, "space").is_empty() && places_of(&table, &label("space")).is_empty());
    assert_eq!(at("p"), [Place::Read, Place::Play], "p plays and pauses in the Walkthrough only");
    assert_eq!(at("n"), [Place::Review], "n is the next match: Review only (the Walkthrough has no search)");
    assert_eq!(at("shift-n"), [Place::Review]);
    assert_eq!(at("o"), [Place::Overview], "o opens the request, in the Overview only");
    assert_eq!(at("m"), [Place::Review], "m marks the hunk viewed: nothing in the Walkthrough");
    assert_eq!(at("shift-m"), [Place::Review]);
    assert_eq!(at("enter"), all);
    assert_eq!(at("?"), all, "? opens the keys help from every mode");
    assert_eq!(at("1"), all);
    assert_eq!(at("q"), all);
    assert_eq!(at("a"), [Place::Review, Place::Read], "a asks, where there is a line to ask about");
    assert_eq!(at("c"), [Place::Review, Place::Read]);
    assert_eq!(at("shift-v"), [Place::Review], "V selects lines in Review: it is not the layout's key");
    assert!(at("v").is_empty() && at("s").is_empty() && at("d").is_empty(), "v, s and d are no single keys any more: the layout, the steps and the Map are `space` keys");
    assert_eq!(at("r"), [Place::Read, Place::Play]);
    assert_eq!(at("0"), [Place::Play]);
    assert_eq!(seq("space s"), [Place::Review, Place::Read, Place::Play], "the steps list, wherever there are steps");
    assert_eq!(seq("space p"), [Place::Read, Place::Play], "the layout, Read | Play: `space v` is Review's split view");
    assert_eq!(seq("space v"), [Place::Review]);
    assert_eq!(seq("space u"), [Place::Read, Place::Play], "mute");
    assert_eq!(seq("space m"), [Place::Read], "the Map is the Read layout's");
    assert_eq!(seq("space c"), all, "the source picker is the header's");
    assert_eq!(seq("space r"), all, "the notices chip");
    assert_eq!(seq("d d"), [Place::Review, Place::Read], "a note is deleted the same way in Read");
    assert!(seq("space a").is_empty(), "a is the only ask key");
    assert_eq!(seq("space n"), [Place::Review]);
    assert_eq!(seq("] d"), [Place::Review, Place::Overview]);
    // The same wording wherever a key is bound, so the help can list it once.
    assert_eq!(table.iter().find(|r| r.keys == label("enter") && r.place == Place::Play).map(|r| r.about), table.iter().find(|r| r.keys == label("enter") && r.place == Place::Review).map(|r| r.about));
}

#[test]
fn every_sequence_is_fed_to_the_sequencer_where_it_is_bound_and_no_single_key_hides_behind_one() {
    let table = table();
    for place in Place::ALL {
        for (sequence, act) in BINDINGS {
            if honours(place, *act) {
                assert!(feeds(place, sequence[0], false), "{sequence:?} does something in {place:?} and its first key is not given to the sequencer there");
            }
        }
        // A key that starts a sequence there is not also a single key there: the sequencer would take it first.
        let firsts: BTreeSet<&str> = BINDINGS.iter().filter(|(_, act)| honours(place, *act)).map(|(s, _)| s[0]).collect();
        for row in table.iter().filter(|r| r.place == place && !r.keys.contains(' ')) {
            assert!(!firsts.contains(row.keys.to_lowercase().as_str()) || BINDINGS.iter().any(|(s, _)| s.len() == 1 && s[0] == row.keys), "{} is a single key and starts a sequence in {place:?}", row.keys);
        }
    }
    // After `space` every key is swallowed in all of them, and a sequence in progress is always fed.
    for place in Place::ALL {
        assert!(feeds(place, "space", false) && feeds(place, "anything", true), "{place:?}");
    }
    assert!(!feeds(Place::Play, "g", false) && !feeds(Place::Overview, "d", false), "a key that starts nothing in a place is the keymap's there");
}

#[test]
fn the_player_keys_are_the_walkthroughs_and_the_overview_has_o() {
    for place in [Place::Read, Place::Play] {
        for to in ["play", "next", "previous", "replay", "faster", "slower", "mute", "layout", "steps"] {
            assert!(walk_key(place, to).is_some(), "{to} in {place:?}");
        }
        assert!(walk_key(place, "open").is_none() && walk_key(place, "here").is_none(), "o and w are not the player's");
    }
    assert!(walk_key(Place::Read, "map").is_some() && walk_key(Place::Play, "map").is_none());
    assert!(walk_key(Place::Play, "recentre").is_some() && walk_key(Place::Read, "recentre").is_none());
    assert_eq!(walk_key(Place::Overview, "open"), Some("Open the request in the browser"));
    assert!(walk_key(Place::Overview, "play").is_none() && walk_key(Place::Review, "play").is_none());
    assert!(walk_key(Place::Review, "here").is_some());
    assert!(!honours(Place::Read, Act::SearchNext) && !honours(Place::Play, Act::SearchNext) && !honours(Place::Overview, Act::MarkHunk));
}

#[test]
fn the_help_lists_what_is_the_same_everywhere_once_and_each_mode_s_own_keys_under_it() {
    let table = table();
    let groups = groups(&table);
    let everywhere: Vec<&str> = groups.everywhere.iter().map(|(k, _)| k.as_str()).collect();
    for key in ["j", "k", "?", "q", "1", "2", "3"] {
        assert!(everywhere.contains(&label(key).as_str()), "{key} in Everywhere: {everywhere:?}");
    }
    for key in ["space c", "space r"] {
        assert!(everywhere.contains(&key), "{key} in Everywhere");
    }
    assert!(!everywhere.contains(&label("p").as_str()) && !everywhere.contains(&label("n").as_str()), "p and n are one mode's");
    let mode = |name: &str| groups.modes.iter().find(|(m, _)| *m == name).map(|(_, rows)| rows.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>()).unwrap();
    assert!(mode("Walkthrough").contains(&label("p").as_str()) && mode("Walkthrough").contains(&"space m") && mode("Walkthrough").contains(&"space u"));
    assert!(mode("Review").contains(&label("n").as_str()) && mode("Review").contains(&"space v"));
    assert!(mode("Overview").contains(&label("o").as_str()));
    // A key that means the same in the two layouts of the Walkthrough is listed once there.
    let p = mode("Walkthrough").iter().filter(|k| **k == label("p")).count();
    assert_eq!(p, 1);
    // No row is in Everywhere and in a mode's list.
    for key in &everywhere {
        assert!(groups.modes.iter().all(|(_, rows)| rows.iter().all(|(k, _)| k != key)), "{key} is listed twice");
    }
}

// ---- the footers --------------------------------------------------------------------------------------------------------------------------

/// The keys a hint starts with: single characters (and `Enter`, `Escape`) up to the first word.
fn leading_keys(hint: &str) -> Vec<&str> {
    hint.split(' ').take_while(|w| w.chars().count() == 1 || matches!(*w, "Enter" | "Escape")).collect()
}

/// Whether `keys` (a hint's leading keys) are bound in `place`: as one sequence, or each as a key of its own.
fn bound(table: &[Row], place: Place, keys: &[&str]) -> bool {
    let key = |k: &str| match k {
        "Enter" => label("enter"),
        "Escape" => label("escape"),
        k if k.chars().all(|c| c.is_ascii_uppercase()) && k.len() == 1 => label(&format!("shift-{}", k.to_lowercase())),
        k => label(k),
    };
    let has = |keys: &str| table.iter().any(|r| r.place == place && r.keys == keys);
    has(&keys.join(" ")) || keys.iter().all(|k| has(&key(k)) || has(k))
}

#[test]
fn every_hint_of_every_footer_names_keys_the_place_has_and_there_are_at_most_three_before_all_keys() {
    let table = table();
    // Review: the cursor on every kind of row of the scene, with and without a search.
    let mut s = scene("hints-review", "change-review");
    let rows = s.changes["sp1"].rows.len();
    let mut seen = BTreeSet::new();
    for query in ["", "parse"] {
        s.changes.get_mut("sp1").unwrap().search.query = query.to_owned();
        for i in 0..rows {
            s.changes.get_mut("sp1").unwrap().cursor = i;
            let hints = s.changes["sp1"].hints();
            assert!(hints.len() <= 3, "row {i}: {hints:?}");
            for hint in hints {
                let keys = leading_keys(&hint);
                assert!(keys.is_empty() || bound(&table, Place::Review, &keys), "row {i}: {hint:?} names keys Review does not have: {keys:?}");
                seen.insert(hint);
            }
        }
    }
    assert!(seen.len() > 8, "the scene has many kinds of row: {seen:?}");
    // The Walkthrough, both layouts, on a step and on the closing page.
    for (layout, place) in [(WalkLayout::Read, Place::Read), (WalkLayout::Play, Place::Play)] {
        let mut s = scene("hints-walk", "change-walk");
        s.settings.walk_layout = layout;
        for step in 0..3 {
            for closing in [false, true] {
                let v = s.changes.get_mut("sp1").unwrap();
                v.walk.goto(step, super::walk::Arrival::Manual, 0.0);
                if closing {
                    v.walk.close();
                }
                let hints = super::player::walk_hints(&s, &s.changes["sp1"]);
                assert!(!hints.is_empty() && hints.len() <= 3, "{place:?} step {step} closing {closing}: {hints:?}");
                for hint in hints {
                    let keys = leading_keys(hint);
                    assert!(!keys.is_empty() && bound(&table, place, &keys), "{place:?}: {hint:?} names keys it has not: {keys:?}");
                }
            }
        }
    }
}

#[test]
fn the_footer_says_p_where_there_is_a_voice_to_play_and_not_where_there_is_none() {
    let mut s = scene("hints-voice", "change-walk");
    s.settings.walk_layout = WalkLayout::Read;
    assert!(!s.speech.available());
    let hints = super::player::walk_hints(&s, &s.changes["sp1"]);
    assert!(hints.iter().all(|h| !h.starts_with("p ")), "no voice: no hint for a key that does nothing: {hints:?}");
    s.settings.walk_layout = WalkLayout::Play;
    let hints = super::player::walk_hints(&s, &s.changes["sp1"]);
    assert_eq!(hints[0], "p plays or pauses");
}

#[test]
fn the_all_keys_hint_is_the_question_mark_and_the_question_mark_opens_the_help_in_every_mode() {
    use super::Mode;
    let mut s = scene("hints-help", "change-review");
    assert_eq!(super::view::all_keys(&s), "? all keys");
    let mut tx = Tx::default();
    for mode in [Mode::Review, Mode::Walkthrough, Mode::Overview] {
        s.overlays.clear();
        s.change_mode(mode, &mut tx);
        let ev = rune::KeyEvent { key: rune::Key::Text("?".into()), mods: rune::Mods { shift: true, ..Default::default() } };
        assert!(s.change_key(&ev, &mut tx), "{mode:?}: ? is taken by the view");
        assert!(!s.overlays.is_empty(), "{mode:?}: the keys help is open");
    }
    // The global chord still opens it.
    assert!(Keymap::defaults().label_for("app.help").is_some());
    let _ = press;
}

// ---- the Files pane -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_files_pane_keeps_the_grammar_one_key_one_meaning_across_it_and_the_changes_modes() {
    let keymap = Keymap::defaults();
    let files = grammar::files_rows(&keymap);
    let mut all = table();
    all.extend(files.iter().cloned());
    let allowed: Vec<String> = TWO_MEANINGS.iter().map(|k| label(k)).collect();
    let keys: BTreeSet<&str> = all.iter().map(|r| r.keys.as_str()).collect();
    for key in keys {
        let meanings: BTreeSet<&str> = all.iter().filter(|r| r.keys == key).map(|r| r.about).collect();
        if !allowed.iter().any(|a| a == key) {
            assert_eq!(meanings.len(), 1, "{key} means more than one thing across the Changes modes and the Files pane: {meanings:?}");
        }
    }
    // What the pane answers to, in the Changes view's own words.
    let at = |keys: &str| files.iter().filter(|r| r.keys == keys).map(|r| r.about).collect::<Vec<_>>();
    for key in ["j", "k", "enter", "/", "n", "shift-n", "a", "shift-v", "shift-g", "ctrl-d", "ctrl-u", "q", "?"] {
        assert!(!at(&label(key)).is_empty(), "{key} is a key of the Files pane");
    }
    for seq in ["g g", "]", "[", "space f", "space t", "space o", "space l", "z R", "z M"] {
        assert!(!at(seq).is_empty(), "{seq} is a key of the Files pane");
    }
    for key in ["m", "shift-m", "p", "c", "shift-c", "e", "o", "r", "0"] {
        assert!(at(&label(key)).is_empty(), "{key} is not the Files pane's");
    }
    for seq in ["space c", "space g", "space n", "space w", "space h", "space v", "space s", "] c", "] d", "z a", "d d"] {
        assert!(at(seq).is_empty(), "{seq} is not the Files pane's");
    }
    // The tree's `h` and `l` are the one thing the table allows two meanings for, and they are said.
    assert_eq!(at(&label("l")), ["Open the folder or the file under the cursor (the Files tree)"]);
    assert_eq!(at(&label("h")), ["Close the folder, or go to its parent (the Files tree)"]);
    // `]` is the next file where it is in the Changes view, and the next tab here: the same words.
    assert_eq!(at("]"), table().iter().filter(|r| r.keys == "]").map(|r| r.about).take(1).collect::<Vec<_>>());
    // Every sequence the pane honours reaches the sequencer, and a key it does not honour is not given to it before a `space`.
    for (sequence, act) in BINDINGS {
        if honours(Place::Files, *act) {
            assert!(feeds(Place::Files, sequence[0], false), "{sequence:?} does something in the Files pane and its first key is not given to the sequencer");
        }
    }
    assert!(!honours(Place::Files, Act::MarkHunk) && !honours(Place::Files, Act::OpenCommits) && !honours(Place::Files, Act::NextHunk));
    assert!(grammar::single(Place::Files, "change.mode:review").is_none(), "the Changes view's modes are not the pane's");
    assert!(grammar::single(Place::Files, "change.walk:play").is_none());
    // The keys help lists them under their own heading.
    let s = scene("files-help-table", "change-review");
    let help = crate::views::overlays::help_groups(&s);
    let group = help.iter().find(|g| g.key == "help-h-files").expect("a heading for the Files pane");
    assert_eq!(group.title, "In the Files pane");
    assert!(group.rows.iter().any(|(_, keys, about)| keys == "space f" && about == grammar::about(Act::OpenFiles)));
}
