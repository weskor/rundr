//! What an agent's row in the sidebar can unfold, as the window drives it (`rundr_shell::activity` derives what it says): whether a row is unfolded (kept in `ui.json`), and the clock's tick.

use crate::state::Rundr;
use rundr_shell::activity::{Activity, derive};
use rundr_shell::agents::Kid;

impl Rundr {
    /// Whether `address`'s row is unfolded (the person's own choice, kept in `ui.json` and never synced; folded until they open it).
    pub fn activity_open(&self, address: &str) -> bool {
        self.ui.agents_open.iter().any(|a| a == address)
    }

    pub fn toggle_activity(&mut self, address: &str, tx: &mut rune::Tx) {
        rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Fold);
        rundr_shell::agents::toggle(&mut self.ui.agents_open, address);
        self.save_ui();
    }

    /// An agent's state changed since the last look: this commit moves its row and swaps its mark (`Reason::Status`).
    pub fn agents_moved(&mut self, tx: &mut rune::Tx) {
        let (rows, kids) = (self.agent_rows(), self.kids());
        if self.tracker.moved(&rows, &kids) {
            rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Status);
        }
    }

    /// What `address` unfolds to now.
    pub fn activity(&self, kids: &[Kid], address: &str) -> Activity {
        derive(&self.live, kids, address, self.activity_clock.drawn(), self.tracker.since(address))
    }

    /// Runs twice a second: true when a time an unfolded row shows reads differently from the last look, so the window draws it (the odometer rolls the digits
    /// that changed). A time that counts in seconds asks once a second, one that counts in minutes (an hour and more) once a minute, and finished
    /// sub-agents and a folded row ask never. A pinned clock (a scene's, a test's) asks only when it is moved to a time that reads differently.
    pub fn activity_tick(&mut self) -> bool {
        if self.ui.agents_open.is_empty() || self.rail() {
            return false;
        }
        let second = self.activity_clock.now() / 1000;
        if second == self.activity_clock.second {
            return false;
        }
        self.activity_clock.second = second;
        let kids = self.kids();
        let shown: Vec<String> = self.ui.agents_open.iter().flat_map(|a| derive(&self.live, &kids, a, self.activity_clock.now(), self.tracker.since(a)).times()).map(rundr_ui::when::short).collect();
        if shown == self.activity_clock.shown {
            return false;
        }
        self.activity_clock.shown = shown;
        true
    }
}
