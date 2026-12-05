//! The progress ring of a sidebar row's change chip: empty for nothing done, an arc from twelve o'clock for the share that is, the done check once all of it is. Its numbers are the
//! tooltip's: a ring is the same thing in every row.

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::tokens::{border::{Borders as _, RING as STROKE}, radius};
use rune_kit::Kit;
use rune::{El, Shape, canvas, el};

/// The ring's size: a 14 pt circle, a little under the 20 pt chip that holds it.
pub const SIZE: f32 = 14.0;

/// A ring for `share` (0 to 1) of the work done: keys `chip-ring` (with `chip-arc` inside it once some is done) or, when all is, `chip-done`'s successor, the done mark `chip-done`.
pub fn progress(k: &Kit, share: f32) -> El {
    let c = crate::tokens::colors(k.dark);
    let share = share.clamp(0.0, 1.0);
    if share >= 1.0 {
        // All of it seen is done, and done (of an agent or of reading) is the accent check; the arc on the way is `success` ("passed" is the one thing it means).
        return agent_mark(k, "chip", AgentState::Done, MarkSize::Glyph).a11y_hidden();
    }
    let ring = el().key("chip-ring").size(SIZE, SIZE).radius(radius::round(SIZE)).ring(c.border_strong).a11y_hidden();
    if share <= 0.0 {
        return ring;
    }
    // Clockwise from twelve o'clock on the ring's own stroke (the circle's radius less half the stroke).
    let r = SIZE / 2.0 - STROKE / 2.0;
    let steps = ((share * 48.0).ceil() as usize).max(2);
    let points: Vec<[f32; 2]> = (0..=steps)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + share * std::f32::consts::TAU * i as f32 / steps as f32;
            [SIZE / 2.0 + r * a.cos(), SIZE / 2.0 + r * a.sin()]
        })
        .collect();
    ring.child(canvas(Shape::new().stroke(points, STROKE, c.accent)).key("chip-arc").absolute(-STROKE, -STROKE).size(SIZE, SIZE))
}
