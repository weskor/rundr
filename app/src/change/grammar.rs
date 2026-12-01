//! The Change view's one keyboard grammar: which key means what in which place, and the table the keys help and the grammar's test are built from.
//!
//! There are four places a key can be pressed: Review, the Walkthrough's Read layout, its Play layout and the Overview. `space` is the leader in
//! all of them. A key that is bound in two places means the same in both (the movement keys scroll different panes, and are worded alike); a key
//! that means something in one place only is unbound in the others, so nothing has to be unlearnt on moving between modes. The decisions live
//! here, once, and both the dispatch (`ChangeView`'s `change_act`, `change_key_used`) and the table ask them:
//!
//! - [`honours`]: whether a sequence's or motion's [`Act`] does anything in a place.
//! - [`walk_key`]: whether a `change.walk:<name>` key does anything in a place.
//! - [`feeds`]: whether a key is given to the sequencer in a place (Review gives it every key; the others only the starts of the sequences they honour).
//! - [`rows`]: the table of (key, place, meaning) from the real bindings: the keymap's `change` section and [`keys::BINDINGS`].

use super::Mode;
use super::keys::{self, Act, BINDINGS};
use crate::keys::{Keymap, Section};

/// Where a key is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Review,
    /// Walkthrough mode, the Read layout.
    Read,
    /// Walkthrough mode, the Play layout.
    Play,
    Overview,
    /// The Files pane (`files`): not one of the Changes view's modes, so it is not in [`Place::ALL`] and the Changes tables are not built over it; its own
    /// rows are [`files_rows`]. A key means in it what it means in the places that bind it.
    Files,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Review, Place::Read, Place::Play, Place::Overview];

    /// The place of a view in `mode`, with the Read layout (`read`) or the Play one.
    pub fn of(mode: Mode, read: bool) -> Place {
        match mode {
            Mode::Review => Place::Review,
            Mode::Walkthrough if read => Place::Read,
            Mode::Walkthrough => Place::Play,
            Mode::Overview => Place::Overview,
        }
    }

    /// The mode the keys help groups the place under.
    pub fn mode_name(self) -> &'static str {
        match self {
            Place::Review => "Review",
            Place::Read | Place::Play => "Walkthrough",
            Place::Overview => "Overview",
            Place::Files => "Files",
        }
    }
}

/// Whether `act` (what a sequence or a motion key asks) does anything in `place`.
pub fn honours(place: Place, act: Act) -> bool {
    use Place::*;
    let places: &[Place] = match act {
        Act::OpenCommits | Act::Notices => &[Review, Read, Play, Overview],
        Act::Down | Act::Up | Act::HalfDown | Act::HalfUp | Act::Activate => &[Review, Read, Play, Overview, Files],
        Act::Top | Act::Bottom => &[Review, Read, Overview, Files],
        Act::NextHunk | Act::PrevHunk => &[Review, Read, Overview],
        Act::NextThread | Act::PrevThread => &[Review, Overview],
        Act::NoteLine | Act::NoteDelete => &[Review, Read],
        Act::Ask => &[Review, Read, Files],
        Act::Rail => &[Review, Read, Play],
        Act::Mute | Act::WalkLayout => &[Read, Play],
        Act::Map => &[Read],
        // The jumps between files, the search, a selection, the tree, the wrapping and the open-all pair are the diff's and the Files pane's: the tabs of the pane
        // are its files, its tree has the cursor the way the diff's has.
        Act::NextFile | Act::PrevFile | Act::SearchBegin | Act::SearchNext | Act::SearchPrev | Act::OpenFiles | Act::TreeToggle | Act::TreeFocus | Act::ToggleWrap | Act::ExpandAll | Act::CollapseAll | Act::SelectStart => &[Review, Files],
        // `Escape` takes a selection off; it is not a key of the table.
        Act::SelectClear => &[],
        // Everything else is the diff's: marks, notes, folds, the panels, the Diff options, commits and looks.
        _ => &[Review],
    };
    places.contains(&place)
}

/// What a `change.walk:<to>` key does in `place`, in words, or `None` where it does nothing. (`o` is the Overview's: it opens the request; `w`
/// is Review's: back to the player.)
pub fn walk_key(place: Place, to: &str) -> Option<&'static str> {
    use Place::*;
    let walking = matches!(place, Read | Play);
    if place == Files {
        // The pane's tree: `l` opens a folder or the file, `h` closes the folder or goes to its parent.
        return match to {
            "next" => Some("Open the folder or the file under the cursor (the Files tree)"),
            "previous" => Some("Close the folder, or go to its parent (the Files tree)"),
            _ => None,
        };
    }
    Some(match to {
        "open" if place == Overview => "Open the request in the browser",
        "here" if place == Review => "Back to the Walkthrough, on the step that owns the hunk under the cursor",
        "play" if walking => "Play or pause the narration",
        "next" if walking => "Next step",
        "previous" if walking => "Previous step",
        "replay" if walking => "Replay the step",
        "faster" if walking => "Faster",
        "slower" if walking => "Slower",
        "speed" if walking => "The next speed",
        "mute" if walking => about(Act::Mute),
        "layout" if walking => about(Act::WalkLayout),
        "steps" if walking => about(Act::Rail),
        "map" if place == Read => about(Act::Map),
        "up" if walking => about(Act::Up),
        "down" if walking => about(Act::Down),
        "pan-left" if place == Play => "Move the diagram's window left",
        "pan-right" if place == Play => "Move the diagram's window right",
        "pan-up" if place == Play => "Move the diagram's window up",
        "pan-down" if place == Play => "Move the diagram's window down",
        "recentre" if place == Play => "Back to the step's focus in the diagram",
        "code-grow" if place == Play => "Make the code panel taller",
        "code-shrink" if place == Play => "Make the code panel shorter",
        "code-auto" if place == Play => "Give the code panel its own height back",
        _ => return None,
    })
}

/// Whether the key `token` is given to the sequencer in `place`, `pending` being whether a sequence is already started. Review gives it every
/// key; the others only the keys that start a sequence they honour (a stray `space` swallows the next key in all of them).
pub fn feeds(place: Place, token: &str, pending: bool) -> bool {
    if place == Place::Review || place == Place::Files || pending {
        return true;
    }
    starts(place, token)
}

/// Whether `token` starts a sequence somewhere in `place`, in the table in force (`space` always does: a stray one swallows the next key).
fn starts(place: Place, token: &str) -> bool {
    token == "space" || keys::table().iter().any(|(tokens, act)| tokens[0] == token && honours(place, *act))
}

/// What `act` does, in words: the same wording in every place that honours it.
pub fn about(act: Act) -> &'static str {
    match act {
        Act::Down => "Move down: the cursor, or the page or the code where there is none",
        Act::Up => "Move up: the cursor, or the page or the code where there is none",
        Act::HalfDown => "Half a page down",
        Act::HalfUp => "Half a page up",
        Act::Top => "Go to the top",
        Act::Bottom => "Go to the bottom",
        Act::Activate => "Open what has the cursor: a hunk or a file, a step in Review, a row of the Overview",
        Act::SearchBegin => "Search the change",
        Act::SearchNext => "Next match",
        Act::SearchPrev => "Previous match",
        Act::MarkHunk => "Mark the hunk as viewed, or take the mark off",
        Act::MarkFile => "Mark the file as viewed, or take the marks off",
        Act::SelectStart => "Start a selection of lines (again: let it go); j and k stretch it",
        Act::SelectClear => "Clear the selection",
        Act::NoteLine => "Write a note on the line or the selection (edits the one that is there)",
        Act::NoteHunk => "Write a note on the hunk",
        Act::NoteEdit => "Edit the note under the cursor",
        Act::OpenFiles => "Jump to any file of the repository",
        Act::Ask => "Ask the agent about the selection, the cursor's line, or a line of an excerpt in the Read layout",
        _ => sequence_text(act),
    }
}

/// The keys help's words for the act of a sequence.
fn sequence_text(act: Act) -> &'static str {
    let Some((keys, _)) = BINDINGS.iter().find(|(_, a)| *a == act) else { return "" };
    let said = keys.join(" ");
    keys::listing().into_iter().find(|(k, _)| *k == said).map_or("", |(_, about)| about)
}

/// What a keymap `change` action (`change.move:down`) does in `place`, in words.
pub fn single(place: Place, text: &str) -> Option<&'static str> {
    let (name, arg) = text.split_once(':').unwrap_or((text, ""));
    let act = match name {
        "change.move" => Act::motion(arg),
        "change.search" => Act::search(arg),
        "change.mark" => Act::mark(arg),
        "change.note" => Act::note(arg),
        "change.select" => Act::select(arg),
        "change.expand" => Some(Act::Activate),
        "change.ask" => Some(Act::Ask),
        "change.files" => Some(Act::OpenFiles),
        "change.commits" => Some(Act::OpenCommits),
        "change.notes" => Some(Act::OpenNotes),
        "change.summary" => Some(Act::OpenSummary),
        "change.tree" => Some(if arg == "focus" { Act::TreeFocus } else { Act::TreeToggle }),
        "change.mode" if place == Place::Files => return None,
        "change.mode" => {
            return Some(match arg {
                "walkthrough" => "Show the Walkthrough",
                "review" => "Show Review",
                "overview" => "Show the Overview",
                _ => return None,
            });
        }
        "change.back" => return Some("Step back: close what is open, or the Changes tab"),
        "change.peel" => return Some("Step back, never closing the Changes tab"),
        "app.help" => return Some("Show all the keys"),
        "change.walk" => return walk_key(place, arg),
        _ => None,
    };
    act.filter(|a| honours(place, *a)).map(about)
}

/// One cell of the table: `keys` as typed, where, and what they do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub keys: String,
    pub place: Place,
    pub about: &'static str,
}

/// The Files pane's rows of the table: every key of the `change` section and every sequence, where the pane does something with it. Words are the Changes
/// table's (one key, one meaning), and the same test holds them to it.
pub fn files_rows(keymap: &Keymap) -> Vec<Row> {
    let place = Place::Files;
    let mut out = Vec::new();
    for binding in keymap.bindings.iter().filter(|b| b.section == Section::Change) {
        if let Some(about) = single(place, &binding.text) {
            out.push(Row { keys: binding.chord.label(), place, about });
        }
    }
    for (sequence, act) in keymap.sequences.iter() {
        if honours(place, *act) {
            out.push(Row { keys: sequence.join(" "), place, about: about(*act) });
        }
    }
    out
}

/// The acts that only the `next` view has (its toolbar's expand-all and collapse-all pair): the classic view does nothing with their keys and its keys
/// help does not list them.
pub const NEXT_ONLY: [Act; 2] = [Act::ExpandAll, Act::CollapseAll];

/// The table: every key of the `change` section and every sequence, in every place it does something, from the bindings the view really has.
/// `h`, `l` and the arrows are also there for Review's rail, which has the keys of a list while it is focused (they close and open a group of
/// The rest there, and are the player's previous and next step in the Walkthrough). The keys of [`NEXT_ONLY`] are not in it.
#[cfg(test)]
pub fn rows(keymap: &Keymap) -> Vec<Row> {
    rows_for(keymap, false)
}

/// [`rows`] for the view that draws the window's Changes tabs: with `next`, the keys only the `next` view has are in it too.
pub fn rows_for(keymap: &Keymap, next: bool) -> Vec<Row> {
    let mut out = Vec::new();
    for binding in keymap.bindings.iter().filter(|b| b.section == Section::Change) {
        let keys = binding.chord.label();
        for place in Place::ALL {
            if let Some(about) = single(place, &binding.text) {
                out.push(Row { keys: keys.clone(), place, about });
            }
        }
        if let Some(open) = rail_key(&binding.text) {
            out.push(Row { keys, place: Place::Review, about: if open { RAIL_OPEN } else { RAIL_CLOSE } });
        }
    }
    for (sequence, act) in keymap.sequences.iter().filter(|(_, act)| next || !NEXT_ONLY.contains(act)) {
        let keys = sequence.join(" ");
        for place in Place::ALL {
            if honours(place, *act) {
                out.push(Row { keys: keys.clone(), place, about: about(*act) });
            }
        }
    }
    out
}

/// The keys that are allowed to mean two things in the table, with the reason: `h`, `l` and the arrows are the steps' previous and next in the Walkthrough,
/// and open and close a group of The rest in Review while the steps rail has the keys (they move in the list that has them, as `j` and `k` do).
pub const TWO_MEANINGS: [&str; 4] = ["h", "l", "left", "right"];

/// The keys of `rows` that mean more than one thing across the places, other than those [`TWO_MEANINGS`] allows, each with its meanings: what a person's own
/// keys must not make (one key, one meaning, in every mode).
pub fn ambiguous(rows: &[Row]) -> Vec<(String, Vec<&'static str>)> {
    let allowed: Vec<String> = TWO_MEANINGS.iter().filter_map(|k| crate::keys::chord_of(k).ok()).map(|c| c.label()).collect();
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for row in rows {
        if seen.contains(&row.keys.as_str()) || allowed.contains(&row.keys) {
            continue;
        }
        seen.push(row.keys.as_str());
        let mut meanings: Vec<&'static str> = Vec::new();
        for other in rows.iter().filter(|r| r.keys == row.keys) {
            if !meanings.contains(&other.about) {
                meanings.push(other.about);
            }
        }
        if meanings.len() > 1 {
            out.push((row.keys.clone(), meanings));
        }
    }
    out
}

/// What the rail's list keys say.
pub const RAIL_OPEN: &str = "Open a group of The rest (while the steps rail has the keys)";
pub const RAIL_CLOSE: &str = "Close a group of The rest (while the steps rail has the keys)";

/// Whether the keymap action is one that `rail_expand_key` reads while the rail has the keys: `true` opens, `false` closes.
fn rail_key(action: &str) -> Option<bool> {
    match action {
        "change.walk:next" => Some(true),
        "change.walk:previous" => Some(false),
        _ => None,
    }
}

/// The table as the keys help shows it: the keys that mean the same in every place, then each mode's own. A key that is in two layouts of the
/// Walkthrough is listed once there.
pub struct Groups {
    pub everywhere: Vec<(String, &'static str)>,
    pub modes: Vec<(&'static str, Vec<(String, &'static str)>)>,
}

pub fn groups(rows: &[Row]) -> Groups {
    let mut everywhere: Vec<(String, &'static str)> = Vec::new();
    let mut modes: Vec<(&'static str, Vec<(String, &'static str)>)> = vec![("Review", Vec::new()), ("Walkthrough", Vec::new()), ("Overview", Vec::new())];
    let mut seen: Vec<(&str, &'static str)> = Vec::new();
    for row in rows {
        if seen.iter().any(|(k, a)| *k == row.keys && *a == row.about) {
            continue;
        }
        seen.push((row.keys.as_str(), row.about));
        let places: Vec<Place> = rows.iter().filter(|r| r.keys == row.keys && r.about == row.about).map(|r| r.place).collect();
        if Place::ALL.iter().all(|p| places.contains(p)) {
            everywhere.push((row.keys.clone(), row.about));
            continue;
        }
        for (name, list) in &mut modes {
            if places.iter().any(|p| p.mode_name() == *name) {
                list.push((row.keys.clone(), row.about));
            }
        }
    }
    Groups { everywhere, modes }
}
