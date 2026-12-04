//! What a build without `dev` does in place of the measurement: nothing, and the person's core.

use std::sync::Arc;

use rundr_core::hc::Core;
use rune::App;

use crate::state::Rundr;

pub fn begin(_saved: bool) {}

pub fn measuring() -> bool {
    false
}

pub fn mark(_name: &'static str) {}

pub fn complete(_ready: impl FnOnce() -> bool) {}

pub fn built(_spaces: usize) {}

pub fn frames_off() {}

pub fn drive(_s: &mut Rundr, _t: f64) -> bool {
    false
}

pub fn connect() -> anyhow::Result<Arc<Core>> {
    Core::connect()
}

pub fn print_workload(_argv: &[String]) -> bool {
    false
}

/// The measuring runs (`--measure`, `--measure-startup`): none here, the window is run as it is.
pub struct Run;

pub fn plan(_argv: &[String]) -> Run {
    Run
}

impl Run {
    pub fn attach(&mut self, app: App<Rundr>, _argv: &[String]) -> App<Rundr> {
        app
    }

    pub fn run(self, app: App<Rundr>) {
        app.run();
    }
}
