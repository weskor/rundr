//! Back and forward over the places visited (OpenCode's titlebar history, `shell/nav/history.rs`, `history-machine.ts`: a bounded stack of places, a cursor, a
//! traversal that is settled by the app arriving, entries for what is gone skipped; its keys are `⌘[` and `⌘]`, which rundr has for the agents, so
//! the keys here are `ctrl-alt-left` and `ctrl-alt-right` (`cmd-ctrl-left` and `cmd-ctrl-right` on a Mac), and OpenCode draws no arrows in its titlebar
//! for them, so none are drawn here).
//!
//! A **place** is a space, where the keyboard is in it (a real tab, the Changes panel or the Files panel of its side region) and, for the panels, where in it: the file under the cursor in
//! Review, the step in the Walkthrough, the file open in Files. The whole machine is [`Nav`], one enum, and [`step`], one function from a state and an
//! [`Event`] to the next state and the [`Effect`]s the app does (a `Go`). It reads no clock and no window: `now` comes with the event, and which places
//! still exist is a function the caller hands to `step`.
//!
//! - **A new place is an entry** when the person goes to another space or tab (or moves the keyboard to or from a panel): at once, and what was ahead of the
//!   cursor is dropped. The history keeps [`MAX`] entries.
//! - **Scrolling is not.** Inside one place the entry follows the person: moving to a file or a step next to the one it holds, or scrolling a diff, only
//!   updates the entry, so Back returns to where the person was reading. A jump (to a file or a step further than one away: a tree press, the file
//!   picker, a step chosen) waits [`DWELL`] seconds, unchanged, before it is an entry of its own, so a drag of the scroll bar over forty files is none; and
//!   Back or Forward pressed first takes the jump as made, so the first Back goes to where the person jumped from.
//! - **A closed tab's entries are skipped** (and dropped from the history as they are passed): Back goes to the nearest place that is still there.
//! - **Going is not visiting.** Back and Forward make the app go somewhere (`Effect::Go`) and the next observation settles the traversal: the stack is not
//!   touched by the arrival (`Going`), and a second Back before it has arrived goes on from the target.


/// The most places remembered.
pub const MAX: usize = 50;
/// How long a jump inside a place is held, in seconds, before it is a place of its own.
pub const DWELL: f64 = 1.0;

/// The tab of a space a place is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Where {
    Tab(String),
    Changes,
    Files,
}

/// Where in a place: nothing for a terminal tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    None,
    /// Review: the file under the cursor, and where it is among the diff's files.
    Review { file: String, ord: usize },
    Walkthrough { step: usize },
    Overview,
    /// The file the Files pane has open.
    File(String),
}

impl Detail {
    /// The same place for a person reading on: the next or the previous file or step, or the same one.
    fn near(&self, other: &Detail) -> bool {
        match (self, other) {
            (Detail::Review { ord: a, .. }, Detail::Review { ord: b, .. }) | (Detail::Walkthrough { step: a }, Detail::Walkthrough { step: b }) => a.abs_diff(*b) <= 1,
            (a, b) => a == b,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub space: String,
    pub at: Where,
    pub detail: Detail,
}

impl Place {
    /// The same tab of the same space, wherever in it.
    pub fn same_page(&self, other: &Place) -> bool {
        self.space == other.space && self.at == other.at
    }
}

/// A jump inside the current place, waiting to have been held long enough.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    detail: Detail,
    since: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Nav {
    /// Following the person: `stack[at]` is where they are.
    Resting { stack: Vec<Place>, at: usize, pending: Option<Pending> },
    /// Back or Forward asked the app to go to `stack[target]`, from `stack[from]`, and the app has not arrived.
    Going { stack: Vec<Place>, from: usize, target: usize },
}

impl Default for Nav {
    fn default() -> Self {
        Nav::Resting { stack: Vec::new(), at: 0, pending: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The app is here (seen after every command and by the poll).
    Observed { place: Place, now: f64 },
    Back,
    Forward,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Show this place.
    Go(Place),
}

/// The next state and what the app is to do. `alive` says whether a place still exists (its tab is not closed).
pub fn step(state: Nav, event: Event, alive: &dyn Fn(&Place) -> bool) -> (Nav, Vec<Effect>) {
    match (state, event) {
        (Nav::Resting { mut stack, mut at, pending }, Event::Observed { place, now }) => {
            let pending = observe(&mut stack, &mut at, pending, place, now);
            (Nav::Resting { stack, at, pending }, Vec::new())
        }
        (Nav::Going { mut stack, from, target }, Event::Observed { place, now }) => {
            if stack[target].same_page(&place) {
                // Arrived: the entry takes what the app shows of it.
                if place.detail != Detail::None {
                    stack[target].detail = place.detail;
                }
                return (Nav::Resting { stack, at: target, pending: None }, Vec::new());
            }
            // Somewhere else: the traversal did not happen (the place could not be shown), and this is an ordinary visit from where it started.
            let mut at = from;
            let pending = observe(&mut stack, &mut at, None, place, now);
            (Nav::Resting { stack, at, pending }, Vec::new())
        }
        (Nav::Resting { mut stack, mut at, pending }, event @ (Event::Back | Event::Forward)) => {
            // A jump that was being held counts as made: Back from it goes to where it jumped from.
            if let Some(p) = pending {
                let mut place = stack[at].clone();
                place.detail = p.detail;
                push(&mut stack, &mut at, place);
            }
            let from = at;
            travel(stack, from, from, matches!(event, Event::Forward), alive)
        }
        (Nav::Going { stack, from, target }, event @ (Event::Back | Event::Forward)) => travel(stack, from, target, matches!(event, Event::Forward), alive),
    }
}

/// The app is at `place`: what the history makes of it. Returns the jump still being held.
fn observe(stack: &mut Vec<Place>, at: &mut usize, pending: Option<Pending>, place: Place, now: f64) -> Option<Pending> {
    if stack.is_empty() {
        stack.push(place);
        *at = 0;
        return None;
    }
    let here = &mut stack[*at];
    if here.same_page(&place) {
        if place.detail == Detail::None {
            // Not loaded yet (a view that is still reading): nothing to say about where in it.
            return pending;
        }
        if here.detail == Detail::None || here.detail.near(&place.detail) {
            here.detail = place.detail;
            return None;
        }
        return match pending {
            Some(p) if p.detail == place.detail && now - p.since >= DWELL => {
                push(stack, at, place);
                None
            }
            Some(p) if p.detail == place.detail => Some(p),
            _ => Some(Pending { detail: place.detail, since: now }),
        };
    }
    // Another tab or space: where the person was in this one is where they left it, and the new place is an entry.
    if let Some(p) = pending {
        here.detail = p.detail;
    }
    push(stack, at, place);
    None
}

/// `place` becomes the entry after `at`; what was ahead is gone; the oldest go past `MAX`.
fn push(stack: &mut Vec<Place>, at: &mut usize, place: Place) {
    stack.truncate(*at + 1);
    stack.push(place);
    if stack.len() > MAX {
        stack.remove(0);
    }
    *at = stack.len() - 1;
}

/// Back or Forward from `base`, over places that no longer exist (they are dropped as they are passed). `from` is where the person was when it began.
fn travel(mut stack: Vec<Place>, mut from: usize, mut base: usize, forward: bool, alive: &dyn Fn(&Place) -> bool) -> (Nav, Vec<Effect>) {
    let going = loop {
        let next = if forward { base + 1 } else { base.wrapping_sub(1) };
        if next >= stack.len() {
            break None;
        }
        if alive(&stack[next]) {
            break Some(next);
        }
        stack.remove(next);
        for index in [&mut base, &mut from] {
            if *index > next {
                *index -= 1;
            }
        }
    };
    match going {
        Some(target) => {
            let place = stack[target].clone();
            (Nav::Going { stack, from, target }, vec![Effect::Go(place)])
        }
        // Nowhere to go: still where it was (a traversal under way stays under way).
        None if base != from => (Nav::Going { stack, from, target: base }, Vec::new()),
        None => (Nav::Resting { stack, at: from, pending: None }, Vec::new()),
    }
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
