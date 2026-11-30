//! What asking the agent draws: the prompt under the diff (a bar like the search's, a kit `TextInput`), the list the person picks the agent from
//! where a space has several (a kit `Dialog`, as the notes list is), and the icon button beside the composer's buttons. The rules are `ask`'s.

use super::ask::{ASK_INPUT, Ask};
use super::layout::{self, space};
use super::panels::{keyed, keys_line, list_row};
use super::view::leaves_keys;
use super::ChangeView;
use crate::state::Rundr;
use crate::views;
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// The kit `Dialog`'s header with a description: its padding, a 15-pt title and the description's line.
const ASK_HEADER_H: f32 = 76.0;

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
    Some(row().key("change-ask").w_full().px(space::MD).py(space::SM).items_center().fill(c.layer_01).child(input.w_full()))
}

/// The composer's small button, in words: the prompt for the lines the note is being written on.
pub(super) fn composer_button(k: &Kit) -> El {
    let button = Button::new("Ask agent").control_size(ControlSize::Small).variant(ButtonVariant::Ghost).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_ask_composer(tx)).build(k).key("compose-ask");
    views::tip(leaves_keys(button), "Ask the agent about this selection").help_keys(["a"])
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
                Some(name) => views::program_icon(s, k, name, agent.tint, layout::icon::REGULAR, c.text_base),
                None => el().size(layout::icon::REGULAR, layout::icon::REGULAR),
            };
            let mut r = list_row(k, agent_key(n), here)
                .h(layout::row::LIST)
                .label(format!("{} in {}", agent.name, agent.tab_title))
                .child(mark)
                .child(text(agent.name.clone()).font(k.ty.ui).color(c.text_base).single_line().key("agent-name"))
                .child(text(agent.tab_title.clone()).font(k.ty.small).color(c.text_muted).truncate().min_w(0.0).shrink().key("agent-tab"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_ask_choose(n, tx));
            if here {
                r = r.child(el().key("mark").absolute(0.0, (layout::row::LIST - layout::control::SMALL) / 2.0).w(space::NUDGE).h(layout::control::SMALL).radius(layout::radius::MARK).fill(c.border_focus).a11y_hidden());
            }
            r
        })
        .collect();
    let list = keyed(col().key(super::ask::PICKER).w_full().px(space::XS).pb(space::SM).max_h(360.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows));
    Dialog::new("change-ask-agents", "Which agent?")
        .width(layout::dialog::S)
        .open(true)
        .on_close(|s: &mut Rundr| s.change_ask_dismiss())
        .description("This space has several. The one you used last is first.")
        .fit()
        .child(super::fence::fenced_in(ASK_HEADER_H, [], list, Some(col().key("ask-agents-foot").w_full().child(el().key("rule").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden()).child(keys_line(k, "ask-agents-keys", "j k move \u{b7} Enter types it into that terminal \u{b7} Escape cancels")))))
        .build(k, layer);
}
