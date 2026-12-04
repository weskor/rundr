//! Ports, in the window: the feature's host (`rundr_feature_ports::PortsHost`) on the state. The finding, the poll and the chip are the feature's (`crates/features/ports`); which terminals
//! are worth looking at (the space on screen, this computer's, with the pid the core's record holds) and the worker thread are the window's.

use crate::state::Rundr;
use rundr_feature_ports::{Ports, PortsHost};
use rundr_ui::post::WorkIf;
use rune::Tx;
use std::sync::Arc;

impl PortsHost for Rundr {
    fn ports(&self) -> &Ports {
        &self.toolbox.ports
    }

    fn ports_mut(&mut self) -> &mut Ports {
        &mut self.toolbox.ports
    }

    fn port_targets(&self) -> Vec<(String, u64)> {
        let tabs = self.model.active_space().map(|space| space.tabs.as_slice()).unwrap_or_default();
        rundr_feature_ports::targets(tabs.iter().flat_map(|tab| rundr_core::model::addresses(&tab.root)), |address| self.live.get(address)?["pid"].as_u64())
    }

    fn focused(&self) -> Option<(String, String)> {
        Some((self.model.focused_pane()?, self.focused_address()?))
    }

    fn spawn_check(&self, name: &str, work: WorkIf<Rundr>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| host.handle.update_if(move |s: &mut Rundr, tx: &mut Tx| then(s, tx))));
        });
    }
}
