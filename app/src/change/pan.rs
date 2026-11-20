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

use super::diagram::{self, Placed, Rect};
use super::playback::WalkAct;
use super::ChangeView;
use crate::state::Rundr;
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

impl ChangeView {
    /// What the poll owes the stage (see [`Pan::due`]): nothing unless the player is what is shown and the stage has been laid out.
    pub fn pan_due(&self) -> Option<Align> {
        if !self.walk_ready() {
            return None;
        }
        let p = self.placed(self.stage)?;
        self.pan.due(self.walk.step, p.size, p.extent)
    }

    /// Whether the diagram has to be put at its step's focus now it has been laid out in the stage.
    pub fn pan_needs_place(&self) -> bool {
        self.walk_ready() && self.placed(self.stage).is_some_and(|p| self.pan.needs_place(p.extent))
    }

    /// Puts the stage at the current step's focus. What to ask rune for.
    pub fn pan_align(&mut self, how: Align, now: f64) -> Move {
        let Some(p) = self.placed(self.stage) else { return Move::Stay };
        let (focus, target) = match self.frame() {
            Some(f) => (diagram::focus_of(&p, &f), diagram::pan_of(&p, &f)),
            None => return Move::Stay,
        };
        let step = self.walk.step;
        self.pan.align(how, &p, step, focus, target, now)
    }
}

impl Rundr {
    /// The kit's disclosure spring: what the stage glides on.
    fn pan_spring(&self) -> Spring {
        rune_theme_opencode::kit(self.dark()).motion.disclosure
    }

    /// Hands `go` to the stage's scroll viewport.
    fn pan_apply(&self, go: Move, tx: &mut Tx) {
        match go {
            Move::Stay => {}
            Move::Jump(to) => tx.scroll_to_instant(KEY, to[0], to[1]),
            Move::Glide(to) => tx.scroll_to_with(KEY, to[0], to[1], self.pan_spring()),
        }
    }

    /// The stage was laid out at `r` (`[x, y, width, height]` in window points): its size, for placing the drawing, and where it starts, for
    /// the scroll. A report is a state change, so the view runs again.
    pub fn walk_stage(&mut self, space: &str, r: [f32; 4]) {
        let Some(v) = self.changes.get_mut(space) else { return };
        if (v.stage[0] - r[2]).abs() > 0.5 || (v.stage[1] - r[3]).abs() > 0.5 {
            v.stage = [r[2], r[3]];
        }
        v.pan.stage_at([r[0], r[1]]);
    }

    /// The diagram was laid out at `r` (it moves with the scroll: every frame of a wheel, a drag or a glide). The first report of a drawing puts
    /// the stage at the step's focus. The view runs again only where what it shows changes (the Recentre button); the rest is the viewport's own.
    pub fn walk_diagram(&mut self, space: &str, r: [f32; 4], tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(space) else { return };
        let mut changed = v.pan.child_at([r[0], r[1]]);
        let mut go = Move::Stay;
        if v.pan_needs_place() {
            go = v.pan_align(Align::Place, now);
            changed = true;
        }
        if let Some(at) = v.pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
        if !changed {
            tx.live_only();
        }
    }

    /// A press on the diagram's background moves it: down grabs it where it is, moves carry it with the pointer.
    pub fn walk_drag(&mut self, space: &str, d: &mut Drag, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(space) else { return };
        match d.phase {
            Phase::Down => v.pan.grab(),
            Phase::Move => {
                if let Some(to) = v.pan.drag([d.dx, d.dy]) {
                    tx.scroll_to_instant(KEY, to[0], to[1]);
                }
            }
            Phase::Up => {
                if let Some(to) = v.pan.release(d.cancelled()) {
                    tx.scroll_to_instant(KEY, to[0], to[1]);
                }
            }
        }
    }

    /// `shift-h` `shift-j` `shift-k` `shift-l` and `0` of the player (`act`), at `now`.
    pub(super) fn walk_pan(&mut self, id: &str, act: WalkAct, now: f64, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let go = match act {
            WalkAct::Pan(way) => v.pan.by(way).map_or(Move::Stay, Move::Jump),
            WalkAct::Recentre => v.pan.recentre(now),
            _ => Move::Stay,
        };
        if let Some(at) = v.pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
    }

    /// What the poll does for the stage of the view `id` at `now`: forgets where it was when the player is not shown, ends the wait for a glide,
    /// and puts the stage at the step's focus when the step (or the stage's size) changed. True when what is drawn changed.
    pub(super) fn pan_poll(&mut self, id: &str, now: f64, tx: &mut Tx) -> bool {
        let Some(v) = self.changes.get_mut(id) else { return false };
        if !v.walk_ready() {
            v.pan.forget();
            return false;
        }
        let mut changed = v.pan.lapse(now);
        let mut go = Move::Stay;
        if let Some(how) = v.pan_due() {
            go = v.pan_align(how, now);
            changed = true;
        }
        if let Some(at) = v.pan.due_at() {
            tx.wake_at(at);
        }
        self.pan_apply(go, tx);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::diagram::{layout, within};
    use rundr_explain::model::{NodeKind, WEdge, WNode};

    /// A chain of `n` nodes down the stage (or across it), each introduced by the one before.
    fn chain(n: usize) -> (Vec<WNode>, Vec<WEdge>) {
        let nodes = (0..n).map(|i| WNode { id: format!("n{i}"), label: format!("step number {i}"), kind: NodeKind::Module, detail: None }).collect();
        let edges = (1..n).map(|i| WEdge { from: format!("n{}", i - 1), to: format!("n{i}"), label: None }).collect();
        (nodes, edges)
    }

    /// A drawing larger than its stage on both axes (a chain of eight in 380 x 300).
    fn large() -> Placed {
        let (nodes, edges) = chain(8);
        let p = layout(&nodes, &edges, [380.0, 300.0]);
        assert!(p.pan_max()[0] > 0.0 || p.pan_max()[1] > 0.0, "{:?} in {:?}", p.extent, p.size);
        p
    }

    fn rect(p: &Placed, i: usize) -> Rect {
        p.nodes[i].rect
    }

    /// What the window would report for a stage at `stage` and a drawing scrolled to `at`.
    fn report(pan: &mut Pan, stage: [f32; 2], at: [f32; 2]) {
        pan.stage_at(stage);
        pan.child_at([stage[0] - at[0], stage[1] - at[1]]);
    }

    /// A pan that has been put at the focus of its step 0 in `p`: the focus is the node `i`.
    fn placed_at(p: &Placed, i: usize) -> (Pan, [f32; 2]) {
        let mut pan = Pan::default();
        let focus = vec![rect(p, i)];
        let target = p.pan(&focus, &[]);
        let go = pan.align(Align::Place, p, 0, focus, target, 0.0);
        report(&mut pan, [100.0, 50.0], target);
        if target != [0.0; 2] {
            assert_eq!(go, Move::Jump(target));
        }
        (pan, target)
    }

    #[test]
    fn diagram2_the_pan_is_held_to_the_drawing_and_at_either_end_most_of_the_stage_still_shows_it() {
        for size in [[380.0, 300.0], [520.0, 300.0], [700.0, 200.0]] {
            let (nodes, edges) = chain(8);
            let p = layout(&nodes, &edges, size);
            let max = p.pan_max();
            assert!(max != [0.0; 2], "{size:?} is too small for the chain");
            for a in 0..2 {
                assert_eq!(diagram::clamp_pan([-500.0, -500.0], max)[a], 0.0, "{size:?}: not before the start");
                assert_eq!(diagram::clamp_pan([1e6, 1e6], max)[a], max[a], "{size:?}: not past the end");
                assert_eq!(diagram::clamp_pan([3.0, 3.0], [10.0, 10.0])[a], 3.0, "and left alone inside");
            }
            // The drawing's bounding box: every node and every point of every line.
            let mut lo = [f32::MAX; 2];
            let mut hi = [f32::MIN; 2];
            for r in p.nodes.iter().map(|n| n.rect) {
                for a in 0..2 {
                    lo[a] = lo[a].min(r[a]);
                    hi[a] = hi[a].max(r[a] + r[a + 2]);
                }
            }
            for e in &p.edges {
                for q in &e.points {
                    for a in 0..2 {
                        lo[a] = lo[a].min(q[a]);
                        hi[a] = hi[a].max(q[a]);
                    }
                }
            }
            for end in [[0.0; 2], max] {
                let window = diagram::clamp_pan(end, max);
                for a in 0..2 {
                    let shown = (hi[a].min(window[a] + p.size[a]) - lo[a].max(window[a])).max(0.0);
                    // At least 48 points of it, or all of it where it is thinner than that.
                    assert!(shown >= 48.0_f32.min(hi[a] - lo[a]) - 0.01, "{size:?} axis {a} at {end:?}: {shown} points of the drawing are in the stage");
                }
            }
        }
    }

    #[test]
    fn diagram2_the_pan_keys_move_the_window_64_points_and_stop_at_the_ends() {
        let p = large();
        let (mut pan, target) = placed_at(&p, 7);
        let max = p.pan_max();
        let axis = if max[1] > 0.0 { 1 } else { 0 };
        let (back, forth) = if axis == 1 { (Way::Up, Way::Down) } else { (Way::Left, Way::Right) };
        let mut at = target;
        while at[axis] > 0.0 {
            let to = pan.by(back).expect("moves while there is room");
            assert_eq!(to[axis], (at[axis] - STEP).max(0.0), "by 64, held at the start");
            at = to;
        }
        assert_eq!(pan.by(back), None, "at the start there is nowhere to go");
        while at[axis] < max[axis] {
            at = pan.by(forth).expect("moves while there is room");
            assert!(at[axis] <= max[axis]);
        }
        assert_eq!(at[axis], max[axis]);
        assert_eq!(pan.by(forth), None, "nor at the end");
        // The other axis is not touched by these keys.
        let other = 1 - axis;
        assert_eq!(at[other], target[other]);
    }

    #[test]
    fn diagram2_a_pan_by_hand_holds_while_the_step_stays_and_a_new_step_puts_the_view_back_on_its_focus() {
        let p = large();
        let (mut pan, first) = placed_at(&p, 7);
        let (size, extent) = (p.size, p.extent);
        assert_eq!(pan.due(0, size, extent), None);
        // By hand: the pan holds, however long the step is shown and whatever is reported.
        let moved = pan.by(if p.pan_max()[1] > 0.0 { Way::Up } else { Way::Left }).unwrap();
        assert_ne!(moved, first);
        report(&mut pan, [100.0, 50.0], moved);
        for _ in 0..3 {
            assert_eq!(pan.due(0, size, extent), None, "nothing is owed while the step is the same");
            assert!(!pan.lapse(100.0));
        }
        // The step changes: its focus (the first node, far from where the view is) is where the view goes, on the spring.
        assert_eq!(pan.due(1, size, extent), Some(Align::Arrive));
        let focus = vec![rect(&p, 0)];
        let target = p.pan(&focus, &[]);
        assert!(!within(&focus, moved, p.size), "the first node is out of the stage where the hand left it");
        assert_eq!(pan.align(Align::Arrive, &p, 1, focus, target, 10.0), Move::Glide(target));
        assert_eq!(pan.due(1, size, extent), None, "and that step is done with");
        assert!(!pan.away(), "no button while the glide is on its way");
        assert!(pan.due_at().is_some_and(|t| t > 10.0));
        assert!(!pan.lapse(10.1) && pan.lapse(11.0), "the wait for the glide ends");
    }

    #[test]
    fn diagram2_a_step_whose_focus_is_whole_in_the_stage_already_does_not_move_the_view() {
        let p = large();
        let (mut pan, first) = placed_at(&p, 7);
        let (size, extent) = (p.size, p.extent);
        // The view is where the last node is; the node before it is whole there too.
        let next = rect(&p, 6);
        assert!(within(&[next], first, p.size), "the node before the last is in the same window");
        let target = p.pan(&[next], &[]);
        assert_eq!(pan.align(Align::Arrive, &p, 1, vec![next], target, 5.0), Move::Stay);
        assert_eq!(pan.due(1, size, extent), None, "the step is taken");
        assert_eq!(pan.due(2, size, extent), Some(Align::Arrive), "and the next one is not");
        assert!(pan.due_at().is_none(), "nothing to wait for");
        assert!(!pan.away(), "the focus is in the stage: no button");
    }

    #[test]
    fn diagram2_recentre_goes_back_to_the_focus_and_the_button_shows_only_while_the_view_is_away_from_it() {
        let p = large();
        let (mut pan, target) = placed_at(&p, 7);
        assert!(!pan.away(), "at the focus: no button");
        assert_eq!(pan.recentre(1.0), Move::Stay, "and nothing to recentre");
        // Moved by hand until the focus is no longer whole in the stage.
        let way = if p.pan_max()[1] > 0.0 { Way::Up } else { Way::Left };
        let mut at = target;
        while within(&pan.focus, at, p.size) {
            at = pan.by(way).expect("the focus leaves the window before the start");
        }
        report(&mut pan, [100.0, 50.0], at);
        assert!(pan.away(), "the focus is out of the stage and the view is not where the step put it");
        assert_eq!(pan.recentre(2.0), Move::Glide(target), "`0` goes back, on the spring");
        assert!(!pan.away(), "and the button waits out the glide");
        assert!(pan.lapse(3.0));
        report(&mut pan, [100.0, 50.0], target);
        assert!(!pan.away(), "back at the focus: no button");
        // A view that is away but still shows its whole focus is not offered anything.
        let by = pan.by(Way::Down).or_else(|| pan.by(Way::Right));
        if let Some(to) = by {
            report(&mut pan, [100.0, 50.0], to);
            assert_eq!(pan.away(), !within(&pan.focus, to, p.size));
        }
    }

    #[test]
    fn diagram2_a_drag_carries_the_drawing_with_the_pointer_and_a_cancelled_one_puts_it_back() {
        let p = large();
        let (mut pan, target) = placed_at(&p, 7);
        assert_eq!(pan.drag([5.0, 5.0]), None, "a move with no press before it is nothing");
        pan.grab();
        let max = p.pan_max();
        // The drawing goes with the pointer: dragging down and right shows what is above and to the left.
        let to = pan.drag([10.0, 10.0]).unwrap();
        for a in 0..2 {
            assert_eq!(to[a], (target[a] - 10.0).clamp(0.0, max[a]), "axis {a}");
        }
        assert_eq!(pan.drag([-1e6, -1e6]), Some(max), "held to the end");
        assert_eq!(pan.drag([1e6, 1e6]), Some([0.0; 2]), "and to the start");
        assert_eq!(pan.release(true), Some(target), "cancelled: where it was when the pointer went down");
        assert_eq!(pan.drag([1.0, 1.0]), None, "and the drag is over");
        pan.grab();
        assert_eq!(pan.release(false), None, "a drag that ends is where it is");
    }

    #[test]
    fn diagram2_a_diagram_that_fits_ignores_the_pan_keys_and_never_offers_to_recentre() {
        let (nodes, edges) = chain(3);
        let p = layout(&nodes, &edges, [1100.0, 600.0]);
        assert!(!p.scrolls() && p.pan_max() == [0.0; 2] && p.extent == p.size);
        let (mut pan, target) = placed_at(&p, 2);
        assert_eq!(target, [0.0; 2]);
        for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
            assert_eq!(pan.by(way), None, "{way:?}");
        }
        assert_eq!(pan.recentre(1.0), Move::Stay);
        assert_eq!(pan.align(Align::Arrive, &p, 1, vec![rect(&p, 0)], [0.0; 2], 1.0), Move::Stay);
        // Whatever the window reports, there is nothing to be away from.
        report(&mut pan, [100.0, 50.0], [30.0, 30.0]);
        assert!(!pan.away());
    }

    #[test]
    fn diagram2_the_stage_is_put_at_the_focus_when_it_is_laid_out_and_again_when_it_is_resized_but_not_on_every_report() {
        let p = large();
        let mut pan = Pan::default();
        assert!(pan.needs_place(p.extent), "nothing is placed before the first layout");
        let focus = vec![rect(&p, 7)];
        let target = p.pan(&focus, &[]);
        pan.align(Align::Place, &p, 0, focus, target, 0.0);
        assert!(!pan.needs_place(p.extent));
        // The scroll moving is not a reason to place it again.
        report(&mut pan, [100.0, 50.0], [0.0, 0.0]);
        assert!(!pan.needs_place(p.extent));
        assert_eq!(pan.due(0, p.size, p.extent), None);
        // A stage of another size with the same extent is the poll's, as an arrival (the drawing is the same element and says nothing).
        assert_eq!(pan.due(0, [p.size[0] + 40.0, p.size[1]], p.extent), Some(Align::Arrive));
        // One with another extent is the drawing's own first report.
        assert!(pan.needs_place([p.extent[0] + 40.0, p.extent[1]]));
        // Forgotten (the view left the player): placed again the next time.
        pan.forget();
        assert!(pan.needs_place(p.extent));
    }

    #[test]
    fn diagram2_the_pan_keys_are_the_walk_acts_the_commands_name() {
        use crate::change::playback::WalkAct;
        for (name, way) in [("pan-left", Way::Left), ("pan-right", Way::Right), ("pan-up", Way::Up), ("pan-down", Way::Down)] {
            assert_eq!(WalkAct::parse(name), Some(WalkAct::Pan(way)));
        }
        assert_eq!(WalkAct::parse("recentre"), Some(WalkAct::Recentre));
        assert_eq!(WalkAct::parse("pan-diagonal"), None);
    }
}
