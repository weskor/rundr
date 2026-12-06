//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Rewind: the scrubber, the note field, Send and Save.
    Pose::new("tools-rewind", "send-hover", &[Hover("rewind-send")]),
];
