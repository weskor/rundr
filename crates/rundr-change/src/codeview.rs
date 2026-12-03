use crate::rows::Reveals;
use crate::{Open, Want};
use rune_kit::diff::{LineKind, Side};
use std::collections::HashSet;
use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// Whether line `i` of hunk `h` of file `f` is drawn with its annotations under the side `side`: a removed line under the old side, any other
    /// under the new one (so a line that is on both sides, in the split layout, has its card once).
    pub fn card_side(&self, f: u32, h: u32, i: u32) -> Side {
        let removed = self.body.diff.files().get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)).is_some_and(|l| l.kind == LineKind::Removed);
        if removed { Side::Old } else { Side::New }
    }
    /// The hunks that have a signature to show: where one has no separator of unchanged lines above it, the code view gives it a row of its own.
    pub fn code_signed(&self) -> HashSet<(usize, usize)> {
        let mut signed = HashSet::new();
        for (f, file) in self.body.diff.files().iter().enumerate() {
            for h in 0..file.hunks.len() {
                if self.fold_section(f, h).is_some() {
                    signed.insert((f, h));
                }
            }
        }
        signed
    }
    /// Expand all: opens every range of unchanged lines of every file that is not folded, where the file has its texts. What has to be fetched first is
    /// returned (one per file: when the texts arrive, every range of that file opens).
    pub fn expand_every(&mut self) -> Vec<Want> {
        let mut wants = Vec::new();
        for f in 0..self.body.diff.files().len() {
            let hunks = self.body.diff.files()[f].hunks.len();
            if self.body.diff.collapsed(f) || !(0..=hunks).any(|g| self.body.diff.hidden(f, g).is_some_and(|n| n > 0)) {
                continue;
            }
            if let Err(want) = self.open(Want { file: f, gap: 0, how: Open::Every }) {
                wants.push(want);
            }
        }
        wants
    }
    /// Collapse all: every range of unchanged lines is folded again, as when the change was loaded. True when any was open.
    pub fn fold_every(&mut self) -> bool {
        let open = (0..self.body.diff.files().len()).any(|f| (0..=self.body.diff.files()[f].hunks.len()).any(|g| self.body.reveals.get(f, g) != (0, 0)));
        if !open {
            return false;
        }
        let folded: Vec<bool> = (0..self.body.diff.files().len()).map(|f| self.body.diff.collapsed(f)).collect();
        let files = self.body.diff.files().to_vec();
        self.body.diff.set_files(files);
        for (f, folded) in folded.into_iter().enumerate() {
            self.body.diff.set_collapsed(f, folded);
        }
        self.body.reveals = Reveals::new(self.body.diff.files());
        self.body.history.clear();
        self.rebuild_rows();
        true
    }
}
