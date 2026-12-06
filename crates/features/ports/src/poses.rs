//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The ports chip in a pane's header: under the pointer, with the keyboard, its menu with a row lit.
    Pose::new("ports-one", "chip-hover", &[Hover("ports-p2")]),
    Pose::new("ports-several", "menu-row-lit", &[Hover("popup-item-8080")]),
];
