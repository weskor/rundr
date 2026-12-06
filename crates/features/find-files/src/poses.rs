//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Search: the field focused, a result row lit by the pointer and by keys.
    Pose::new("tools-find", "field-focus", &[Focus("find-input", 1)]),
    Pose::new("tools-find", "result-row-hover", &[Hover("find-row-3")]),
    Pose::new("tools-find", "result-row-keys", &[Key("Down"), Key("Down")]),
];
