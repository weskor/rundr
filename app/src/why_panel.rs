//! The panel that says what rundr sees in a terminal: the Automations page's "Why isn't it typing?" on a waiting row, and the palette's "Automations: what rundr sees in this terminal". It is
//! `rundr automation why` (`why`) in the window: the same judgement ([`rundr_automations::why`]) over the same facts, drawn by `views::why_terminal`.
//!
//! The screen is read twice, 400 ms apart, as the delivery machine reads it: from the window's own copy of the terminal when it shows it, else through the core (watch-only, on a thread of
//! its own). Nothing is typed, and nothing is written anywhere: "Copy details" puts the answer on the clipboard, and says that it holds what is on the screen.

use std::time::Duration;

use rundr_automations::model::Ms;
use rundr_automations::screen::Screen;
use rundr_automations::why::{self as diag, Diagnosis, Steady};
use rune::Tx;

use crate::state::{Overlay, Rundr};

/// How long between the two looks: the machine's own settle.
const BETWEEN: Ms = 400;

/// The panel: closed, between its two looks, or showing its answer.
#[derive(Debug, Default)]
pub enum Panel {
    #[default]
    Closed,
    /// The first look is taken (of the window's copy); the second is due at `due`.
    Looking { address: String, workspace: String, first: Result<Screen, String>, due: Ms },
    /// Both looks are being read through the core, on a thread of its own.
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

    /// Opens the panel on `address`: the first look now, the second 400 ms later.
    pub fn why_open(&mut self, address: &str, tx: &mut Tx) {
        let workspace = self.why_workspace(address);
        let now = rundr_feature_automations_ui::autos_now(self);
        let window_copy = self.terms.values().find(|t| t.address == address).map(|slot| crate::automations::screen_of(slot.term.snapshot()));
        self.open_overlay(Overlay::WhyTerminal);
        if let Some(screen) = window_copy {
            self.why = Panel::Looking { address: address.to_owned(), workspace, first: Ok(screen), due: now + BETWEEN };
            tx.wake_after(Duration::from_millis(BETWEEN as u64));
            return;
        }
        let Some(core) = self.core.clone() else {
            let record = self.live.get(address).cloned().unwrap_or_default();
            let o = crate::why::observed(address, &record, &workspace, now, Err("the window has no copy of this terminal's screen and no core to read it through".to_owned()), Steady::NotChecked);
            self.why = Panel::Shown(Box::new(diag::diagnose(o, now)));
            return;
        };
        let record = self.live.get(address).cloned().unwrap_or_default();
        let size = (record["cols"].as_u64().unwrap_or(0) as u16, record["rows"].as_u64().unwrap_or(0) as u16);
        self.why = Panel::Reading { address: address.to_owned() };
        let address = address.to_owned();
        self.host.spawn("rundr-why", move |host| {
            let source = crate::why::CoreSource(core);
            let (screen, steady) = if size.0 > 0 && size.1 > 0 { crate::why::two_looks(&source, &address, size.0, size.1, Duration::from_millis(BETWEEN as u64)) } else { (Err("its size is not known".to_owned()), Steady::NotChecked) };
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.why_shown(&address, &workspace, screen, steady));
        });
    }

    /// Both looks are in: the answer.
    fn why_shown(&mut self, address: &str, workspace: &str, screen: Result<Screen, String>, steady: Steady) {
        if !matches!(&self.why, Panel::Reading { address: a } if a == address) {
            return;
        }
        let now = rundr_feature_automations_ui::autos_now(self);
        let record = self.live.get(address).cloned().unwrap_or_default();
        self.why = Panel::Shown(Box::new(diag::diagnose(crate::why::observed(address, &record, workspace, now, screen, steady), now)));
    }

    /// The window's turn: the second look of the window's own copy, once it is due.
    pub fn poll_why(&mut self) -> bool {
        let Panel::Looking { address, workspace, first, due } = &self.why else { return false };
        let now = rundr_feature_automations_ui::autos_now(self);
        if now < *due {
            return false;
        }
        let (address, workspace, first) = (address.clone(), workspace.clone(), first.clone());
        let second = self.terms.values().find(|t| t.address == address).map(|slot| crate::automations::screen_of(slot.term.snapshot()));
        let steady = match (&first, &second) {
            (Ok(a), Some(b)) if a == b => Steady::Yes,
            (Ok(_), Some(_)) => Steady::No,
            _ => Steady::NotChecked,
        };
        let record = self.live.get(&address).cloned().unwrap_or_default();
        self.why = Panel::Shown(Box::new(diag::diagnose(crate::why::observed(&address, &record, &workspace, now, first, steady), now)));
        true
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
