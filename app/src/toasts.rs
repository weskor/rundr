//! Toasts: what `Rundr::toast` queues. `opencode-ui`'s stack shows them (`change::host`: newest in front, the pointer over the stack spreads it and
//! holds the timers, so does a hidden window, a failure has "Copy details").
//!
//! Callers have no clock, so they queue; the next poll, which has one, shows them.

use crate::state::Rundr;
use rune::Tx;

/// What a toast shows and where a press on it goes.
#[derive(Clone, Debug)]
pub struct ToastView {
    pub title: String,
    pub body: String,
    pub error: bool,
    /// An agent the toast's "Show agent" button takes the person to.
    pub agent: Option<String>,
    /// A terminal the toast's "Show terminal" button takes the person to (its address).
    pub show: Option<String>,
    /// A request's address the toast's "Open request" button opens (`https://` on the request's own host: the caller checked).
    pub open: Option<String>,
    /// A send's record (its space and id) the toast's "Show changes" button shows the changes since.
    pub changes: Option<(String, String)>,
    /// The state drawn in the card's lead slot (`agent_mark`, as the sidebar draws it): an agent's toast says which kind it is (a failure always has its own glyph).
    pub lead: Option<rundr_ui::agent_mark::AgentState>,
}

/// How long a toast stays: failures longer, so they can be read.
pub(crate) fn seconds(error: bool) -> f64 {
    if error { 12.0 } else { 8.0 }
}

#[derive(Default)]
pub struct Toasts {
    queue: Vec<ToastView>,
}

impl Toasts {
    pub fn show(&mut self, view: ToastView) {
        self.queue.push(view);
    }

    /// What was queued and not yet shown, for the stack (`change::host`).
    pub(crate) fn take_queue(&mut self) -> Vec<ToastView> {
        std::mem::take(&mut self.queue)
    }
}

impl Rundr {
    pub fn toast(&mut self, title: impl Into<String>, body: impl Into<String>, error: bool, agent: Option<String>) {
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error, agent, show: None, open: None, changes: None, lead: None });
    }

    /// A toast about an agent, with "Show agent" and `lead` before its words.
    pub fn toast_agent(&mut self, title: impl Into<String>, body: impl Into<String>, agent: String, lead: rundr_ui::agent_mark::AgentState) {
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error: false, agent: Some(agent), show: None, open: None, changes: None, lead: Some(lead) });
    }

    /// A toast with one button, "Show terminal", that shows the terminal at `address`: its tab is selected (the space, if it is another), and the
    /// Change view, if it was in front, goes behind it.
    pub fn toast_show(&mut self, title: impl Into<String>, address: &str) {
        self.toasts.show(ToastView { title: title.into(), body: String::new(), error: false, agent: None, show: Some(address.to_owned()), open: None, changes: None, lead: None });
    }

    /// A toast with one button, "Open request", that opens the request's page where it has an address.
    pub fn toast_open(&mut self, title: impl Into<String>, body: impl Into<String>, address: Option<String>) {
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error: false, agent: None, show: None, open: address, changes: None, lead: None });
    }

    /// The poll's turn for toasts: queued ones show, timed ones close. True when they changed.
    pub fn pump_toasts(&mut self, tx: &mut Tx) -> bool {
        self.pump_oc_toasts(tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    

    /// A window with nothing in it, over a folder of its own.
    fn window(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
        let home = rundr_testkit::tmp::Tmp::new(&format!("toasts-{name}"));
        rundr_settings::set_test_home(home.to_path_buf());
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        (Rundr::new(crate::state::Host { handle: app.handle() }), home)
    }

    /// The toasts' turn at `now` on the window's clock: what was queued shows, what is due closes. Whether the stack changed.
    fn pump(s: &mut Rundr, now: f64) -> bool {
        let ids = |s: &Rundr| s.oc.toast.stack.entries().iter().map(|e| e.id).collect::<Vec<_>>();
        let before = ids(s);
        s.oc.clock = now;
        s.show_queued_toasts();
        opencode_ui::toast::poll(s, now, &mut Tx::default());
        before != ids(s)
    }

    #[test]
    fn no_toast_s_time_runs_while_the_window_is_hidden() {
        use rune_kit::{ToastEvent, ToastPage};
        let (mut s, _home) = window("hidden");
        s.toast("kept", "", false, None);
        pump(&mut s, 0.0);
        // The window's hook (`toasts_visibility`) at the window's clock, which a test's `Tx` has at 0, the moment the toast came.
        s.toasts_visibility(false, &mut Tx::default());
        assert!(!pump(&mut s, 60.0) && !pump(&mut s, 600.0), "ten minutes hidden cost it nothing");
        assert_eq!(s.toast_titles(), ["kept"]);
        s.oc.toast.stack.step(ToastEvent::Page { page: ToastPage::Shown, now: 600.0 });
        assert!(!pump(&mut s, 607.0), "the 8 s it has run from when the window came back");
        assert!(pump(&mut s, 608.5));
        assert!(s.toast_titles().is_empty());
    }

}
