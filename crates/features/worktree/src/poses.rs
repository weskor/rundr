//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // New worktree: its field focused, its switch focused.
    // The dialog opens with the keyboard in its first field, "Branch name": no Tab; and its filled button under a press.
    Pose::new("worktree", "opens", &[Expect("input")]),
    Pose::new("worktree", "name-field-focus", &[Focus("input")]),
    Pose::new("worktree", "create-pressed", &[Press("worktree-create")]),
    Pose::new("worktree", "switch-focus", &[Focus("worktree-open-space")]),
];
