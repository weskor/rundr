//! The agent a scene (or a test that has no core) types into, behind the window's terminals: it is put behind a terminal and what is typed is echoed from it. The agent's screens are
//! `rundr_automations::scene_agent`.

use crate::state::Rundr;
use rundr_automations::scene_agent::SceneAgent;

/// Puts `agent` behind the terminal at `address`: every slot that shows it is painted with it, and what is typed into it is echoed from now on.
pub fn install(s: &mut Rundr, address: &str, agent: SceneAgent) {
    let paint = agent.paint();
    for slot in s.panes.terms.values().filter(|t| t.address == address) {
        slot.term.write(paint.as_bytes());
    }
    s.autos.scene_agents.insert(address.to_owned(), agent);
}

/// What typing `bytes` into the terminal of slot `key` does to the agent behind it, if a scene put one there: it shows it.
pub fn echo(s: &mut Rundr, key: &str, bytes: &[u8]) {
    let Some(address) = s.panes.terms.get(key).map(|t| t.address.clone()) else { return };
    let Some(agent) = s.autos.scene_agents.get_mut(&address) else { return };
    agent.apply(bytes);
    let paint = agent.paint();
    for slot in s.panes.terms.values().filter(|t| t.address == address) {
        slot.term.write(paint.as_bytes());
    }
}
