//! What a close leaves for a while (docs/window-features.md, "Undo a close"): the pane, tab or space that was taken off the screen is kept here, with its terminals still running,
//! until the window runs out (they end then) or Undo puts it back. One [`Closed`] list holds every close that is still open, newest last; each is one [`State`] and moves by [`step`].
//!
//! The terminals of a pending close are parked in herdr-core (their `herdr.space` and `herdr.tab` labels are cleared, as `terminal.park` does, so no other window adopts them as a tab of
//! their own, and one `rundr.closed` label says when they end, so that a window that is gone still has them ended by the next one: [`overdue`]); they are not in the layout document
//! because they are not in the model. Undo labels them again and the model puts them back by [`Model::restore`], so nothing is started twice.

use crate::layout::{Axis, Node, Size};
use crate::model::{Model, Space, Tab};

/// The label of a parked terminal that was closed: when it must end, in ms since the epoch.
pub const LABEL: &str = "rundr.closed";

/// One pending close.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Off the screen, its terminals running, until `ends_at` (the window's clock, seconds).
    Pending { ends_at: f64 },
    /// The time ran out, the window quit or the connection was lost: its terminals end.
    Ended,
    /// Put back.
    Restored,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Tick { now: f64 },
    Undo,
    /// The window is quitting.
    Quit,
    /// The connection to herdr-core went.
    Lost,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Look again at this time.
    Wake(f64),
    /// End the terminals.
    End,
    /// Put the pane, tab or space back and focus it.
    Restore,
}

/// A step. `Ended` and `Restored` are over: nothing moves them (an Undo that comes after the end finds nothing to put back, a second Undo does not put it back twice).
pub fn step(state: State, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        (State::Pending { ends_at }, Event::Tick { now }) if now < ends_at => (State::Pending { ends_at }, vec![Effect::Wake(ends_at)]),
        (State::Pending { .. }, Event::Tick { .. } | Event::Quit | Event::Lost) => (State::Ended, vec![Effect::End]),
        (State::Pending { .. }, Event::Undo) => (State::Restored, vec![Effect::Restore]),
        (over @ (State::Ended | State::Restored), _) => (over, vec![]),
    }
}

/// Where a closed thing was.
#[derive(Clone, Debug)]
pub struct Place {
    space: Head,
    space_index: usize,
    tab_index: usize,
}

/// What of a space is needed to make it again when it is gone.
#[derive(Clone, Debug)]
struct Head {
    id: String,
    name: String,
    folder: String,
    machine: Option<String>,
}

/// What was closed, with what is needed to put it back where it was.
#[derive(Clone, Debug)]
pub enum What {
    Pane(Box<PaneCut>),
    Tab(Box<TabCut>),
    Space(Box<SpaceCut>),
}

#[derive(Clone, Debug)]
pub struct PaneCut {
    place: Place,
    tab: String,
    tab_name: String,
    node: Node,
    /// The row or column it was in, which way it ran, where, and the sizes of all its children then.
    parent: String,
    axis: Axis,
    index: usize,
    sizes: Vec<(String, Option<Size>)>,
}

#[derive(Clone, Debug)]
pub struct TabCut {
    place: Place,
    tab: Tab,
}

#[derive(Clone, Debug)]
pub struct SpaceCut {
    space: Space,
    index: usize,
}

impl What {
    /// The terminals it holds.
    pub fn addresses(&self) -> Vec<String> {
        let of = |n: &Node| n.terminals().iter().filter_map(|t| t.terminal().map(str::to_owned)).collect::<Vec<_>>();
        match self {
            What::Pane(c) => of(&c.node),
            What::Tab(c) => of(&c.tab.root),
            What::Space(c) => c.space.tabs.iter().flat_map(|t| of(&t.root)).collect(),
        }
    }

    /// The space it was closed from, or is.
    pub fn space(&self) -> &str {
        match self {
            What::Pane(c) => &c.place.space.id,
            What::Tab(c) => &c.place.space.id,
            What::Space(c) => &c.space.id,
        }
    }
}

fn head_of(s: &Space) -> Head {
    Head { id: s.id.clone(), name: s.name.clone(), folder: s.folder.clone(), machine: s.machine.clone() }
}

impl Model {
    fn place_of(&self, tab: &str) -> Option<Place> {
        let space_index = self.spaces.iter().position(|s| s.tab(tab).is_some())?;
        let s = &self.spaces[space_index];
        Some(Place { space: head_of(s), space_index, tab_index: s.tabs.iter().position(|t| t.id == tab)? })
    }

    /// Takes a pane out of its tab (which has other panes), and says what it was and where. None: no such pane, or it is all its tab has.
    pub fn cut_pane(&mut self, pane: &str) -> Option<What> {
        let tab = self.tab_of(pane)?;
        if tab.root.panes().len() < 2 {
            return None;
        }
        let (parent, node) = (tab.root.parent_of(pane)?, tab.root.find(pane)?);
        let cut = PaneCut {
            place: self.place_of(&tab.id)?,
            tab: tab.id.clone(),
            tab_name: tab.name.clone(),
            node: node.clone(),
            parent: parent.id.clone(),
            axis: parent.axis().unwrap_or(Axis::Row),
            index: parent.children().iter().position(|n| n.id == pane)?,
            sizes: parent.children().iter().map(|n| (n.id.clone(), n.size)).collect(),
        };
        self.remove_pane(pane);
        Some(What::Pane(Box::new(cut)))
    }

    /// Takes a tab out of its space (which has other tabs).
    pub fn cut_tab(&mut self, tab: &str) -> Option<What> {
        let place = self.place_of(tab)?;
        if self.space(&place.space.id)?.tabs.len() < 2 {
            return None;
        }
        let cut = TabCut { place, tab: self.tab(tab)?.clone() };
        self.remove_tab(tab);
        Some(What::Tab(Box::new(cut)))
    }

    /// Takes a space out with all its tabs.
    pub fn cut_space(&mut self, id: &str) -> Option<What> {
        let index = self.spaces.iter().position(|s| s.id == id)?;
        let space = self.spaces[index].clone();
        self.remove_space(id);
        Some(What::Space(Box::new(SpaceCut { space, index })))
    }

    /// Puts what was closed back where it was; where that is gone, as a tab of its space, or as a space. The pane that should have the keyboard.
    pub fn restore(&mut self, what: What) -> Option<String> {
        // A terminal that is in a pane again (another window's layout brought it back while it was away) is not put in a second one.
        if let Some(pane) = what.addresses().iter().find_map(|a| self.pane_of(a)) {
            self.focus_pane(&pane);
            return Some(pane);
        }
        match what {
            What::Space(c) => {
                let SpaceCut { space, index } = *c;
                let (active, first) = (space.id.clone(), space.tabs.first().and_then(Tab::focused_pane));
                self.recent.retain(|r| r.name != space.name);
                self.spaces.insert(index.min(self.spaces.len()), space);
                self.active = Some(active);
                first
            }
            What::Tab(c) => {
                let TabCut { place, tab } = *c;
                let pane = tab.focused_pane();
                self.put_tab(&place, tab);
                pane
            }
            What::Pane(c) => {
                let c = *c;
                let id = c.node.id.clone();
                if self.tab(&c.tab).is_none() {
                    let mut node = c.node.clone();
                    node.size = None;
                    self.put_tab(&c.place, Tab::with_pane(&c.tab, &c.tab_name, node));
                    return Some(id);
                }
                let machine = self.space_of(&c.tab).and_then(|s| s.machine.clone());
                let fresh = self.fresh_id_on("s", machine.as_deref());
                let tab = self.tab_mut(&c.tab)?;
                if tab.root.find(&c.parent).is_some_and(|p| p.axis() == Some(c.axis)) {
                    let kids = tab.root.find_mut(&c.parent)?.children_mut()?;
                    kids.insert(c.index.min(kids.len()), c.node.clone());
                } else {
                    // The row it was in was folded into its neighbour when it left: the neighbour is split again, the pane on the side it was.
                    let here = |n: &&(String, Option<Size>)| n.0 != id && tab.root.find(&n.0).is_some();
                    let (before, after): (Vec<_>, Vec<_>) = c.sizes.iter().filter(here).enumerate().partition(|(i, _)| *i < c.index);
                    let (neighbour, after_it) = match before.last().or(after.first()) {
                        Some((i, (n, _))) => (n.clone(), *i >= c.index),
                        None => return None,
                    };
                    let wrapper = if tab.root.find(&c.parent).is_none() { c.parent.clone() } else { fresh };
                    if !tab.root.split(&neighbour, c.axis, c.node.clone(), wrapper) {
                        return None;
                    }
                    if after_it {
                        tab.root.swap(&id, &neighbour);
                    }
                }
                for (n, size) in &c.sizes {
                    if let Some(n) = tab.root.find_mut(n) {
                        n.size = *size;
                    }
                }
                tab.zoomed = None;
                self.focus_pane(&id);
                Some(id)
            }
        }
    }

    fn put_tab(&mut self, place: &Place, tab: Tab) {
        let id = tab.id.clone();
        match self.spaces.iter_mut().find(|s| s.id == place.space.id) {
            Some(s) => s.tabs.insert(place.tab_index.min(s.tabs.len()), tab),
            None => {
                let Head { id, name, folder, machine } = place.space.clone();
                self.spaces.insert(place.space_index.min(self.spaces.len()), Space { id, name, folder, machine, tabs: vec![tab], active: None });
            }
        }
        self.select_tab(&id);
    }
}

/// One pending close.
#[derive(Debug)]
pub struct Item {
    pub id: u64,
    /// What the notice says (what was closed).
    pub title: String,
    pub what: What,
    state: State,
}

impl Item {
    pub fn ends_at(&self) -> Option<f64> {
        match self.state {
            State::Pending { ends_at } => Some(ends_at),
            State::Ended | State::Restored => None,
        }
    }
}

/// A close that ended: what the window ends now.
#[derive(Debug, PartialEq)]
pub struct Ended {
    pub id: u64,
    pub addresses: Vec<String>,
    /// The space that went with it when it was a whole space (what the window kept of it is let go of now).
    pub space: Option<String>,
}

#[derive(Debug, Default)]
pub struct Closed {
    items: Vec<Item>,
    next: u64,
    /// Terminals that were found past their time and asked to end ([`Closed::reap`]).
    reaped: std::collections::BTreeSet<String>,
}

impl Closed {
    /// A close begins. None when a terminal of it is already in one (closing the same thing twice is one pending close), or it has no terminal to keep.
    pub fn begin(&mut self, title: impl Into<String>, what: What, now: f64, secs: f64) -> Option<u64> {
        let addresses = what.addresses();
        if addresses.is_empty() || addresses.iter().any(|a| self.holds(a)) {
            return None;
        }
        self.next += 1;
        self.items.push(Item { id: self.next, title: title.into(), what, state: State::Pending { ends_at: now + secs } });
        Some(self.next)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Whether a terminal is held by a pending close (nobody places it, nobody ends it but the close).
    pub fn holds(&self, address: &str) -> bool {
        self.items.iter().any(|i| i.what.addresses().iter().any(|a| a == address))
    }

    /// Whether a space is held whole (what the window keeps of it is not let go of yet).
    pub fn holds_space(&self, id: &str) -> bool {
        self.items.iter().any(|i| matches!(&i.what, What::Space(c) if c.space.id == id))
    }

    /// The next time a turn has something to do.
    pub fn next_due(&self) -> Option<f64> {
        self.items.iter().filter_map(Item::ends_at).min_by(f64::total_cmp)
    }

    /// Time passes: what ran out ends. The window wakes at [`Self::next_due`].
    pub fn tick(&mut self, now: f64) -> Vec<Ended> {
        self.all(Event::Tick { now })
    }

    /// The window quits ([`Event::Quit`]) or the connection goes ([`Event::Lost`]): everything pending ends.
    pub fn end_all(&mut self, event: Event) -> Vec<Ended> {
        self.all(event)
    }

    fn all(&mut self, event: Event) -> Vec<Ended> {
        let mut ended = Vec::new();
        self.items.retain_mut(|i| {
            let (state, effects) = step(i.state.clone(), event.clone());
            i.state = state;
            if effects.contains(&Effect::End) {
                ended.push(Ended { id: i.id, addresses: i.what.addresses(), space: matches!(i.what, What::Space(_)).then(|| i.what.space().to_owned()) });
            }
            matches!(i.state, State::Pending { .. })
        });
        ended
    }

    /// Of terminals that are [`overdue`], the ones not asked to end yet.
    pub fn reap(&mut self, overdue: Vec<String>) -> Vec<String> {
        overdue.into_iter().filter(|a| self.reaped.insert(a.clone())).collect()
    }

    /// Undo: the close `id`, else the newest, comes out to be put back. None: nothing is pending.
    pub fn undo(&mut self, id: Option<u64>) -> Option<Item> {
        let at = match id {
            Some(id) => self.items.iter().position(|i| i.id == id)?,
            None => self.items.len().checked_sub(1)?,
        };
        let (state, effects) = step(self.items[at].state.clone(), Event::Undo);
        self.items[at].state = state;
        effects.contains(&Effect::Restore).then(|| self.items.remove(at))
    }
}

/// The terminals of a core's listing that a close parked and no pending close of this window holds, past their time: what a window that is gone, or a connection that was lost, left running.
/// `now_ms` is the wall clock.
pub fn overdue<'a>(live: impl Iterator<Item = (&'a String, &'a serde_json::Value)>, now_ms: u64, held: impl Fn(&str) -> bool) -> Vec<String> {
    live.filter(|(a, _)| !held(a))
        .filter_map(|(a, r)| {
            let due: u64 = r.get("labels")?.get(LABEL)?.as_str()?.parse().ok()?;
            (now_ms >= due).then(|| a.clone())
        })
        .collect()
}

#[cfg(test)]
#[path = "closed_tests.rs"]
mod tests;
