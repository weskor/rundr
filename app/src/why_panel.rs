//! The panel that says what rundr sees in a terminal: the Automations page's "Why isn't it sending?" on a waiting row, and the palette's "Automations: what rundr sees in this terminal". It is
//! `rundr automation why` (`why`) in the window: the same judgement ([`rundr_automations::why`]) over the same facts, drawn by `views::why_terminal`.
//!
//! The screen is read once with `terminal.read` (lines 0: the visible screen only) on a thread of its own, or from the window's copy where there is no core. Nothing is sent, and nothing is
//! written anywhere: "Copy details" puts the answer on the clipboard, and says that it holds what is on the screen.

use rundr_automations::why::{self as diag, Diagnosis};
use rune::Tx;

use crate::state::{Overlay, Rundr};

/// The panel: closed, reading the screen, or showing its answer.
#[derive(Debug, Default)]
pub enum Panel {
    #[default]
    Closed,
    /// The screen is being read through the core, on a thread of its own.
    Reading { address: String },
    Shown(Box<Diagnosis>),
}

impl Panel {
    pub fn diagnosis(&self) -> Option<&Diagnosis> {
        match self {
            Panel::Shown(d) => Some(d),
            _ => None,
        }
    }
}

impl Rundr {
    /// The name of the space holding `address`, or empty.
    fn why_workspace(&self, address: &str) -> String {
        let home = self.home();
        self.model.spaces.iter().find(|sp| sp.tabs.iter().any(|t| t.root.terminals().iter().any(|n| n.terminal() == Some(address)))).map(|sp| self.model.space_name(sp, &home)).unwrap_or_default()
    }

    /// Opens the panel on `address`: the screen is read through the core, or taken from the window's copy of it where there is none.
    pub fn why_open(&mut self, address: &str, _tx: &mut Tx) {
        let workspace = self.why_workspace(address);
        let now = rundr_feature_automations_ui::autos_now(self);
        self.open_overlay(Overlay::WhyTerminal);
        let record = self.known.live.get(address).cloned().unwrap_or_default();
        let Some(core) = self.link.core.clone() else {
            let copy = self.panes.terms.values().find(|t| t.address == address).map(|slot| slot.term.snapshot().lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")).ok_or_else(|| "the window has no copy of this terminal's screen and no core to read it through".to_owned());
            self.why = Panel::Shown(Box::new(diag::diagnose(rundr_service::why::observed(address, &record, &workspace, now, copy, &rundr_core::programs::startable()))));
            return;
        };
        self.why = Panel::Reading { address: address.to_owned() };
        let address = address.to_owned();
        self.host.spawn("rundr-why", move |host| {
            let screen = crate::why::Source::screen(&crate::why::CoreSource(core), &address);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.why_shown(&address, &workspace, screen));
        });
    }

    /// The screen is in: the answer.
    fn why_shown(&mut self, address: &str, workspace: &str, screen: Result<String, String>) {
        if !matches!(&self.why, Panel::Reading { address: a } if a == address) {
            return;
        }
        let now = rundr_feature_automations_ui::autos_now(self);
        let record = self.known.live.get(address).cloned().unwrap_or_default();
        self.why = Panel::Shown(Box::new(diag::diagnose(rundr_service::why::observed(address, &record, workspace, now, screen, &rundr_core::programs::startable()))));
    }

    /// Puts the answer on the clipboard: what rundr sees, in the words of `rundr automation why`.
    pub fn why_copy(&mut self, tx: &mut Tx) {
        let Some(text) = self.why.diagnosis().map(Diagnosis::render) else { return };
        tx.copy(text);
        self.toast("Details copied", "They hold what was on the terminal's screen: read them before you share them", false, None);
    }

    pub fn why_close(&mut self) {
        self.why = Panel::Closed;
        self.cancel_overlay(crate::overlay::machine::Kind::WhyTerminal);
    }

    /// The palette's command: what rundr sees in the terminal that has the keyboard.
    pub fn why_focused(&mut self, tx: &mut Tx) {
        match self.focused_address() {
            Some(address) => self.why_open(&address, tx),
            None => self.toast("No terminal has the keyboard", "", true, None),
        }
    }
}
