//! After a sleep the engine renews its lease at once: the loop's wait runs on a clock that stops while the machine sleeps, so left alone it would let the lease go stale for the rest of that wait.

use crate::common::*;

/// The wall clock has moved 5 s (the renewal is every 20 s, the wait is a minute): nothing renews. The machine wakes: the heartbeat is the clock's now.
#[test]
fn waking_renews_the_lease_before_the_renewal_is_due() {
    let mut lab = lab();
    let mut config = lab.config();
    config.timing.reread = 60_000;
    lab.start_with(config);
    let before = lab.heartbeat();
    lab.advance(5_000);
    lab.quiet(300);
    assert_eq!(lab.heartbeat(), before, "5 s is short of the renewal: {:?}", lab.said.lines());
    lab.woke();
    assert!(lab.until(5.0, |l| l.heartbeat() == l.now()), "the heartbeat is {} and the clock {}: {:?}", lab.heartbeat(), lab.now(), lab.said.lines());
}
