//! Moving around a diagram that is larger than its stage. The stage is a rune scroll viewport (`scroll_xy`) over the drawing when it is
//! (`player::stage`), so the wheel and a trackpad scroll it both ways, rune clamps the scroll to the drawing and draws the edge fades on the
//! sides that have more behind them. This module is what is rundr's own: the pan the stage arrives at with each step, `shift-h` `shift-j`
//! `shift-k` `shift-l` and `0`, dragging the background, and when the view counts as away from the step's focus (the "Recentre" button).
//!
//! The rules:
//! - Arriving at a step (by hand or by the player) moves the stage to the step's focus on the kit's disclosure spring, unless every node
//!   of the focus is already whole in the stage: then nothing moves. The same goes when the stage is resized (a step's code panel can be
//!   taller than the last one's). The first time the stage is laid out for a walkthrough, and when the drawing is laid out again at another
//!   extent, it is put at the focus at once.
//! - A pan by hand (wheel, drag, keys) holds until the step changes.
//! - The scroll is held to the drawing ([`Placed::pan_max`]): its padding is all round it, so most of the stage always shows the drawing.
//! - A diagram that fits its stage has none of this: no viewport, no drag, no fades, no button, and the keys do nothing.
//!
//! [`Pan`] holds what the window reports (where the stage and the drawing are, whose difference is the scroll) and decides; it asks rune
//! for nothing itself: what it returns is a [`Move`] the caller hands to `Tx`. It is pure, so its rules are tested without a window.

use crate::prelude::*;
use crate::diagram::{self, Placed, Rect};
use crate::playback::WalkAct;
use rune::{Drag, Phase, Spring, Tx};

/// The key of the stage's scroll viewport.
pub const KEY: &str = "walk-pan";
/// What `shift-h` `shift-j` `shift-k` `shift-l` move the drawing by, in points.
pub const STEP: f32 = 64.0;
/// How long a glide to the step's focus counts as on its way (the button waits it out), in seconds: the kit's disclosure spring settles well inside it.
const SETTLE: f64 = 0.8;
/// Two scrolls closer than this are the same place.
const NEAR: f32 = 1.0;

/// A way the pan keys move the drawing's window over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    /// What a `change.walk` command names.
    pub fn parse(name: &str) -> Option<Way> {
        Some(match name {
            "pan-left" => Way::Left,
            "pan-right" => Way::Right,
            "pan-up" => Way::Up,
            "pan-down" => Way::Down,
            _ => return None,
        })
    }

    /// How far the window moves over the drawing: `shift-l` shows what is to the right, so the scroll grows.
    fn by(self) -> [f32; 2] {
        match self {
            Way::Left => [-STEP, 0.0],
            Way::Right => [STEP, 0.0],
            Way::Up => [0.0, -STEP],
            Way::Down => [0.0, STEP],
        }
    }
}

/// What the stage is asked to do with its scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Stay,
    /// To this scroll at once.
    Jump([f32; 2]),
    /// To this scroll on the kit's disclosure spring.
    Glide([f32; 2]),
}

/// Why the stage is being put at a step's focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// The stage was laid out (the first time, or at another size): there at once.
    Place,
    /// The step changed: there on the spring, unless the focus is whole in the stage already.
    Arrive,
}

fn key(v: [f32; 2]) -> [i32; 2] {
    [v[0].round() as i32, v[1].round() as i32]
}

/// What the stage was last put at the focus of.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Aligned {
    step: usize,
    size: [i32; 2],
    extent: [i32; 2],
}

#[derive(Debug, Default)]
pub struct Pan {
    /// Where the window says the stage and the drawing start, in window points: the scroll is how far the drawing is moved up and left.
    stage: [f32; 2],
    child: [f32; 2],
    at: [f32; 2],
    aligned: Option<Aligned>,
    /// The step's focus, the scroll that puts it in the middle of the stage, the stage's size and how far it can scroll: as of the alignment.
    focus: Vec<Rect>,
    target: [f32; 2],
    view: [f32; 2],
    max: [f32; 2],
    /// A glide to the focus is on its way until this time on the app clock.
    settle_until: Option<f64>,
    /// Where the scroll was when the pointer went down on the background.
    grab: Option<[f32; 2]>,
}

impl Pan {
    /// The stage and the drawing are not at a step any more (the view left the player, or a walkthrough was installed): the next layout
    /// puts them there again.
    pub fn forget(&mut self) {
        self.aligned = None;
        self.settle_until = None;
        self.grab = None;
        self.focus.clear();
    }

    /// The stage's top left, as the window reports it. True when [`Pan::away`] changed.
    pub fn stage_at(&mut self, origin: [f32; 2]) -> bool {
        let was = self.away();
        self.stage = origin;
        self.sync();
        was != self.away()
    }

    /// The drawing's top left, as the window reports it (it moves with the scroll). True when [`Pan::away`] changed.
    pub fn child_at(&mut self, origin: [f32; 2]) -> bool {
        let was = self.away();
        self.child = origin;
        self.sync();
        was != self.away()
    }

    fn sync(&mut self) {
        self.at = [0, 1].map(|a| (self.stage[a] - self.child[a]).max(0.0));
    }

    /// Whether the view is away from the step's focus: the stage scrolls at all, it is not where the step put it, the focus is not whole in
    /// the stage where it is, and no glide to the focus is on its way. Only then does the stage offer to recentre.
    pub fn away(&self) -> bool {
        self.aligned.is_some() && self.max != [0.0; 2] && self.settle_until.is_none() && (0..2).any(|a| (self.at[a] - self.target[a]).abs() > NEAR) && !diagram::within(&self.focus, self.at, self.view)
    }

    /// Whether the stage has not been put at a step for a drawing of this `extent` yet.
    pub fn needs_place(&self, extent: [f32; 2]) -> bool {
        self.aligned.as_ref().is_none_or(|a| a.extent != key(extent))
    }

    /// What the poll owes the stage for the drawing placed in `size` with `extent` at `step`: it arrived at another step, or the stage was
    /// resized (a step's code panel can be taller or shorter than the last one's) and the drawing is the same element, which does not report
    /// itself again. Either way the rules of an arrival: a focus that is whole in the stage stays where it is, else the view goes to it.
    pub fn due(&self, step: usize, size: [f32; 2], extent: [f32; 2]) -> Option<Align> {
        let a = self.aligned.as_ref().filter(|a| a.extent == key(extent))?;
        (a.step != step || a.size != key(size)).then_some(Align::Arrive)
    }

    /// Puts the stage at `step`'s `focus`, which `target` scrolls to the middle of the stage, in the drawing `p`, at `now`.
    pub fn align(&mut self, how: Align, p: &Placed, step: usize, focus: Vec<Rect>, target: [f32; 2], now: f64) -> Move {
        let moved = |to: [f32; 2], from: [f32; 2]| (0..2).any(|a| (to[a] - from[a]).abs() > NEAR);
        let go = match how {
            Align::Place if moved(target, self.at) => Move::Jump(target),
            Align::Arrive if !p.shows(&focus, self.at) && moved(target, self.at) => Move::Glide(target),
            _ => Move::Stay,
        };
        self.aligned = Some(Aligned { step, size: key(p.size), extent: key(p.extent) });
        self.focus = focus;
        self.target = target;
        self.view = p.size;
        self.max = p.pan_max();
        self.settle_until = matches!(go, Move::Glide(_)).then_some(now + SETTLE);
        if let Move::Jump(to) = go {
            self.at = to;
        }
        go
    }

    /// `0`: back to the step's focus, on the spring.
    pub fn recentre(&mut self, now: f64) -> Move {
        if self.aligned.is_none() || !(0..2).any(|a| (self.at[a] - self.target[a]).abs() > NEAR) {
            return Move::Stay;
        }
        self.settle_until = Some(now + SETTLE);
        Move::Glide(self.target)
    }

    /// `shift-h` `shift-j` `shift-k` `shift-l`: the window moves [`STEP`] points, held to the drawing. `None` where nothing moves (the drawing
    /// fits, or it is at its end).
    pub fn by(&mut self, way: Way) -> Option<[f32; 2]> {
        let d = way.by();
        let to = diagram::clamp_pan([self.at[0] + d[0], self.at[1] + d[1]], self.max);
        if !(0..2).any(|a| (to[a] - self.at[a]).abs() > 0.01) {
            return None;
        }
        self.at = to;
        self.settle_until = None;
        Some(to)
    }

    /// The pointer went down on the drawing's background: dragging moves it from here.
    pub fn grab(&mut self) {
        self.grab = Some(self.at);
        self.settle_until = None;
    }

    /// The pointer has travelled `d` since it went down: the scroll that follows it, held to the drawing (the drawing goes with the pointer).
    pub fn drag(&mut self, d: [f32; 2]) -> Option<[f32; 2]> {
        let from = self.grab?;
        let to = diagram::clamp_pan([from[0] - d[0], from[1] - d[1]], self.max);
        self.at = to;
        Some(to)
    }

    /// The pointer went up (or the drag was cancelled: where the scroll was when it went down).
    pub fn release(&mut self, cancelled: bool) -> Option<[f32; 2]> {
        let from = self.grab.take()?;
        if cancelled {
            self.at = from;
            return Some(from);
        }
        None
    }

    /// Ends the wait for a glide when its time is over. True when it did (the button may show now).
    pub fn lapse(&mut self, now: f64) -> bool {
        if self.settle_until.is_some_and(|t| now >= t) {
            self.settle_until = None;
            return true;
        }
        false
    }

    /// When [`Pan::lapse`] has something to do.
    pub fn due_at(&self) -> Option<f64> {
        self.settle_until
    }
}
pub trait PanActs: WalkHost {
    /// The kit's disclosure spring: what the stage glides on.
    fn pan_spring(&self) -> Spring {
        rundr_ui::theme::kit(self.dark()).motion.disclosure
    }

    /// Hands `go` to the stage's scroll viewport.
    fn pan_apply(&self, go: Move, tx: &mut Tx) {
        match go {
            Move::Stay => {}
            Move::Jump(to) => tx.scroll_to_instant(KEY, to[0], to[1]),
            // The player's pan is part of its choreography: under Reduce motion it cuts to where it goes.
            Move::Glide(to) if rundr_ui::motion::reduced() => tx.scroll_to_instant(KEY, to[0], to[1]),
            Move::Glide(to) => tx.scroll_to_with(KEY, to[0], to[1], self.pan_spring()),
        }
    }

    /// The stage was laid out at `r` (`[x, y, width, height]` in window points): its size, for placing the drawing, and where it starts, for
    /// the scroll. A report is a state change, so the view runs again.
    fn walk_stage(&mut self, space: &str, r: [f32; 4]) {
        let Some(v) = self.view_mut(space) else { return };
        if (v.views.walk_mut().stage[0] - r[2]).abs() > 0.5 || (v.views.walk_mut().stage[1] - r[3]).abs() > 0.5 {
            v.views.walk_mut().stage = [r[2], r[3]];
        }
        v.views.walk_mut().pan.stage_at([r[0], r[1]]);
    }

    /// The diagram was laid out at `r` (it moves with the scroll: every frame of a wheel, a drag or a glide). The first report of a drawing puts
    /// the stage at the step's focus. The view runs again only where what it shows changes (the Recentre button); the rest is the viewport's own.
    fn walk_diagram(&mut self, space: &str, r: [f32; 4], tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.view_mut(space) else { return };
        let mut changed = v.views.walk_mut().pan.child_at([r[0], r[1]]);
        let mut go = Move::Stay;
        if v.pan_needs_place() {
            go = v.pan_align(Align::Place, now);
            changed = true;
        }
        if let Some(at) = v.views.walk_mut().pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
        if !changed {
            tx.live_only();
        }
    }

    /// A press on the diagram's background moves it: down grabs it where it is, moves carry it with the pointer.
    fn walk_drag(&mut self, space: &str, d: &mut Drag, tx: &mut Tx) {
        let Some(v) = self.view_mut(space) else { return };
        match d.phase {
            Phase::Down => v.views.walk_mut().pan.grab(),
            Phase::Move => {
                if let Some(to) = v.views.walk_mut().pan.drag([d.dx, d.dy]) {
                    tx.scroll_to_instant(KEY, to[0], to[1]);
                }
            }
            Phase::Up => {
                if let Some(to) = v.views.walk_mut().pan.release(d.cancelled()) {
                    tx.scroll_to_instant(KEY, to[0], to[1]);
                }
            }
        }
    }

    /// `shift-h` `shift-j` `shift-k` `shift-l` and `0` of the player (`act`), at `now`.
    fn walk_pan(&mut self, id: &str, act: WalkAct, now: f64, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        let go = match act {
            WalkAct::Pan(way) => v.views.walk_mut().pan.by(way).map_or(Move::Stay, Move::Jump),
            WalkAct::Recentre => v.views.walk_mut().pan.recentre(now),
            _ => Move::Stay,
        };
        if let Some(at) = v.views.walk_mut().pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
    }

    /// What the poll does for the stage of the view `id` at `now`: forgets where it was when the player is not shown, ends the wait for a glide,
    /// and puts the stage at the step's focus when the step (or the stage's size) changed. True when what is drawn changed.
    fn pan_poll(&mut self, id: &str, now: f64, tx: &mut Tx) -> bool {
        let Some(v) = self.view_mut(id) else { return false };
        if !v.walk_ready() {
            v.views.walk_mut().pan.forget();
            return false;
        }
        let mut changed = v.views.walk_mut().pan.lapse(now);
        let mut go = Move::Stay;
        if let Some(how) = v.pan_due() {
            go = v.pan_align(how, now);
            changed = true;
        }
        if let Some(at) = v.views.walk_mut().pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
        changed
    }
}
impl<H: WalkHost> PanActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait PanExt {
    /// What the poll owes the stage (see [`Pan::due`]): nothing unless the player is what is shown and the stage has been laid out.
    fn pan_due(&self) -> Option<Align>;
    /// Whether the diagram has to be put at its step's focus now it has been laid out in the stage.
    fn pan_needs_place(&self) -> bool;
    /// Puts the stage at the current step's focus. What to ask rune for.
    fn pan_align(&mut self, how: Align, now: f64) -> Move;
}

impl<V: WalkViews> PanExt for Change<V> {
    /// What the poll owes the stage (see [`Pan::due`]): nothing unless the player is what is shown and the stage has been laid out.
    fn pan_due(&self) -> Option<Align> {
        if !self.walk_ready() {
            return None;
        }
        let p = self.placed(self.views.walk().stage, crate::layout::PLAY_UPSCALE_MAX)?;
        self.views.walk().pan.due(self.lesson.walk.step, p.size, p.extent)
    }

    /// Whether the diagram has to be put at its step's focus now it has been laid out in the stage.
    fn pan_needs_place(&self) -> bool {
        self.walk_ready() && self.placed(self.views.walk().stage, crate::layout::PLAY_UPSCALE_MAX).is_some_and(|p| self.views.walk().pan.needs_place(p.extent))
    }

    /// Puts the stage at the current step's focus. What to ask rune for.
    fn pan_align(&mut self, how: Align, now: f64) -> Move {
        let Some(p) = self.placed(self.views.walk().stage, crate::layout::PLAY_UPSCALE_MAX) else { return Move::Stay };
        let (focus, target) = match self.frame() {
            Some(f) => (diagram::focus_of(&p, &f), diagram::pan_of(&p, &f)),
            None => return Move::Stay,
        };
        let step = self.lesson.walk.step;
        self.views.walk_mut().pan.align(how, &p, step, focus, target, now)
    }
}
