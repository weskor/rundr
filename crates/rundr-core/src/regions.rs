//! The window's regions and where the keyboard goes between them (`docs/design-system.md`, "Keyboard: regions, Tab and roving groups").
//!
//! The window has **regions**: the sidebar, the titlebar, the pane headers of the shown tab, the side region (Changes or Files), a page (Settings, Automations, the Board) and the tip card while it is shown. `focus.next_region` and
//! `focus.prev_region` (Ctrl+F6 and Ctrl+Shift+F6, Cmd+F6 and Cmd+Shift+F6 on macOS, which keeps Ctrl+F6 for itself; plain F6 where no terminal has the keyboard) move the keyboard from one to the next, in reading order and round the ends, and land on the stop the region had when the keyboard last left it, else on its first
//! stop. Escape in a region gives the keyboard back to the terminal it came from. A dialog is not a region you can leave: it holds the keyboard until it closes.
//!
//! This is the pure half: which region is next and what a region remembers. The window says which regions are on screen and where the keyboard is (`Event`), and does what the [`Effect`]
//! says. It reads no window and no clock. The regions' elements are `rundr_ui::region`.

/// A region of the window, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Region {
    Sidebar,
    Titlebar,
    Headers,
    Side,
    Page,
    /// The tip card, while it is shown (a card of the toast stack that asks something).
    Tips,
}

impl Region {
    /// Every region, in reading order: what F6 walks.
    pub const ALL: [Region; 6] = [Region::Sidebar, Region::Titlebar, Region::Headers, Region::Side, Region::Page, Region::Tips];

    /// The word the region is called by, in a pose (`Region("sidebar")`) and in the keys help.
    pub fn word(self) -> &'static str {
        match self {
            Region::Sidebar => "sidebar",
            Region::Titlebar => "titlebar",
            Region::Headers => "headers",
            Region::Side => "side",
            Region::Page => "page",
            Region::Tips => "tips",
        }
    }

    /// The region a pose names.
    pub fn parse(word: &str) -> Option<Region> {
        Region::ALL.into_iter().find(|r| r.word() == word)
    }
}

/// What the window has to name the stop a region is entered on: the selected space, the selected tab and the pane that has the keyboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entry<'a> {
    pub space: Option<&'a str>,
    pub tab: Option<&'a str>,
    pub pane: Option<&'a str>,
}

/// The key of the stop a region is entered on when it remembers none, `None` for the first stop of the region as Tab finds it. **Never a control that ends something or hides what was just entered:**
/// the sidebar is entered on its Spaces group (the selected row; the "Toggle sidebar" button is a stop of the strip above it), the titlebar on its selected tab, the pane headers on the first control of
/// the focused pane's header in reading order ("Zoom pane"; "Close pane" is the last of the group and is reached last).
pub fn entry_key(region: Region, at: Entry) -> Option<String> {
    match region {
        Region::Sidebar => at.space.map(|id| format!("space-{id}")),
        Region::Titlebar => at.tab.map(|id| format!("t-{id}")),
        Region::Headers => at.pane.map(|id| format!("zoom-{id}")),
        Region::Side | Region::Page | Region::Tips => None,
    }
}

/// Where the keyboard is in a region: the key of the stop that has it.
pub type At = (Region, String);

/// What the window remembers of the regions: nothing yet, or the stop each region had when the keyboard left it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Fresh,
    Remembers(Vec<At>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// F6: the next region of `present`. `at` is where the keyboard is now (`None`: in a terminal, or nowhere).
    Next { present: Vec<Region>, at: Option<At> },
    /// Shift+F6.
    Prev { present: Vec<Region>, at: Option<At> },
    /// Escape in a region: the keyboard goes back to the terminal.
    Leave { at: Option<At> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The keyboard goes to the stop with this key, in the region.
    Stop(Region, String),
    /// The keyboard goes to the first stop of the region.
    Enter(Region),
    /// The keyboard goes back to the terminal.
    Terminal,
}

impl State {
    fn remembered(&self, region: Region) -> Option<&str> {
        match self {
            State::Fresh => None,
            State::Remembers(at) => at.iter().find(|(r, _)| *r == region).map(|(_, key)| key.as_str()),
        }
    }

    fn remember(&mut self, at: Option<At>) {
        let Some((region, key)) = at else { return };
        match self {
            State::Fresh => *self = State::Remembers(vec![(region, key)]),
            State::Remembers(all) => match all.iter_mut().find(|(r, _)| *r == region) {
                Some(entry) => entry.1 = key,
                None => all.push((region, key)),
            },
        }
    }
}

/// One step: the region the keyboard goes to (the next one on screen after the one it is in, round the ends; from a terminal, the first or the last), with the stop that region
/// remembers, or the terminal for Escape. Where the keyboard was is remembered first. With no region on screen nothing happens.
pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (present, at, forward) = match event {
        Event::Leave { at } => {
            state.remember(at);
            return vec![Effect::Terminal];
        }
        Event::Next { present, at } => (present, at, true),
        Event::Prev { present, at } => (present, at, false),
    };
    let mut present = present;
    present.sort();
    present.dedup();
    if present.is_empty() {
        return Vec::new();
    }
    let here = at.as_ref().map(|(r, _)| *r);
    state.remember(at);
    let to = match here.and_then(|h| present.iter().position(|r| *r == h)) {
        Some(i) if forward => present[(i + 1) % present.len()],
        Some(i) => present[(i + present.len() - 1) % present.len()],
        // A terminal has the keyboard (or a region that is gone): the first region going forward, the last going back.
        None if forward => present[0],
        None => present[present.len() - 1],
    };
    vec![match state.remembered(to) {
        Some(key) => Effect::Stop(to, key.to_owned()),
        None => Effect::Enter(to),
    }]
}

#[cfg(test)]
#[path = "regions_tests.rs"]
mod tests;
