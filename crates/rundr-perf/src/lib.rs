//! `rundr-perf`: what a frame costs, how long the window takes to be there, and the ring of frame times the developer overlay draws. The performance rules are in `docs/architecture.md`, "Performance".
//!
//! - [`measure`]: `rundr --scene NAME --measure`, rune's headless run with a frame hook (the phases of each frame, the CPU clock, the allocations), as JSON, with a calibration loop to state it against.
//! - [`startup`]: `rundr --measure-startup`, the steps of the start against a core of our own.
//! - [`run`]: the window run to its end under either of them.
//! - [`frames`]: the last second of frames as rune reports them, for the overlay.

#![forbid(unsafe_code)]

pub mod frames;
pub mod measure;
pub mod run;
pub mod startup;
