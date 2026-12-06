//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Overview: a check row, a commit row, the checks' summary.
    Pose::new("change-overview", "check-row-hover", &[Hover("overview-check-1")]),
    Pose::new("change-overview", "commit-row-hover", &[Hover("overview-commit-a1a1a1a")]),
    Pose::new("change-overview", "checks-summary-focus", &[Region("headers"), Focus("overview-checks-summary")]),
    Pose::new("change-overview", "checks-list-focus", &[Region("headers"), Focus("overview-checks-summary"), Key("Tab"), Expect("overview-check-0")]),
];
