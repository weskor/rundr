//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // The Board: a row hovered and focused, a command block's copy button.
    Pose::new("board", "row-hover", &[Hover("board-row-3")]),
    // The page is a region; its rows are a list (one stop, the arrows inside) and the detail is the next stop.
    Pose::new("board", "row-focus", &[Region("page"), Focus("board-row-7")]),
    Pose::new("board", "row-arrows", &[Region("page"), Focus("board-row-7"), Key("Down"), Expect("board-row-5")]),
    Pose::new("board", "command-copy-hover", &[Hover("board-read-copy")]),
    Pose::new("board", "command-copy-focus", &[Region("page"), Focus("board-read-copy")]),
    // A proposed task's two commands: the keyboard reaches both copy buttons, in order.
    Pose::new("board-proposed", "approve-copy-focus", &[Region("page"), Focus("board-approve-copy")]),
    Pose::new("board-proposed", "decline-copy-focus", &[Region("page"), Focus("board-approve-copy"), Tab(1), Expect("board-decline-copy")]),
];
