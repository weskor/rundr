//! What the tests of the features that send text to an agent (ask the agent, send notes, Rewind's Send, a step's question) share, now that a person's send goes through the delivery machine
//! ([`super::send`]): the terminal a send is shown in.

use rundr_core::programs::Program;
use rundr_core::terminal::{Report, TerminalRecord};
use rundr_automations::scene_agent::SceneAgent;
use crate::state::Rundr;

/// The instant these tests are at (the window's clock is pinned to it, and what the record says of the agent's report is a minute before).
pub const T0: i64 = 1_800_000_000_000;

/// Terminal `address` runs `program` (a known agent program, `key` its key) and reported `idle` a minute ago, as the core's listing says.
pub fn reporting(s: &mut Rundr, address: &str, program: &str) {
    let key = program.to_lowercase().replace(' ', "-");
    s.model.set_word(address, Some("idle".into()), Some("claude-code".into()), true);
    s.known.live.insert(
        address.to_owned(),
        TerminalRecord {
            title: address.into(),
            live: true,
            status: Some("idle".into()),
            status_ms: Some(T0 as u64 - 60_000),
            report: Report { app: Some("claude-code".into()), kind: None },
            program: Program { name: program.into(), key, icon: Some("claude".into()), agent: true, ..Default::default() },
            ..Default::default()
        },
    );
}

/// The window's own terminal for `pane`, showing `agent`'s screen (a scene's stand-in for Claude Code): what a send reads its screen from and types into.
pub fn show(s: &mut Rundr, pane: &str, address: &str, agent: SceneAgent) {
    // A window has fitted its terminal to the pane already: keep it (a new one is resized by the next frame, and a screen that reflows between two looks is a screen that is changing).
    if s.panes.terms.get(pane).is_none_or(|slot| slot.address != address) {
        let term = rundr_term::Terminal::new(crate::look::terminal_config(&s.settings, s.dark()));
        s.panes.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
    }
    crate::scenes::agent::install(s, address, agent);
}

/// An agent that reported `idle` at an empty input line, in the pane that shows terminal `address`.
pub fn idle_agent(s: &mut Rundr, address: &str, program: &str) {
    reporting(s, address, program);
    if let Some(pane) = s.model.pane_of(address) {
        show(s, &pane, address, SceneAgent::idle());
    }
}

/// What was last sent for `space`, as text.
pub fn typed_text(s: &mut Rundr, space: &str) -> Option<String> {
    s.delivery.sent.last(space).cloned()
}
