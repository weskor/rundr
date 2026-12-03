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
//! No option hides source files, and the kind never changes what counts toward coverage (`coverage::is_countable`: lockfiles out, every other
//! generated file in).

use super::layout::{self, space};
use crate::progress_row::{self, Progress};
use super::rows::Row;
use super::{ChangeView, Rundr};
use rune::El;
use rune_kit::Kit;
use rundr_explain::kinds::{self, Breakdown, Kind, KindRule};
use std::collections::HashSet;
use std::rc::Rc;

impl ChangeView {
    /// Works out the kind of every changed file again (a load, or a change of the person's rules).
    pub(super) fn recompute_kinds(&mut self) {
        let rules = Rc::clone(&self.kind_rules);
        let Some(index) = self.index.as_ref() else {
            self.kind_map.clear();
            return;
        };
        self.kind_map = index.files.iter().map(|f| (f.path.clone(), kinds::classify(&f.path, &rules, self.generated.contains(&f.path)))).collect();
    }

    /// The kind of the changed file at `path`; a path the change does not touch is source.
    pub fn kind_of(&self, path: &str) -> Kind {
        self.kind_map.get(path).copied().unwrap_or(Kind::Source)
    }

    /// The kind of each changed file, in the index's order.
    pub fn kinds(&self) -> Vec<Kind> {
        self.index.as_ref().map(|i| i.files.iter().map(|f| self.kind_of(&f.path)).collect()).unwrap_or_default()
    }

    /// How many changed files there are of each kind, in [`Kind::ALL`] order.
    pub fn kind_counts(&self) -> [usize; 5] {
        let mut counts = [0; 5];
        for kind in self.kind_map.values() {
            counts[Kind::ALL.iter().position(|k| k == kind).unwrap_or(0)] += 1;
        }
        counts
    }

    /// The files that have no rows now, as the kit's state numbers them: while "hide test files" is on, those of kind tests, except the one a jump showed.
    pub(super) fn hidden_files(&self) -> HashSet<u32> {
        if !self.hide_tests {
            return HashSet::new();
        }
        self.diff.files().iter().enumerate().filter(|(_, file)| self.kind_of(file.path()) == Kind::Tests && self.visit.as_deref() != Some(file.path())).map(|(f, _)| f as u32).collect()
    }

    /// How many test files are not listed now.
    pub fn hidden_count(&self) -> usize {
        self.hidden_files().len()
    }

    /// "Hide test files" on or off for this view: the rows and the tree are made again, the figures are what they were. True when it was another
    /// setting.
    pub fn set_hide_tests(&mut self, on: bool) -> bool {
        if self.hide_tests == on {
            return false;
        }
        self.hide_tests = on;
        self.visit = None;
        if self.index.is_some() {
            self.dwell.clear();
            self.tree_rebuild();
            self.rebuild_rows();
        }
        true
    }

    /// The person's own kind rules, for this view: every file's kind is worked out again. True when the rules were others.
    pub fn set_kind_rules(&mut self, rules: &Rc<Vec<KindRule>>) -> bool {
        if *self.kind_rules == **rules {
            return false;
        }
        self.kind_rules = Rc::clone(rules);
        self.visit = None;
        self.recompute_kinds();
        if self.index.is_some() {
            self.tree_rebuild();
            self.rebuild_rows();
        }
        true
    }

    /// The hidden test file a jump showed, while it is shown.
    pub(super) fn visit_path(&self) -> Option<String> {
        self.visit.clone()
    }

    /// A jump to file `f` (as the kit numbers files): when it is a test file that is hidden, it is listed for this visit, so the rows have the
    /// place the jump is for. True when that changed the rows.
    pub(super) fn show_hidden(&mut self, f: usize) -> bool {
        let Some(path) = self.diff.files().get(f).map(|file| file.path().to_owned()) else { return false };
        if !self.hide_tests || self.kind_of(&path) != Kind::Tests || self.visit.as_deref() == Some(path.as_str()) {
            return false;
        }
        self.visit = Some(path);
        self.rebuild_rows();
        true
    }

    /// The cursor moved: a hidden file that a jump showed is hidden again once the cursor is in another file (or on the bar).
    pub(super) fn prune_visit(&mut self) {
        let Some(visit) = self.visit.as_deref() else { return };
        let here = self.rows.get(self.cursor).and_then(|row| self.diff.files().get(row.file())).map(|file| file.path());
        if here != Some(visit) {
            self.visit = None;
            self.rebuild_rows();
        }
    }

    /// Whether the cursor is on the bar that says test files are hidden.
    pub fn on_hidden_bar(&self) -> bool {
        matches!(self.rows.get(self.cursor), Some(Row::HiddenTests { .. }))
    }

    /// The change by kind: files, `+N −M` and lines seen of the lines that count, with a total row (see `rundr_explain::kinds::breakdown`). Hiding test files
    /// changes none of it.
    pub fn breakdown(&self) -> Breakdown {
        match self.index.as_ref() {
            Some(index) => kinds::breakdown(index, &self.kinds(), &self.cover.summary()),
            None => Breakdown::default(),
        }
    }
}

/// What the bar at the end of the diff says.
pub fn bar_text(n: u32) -> String {
    format!("{n} test {} hidden \u{b7} show", if n == 1 { "file" } else { "files" })
}

impl Rundr {
    /// Puts the settings the kinds are into every view, the range's parked under a commit's or the uncommitted changes' included: the person's rules,
    /// and whether test files are hidden. The view's own rows and tree are made again when that changed something.
    pub(super) fn change_apply_kinds(&mut self) {
        let rules = Rc::new(self.settings.change_kinds.clone());
        let hide = self.settings.change_hide_tests;
        for top in self.changes.values_mut() {
            top.set_kind_rules(&rules);
            top.set_hide_tests(hide);
            if let Some(parked) = top.parked.as_deref_mut() {
                parked.set_kind_rules(&rules);
                parked.set_hide_tests(hide);
            }
        }
    }

    /// `Enter` or a press on the bar: test files are listed again, and the setting says so.
    pub fn change_show_tests(&mut self, tx: &mut rune::Tx) {
        let _ = self.change_set_option(super::options::Opt::HideTests, Some("off"), tx);
    }
}

// ---- the breakdown as a grid ---------------------------------------------------------------------------------------------------

/// The widths of the grid's columns after the kind's name, in points: files, `+`, `−` and lines seen.
const FILES_W: f32 = 52.0;
const ADDS_W: f32 = 60.0;
const DELS_W: f32 = 60.0;
const SEEN_W: f32 = 104.0;
/// A row of the grid is the height of a Regular control.
const ROW_H: f32 = layout::control::REGULAR;

/// What the grid's tooltip says about what is counted: the kind decides nothing about it.
pub const GRID_HELP: &str = "Lines seen are of the changed lines that count. Lockfiles are outside every total, whatever their kind; every other generated file counts, as does every test file, hidden or not.";

/// The words of a figure that counts lines: `12 of 40`, or a dash where no line of the kind counts.
pub fn seen_text(seen: u32, total: u32) -> String {
    if total == 0 { "\u{2013}".to_owned() } else { format!("{seen} of {total}") }
}

/// The breakdown as a compact grid: a row per kind that has a file (files, `+`, `−`, lines seen of the lines that count) and a Total row. In the Overview, under the
/// commits, and in the closing summary. `key` names it for a script; rows are `<key>-<kind>` and `<key>-total`, and their cells `files`, `adds`, `dels` and `seen`.
pub fn grid(b: &Breakdown, k: &Kit, key: &'static str) -> El {
    use rune::{col, el, row, text};
    let c = &k.c;
    let p = crate::theme::pal(k.dark);
    let cell = |key: &'static str, words: String, w: f32, h: f32, font: rune::TextStyle, ink: rune::Color| row().key(key).w(w).h(h).items_center().justify_end().child(text(words).font(font).color(ink).single_line());
    // A kind is a progress row (the one component every fraction is shown with): its name, its files and lines, the lines seen of the lines that count.
    let line = |label: String, t: &kinds::KindTally, row_key: String| {
        let share = if t.total == 0 { 0.0 } else { t.seen as f32 / t.total as f32 };
        let said = format!("{label}: {} files, {} added, {} removed, {} lines seen", t.files, t.additions, t.deletions, seen_text(t.seen, t.total));
        let figures = vec![
            cell("files", t.files.to_string(), FILES_W, 16.0, k.ty.small, c.text_muted),
            cell("adds", format!("+{}", t.additions), ADDS_W, 16.0, layout::ty::list_code(k), c.success.fg),
            cell("dels", format!("\u{2212}{}", t.deletions), DELS_W, 16.0, layout::ty::list_code(k), c.danger.fg),
        ];
        let progress = Progress::new(row_key, label, seen_text(t.seen, t.total), share).extra(figures).value_key("seen", Some(SEEN_W));
        progress_row::build(p, progress).py(4.0).label(said)
    };
    let head = row()
        .key(format!("{key}-head"))
        .w_full()
        .h(ROW_H)
        .gap(space::MD)
        .items_center()
        .child(el().key("kind").grow(1.0).min_w(0.0))
        .child(cell("files", "Files".to_owned(), FILES_W, ROW_H, k.ty.small, c.text_faint))
        .child(cell("adds", "Added".to_owned(), ADDS_W, ROW_H, k.ty.small, c.text_faint))
        .child(cell("dels", "Removed".to_owned(), DELS_W, ROW_H, k.ty.small, c.text_faint))
        .child(cell("seen", "Lines seen".to_owned(), SEEN_W, ROW_H, k.ty.small, c.text_faint));
    let mut grid = col().key(key).w_full().help(GRID_HELP).child(head);
    for (kind, t) in &b.rows {
        grid = grid.child(line(kind.label().to_owned(), t, format!("{key}-{}", kind.word())));
    }
    grid.child(el().key(format!("{key}-rule")).w_full().h(space::HAIR).fill(c.border_muted).a11y_hidden()).child(line("Total".to_owned(), &b.total, format!("{key}-total")))
}
