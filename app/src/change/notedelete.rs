//! `change.note_delete`: deleting a note always asks, whether `d d`, the note's menu or the palette asked. The question names the note it was asked of (its id); Delete in it
//! deletes that note only while it is still the one under the cursor, and says so when it is not.

use super::*;
use crate::state::Overlay;
use serde_json::{Value, json};

impl Rundr {
    /// The id of the note Delete would remove in the shown view: the Read layout's line or Review's cursor and list.
    fn change_note_target(&self, id: &str) -> Result<String, String> {
        if self.note_in_read(id) { self.read_note_delete_target(id) } else { self.note_delete_target(id) }
    }

    fn note_in_read(&self, id: &str) -> bool {
        self.changes.get(id).is_some_and(|v| v.mode == Mode::Walkthrough) && self.walk_is_read()
    }

    /// What the question says of the note named. Deleting removes it here and nowhere else: a comment already posted stays on the request and what an agent was told stays told, and the words
    /// must not say otherwise.
    fn note_delete_detail(&self, id: &str, target: &str) -> &'static str {
        let (posted, told) = self.changes.get(id).and_then(|v| v.writing.notes.all().iter().find(|n| n.id == target).map(|n| (n.posted.is_some(), n.told.is_some()))).unwrap_or_default();
        match (posted, told) {
            (true, true) => "Removed here only. It stays on the request as the comment you posted, and the agent already has it.",
            (true, false) => "Removed here only. It stays on the request as the comment you posted.",
            (false, true) => "Removed here only. The agent already has it.",
            (false, false) => "The note is removed from the change. It was not sent anywhere.",
        }
    }

    /// `change.note_delete`, with `note` (a note's id) and `confirmed` as arguments: without `confirmed` it opens the question about the note named (the cursor's when none is);
    /// with it, it deletes the note named when that is the one under the cursor.
    pub(crate) fn change_note_delete_cmd(&mut self, a: &Value, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return self.toast("Notes", "No Change view is shown.", false, None) };
        let target = match self.change_note_target(&id) {
            Ok(target) => target,
            Err(why) => return self.toast("Notes", &why, false, None),
        };
        let named = a.get("note").and_then(Value::as_str);
        if named.is_some_and(|n| n != target) {
            return self.toast("Notes", "That note is not the one under the cursor now: nothing was deleted.", false, None);
        }
        if a.get("confirmed") != Some(&json!(true)) {
            let detail = self.note_delete_detail(&id, &target).to_owned();
            return self.open_overlay(Overlay::Confirm { title: "Delete this note?".into(), detail, action: "Delete".into(), command: "change.note_delete".into(), args: json!({ "confirmed": true, "note": target }) });
        }
        if named.is_none() {
            return self.toast("Notes", "The confirmed delete names no note: nothing was deleted.", false, None);
        }
        if self.note_in_read(&id) {
            self.read_note_delete(&id, tx);
        } else {
            self.change_note_delete(&id, tx);
        }
    }
}
