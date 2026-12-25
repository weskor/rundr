//! Whether the window shows what was last known and not what is: the saved window drawn before the core answers (`app/src/boot.rs`). Then a status is drawn faint and still (a ring that turns says "now"),
//! so nothing on screen claims to be live. The window says it once a frame, as it does Reduce motion (`motion::set_reduced`).

use std::sync::atomic::{AtomicBool, Ordering};

static STALE: AtomicBool = AtomicBool::new(false);

/// The window says whether it is showing a saved copy.
pub fn set(on: bool) {
    STALE.store(on, Ordering::Relaxed);
}

/// Whether a status is last known and not live.
pub fn is() -> bool {
    STALE.load(Ordering::Relaxed)
}

/// What `build` draws is about now, whatever the window shows: a card over the saved window that says what is being done.
pub fn now<T>(build: impl FnOnce() -> T) -> T {
    let was = STALE.swap(false, Ordering::Relaxed);
    let built = build();
    set(was);
    built
}

/// How much of its ink a status keeps while it is stale.
pub const FAINT: f32 = 0.45;
