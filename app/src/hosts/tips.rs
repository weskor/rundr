//! The tips, in the window: the feature's host (`rundr_feature_tips::TipsHost`) on the state. The pacing, the tips and their history are the feature's
//! (`crates/features/tips`); the toast stack the cards are shown in, the open dialogs and menus and the active window are the window's.

use crate::change::host::ToastAct;
use crate::state::Rundr;
use opencode_ui::popup::PopupHost;
use opencode_ui::toast::{self, Entry, ToastButton};
use rundr_feature_tips::{Card, Tips, TipsHost};
use rune_theme_opencode::icons as ic;

impl TipsHost for Rundr {
    fn tips(&self) -> &Tips {
        &self.toolbox.tips
    }

    fn tips_mut(&mut self) -> &mut Tips {
        &mut self.toolbox.tips
    }

    fn window_active(&self) -> bool {
        self.window_active
    }

    fn dialog_open(&self) -> bool {
        self.over_modal() || self.change_menu_open() || self.changes.review.picker.is_open() || self.changes.review.send.is_some()
    }

    fn card_is_up(&self, id: u64) -> bool {
        self.oc.toast.stack.entries().iter().any(|e| e.id == id)
    }

    /// Persistent (no time), the tip's title and words, its one button if it has one, and "Don't show tips".
    fn show_card(&mut self, card: &Card) -> u64 {
        let mut entry: Entry<ToastAct> = Entry::new(card.title, Some(card.body.clone()), true);
        entry.icon = Some(&ic::HELP);
        entry.keys = card.keys.clone();
        entry.buttons = card
            .action
            .map(|(label, action)| ToastButton::primary(label, ToastAct::TipDo { label: label.to_owned(), action: action.to_owned() }).with_key("toast-tip-do"))
            .into_iter()
            .chain([ToastButton::secondary("Don't show tips", ToastAct::TipOff).with_key("toast-tip-off")])
            .collect();
        toast::show(self, entry, None)
    }

    fn hide_card(&mut self, id: u64) {
        toast::dismiss_id(self, id);
    }
}
