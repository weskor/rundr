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

    /// The titles of toasts queued and not yet shown (a test has no clock to pump them with).
    #[cfg(test)]
    pub fn pending_titles(&self) -> Vec<String> {
        self.queue.iter().filter_map(|c| if let Command::Show(v) = c { Some(v.title.clone()) } else { None }).collect()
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
                    let key = format!("{}\n{}\n{}\n{:?}", view.error, view.title, view.body, view.agent);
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
        self.toasts.show(ToastView { title: title.into(), body: body.into(), error, agent });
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
        toasts.show(ToastView { title: title.into(), body: String::new(), error, agent: None });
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
