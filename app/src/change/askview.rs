//! What asking the agent draws: the prompt under the diff (a bar like the search's, a kit `TextInput`), the list the person picks the agent from
//! where a space has several (a kit `Dialog`, as the notes list is), and the icon button beside the composer's buttons. The rules are `ask`'s.

use super::ask::{ASK_INPUT, Ask};
use super::panels::{keyed, keys_line, list_row};
use super::view::leaves_keys;
use super::ChangeView;
use crate::state::Rundr;
use crate::views;
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{ControlSize, Dialog, IconButton, IconButtonVariant, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// The key of agent `n` in the list.
pub(super) fn agent_key(n: usize) -> String {
    format!("ask-agent-{n}")
}

/// The prompt, while it is open: one row under the diff.
pub(super) fn bar(s: &Rundr, v: &ChangeView, k: &Kit) -> Option<El> {
    let Some(Ask::Prompt(about)) = &v.ask else { return None };
    let c = &k.c;
    let what = format!("Ask the agent about {}", about.place());
    let input = TextInput::new(&s.change_ask_edit)
        .placeholder(what.clone())
        .label(what)
        .leading_icon(&ic::MONITOR)
        .on_edit(|s: &mut Rundr| &mut s.change_ask_edit)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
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
        .trailing(text(about.place()).font(k.ty.small).color(c.text_faint).truncate_head().min_w(0.0).max_w(360.0).key("change-ask-place"))
        .build(k)
        .key(ASK_INPUT);
    Some(row().key("change-ask").w_full().px(10.0).py(6.0).items_center().fill(c.layer_01).child(input.w_full()))
}

/// The composer's small button: the prompt for the lines the note is being written on.
pub(super) fn composer_button(k: &Kit) -> El {
    let button = IconButton::new(&ic::MONITOR)
        .control_size(ControlSize::Small)
        .variant(IconButtonVariant::GhostMuted)
        .label("Ask the agent about this selection")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_ask_composer(tx))
        .build(k)
        .key("compose-ask");
    views::tip(leaves_keys(button), "Ask the agent about this selection").help_keys(["space", "a"])
}

/// The list of agents, while a text waits for the person to choose: the most recently focused first, the keys on `active`.
pub(super) fn picker(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) {
    let Some(Ask::Pick(pending)) = &v.ask else { return };
    let c = &k.c;
    let rows: Vec<El> = pending
        .agents
        .iter()
        .enumerate()
        .map(|(n, agent)| {
            let here = n == pending.active;
            let mark = match &agent.icon {
                Some(name) => views::program_icon(s, k, name, agent.tint, 16.0, c.text_base),
                None => el().size(16.0, 16.0),
            };
            let mut r = list_row(k, agent_key(n), here)
                .h(28.0)
                .py(0.0)
                .label(format!("{} in {}", agent.name, agent.tab_title))
                .child(mark)
                .child(text(agent.name.clone()).font(k.ty.ui).color(c.text_base).single_line().key("agent-name"))
                .child(text(agent.tab_title.clone()).font(k.ty.small).color(c.text_muted).truncate().min_w(0.0).shrink().key("agent-tab"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_ask_choose(n, tx));
            if here {
                r = r.child(el().key("mark").absolute(0.0, 4.0).w(2.0).h(20.0).radius(1.0).fill(c.border_focus).a11y_hidden());
            }
            r
        })
        .collect();
    let list = keyed(col().key(super::ask::PICKER).w_full().px(8.0).pb(8.0).max_h(360.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows));
    Dialog::new("change-ask-agents", "Which agent?")
        .width(420.0)
        .open(true)
        .on_close(|s: &mut Rundr| s.change_ask_dismiss())
        .description("This space has several. The one you used last is first.")
        .fit()
        .child(list)
        .child(el().key("rule").w_full().h(1.0).fill(c.border_weak).a11y_hidden())
        .child(keys_line(k, "ask-agents-keys", "j k move \u{b7} Enter types it into that terminal \u{b7} Escape cancels"))
        .build(k, layer);
}
