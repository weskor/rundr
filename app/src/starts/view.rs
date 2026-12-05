//! What a pane that is starting shows: its title and program icon are in the pane's header as they will be; the body is the mark and, after the loading delay, the one busy ring (`rundr_ui::empty::starting`).
//! After two seconds it is a wait (`problem::Waiting`: "Still starting…", what typing did meanwhile, Cancel); when it failed, a failure (`problem::Failed`: what happened, what to do, the reason, "Try again" and
//! "Close pane"). It holds the keyboard for its pane (`Rundr::start_key`), so keys go to it and never to the terminal beside it.

use crate::state::Rundr;
use rune::{El, Tx, el};
use rundr_core::start::State;
use rundr_ui::problem::{Failed, Waiting};
use rune_kit::Kit;
use serde_json::json;

/// The key of the element that has the keyboard for a pane that is starting.
pub fn element_key(pane: &str) -> String {
    format!("start-{pane}")
}

/// The words of a pane that has been asking for two seconds.
pub const STILL: &str = "Still starting\u{2026}";

pub fn body(s: &Rundr, k: &Kit, pane: &str) -> El {
    let item = s.starts.get(pane);
    let close = {
        let id = pane.to_owned();
        move |s: &mut Rundr, tx: &mut Tx| s.run("pane.close", json!({ "pane": id }), tx)
    };
    let notice = item.and_then(|i| i.said);
    let content = match item.map(|i| &i.state) {
        Some(State::Slow { .. }) => {
            let wait = Waiting::<Rundr>::new("start-wait", STILL).quiet("start-cancel", "Cancel", close);
            match notice {
                Some(said) => wait.meanwhile(said),
                None => wait,
            }
            .build(k)
        }
        Some(State::Failed { why }) => {
            let id = pane.to_owned();
            // A timeout says it in a person's words; any other reason is the raw error, in the detail.
            let timed_out = why == rundr_core::start::TIMED_OUT;
            let said = if timed_out { "The terminal service didn\u{2019}t answer within 10 seconds." } else { "The terminal service could not start it." };
            let sentence = match notice {
                Some(typed) => format!("{said} {typed}"),
                None => said.to_owned(),
            };
            let failed = Failed::<Rundr>::new("start-failed", "Couldn\u{2019}t start the terminal", &sentence);
            (if timed_out { failed } else { failed.detail(why) })
                .fix("start-retry", "Try again", move |s: &mut Rundr, tx: &mut Tx| s.start_retry(&id, tx))
                .quiet("start-close", "Close pane", close)
                .build(k)
        }
        _ => rundr_ui::empty::starting(k),
    };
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
        .child(content)
}
