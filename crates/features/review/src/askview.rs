//! The dialogs of asking the agent about lines of the change: the question's prompt ("Ask the agent") and the chooser of the agent ("Which agent?"). What each does is in the model (`rundr_automations::ask`).

use crate::prelude::*;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rundr_ui::dialog::{self, Spec, cancel, field_box, primary};
use rune::{El, Tx, col, row, text};

// ---- asking the agent --------------------------------------------------------------------------------------------------------------------------

/// "Ask the agent": the lines it is about (`parse.rs:10-11`, muted), one field on `layer2`, `Cancel` and the one filled `Ask agent`. Enter sends and Escape
/// cancels; the question is typed into an agent's terminal, which is all that happens (nothing is sent to a
/// model, no key starts a generation).
pub fn ask<H: ReviewHost>(s: &H, v: &super::CV<H>, p: &'static Pal) -> Vec<El> {
    use rundr_automations::ask::{ASK_INPUT, Ask};
    use rune::{Key, KeyEvent};
    let Some(Ask::Prompt(about)) = &v.ask else { return Vec::new() };
    let what = format!("Ask the agent about {}", about.place());
    let input = rune_kit::TextInput::new(&s.review().ask_edit)
        .plain()
        .placeholder("Ask a question\u{2026}")
        .label(what.clone())
        .width(None)
        .on_edit(|s: &mut H| &mut s.review_mut().ask_edit)
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.change_ask_cancel(tx);
                true
            }
            Key::Enter => {
                s.change_ask_send(tx);
                true
            }
            _ => false,
        })
        .build(kit(p))
        .key(ASK_INPUT)
        .autofocus();
    let place = text(about.place()).font(rune::TextStyle::new(12.0, 440.0).mono().lh(16.0)).color(p.muted).truncate_head().w_full().key("change-ask-place");
    let queueing = s.change_front().is_some_and(|id| rundr_automations::ask::queueing(s.ask_agents(id)).is_some());
    let mut spec = Spec::new("change-ask", "Ask the agent", DialogSize::Normal, |s: &mut H| s.change_dialog_close())
        .own_keys()
        .body(col().key("ask-body").w_full().gap(12.0).child(place).child(field_box(p, input)).child(text("The question is typed into the agent\u{2019}s terminal with a reference to these lines, never the code. Enter asks, Escape cancels.").font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.muted).wrap().key("change-ask-help")))
        .button(cancel(p, "change-ask-cancel", "Cancel", |s: &mut H| s.change_dialog_close()));
    if queueing {
        spec = spec.button(rundr_ui::buttons::ghost_button(p, "change-ask-now", rundr_automations::ask::SEND_NOW).on_press_tx(|s: &mut H, tx: &mut Tx| s.change_ask_send_now(tx)));
    }
    spec = spec.button(primary(p, "change-ask-send", if queueing { rundr_automations::ask::WHEN_IDLE } else { "Ask agent" }, |s: &mut H, tx: &mut Tx| s.change_ask_send(tx)));
    dialog::layer(s, p, s.window_size(), spec)
}

/// "Which agent?": where a space has several, the list of them (the most recently focused first, the keys on one: `j` `k` move, Enter sends the question to
/// that terminal), as rows of 32 in the list look. Escape and a press outside cancel; nothing is typed.
pub fn agents<H: ReviewHost>(s: &H, v: &super::CV<H>, p: &'static Pal) -> Vec<El> {
    use rundr_automations::ask::{Ask, PICKER};
    let Some(Ask::Pick(pending)) = &v.ask else { return Vec::new() };
    let nk = kit(p);
    let rows: Vec<El> = pending
        .agents
        .iter()
        .enumerate()
        .map(|(n, agent)| {
            let here = n == pending.active;
            let mark = match &agent.icon {
                Some(name) => s.agent_icon(nk, name, agent.tint, 16.0, p.text),
                None => rune::el().size(16.0, 16.0),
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
                .on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_ask_choose(n, tx))
        })
        .collect();
    let list = crate::pop::keyed::<H>(col().key(PICKER).w_full().gap(2.0).children(rows));
    let spec = Spec::new("change-ask-agents", "Which agent?", DialogSize::Normal, |s: &mut H| s.change_dialog_close())
        .own_keys()
        .body(col().key("ask-agents-body").w_full().gap(8.0).child(text("This space has several. The one you used last is first.").font(UI.lh(20.0)).color(p.muted).wrap().key("ask-agents-help")).child(list).child(rune_kit::Checkbox::new(pending.always).label("Always use this agent for this workspace".to_owned()).on_toggle(|s: &mut H| s.change_ask_always()).build(nk).key("ask-agents-always")))
        .lead(text("j k move \u{b7} Enter sends it to that terminal \u{b7} Escape cancels").font(rune::TextStyle::new(12.0, 440.0).lh(16.0)).color(p.muted).wrap().shrink().min_w(0.0).key("ask-agents-keys"))
        .button(cancel(p, "change-ask-agents-cancel", "Cancel", |s: &mut H| s.change_dialog_close()));
    dialog::layer(s, p, s.window_size(), spec)
}
