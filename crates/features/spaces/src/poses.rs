//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    Pose::new("spaces-folders", "folder-hover", &[Hover("folder-f1")]),
    Pose::new("spaces-folders", "folder-focus", &[Focus("space-sp6"), Key("Down"), Expect("folder-f1")]),
    // The fold of a checkout's worktrees shows on the row's hover.
    Pose::new("spaces-folders", "fold-hover", &[Hover("space-fold-sp2")]),
    // A row held over a folder's head, and a folder over another: the drop.
    Pose::new("spaces-folders", "into-folder", &[Drag("space-sp1", "folder-f2")]),
    Pose::new("spaces-folders", "folder-moved", &[Drag("folder-f2", "folder-f1")]),
    Pose::new("spaces-folders", "folder-folded", &[Tap("folder-f1")]),
    Pose::new("spaces-menu-live", "move-to-folder", &[Hover("popup-item-folder")]),
    Pose::new("spaces-folders-folded", "unfolded", &[Tap("space-fold-sp2")]),
    Pose::new("spaces-folders", "folded-by-key", &[Focus("space-sp6"), Key("Down"), Key("Down"), Expect("space-sp2"), Key("Left")]),
    Pose::new("spaces-folders-folded", "fold-hover", &[Hover("space-fold-sp2")]),
];
