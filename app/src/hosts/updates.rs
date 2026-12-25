//! A newer rundr, in the window: the feature's host (`rundr_feature_updates::UpdatesHost`) on the state.

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use rundr_feature_updates::{Updates, UpdatesHost, start_card::StartHost};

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

impl StartHost for Rundr {
    fn start(&mut self) -> &mut rundr_shell::boot::State {
        &mut self.boot.state
    }

    fn start_state(&self) -> &rundr_shell::boot::State {
        &self.boot.state
    }

    fn start_again(&mut self, now: f64) {
        self.connect(now);
    }

    fn start_repair(&mut self) {
        self.boot_repair();
    }
}
