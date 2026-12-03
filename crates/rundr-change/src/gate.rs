use crate::Mode;
use crate::{Change, Views};
use rundr_settings::seq::Act;

/// Whether `act` is a movement of the cursor through the diff (the keys the dwell waits for).
pub fn is_movement(act: Act) -> bool {
    matches!(act, Act::Down | Act::Up | Act::Top | Act::Bottom | Act::HalfDown | Act::HalfUp | Act::NextHunk | Act::PrevHunk | Act::NextFile | Act::PrevFile)
}

impl<V: Views> Change<V> {
    /// What a key or a press that this view handled says about reading: it was movement (the dwell may start), or it is the view's own doing
    /// that the scroll that follows it must not be taken for the wheel.
    pub fn heard(&mut self, act: Act, now: f64) {
        self.own_scroll(now);
        // With the keys in the rail of steps, `j` and `k` move the rail, not the diff.
        if is_movement(act) && !self.lesson.rail.focus && self.mode == Mode::Review {
            self.reading.moved = true;
        }
    }
    /// The scroll that follows now is this view's own (a key was handled, a row was pressed, a jump was made).
    pub fn own_scroll(&self, now: f64) {
        self.nav.scroll_ours.set(now + OWN_SCROLL);
    }
    /// The person has not moved: a mode key, a source change, a jump from another mode, a press on a header or a link.
    pub fn forget_movement(&mut self) {
        self.reading.moved = false;
        self.nav.scroll_seen.set(None);
    }
    /// Looks at where the diff's scroll area is: a change of it at a time nothing of this view's explains is the wheel, a trackpad or a drag of the
    /// scroll bar, which is movement. What explains a scroll: a key or a press just now ([`ChangeView::own_scroll`]), the cursor having gone somewhere
    /// (a jump from the tree, the notes or the search scrolls to it, with a spring that takes a moment), other rows or another viewport.
    pub fn watch_scroll(&mut self, now: f64) {
        let at = self.nav.scroll_y.get();
        let seen = (at, self.body.rows_rev, self.nav.scroll_box.get(), self.nav.cursor);
        let Some((was, rev, size, cursor)) = self.nav.scroll_seen.replace(Some(seen)) else { return };
        if size != seen.2 {
            // The viewport is laid out or resized: the offset it clamps to is not the wheel's.
            return;
        }
        if rev != seen.1 || cursor != seen.3 {
            self.own_scroll(now);
        } else if (at - was).abs() > 0.5 && now >= self.nav.scroll_ours.get() {
            self.reading.moved = true;
        }
    }
}

/// How long after a key or a press a change of the scroll is taken to be the view following its own cursor, in seconds: the scroll to the cursor
/// is a spring and takes a few hundred milliseconds to land.
pub const OWN_SCROLL: f64 = 0.8;
