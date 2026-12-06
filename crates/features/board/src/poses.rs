//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The Board: a row hovered and focused, a command block's copy button.
    Pose::new("board", "row-hover", &[Hover("board-row-3")]),
    Pose::new("board", "row-focus", &[Focus("board-row-3", 21)]),
    Pose::new("board", "command-copy-hover", &[Hover("board-read-copy")]),
    Pose::new("board", "command-copy-focus", &[Focus("board-read-copy", 31)]),
];
