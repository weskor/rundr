//! The Review dwell rule, pure: a changed line counts as seen once it has stayed inside the viewport for the dwell time
//! without a break. The tracker knows lines and clock readings only; the caller decides when watching is allowed at all
//! (window active, view in front in Review, nothing floating over it, a key pressed) and clears the tracker when it is
//! not. Port of `tools/explain-mr/src/renderer/review/dwell.ts`.
//!
//! The time is the window's clock in seconds (`Tx::clock`, which a headless run steps virtually), so a script and a
//! person see the same waits. A line is due when `now >= since + dwell`: computed the same way where the caller asks for
//! a wake-up, so a wake at [`Dwell::next_due`] always finds the line due.

use std::collections::BTreeMap;

/// How long a changed line stays in view before it counts as seen, in seconds (600 ms).
pub const LINE: f64 = 0.6;

/// The dwell time: [`LINE`], or `RUNDR_EXPLAIN_DWELL_LINE_MS` (milliseconds) where it is set to a number. A test seam: read only where
/// [`crate::scenes::seam`] allows it.
pub fn line_secs() -> f64 {
    secs_from(crate::scenes::seam("RUNDR_EXPLAIN_DWELL_LINE_MS").as_deref())
}

pub(crate) fn secs_from(ms: Option<&str>) -> f64 {
    ms.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).map_or(LINE, |v| v / 1000.0)
}

/// A line of the diff, by the kit's file index, the hunk in it and the line in the hunk.
pub type Key = (u32, u32, u32);

#[derive(Debug, Default)]
pub struct Dwell {
    /// Line, and the clock reading it came into view at.
    watched: BTreeMap<Key, f64>,
}

impl Dwell {
    /// Sets the lines now in view. A line that was already watched keeps its start, a new one starts at `now`, and a
    /// line that left the view is forgotten: coming back starts it afresh.
    pub fn observe(&mut self, visible: impl IntoIterator<Item = Key>, now: f64) {
        let mut next = BTreeMap::new();
        for key in visible {
            next.insert(key, self.watched.get(&key).copied().unwrap_or(now));
        }
        self.watched = next;
    }

    /// The lines watched for `dwell` seconds or longer, in order. They stop being watched.
    pub fn take_due(&mut self, now: f64, dwell: f64) -> Vec<Key> {
        let due: Vec<Key> = self.watched.iter().filter(|(_, since)| now >= **since + dwell).map(|(key, _)| *key).collect();
        for key in &due {
            self.watched.remove(key);
        }
        due
    }

    /// When the first watched line is due, on the clock `observe` was given; `None` when nothing is watched.
    pub fn next_due(&self, dwell: f64) -> Option<f64> {
        self.watched.values().map(|since| *since + dwell).min_by(f64::total_cmp)
    }

    /// Forgets everything: the window lost focus, something opened over the view, or the mode changed.
    pub fn clear(&mut self) {
        self.watched.clear();
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.watched.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: f64 = 0.6;

    #[test]
    fn nothing_is_due_before_the_dwell_and_the_line_is_due_exactly_at_it() {
        let mut d = Dwell::default();
        d.observe([(0, 0, 3)], 10.0);
        assert!(d.take_due(10.0, D).is_empty());
        assert!(d.take_due(10.0 + 0.599, D).is_empty());
        assert_eq!(d.next_due(D), Some(10.0 + D));
        assert_eq!(d.take_due(10.0 + D, D), vec![(0, 0, 3)], "due exactly at the dwell");
        assert!(d.take_due(20.0, D).is_empty(), "once: a line taken is no longer watched");
        assert_eq!(d.next_due(D), None);
    }

    #[test]
    fn a_wake_at_the_due_time_finds_the_line_due_whatever_the_float_arithmetic() {
        let mut d = Dwell::default();
        for since in [0.7, 1.1, 0.1 + 0.2, 123.456] {
            d.observe([(0, 0, 0)], since);
            let due = d.next_due(D).unwrap();
            assert_eq!(d.take_due(due, D).len(), 1, "since {since}");
        }
    }

    #[test]
    fn a_line_that_stays_keeps_its_start_and_a_new_one_starts_late() {
        let mut d = Dwell::default();
        d.observe([(0, 0, 1)], 1.0);
        d.observe([(0, 0, 1), (0, 0, 2)], 1.4);
        assert_eq!(d.take_due(1.6, D), vec![(0, 0, 1)], "the first has been in view since 1.0");
        d.observe([(0, 0, 2)], 1.7);
        assert_eq!(d.take_due(2.0, D), vec![(0, 0, 2)], "the second since 1.4");
    }

    #[test]
    fn a_line_that_leaves_marks_nothing_and_one_that_returns_starts_afresh() {
        let mut d = Dwell::default();
        d.observe([(0, 0, 1)], 0.0);
        d.observe([], 0.5);
        assert!(d.is_empty());
        d.observe([(0, 0, 1)], 0.9);
        assert!(d.take_due(1.4, D).is_empty(), "0.5 s since it came back, not 1.4");
        assert_eq!(d.take_due(1.5, D), vec![(0, 0, 1)]);
    }

    #[test]
    fn clearing_forgets_every_line() {
        let mut d = Dwell::default();
        d.observe([(0, 0, 1), (1, 0, 0)], 0.0);
        d.clear();
        assert!(d.take_due(100.0, D).is_empty());
        assert_eq!(d.next_due(D), None);
    }

    #[test]
    fn the_dwell_is_600_ms_unless_the_environment_says_a_number() {
        assert_eq!(secs_from(None), 0.6);
        assert_eq!(secs_from(Some("250")), 0.25);
        assert_eq!(secs_from(Some(" 0 ")), 0.0);
        assert_eq!(secs_from(Some("soon")), 0.6);
        assert_eq!(secs_from(Some("-5")), 0.6);
    }
}
