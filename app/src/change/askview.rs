//! What asking the agent draws: the prompt under the diff (a bar like the search's, a kit `TextInput`) and the icon button beside the composer's buttons. The list the
//! person picks the agent from where a space has several is the one dialog both views draw (`next::dialogs::agents`). The rules are `ask`'s.

use super::ask::{ASK_INPUT, Ask};
use super::layout::space;
use super::view::leaves_keys;
use super::ChangeView;
use crate::state::Rundr;
use crate::views;
use rune::{El, Key, KeyEvent, Tx, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// The key of agent `n` in the list.
pub(crate) fn agent_key(n: usize) -> String {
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
