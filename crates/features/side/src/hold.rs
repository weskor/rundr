//! The terminals' resizes while the divider moves. A terminal reports its new grid whenever a layout changes the number of columns or rows, which is once for every column the divider
//! crosses: at a drag's speed that is dozens a second, and each reaches the program in the terminal as a window-size change (an agent's screen redraws for every one). While the
//! divider is dragged the grid is told to the core at most every [`EVERY`] seconds and once more, at the end, with the last size: the terminal on screen follows the pointer all the
//! way (its own grid is fitted at once), only the messages are held back. A 1 s drag sends at most 20 and the last, and never more than the columns it crossed.

use std::collections::HashMap;

/// The least time between two flushes, in seconds.
pub const EVERY: f64 = 0.05;

#[derive(Debug, Default)]
pub struct Holds {
    /// The last size reported for each terminal (by its key), not yet sent.
    pending: HashMap<String, (u16, u16)>,
    /// When the last flush was.
    last: Option<f64>,
}

impl Holds {
    pub fn hold(&mut self, key: &str, cols: u16, rows: u16) {
        self.pending.insert(key.to_owned(), (cols, rows));
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// What is to be sent at `now`: everything when `force` (the drag ended), else everything once [`EVERY`] has passed since the last flush, else nothing.
    pub fn due(&mut self, now: f64, force: bool) -> Vec<(String, u16, u16)> {
        if self.pending.is_empty() || !(force || self.last.is_none_or(|t| now - t >= EVERY)) {
            return Vec::new();
        }
        self.last = Some(now);
        self.pending.drain().map(|(k, (c, r))| (k, c, r)).collect()
    }

    /// Seconds from `now` until something held is due; none when nothing is held.
    pub fn wait(&self, now: f64) -> Option<f64> {
        (!self.pending.is_empty()).then(|| self.last.map_or(0.0, |t| (t + EVERY - now).max(0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_of_dragging_sends_a_few_resizes_and_the_last_size_is_always_sent() {
        let mut holds = Holds::default();
        let mut sent: Vec<(String, u16, u16)> = Vec::new();
        // 60 frames a second, one more column in each.
        for frame in 0..60u16 {
            let now = f64::from(frame) / 60.0;
            holds.hold("t1", 100 + frame, 40);
            sent.extend(holds.due(now, false));
        }
        sent.extend(holds.due(1.0, true));
        assert!(sent.len() <= 21, "{} resizes in a second", sent.len());
        assert_eq!(sent.last(), Some(&("t1".to_owned(), 159, 40)), "the size the drag ended at reaches the core");
        assert!(holds.is_empty());
    }

    #[test]
    fn nothing_held_is_nothing_sent_and_nothing_waited_for() {
        let mut holds = Holds::default();
        assert!(holds.due(5.0, true).is_empty());
        assert_eq!(holds.wait(5.0), None);
    }
}
