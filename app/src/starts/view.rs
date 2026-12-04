//! What a pane that is starting shows (`rundr_ui::empty::starting`): its title is in the pane's header as it will be; the body is the mark and, after the loading delay, the one busy ring. After two seconds
//! it says "Still starting…" with Cancel; when it failed, why, with "Try again" and "Close". It holds the keyboard for its pane (`Rundr::start_key`), so keys go to it and never to the terminal beside it.

use crate::state::Rundr;
use rune::{El, Tx, el};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rundr_core::start::State;
use serde_json::json;

/// The key of the element that has the keyboard for a pane that is starting.
pub fn element_key(pane: &str) -> String {
    format!("start-{pane}")
}

/// The words of a pane that has been asking for two seconds.
pub const STILL: &str = "Still starting\u{2026}";

pub fn body(s: &Rundr, k: &Kit, pane: &str) -> El {
    let item = s.starts.get(pane);
    let close = |label: &'static str, key: &str| {
        let id = pane.to_owned();
        Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.close", json!({ "pane": id }), tx)).build(k).key(key.to_owned())
    };
    let (busy, line, actions) = match item.map(|i| &i.state) {
        Some(State::Slow { .. }) => (true, Some(STILL.to_owned()), vec![close("Cancel", "start-cancel")]),
        Some(State::Failed { why }) => {
            let id = pane.to_owned();
            let retry = Button::new("Try again").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.start_retry(&id, tx)).build(k).key("start-retry");
            (false, Some(why.clone()), vec![retry, close("Close", "start-close")])
        }
        _ => (true, None, Vec::new()),
    };
    let notice = item.and_then(|i| i.said);
    let (key_id, press_id, id) = (element_key(pane), pane.to_owned(), pane.to_owned());
    el()
        .key(key_id)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .no_focus_ring()
        .on_key(move |s: &mut Rundr, ev: &rune::KeyEvent, tx: &mut Tx| s.start_key(&id, ev, tx))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": press_id }), tx))
        .child(rundr_ui::empty::starting(k, busy, line.as_deref(), notice, actions))
}
