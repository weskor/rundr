//! What the tests of the features that send text to an agent (ask the agent, send notes, Rewind's Send, a step's question) share, now that a person's send goes through the delivery machine
//! ([`super::send`]): the terminal a send reads its screen from and types into, and the clock that carries the machine through its second look.

use rundr_automations::scene_agent::SceneAgent;
use crate::state::Rundr;
use rune::Tx;
use serde_json::json;

/// The instant these tests are at (the window's clock is pinned to it, and what the record says of the agent's report is a minute before).
pub const T0: i64 = 1_800_000_000_000;

/// Terminal `address` runs `program` (a known agent program, `key` its key) and reported `idle` a minute ago, as the core's listing says.
pub fn reporting(s: &mut Rundr, address: &str, program: &str) {
    let key = program.to_lowercase().replace(' ', "-");
    s.model.set_word(address, Some("idle".into()), Some("claude-code".into()), true);
    s.live.insert(
        address.to_owned(),
        json!({ "title": address, "state": "live", "status": "idle", "status_ms": T0 - 60_000, "report": { "state": "idle", "app": "claude-code" }, "program": { "name": program, "key": key, "icon": "claude", "tint": false, "shell": false, "agent": true } }),
    );
}

/// The window's own terminal for `pane`, showing `agent`'s screen (a scene's stand-in for Claude Code): what a send reads its screen from and types into.
pub fn show(s: &mut Rundr, pane: &str, address: &str, agent: SceneAgent) {
    // A window has fitted its terminal to the pane already: keep it (a new one is resized by the next frame, and a screen that reflows between two looks is a screen that is changing).
    if s.terms.get(pane).is_none_or(|slot| slot.address != address) {
        let term = rundr_term::Terminal::new(crate::look::terminal_config(&s.settings, s.dark()));
        s.terms.insert(pane.to_owned(), crate::terms::TermSlot { key: pane.to_owned(), address: address.to_owned(), term, channel: None, token: 0, attaching: false, ended: None, lost: false, title: address.to_owned() });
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

/// The window's clock goes on in half seconds for two seconds from where it is, polling the sends at each: the machine looks at a screen twice, 400 ms apart, so a send is typed by the end.
pub fn settle(s: &mut Rundr) {
    let begin = rundr_feature_automations_ui::autos_now(s);
    for turn in 1..=4 {
        s.activity_clock.pin((begin + turn * 500) as u64);
        s.poll_sends(&mut Tx::default());
    }
}

/// What was last typed for `space` once the sends have settled, as text: a paste's wrapper (what asks the program to take it as pasted, not typed) is not text, and is taken off.
pub fn typed_text(s: &mut Rundr, space: &str) -> Option<String> {
    settle(s);
    let bytes = s.tell.last(space).map(|(_, bytes)| bytes.clone())?;
    let text = String::from_utf8(bytes).expect("typed text is UTF-8");
    Some(text.strip_prefix("\u{1b}[200~").and_then(|t| t.strip_suffix("\u{1b}[201~")).map_or(text.clone(), str::to_owned))
}
