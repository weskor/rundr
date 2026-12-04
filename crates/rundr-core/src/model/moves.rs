//! What the drags of tabs and panes do to the model, and what their keyboard commands do: the same functions, so a drop and its command cannot
//! differ. Every one either makes its move whole or refuses and changes nothing; none ends a terminal (a move only changes where a pane is shown),
//! which the tests count.

use super::{Model, Space, Tab};
use crate::layout::{Axis, Edge, Node};

impl Model {
    /// Moves the spaces `moving` (in the order the model has them) to just before the first or just after the last of the spaces `target`, as one run. The sidebar's rows are
    /// blocks (a checkout and the worktrees nested under it move together; its nesting is derived from git, so only the order is stored): the caller names the blocks. Refused,
    /// changing nothing, for a space that is not there, a space in both lists, or spaces on more than one machine (a machine's spaces keep their machine, and one order is kept per machine).
    pub fn move_block(&mut self, moving: &[String], target: &[String], before: bool) -> Result<(), String> {
        let find = |id: &String| self.spaces.iter().find(|s| s.id == *id).ok_or_else(|| format!("no space {id:?}"));
        let first = moving.first().ok_or("nothing to move")?;
        let machine = find(first)?.machine.clone();
        for id in moving.iter().chain(target) {
            if find(id)?.machine != machine {
                return Err("a space stays on the machine its terminals run on".into());
            }
        }
        if target.is_empty() || moving.iter().any(|id| target.contains(id)) {
            return Err("a space cannot be moved beside itself".into());
        }
        let (moved, mut rest): (Vec<Space>, Vec<Space>) = std::mem::take(&mut self.spaces).into_iter().partition(|s| moving.contains(&s.id));
        let at = if before { rest.iter().position(|s| target.contains(&s.id)) } else { rest.iter().rposition(|s| target.contains(&s.id)).map(|i| i + 1) };
        let at = at.expect("the target was found above");
        rest.splice(at..at, moved);
        self.spaces = rest;
        self.order_spaces();
        Ok(())
    }

    /// Where tab `tab` is among the tabs of its space, and the space's index.
    fn tab_place(&self, tab: &str) -> Option<(usize, usize)> {
        self.spaces.iter().enumerate().find_map(|(s, sp)| sp.tabs.iter().position(|t| t.id == tab).map(|t| (s, t)))
    }

    /// Moves a tab to place `to` (0-based, counted among the other tabs) of its own space. False when there is no such tab.
    pub fn place_tab(&mut self, tab: &str, to: usize) -> bool {
        let Some((s, from)) = self.tab_place(tab) else { return false };
        let tabs = &mut self.spaces[s].tabs;
        let moved = tabs.remove(from);
        tabs.insert(to.min(tabs.len()), moved);
        true
    }

    /// The place (0-based, among the other tabs) that puts `tab` before or after `anchor` in their space; none when they are not in one space or are
    /// the same tab.
    pub fn place_beside(&self, tab: &str, anchor: &str, before: bool) -> Option<usize> {
        let (s, _) = self.tab_place(tab)?;
        if tab == anchor {
            return None;
        }
        let others: Vec<&str> = self.spaces[s].tabs.iter().map(|t| t.id.as_str()).filter(|id| *id != tab).collect();
        let at = others.iter().position(|id| *id == anchor)?;
        Some(if before { at } else { at + 1 })
    }

    /// The tab that takes the selection when `tabs[i]` of a space leaves it: the one that slides into its slot, or the last.
    fn heir(tabs: &[Tab], i: usize) -> Option<String> {
        tabs.get(i).or(tabs.last()).map(|t| t.id.clone())
    }

    /// Moves tab `tab` (with every pane of it) to space `space`, at place `at` (the end by default). Refused when it is already there, when the space is on
    /// another machine (its terminals stay where they run) or when it is the last tab of its own space (a space keeps one). The space it leaves selects
    /// the tab that slides into its slot; the one it joins keeps its own selection.
    pub fn move_tab_to_space(&mut self, tab: &str, space: &str, at: Option<usize>) -> Result<(), String> {
        let (from, i) = self.tab_place(tab).ok_or_else(|| format!("no tab {tab:?}"))?;
        let to = self.spaces.iter().position(|s| s.id == space).ok_or_else(|| format!("no space {space:?}"))?;
        if from == to {
            return Err("the tab is already in that space".into());
        }
        if self.spaces[from].machine != self.spaces[to].machine {
            return Err("a tab stays on the machine its terminals run on".into());
        }
        if self.spaces[from].tabs.len() < 2 {
            return Err("a space keeps at least one tab".into());
        }
        let source = &mut self.spaces[from];
        let moved = source.tabs.remove(i);
        if source.active.as_deref() == Some(tab) {
            source.active = Self::heir(&source.tabs, i);
        }
        let target = &mut self.spaces[to];
        let place = at.unwrap_or(target.tabs.len()).min(target.tabs.len());
        target.tabs.insert(place, moved);
        if target.active.is_none() {
            target.active = Some(tab.to_owned());
        }
        Ok(())
    }

    /// Takes pane `pane` out of its tab into a tab of its own, `tab`, at place `at` of the space (after the tab it came from by default), and selects it.
    /// Refused for the only pane of a tab (it already is one) and for what is not a pane.
    pub fn pane_to_tab(&mut self, pane: &str, tab: &str, at: Option<usize>) -> Result<(), String> {
        let (s, i) = self.tab_place_of_pane(pane).ok_or_else(|| format!("no pane {pane:?}"))?;
        let source = &mut self.spaces[s].tabs[i];
        if !source.root.find(pane).is_some_and(Node::is_pane) {
            return Err(format!("{pane:?} is not a pane"));
        }
        if source.root.panes().len() < 2 {
            return Err("it is the only pane of its tab".into());
        }
        let mut node = source.root.remove(pane).ok_or_else(|| format!("no pane {pane:?}"))?;
        node.size = None;
        if source.zoomed.as_deref() == Some(pane) {
            source.zoomed = None;
        }
        source.before.retain(|p| p != pane);
        if source.focused.as_deref() == Some(pane) {
            let here: Vec<String> = source.root.panes().iter().map(|n| n.id.clone()).collect();
            source.before.retain(|p| here.contains(p));
            source.focused = source.before.pop().or_else(|| here.first().cloned());
        }
        let space = &mut self.spaces[s];
        let place = at.unwrap_or(i + 1).min(space.tabs.len());
        space.tabs.insert(place, Tab::with_pane(tab, "", node));
        space.active = Some(tab.to_owned());
        self.active = Some(self.spaces[s].id.clone());
        Ok(())
    }

    fn tab_place_of_pane(&self, pane: &str) -> Option<(usize, usize)> {
        self.spaces.iter().enumerate().find_map(|(s, sp)| sp.tabs.iter().position(|t| t.root.find(pane).is_some()).map(|t| (s, t)))
    }

    /// Merges tab `source` into tab `target` of the same space: all its panes go beside `target_pane` (the target's focused pane by default) on `edge`,
    /// and the source tab is gone, the target selected. `container` is a fresh id for the split that holds them. Refused for two tabs of different
    /// spaces, one tab twice, and a target that is not a pane of the target tab.
    pub fn merge_tab(&mut self, source: &str, target: &str, target_pane: Option<&str>, edge: Edge, container: &str) -> Result<(), String> {
        if source == target {
            return Err("a tab cannot be merged into itself".into());
        }
        let (s, i) = self.tab_place(source).ok_or_else(|| format!("no tab {source:?}"))?;
        let (st, j) = self.tab_place(target).ok_or_else(|| format!("no tab {target:?}"))?;
        if s != st {
            return Err("tabs merge within one space".into());
        }
        let anchor = match target_pane {
            Some(p) => p.to_owned(),
            None => self.spaces[s].tabs[j].focused_pane().ok_or("the target tab has no pane")?,
        };
        if !self.spaces[s].tabs[j].root.find(&anchor).is_some_and(Node::is_pane) {
            return Err(format!("{anchor:?} is not a pane of the target tab"));
        }
        let space = &mut self.spaces[s];
        let gone = space.tabs.remove(i);
        if space.active.as_deref() == Some(source) {
            space.active = Self::heir(&space.tabs, i);
        }
        // The tab's root carries the tab's id: what moves is its panes, as one node.
        let mut node = gone.root;
        if node.children().len() == 1 {
            node = node.children_mut().map(|c| c.remove(0)).unwrap_or(node);
        } else {
            node.id = format!("{container}m");
        }
        node.size = None;
        let (moved, first) = (node.id.clone(), node.panes().first().map(|n| n.id.clone()));
        let axis = if edge.vertical() { Axis::Row } else { Axis::Column };
        let j = space.tabs.iter().position(|t| t.id == target).unwrap_or(0);
        let tab = &mut space.tabs[j];
        if !tab.root.split(&anchor, axis, node, container.to_owned()) {
            return Err("the panes could not be placed".into());
        }
        if matches!(edge, Edge::Left | Edge::Top) {
            tab.root.swap(&moved, &anchor);
        }
        tab.zoomed = None;
        if let Some(first) = first {
            tab.focus(&first);
        }
        space.active = Some(target.to_owned());
        self.active = Some(self.spaces[s].id.clone());
        Ok(())
    }

    /// The pane that a drop on `edge` of the tab's whole layout lands on, for `pane` (the keyboard's way to a drop on a pane's edge): the first other pane
    /// for the left and top, the last for the right and bottom.
    pub fn dock_target(&self, pane: &str, edge: Edge) -> Option<String> {
        let tab = self.tab_of(pane)?;
        let others: Vec<&Node> = tab.root.panes().into_iter().filter(|n| n.id != pane).collect();
        let at = if matches!(edge, Edge::Left | Edge::Top) { others.first() } else { others.last() };
        at.map(|n| n.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Axis;

    fn world() -> Model {
        let mut m = Model::default();
        m.add_space("sp1", "one", "/one", Tab::new("a", "", "pa", "ta"));
        m.add_tab("sp1", Tab::new("b", "", "pb", "tb"));
        m.add_tab("sp1", Tab::new("c", "", "pc", "tc"));
        m.add_space("sp2", "two", "/two", Tab::new("d", "", "pd", "td"));
        m.split("pa", Axis::Row, "pa2", "ta2");
        m
    }

    fn ids(m: &Model, space: &str) -> Vec<String> {
        m.space(space).unwrap().tabs.iter().map(|t| t.id.clone()).collect()
    }

    #[test]
    fn a_tab_moves_to_another_space_whole_and_the_last_tab_of_a_space_stays() {
        let mut m = world();
        let before = m.all_addresses().len();
        m.select_tab("a");
        m.move_tab_to_space("a", "sp2", None).unwrap();
        assert_eq!(ids(&m, "sp1"), ["b", "c"]);
        assert_eq!(ids(&m, "sp2"), ["d", "a"]);
        assert_eq!(m.space("sp1").unwrap().active.as_deref(), Some("b"), "the space it left selects the tab that slid into its slot");
        assert_eq!(m.all_addresses().len(), before, "no terminal is lost");
        assert_eq!(m.tab("a").unwrap().root.panes().len(), 2, "its panes went with it");
        assert!(m.move_tab_to_space("a", "sp2", None).is_err(), "already there");
        m.move_tab_to_space("b", "sp2", Some(0)).unwrap();
        m.move_tab_to_space("c", "sp2", None).unwrap_err();
        assert_eq!(ids(&m, "sp1"), ["c"], "a space keeps one tab");
        m.space_mut("sp2").unwrap().machine = Some("vps".into());
        assert!(m.move_tab_to_space("c", "sp2", None).is_err(), "not to another machine");
        assert_eq!(m.all_addresses().len(), before);
    }

    #[test]
    fn a_pane_becomes_a_tab_and_the_only_pane_of_a_tab_stays() {
        let mut m = world();
        let before = m.all_addresses().len();
        m.pane_to_tab("pa2", "n", None).unwrap();
        assert_eq!(ids(&m, "sp1"), ["a", "n", "b", "c"]);
        assert_eq!(m.space("sp1").unwrap().active.as_deref(), Some("n"));
        assert_eq!(m.tab("a").unwrap().root.panes().len(), 1);
        assert_eq!(m.tab("n").unwrap().root.panes().len(), 1);
        assert_eq!(m.all_addresses().len(), before);
        assert!(m.pane_to_tab("pa", "o", None).is_err());
        assert!(m.pane_to_tab("nope", "o", None).is_err());
        assert_eq!(ids(&m, "sp1"), ["a", "n", "b", "c"], "a refusal changes nothing");
    }

    #[test]
    fn a_tab_merges_into_a_panes_edge_with_all_its_panes() {
        let mut m = world();
        let before = m.all_addresses().len();
        m.merge_tab("a", "b", None, Edge::Left, "s1").unwrap();
        assert_eq!(ids(&m, "sp1"), ["b", "c"]);
        assert_eq!(m.all_addresses().len(), before);
        let order: Vec<String> = m.tab("b").unwrap().root.panes().iter().map(|n| n.id.clone()).collect();
        assert_eq!(order, ["pa", "pa2", "pb"], "on the left edge, before the pane it was dropped on");
        assert_eq!(m.space("sp1").unwrap().active.as_deref(), Some("b"));
        assert!(m.merge_tab("c", "b", Some("pa"), Edge::Bottom, "s2").is_ok());
        assert!(m.merge_tab("b", "b", None, Edge::Right, "s3").is_err());
        assert!(m.merge_tab("c", "d", None, Edge::Right, "s4").is_err());
    }

}
