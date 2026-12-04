//! No power notification on this platform: the lease is renewed on the engine's own timer.

pub(super) fn watch(_woke: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
    Ok(())
}
