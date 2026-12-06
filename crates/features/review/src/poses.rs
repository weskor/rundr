//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Changes: a tree row, a diff line (its "+"), a range selected by a drag, the bar's controls, the count's tooltip, a note card, a note's menu, the source picker, a menu item, the Summary.
    Pose::new("change-tree", "tree-row-hover", &[Hover("src/review/parse.rs")]),
    Pose::new("change-tree", "tree-focus", &[Focus("change-tree", 14)]),
    Pose::new("change-review", "diff-line-hover", &[Hover("df0.c11")]),
    Pose::new("change-review", "diff-range-drag", &[Drag("df0.c11", "df0.c14")]),
    Pose::new("change-review", "layout-split-hover", &[Hover("layout-split")]),
    Pose::new("change-review", "funnel-hover", &[Hover("change-tree-funnel")]),
    Pose::new("change-review", "file-next-hover", &[Hover("file-next")]),
    Pose::new("change-review", "menu-button-hover", &[Hover("change-menu")]),
    Pose::new("change-notes", "count-tooltip", &[Hover("change-notes-trigger")]),
    Pose::new("change-notes", "note-card-hover", &[Hover("f0.h0.n0")]),
    Pose::new("change-notes", "note-menu-open", &[Tap("note-menu-0-trigger")]),
    Pose::new("change-commits", "source-picker-row-lit", &[Tap("change-commits-trigger"), Hover("change-commits-option-b2b2b2b")]),
    Pose::new("change-commits", "source-picker-keys", &[Tap("change-commits-trigger"), Key("Down"), Key("Down")]),
    Pose::new("change-menu", "menu-item-lit", &[Hover("popup-item-model")]),
    Pose::new("change-summary", "summary-row-hover", &[Hover("summary-notes")]),
    Pose::new("change-discussion", "thread-row-hover", &[Hover("f0.h0.t0")]),
];
