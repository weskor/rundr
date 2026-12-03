use crate::rows::{Reveals, Row};
use opencode_code_view::diff::RowLoc;
use rune_kit::diff::FileDiff;
use std::hash::{DefaultHasher, Hash, Hasher};
use crate::{Open, Want};
use rune_kit::diff::{LineKind, Side};
use std::collections::HashSet;
use crate::{Change, Views};

/// The key of the diff's element (the code view's root): its rows are `df<file>.…`, the scroll area `chg-diff/scroll-scroll-area/scroll`.
pub const DIFF_KEY: &str = "chg-diff";

/// The identity of a set of files for the code view: what is handed over again when it changes (a file's texts arrive, another source is chosen).
pub fn fingerprint(files: &[FileDiff]) -> u64 {
    let mut h = DefaultHasher::new();
    files.len().hash(&mut h);
    for f in files {
        (f.path(), f.status, f.binary, f.hunks.len()).hash(&mut h);
        for hunk in &f.hunks {
            (hunk.old_start, hunk.new_start, hunk.lines.len(), &hunk.section).hash(&mut h);
        }
        f.text(Side::New).map(str::len).hash(&mut h);
    }
    h.finish()
}

/// The code view's row for the model's row `row`: what the cursor's mark is drawn on. A saved note, a thread and the composer hang from their
/// line and are marked by their own card.
pub fn loc_of(row: Row) -> Option<RowLoc> {
    Some(match row {
        Row::File(f) => RowLoc::File(f as usize),
        Row::Note(f) => RowLoc::Note(f as usize),
        Row::Bar { f, gap } => RowLoc::Gap { file: f as usize, gap: gap as usize },
        Row::Ctx { f, old, new, .. } => RowLoc::Ctx { file: f as usize, old, new },
        Row::Line { f, h, i } => RowLoc::Line { file: f as usize, hunk: h as usize, line: i as usize },
        Row::Ws { f, h } => RowLoc::Fold { file: f as usize, hunk: h as usize },
        Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. } | Row::Code { .. } => return None,
    })
}

/// The model's row for what the code view calls `loc`. A label row (a hunk's signature where there is no separator above it) is no row of the model's.
pub fn row_of(loc: RowLoc) -> Option<Row> {
    Some(match loc {
        RowLoc::File(f) => Row::File(f as u32),
        RowLoc::Note(f) => Row::Note(f as u32),
        RowLoc::Gap { file, gap } => Row::Bar { f: file as u32, gap: gap as u32 },
        RowLoc::Ctx { file, old, new } => Row::Ctx { f: file as u32, gap: 0, old, new },
        RowLoc::Line { file, hunk, line } => Row::Line { f: file as u32, h: hunk as u32, i: line as u32 },
        RowLoc::Pair { file, hunk, add, .. } => Row::Line { f: file as u32, h: hunk as u32, i: add as u32 },
        RowLoc::Fold { file, hunk } => Row::Ws { f: file as u32, h: hunk as u32 },
        RowLoc::Label { .. } => return None,
    })
}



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
