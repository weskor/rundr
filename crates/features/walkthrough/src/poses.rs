//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The walkthrough: a rail row, Read and Play, the buttons of the stage; a diagram card and its tools; the replace confirm.
    Pose::new("change-read", "rail-row-hover", &[Hover("step-1")]),
    Pose::new("change-read", "chip-hover", &[Hover("read-chip-0")]),
    Pose::new("change-read", "rail-focus", &[Tap("df0.n41"), Key("shift+Tab"), Expect("step-3")]),
    Pose::new("change-read", "rail-arrows", &[Tap("df0.n41"), Key("shift+Tab"), Key("Up"), Expect("step-2")]),
    Pose::new("change-read", "bar-toolbar-focus", &[Region("headers"), Focus("step-rail-button")]),
    Pose::new("change-read", "read-play-focus", &[Region("headers"), Focus("layout-read")]),
    Pose::new("change-walk", "play-button-hover", &[Hover("walk-play")]),
    Pose::new("change-replace-confirm", "opens", &[]),
    Pose::new("change-replace-confirm", "after-tab", &[Tab(1)]),
    Pose::new("change-read-diagram", "card-hover", &[Hover("diagram-read-0-0-drawing")]),
    Pose::new("change-read-diagram", "tool-hover", &[Hover("diagram-read-0-0-zoom-in")]),
    Pose::new("change-read-diagram", "tools-focus", &[Tap("diagram-read-0-0-drawing"), Key("shift+Tab"), Expect("diagram-read-0-1-zoom-out")]),
    Pose::new("change-read-diagram", "tools-arrows", &[Tap("diagram-read-0-0-drawing"), Key("shift+Tab"), Key("Right"), Expect("diagram-read-0-1-zoom-in")]),
];
