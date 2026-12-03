//! The window's dialogs on the foundation's presets (`rundr_ui::dialog`): what a dialog needs of the window (`DialogHost`), and the dialog of the front view that is closed
//! from outside it.

use rundr_feature_review::traits::*;
use crate::state::{Overlay, Rundr};
use rundr_ui::dialog::DialogHost;
use std::cell::Cell;
use std::rc::Rc;

impl DialogHost for Rundr {
    fn dialog_scroll(&self) -> Rc<Cell<[f32; 3]>> {
        self.dialog_scroll.clone()
    }

    fn window_size(&self) -> [f32; 2] {
        crate::change::dialogs::window(self)
    }

    /// What a press on the drawer's scrim does: closes the dialog that is open, whichever it is.
    fn dismiss_top(&mut self) {
        if self.changes.review.send.is_some() {
            self.change_send_dismiss();
        } else if matches!(self.overlays.last(), Some(Overlay::NewWorktree)) {
            // Git may be at work in it: it closes when it is not.
            self.worktree_close();
        } else if !self.overlays.is_empty() {
            self.close_overlay();
        } else {
            self.change_dialog_close();
        }
    }
}

impl Rundr {
    /// The dialog of the front view (the agent chooser, the ask prompt, a panel) is closed from outside it: nothing is sent, nothing is chosen.
    pub fn change_dialog_close(&mut self) {
        self.change_ask_dismiss();
        self.change_panel_close();
    }
}
