//! What the views draw, worked out from the model and the core's records (pure, so it's
//! tested): how a tab is called and marked, how a space reads, the machines' states.

use crate::titles;
use crate::model::{Model, Space, Tab};
use serde_json::Value;
use std::collections::HashMap;

/// A tab as the strip draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct TabInfo {
    pub id: String,
    pub name: String,
    pub program_name: Option<String>,
    /// The program's shipped icon and whether it takes the colour it sits in.
    pub icon: Option<String>,
    pub tint: bool,
    pub zoomed: bool,
    pub active: bool,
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
    let addrs = crate::model::addresses(&tab.root);
    crate::agents::top_status(addrs.iter().filter_map(|a| words.get(a).copied())).filter(|w| crate::agents::rank_of(w) > crate::agents::rank_of("idle"))
}

/// The tabs of a space to show: the ones put away (settled) stay out unless shown.
pub fn tab_infos(model: &Model, space: &Space, live: &HashMap<String, Value>) -> Vec<TabInfo> {
    let active = space.active_tab().map(|t| t.id.as_str());
    space
        .tabs
        .iter()
        .filter(|t| t.settled.is_none() || Some(t.id.as_str()) == active)
        .map(|tab| {
            let lead = lead(model, tab, live);
            let prog = lead.and_then(|a| program(live, a));
            let program_name = prog.and_then(|p| p["name"].as_str()).map(str::to_owned);
            let program_key = prog.and_then(|p| p["key"].as_str());
            let live_title = lead.and_then(|a| live.get(a)).and_then(|r| r["title"].as_str()).unwrap_or_default();
            let named = Model::tab_name(space, tab);
            // A tab named after its program shows what that program says it's doing.
            let shown = titles::tab_title(&named, program_name.as_deref(), program_key, live_title);
            let name = titles::tab_label(&shown, program_name.as_deref());
            TabInfo {
                id: tab.id.clone(),
                name,
                program_name,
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
    use crate::model::Tab;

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
        assert!(m.split("x1", crate::layout::Axis::Row, "x9", "t2"));
        let two = m.space("p1").unwrap().tabs.iter().find(|t| t.id == "tb1").unwrap().clone();
        assert_eq!(tab_status(&two, &words), Some("blocked"), "the more urgent of two panes");
    }
}
