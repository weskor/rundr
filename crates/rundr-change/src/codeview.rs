use crate::rows::Reveals;
use rune_kit::diff::FileDiff;
use std::hash::{DefaultHasher, Hash, Hasher};
use crate::{Open, Want};
use rune_kit::diff::Side;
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

impl<V: Views> Change<V> {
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
