//! What `ui.json` keeps of a space's side region, and the migration of what it kept before the region existed: the Changes and the Files *tabs* (`change[space].open/front`,
//! `files[space].open/front`).

use crate::machine::{Focus, State, Tabs};
use rundr_ui::window::Panel;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SideUi {
    pub state: State,
    /// The width the person dragged the terminals to; none: the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_width: Option<f32>,
    /// The panels a closed region held when it was closed: what its button opens it with. None before it was ever open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<Tabs>,
}

/// An older `ui.json` (before the side region) kept, for each space, whether its Changes tab and its Files tab were open and which was selected. The panel whose tab was selected opens in the
/// side region (the keyboard with the terminals), and the other opens behind it if its tab was open too; a space whose selected tab was a terminal's gets no region. The old fields are removed.
/// A space that already has a `side` entry keeps it.
pub fn migrate(ui: &mut Value) {
    let Some(root) = ui.as_object_mut() else { return };
    let mut shown: Vec<(String, [(bool, bool); 2])> = Vec::new();
    for (i, key) in ["change", "files"].into_iter().enumerate() {
        let Some(spaces) = root.get_mut(key).and_then(Value::as_object_mut) else { continue };
        for (space, entry) in spaces.iter_mut() {
            let Some(entry) = entry.as_object_mut() else { continue };
            let flag = |entry: &serde_json::Map<String, Value>, name: &str| entry.get(name).and_then(Value::as_bool).unwrap_or(false);
            let pair = (flag(entry, "open"), flag(entry, "front"));
            entry.remove("open");
            entry.remove("front");
            if pair.0 {
                match shown.iter_mut().find(|(s, _)| s == space) {
                    Some((_, both)) => both[i] = pair,
                    None => {
                        let mut both = [(false, false); 2];
                        both[i] = pair;
                        shown.push((space.clone(), both));
                    }
                }
            }
        }
    }
    let side = root.entry("side").or_insert_with(|| json!({}));
    let Some(side) = side.as_object_mut() else { return };
    for (space, [changes, files]) in shown {
        if side.contains_key(&space) {
            continue;
        }
        let tabs = match (changes, files) {
            ((true, true), (open, _)) => Tabs { front: Panel::Changes, behind: open.then_some(Panel::Files), last: None },
            ((open, _), (true, true)) => Tabs { front: Panel::Files, behind: open.then_some(Panel::Changes), last: None },
            _ => continue,
        };
        let entry = SideUi { state: State::Open { tabs, focus: Focus::Terminal }, terminal_width: None, last: None };
        side.insert(space, serde_json::to_value(entry).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side_of(v: &Value, space: &str) -> Option<SideUi> {
        serde_json::from_value(v["side"].get(space)?.clone()).ok()
    }

    #[test]
    fn an_old_state_with_the_changes_or_the_files_tab_selected_opens_the_region_with_that_panel() {
        let mut ui = json!({
            "change": { "a": { "open": true, "front": true, "mode": "review" }, "b": { "open": true, "front": false }, "c": { "open": true, "front": false } },
            "files": { "a": { "open": true, "front": false, "tree_width": 300.0 }, "b": { "open": true, "front": true }, "c": { "open": false, "front": false } },
        });
        migrate(&mut ui);
        let open = |tabs| Some(SideUi { state: State::Open { tabs, focus: Focus::Terminal }, terminal_width: None, last: None });
        assert_eq!(side_of(&ui, "a"), open(Tabs { front: Panel::Changes, behind: Some(Panel::Files), last: None }));
        assert_eq!(side_of(&ui, "b"), open(Tabs { front: Panel::Files, behind: Some(Panel::Changes), last: None }));
        // A space whose selected tab was a terminal's gets no region.
        assert_eq!(side_of(&ui, "c"), None);
        // What else the entries kept stays, and the tab flags are gone.
        assert_eq!(ui["change"]["a"], json!({ "mode": "review" }));
        assert_eq!(ui["files"]["a"], json!({ "tree_width": 300.0 }));
    }

    #[test]
    fn a_region_the_person_already_has_is_never_overwritten_and_a_new_file_migrates_to_nothing() {
        let mut ui = json!({ "change": { "a": { "open": true, "front": true } }, "side": { "a": { "state": "Closed", "terminal_width": 700.0 } } });
        migrate(&mut ui);
        assert_eq!(side_of(&ui, "a"), Some(SideUi { state: State::Closed, terminal_width: Some(700.0), last: None }));
        let mut fresh = json!({});
        migrate(&mut fresh);
        assert_eq!(fresh, json!({ "side": {} }));
        let mut not_an_object = json!([1, 2]);
        migrate(&mut not_an_object);
        assert_eq!(not_an_object, json!([1, 2]));
    }
}
