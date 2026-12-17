//! The Changes view, built on OpenCode (Rune)'s own crates: `opencode-ui` for the chrome (its palette, panel chrome, tree rows, tooltips)
//! and `opencode-code-view` for the diff.
//!
//! The model is [`ChangeView`]: the files, the rows the cursor moves over, the coverage, the notes, the threads and the keys. This module is
//! the drawing and the glue between the two:
//!
//! - [`State`] holds the code view's own state over the same files ([`DiffDocState`]) and is brought up to date by [`ChangeView::code_sync`]
//!   (the files, how many lines each separator opened, which files are folded, the layout, the lines seen, the cursor, the selection).
//! - [`diff`] draws the diff with `opencode_code_view::diff::DiffViewer` and is the host of its line notes ([`diff::Notes`]): the cards under
//!   a line (the composer, a saved note, a thread) and the gutter's `+`.
//! - [`frame`] is the card and what is under the header: Review ([`review`]: the toolbar, the filter and the tree beside the diff), the other modes'
//!   pages, or a state; [`header`] and [`menu`] the 48 pt header and its `⋯` menu; [`cards`] the three cards; [`find`] the floating find bar;
//!   [`pop`] the notes popover. The sidebar's collapse while the view is in front is `state::Rundr::rail`.
//!
//! There is no row for a hunk's header (see `rows::build_rows`): the bar of unchanged lines above a hunk says what it is in.


use crate::prelude::*;
use rundr_change::codeview::{fingerprint, loc_of, row_of};
use rundr_change::rows::Row;
use opencode_code_view::diff::{DiffDocState, Quiet, RowLoc};
use opencode_ui::palette::Pal;
use rune::Tx;
use rune_kit::diff::{DiffMode, FileDiff, LineKind, Side};
use rundr_explain::whitespace::Ws;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;


/// Where the code view's own state is kept: the diff it draws, and what it needs to know about the model's rows.
#[derive(Default)]
pub struct State {
    pub doc: DiffDocState,
    /// The whole-file buffer's document (see [`buffer`]), which buffer it holds (`Buffer::serial`) and the line to scroll to once the view is up.
    pub file: opencode_code_view::file::CodeDocState,
    pub file_serial: u64,
    pub file_reveal: Option<u32>,
    /// What the files the code view holds were when they were handed over.
    files_fp: u64,
    /// The model's `rows_rev` and the coverage's generation the code view is brought up to date with.
    pub(crate) rows_seen: u64,
    cover_seen: u64,
    /// Lines of the files by (file, number) on each side: the hunk and the line index of the model.
    pub(crate) by_new: Rc<HashMap<(usize, u32), (u32, u32)>>,
    pub(crate) by_old: Rc<HashMap<(usize, u32), (u32, u32)>>,
    /// The rows under each line of each hunk (notes, threads, the composer), by (file, hunk, line index).
    pub under: HashMap<(u32, u32, u32), Vec<Row>>,
    /// The model's rows by what they are: the row to put the cursor on for something the code view reported.
    index: HashMap<Row, usize>,
    /// The kit's diff, when the view is drawn by it (`RUNDR_DIFF=kit`, or a scene that asks: see [`crate::kit`]); `None` for a view drawn by the vendored viewer, which holds no kit state and starts no thread.
    pub kit: Option<Box<crate::kit::KitDoc>>,
}

impl State {
    /// The model's row index of `row`.
    pub fn index_of(&self, row: &Row) -> Option<&usize> {
        self.index.get(row)
    }
}

/// The palette of the Changes view: OpenCode's, for the window's appearance. One source of truth for what it draws: `opencode_ui`'s palette
/// and the kit built from it (`opencode_ui::palette::kit`), never the app's own kit for what the view puts on the screen.
pub fn pal<H: ReviewHost>(s: &H) -> &'static Pal {
    rundr_ui::theme::pal(s.dark())
}

pub trait CodeviewActs: ReviewHost {
    /// A press on a card: the cursor is on it, so the keys that mean a note or a thread (`e`, `d d`, Enter) mean this one.
    fn card_press(&mut self, at: Row, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.view_mut(&id)
            && let Some(i) = v.body.rows.iter().position(|r| *r == at)
        {
            v.move_to(i, tx);
        }
        self.change_remember(tx);
    }

    /// What `e` and `d d` do, from a card's buttons: the cursor is on the card they are on.
    fn card_note_act(&mut self, act: rundr_settings::seq::Act, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_note_act(&id, act, tx);
        self.change_remember(tx);
    }

    /// The filter field cannot say that it changed: the tree narrows when its text is not what the tree was narrowed to. True when it did.
    fn filter_sync(&mut self) -> bool {
        if crate::treeview::filter_changed(self) {
            self.change_tree_filter_edited();
            return true;
        }
        false
    }
}
impl<H: ReviewHost> CodeviewActs for H {}
pub trait CodeviewActs2: ReviewHost {
    /// The toolbar's expand-all and collapse-all pair and `z R` and `z M`: every range of unchanged lines of every file open, or folded again. A key or a
    /// press never reads anything the person did not ask for: the texts it fetches are those of files with ranges to open.
    fn fold_every_range(&mut self, expand: bool, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        let wants = if expand {
            v.expand_every()
        } else {
            v.fold_every();
            Vec::new()
        };
        v.show_cursor(tx);
        for want in wants {
            self.fetch_texts(&id, want, tx);
        }
        self.change_remember(tx);
    }
}
impl<H: ReviewHost> CodeviewActs2 for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait CodeviewExt {
    /// What the code view draws other than the lines as they are while whitespace changes are hidden: the removed half of a whitespace-only pair is no
    /// row, the added half is an unchanged line (with the removed one's old number), a blank line that was added or removed is one too, and a hunk
    /// of nothing else is one row (the model's `Row::Ws`, which says which).
    fn code_quiet(&self) -> Quiet;

    /// The index of the model's row that is `row`, ignoring which range a context line was opened from.
    fn row_at_loc(&self, loc: RowLoc) -> Option<usize>;
    /// Scrolls the code view to the model's row `at`, whichever viewer draws it (a note, a thread or the composer is drawn under its line): as little as it takes, or, with `top`, so that the row is held at the top of the view (a jump to a file).
    fn scroll_to_row(&mut self, at: usize, top: bool, tx: &mut Tx);
    /// The model's rows between the first and the last the code view has in view, as `visible` holds them.
    fn rows_in_view(&mut self, rows: std::ops::Range<usize>) -> std::ops::Range<usize>;
    /// Brings the code view's state up to date with the model. True when something it draws changed.
    fn code_sync(&mut self) -> bool;
    /// The selection of lines the model holds, as the code view's selection (a range of one side's numbers).
    fn sync_selection(&mut self) -> bool;
    /// The hunk and the line of the model that line `n` of `side` of file `f` is: the side a line is drawn on is its new one, its old one for a removed line.
    fn code_line_at(&self, f: usize, side: Side, n: u32) -> Option<(u32, u32)>;
}

impl<V: ReviewViews> CodeviewExt for Change<V> {
    /// What the code view draws other than the lines as they are while whitespace changes are hidden: the removed half of a whitespace-only pair is no
    /// row, the added half is an unchanged line (with the removed one's old number), a blank line that was added or removed is one too, and a hunk
    /// of nothing else is one row (the model's `Row::Ws`, which says which).
    fn code_quiet(&self) -> Quiet {
        let mut quiet = Quiet::default();
        if !self.body.hide_ws {
            return quiet;
        }
        let folded: HashSet<(u32, u32)> = self.body.rows.iter().filter_map(|r| if let Row::Ws { f, h } = *r { Some((f, h)) } else { None }).collect();
        for (f, file) in self.body.diff.files().iter().enumerate() {
            for (h, hunk) in file.hunks.iter().enumerate() {
                if folded.contains(&(f as u32, h as u32)) {
                    quiet.folded.insert((f, h), self.quiet_count(f, h));
                    continue;
                }
                for (i, line) in hunk.lines.iter().enumerate() {
                    match self.quiet_class(f, h, i) {
                        Ws::No => {}
                        Ws::Pair(_) if line.kind == LineKind::Removed => {
                            quiet.gone.insert((f, h, i));
                        }
                        Ws::Pair(partner) => {
                            quiet.plain.insert((f, h, i), hunk.lines.get(partner as usize).and_then(|p| p.old));
                        }
                        Ws::Blank => {
                            quiet.plain.insert((f, h, i), None);
                        }
                    }
                }
            }
        }
        quiet
    }

    /// The index of the model's row that is `row`, ignoring which range a context line was opened from.
    fn row_at_loc(&self, loc: RowLoc) -> Option<usize> {
        let row = row_of(loc)?;
        match row {
            Row::Ctx { f, old, new, .. } => self.body.rows.iter().position(|r| matches!(*r, Row::Ctx { f: rf, old: ro, new: rn, .. } if (rf, ro, rn) == (f, old, new))),
            row => self.views.review().index.get(&row).copied(),
        }
    }

    fn scroll_to_row(&mut self, at: usize, top: bool, tx: &mut Tx) {
        if self.views.review().kit.is_some() {
            return crate::kit::scroll_to(self, at, top, tx);
        }
        let Some(key) = code_key_of(self, at) else { return };
        tx.scroll_into_view(key.clone());
        if top {
            tx.scroll_key_to(key, 0.0);
        }
    }

    /// The model's rows between the first and the last the code view has in view, as `visible` holds them.
    fn rows_in_view(&mut self, rows: std::ops::Range<usize>) -> std::ops::Range<usize> {
        if self.views.review().kit.is_some() {
            return crate::kit::rows_in_view(self, rows);
        }
        let (mut first, mut last) = (None, None);
        for r in rows {
            let Some(loc) = self.views.review_mut().doc.row_loc(r) else { continue };
            let Some(i) = self.row_at_loc(loc) else { continue };
            first = Some(first.map_or(i, |f: usize| f.min(i)));
            last = Some(last.map_or(i, |l: usize| l.max(i)));
        }
        match (first, last) {
            // The notes, threads and the composer under the last line are in view with it.
            (Some(a), Some(b)) => a..(b + 1 + self.body.rows[b + 1..].iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count()),
            _ => 0..0,
        }
    }

    /// Brings the code view's state up to date with the model. True when something it draws changed.
    fn code_sync(&mut self) -> bool {
        let mut changed = false;
        let kit = crate::kit::ensure(self);
        let fp = fingerprint(self.body.diff.files());
        let files_changed = fp != self.views.review_mut().files_fp;
        // A change of files and what follows from it (the folds and the rest) build the doc's rows once, in the plan.
        let mut new_files = None;
        if files_changed {
            new_files = (!kit).then(|| self.body.diff.files().to_vec());
            self.views.review_mut().files_fp = fp;
            let (mut by_new, mut by_old) = (HashMap::new(), HashMap::new());
            for (f, file) in self.body.diff.files().iter().enumerate() {
                for (h, hunk) in file.hunks.iter().enumerate() {
                    for (i, line) in hunk.lines.iter().enumerate() {
                        let at = (h as u32, i as u32);
                        if let Some(n) = line.new {
                            by_new.insert((f, n), at);
                        }
                        if let Some(n) = line.old {
                            by_old.insert((f, n), at);
                        }
                    }
                }
            }
            self.views.review_mut().by_new = Rc::new(by_new);
            self.views.review_mut().by_old = Rc::new(by_old);
            self.views.review_mut().rows_seen = u64::MAX;
            self.views.review_mut().cover_seen = u64::MAX;
            changed = true;
        }
        if self.views.review_mut().rows_seen != self.body.rows_rev {
            self.views.review_mut().rows_seen = self.body.rows_rev;
            if !kit {
                let mode = if self.drawn_split() { DiffMode::Split } else { DiffMode::Unified };
                let files = self.body.diff.files();
                let plan = DocPlan {
                    files: new_files.take(),
                    mode,
                    wrap: self.body.wrap,
                    collapsed: (0..files.len()).map(|f| self.body.diff.collapsed(f)).collect(),
                    shown: files.iter().enumerate().map(|(f, file)| (0..=file.hunks.len()).map(|gap| self.body.reveals.get(f, gap)).collect()).collect(),
                    hidden: self.hidden_files().into_iter().map(|f| f as usize).collect(),
                    quiet: self.code_quiet(),
                    signed: self.code_signed(),
                };
                plan.apply(&mut self.views.review_mut().doc);
            }
            self.views.review_mut().index = self.body.rows.iter().enumerate().map(|(i, r)| (*r, i)).collect();
            let mut under: HashMap<(u32, u32, u32), Vec<Row>> = HashMap::new();
            let inserts = self.inserts();
            // A card hangs under its line; under a line that is not a row (the removed half of a whitespace-only pair) it hangs under the line it is drawn with.
            let at = |f: u32, h: u32, after: Option<u32>| {
                let i = after.unwrap_or(0);
                let i = if self.line_hidden(f as usize, h as usize, i as usize) { self.quiet_partner(f as usize, h as usize, i as usize).unwrap_or(i) } else { i };
                (f, h, i)
            };
            for t in &inserts.threads {
                under.entry(at(t.f, t.h, Some(t.after))).or_default().push(Row::Thread { f: t.f, h: t.h, t: t.t });
            }
            for p in &inserts.notes {
                if inserts.compose.is_some_and(|c| c.editing == Some(p.n)) {
                    continue;
                }
                under.entry(at(p.f, p.h, p.after)).or_default().push(Row::Saved { f: p.f, h: p.h, n: p.n });
            }
            if let Some(c) = inserts.compose {
                under.entry(at(c.f, c.h, c.after)).or_default().push(Row::Compose { f: c.f, h: c.h });
            }
            self.views.review_mut().under = under;
            changed = true;
        }
        if self.views.review_mut().cover_seen != self.reading.cover.generation() || files_changed {
            self.views.review_mut().cover_seen = self.reading.cover.generation();
            let mut seen: HashSet<(usize, Side, u32)> = HashSet::new();
            for (f, file) in self.body.diff.files().iter().enumerate() {
                for (h, hunk) in file.hunks.iter().enumerate() {
                    for (i, line) in hunk.lines.iter().enumerate() {
                        if line.kind == LineKind::Context || !self.line_seen(f, h, i) {
                            continue;
                        }
                        match (line.kind, line.old, line.new) {
                            (LineKind::Removed, Some(n), _) => seen.insert((f, Side::Old, n)),
                            (_, _, Some(n)) => seen.insert((f, Side::New, n)),
                            _ => false,
                        };
                    }
                }
            }
            changed |= if kit { crate::kit::set_seen(self, seen) } else { self.views.review_mut().doc.set_seen(seen) };
        }
        if kit {
            changed |= crate::kit::sync(self, files_changed);
        } else {
            let mark = self.row(self.nav.cursor).and_then(loc_of);
            changed |= self.views.review_mut().doc.set_mark(mark);
            changed |= self.sync_selection();
        }
        changed |= self.sync_buffer();
        changed
    }

    /// The selection of lines the model holds, as the code view's selection (a range of one side's numbers).
    fn sync_selection(&mut self) -> bool {
        let want = model_selection(self);
        if self.views.review_mut().doc.selection() == want {
            return false;
        }
        self.views.review_mut().doc.set_selection(want);
        true
    }

    /// The hunk and the line of the model that line `n` of `side` of file `f` is: the side a line is drawn on is its new one, its old one for a removed line.
    fn code_line_at(&self, f: usize, side: Side, n: u32) -> Option<(u32, u32)> {
        match side {
            Side::New => self.views.review().by_new.get(&(f, n)).copied(),
            Side::Old => self.views.review().by_old.get(&(f, n)).copied(),
        }
    }
}

/// The selection of lines the model holds, as the kit's range: the lines of the selection, each by the side it is drawn on.
pub(crate) fn model_selection<V: ReviewViews>(v: &Change<V>) -> Option<rune_kit::diff::LineRange> {
    v.writing.selection.and_then(|s| {
        let lines = &v.body.diff.files().get(s.f as usize)?.hunks.get(s.h as usize)?.lines;
        let (a, b) = s.range();
        let at = |i: u32| {
            let l = lines.get(i as usize)?;
            match (l.kind, l.old, l.new) {
                (LineKind::Removed, Some(n), _) => Some(rune_kit::diff::LineRef::new(Side::Old, n)),
                (_, _, Some(n)) => Some(rune_kit::diff::LineRef::new(Side::New, n)),
                _ => None,
            }
        };
        Some(rune_kit::diff::LineRange { file: s.f as usize, start: at(a)?, end: at(b)? })
    })
}

/// The vendored viewer's row the model's row `at` is drawn on, for scrolling to it: a note, a thread or the composer is drawn under its line.
fn code_key_of<V: ReviewViews>(v: &Change<V>, at: usize) -> Option<String> {
    let doc = &v.views.review().doc;
    let mut at = at;
    loop {
        let row = *v.body.rows.get(at)?;
        match row {
            Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. } if at > 0 => at -= 1,
            Row::Saved { f, h, .. } | Row::Thread { f, h, .. } | Row::Compose { f, h } => return doc.row_at(RowLoc::Line { file: f as usize, hunk: h as usize, line: 0 }).and_then(|r| doc.row_key(r)).map(str::to_owned),
            row => return loc_of(row).and_then(|loc| doc.row_at(loc)).and_then(|r| doc.row_key(r)).map(str::to_owned),
        }
    }
}

/// What the model asks of the code view's doc when its rows changed: the layout, which files are folded, how many lines each separator shows at
/// its two ends, and what the host draws other than the lines as they are.
struct DocPlan {
    /// New files for the doc, which the rest is then set over.
    files: Option<Vec<FileDiff>>,
    mode: DiffMode,
    wrap: bool,
    /// By file.
    collapsed: Vec<bool>,
    /// By file, then by gap: the lines shown under the hunk above and over the hunk below.
    shown: Vec<Vec<(u32, u32)>>,
    hidden: HashSet<usize>,
    quiet: Quiet,
    signed: HashSet<(usize, usize)>,
}

impl DocPlan {
    /// Sets all of it, building the doc's rows once however much of it differs from what the doc holds (a setter builds them on its own: a change of
    /// a large change has thousands of separators, and each of them is the whole doc).
    fn apply(self, doc: &mut DiffDocState) {
        doc.batch(|doc| {
            if let Some(files) = self.files {
                doc.set_files(files);
            }
            doc.set_mode(self.mode);
            doc.set_wrap(self.wrap);
            for (f, shown) in self.shown.into_iter().enumerate() {
                doc.set_collapsed(f, self.collapsed[f]);
                for (gap, (top, bottom)) in shown.into_iter().enumerate() {
                    doc.set_gap_shown(f, gap, top, bottom);
                }
            }
            doc.set_hidden_files(self.hidden);
            doc.set_quiet(self.quiet);
            doc.set_signed(self.signed);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::diff::parse;

    /// A patch of `files` files with `hunks` hunks of two changed lines each, far enough apart to have a separator between them.
    fn patch(files: usize, hunks: usize) -> String {
        let mut out = String::new();
        for f in 0..files {
            out += &format!("diff --git a/f{f}.rs b/f{f}.rs\nindex 1111111..2222222 100644\n--- a/f{f}.rs\n+++ b/f{f}.rs\n");
            for h in 0..hunks {
                let at = 1 + h * 100;
                out += &format!("@@ -{at},3 +{at},3 @@\n keep\n-old\n+new\n keep\n");
            }
        }
        out
    }

    fn plan(doc: &DiffDocState, open: u32) -> DocPlan {
        let files = doc.files();
        DocPlan {
            files: None,
            mode: DiffMode::Split,
            wrap: false,
            collapsed: (0..files.len()).map(|f| f % 3 == 0).collect(),
            shown: files.iter().map(|file| (0..=file.hunks.len()).map(|_| (open, open)).collect()).collect(),
            hidden: (0..files.len()).filter(|f| f % 5 == 0).collect(),
            quiet: Quiet::default(),
            signed: (0..files.len()).map(|f| (f, 0)).collect(),
        }
    }

    #[test]
    fn a_change_of_every_file_and_range_builds_the_rows_once() {
        let files = parse(&patch(120, 4));
        let mut doc = DiffDocState::new(files);
        let ranges: usize = doc.files().iter().map(|f| f.hunks.len() + 1).sum();
        assert_eq!(ranges, 600);
        let before = doc.rebuilds();
        plan(&doc, 7).apply(&mut doc);
        assert_eq!(doc.rebuilds() - before, 1, "one build for the mode, the folds, the hidden files and the signatures");
        let before = doc.rebuilds();
        let mut again = plan(&doc, 2);
        again.files = Some(doc.files().to_vec());
        again.apply(&mut doc);
        assert_eq!(doc.rebuilds() - before, 1, "new files and the folds over them build once too");
        assert_eq!(doc.gap_shown(1, 2), Some((2, 2)));
        plan(&doc, 7).apply(&mut doc);
        assert_eq!(doc.gap_shown(1, 2), Some((7, 7)), "the folds were set");
        assert!(doc.file_row(0).is_none() && doc.file_row(1).is_some(), "the rows are those of the new plan: file 0 is hidden");
        assert_eq!(doc.mode(), DiffMode::Split);
        // The same again changes nothing and builds nothing.
        let before = doc.rebuilds();
        plan(&doc, 7).apply(&mut doc);
        assert_eq!(doc.rebuilds(), before);
    }
}
