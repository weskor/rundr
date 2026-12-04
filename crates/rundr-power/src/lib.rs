//! The machine's sleep and wake, as far as the automation engine needs them: when it wakes. The engine's loop waits on a monotonic clock that stops while the machine sleeps, so after a sleep longer than
//! the lease's 60 s the lease would stay stale for the rest of that wait and every window would say the engine stopped. The system says when it wakes (macOS: the IOKit power notification, `mac`;
//! elsewhere nothing, `none`).

#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(target_os = "macos")]
use mac as platform;
#[cfg(not(target_os = "macos"))]
use none as platform;

/// Calls `woke` (on a thread of its own) each time the machine wakes from sleep, for the life of the process. `Err`: the system would not say, with why; `woke` is never called then. Where the platform has
/// no such notification it is `Ok` and never calls.
pub fn on_wake(woke: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
    platform::watch(Box::new(woke))
}
