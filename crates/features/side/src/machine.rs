//! A space's side region as one explicit state machine (the rule in `docs/architecture.md`; OpenCode's `features/panels` keeps the same shape as separate flags: `side_open`, `SideFocus`, the
//! narrow window folding it away). The region holds the Changes view and the Files pane beside the terminals; it belongs to the space, not to a terminal tab.
//!
//! It is **Closed**, **Open** (beside the terminals; the keyboard is in the terminals or in the panel) or **Maximised** (the panel takes the whole main area, the terminals are hidden and alive;
//! by the person's press, or because the window is too narrow to give the terminals 60 columns and the panel its 480). One answer says who has the keyboard ([`State::owner`]): a maximised
//! panel has it, an open region has it where `focus` says, a closed one has none. Which panels are open and which is in front is [`Tabs`]: data of the states that have a region, so a closed
//! region holds no panel and a region cannot be open with none.
//!
//! [`step`] is pure. What the window does about the answer ([`Effect`]) is the driver's (`side/mod.rs`): the springs, `ui.json`, the keyboard. What the window measures (whether the terminals
//! keep their columns beside the panel) comes in as an event field: `fits`.

use rundr_ui::window::Panel;
use serde::{Deserialize, Serialize};

/// The panels a region holds, in the order they were brought forward: the one in front, then up to two behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tabs {
    pub front: Panel,
    pub behind: Option<Panel>,
    /// The third panel, when all are open (an older `ui.json` has none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Panel>,
}

impl Tabs {
    pub fn one(panel: Panel) -> Tabs {
        Tabs { front: panel, behind: None, last: None }
    }

    /// The panels in the order they were brought forward, the one in front first.
    fn held(self) -> impl Iterator<Item = Panel> {
        [Some(self.front), self.behind, self.last].into_iter().flatten()
    }

    fn of(mut panels: impl Iterator<Item = Panel>) -> Option<Tabs> {
        let front = panels.next()?;
        Some(Tabs { front, behind: panels.next(), last: panels.next() })
    }

    pub fn has(self, panel: Panel) -> bool {
        self.held().any(|p| p == panel)
    }

    /// `panel` in front: opened if it was not, the one that was in front behind it; brought forward if it was behind.
    pub fn bring(self, panel: Panel) -> Tabs {
        if self.front == panel {
            return self;
        }
        Tabs::of(std::iter::once(panel).chain(self.held().filter(|p| *p != panel))).unwrap_or(self)
    }

    /// Without `panel`; none when it was the only one. The one that was behind comes to the front when `panel` was.
    pub fn without(self, panel: Panel) -> Option<Tabs> {
        Tabs::of(self.held().filter(|p| *p != panel))
    }

    /// The open panels in the order the strip draws their tabs.
    pub fn order(self) -> impl Iterator<Item = Panel> {
        Panel::ALL.into_iter().filter(move |p| self.has(*p))
    }

    /// A panel that is closed and could be added: the strip's `+` is there only while there is one. The Agent panel is never offered: its tab is there while an agent shows something.
    pub fn closed(self) -> Option<Panel> {
        Panel::ALL.into_iter().find(|p| !self.has(*p) && *p != Panel::Agent)
    }
}

/// Where the keyboard is while the region is beside the terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Focus {
    Terminal,
    Panel,
}

/// Who maximised the panel: the person (it stays so until they restore it) or the window being too narrow (it goes when the window is wide enough again).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    Person,
    Narrow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    #[default]
    Closed,
    Open { tabs: Tabs, focus: Focus },
    Maximised { tabs: Tabs, by: By },
}

/// What has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The terminals (a pane's, or none where the space has no tab): the region is closed or the keyboard stays with them.
    Terminal,
    Panel,
}

impl State {
    pub fn tabs(self) -> Option<Tabs> {
        match self {
            State::Closed => None,
            State::Open { tabs, .. } | State::Maximised { tabs, .. } => Some(tabs),
        }
    }

    /// The panel in front, while the region is shown (beside the terminals or maximised).
    pub fn front(self) -> Option<Panel> {
        self.tabs().map(|t| t.front)
    }

    pub fn has(self, panel: Panel) -> bool {
        self.tabs().is_some_and(|t| t.has(panel))
    }

    pub fn owner(self) -> Owner {
        match self {
            State::Open { focus: Focus::Terminal, .. } | State::Closed => Owner::Terminal,
            State::Open { focus: Focus::Panel, .. } | State::Maximised { .. } => Owner::Panel,
        }
    }

    pub fn is_open(self) -> bool {
        matches!(self, State::Open { .. })
    }

    pub fn is_maximised(self) -> bool {
        matches!(self, State::Maximised { .. })
    }

    /// What a restart restores: the region as it was, the keyboard with the terminals (nothing held it while the window was shut).
    pub fn restored(self) -> State {
        match self {
            State::Open { tabs, .. } => State::Open { tabs, focus: Focus::Terminal },
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A command, a jump or a button asks for `panel`: the region opens with it, or `panel` comes to the front, and it has the keyboard. `fits`: the terminals keep their columns beside it.
    Show { panel: Panel, fits: bool },
    /// `side.toggle` of `panel`: off opens it, on and in front closes the region, on and behind brings it forward.
    Toggle { panel: Panel, fits: bool },
    /// The region's own button while it is closed: it opens with the panels it is given (what it held when it was closed), and has the keyboard. Nothing while it is open.
    Open { tabs: Tabs, fits: bool },
    /// The strip's tab of `panel` was pressed.
    Select { panel: Panel },
    /// The cross of `panel`'s tab (or the command that closes it).
    CloseTab { panel: Panel },
    /// The region's own button while it is open, or `side.close`: every panel goes.
    Close,
    /// The maximise button, its key, a double press on the strip's empty part.
    Maximise,
    /// The restore button, the same key: side by side again if the terminals keep their columns.
    Restore { fits: bool },
    /// "Focus the side panel": the keyboard goes there.
    FocusPanel,
    /// "Focus the terminal", and Escape at the top level of the panel: the keyboard goes to the terminals; a maximised panel gives the room back first.
    LeavePanel { fits: bool },
    /// A press inside the panel's card.
    PressedPanel,
    /// `panel` has nothing to show any more (the Agent panel's last content went): while the keyboard is in the terminals and the region is beside them, its tab leaves the region as its cross would
    /// and the panel behind it comes to the front (the region closes when it was the only one). While the keyboard is in the panel, or the region is maximised, nothing changes and nothing is asked:
    /// what goes must never move the keyboard, so the feature sends it again when the person has left. It never yields [`Effect::FocusTerminal`].
    Withdrawn { panel: Panel },
    /// A terminal is asked for (a press in its pane, a pane, tab or agent chosen): the keyboard goes to it. A maximised panel gives the room back when the terminals can be beside it, and
    /// steps aside (closes) when they cannot.
    Reveal { fits: bool },
    /// What the view measured of the window, every frame: whether the terminals keep their columns beside the panel. Only a crossing changes anything.
    Measured { fits: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// What moved lands on the app's springs (`Tx::animated`).
    Animate,
    /// `ui.json` says it.
    Save,
    /// The keyboard goes to the panel's card.
    FocusPanel,
    /// The keyboard goes back to the terminals.
    FocusTerminal,
}

/// The panel's tab brought forward or opened: the region's shape and the keyboard are the rest of what a `Show` does.
fn opened(tabs: Tabs, fits: bool) -> (State, Vec<Effect>) {
    let state = if fits { State::Open { tabs, focus: Focus::Panel } } else { State::Maximised { tabs, by: By::Narrow } };
    (state, vec![Effect::Animate, Effect::Save, Effect::FocusPanel])
}

/// What a region that closes does about the keyboard: it goes back to the terminals if the panel had it.
fn closing(had: Owner) -> Vec<Effect> {
    let mut effects = vec![Effect::Animate, Effect::Save];
    if had == Owner::Panel {
        effects.push(Effect::FocusTerminal);
    }
    effects
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    use Effect::*;
    let (next, effects) = match (*state, event) {
        // ---- asking for a panel
        (State::Closed, Event::Show { panel, fits } | Event::Toggle { panel, fits }) => opened(Tabs::one(panel), fits),
        (State::Closed, Event::Open { tabs, fits }) => opened(tabs, fits),
        (State::Open { tabs, .. }, Event::Show { panel, .. }) => (State::Open { tabs: tabs.bring(panel), focus: Focus::Panel }, vec![Save, FocusPanel]),
        (State::Maximised { tabs, by }, Event::Show { panel, .. }) => (State::Maximised { tabs: tabs.bring(panel), by }, vec![Save, FocusPanel]),
        (State::Open { tabs, focus }, Event::Toggle { panel, .. }) if tabs.front == panel => (State::Closed, closing(match focus {
            Focus::Panel => Owner::Panel,
            Focus::Terminal => Owner::Terminal,
        })),
        (State::Maximised { tabs, .. }, Event::Toggle { panel, .. }) if tabs.front == panel => (State::Closed, closing(Owner::Panel)),
        (State::Open { tabs, .. }, Event::Toggle { panel, .. }) => (State::Open { tabs: tabs.bring(panel), focus: Focus::Panel }, vec![Save, FocusPanel]),
        (State::Maximised { tabs, by }, Event::Toggle { panel, .. }) => (State::Maximised { tabs: tabs.bring(panel), by }, vec![Save, FocusPanel]),
        (State::Open { tabs, .. }, Event::Select { panel }) if tabs.has(panel) => (State::Open { tabs: tabs.bring(panel), focus: Focus::Panel }, vec![Save, FocusPanel]),
        (State::Maximised { tabs, by }, Event::Select { panel }) if tabs.has(panel) => (State::Maximised { tabs: tabs.bring(panel), by }, vec![Save, FocusPanel]),
        // ---- closing
        (State::Open { tabs, focus }, Event::CloseTab { panel }) if tabs.has(panel) => match tabs.without(panel) {
            Some(rest) => (State::Open { tabs: rest, focus }, vec![Save]),
            None => (State::Closed, closing(if focus == Focus::Panel { Owner::Panel } else { Owner::Terminal })),
        },
        (State::Maximised { tabs, by }, Event::CloseTab { panel }) if tabs.has(panel) => match tabs.without(panel) {
            Some(rest) => (State::Maximised { tabs: rest, by }, vec![Save]),
            None => (State::Closed, closing(Owner::Panel)),
        },
        (State::Open { focus, .. }, Event::Close) => (State::Closed, closing(if focus == Focus::Panel { Owner::Panel } else { Owner::Terminal })),
        (State::Maximised { .. }, Event::Close) => (State::Closed, closing(Owner::Panel)),
        // Content that goes never moves the keyboard or the terminals: only while the keyboard is in the terminals and the region is beside them does the tab leave. Anywhere else the panel
        // stays (its feature says that nothing is shown now) and the feature sends the event again once the person has left it.
        (State::Open { tabs, focus: Focus::Terminal }, Event::Withdrawn { panel }) if tabs.has(panel) => match tabs.without(panel) {
            Some(rest) => (State::Open { tabs: rest, focus: Focus::Terminal }, vec![Save]),
            None => (State::Closed, closing(Owner::Terminal)),
        },
        // ---- the room
        (State::Open { tabs, .. }, Event::Maximise) => (State::Maximised { tabs, by: By::Person }, vec![Animate, Save, FocusPanel]),
        (State::Maximised { tabs, by: By::Person }, Event::Restore { fits: true }) => (State::Open { tabs, focus: Focus::Panel }, vec![Animate, Save, FocusPanel]),
        (State::Open { tabs, .. }, Event::Measured { fits: false }) => (State::Maximised { tabs, by: By::Narrow }, vec![Animate, FocusPanel]),
        (State::Maximised { tabs, by: By::Narrow }, Event::Measured { fits: true }) => (State::Open { tabs, focus: Focus::Panel }, vec![Animate]),
        // ---- the keyboard
        (State::Open { tabs, focus: Focus::Terminal }, Event::FocusPanel) => (State::Open { tabs, focus: Focus::Panel }, vec![FocusPanel]),
        (State::Open { tabs, focus: Focus::Panel }, Event::LeavePanel { .. }) => (State::Open { tabs, focus: Focus::Terminal }, vec![FocusTerminal]),
        (State::Maximised { tabs, by: By::Person }, Event::LeavePanel { fits: true }) => (State::Open { tabs, focus: Focus::Terminal }, vec![Animate, Save, FocusTerminal]),
        (State::Open { tabs, focus: Focus::Terminal }, Event::PressedPanel) => (State::Open { tabs, focus: Focus::Panel }, Vec::new()),
        (State::Open { tabs, focus: Focus::Panel }, Event::Reveal { .. }) => (State::Open { tabs, focus: Focus::Terminal }, vec![FocusTerminal]),
        (State::Maximised { tabs, by: By::Person }, Event::Reveal { fits: true }) => (State::Open { tabs, focus: Focus::Terminal }, vec![Animate, Save, FocusTerminal]),
        (State::Maximised { .. }, Event::Reveal { .. }) => (State::Closed, closing(Owner::Panel)),
        // Every pair that is left changes nothing: a press where the keyboard already is, a panel asked to close that is not open, a measure that is no crossing, a restore that cannot fit,
        // anything asked of a region that is not there.
        (s, _) => (s, Vec::new()),
    };
    *state = next;
    effects
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
