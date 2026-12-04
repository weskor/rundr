//! Where there is no speech engine (every platform but macOS): the narration plays in silence, at its schedule's pace.

use rundr_feature_walkthrough::speech::{Engine, Voice};
use crate::state::Host;

pub fn engine(_host: Host) -> Option<Box<dyn Engine>> {
    None
}

pub const AVAILABLE: bool = false;

pub fn default_rate() -> f32 {
    0.5
}

pub fn voices() -> Vec<Voice> {
    Vec::new()
}

pub fn system_language() -> String {
    "en-US".to_owned()
}
