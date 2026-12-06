//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Files: a tab, a tree row, the bar's menu, "Go to file" with text.
    Pose::new("files-tabs", "tab-hover", &[Hover("files-tab-src/main.rs")]),
    Pose::new("files-tabs", "more-menu-open", &[Tap("files-more")]),
    Pose::new("files-tabs", "tabs-focus", &[Tap("files-filter"), Key("shift+Tab"), Expect("files-tab-src/lib.rs")]),
    Pose::new("files-tabs", "tabs-arrows", &[Tap("files-filter"), Key("shift+Tab"), Key("Left"), Expect("files-tab-src/parse.rs")]),
    Pose::new("files-tree", "tree-row-hover", &[Hover("src/lib.rs")]),
    // The side region beside the terminals: F6 lands in it and the tree is a few Tabs on (a scene of the panel alone has no region to land in).
    Pose::new("files-side", "region-side", &[Region("side"), Expect("files-tree")]),
    Pose::new("files-side", "tree-focus", &[Region("side"), Focus("files-tree")]),
    Pose::new("files-side", "filter-focus", &[Region("side"), Key("shift+Tab"), Expect("files-filter")]),
    Pose::new("files-tree", "tree-focus-arrows", &[Tap("files-filter"), Key("Tab"), Key("Down"), Expect("files-tree")]),
    Pose::new("files-goto", "goto-focus-with-text", &[Tap("input"), Type("par")]),
];
