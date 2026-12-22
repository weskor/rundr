//! An agent's state, drawn one way everywhere (`docs/design-system.md`, "An agent's state"). Use [`agent_mark`] wherever a surface says what an agent is doing: a sidebar row's end slot, a
//! tab's, the rail's corner, the peek, a sub-agent's row, the boot preview, a toast, a send line's lead. Do not draw a state with a dot, a ring or a colour of your own.
//!
//! Five states, each told from the others by its shape before its colour (a person who cannot tell the hues still can tell them apart, at 7 pt and at 14 pt, at 1x):
//!
//! | State | Shape | Ink | Moves |
//! |---|---|---|---|
//! | [`AgentState::Working`] | a short arc that turns on a faint ring | `icon` | yes: the only one |
//! | [`AgentState::Idle`] | a hollow ring | `icon_faint` | no |
//! | [`AgentState::Done`] | a check: **done, of an agent or of reading, is this mark and no other** (`success` is "passed") | `accent` | no |
//! | [`AgentState::NeedsYou`] | a solid triangle | `warning` | no |
//! | [`AgentState::Failed`] | a cross | `danger` | no |
//!
//! A program that is *starting* is Working, with "Starting" as the tooltip and in the row's words; an agent *waiting on another* is Idle, with "Waiting on #8" as words ([`AgentState::from_word`]
//! gives the state and [`status_words`] the tooltip). The solid disc is the unread dot and nothing else. `warning` is only ever "you are needed" and `danger` only ever "it failed".
//! A saved window (`stale`) draws the mark at 45 % and still: Working is then the ring with its arc still, never a bare ring (that is Idle). The caller's key says where the mark stands (`agent_mark(k, key, state, size)`); the state is the key's suffix.

use crate::tokens::{self, border::Borders as _, radius};
use rune::{Color, El, Icon, Shape, canvas, el, icon};
use rune_kit::Kit;

/// What an agent is doing, in the words the window uses for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgentState {
    /// Running a turn, or starting up.
    Working,
    /// Alive and waiting for the next instruction, or for another agent.
    Idle,
    /// Finished what it was asked.
    Done,
    /// Waiting for an answer from the person.
    NeedsYou,
    /// Ended in an error.
    Failed,
}

impl AgentState {
    /// Every state, in the order the design system lists them.
    pub const ALL: [AgentState; 5] = [AgentState::Working, AgentState::Idle, AgentState::Done, AgentState::NeedsYou, AgentState::Failed];

    /// The state of herdr-core's status word (`working`, `starting`, `idle`, `waiting`, `done`, `blocked`, `error`); `None` for a word that is not a state.
    pub fn from_word(word: &str) -> Option<AgentState> {
        Some(match word {
            "working" | "running" | "starting" => AgentState::Working,
            "idle" | "waiting" => AgentState::Idle,
            "done" | "finished" => AgentState::Done,
            "blocked" | "needs_you" => AgentState::NeedsYou,
            "error" | "failed" => AgentState::Failed,
            _ => return None,
        })
    }

    /// What a person calls the state: the mark's accessible name and the first word of its tooltip.
    pub fn words(self) -> &'static str {
        match self {
            AgentState::Working => "Working",
            AgentState::Idle => "Idle",
            AgentState::Done => "Done",
            AgentState::NeedsYou => "Needs you",
            AgentState::Failed => "Failed",
        }
    }

    /// What a mark's key ends in (`<key>-working`): the caller's key says where the mark stands, the state says which it is.
    const fn suffix(self) -> &'static str {
        match self {
            AgentState::Working => "working",
            AgentState::Idle => "idle",
            AgentState::Done => "done",
            AgentState::NeedsYou => "needs-you",
            AgentState::Failed => "failed",
        }
    }
}

/// The tooltip for herdr-core's status `word`: [`AgentState::words`], except the two words that share a mark ("Starting" is Working's, "Waiting" is Idle's).
pub fn status_words(word: &str) -> Option<&'static str> {
    match word {
        "starting" => Some("Starting"),
        "waiting" => Some("Waiting"),
        _ => AgentState::from_word(word).map(AgentState::words),
    }
}

/// The three sizes a mark is drawn at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkSize {
    /// 7 pt: where only a dot fits (a tab's end slot, the rail's corner, a head's end).
    Dot,
    /// 14 pt: a row's end slot, an activity row, the peek, a toast's lead (the shape is 10 pt in a 14 pt box).
    Glyph,
    /// 24 pt, ringed in the state's ink (the busy ring is not ringed again): the mark of a composition ([`crate::problem`]).
    Badge,
}

impl MarkSize {
    /// The box the mark takes.
    pub const fn boxed(self) -> f32 {
        match self {
            MarkSize::Dot => 7.0,
            MarkSize::Glyph => 14.0,
            MarkSize::Badge => 24.0,
        }
    }

    /// The extent of the shape inside the box.
    const fn shape(self) -> f32 {
        match self {
            MarkSize::Dot => 7.0,
            MarkSize::Glyph | MarkSize::Badge => 10.0,
        }
    }
}

/// The track's strength under the arc.
const TRACK: f32 = 0.25;

/// The busy ring's track and its arc (100 degrees from twelve o'clock, round caps), as two icons of one view.
struct Ring {
    track: Icon,
    arc: Icon,
}

/// A stroke of 15 % of the ring: 1.5 pt on the 10 pt ring of a row.
static RING: Ring = Ring {
    track: Icon { name: "rundr-busy-track", view: 20.0, body: r#"<circle cx="10" cy="10" r="8.5" stroke="currentColor" stroke-width="3" fill="none"/>"# },
    arc: Icon { name: "rundr-busy-arc", view: 20.0, body: r#"<path d="M10 1.5A8.5 8.5 0 0 1 18.371 11.476" stroke="currentColor" stroke-width="3" stroke-linecap="round" fill="none"/>"# },
};
/// The same at the size of a dot, where it is heavier for its size: 1.5 pt on 7, or the arc is lost.
static RING_DOT: Ring = Ring {
    track: Icon { name: "rundr-busy-track-dot", view: 14.0, body: r#"<circle cx="7" cy="7" r="5.5" stroke="currentColor" stroke-width="3" fill="none"/>"# },
    arc: Icon { name: "rundr-busy-arc-dot", view: 14.0, body: r#"<path d="M7 1.5A5.5 5.5 0 0 1 12.416 7.955" stroke="currentColor" stroke-width="3" stroke-linecap="round" fill="none"/>"# },
};

/// The extent of the busy ring inside a `size` box: the shape a mark has at that size (the whole box at 7 pt, 10 of 14, 18 of 24).
fn extent(size: f32) -> f32 {
    if size <= MarkSize::Dot.boxed() {
        size
    } else if size < MarkSize::Badge.boxed() {
        size * MarkSize::Glyph.shape() / MarkSize::Glyph.boxed()
    } else {
        size * 0.75
    }
}

/// The one busy form, `size` square, in `ink`: a short arc that turns on a faint ring. A saved window (`stale`) and Reduce motion hold it with the arc at twelve o'clock: the arc and the heavier stroke tell it from Idle's
/// thin ring. [`agent_mark`] draws Working with it in `icon`, [`crate::widgets::spinner`] in `icon_muted`: **there is one form**, whoever asks.
pub(crate) fn busy(size: f32, ink: Color) -> El {
    let e = extent(size);
    let ring = if size <= MarkSize::Dot.boxed() { &RING_DOT } else { &RING };
    let arc = icon(&ring.arc, e).absolute(0.0, 0.0).color(ink);
    let arc = if crate::stale::is() { arc } else { crate::motion::turning(arc) };
    let ring = el().size(e, e).pixel_snap(false).a11y_hidden().child(icon(&ring.track, e).absolute(0.0, 0.0).color(ink).opacity(TRACK)).child(arc);
    el().size(size, size).center().role("progressbar").label("Working").child(ring)
}

/// The mark of `state` at `size`: a `size`-square element, keyed `<key>-<state>` (`key` is where the caller puts it, so two marks of one state among siblings never collide), named for its state
/// (`role img`). The caller places it (a row's slot centres it) and gives its tooltip (`status_words`). **A lead slot has one box size for every state** (a mark is its box, whatever the shape in it),
/// so the words after it do not move when the state changes.
pub fn agent_mark(k: &Kit, key: &str, state: AgentState, size: MarkSize) -> El {
    let c = tokens::colors(k.dark);
    let (boxed, e, stale) = (size.boxed(), size.shape(), crate::stale::is());
    let frame = || el().key(format!("{key}-{}", state.suffix())).size(boxed, boxed).center().role("img").label(state.words());
    let mark = if state == AgentState::Working {
        // In `icon`, so it is the strongest of the five at rest.
        frame().child(busy(boxed, c.icon).a11y_hidden())
    } else {
        let ink = match state {
            AgentState::Idle => c.icon_faint,
            AgentState::Done => c.accent,
            AgentState::NeedsYou => c.warning,
            _ => c.danger,
        };
        let shape = match state {
            AgentState::Idle => el().size(e, e).radius(radius::round(e)).ring(ink),
            AgentState::Done => check(e, ink),
            AgentState::NeedsYou => triangle(e, ink),
            _ => cross(e, ink),
        };
        match (size, state) {
            (MarkSize::Badge, AgentState::Idle) => frame().radius(radius::round(boxed)).ring(ink),
            (MarkSize::Badge, _) => frame().radius(radius::round(boxed)).ring(ink).child(shape.a11y_hidden()),
            _ => frame().child(shape.a11y_hidden()),
        }
    };
    if stale { mark.opacity(crate::stale::FAINT) } else { mark }
}

/// A check: two strokes, 1.5 pt, round at the ends.
fn check(e: f32, ink: Color) -> El {
    let points = [[e * 0.08, e * 0.54], [e * 0.38, e * 0.82], [e * 0.92, e * 0.2]];
    canvas(Shape::new().stroke_with(points, false, 1.5, rune::shape::LineCap::Round, ink)).size(e, e)
}

/// A solid triangle, point up, rounded at its corners by the stroke that goes round it.
fn triangle(e: f32, ink: rune::Color) -> El {
    let h = e * 0.88;
    let (top, bottom) = ((e - h) / 2.0, (e + h) / 2.0);
    let r = 0.75;
    let points = [[e / 2.0, top + r], [e - r, bottom - r], [r, bottom - r]];
    canvas(Shape::new().fill(points, ink).stroke_with(points, true, r * 2.0, rune::shape::LineCap::Round, ink)).size(e, e)
}

/// A cross, two strokes at the corners of a square a little smaller than the box.
fn cross(e: f32, ink: rune::Color) -> El {
    let (a, b, w) = (e * 0.14, e * 0.86, 1.5);
    canvas(Shape::new().line([a, a], [b, b], w, rune::shape::LineCap::Round, ink).line([b, a], [a, b], w, rune::shape::LineCap::Round, ink)).size(e, e)
}
