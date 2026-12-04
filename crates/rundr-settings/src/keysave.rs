//! What the places that record a shortcut (the Settings page's row and the command palette's row) share besides the machine ([`crate::recorder`]) and the editor
//! ([`crate::keyedit`]): what a key press means to the recorder, and one edit of the keys file made, written and handed back as the keymap it makes. Both places call
//! these, so a key is refused, clashes, is saved and is taken off the same way in each (the clash rules are `Editor::set`'s, the file is written by `write_atomic`).

use crate::keyedit::{Editor, Group, MAX_STROKES, Refusal, Stroke, stroke_of, title_of};
use crate::keys::Keymap;
use crate::recorder::{At, Edit, Event, State};
use rune::{Key, KeyEvent, Tx};

/// What a key press came to while a recorder may be recording.
#[derive(Clone, Debug, PartialEq)]
pub enum Keyed {
    /// Nothing is being recorded: the key is not the recorder's.
    NotRecording,
    /// Recording, and the key means nothing to it (a bare modifier, a key a chord has no name for): taken, nothing changes.
    Swallowed,
    /// The recorder's event.
    Event(Event),
}

/// Whether the strokes typed so far start a longer sequence of the Changes view: recording goes on for the next key.
fn is_leader(strokes: &[Stroke]) -> bool {
    let Some(tokens) = strokes.iter().map(|s| s.token.clone()).collect::<Option<Vec<String>>>() else { return false };
    crate::seq::table().iter().any(|(seq, _)| seq.len() > tokens.len() && seq[..tokens.len()] == tokens[..])
}

/// A key press while `state` is recording (`editor`: the person's file, which says whether the command is one of the Changes view's, whose keys may be sequences).
pub fn key_event(state: &State, editor: Option<&Editor>, ev: &KeyEvent, tx: &Tx) -> Keyed {
    let Some((id, _, strokes)) = state.recording() else { return Keyed::NotRecording };
    let bare = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift || ev.mods.logo);
    match &ev.key {
        Key::Escape => Keyed::Event(Event::Escape),
        Key::Backspace | Key::Delete if bare => Keyed::Event(Event::Erase),
        Key::Enter if bare && !strokes.is_empty() => Keyed::Event(Event::Commit),
        Key::Modifier { .. } => Keyed::Swallowed,
        _ => {
            let Some(stroke) = stroke_of(ev, tx) else { return Keyed::Swallowed };
            let mut typed = strokes.to_vec();
            typed.push(stroke.clone());
            let changes = editor.and_then(|e| e.row(id)).is_some_and(|r| r.group == Group::Changes);
            let leader = changes && typed.len() < MAX_STROKES && is_leader(&typed);
            Keyed::Event(Event::Stroke { stroke, leader })
        }
    }
}

/// The keymap a written keys file makes.
pub struct Written {
    pub keymap: Keymap,
    pub problems: Vec<String>,
    /// The file's time, so that the window does not read its own write again.
    pub stamp: Option<std::time::SystemTime>,
}

/// Writes the editor's file and says what keymap it makes. `None`, with nothing changed on the disk, where the file could not be written.
pub fn write(editor: &Editor) -> Option<Written> {
    let path = crate::file("keys.json");
    if editor.is_default() && !path.exists() {
        // Nothing to keep: no file is made for a person who changed nothing (or changed it all back).
    } else if !crate::write_atomic(&path, &editor.text()) {
        return None;
    }
    let (keymap, problems) = editor.keymap();
    Some(Written { keymap, problems, stamp: crate::mtime(&path) })
}

/// The row an edit is about.
pub fn at_of(edit: &Edit) -> At {
    match edit {
        Edit::Set { id, .. } | Edit::Remove { id, .. } | Edit::ResetOne { id } => At::Row(id.clone()),
        Edit::ResetAll => At::Page,
    }
}

/// Makes one edit of the editor's file, writes it and gives back what it said and the keymap it makes; or the event that says why not (a clash is `Clashed`: nothing is
/// changed, nothing written, until the person gives the key over). A file that cannot be written leaves the editor as it was, so nobody shows a key the window does not
/// have. `Edit::ResetAll` is not made here: it sets the old file aside first, which only the Settings page does.
pub fn edit(editor: &mut Editor, edit: Edit) -> Result<(String, Written), Event> {
    let at = at_of(&edit);
    let before = editor.clone();
    let said = match edit {
        Edit::Set { id, replacing, strokes, reassign } => match editor.set(&id, replacing.as_deref(), &strokes, reassign) {
            Ok(said) => said,
            Err(Refusal::Clash { title, key, .. }) => return Err(Event::Clashed { title, key }),
            Err(Refusal::Said(why)) => return Err(Event::Declined { at, why }),
        },
        Edit::Remove { id, words } => {
            editor.remove(&id, &words);
            format!("{} has one key fewer", title_of(&id))
        }
        Edit::ResetOne { id } => editor.reset_one(&id),
        Edit::ResetAll => unreachable!("the Settings page's own: it sets the old file aside"),
    };
    match write(editor) {
        Some(written) => Ok((said, written)),
        None => {
            *editor = before;
            Err(Event::Declined { at, why: "keys.json could not be written".into() })
        }
    }
}
