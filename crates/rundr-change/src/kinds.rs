use rundr_explain::kinds::{self, Breakdown, Kind, KindRule};
use std::collections::HashSet;
use std::rc::Rc;
use crate::{Change, Views};
/// The words of a figure that counts lines: `12 of 40`, or a dash where no line of the kind counts.
pub fn seen_text(seen: u32, total: u32) -> String {
    if total == 0 { "\u{2013}".to_owned() } else { format!("{seen} of {total}") }
}

impl<V: Views> Change<V> {
    /// Works out the kind of every changed file again (a load, or a change of the person's rules).
    pub fn recompute_kinds(&mut self) {
        let rules = Rc::clone(&self.kinds.kind_rules);
        let Some(index) = self.subject.index.as_ref() else {
            self.kinds.kind_map.clear();
            return;
        };
        self.kinds.kind_map = index.files.iter().map(|f| (f.path.clone(), kinds::classify(&f.path, &rules, self.kinds.generated.contains(&f.path)))).collect();
    }
    /// The kind of the changed file at `path`; a path the change does not touch is source.
    pub fn kind_of(&self, path: &str) -> Kind {
        self.kinds.kind_map.get(path).copied().unwrap_or(Kind::Source)
    }
    /// The kind of each changed file, in the index's order.
    pub fn kinds(&self) -> Vec<Kind> {
        self.subject.index.as_ref().map(|i| i.files.iter().map(|f| self.kind_of(&f.path)).collect()).unwrap_or_default()
    }
    /// How many changed files there are of each kind, in [`Kind::ALL`] order.
    pub fn kind_counts(&self) -> [usize; 5] {
        let mut counts = [0; 5];
        for kind in self.kinds.kind_map.values() {
            counts[Kind::ALL.iter().position(|k| k == kind).unwrap_or(0)] += 1;
        }
        counts
    }
    /// The files that have no rows now, as the kit's state numbers them: while "hide test files" is on, those of kind tests, except the one a jump showed.
    pub fn hidden_files(&self) -> HashSet<u32> {
        if !self.kinds.hide_tests {
            return HashSet::new();
        }
        self.body.diff.files().iter().enumerate().filter(|(_, file)| self.kind_of(file.path()) == Kind::Tests && self.kinds.visit.as_deref() != Some(file.path())).map(|(f, _)| f as u32).collect()
    }
    /// "Hide test files" on or off for this view: the rows and the tree are made again, the figures are what they were. True when it was another
    /// setting.
    pub fn set_hide_tests(&mut self, on: bool) -> bool {
        if self.kinds.hide_tests == on {
            return false;
        }
        self.kinds.hide_tests = on;
        self.kinds.visit = None;
        if self.subject.index.is_some() {
            self.reading.dwell.clear();
            self.tree_rebuild();
            self.rebuild_rows();
        }
        true
    }
    /// The person's own kind rules, for this view: every file's kind is worked out again. True when the rules were others.
    pub fn set_kind_rules(&mut self, rules: &Rc<Vec<KindRule>>) -> bool {
        if *self.kinds.kind_rules == **rules {
            return false;
        }
        self.kinds.kind_rules = Rc::clone(rules);
        self.kinds.visit = None;
        self.recompute_kinds();
        if self.subject.index.is_some() {
            self.tree_rebuild();
            self.rebuild_rows();
        }
        true
    }
    /// The hidden test file a jump showed, while it is shown.
    pub fn visit_path(&self) -> Option<String> {
        self.kinds.visit.clone()
    }
    /// A jump to file `f` (as the kit numbers files): when it is a test file that is hidden, it is listed for this visit, so the rows have the
    /// place the jump is for. True when that changed the rows.
    pub fn show_hidden(&mut self, f: usize) -> bool {
        let Some(path) = self.body.diff.files().get(f).map(|file| file.path().to_owned()) else { return false };
        if !self.kinds.hide_tests || self.kind_of(&path) != Kind::Tests || self.kinds.visit.as_deref() == Some(path.as_str()) {
            return false;
        }
        self.kinds.visit = Some(path);
        self.rebuild_rows();
        true
    }
    /// The cursor moved: a hidden file that a jump showed is hidden again once the cursor is in another file (or on the bar).
    pub fn prune_visit(&mut self) {
        let Some(visit) = self.kinds.visit.as_deref() else { return };
        let here = self.body.rows.get(self.nav.cursor).and_then(|row| self.body.diff.files().get(row.file())).map(|file| file.path());
        if here != Some(visit) {
            self.kinds.visit = None;
            self.rebuild_rows();
        }
    }
    /// The change by kind: files, `+N −M` and lines seen of the lines that count, with a total row (see `rundr_explain::kinds::breakdown`). Hiding test files
    /// changes none of it.
    pub fn breakdown(&self) -> Breakdown {
        match self.subject.index.as_ref() {
            Some(index) => kinds::breakdown(index, &self.kinds(), &self.reading.cover.summary()),
            None => Breakdown::default(),
        }
    }
}
