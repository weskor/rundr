//! What the views draw, worked out from the model and the core's records (pure, so it's
//! tested): how a tab is called and marked, how a space reads, the machines' states.

use rundr_core::titles;
use rundr_core::model::{Model, Space, Tab};
use serde_json::Value;
use std::collections::HashMap;

/// A tab as the strip draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct TabInfo {
    pub id: String,
    /// Its title ([`tab_titles`]).
    pub name: String,
    pub program_name: Option<String>,
    /// The program's shipped icon and whether it takes the colour it sits in.
    pub icon: Option<String>,
    pub tint: bool,
    pub zoomed: bool,
    pub active: bool,
}

impl TabInfo {
    /// The title as the strip draws it: a zoomed tab says so.
    pub fn shown(&self) -> String {
        if self.zoomed { format!("{} (zoomed)", self.name) } else { self.name.clone() }
    }
}

fn program<'a>(live: &'a HashMap<String, Value>, addr: &str) -> Option<&'a Value> {
    live.get(addr).map(|r| &r["program"])
}

/// The terminal a tab is called after: its agent, else the focused one, else the first.
pub fn lead<'a>(model: &'a Model, tab: &'a Tab, live: &HashMap<String, Value>) -> Option<&'a str> {
    let terms: Vec<&str> = tab.root.panes().into_iter().filter_map(|p| p.terminal()).collect();
    terms
        .iter()
        .copied()
        .find(|a| program(live, a).is_some_and(|p| p["agent"] == true))
        .or_else(|| tab.focused_pane().and_then(|f| model.address_of(&f)).and_then(|a| terms.iter().copied().find(|t| *t == a)))
        .or_else(|| terms.first().copied())
}

/// What a tab's end mark says: the most urgent word among its terminals' (`words`: [`crate::agents::family_words`], so a sub-agent that needs you counts, as it does in the sidebar), in the
/// sidebar's order; idle and a tab with no agent say nothing.
pub fn tab_status(tab: &Tab, words: &HashMap<String, &'static str>) -> Option<&'static str> {
    let addrs = rundr_core::model::addresses(&tab.root);
    crate::agents::top_status(addrs.iter().filter_map(|a| words.get(a).copied())).filter(|w| crate::agents::rank_of(w) > crate::agents::rank_of("idle"))
}

/// What each tab of a space is called, in the order of the tabs, settled ones too ([`titles::tab_heading`] for each, then [`titles::tell_apart`]): what the strip, the All tabs menu, the palette and the
/// tab's card show. The name the rename dialog starts from is the stored one (`Tab::field_text`), not this.
pub fn tab_titles(model: &Model, space: &Space, live: &HashMap<String, Value>) -> Vec<String> {
    let active = space.active_tab().map(|t| t.id.as_str());
    let mut priority = Vec::with_capacity(space.tabs.len());
    let mut titles: Vec<String> = space
        .tabs
        .iter()
        .map(|tab| {
            let lead = lead(model, tab, live);
            let prog = lead.and_then(|a| program(live, a));
            let program_name = prog.and_then(|p| p["name"].as_str());
            let live_title = lead.and_then(|a| live.get(a)).and_then(|r| r["title"].as_str()).map(titles::shown_title).unwrap_or_default();
            let place = Model::tab_number(space, tab).to_string();
            let shown = tab.settled.is_none() || Some(tab.id.as_str()) == active;
            priority.push(u8::from(!shown) * 2 + u8::from(!titles::is_given(&tab.name(), program_name)));
            titles::tab_heading(&tab.name(), &place, program_name, prog.and_then(|p| p["key"].as_str()), live_title)
        })
        .collect();
    let places: Vec<usize> = (1..=titles.len()).collect();
    titles::tell_apart(&mut titles, &places, &priority);
    titles
}

/// The title of the tab `id` in its space, as [`tab_titles`] has it.
pub fn tab_title_of(model: &Model, space: &Space, id: &str, live: &HashMap<String, Value>) -> Option<String> {
    let at = space.tabs.iter().position(|t| t.id == id)?;
    tab_titles(model, space, live).into_iter().nth(at)
}

/// The tabs of a space to show: the ones put away (settled) stay out unless shown.
pub fn tab_infos(model: &Model, space: &Space, live: &HashMap<String, Value>) -> Vec<TabInfo> {
    let active = space.active_tab().map(|t| t.id.as_str());
    space
        .tabs
        .iter()
        .zip(tab_titles(model, space, live))
        .filter(|(t, _)| t.settled.is_none() || Some(t.id.as_str()) == active)
        .map(|(tab, name)| {
            let prog = lead(model, tab, live).and_then(|a| program(live, a));
            TabInfo {
                id: tab.id.clone(),
                name,
                program_name: prog.and_then(|p| p["name"].as_str()).map(str::to_owned),
                icon: prog.and_then(|p| p["icon"].as_str()).map(str::to_owned),
                tint: prog.is_none_or(|p| p["tint"] != false),
                zoomed: tab.zoomed.is_some(),
                active: Some(tab.id.as_str()) == active,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_core::model::Tab;

    fn model() -> Model {
        let mut m = Model::default();
        m.add_space("p1", "api", "/src/api", Tab::new("tb1", "", "x1", "t1"));
        m.add_tab("p1", Tab::new("tb2", "Claude Code", "x2", "t2"));
        m.add_tab("p1", Tab::new("tb3", "review", "x3", "t3"));
        m
    }

    #[test]
    fn a_tab_is_marked_by_its_most_urgent_terminal_and_idle_says_nothing() {
        let m = model();
        let tab = |id: &str| m.space("p1").unwrap().tabs.iter().find(|t| t.id == id).unwrap().clone();
        let words: HashMap<String, &'static str> = [("t1".to_owned(), "working"), ("t2".to_owned(), "blocked"), ("t3".to_owned(), "idle")].into();
        assert_eq!([tab("tb1"), tab("tb2"), tab("tb3")].map(|t| tab_status(&t, &words)), [Some("working"), Some("blocked"), None]);
        assert_eq!(tab_status(&tab("tb1"), &HashMap::new()), None);
        let mut m = model();
        assert!(m.split("x1", rundr_core::layout::Axis::Row, "x9", "t2"));
        let two = m.space("p1").unwrap().tabs.iter().find(|t| t.id == "tb1").unwrap().clone();
        assert_eq!(tab_status(&two, &words), Some("blocked"), "the more urgent of two panes");
    }

    /// The title a tab shows is not what the rename dialog starts from: that is the stored name, empty for a tab nobody named.
    #[test]
    fn the_rename_dialog_starts_from_the_stored_name_not_the_title() {
        let m = model();
        let space = m.space("p1").unwrap();
        let live: HashMap<String, Value> = [("t1".to_owned(), serde_json::json!({ "title": "Fix the login", "program": { "name": "Claude Code", "key": "claude", "agent": true } }))].into();
        let titles = tab_titles(&m, space, &live);
        assert_eq!(titles[0], "Fix the login");
        assert_eq!(space.tabs[0].field_text(), "", "an unnamed tab starts the dialog empty");
        assert_eq!(space.tabs[2].field_text(), "review");
        assert_eq!(titles[2], "review");
    }

    fn three_tabs(names: [&str; 3]) -> Model {
        let mut m = Model::default();
        m.add_space("p1", "api", "/src/api", Tab::new("tb1", names[0], "x1", "t1"));
        m.add_tab("p1", Tab::new("tb2", names[1], "x2", "t2"));
        m.add_tab("p1", Tab::new("tb3", names[2], "x3", "t3"));
        m
    }

    fn shell(title: &str) -> Value {
        serde_json::json!({ "title": title, "program": { "name": "zsh", "key": "zsh" } })
    }

    /// A program does not take a person's name, and a tab put away does not put a number on one that is shown.
    #[test]
    fn twins_are_told_apart_by_who_named_them_and_among_the_tabs_that_are_shown() {
        let m = three_tabs(["", "", "billing"]);
        let live: HashMap<String, Value> = [("t1".to_owned(), serde_json::json!({ "title": "billing", "program": { "name": "Claude Code", "key": "claude", "agent": true } })), ("t2".to_owned(), shell(""))].into();
        assert_eq!(tab_titles(&m, m.space("p1").unwrap(), &live), ["billing 1", "zsh", "billing"]);

        let mut m = three_tabs(["", "", ""]);
        let live: HashMap<String, Value> = [("t1".to_owned(), shell("")), ("t2".to_owned(), shell("")), ("t3".to_owned(), shell(""))].into();
        assert!(m.select_tab("tb2") && m.settle("tb1", 1) && m.settle("tb3", 1));
        let shown: Vec<String> = tab_infos(&m, m.space("p1").unwrap(), &live).into_iter().map(|t| t.name).collect();
        assert_eq!(shown, ["zsh"], "the one tab shown is not numbered for a tab put away");
    }

    /// A spinner in front of a folder is not a task.
    #[test]
    fn a_spinner_in_front_of_a_folder_is_not_a_task() {
        let m = three_tabs(["", "", ""]);
        let live: HashMap<String, Value> = [("t1".to_owned(), serde_json::json!({ "title": "\u{2733} ~/work/rundr", "program": { "name": "Claude Code", "key": "claude", "agent": true } }))].into();
        assert_eq!(tab_titles(&m, m.space("p1").unwrap(), &live)[0], "Claude Code");
    }
}
