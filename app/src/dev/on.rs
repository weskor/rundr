//! The developer build's side of [`super`]: `rundr-perf` (`--measure`, `--measure-startup`, the frame-time ring), the stress scenes and the fake core the startup is measured against.

use std::sync::Arc;

use rundr_core::hc::Core;
use rundr_perf::{frames, startup};
pub use rundr_perf::run::Run;

use crate::scenes;

/// Counts the allocations of each thread: `--measure` reads how many a frame made (`rundr_perf::measure`). One thread-local increment each: a developer build's, never a release build's.
#[global_allocator]
static ALLOC: procwatch::alloc::Counting = procwatch::alloc::Counting::system();
use crate::state::Rundr;

pub fn begin(saved: bool) {
    startup::begin(saved);
}

pub fn measuring() -> bool {
    startup::measuring()
}

pub fn mark(name: &'static str) {
    startup::mark(name);
}

/// The window's poll says whether it is complete (asked only while a startup is measured).
pub fn complete(ready: impl FnOnce() -> bool) {
    if startup::measuring() {
        startup::complete(ready());
    }
}

pub fn built(spaces: usize) {
    startup::built(spaces);
    frames::built();
}

pub fn frames_off() {
    frames::off();
}

/// The drive of a stress scene (`scenes::perf`), once a frame.
pub fn drive(s: &mut Rundr, t: f64) -> bool {
    scenes::perf::drive(s, t)
}

pub fn connect() -> anyhow::Result<Arc<Core>> {
    startup::connect()
}

/// `--scene NAME --print-workload`: the script of a stress scene's workload.
pub fn print_workload(argv: &[String]) -> bool {
    rundr_perf::run::print_workload(argv, scenes::perf::workload)
}

/// The measuring runs of the arguments (`--measure`, `--measure-startup`).
pub fn plan(argv: &[String]) -> Run {
    rundr_perf::run::plan(argv, scenes::perf::workload)
}
