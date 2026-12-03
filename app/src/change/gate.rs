//! The gate in front of Review's dwell. A line is seen once it has stayed in the viewport for the dwell time, but only while the person is
//! reading: the dwell starts after a MOVEMENT in the diff since Review was entered and not before. Movement is a motion key (`j`, `k`,
//! `ctrl-d`, `ctrl-u`, `gg`, `G`, `]c`, `[c`, `]`, `[`) or a wheel or trackpad scroll; a mode key, a source change (`]g`, `[g`, the picker), a
//! jump in from another mode, a press on a header or a link, and anything opening over the diff (a dialog, a picker, a panel, the composer, the
//! search) are not, and end the movement that was: the person has to move again before the screen is read.
//!
//! What the dwell marks is only the thin per-line "seen" mark. It never ticks a file, never completes a hunk and never feeds the sidebar's chip
//! (see `rundr_explain::coverage`: "viewed" is a mark the person puts, with the box, `M` or `m`).

use rundr_settings::seq::Act;
use super::{ChangeView, Mode, Rundr};

/// How long after a key or a press a change of the scroll is taken to be the view following its own cursor, in seconds: the scroll to the cursor
/// is a spring and takes a few hundred milliseconds to land.
pub const OWN_SCROLL: f64 = 0.8;

/// Whether `act` is a movement of the cursor through the diff (the keys the dwell waits for).
pub fn is_movement(act: Act) -> bool {
    matches!(act, Act::Down | Act::Up | Act::Top | Act::Bottom | Act::HalfDown | Act::HalfUp | Act::NextHunk | Act::PrevHunk | Act::NextFile | Act::PrevFile)
}

impl ChangeView {
    /// What a key or a press that this view handled says about reading: it was movement (the dwell may start), or it is the view's own doing
    /// that the scroll that follows it must not be taken for the wheel.
    pub fn heard(&mut self, act: Act, now: f64) {
        self.own_scroll(now);
        // With the keys in the rail of steps, `j` and `k` move the rail, not the diff.
        if is_movement(act) && !self.rail.focus && self.mode == Mode::Review {
            self.moved = true;
        }
    }

    /// The scroll that follows now is this view's own (a key was handled, a row was pressed, a jump was made).
    pub fn own_scroll(&self, now: f64) {
        self.scroll_ours.set(now + OWN_SCROLL);
    }

    /// The person has not moved: a mode key, a source change, a jump from another mode, a press on a header or a link.
    pub fn forget_movement(&mut self) {
        self.moved = false;
        self.scroll_seen.set(None);
    }

    /// Looks at where the diff's scroll area is: a change of it at a time nothing of this view's explains is the wheel, a trackpad or a drag of the
    /// scroll bar, which is movement. What explains a scroll: a key or a press just now ([`ChangeView::own_scroll`]), the cursor having gone somewhere
    /// (a jump from the tree, the notes or the search scrolls to it, with a spring that takes a moment), other rows or another viewport.
    pub fn watch_scroll(&mut self, now: f64) {
        let at = self.scroll_y.get();
        let seen = (at, self.rows_rev, self.scroll_box.get(), self.cursor);
        let Some((was, rev, size, cursor)) = self.scroll_seen.replace(Some(seen)) else { return };
        if size != seen.2 {
            // The viewport is laid out or resized: the offset it clamps to is not the wheel's.
            return;
        }
        if rev != seen.1 || cursor != seen.3 {
            self.own_scroll(now);
        } else if (at - was).abs() > 0.5 && now >= self.scroll_ours.get() {
            self.moved = true;
        }
    }
}

impl Rundr {
    /// Keeps the gate of the front view: what is not Review, or opens over the diff, ends the movement; in Review the scroll is looked at for the
    /// wheel. Runs in every poll, before the dwell is asked to watch.
    pub(super) fn change_gate(&mut self, id: &str, now: f64) {
        let over = !self.overlays.is_empty() || self.change_picker.is_open() || self.change_commits.is_open() || self.change_menu_open() || self.change_notices_showing();
        let Some(v) = self.changes.get_mut(id) else { return };
        if over || v.mode != Mode::Review || v.search.open || v.covered() {
            v.forget_movement();
        } else {
            v.watch_scroll(now);
        }
    }
}
