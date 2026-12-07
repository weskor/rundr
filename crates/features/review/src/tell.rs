//! The control of "Send to agent" (what a press does is `tellnotes`): a ghost button for the footers and the notes popover that list the notes, and the words of
//! a note's own `⋯` item. No dialog stands between the press and the send, so the control says what the press does: its label is where the notes go ("Send to Claude Code",
//! "Send when it's idle" while the agent works, "Send to agent…" only where a list of agents opens, "Copy notes" where nothing can be typed into) and its tooltip is the sentence of
//! how.

use crate::prelude::*;
use rundr_automations::ask::{Agent, Choice, choose};
use opencode_ui::palette::Pal;
use rune::{El, Tx};

/// Where a press goes, as the control's label says it: what the button and the menu item were drawn from. The press computes it again and sends nothing when it is another (the agents changed in between).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// One agent that is working: queued for when it is idle (its terminal).
    Queue(String),
    /// One agent: typed into it (its terminal).
    One(String),
    /// Several: the list of agents opens.
    Pick,
    /// None: copied.
    Copy,
}

/// Where a press for the notes of `space` goes now.
pub fn way<H: ReviewHost>(s: &H, space: &str) -> Way {
    match choose(s.ask_agents(space)) {
        Choice::One(agent) if agent.queueable => Way::Queue(agent.address),
        Choice::One(agent) => Way::One(agent.address),
        Choice::Many(_) => Way::Pick,
        Choice::None => Way::Copy,
    }
}

/// The tooltip and the label of the control for the notes of `space`: where they go, and what the press is called.
pub fn target<H: ReviewHost>(s: &H, space: &str) -> (String, String) {
    let enter = "The core presses Enter: the agent acts on it.";
    if let Some(Agent { name, .. }) = rundr_automations::ask::queueing(s.ask_agents(space)) {
        return (format!("{name} is working. The notes are queued and sent when {name} is idle, after anything you queued before them. The queue's Show sends one now or removes it. {enter}"), rundr_automations::ask::WHEN_IDLE.to_owned());
    }
    match choose(s.ask_agents(space)) {
        Choice::One(Agent { name, tab_title, .. }) => (format!("Types every note not yet sent into {name}, in the {tab_title} tab. {enter}"), format!("Send to {name}")),
        Choice::Many(agents) => (format!("This space has {} agents: you choose which one gets every note not yet sent. {enter}", agents.len()), "Send to agent\u{2026}".to_owned()),
        Choice::None => ("This space runs no agent: every note not yet sent is copied.".to_owned(), "Copy notes".to_owned()),
    }
}

/// The label of the control for the front view's notes.
pub fn label<H: ReviewHost>(s: &H) -> String {
    s.change_front().map_or_else(|| "Send to agent\u{2026}".to_owned(), |space| target(s, space).1)
}

/// "Send to agent", the one filled button of the notes popover (the one thing it asks for): one press sends every note not yet sent (`change.tell_notes`), where the label says.
pub fn button<H: ReviewHost>(s: &H, p: &Pal) -> El {
    let (goes, label) = s.change_front().map_or_else(|| (String::new(), "Send to agent\u{2026}".to_owned()), |space| target(s, space));
    let shown = s.change_front().map(|space| way(s, space));
    rundr_ui::buttons::text_button(p, "tell-notes-button", &label, true).on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_tell_notes_as(None, shown.clone(), tx)).help(goes)
}
