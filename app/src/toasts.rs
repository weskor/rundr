//! Toasts: what `Rundr::toast` queues, and the kit's `ToastStack` that keeps them (Sonner's
//! stack: newest in front, the pointer over it spreads it and holds the timers). The window
//! draws them in `views::toasts`.
//!
//! Callers have no clock, so they queue; the next poll, which has one, shows them.

use crate::state::Rundr;
use rune::Tx;
use rune_kit::toast_stack::VISIBLE;
use rune_kit::{ToastEvent, ToastStack};

/// At most this many toasts at once, the ones the stack draws; a newer one pushes the oldest out.
const MOST: usize = VISIBLE;

/// What a toast shows and where a press on it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct ToastView {
    pub title: String,
    pub body: String,
    pub error: bool,
    /// An agent to show when the toast is pressed.
    pub agent: Option<String>,
    /// A terminal the toast's "Show terminal" button takes the person to (its address).
    pub show: Option<String>,
    /// A request's address the toast's "Open request" button opens (`https://` on the request's own host: the caller checked).
    pub open: Option<String>,
}

enum Command {
    Show(ToastView),
    Dismiss(u64),
}

/// How long a toast stays: errors longer, so they can be read.
fn seconds(error: bool) -> f64 {
    if error { 12.0 } else { 8.0 }
}

#[derive(Default)]
pub struct Toasts {
    stack: ToastStack<ToastView>,
    queue: Vec<Command>,
}

impl Toasts {
    pub fn show(&mut self, view: ToastView) {
        self.queue.push(Command::Show(view));
    }

    /// Dismisses toast `id` at the next pump.
    pub fn dismiss(&mut self, id: u64) {
        self.queue.push(Command::Dismiss(id));
    }

    pub fn stack(&self) -> &ToastStack<ToastView> {
        &self.stack
    }

    /// Runs the queue and the timers at `now`; true when the toasts changed.
    pub fn pump(&mut self, now: f64) -> bool {
        let before: Vec<u64> = self.stack.entries().iter().map(|e| e.id).collect();
        for command in std::mem::take(&mut self.queue) {
            match command {
                Command::Show(view) => {
                    let key = format!("{}\n{}\n{}\n{:?}\n{:?}\n{:?}", view.error, view.title, view.body, view.agent, view.show, view.open);
                    let secs = Some(seconds(view.error));
                    self.stack.step(ToastEvent::Shown { key, options: view, secs, now });
                }
                Command::Dismiss(id) => {
                    self.stack.step(ToastEvent::Dismissed { id: Some(id), now });
                }
            }
        }
        while self.stack.entries().len() > MOST {
            let oldest = self.stack.entries()[0].id;
            self.stack.step(ToastEvent::Dismissed { id: Some(oldest), now });
        }
        self.stack.step(ToastEvent::Tick { now });
        before != self.stack.entries().iter().map(|e| e.id).collect::<Vec<_>>()
    }

    /// The pointer came onto the stack or left it.
    pub fn hover(&mut self, over: bool, now: f64) {
        self.stack.step(if over { ToastEvent::PointerOver { now } } else { ToastEvent::PointerLeft { now } });
    }

    /// When the next timer runs out, for `Tx::wake_at`.
    pub fn next_due(&self) -> Option<f64> {
        self.stack.next_due()
    }
}

impl Rundr {
    pub fn toast(&mut self, title: impl Into<String>, body: impl Into<String>, error: bool, agent: Option<String>) {
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error, agent, show: None, open: None });
    }

    /// A toast with one button, "Show terminal", that shows the terminal at `address`: its tab is selected (the space, if it is another), and the
    /// Change view, if it was in front, goes behind it.
    pub fn toast_show(&mut self, title: impl Into<String>, address: &str) {
        self.toasts.show(ToastView { title: title.into(), body: String::new(), error: false, agent: None, show: Some(address.to_owned()), open: None });
    }

    /// A toast with one button, "Open request", that opens the request's page where it has an address.
    pub fn toast_open(&mut self, title: impl Into<String>, body: impl Into<String>, address: Option<String>) {
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error: false, agent: None, show: None, open: address });
    }

    /// The poll's turn for toasts: queued ones show, timed ones close. True when they changed.
    pub fn pump_toasts(&mut self, tx: &mut Tx) -> bool {
        let changed = self.toasts.pump(tx.clock());
        self.wake_for_toasts(tx);
        changed
    }

    pub fn toasts_hovered(&mut self, over: bool, tx: &mut Tx) {
        self.toasts.hover(over, tx.clock());
        self.wake_for_toasts(tx);
    }

    fn wake_for_toasts(&self, tx: &mut Tx) {
        if let Some(due) = self.toasts.next_due() {
            tx.wake_at(due);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(toasts: &mut Toasts, title: &str, error: bool, now: f64) {
        toasts.show(ToastView { title: title.into(), body: String::new(), error, agent: None, show: None, open: None });
        toasts.pump(now);
    }

    fn titles(toasts: &Toasts) -> Vec<&str> {
        toasts.stack().entries().iter().map(|e| e.options.title.as_str()).collect()
    }

    #[test]
    fn a_toast_past_the_ones_the_stack_draws_pushes_the_oldest_out() {
        let mut toasts = Toasts::default();
        for n in 1..=VISIBLE + 2 {
            show(&mut toasts, &format!("t{n}"), false, 0.0);
        }
        let expected: Vec<String> = (3..=VISIBLE + 2).map(|n| format!("t{n}")).collect();
        assert_eq!(titles(&toasts), expected);
    }

    #[test]
    fn errors_stay_twelve_seconds_and_the_rest_eight() {
        let mut toasts = Toasts::default();
        show(&mut toasts, "fine", false, 0.0);
        show(&mut toasts, "broke", true, 0.0);
        assert!(!toasts.pump(7.9));
        assert!(toasts.pump(8.0));
        assert_eq!(titles(&toasts), ["broke"]);
        assert!(!toasts.pump(11.9));
        assert!(toasts.pump(12.0));
        assert!(toasts.stack().entries().is_empty());
    }

    #[test]
    fn the_pointer_over_the_stack_holds_the_timers() {
        let mut toasts = Toasts::default();
        show(&mut toasts, "a", false, 0.0);
        show(&mut toasts, "b", false, 0.0);
        toasts.hover(true, 5.0);
        assert!(!toasts.pump(30.0), "held while the stack is spread");
        toasts.hover(false, 30.0);
        assert!(!toasts.pump(32.9));
        assert!(toasts.pump(33.0), "what was left (3 s) runs on after it collapses");
    }

    #[test]
    fn showing_the_front_toast_again_updates_it_in_place() {
        let mut toasts = Toasts::default();
        show(&mut toasts, "same", false, 0.0);
        show(&mut toasts, "same", false, 6.0);
        assert_eq!(titles(&toasts), ["same"]);
        assert!(!toasts.pump(8.0), "its time restarted");
    }

    #[test]
    fn a_dismissed_toast_goes_at_the_next_pump() {
        let mut toasts = Toasts::default();
        show(&mut toasts, "a", false, 0.0);
        show(&mut toasts, "b", false, 0.0);
        let id = toasts.stack().entries()[0].id;
        toasts.dismiss(id);
        assert!(toasts.pump(1.0));
        assert_eq!(titles(&toasts), ["b"]);
    }
}
