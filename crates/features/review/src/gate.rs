//! The gate in front of Review's dwell. A line is seen once it has stayed in the viewport for the dwell time, but only while the person is
//! reading: the dwell starts after a MOVEMENT in the diff since Review was entered and not before. Movement is a motion key (`j`, `k`,
//! `ctrl-d`, `ctrl-u`, `gg`, `G`, `]c`, `[c`, `]`, `[`) or a wheel or trackpad scroll; a mode key, a source change (`]g`, `[g`, the picker), a
//! jump in from another mode, a press on a header or a link, and anything opening over the diff (a dialog, a picker, a panel, the composer, the
//! search) are not, and end the movement that was: the person has to move again before the screen is read.
//!
//! What the dwell marks is only the thin per-line "seen" mark. It never ticks a file, never completes a hunk and never feeds the sidebar's chip
//! (see `rundr_explain::coverage`: "viewed" is a mark the person puts, with the box, `M` or `m`).

use crate::prelude::*;
use rundr_change::Mode;

pub trait GateActs: ReviewHost {
    /// Keeps the gate of the front view: what is not Review, or opens over the diff, ends the movement; in Review the scroll is looked at for the
    /// wheel. Runs in every poll, before the dwell is asked to watch.
    fn change_gate(&mut self, id: &str, now: f64) {
        let over = self.window_floats() || self.review().picker.is_open() || self.review().commits_pick.is_open();
        let Some(v) = self.view_mut(id) else { return };
        if over || v.mode != Mode::Review || v.nav.search.open || v.covered() {
            v.forget_movement();
        } else {
            v.watch_scroll(now);
        }
    }
}
impl<H: ReviewHost> GateActs for H {}
