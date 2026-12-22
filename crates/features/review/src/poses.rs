//! The poses of this feature (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard, named `scene@label`. Declared beside the scenes
//! of the feature; a new hover-revealed or focusable piece gets one.

use rundr_kernel::poses::{Pose, Step::*};

pub const POSES: &[Pose] = &[
    // Changes: a tree row, a diff line (its "+"), a range selected by a drag, the bar's controls, the count's tooltip, a note card, a note's menu, the source picker, a menu item, the Summary.
    Pose::new("change-tree", "tree-row-hover", &[Hover("src/review/parse.rs")]),
    // The side region beside the terminals: F6 lands in it and the tree is a few Tabs on (a scene of the panel alone has no region to land in).
    Pose::new("change-side", "region-side", &[Region("side"), Expect("change-tree")]),
    Pose::new("change-side", "tree-focus", &[Region("side"), Focus("change-tree")]),
    // Split is unavailable where the diff column is under two halves: its tooltip says what is measured against what it needs.
    Pose::new("change-side", "layout-split-hover", &[Hover("layout-split")]),
    Pose::new("change-tree", "tree-focus-arrows", &[Tap("change-tree-filter-field"), Key("Tab"), Key("Tab"), Key("Down"), Expect("change-tree")]),
    Pose::new("change-tree", "funnel-focus", &[Tap("change-tree-filter-field"), Key("Tab"), Expect("change-tree-funnel")]),
    Pose::new("change-review", "diff-line-hover", &[Hover("df0.c11")]),
    // Find open on its first match: the cursor's row is lifted, gutter and all, and its line numbers must still read on it (`rundr_ui::kitdiff::diff_look`); the rail shows the matches' ticks.
    Pose::new("change-notes", "find-match", &[Key("/"), Type("text")]),
    // The everyday state of the viewer: scrolled (two half pages down) so that the kit's pinned file header lies over the first rows of the file under it. Its rows' plus is under the header where the row is, and takes presses
    // where the row shows (the census's `pose-covered-controls` reads a control as far as an opaque header lets it show: scripts/census-cover.mjs).
    Pose::new("change-review", "scrolled", &[Tap("change-tree-filter-field"), Key("Escape"), Key("ctrl+d"), Key("ctrl+d")]),
    Pose::new("change-review", "diff-range-drag", &[Drag("df0.c14/gutter", "df0.c16/gutter")]),
    // The strip's views are one group; in the bar the toolbar at its left (the tree toggle, the source, the arrows, the counts), the fold pair, the layout pair and the viewed toggle are groups of their own.
    Pose::new("change-review", "view-switch-focus", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("shift+Tab"), Key("shift+Tab"), Expect("tab-review")]),
    Pose::new("change-review", "toolbar-focus", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("shift+Tab"), Expect("change-tree-toggle")]),
    Pose::new("change-review", "toolbar-arrows", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("shift+Tab"), Key("Right"), Key("Right"), Key("Right"), Expect("file-next")]),
    Pose::new("change-review", "fold-arrows", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("Left"), Expect("fold-collapse")]),
    Pose::new("change-review", "layout-focus", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Expect("layout-unified")]),
    Pose::new("change-review", "layout-arrows", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("Right"), Expect("layout-split")]),
    Pose::new("change-review", "viewed-focus", &[Tap("change-tree-filter-field"), Key("shift+Tab"), Key("Right"), Key("Right"), Expect("change-viewed")]),
    Pose::new("change-review", "layout-split-hover", &[Hover("layout-split")]),
    Pose::new("change-review", "funnel-hover", &[Hover("change-tree-funnel")]),
    Pose::new("change-review", "file-next-hover", &[Hover("file-next")]),
    Pose::new("change-review", "menu-button-hover", &[Hover("change-menu")]),
    Pose::new("change-notes", "count-tooltip", &[Hover("change-notes-trigger")]),
    Pose::new("change-notes", "note-card-hover", &[Hover("f0.h0.n0")]),
    Pose::new("change-notes", "note-menu-open", &[Tap("note-menu-0-trigger")]),
    Pose::new("change-notes", "note-delete-confirm", &[Tap("note-menu-0-trigger"), Key("Down"), Key("Down"), Key("Enter")]),
    // The hunk rail beside the diff: the pointer over it (the crosshair and the tooltip), a button down on it (the scrub's look: the crosshair and the tooltip while a drag holds the thumb).
    Pose::new("change-notes", "rail-hover", &[Hover("chg-rail-track")]),
    Pose::new("change-review", "rail-press", &[Press("chg-rail-track")]),
    Pose::new("change-compose", "add-button-focus", &[Focus("compose-add")]),
    Pose::new("change-commits", "source-picker-row-lit", &[Tap("change-commits-trigger"), Hover("change-commits-option-b2b2b2b")]),
    Pose::new("change-commits", "source-picker-keys", &[Tap("change-commits-trigger"), Key("Down"), Key("Down")]),
    Pose::new("change-commits", "source-picker-keys-back", &[Tap("change-commits-trigger"), Key("Down"), Key("Up")]),
    Pose::new("change-menu", "menu-item-lit", &[Hover("popup-item-model")]),
    Pose::new("change-summary", "summary-row-hover", &[Hover("summary-notes")]),
    Pose::new("change-summary", "summary-list-focus", &[Focus("summary-files")]),
    Pose::new("change-discussion", "thread-row-hover", &[Hover("f0.h0.t0")]),
];
