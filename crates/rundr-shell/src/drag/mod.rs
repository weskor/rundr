//! The drag of a tab or of a pane as one explicit state machine, the shape of OpenCode's tab drag machine (`features/tab-groups/src/drag`,
//! `tab-group-drag-machine.ts`: `Idle → Pending → Dragging → Dropped`, one `step(state, event) -> effect`, four intents, a 220 ms dwell
//! that arms the one that combines, a hit test that is a pure function of the geometry the view reported), adapted to rundr's model: spaces own
//! tabs and tabs own panes, so where OpenCode's groups were, there are the sidebar's space rows and the shown tab's panes.
//!
//! | OpenCode | here |
//! | --- | --- |
//! | `PlaceTab` | [`Intent::PlaceTab`]: a tab between two tabs of the strip |
//! | `JoinGroup` | [`Intent::JoinSpace`]: a tab on a space's row |
//! | `CombineTabs` (dwell 220 ms over another tab) | [`Intent::CombineTabs`]: a tab held over another tab joins its panes to that tab |
//! | `MoveGroup` | [`Intent::MovePane`]: a pane header on a pane's edge or middle (a split, or a swap) |
//! | | [`Intent::SplitInto`]: a tab on the edge of a pane of the shown tab; [`Intent::PaneToTab`]: a pane header on the strip |
//!
//! Nothing here touches the model or the window: the machine says what a release would do ([`Effect::Commit`]) and the host does it through the
//! command that has the same name (`intent::command`), so the keyboard's command and the drop cannot differ. An Escape, a window that loses the
//! pointer or a release over nothing is [`Effect::Cancelled`] or an uncommitted [`Event::Up`]: the state goes back to rest, no intent runs, and the
//! drawing of the lifted tab and of the target goes with it.

mod command;
mod hit;
#[cfg(test)]
mod space_tests;
#[cfg(test)]
mod table_tests;

use rundr_core::layout::Edge;
pub use command::command_of;
use hit::{Hit, hit_test};
use std::time::Duration;

/// `[x, y, w, h]` in layout points.
pub type Rect = [f32; 4];

/// How long a tab is held over another until dropping it there combines them (OpenCode's `TAB_COMBINE_DWELL_MS`).
pub const COMBINE_DWELL_SECS: f64 = 0.22;
/// How far the pointer travels before a press is a drag, in points (a finger's slop is wider).
pub const SLOP: f32 = 4.0;
pub const TOUCH_SLOP: f32 = 8.0;

/// What is being dragged, with what the hit test must know of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A tab of the strip. `shown`: it is the tab whose panes are on screen (a tab cannot be dropped on its own panes); `alone`: it is the last tab of its
    /// space (the space cannot lose it).
    Tab { tab: String, shown: bool, alone: bool },
    /// A pane, by its header. `only`: it is the only pane of its tab (it already is a tab of its own).
    Pane { pane: String, only: bool },
    /// A space's row in the sidebar: a checkout moves as a block with the worktrees nested under it, a nested worktree among its checkout's.
    Space { space: String },
    /// A folder's head in the sidebar: the folder moves with its spaces.
    Folder { folder: String },
}

/// A space's row in the sidebar.
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceRow {
    pub space: String,
    pub rect: Rect,
    /// A tab may be dropped here (another space, on the same machine); a space row may be dropped beside it (a row of the same list).
    pub accepts: bool,
    /// The checkout this row is nested under (a worktree's row); none for a row of the list's first level. A space dragged by its row lands among the rows that have the
    /// same parent as it, and a checkout's block is its row and the rows that have it for a parent.
    pub parent: Option<String>,
    /// The folder the row is in, if any.
    pub folder: Option<String>,
}

/// A folder's head in the sidebar. `accepts`: it is on the machine of what is dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderRow {
    pub folder: String,
    pub rect: Rect,
    pub accepts: bool,
}

/// Where everything a drop can land on is, as the last layout put it (the view reports it; the hit test reads only this).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    /// The tab strip's band. A pointer inside it, over a tab or between or beyond them, picks a place in the strip.
    pub strip: Option<Rect>,
    /// The strip's tabs the person can drop beside, left to right.
    pub tabs: Vec<(String, Rect)>,
    pub spaces: Vec<SpaceRow>,
    pub folders: Vec<FolderRow>,
    /// The panes of the shown tab and their frames.
    pub panes: Vec<(String, Rect)>,
}

/// What the lifted thing would do on release: one of the commands (`intent::command`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    /// The tab goes before or after `anchor` in its space (`tab.move`).
    PlaceTab { tab: String, anchor: String, before: bool },
    /// The tab goes to the end of `space` (`tab.to_space`).
    JoinSpace { tab: String, space: String },
    /// The tab's panes join `target` tab, beside its focused pane (`tab.merge`).
    CombineTabs { source: String, target: String },
    /// The tab's panes go beside `pane` of the shown tab, on `edge` (`tab.merge`).
    SplitInto { tab: String, pane: String, edge: Edge },
    /// The pane goes beside `target` on `edge`, or swaps with it (`pane.move`).
    MovePane { pane: String, target: String, edge: Option<Edge> },
    /// The pane becomes a tab of its own, before or after `anchor` (`pane.to_tab`).
    PaneToTab { pane: String, anchor: String, before: bool },
    /// The space (with the rows nested under it) goes before or after `target`'s block (`space.move`).
    MoveSpace { space: String, target: String, before: bool },
    /// The space (with the rows nested under it) goes into `folder` (`folder.put`).
    JoinFolder { space: String, folder: String },
    /// The folder goes before or after `target` (`folder.move`).
    MoveFolder { folder: String, target: String, before: bool },
}

/// What the view draws for the target of the lifted thing, in OpenCode's way: a 2 pt line where a tab would land between two, a ring on the tab or
/// the space that would take it, a wash over the half of a pane it would take.
#[derive(Clone, Debug, PartialEq)]
pub enum Indicator {
    Line { x: f32, y: f32, h: f32 },
    /// A 2 pt line between two rows of a list: where a space would land.
    RowLine { x: f32, y: f32, w: f32 },
    CombineTab { tab: String, rect: Rect },
    JoinSpace { space: String, rect: Rect },
    JoinFolder { folder: String, rect: Rect },
    Zone { pane: String, edge: Option<Edge>, rect: Rect },
}

/// A tab held over another: counting to the dwell, or past it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Dwell {
    #[default]
    None,
    Waiting { tab: String, due: f64 },
    Armed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// The button went down on the source and has not travelled past the slop.
    Pending { source: Source, touch: bool },
    Dragging {
        source: Source,
        geometry: Box<Geometry>,
        /// Where the press landed inside the lifted element, so it hangs from the pointer where it was taken.
        grab: [f32; 2],
        at: [f32; 2],
        dwell: Dwell,
        indicator: Option<Indicator>,
        intent: Option<Intent>,
    },
    /// Right after a drag ends: the click that follows it is not one.
    Dropped,
}

#[derive(Clone, Debug)]
pub enum Event {
    Down { source: Source, touch: bool },
    /// The pointer is at `at` (layout points), `dx`, `dy` from where it went down. `geometry` is given while a press may become a drag (the host
    /// measures it only then).
    Move { at: [f32; 2], dx: f32, dy: f32, grab: [f32; 2], geometry: Option<Geometry>, now: f64 },
    /// The clock passed the dwell's due time.
    Tick { now: f64 },
    Up,
    /// Escape, a window that lost the pointer or focus, a modal: put everything back.
    Cancel,
    /// The press of the element, after any release.
    Press,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    None,
    Redraw { wake_after: Option<Duration> },
    /// A press that was not a drag: the element's own click.
    Click,
    /// The release landed on a target: do it.
    Commit { intent: Intent },
    /// The drag ended with nothing done (Escape, or a release over no target): what was lifted goes back.
    Cancelled,
}

impl State {
    /// The tab being dragged, while it is.
    pub fn dragging_tab(&self) -> Option<&str> {
        match self {
            State::Dragging { source: Source::Tab { tab, .. }, .. } => Some(tab),
            _ => None,
        }
    }

    /// The pane being dragged, while it is.
    pub fn dragging_pane(&self) -> Option<&str> {
        match self {
            State::Dragging { source: Source::Pane { pane, .. }, .. } => Some(pane),
            _ => None,
        }
    }

    /// The space being dragged, while it is.
    pub fn dragging_space(&self) -> Option<&str> {
        match self {
            State::Dragging { source: Source::Space { space }, .. } => Some(space),
            _ => None,
        }
    }

    /// The folder being dragged, while it is.
    pub fn dragging_folder(&self) -> Option<&str> {
        match self {
            State::Dragging { source: Source::Folder { folder }, .. } => Some(folder),
            _ => None,
        }
    }

    pub fn source(&self) -> Option<&Source> {
        match self {
            State::Pending { source, .. } | State::Dragging { source, .. } => Some(source),
            _ => None,
        }
    }

    pub fn indicator(&self) -> Option<&Indicator> {
        match self {
            State::Dragging { indicator, .. } => indicator.as_ref(),
            _ => None,
        }
    }

    pub fn dwell_due(&self) -> Option<f64> {
        match self {
            State::Dragging { dwell: Dwell::Waiting { due, .. }, .. } => Some(*due),
            _ => None,
        }
    }
}

/// What a caller reads of a state.
impl State {
    pub fn active(&self) -> bool {
        matches!(self, State::Dragging { .. })
    }

    pub fn intent(&self) -> Option<&Intent> {
        match self {
            State::Dragging { intent, .. } => intent.as_ref(),
            _ => None,
        }
    }

}

pub fn step(state: &mut State, event: Event) -> Effect {
    match (std::mem::take(state), event) {
        (State::Idle | State::Dropped | State::Pending { .. }, Event::Down { source, touch }) => {
            *state = State::Pending { source, touch };
            Effect::None
        }
        (State::Pending { source, touch }, Event::Move { at, dx, dy, grab, geometry, now }) => {
            if dx.hypot(dy) < if touch { TOUCH_SLOP } else { SLOP } {
                *state = State::Pending { source, touch };
                return Effect::None;
            }
            let Some(geometry) = geometry else {
                *state = State::Pending { source, touch };
                return Effect::None;
            };
            let (next, wake) = lift(source, Box::new(geometry), grab, at, Dwell::None, now);
            *state = next;
            Effect::Redraw { wake_after: wake }
        }
        (State::Dragging { source, geometry, grab, dwell, .. }, Event::Move { at, now, .. }) => {
            // An armed tab stays armed while the pointer stays over it; anywhere else the count starts again.
            let dwell = match dwell {
                Dwell::Armed(tab) if over(&geometry, &tab, at) => Dwell::Armed(tab),
                Dwell::Waiting { tab, due } => Dwell::Waiting { tab, due },
                _ => Dwell::None,
            };
            let (next, wake) = lift(source, geometry, grab, at, dwell, now);
            *state = next;
            Effect::Redraw { wake_after: wake }
        }
        (State::Dragging { source, geometry, grab, at, dwell: Dwell::Waiting { tab, due }, .. }, Event::Tick { now }) => {
            if now < due {
                let hit = hit_test(&source, &geometry, at, None);
                *state = State::Dragging { source, geometry, grab, at, dwell: Dwell::Waiting { tab, due }, indicator: hit.indicator, intent: hit.intent };
                return Effect::Redraw { wake_after: Some(Duration::from_secs_f64((due - now).max(0.005))) };
            }
            let hit = hit_test(&source, &geometry, at, Some(&tab));
            *state = State::Dragging { source, geometry, grab, at, dwell: Dwell::Armed(tab), indicator: hit.indicator, intent: hit.intent };
            Effect::Redraw { wake_after: None }
        }
        (State::Dragging { intent, .. }, Event::Up) => {
            *state = State::Dropped;
            match intent {
                Some(intent) => Effect::Commit { intent },
                None => Effect::Cancelled,
            }
        }
        (State::Dragging { .. }, Event::Cancel) => Effect::Cancelled,
        (State::Idle | State::Pending { .. }, Event::Press) => Effect::Click,
        (State::Dropped, Event::Press) => Effect::None,
        (State::Pending { .. }, Event::Up | Event::Cancel) => Effect::None,
        (s, _) => {
            *state = s;
            Effect::None
        }
    }
}

/// The pointer is over `tab`'s rect, give or take a few points (an armed tab is not let go of by a wobble).
fn over(geometry: &Geometry, tab: &str, at: [f32; 2]) -> bool {
    geometry.tabs.iter().any(|(id, r)| id == tab && at[0] >= r[0] - 6.0 && at[0] <= r[0] + r[2] + 6.0 && at[1] >= r[1] - 16.0 && at[1] <= r[1] + r[3] + 16.0)
}

fn lift(source: Source, geometry: Box<Geometry>, grab: [f32; 2], at: [f32; 2], dwell: Dwell, now: f64) -> (State, Option<Duration>) {
    let armed = match &dwell {
        Dwell::Armed(tab) => Some(tab.as_str()),
        _ => None,
    };
    let Hit { indicator, intent, candidate } = hit_test(&source, &geometry, at, armed);
    let (dwell, wake) = match (dwell, candidate) {
        (Dwell::Armed(tab), _) => (Dwell::Armed(tab), None),
        (Dwell::Waiting { tab, due }, Some(c)) if tab == c => (Dwell::Waiting { tab, due }, Some(Duration::from_secs_f64((due - now).max(0.005)))),
        (_, Some(c)) => (Dwell::Waiting { tab: c, due: now + COMBINE_DWELL_SECS }, Some(Duration::from_secs_f64(COMBINE_DWELL_SECS))),
        (_, None) => (Dwell::None, None),
    };
    (State::Dragging { source, geometry, grab, at, dwell, indicator, intent }, wake)
}
