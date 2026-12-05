//! "Ask the agent about a selection": one question about some lines of the change, typed into the space's agent terminal as a reference the agent
//! can open itself (`[rundr] src/a.rs:12-14 (new side, all changes): why?`), never the code. It is also what a step's question in the Read layout does,
//! so there is one rule for both.
//!
//! **An explicit press is the person's own act.** It needs no automation, and it is not held to the automations' one message a minute or their screen guard. It is one call to herdr-core's
//! `terminal.send` ([`super::send`]): no `if`, never `force`. The core pastes the text and presses Enter (so a question is asked, not left on the input line), waits for what the person is typing
//! themselves, and refuses a program that is asking something: then **nothing is sent** and a dialog offers to copy the text. Where rundr has no status for the terminal (never reported, not a known
//! agent) the person confirms first ("Send anyway"). What it keeps of [`super::tell`]: the text is plain (`rundr_automations::text::clean`: no escape sequence, no control character, one line, at
//! most [`rundr_automations::text::MESSAGE_MAX`] characters). Nothing is sent to a model by rundr: the text goes where the keyboard would put it, or to the clipboard.
//!
//! The target is a terminal of the space that runs a known agent program (`programs.rs`, as the live record says), shown or not, most recently focused first. One, or the one the person chose for
//! good (the core label `rundr.main=1`, "Always use this agent for this workspace"): it. Several: the Change view asks which. None: the text is copied.

use rundr_automations::ask::{Agent, Choice, Payload};
use crate::state::Rundr;
use crate::titles;
use rundr_core::model::Tab;
use rune::Tx;
use serde_json::Value;

/// The panes of `tab` that show a terminal, most recently focused first: the focused one, the ones it left (newest first), then the rest in the
/// layout's order.
pub fn pane_order(tab: &Tab) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |id: &str| {
        if tab.root.find(id).is_some_and(|n| n.terminal().is_some()) && !out.iter().any(|o| o == id) {
            out.push(id.to_owned());
        }
    };
    if let Some(focused) = tab.focused_pane() {
        add(&focused);
    }
    for id in tab.before.iter().rev() {
        add(id);
    }
    for n in tab.root.panes() {
        add(&n.id);
    }
    out
}

/// The toast's words for a text that went to the clipboard.
const COPIED: &str = "question copied";

impl Rundr {
    /// The agents of `space`, most recently focused first: the tab in front, then the others in the strip's order, each with its focused pane
    /// first and then the panes it left.
    pub fn ask_agents(&self, space: &str) -> Vec<Agent> {
        self.ask_agents_where(space, |record| record["program"]["agent"] == true)
    }

    /// The terminals of `space` whose record `keep` accepts, in the order of [`Rundr::ask_agents`].
    pub(crate) fn ask_agents_where(&self, space: &str, keep: impl Fn(&Value) -> bool) -> Vec<Agent> {
        let Some(space) = self.model.space(space) else { return Vec::new() };
        let front = space.active_tab().map(|t| t.id.as_str());
        let mut tabs: Vec<&Tab> = space.tabs.iter().collect();
        tabs.sort_by_key(|t| Some(t.id.as_str()) != front);
        let mut out = Vec::new();
        for tab in tabs {
            for pane in pane_order(tab) {
                let Some(own) = tab.root.find(&pane).and_then(|n| n.terminal()) else { continue };
                let address = self.swapped.get(&pane).map_or(own, String::as_str);
                let Some(record) = self.live.get(address).filter(|r| keep(r)) else { continue };
                let program = &record["program"];
                let name = program["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("agent");
                let key = self.pane_key(&pane);
                let tab_title = titles::tab_label(&titles::tab_title(&tab.name(), program["name"].as_str(), program["key"].as_str(), record["title"].as_str().unwrap_or_default()), program["name"].as_str());
                out.push(Agent {
                    main: record.pointer("/labels/rundr.main").and_then(Value::as_str) == Some("1"),
                    key,
                    address: address.to_owned(),
                    name: name.to_owned(),
                    icon: program["icon"].as_str().map(str::to_owned),
                    tint: program["tint"] != false,
                    tab: tab.id.clone(),
                    tab_title,
                    queueable: record["status"] == "working" && self.automations.as_ref().is_some_and(|a| a.client.queues()),
                });
            }
        }
        out
    }

    /// Sends `text` to `agent`'s terminal for `space`, or copies it, or asks. A toast says what happened: "Sent to <agent>" with "Show terminal", or why the text is on the clipboard. `payload`: what the
    /// text is about, for the send's record.
    pub fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, tx: &mut Tx) {
        self.ask_deliver_as(space, agent, text, payload, COPIED, tx);
    }

    /// [`Rundr::ask_deliver`] with the words for what was copied; the notes in the payload are stamped once it was sent ([`Rundr::send_to_agent`]).
    pub fn ask_deliver_as(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, copied: &str, tx: &mut Tx) {
        self.send_to_agent(space, agent, text, copied, payload, tx);
    }

    /// `text` on the clipboard, and `title` as the toast.
    pub fn ask_copy(&mut self, text: String, title: String, tx: &mut Tx) {
        tx.copy(text);
        self.toast(title, "", false, None);
    }

    /// A choice of [`Choice::None`]: the text is copied and the toast says why.
    pub fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx) {
        self.ask_unreachable_as(choice, text, COPIED, tx);
    }

    /// [`Rundr::ask_unreachable`] with the words for what was copied ("question copied", "notes copied").
    pub fn ask_unreachable_as(&mut self, _choice: &Choice, text: String, copied: &str, tx: &mut Tx) {
        let title = format!("No agent in this space \u{b7} {copied}");
        self.ask_copy(text, title, tx);
    }
}
