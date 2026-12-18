//! The Changes view, built on OpenCode (Rune)'s own crates: `opencode-ui` for the chrome (its palette, panel chrome, tree rows, tooltips)
//! and `opencode-code-view` for the diff.
//!
//! The model is [`ChangeView`]: the files, the rows the cursor moves over, the coverage, the notes, the threads and the keys. This module is
//! the drawing and the glue between the two:
//!
//! - [`State`] holds the view's own state over the same files (the kit's diff, [`crate::kit::KitDoc`]) and is brought up to date by [`ChangeView::code_sync`]
//!   (the files, how many lines each separator opened, which files are folded, the layout, the lines seen, the cursor, the selection).
//! - [`diff`] draws the diff with `rune_kit::diff::DiffView` (the adapter is [`crate::kit`]) and keeps the file header: the cards under
//!   a line (the composer, a saved note, a thread) and the gutter's `+` are [`crate::kit`]'s.
//! - [`frame`] is the card and what is under the header: Review ([`review`]: the toolbar, the filter and the tree beside the diff), the other modes'
//!   pages, or a state; [`header`] and [`menu`] the 48 pt header and its `⋯` menu; [`cards`] the three cards; [`find`] the floating find bar;
//!   [`pop`] the notes popover. The sidebar's collapse while the view is in front is `state::Rundr::rail`.
//!
//! There is no row for a hunk's header (see `rows::build_rows`): the bar of unchanged lines above a hunk says what it is in.


use crate::prelude::*;
use rundr_change::codeview::fingerprint;
use rundr_change::rows::Row;
use opencode_ui::palette::Pal;
use rune::Tx;
use rune_kit::diff::{LineKind, Side};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;


/// Where the view's own state is kept: the kit's diff, and what it needs to know about the model's rows.
#[derive(Default)]
pub struct State {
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
    /// The kit's diff: what the adapter keeps beside the model's own `DiffState` (see [`crate::kit`]).
    pub kit: crate::kit::KitDoc,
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
    /// Scrolls the code view to the model's row `at`: as little as it takes, or, with `top`, so that the row is held at the top of the view (a jump to a file).
    fn scroll_to_row(&mut self, at: usize, top: bool, tx: &mut Tx);
    /// The model's rows between the first and the last the code view has in view, as `visible` holds them.
    fn rows_in_view(&mut self, rows: std::ops::Range<usize>) -> std::ops::Range<usize>;
    /// Brings the code view's state up to date with the model. True when something it draws changed.
    fn code_sync(&mut self) -> bool;
    /// The hunk and the line of the model that line `n` of `side` of file `f` is: the side a line is drawn on is its new one, its old one for a removed line.
    fn code_line_at(&self, f: usize, side: Side, n: u32) -> Option<(u32, u32)>;
}

impl<V: ReviewViews> CodeviewExt for Change<V> {
    fn scroll_to_row(&mut self, at: usize, top: bool, tx: &mut Tx) {
        crate::kit::scroll_to(self, at, top, tx)
    }

    fn rows_in_view(&mut self, rows: std::ops::Range<usize>) -> std::ops::Range<usize> {
        crate::kit::rows_in_view(self, rows)
    }

    fn code_sync(&mut self) -> bool {
        sync(self)
    }

    fn code_line_at(&self, f: usize, side: Side, n: u32) -> Option<(u32, u32)> {
        match side {
            Side::New => self.views.review().by_new.get(&(f, n)).copied(),
            Side::Old => self.views.review().by_old.get(&(f, n)).copied(),
        }
    }
}

/// [`CodeviewExt::code_sync`]: the poll that tells the kit's diff what the model changed.
fn sync<V: ReviewViews>(v: &mut Change<V>) -> bool {
    let mut changed = false;
    let fp = fingerprint(v.body.diff.files());
    let files_changed = fp != v.views.review_mut().files_fp;
    if files_changed {
        v.views.review_mut().files_fp = fp;
        let (mut by_new, mut by_old) = (HashMap::new(), HashMap::new());
        for (f, file) in v.body.diff.files().iter().enumerate() {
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
        v.views.review_mut().by_new = Rc::new(by_new);
        v.views.review_mut().by_old = Rc::new(by_old);
        v.views.review_mut().rows_seen = u64::MAX;
        v.views.review_mut().cover_seen = u64::MAX;
        changed = true;
    }
    if v.views.review_mut().rows_seen != v.body.rows_rev {
        v.views.review_mut().rows_seen = v.body.rows_rev;
        v.views.review_mut().index = v.body.rows.iter().enumerate().map(|(i, r)| (*r, i)).collect();
        let mut under: HashMap<(u32, u32, u32), Vec<Row>> = HashMap::new();
        let inserts = v.inserts();
        // A card hangs under its line; under a line that is not a row (the removed half of a whitespace-only pair) it hangs under the line it is drawn with.
        let at = |f: u32, h: u32, after: Option<u32>| {
            let i = after.unwrap_or(0);
            let i = if v.line_hidden(f as usize, h as usize, i as usize) { v.quiet_partner(f as usize, h as usize, i as usize).unwrap_or(i) } else { i };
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
        v.views.review_mut().under = under;
        changed = true;
    }
    if v.views.review_mut().cover_seen != v.reading.cover.generation() || files_changed {
        v.views.review_mut().cover_seen = v.reading.cover.generation();
        let mut seen: HashSet<(usize, Side, u32)> = HashSet::new();
        for (f, file) in v.body.diff.files().iter().enumerate() {
            for (h, hunk) in file.hunks.iter().enumerate() {
                for (i, line) in hunk.lines.iter().enumerate() {
                    if line.kind == LineKind::Context || !v.line_seen(f, h, i) {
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
        changed |= crate::kit::set_seen(v, seen);
    }
    changed |= crate::kit::sync(v, files_changed);
    changed |= v.sync_buffer();
    changed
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
