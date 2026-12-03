//! "Ask the agent about a selection": one question about some lines of the change, typed into the space's agent terminal as a reference the agent
//! can open itself (`[rundr] src/a.rs:12-14 (new side, all changes): why?`), never the code. It is also what a step's question in the Read layout does,
//! so there is one rule for both.
//!
//! **An explicit press is the person's own act, and it is not trusted more than an automation is.** It needs no automation, and it is not held to the automations' one message a minute. It goes
//! through the delivery machine's second origin ([`super::send`]): the same report and screen checks, and when they do not pass **nothing is typed**: a dialog says what rundr sees and offers to
//! copy the text, to type it anyway (only where typing cannot answer anything) or to cancel. What it keeps of [`super::tell`]: the text is plain (`rundr_automations::text::clean`: no escape sequence, no control
//! character, one line, at most [`rundr_automations::text::MESSAGE_MAX`] characters), no Enter is ever pressed, the person is not typed over (a terminal they typed in during the last ten seconds is left alone: the text
//! is copied instead), and it goes into a terminal the app can type into. Nothing is sent to a model by rundr and nothing starts a generation: the text goes where the keyboard would put it, or to
//! the clipboard.
//!
//! The target is a terminal of the space that runs a known agent program (`programs.rs`, as the live record says), most recently focused first.
//! One: it. Several: the Change view asks which. None: the text is copied.

use rundr_automations::ask::{Agent, Choice};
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
                let tab_title = titles::tab_label(&titles::tab_title(&tab.name, program["name"].as_str(), program["key"].as_str(), record["title"].as_str().unwrap_or_default()), program["name"].as_str());
                out.push(Agent {
                    attached: self.core.is_none() || self.terms.get(&key).is_some_and(|t| t.channel.is_some()),
                    key,
                    address: address.to_owned(),
                    name: name.to_owned(),
                    icon: program["icon"].as_str().map(str::to_owned),
                    tint: program["tint"] != false,
                    tab: tab.id.clone(),
                    tab_title,
                });
            }
        }
        out
    }

    /// Types `text` into `agent`'s terminal for `space`, or copies it, or asks. Plain text with no Enter: a question the person asks is never submitted for them (the old "Press Enter after
    /// it" switch is gone with "Tell the agent"; an automation's mode says when Enter is pressed). A terminal the person typed in a moment ago is not typed over. A toast says what
    /// happened: "Typed into <agent>" with "Show terminal", or why the text is on the clipboard. `_question` (whether the text is a person's question) is kept for the callers that say it.
    pub fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, _question: bool, tx: &mut Tx) {
        self.ask_deliver_as(space, agent, text, Vec::new(), COPIED, tx);
    }

    /// [`Rundr::ask_deliver`] with the words for what was copied, and the notes (`told`) the text is made of, stamped once it was typed.
    ///
    /// **A person's send runs the same checks an automation's message does** ([`Rundr::send_to_agent`]): the agent's report, the screen, a second look. When they pass it is typed (never with Enter);
    /// when they do not **nothing is typed** and a dialog says what rundr sees and offers to copy the text, to type it anyway where typing cannot answer anything, or to cancel. Typing is after
    /// the second look, so it follows the press by about half a second.
    pub fn ask_deliver_as(&mut self, space: &str, agent: &Agent, text: String, told: Vec<rundr_automations::ask::Told>, copied: &str, tx: &mut Tx) {
        self.send_to_agent(space, agent, text, copied, told, tx);
    }

    /// `text` on the clipboard, and `title` as the toast.
    pub fn ask_copy(&mut self, text: String, title: String, tx: &mut Tx) {
        tx.copy(text);
        self.toast(title, "", false, None);
    }

    /// A choice of [`Choice::Away`] or [`Choice::None`]: the text is copied and the toast says why.
    pub fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx) {
        self.ask_unreachable_as(choice, text, COPIED, tx);
    }

    /// [`Rundr::ask_unreachable`] with the words for what was copied ("question copied", "notes copied").
    pub fn ask_unreachable_as(&mut self, choice: &Choice, text: String, copied: &str, tx: &mut Tx) {
        let title = match choice {
            Choice::Away(agent) => format!("{} is in another tab \u{b7} {copied}", agent.name),
            _ => format!("No agent in this space \u{b7} {copied}"),
        };
        self.ask_copy(text, title, tx);
    }
}
