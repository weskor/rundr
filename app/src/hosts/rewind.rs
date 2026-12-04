//! Rewind, in the window: the feature's host (`rundr_feature_rewind::RewindHost`) on the state. The recorder, the scrubber and the folders are the feature's
//! (`crates/features/rewind`); the agents a path may be typed into, and the clipboard where there is none, are the window's (the Changes view's ask seam).

use rundr_automations::ask::{Choice, choose};
use crate::state::Rundr;
use rundr_feature_rewind::{RewindHost, Rewinder};
use rune::Tx;

impl RewindHost for Rundr {
    fn rewind(&self) -> &Rewinder {
        &self.toolbox.rewind
    }

    fn rewind_mut(&mut self) -> &mut Rewinder {
        &mut self.toolbox.rewind
    }

    fn send_to_agent(&mut self, text: String, tx: &mut Tx) {
        match self.model.active.clone() {
            Some(space) => match choose(self.ask_agents(&space)) {
                Choice::One(agent) => self.ask_deliver(&space, &agent, text, Default::default(), tx),
                Choice::Many(mut agents) => {
                    let agent = agents.remove(0);
                    self.ask_deliver(&space, &agent, text, Default::default(), tx);
                }
                other => self.ask_unreachable(&other, text, tx),
            },
            None => self.ask_copy(text, "No space to type into \u{b7} the path was copied".to_owned(), tx),
        }
    }
}
