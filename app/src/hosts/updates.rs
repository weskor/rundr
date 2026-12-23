//! A newer rundr, in the window: the feature's host (`rundr_feature_updates::UpdatesHost`) on the state.

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use rundr_feature_updates::{Updates, UpdatesHost};

impl UpdatesHost for Rundr {
    fn updates(&self) -> &Updates {
        &self.toolbox.updates
    }

    fn updates_mut(&mut self) -> &mut Updates {
        &mut self.toolbox.updates
    }

    fn updates_dialog(&mut self, open: bool) {
        if open { self.open_overlay(Overlay::Update) } else { self.cancel_overlay(Kind::Update) }
    }
}
