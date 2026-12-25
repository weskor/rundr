//! What kind of file each changed file is, in the Change view: the rules are `rundr_explain::kinds` (pure, tested there); this is what the view
//! does with them.
//!
//! - **Hide test files** (`settings.json`'s `change_hide_tests`, `space h`, the Diff options menu, the palette): the files of kind `tests` have no
//!   rows in the diff and are not in the file tree, and the last row of the buffer is a bar, "12 test files hidden · show" ([`Row::HiddenTests`]),
//!   that `Enter` or a press turns the option off with. It is a display filter like "hide whitespace changes": the diff, the hunk ids, the notes and
//!   the stored coverage are the same, and **the hidden files stay in every total** (hiding is not reading: nothing hidden can be in view, so it is
//!   never read by dwell, and the figure says so with a caveat mark, "12 test files hidden, still counted"). Search, `]` and `[` and every motion
//!   work over the rows, so they skip what is hidden. A jump that *targets* a hidden file (a step of a walkthrough, a note, the summary, the tree's
//!   All scope, the file jump) shows it for that visit ([`ChangeView::show_hidden`]): it is listed again until the cursor leaves it.
//! - **The breakdown** ([`ChangeView::breakdown`]): files, lines and lines seen by kind, for the Overview and the closing summary.
//! - **The tree's kind filter** is in `tree` and `treeview`: it narrows the tree, never the diff.
//!
//! No option hides source files, and the kind never changes what counts toward coverage (`rundr_git::diff::is_countable`: lockfiles out, every other
//! generated file in).

use crate::prelude::*;
use std::rc::Rc;
pub trait KindsActs: ReviewHost {
    /// Puts the settings the kinds are into every view, the range's parked under a commit's or the uncommitted changes' included: the person's rules,
    /// and whether test files are hidden. The view's own rows and tree are made again when that changed something.
    fn change_apply_kinds(&mut self) {
        let rules = Rc::new(self.settings().change_kinds.clone());
        let hide = self.settings().change_hide_tests;
        for top in self.views_map().values_mut() {
            top.set_kind_rules(&rules);
            top.set_hide_tests(hide);
            if let Some(parked) = top.parked.as_deref_mut() {
                parked.set_kind_rules(&rules);
                parked.set_hide_tests(hide);
            }
        }
    }

}
impl<H: ReviewHost> KindsActs for H {}

// ---- the breakdown as a grid ---------------------------------------------------------------------------------------------------

