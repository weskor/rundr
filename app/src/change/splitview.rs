//! The Review's split layout, the view's and the window's side: which layout the diff is drawn in at the width there is, which lines share a
//! row, and the keys that move the code sideways. What a split row is, as data, is [`rundr_change::split`].
//!
//! `settings.json`'s `change_layout` is the person's choice (a window setting, as the other Diff options are). What a view draws is
//! [`ChangeView::split`]: the choice, when the diff column has room for two halves of [`layout::MIN_HALF`] points (the card less the
//! file tree, from the card's own layout, so nothing waits for a frame to be built). Where it has not, the view is
//! drawn unified and keeps the choice; it comes back when there is room. The rows of the two layouts are different lists over the same
//! lines, so a change of the answer builds them again with the cursor kept on its line.

use crate::state::Rundr;
use rune::Tx;
impl Rundr {
    /// The width of the diff column of the view of `space`: the Change view's card less its border and the file tree (0 while the card has not been laid
    /// out).
    pub fn change_diff_width(&self, space: &str) -> f32 {
        let Some(v) = self.changes.get(space) else { return 0.0 };
        if v.browse.tree.card_w <= 0.0 {
            return 0.0;
        }
        let tree = self.change_tree_width(v, space).unwrap_or(0.0);
        (v.browse.tree.card_w - 2.0 - tree).max(0.0)
    }

    /// Every view takes the layout the choice and its width come to. True when one of them changed what it draws.
    pub fn change_fit_layouts(&mut self) -> bool {
        let want = self.settings.change_layout;
        let ids: Vec<String> = self.changes.keys().cloned().collect();
        let mut changed = false;
        for id in ids {
            let width = self.change_diff_width(&id);
            if let Some(v) = self.changes.get_mut(&id) {
                changed |= v.fit_layout(want, width);
            }
        }
        changed
    }

    /// `z l` and `z h`: the code scrolls sideways by eight columns, from where they last put it (`ChangeView::scrolled_x`). Nothing while lines wrap, since
    /// nothing is wider than the view then, and nothing in a whole-file buffer.
    pub(super) fn change_scroll_x(&mut self, right: bool, tx: &mut Tx) {
        let Some(v) = self.change_front().and_then(|id| self.changes.get(id)) else { return };
        if v.body.wrap || v.browse.buffer.is_some() {
            return;
        }
        let area = format!("{}/scroll-scroll-area/scroll", super::codeview::DIFF_KEY);
        let [now, span] = v.nav.scrolled_x.get();
        let to = (now + if right { SIDEWAYS } else { -SIDEWAYS }).clamp(0.0, span);
        v.nav.scrolled_x.set([to, span]);
        tx.scroll_to_x(area, to);
    }
}

/// How far `z l` and `z h` scroll: eight columns of the code.
const SIDEWAYS: f32 = 8.0 * super::CODE_ADV;
