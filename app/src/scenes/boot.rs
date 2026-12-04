//! The start of the window (`boot`): the saved window drawn before the core answers, and the same window live; `boot-connecting` against `boot-live` is the swap.

use super::*;
use crate::state::Failure;
use rundr_core::boot::{Snapshot, State};

pub const SCENES: &[super::Scene] = &[
    ("boot-preview", preview),
    ("boot-connecting", connecting),
    ("boot-failed", failed),
    ("boot-live", live),
];

/// The window of the `needs-you` scene as the core has it, its terminals not attached: the live half of the swap.
pub fn live(s: &mut Rundr) {
    waiting(s);
    s.terms.clear();
}

/// The same window restored from its snapshot (through its text): the saved model and records, and nothing a terminal printed.
fn restored(s: &mut Rundr, state: State) {
    live(s);
    let text = serde_json::to_string(&Snapshot::capture(&s.model, &s.live, 1_800_000_000_000).expect("a window with spaces has a snapshot")).expect("a snapshot writes");
    let snap = Snapshot::read(&text).expect("what was written reads back");
    let (model, records) = snap.draw_as();
    s.model = model;
    *s.live_addresses.borrow_mut() = records.keys().cloned().collect();
    s.live = records;
    s.boot.saved_ms = Some(snap.saved_ms);
    s.boot.state = state;
}

/// The first frame of a launch: the saved window, quiet.
pub fn preview(s: &mut Rundr) {
    // The scene's clock runs on while it is drawn (`--at 2`): the connection began far enough ahead that the mark is never due, so what is drawn is the first frame.
    restored(s, State::Preview { since: 1.0e6 });
}

/// Three hundred milliseconds later: the titlebar says `Connecting…`, once.
pub fn connecting(s: &mut Rundr) {
    restored(s, State::Marked);
}

/// The core could not be used: its card over the saved window, which it dims.
pub fn failed(s: &mut Rundr) {
    let failure = Failure { title: "Can't reach herdr-core".to_owned(), detail: "connecting to herdr-core: the socket is not there".to_owned(), hint: "Is another core of a different session or version in the way? Check `hc server status`, then try again.".to_owned() };
    restored(s, State::Failed { failure, behind: true });
}
