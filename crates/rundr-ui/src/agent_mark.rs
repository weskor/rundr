//! An agent's state, drawn one way everywhere (`docs/design-system.md`, "An agent's state"). Use [`agent_mark`] wherever a surface says what an agent is doing: a sidebar row's end slot, a
//! tab's, the rail's corner, the peek, a sub-agent's row, the boot preview, a toast, a send line's lead. Do not draw a state with a dot, a ring or a colour of your own.
//!
//! Five states, each told from the others by its shape before its colour (a person who cannot tell the hues still can tell them apart, at 7 pt and at 14 pt, at 1x):
//!
//! | State | Shape | Ink | Moves |
//! |---|---|---|---|
//! | [`AgentState::Working`] | a 3×3 dot grid whose lit head turns (the kit's radar at 24 pt) | `icon` | yes: the only one |
//! | [`AgentState::Idle`] | a hollow ring | `icon_faint` | no |
//! | [`AgentState::Done`] | a check: **done, of an agent or of reading, is this mark and no other** (`success` is "passed") | `accent` | no |
//! | [`AgentState::NeedsYou`] | a solid triangle | `warning` | no |
//! | [`AgentState::Failed`] | a cross | `danger` | no |
//!
//! A program that is *starting* is Working, with "Starting" as the tooltip and in the row's words; an agent *waiting on another* is Idle, with "Waiting on #8" as words ([`AgentState::from_word`]
//! gives the state and [`status_words`] the tooltip). The solid disc is the unread dot and nothing else. `warning` is only ever "you are needed" and `danger` only ever "it failed".
//! A saved window (`stale`) draws the mark at 45 % and still: Working is then a still grid, never a ring (a ring is Idle). The caller's key says where the mark stands (`agent_mark(k, key, state, size)`); the state is the key's suffix.

use crate::tokens::{self, border::Borders as _, radius};
use rune::{Color, Cycle, El, Shape, canvas, el};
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
    /// 14 pt: a row's end slot, an activity row, the peek, a toast's lead (the shape is 10 pt in a 14 pt box; the busy grid is the whole box).
    Glyph,
    /// 24 pt, ringed in the state's ink (the busy grid is not ringed): the mark of a composition ([`crate::problem`]).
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

/// How long the grid's loop is, in seconds: the kit's radar spinner's, so the dot and the ring turn together.
const LOOP: f32 = 1.8;
/// A grid dot's opacity through the loop: lit as the head passes, then a fade to a level the eye still sees, then back.
const TRAIL: [(f32, f32); 5] = [(0.0, 1.0), (0.12, 1.0), (0.7, 0.35), (0.88, 0.35), (1.0, 1.0)];

/// The 3×3 busy grid in `ink`, `e` square: eight dots round a steady one. Live, each dot of the ring carries the shared loop (all of them on screen turn in phase); not live (a saved window, or
/// Reduce motion's own pose) it is still, the head at twelve o'clock and fading clockwise.
pub(crate) fn grid(ink: Color, e: f32, live: bool) -> El {
    let side = (e * 0.26).max(1.5);
    let pitch = (e - side) / 2.0;
    let mut grid = el().size(e, e).pixel_snap(false).a11y_hidden();
    for i in 0..9 {
        let (gx, gy) = ((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0);
        let at = (gx.atan2(-gy) / std::f32::consts::TAU).rem_euclid(1.0);
        let (still, steady) = if (gx, gy) == (0.0, 0.0) { (0.8, true) } else { (0.35 + 0.65 * (1.0 - at), false) };
        let dot = el().absolute((gx + 1.0) * pitch, (gy + 1.0) * pitch).size(side, side).radius(side * 0.3).fill(ink);
        grid = grid.child(if live && !steady { dot.cycle(Cycle { period: LOOP, phase: at, stops: &TRAIL, still, fps: 60.0 }) } else { dot.opacity(still) });
    }
    grid
}

/// The extent of the busy grid inside a `size` box: the shape a mark has at that size (the whole box at 7 pt, 10 of 14, 16 of 24 and over).
fn extent(size: f32) -> f32 {
    if size <= MarkSize::Dot.boxed() {
        size
    } else if size < MarkSize::Badge.boxed() {
        size * MarkSize::Glyph.shape() / MarkSize::Glyph.boxed()
    } else {
        16.0
    }
}

/// The one busy form, `size` square, in `ink`: the 3×3 grid whose lit head turns under 24 pt (the kit's radar is a 5×5 of dots under a pixel across at that size, and fainter than Idle), the kit's radar
/// from 24. A saved window (`stale`) is a still grid at every size, never a ring (a ring is Idle). [`agent_mark`] draws Working with it in `icon`, [`crate::widgets::spinner`] in `icon_muted`: **there is
/// one form per size**, whoever asks.
pub(crate) fn busy(k: &Kit, size: f32, ink: Color) -> El {
    let stale = crate::stale::is();
    if size >= MarkSize::Badge.boxed() && !stale {
        return rune_kit::Spinner::new().size(size).color(ink).build(k);
    }
    el().size(size, size).center().role("progressbar").label("Working").child(grid(ink, extent(size), !stale))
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
        frame().child(busy(k, boxed, c.icon).a11y_hidden())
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
