//! The Review's split layout, the view's and the window's side: which layout the diff is drawn in at the width there is, which lines share a
//! row, and the keys that move the code sideways. What a split row is, as data, is [`super::split`]; how it is drawn is `view`.
//!
//! `settings.json`'s `change_layout` is the person's choice (a window setting, as the other Diff options are). What a view draws is
//! [`ChangeView::split`]: the choice, when the diff column has room for two halves of [`layout::MIN_HALF`] points (the card less the
//! steps' rail and the file tree, from the card's own layout, so nothing waits for a frame to be built). Where it has not, the view is
//! drawn unified and keeps the choice; it comes back when there is room. The rows of the two layouts are different lists over the same
//! lines, so a change of the answer builds them again with the cursor kept on its line.

use super::layout;
use super::rows::Row;
use super::split::Pair;
use super::ChangeView;
use crate::settings::ChangeLayout;
use crate::state::Rundr;
use rundr_explain::whitespace::Ws;
use rune::Tx;

impl ChangeView {
    /// Whether line `i` of hunk `h` of file `f` shares its row with another line in the split layout (the removed line beside it, or the
    /// added one): that line's index.
    pub fn mate(&self, f: usize, h: usize, i: usize) -> Option<u32> {
        if self.split { self.mates.mate(f, h, i) } else { None }
    }

    /// Whether the rows of file `f` are split rows: the layout is on and the file has both sides (an added or a deleted file is drawn
    /// unified even then).
    pub fn split_file(&self, f: usize) -> bool {
        self.split && self.mates.splits(f)
    }

    /// Whether the rows of the diff are in front, drawn in the split layout (the file buffer, which replaces them, is always unified).
    pub fn drawn_split(&self) -> bool {
        self.split && self.buffer.is_none()
    }

    /// The row line `i` of hunk `h` of file `f` is on, by its two lines.
    pub fn pair_at(&self, f: usize, h: usize, i: u32) -> Pair {
        match self.diff.files().get(f).and_then(|file| file.hunks.get(h)) {
            Some(hunk) => self.mates.pair(hunk, f, h, i),
            None => Pair { old: Some(i), new: Some(i) },
        }
    }

    /// The row that holds line `i` of hunk `h` of file `f`: its own, or, where a removed line has no row of its own, its partner's: in the split
    /// layout the added line it stands beside, and under "hide whitespace changes" the added line it is drawn with (see
    /// [`ChangeView::quiet_partner`]).
    pub fn line_row(&self, f: u32, h: u32, i: u32) -> Option<usize> {
        let find = |i: u32| self.rows.iter().position(|r| *r == Row::Line { f, h, i });
        find(i).or_else(|| self.mate(f as usize, h as usize, i as usize).or_else(|| self.quiet_partner(f as usize, h as usize, i as usize)).and_then(find))
    }

    /// The line a whitespace-only change is drawn with while those are hidden: the other line of its pair. A removed line of a pair has no row, its
    /// added partner's row stands for both.
    pub fn quiet_partner(&self, f: usize, h: usize, i: usize) -> Option<u32> {
        match self.quiet_class(f, h, i) {
            Ws::Pair(p) => Some(p),
            _ => None,
        }
    }

    /// The lines row `i` of hunk `h` of file `f` stands for: itself and the line it shares the row with (the removed line beside it in the split
    /// layout, or the removed half of a whitespace-only pair).
    pub fn row_lines(&self, f: usize, h: usize, i: u32) -> Vec<u32> {
        let other = self.mate(f, h, i as usize).or_else(|| self.quiet_partner(f, h, i as usize));
        [Some(i), other].into_iter().flatten().collect()
    }

    /// Draws the diff in the split layout when `want` is split and `width` (the diff column's, 0 while unknown) has room for it, else
    /// unified. True when that changed what is drawn: the rows are made again, the cursor stays on its line, the search's place is
    /// forgotten (it was a place in the other rows).
    pub fn fit_layout(&mut self, want: ChangeLayout, width: f32) -> bool {
        let split = want == ChangeLayout::Split && layout::split_fits(width);
        if split == self.split {
            return false;
        }
        self.split = split;
        self.search.at = None;
        self.xscroll = 0.0;
        if self.index.is_some() {
            let before = self.rows.get(self.cursor).copied();
            self.rebuild_rows_keeping(before);
        }
        true
    }

    /// Whether the split layout is the person's choice but there is no room for it, so the diff is unified for now.
    pub fn split_wanted_but_cramped(&self, want: ChangeLayout) -> bool {
        want == ChangeLayout::Split && !self.split
    }
}

impl Rundr {
    /// The width of the diff column of the view of `space`: the Change view's card less its border, the steps' rail and the file tree (0
    /// while the card has not been laid out).
    pub fn change_diff_width(&self, space: &str) -> f32 {
        let Some(v) = self.changes.get(space) else { return 0.0 };
        if v.tree.card_w <= 0.0 {
            return 0.0;
        }
        let rail = if self.change_rail_shown(v, space) { super::view::RAIL_W } else { 0.0 };
        let tree = self.change_tree_width(v, space).unwrap_or(0.0);
        (v.tree.card_w - 2.0 - rail - tree).max(0.0)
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

    /// `z l` and `z h`: the code scrolls sideways by eight columns. In the split layout both halves of every row are shifted by the same offset
    /// (the halves clip their text; see `layout`); in the unified layout the list's own scroll viewport is moved to it. Nothing while lines wrap,
    /// since nothing is wider than the view then.
    pub(super) fn change_scroll_x(&mut self, right: bool, tx: &mut Tx) {
        let bar = layout::bar_w(self.settings.change_style);
        let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) else { return };
        if v.wrap || v.buffer.is_some() {
            return;
        }
        let step = 8.0 * super::view::ADV;
        let [view_w, _] = v.scroll_box.get();
        let reach = if v.drawn_split() {
            layout::split_reach(super::view::ADV, v.gutter_digits(), bar, v.content_columns(), view_w)
        } else {
            let content = layout::text_x(super::view::ADV, v.gutter_digits(), bar, layout::CELLS_UNIFIED) + v.content_columns() as f32 * super::view::ADV + layout::TRAIL;
            (content - view_w).max(0.0)
        };
        let to = (v.xscroll + if right { step } else { -step }).clamp(0.0, reach);
        if to == v.xscroll {
            return;
        }
        v.xscroll = to;
        if v.drawn_split() {
            v.rows_rev += 1;
        } else {
            tx.scroll_to_x("rows", to);
        }
    }
}
