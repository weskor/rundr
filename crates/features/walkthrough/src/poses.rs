//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The walkthrough: a rail row, Read and Play, the buttons of the stage; a diagram card and its tools; the replace confirm.
    Pose::new("change-read", "rail-row-hover", &[Hover("step-1")]),
    Pose::new("change-read", "chip-hover", &[Hover("read-chip-0")]),
    Pose::new("change-walk", "play-button-hover", &[Hover("walk-play")]),
    Pose::new("change-replace-confirm", "opens", &[]),
    Pose::new("change-replace-confirm", "after-tab", &[Tab(1)]),
    Pose::new("change-read-diagram", "card-hover", &[Hover("diagram-read-0-0-drawing")]),
    Pose::new("change-read-diagram", "tool-hover", &[Hover("diagram-read-0-0-zoom-in")]),
];
