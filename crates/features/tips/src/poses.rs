//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The tip card's two buttons.
    Pose::new("tools-tip", "do-hover", &[Hover("toast-tip-do")]),
    // Both are Tab stops, so a keyboard can act on a tip and turn tips off.
    Pose::new("tools-tip", "do-focus", &[Region("tips"), Expect("toast-tip-do")]),
    Pose::new("tools-tip", "off-focus", &[Region("tips"), Focus("toast-tip-off")]),
];
