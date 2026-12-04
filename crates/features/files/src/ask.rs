//! "Ask the agent" about lines of a file, from the Files pane: the Changes view's seam (`requests::ask`), with the lines of the open file as what the question
//! is about. `a` (or the head's button, or the palette's "Ask the agent about this selection") opens the prompt for the lines selected by their numbers, else
//! the line that is marked; Enter types `[rundr] src/a.rs:12-14 (new side, working tree): <question>` into the space's agent terminal (a reference the agent
//! opens itself: no code is pasted), or copies it where the space has none; where the space has several agents the person picks one first.
//!
//! Everything about how it is typed, when it is not, and what Enter does is `requests::ask`'s (and `requests::tell`'s): this file is only the prompt and
//! the list of agents for the pane.

use super::FilesPane;
use rundr_automations::ask::{ASK_INPUT, Ask, PICKER};
use rundr_ui::dialog::{self, Spec, cancel, primary};
use rundr_ui::dialog::field_box;
use rundr_automations::ask::{About, Choice, Payload, Pending, Side, choose};
use rundr_automations::sendrec::Seed;
use crate::*;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::style::UI;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::TextInput;

/// What a question about the open file is about: its selected lines, else the marked line; why not when there is neither.
pub fn about(pane: &FilesPane) -> Result<About, String> {
    let tab = pane.tabs.shown().filter(|t| t.is_source()).ok_or("Open a text file in Source to ask about its lines.")?;
    let (start, end) = match (tab.doc.selection(), tab.doc.mark()) {
        (Some(sel), _) => sel.ordered(),
        (None, Some(line)) => (line, line),
        _ => return Err("Press a line number to select a line (Shift extends it), or move to a line, to ask about it.".to_owned()),
    };
    Ok(About { path: tab.path.clone(), start, end, side: Side::New, source: "working tree".to_owned() })
}

/// The prompt, or the list of agents, while one is open.
pub fn dialogs<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, _space: &str) -> Option<Vec<El>> {
    match pane.ask.as_ref()? {
        Ask::Prompt(about) => Some(prompt(s, p, about)),
        Ask::Pick(pending) => Some(agents(s, p, pending)),
    }
}

fn prompt<H: FilesView>(s: &H, p: &'static Pal, about: &About) -> Vec<El> {
    let what = format!("Ask the agent about {}", about.place());
    let input = TextInput::new(s.ask_edit())
        .plain()
        .placeholder("Ask a question\u{2026}")
        .label(what)
        .width(None)
        .on_edit(|s: &mut H| s.ask_edit_mut())
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                files_ask_cancel(s, tx);
                true
            }
            Key::Enter => {
                files_ask_send(s, tx);
                true
            }
            _ => false,
        })
        .build(rundr_ui::theme::kit(p.dark))
        .key(ASK_INPUT)
        .autofocus();
    let place = text(about.place()).font(rune::TextStyle::new(12.0, 440.0).mono().lh(16.0)).color(p.muted).truncate_head().w_full().key("files-ask-place");
    let queueing = files_front(s).is_some_and(|space| rundr_automations::ask::queueing(s.ask_agents(space)).is_some());
    let mut spec = Spec::new("files-ask", "Ask the agent", DialogSize::Normal, |s: &mut H| files_ask_dismiss(s))
        .own_keys()
        .body(col().key("files-ask-body").w_full().gap(12.0).child(place).child(field_box(p, input)).child(text("The question is typed into the agent\u{2019}s terminal with a reference to these lines, never the code. Enter asks, Escape cancels.").font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.muted).wrap().key("files-ask-help")))
        .button(cancel(p, "files-ask-cancel", "Cancel", |s: &mut H| files_ask_dismiss(s)));
    if queueing {
        spec = spec.button(rundr_ui::buttons::ghost_button(p, "files-ask-now", rundr_automations::ask::SEND_NOW).on_press_tx(|s: &mut H, tx: &mut Tx| files_ask_send_now(s, tx)));
    }
    spec = spec.button(primary(p, "files-ask-send", if queueing { rundr_automations::ask::WHEN_IDLE } else { "Ask agent" }, |s: &mut H, tx: &mut Tx| files_ask_send(s, tx)));
    dialog::layer(s, p, s.window_size(), spec)
}

fn agents<H: FilesView>(s: &H, p: &'static Pal, pending: &Pending) -> Vec<El> {
    let rows: Vec<El> = pending
        .agents
        .iter()
        .enumerate()
        .map(|(n, agent)| {
            let here = n == pending.active;
            let mark = match &agent.icon {
                Some(name) => s.program_icon(name, agent.tint, 16.0, p.text),
                None => el().size(16.0, 16.0),
            };
            row()
                .key(rundr_automations::ask::agent_key(n))
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(8.0)
                .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                .fill(if here { p.row_active } else { rune::Color::TRANSPARENT })
                .hover(p.row_active)
                .role("button")
                .label(format!("{} in {}", agent.name, agent.tab_title))
                .child(mark)
                .child(text(agent.name.clone()).font(UI).color(p.text).single_line().key("agent-name"))
                .child(text(agent.tab_title.clone()).font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink().key("agent-tab"))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| files_ask_choose(s, n, tx))
        })
        .collect();
    let list = col().key(PICKER).w_full().gap(2.0).role("list").focusable(true).on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| files_key(s, ev, tx, false)).children(rows);
    let spec = Spec::new("files-ask-agents", "Which agent?", DialogSize::Normal, |s: &mut H| files_ask_dismiss(s))
        .own_keys()
        .body(col().key("files-ask-agents-body").w_full().gap(8.0).child(text("This space has several. The one you used last is first.").font(UI.lh(20.0)).color(p.muted).wrap().key("files-ask-agents-help")).child(list).child(rune_kit::Checkbox::new(pending.always).label("Always use this agent for this workspace".to_owned()).on_toggle(|s: &mut H| files_ask_always(s)).build(rundr_ui::theme::kit(s.dark())).key("files-ask-always")))
        .lead(text("j k move \u{b7} Enter sends it to that terminal \u{b7} Escape cancels").font(rune::TextStyle::new(12.0, 440.0).lh(16.0)).color(p.muted).wrap().shrink().min_w(0.0).key("files-ask-agents-keys"))
        .button(cancel(p, "files-ask-agents-cancel", "Cancel", |s: &mut H| files_ask_dismiss(s)));
    dialog::layer(s, p, s.window_size(), spec)
}

/// `a`, the head's button and the palette's command: the prompt for the file's selected lines, or a toast that says why not.
pub fn files_ask_open(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let found = s.files().panes.get(space).map(about);
    match found {
        Some(Ok(about)) => {
            *s.ask_edit_mut() = TextEdit::new("");
            s.ask_edit_mut().focused = true;
            if let Some(pane) = s.files_mut().panes.get_mut(space) {
                pane.ask = Some(Ask::Prompt(about));
                if let Some(tab) = pane.tabs.shown_mut() {
                    tab.pinned = true;
                }
            }
            tx.focus(ASK_INPUT, false);
        }
        Some(Err(why)) => s.toast("Ask the agent", &why, false),
        None => {}
    }
}

/// Enter in the prompt: the question is sent (see `Rundr::ask_the_agent`'s rules: `requests::ask`).
pub fn files_ask_send(s: &mut dyn FilesHost, tx: &mut Tx) {
    files_ask_send_as(s, false, tx);
}

/// "Send now" in the prompt: typed now, whatever the agent is doing.
pub fn files_ask_send_now(s: &mut dyn FilesHost, tx: &mut Tx) {
    files_ask_send_as(s, true, tx);
}

fn files_ask_send_as(s: &mut dyn FilesHost, now: bool, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(about) = s.files_mut().panes.get_mut(&space).and_then(|p| match p.ask.take() {
        Some(Ask::Prompt(about)) => Some(about),
        other => {
            p.ask = other;
            None
        }
    }) else {
        return;
    };
    let question = s.ask_edit().text.clone();
    *s.ask_edit_mut() = TextEdit::new("");
    tx.blur();
    let text = about.message(&question);
    let asked = !rundr_automations::text::clean(&question, rundr_automations::text::MESSAGE_MAX).is_empty();
    // A question about lines of a file in the working tree: no diff, so no ids of one.
    let mut payload = Payload::asked(Seed { kind: rundr_automations::sendrec::Kind::Ask, source: about.source.clone(), base: String::new(), head: String::new(), places: vec![about.place_of()] });
    payload.now = now;
    match choose(s.ask_agents(&space)) {
        Choice::One(agent) => s.ask_deliver(&space, &agent, text, payload, tx),
        Choice::Many(agents) => {
            if let Some(pane) = s.files_mut().panes.get_mut(&space) {
                pane.ask = Some(Ask::Pick(Pending { text, question: asked, agents, active: 0, payload, always: false }));
                tx.focus(PICKER, false);
            }
        }
        other => s.ask_unreachable(&other, text, tx),
    }
}

/// Escape in the prompt: nothing is sent.
pub fn files_ask_cancel(s: &mut dyn FilesHost, tx: &mut Tx) {
    files_ask_dismiss(s);
    *s.ask_edit_mut() = TextEdit::new("");
    tx.blur();
}

/// A dialog's own cross, Cancel, or a press outside it: nothing is sent.
pub fn files_ask_dismiss(s: &mut dyn FilesHost) {
    if let Some(pane) = files_front(s).map(str::to_owned).and_then(|id| s.files_mut().panes.get_mut(&id)) {
        pane.ask = None;
    }
}

/// A press on agent `n` of the list, or Enter on it: the text goes there.
pub fn files_ask_choose(s: &mut dyn FilesHost, n: usize, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(Ask::Pick(pending)) = s.files_mut().panes.get_mut(&space).and_then(|p| p.ask.take()) else { return };
    tx.blur();
    if let Some(agent) = pending.agents.get(n) {
        if pending.always {
            s.ask_always(&space, agent);
        }
        s.ask_deliver(&space, agent, pending.text.clone(), pending.payload.clone(), tx);
    }
}

/// The picker's "Always use this agent for this workspace" box.
pub fn files_ask_always(s: &mut dyn FilesHost) {
    if let Some(Ask::Pick(pending)) = files_front(s).map(str::to_owned).and_then(|id| s.files_mut().panes.get_mut(&id)).and_then(|p| p.ask.as_mut()) {
        pending.toggle_always();
    }
}

/// `j`, `k` and Enter in the list of agents: whether the key was the list's.
pub fn files_ask_pick_key(s: &mut dyn FilesHost, space: &str, down: Option<bool>, enter: bool, tx: &mut Tx) -> bool {
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return false };
    let Some(Ask::Pick(pending)) = pane.ask.as_mut() else { return false };
    if let Some(down) = down {
        pending.moved(down);
        tx.scroll_into_view(rundr_automations::ask::agent_key(pending.active));
    }
    if enter {
        let active = pending.active;
        files_ask_choose(s, active, tx);
    }
    true
}


/// Whether the pane has an ask whose list holds the keys.
pub fn picking(pane: &FilesPane) -> bool {
    matches!(pane.ask, Some(Ask::Pick(_)))
}
