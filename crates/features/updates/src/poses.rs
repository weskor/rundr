//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    Pose::new("update-ready", "row-hover", &[Hover("footer-update")]),
    Pose::new("update-ready", "opens", &[Tap("footer-update"), Expect("update-later")]),
];
