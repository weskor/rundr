use crate::layout;
use crate::rows::Row;
use crate::split::Pair;
use rundr_settings::ChangeLayout;
use rundr_explain::whitespace::Ws;
use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// Whether line `i` of hunk `h` of file `f` shares its row with another line in the split layout (the removed line beside it, or the
    /// added one): that line's index.
    pub fn mate(&self, f: usize, h: usize, i: usize) -> Option<u32> {
        if self.body.split { self.body.mates.mate(f, h, i) } else { None }
    }
    /// Whether the rows of file `f` are split rows: the layout is on and the file has both sides (an added or a deleted file is drawn
    /// unified even then).
    pub fn split_file(&self, f: usize) -> bool {
        self.body.split && self.body.mates.splits(f)
    }
    /// Whether the rows of the diff are in front, drawn in the split layout (the file buffer, which replaces them, is always unified).
    pub fn drawn_split(&self) -> bool {
        self.body.split && self.browse.buffer.is_none()
    }
    /// The row line `i` of hunk `h` of file `f` is on, by its two lines.
    pub fn pair_at(&self, f: usize, h: usize, i: u32) -> Pair {
        match self.body.diff.files().get(f).and_then(|file| file.hunks.get(h)) {
            Some(hunk) => self.body.mates.pair(hunk, f, h, i),
            None => Pair { old: Some(i), new: Some(i) },
        }
    }
    /// The row that holds line `i` of hunk `h` of file `f`: its own, or, where a removed line has no row of its own, its partner's: in the split
    /// layout the added line it stands beside, and under "hide whitespace changes" the added line it is drawn with (see
    /// [`ChangeView::quiet_partner`]).
    pub fn line_row(&self, f: u32, h: u32, i: u32) -> Option<usize> {
        let find = |i: u32| self.body.rows.iter().position(|r| *r == Row::Line { f, h, i });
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
        self.body.diff_w = width;
        let split = want == ChangeLayout::Split && layout::split_fits(width);
        if split == self.body.split {
            return false;
        }
        self.body.split = split;
        self.nav.search.at = None;
        if self.subject.index.is_some() {
            let before = self.body.rows.get(self.nav.cursor).copied();
            self.rebuild_rows_keeping(before);
        }
        true
    }
    /// Whether the diff column, as last measured, has no room for two halves: Split is unavailable whatever the person's choice is, and says why (`options::split_cramped`).
    pub fn split_no_room(&self) -> bool {
        !layout::split_fits(self.body.diff_w)
    }
}
