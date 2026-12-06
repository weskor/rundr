//! Virtualized diff component [`DiffViewer`], shared by the Review panel and inline tool diffs.

use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

use rune::{Color, El, GrowthSpec, ScrollSpec, Tx, col, el, memo, row};
use rune_kit::ScrollBar;
use rune_kit::diff::{DiffMode, FileStatus, LineKind, LineRef, Side};
use opencode_ui::palette::Pal;

use super::state::{DiffDocState, DiffRow};
use crate::notes::LineNotes;
use crate::fold::Reveal;
use crate::{CodeLook, DiffTints, EDGE_FADE, LINE_H};

pub(super) type Get<S> = Rc<dyn Fn(&S) -> &DiffDocState>;
pub(super) type GetMut<S> = Rc<dyn Fn(&mut S) -> &mut DiffDocState>;
pub(super) type HeaderBuilder = Rc<dyn Fn(&Pal, &str, FileStatus, usize, usize) -> El>;

#[allow(clippy::type_complexity)]
pub struct DiffViewer<S> {
    pub(super) key: String,
    pub(super) get: Get<S>,
    pub(super) get_mut: GetMut<S>,
    pub(super) sticky_headers: bool,
    pub(super) whole: bool,
    pub(super) on_visible_file: Option<Rc<dyn Fn(&mut S, usize)>>,
    pub(super) on_fetch_text: Option<Rc<dyn Fn(&mut S, usize)>>,
    pub(super) header_actions: Option<Rc<dyn Fn(&S, usize) -> El>>,
    pub(super) file_header: Option<HeaderBuilder>,
    pub(super) notes: Option<Rc<dyn LineNotes<S>>>,
    /// rundr's patch: a file header drawn from the host's state: the file's index and whether it is the sticky copy.
    pub(super) header_for: Option<Rc<dyn Fn(&S, &Pal, usize, bool) -> El>>,
    /// rundr's patch: a press on a file's header, in place of folding the file here.
    pub(super) on_file_press: Option<Rc<dyn Fn(&mut S, usize, &mut Tx)>>,
    /// rundr's patch: the words after a separator's "N unchanged lines" (what the hunk below it is in).
    pub(super) gap_hint: Option<Rc<dyn Fn(&S, usize, usize) -> Option<String>>>,
    /// rundr's patch: a press on a separator: the host opens the lines and tells the view (`DiffDocState::set_gap_shown`).
    pub(super) on_gap: Option<Rc<dyn Fn(&mut S, usize, usize, Reveal, &mut Tx)>>,
    /// rundr's patch: a press on the row of a hunk the host hides (file, hunk).
    pub(super) on_fold: Option<Rc<dyn Fn(&mut S, usize, usize, &mut Tx)>>,
    /// rundr's patch: the host's words for a file with no lines (file).
    pub(super) note_for: Option<Rc<dyn Fn(&S, usize) -> Option<String>>>,
    /// rundr's patch: the rows in view changed; true when the host changed anything that is drawn.
    pub(super) on_rows: Option<Rc<dyn Fn(&mut S, Range<usize>) -> bool>>,
}

impl<S: 'static> DiffViewer<S> {
    pub fn new(
        key: impl Into<String>,
        get: impl Fn(&S) -> &DiffDocState + 'static,
        get_mut: impl Fn(&mut S) -> &mut DiffDocState + 'static,
    ) -> Self {
        Self::from_parts(key.into(), Rc::new(get), Rc::new(get_mut))
    }

    fn from_parts(key: String, get: Get<S>, get_mut: GetMut<S>) -> Self {
        Self {
            key,
            get,
            get_mut,
            sticky_headers: true,
            whole: false,
            on_visible_file: None,
            on_fetch_text: None,
            header_actions: None,
            file_header: None,
            notes: None,
            header_for: None,
            on_file_press: None,
            gap_hint: None,
            on_gap: None,
            on_fold: None,
            note_for: None,
            on_rows: None,
        }
    }

    /// Line comments on the diff's files (`enableLineSelection`, `enableGutterUtility`,
    /// annotations).
    pub fn notes(mut self, notes: Rc<dyn LineNotes<S>>) -> Self {
        self.notes = Some(notes);
        self
    }

    pub fn sticky_headers(mut self, enabled: bool) -> Self {
        self.sticky_headers = enabled;
        self
    }

    /// Every row built at its own height, the diff as tall as they come and not scrolling
    /// itself: a wrapping diff shown whole inside another scroll.
    pub fn whole(mut self, whole: bool) -> Self {
        self.whole = whole;
        self
    }

    pub fn on_visible_file(mut self, f: impl Fn(&mut S, usize) + 'static) -> Self {
        self.on_visible_file = Some(Rc::new(f));
        self
    }

    /// Called with a file whose whole text a fold waits for (`FoldEffect::FetchText`); the app
    /// loads it into `DiffDocState::attach_file_text`, or `text_failed`.
    pub fn on_fetch_text(mut self, f: impl Fn(&mut S, usize) + 'static) -> Self {
        self.on_fetch_text = Some(Rc::new(f));
        self
    }

    pub fn header_actions(mut self, f: impl Fn(&S, usize) -> El + 'static) -> Self {
        self.header_actions = Some(Rc::new(f));
        self
    }

    /// Overrides the per-file header chrome (`default_file_header` is used when not set).
    pub fn file_header(mut self, f: impl Fn(&Pal, &str, FileStatus, usize, usize) -> El + 'static) -> Self {
        self.file_header = Some(Rc::new(f));
        self
    }

    /// rundr's patch: draws a file's header from the host's state (`header_actions` still ends it).
    pub fn header_for(mut self, f: impl Fn(&S, &Pal, usize, bool) -> El + 'static) -> Self {
        self.header_for = Some(Rc::new(f));
        self
    }

    /// rundr's patch: a press on a file's header goes to the host.
    pub fn on_file_press(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_file_press = Some(Rc::new(f));
        self
    }

    /// rundr's patch: the words that follow a separator's count: what the hunk under it is in.
    pub fn gap_hint(mut self, f: impl Fn(&S, usize, usize) -> Option<String> + 'static) -> Self {
        self.gap_hint = Some(Rc::new(f));
        self
    }

    /// rundr's patch: a press on a separator goes to the host, which opens the lines.
    pub fn on_gap(mut self, f: impl Fn(&mut S, usize, usize, Reveal, &mut Tx) + 'static) -> Self {
        self.on_gap = Some(Rc::new(f));
        self
    }

    /// rundr's patch: told the rows in view each time they change.
    pub fn on_rows(mut self, f: impl Fn(&mut S, Range<usize>) -> bool + 'static) -> Self {
        self.on_rows = Some(Rc::new(f));
        self
    }

    /// rundr's patch: a press on the row that stands for a hunk of changes the host hides (`DiffDocState::set_quiet`): the host shows the hunk.
    pub fn on_fold(mut self, f: impl Fn(&mut S, usize, usize, &mut Tx) + 'static) -> Self {
        self.on_fold = Some(Rc::new(f));
        self
    }

    /// rundr's patch: why a file has no lines to show, in the host's words (a file too large to read): in place of the viewer's own.
    pub fn note_for(mut self, f: impl Fn(&S, usize) -> Option<String> + 'static) -> Self {
        self.note_for = Some(Rc::new(f));
        self
    }

    pub fn build(self, s: &S, p: &Pal) -> El {
        let st = (self.get)(s);
        // Desktop draws a diff's rows on `background-stronger` (session-ui's `--diffs-bg`), the
        // panel's own background showing past the last of them.
        let look = CodeLook::new(p);
        let wrap = st.wraps();
        let root_key = self.key.clone();
        let scroll_path = format!("{root_key}/scroll-scroll-area/scroll");
        if !wrap && let Some(r) = rune::memo::layout(&scroll_path) {
            st.set_viewport(r);
        }
        let sticky_on = self.sticky_headers;
        let whole = self.whole && wrap;
        let inner = Rc::new(Inner { look, pal: *p, d: self });
        let count = st.rows.len();
        let list = col().key("rows").w_full().selection_group(true).role("list").label_static(opencode_i18n::t!("rune.diff.label"));
        let list = if let Some(notes) = inner.d.notes.clone() {
            let get = inner.d.get.clone();
            crate::notes::observe(list, root_key.clone(), notes, move |s, f| Some(get(s).files().get(f)?.path()))
        } else {
            list
        };
        if whole {
            let root = col().key(root_key).w_full().fill(p.bg_base).child(list.children((0..count).map(|i| inner.row(s, i))));
            return match inner.d.notes.clone() {
                Some(notes) => root.on_pointer_move_local(move |s: &mut S, _, tx: &mut Tx| notes.pointer_moved(s, tx)),
                None => root,
            };
        }
        let bar = crate::scroll_bar(p);
        let mut list = list.growth(GrowthSpec::default()).pr(crate::scroll_gutter(&bar, &scroll_path, &format!("{scroll_path}/rows")));
        if !wrap {
            list = list.min_w(content_width(&inner.look, st).max(st.view_width()));
        }
        let build_inner = inner.clone();
        let vis_mut = inner.d.get_mut.clone();
        let on_file = inner.d.on_visible_file.clone();
        let on_rows = inner.d.on_rows.clone();
        let list = list
            .virtual_rows(count, LINE_H, row_keys(inner.d.get.clone()), move |s: &S, i| {
                build_inner.row(s, i)
            })
            .virtual_rows_version(st.keys_rev)
            .on_visible_rows(move |s: &mut S, rows| {
                let (reported, sticky_changed) = vis_mut(s).set_visible_rows(rows.clone());
                let mut changed = sticky_changed;
                if let Some(cb) = &on_rows {
                    changed |= cb(s, rows);
                }
                if let (Some(f), Some(cb)) = (reported, &on_file) {
                    cb(s, f);
                    return true;
                }
                changed
            });
        let mut root = wrap_diff_scroll(root_key, wrap, p, bar, list);
        if let Some(notes) = inner.d.notes.clone() {
            root = root.on_pointer_move_local(move |s: &mut S, _, tx: &mut Tx| notes.pointer_moved(s, tx));
        }
        if sticky_on && let Some(f) = st.sticky() {
            root = root.child(
                inner
                    .file_header(s, st, f, true)
                    .key("sticky")
                    .pin(Some(0.0), Some(0.0), Some(0.0), None),
            );
        }
        root
    }
}

fn row_keys<S: 'static>(get: Get<S>) -> impl for<'a> Fn(&'a S, usize) -> Cow<'a, str> + 'static {
    move |s, i| Cow::Borrowed(get(s).keys[i].as_str())
}

#[derive(Clone, Copy)]
pub(super) struct CellData<'a> {
    pub(super) kind: LineKind,
    pub(super) old: Option<u32>,
    pub(super) new: Option<u32>,
    pub(super) text: &'a str,
    pub(super) changes: &'a [Range<usize>],
    pub(super) no_newline: bool,
}

impl CellData<'_> {
    pub(super) fn source(&self) -> (Side, u32) {
        match (self.kind, self.old, self.new) {
            (LineKind::Removed, Some(n), _) => (Side::Old, n),
            (_, _, Some(n)) => (Side::New, n),
            (_, Some(n), None) => (Side::Old, n),
            _ => (Side::New, 1),
        }
    }
}

pub(super) struct Inner<S> {
    pub(super) look: CodeLook,
    pub(super) pal: Pal,
    pub(super) d: DiffViewer<S>,
}

pub(super) fn tints(look: &CodeLook, kind: LineKind) -> Option<&DiffTints> {
    match kind {
        LineKind::Added => Some(&look.add),
        LineKind::Removed => Some(&look.del),
        LineKind::Context => None,
    }
}

/// rundr's patch: what a row is washed with besides its own tint: the accent a little for a line a note is on, more for a line in the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wash {
    No,
    Noted,
    Picked,
}

/// A row's fill, its number cell's too: Pierre draws the cell in the line's colour. A wash goes over the line's own tint, never in place of it.
fn fill(look: &CodeLook, kind: LineKind, wash: Wash) -> Color {
    let washes = match wash {
        Wash::No => None,
        Wash::Noted => Some(&look.noted),
        Wash::Picked => Some(&look.picked),
    };
    match (washes, kind) {
        (Some(w), LineKind::Added) => w.add,
        (Some(w), LineKind::Removed) => w.del,
        (Some(w), LineKind::Context) => w.context,
        (None, _) => tints(look, kind).map_or(look.bg, |t| t.line),
    }
}

/// One unwrapped line's width: its number cell, the slot for the `+`, then its code 1ch in from each side.
fn content_width(look: &CodeLook, st: &DiffDocState) -> f32 {
    let digits = (0..st.files().len()).map(|f| st.digits(f)).max().unwrap_or(3);
    look.number_w(digits) + PLUS_SLOT + (st.columns() + 2) as f32 * look.adv
}

pub(super) fn view_w(st: &DiffDocState) -> Option<f32> {
    let w = st.view_width();
    (w > 0.0 && !st.wraps()).then_some(w)
}

/// rundr's patch: the slot between a line's number cell and its code that the gutter's `+` lives in (the box of the `+` is the row's 24 pt, `notes::plus_button`). Every line reserves it, shown
/// or not, so no character of code is ever covered or moved by the `+`: a hidden `-` or `!` is a wrong reading in a review tool.
pub(super) const PLUS_SLOT: f32 = 24.0;

/// Pierre's gutter (one number column, in unified mode as in each half of a split row) and, rundr's patch, the slot of the `+`: where the code starts.
pub(super) fn gutter_w(look: &CodeLook, st: &DiffDocState, f: usize) -> f32 {
    look.number_w(st.digits(f)) + PLUS_SLOT
}

fn plus_slot() -> El {
    el().key("plus-slot").w(PLUS_SLOT).self_stretch().inert().a11y_hidden()
}

fn wrap_diff_scroll(root_key: String, wrap: bool, p: &Pal, bar: rune_kit::ScrollBarStyle, list: El) -> El {
    let scroll = col()
        .key("scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false });
    let scroll = if wrap { scroll } else { scroll.scroll_xy().scroll_edge_fade(EDGE_FADE) }.child(list).scroll_bar_styled(bar);
    col()
        .key(root_key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(p.bg_base)
        .child(scroll)
}

fn cells(st: &DiffDocState, r: DiffRow) -> (Option<CellData<'_>>, Option<CellData<'_>>) {
    let of = |f: u32, h: u32, i: u32| {
        let l = &st.files()[f as usize].hunks[h as usize].lines[i as usize];
        // rundr's patch: a change the host hides is drawn as an unchanged line, with the old number it is given (a whitespace-only change
        // is drawn once, the added line with the removed line's number).
        if let Some(old) = st.host.quiet.plain.get(&(f as usize, h as usize, i as usize)) {
            return CellData { kind: LineKind::Context, old: old.or(l.old), new: l.new, text: &l.text, changes: &[], no_newline: l.no_newline };
        }
        CellData {
            kind: l.kind,
            old: l.old,
            new: l.new,
            text: &l.text,
            changes: &l.changes,
            no_newline: l.no_newline,
        }
    };
    match r {
        DiffRow::Ctx { f, old, new } => {
            let txt = st
                .side_line(f as usize, Side::New, new)
                .or_else(|| st.side_line(f as usize, Side::Old, old))
                .unwrap_or("");
            let c = CellData {
                kind: LineKind::Context,
                old: Some(old),
                new: Some(new),
                text: txt,
                changes: &[],
                no_newline: false,
            };
            (Some(c), None)
        }
        DiffRow::Line { f, h, i } => (Some(of(f, h, i)), None),
        DiffRow::Pair { f, h, del, add } => (Some(of(f, h, del)), Some(of(f, h, add))),
        _ => (None, None),
    }
}

fn row_content_hash(st: &DiffDocState, r: DiffRow) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    let f = r.file();
    (st.files()[f].path(), st.digits(f), st.mode(), st.wraps(), st.single_column(f)).hash(&mut h);
    let (a, b) = cells(st, r);
    for c in [a, b] {
        match c {
            None => 0u8.hash(&mut h),
            Some(c) => {
                let (src_side, n) = c.source();
                let text = if c.kind == LineKind::Context && st.mode() == DiffMode::Split {
                    st.side_line(f, src_side, n).unwrap_or(c.text)
                } else {
                    c.text
                };
                (
                    1u8,
                    c.kind,
                    c.old,
                    c.new,
                    text,
                    c.no_newline,
                    c.changes,
                    st.highlight_hash(f, src_side, n),
                    st.find_line(f, src_side, n),
                )
                    .hash(&mut h);
            }
        }
    }
    h.finish()
}

fn line_stop_meta(st: &DiffDocState, i: usize) -> (String, Option<(Side, u32)>) {
    let r = st.rows[i];
    let (a, b) = cells(st, r);
    let said = |c: &CellData<'_>| {
        let code = c.text.trim();
        match (c.kind, c.old, c.new) {
            (LineKind::Added, _, Some(n)) => opencode_i18n::t!("rune.a11y.diff.added", line = n, code = code),
            (LineKind::Removed, Some(n), _) => opencode_i18n::t!("rune.a11y.diff.removed", line = n, code = code),
            (_, _, n) => opencode_i18n::t!("rune.a11y.diff.line", line = n.or(c.old).unwrap_or(0), code = code),
        }
    };
    let label = [a.as_ref().map(said), b.as_ref().map(said)].into_iter().flatten().collect::<Vec<_>>().join("; ");
    // The line a comment goes on: the new side's, else the old one's.
    let at = b.or(a).and_then(|c| if c.kind == LineKind::Removed { c.old.map(|n| (Side::Old, n)) } else { c.new.map(|n| (Side::New, n)) });
    (label, at)
}

fn annotation_wrap(pal: &Pal, st: &DiffDocState, f: usize, gutter: f32, line: El, old: Vec<El>, new: Vec<El>) -> El {
    let annotation = match (st.mode(), st.single_column(f)) {
        (DiffMode::Split, None) => {
            let half = |k: &str, items: Vec<El>| {
                row()
                    .key(k.to_owned())
                    .w_frac(0.5)
                    .min_w(0.0)
                    .items_stretch()
                    .child(el().key("buffer").w(gutter))
                    .child(crate::notes::annotation_slots(items))
            };
            crate::notes::annotation_frame(pal, view_w(st), row().key("content").items_stretch().child(half("old", old)).child(half("new", new)))
        }
        _ => crate::notes::annotation_row(pal, gutter, view_w(st), old.into_iter().chain(new).collect()),
    };
    col().w_full().child(line.key("line")).child(annotation)
}

impl<S: 'static> Inner<S> {
    fn row(&self, s: &S, i: usize) -> El {
        let st = (self.d.get)(s);
        let r = st.rows[i];
        let key = st.keys[i].as_str();
        match r {
            DiffRow::File(f) if self.d.header_actions.is_none() && self.d.header_for.is_none() => {
                let fu = f as usize;
                let file = &st.files()[fu];
                memo(
                    key,
                    (
                        self.look.version,
                        file.path(),
                        file.status,
                        file.additions(),
                        file.deletions(),
                        st.collapsed(fu),
                        view_w(st).map(f32::to_bits),
                    ),
                    || self.file_header(s, st, fu, false),
                )
            }
            DiffRow::File(f) => self.file_header(s, st, f as usize, false),
            DiffRow::Note(f) => {
                let fu = f as usize;
                let file = &st.files()[fu];
                // rundr's patch: the host may say why a file has no lines (it was too large to read), in place of the viewer's own words.
                let said = self.d.note_for.as_ref().and_then(|n| n(s, fu));
                memo(
                    key,
                    (
                        self.look.version,
                        file.path(),
                        st.digits(fu),
                        file.binary,
                        file.status,
                        &file.old_mode,
                        &file.new_mode,
                        view_w(st).map(f32::to_bits),
                        said.clone(),
                    ),
                    || super::chrome::note_row(&self.look, st, fu, said.as_deref()),
                )
            }
            DiffRow::Gap { f, gap } => {
                let (fu, gu) = (f as usize, gap as usize);
                // rundr's patch: the words after the count, whether the host's cursor is on the separator, and who opens it.
                let hint = self.d.gap_hint.as_ref().and_then(|h| h(s, fu, gu));
                let marked = st.marked(i);
                memo(
                    key,
                    (
                        self.look.version,
                        st.files()[fu].path(),
                        st.digits(fu),
                        st.hidden(fu, gu),
                        gu == 0,
                        gu == st.files()[fu].hunks.len(),
                        st.has_full_text(fu) || self.d.on_fetch_text.is_some() || self.d.on_gap.is_some(),
                        view_w(st).map(f32::to_bits),
                        (hint.clone(), marked),
                    ),
                    || self.gap_row(st, fu, gu, hint.as_deref(), marked),
                )
            }
            // rundr's patch: the row of a hunk the host hides (one 24 pt row in the separator's look, pressed to show the hunk).
            DiffRow::Fold { f, h } => {
                let (fu, hu) = (f as usize, h as usize);
                let n = st.host.quiet.folded.get(&(fu, hu)).copied().unwrap_or(0);
                let marked = st.marked(i);
                memo(
                    key,
                    (self.look.version, st.files()[fu].path(), st.digits(fu), n, self.d.on_fold.is_some(), view_w(st).map(f32::to_bits), marked),
                    || self.fold_row(st, fu, hu, n, marked),
                )
            }
            // rundr's patch: where a hunk has no separator above it (the top of its file), its signature on a row of its own.
            DiffRow::Label { f, gap } => {
                let (fu, gu) = (f as usize, gap as usize);
                let hint = self.d.gap_hint.as_ref().and_then(|h| h(s, fu, gu)).unwrap_or_default();
                memo(key, (self.look.version, st.files()[fu].path(), st.digits(fu), hint.clone(), view_w(st).map(f32::to_bits)), || self.label_row(st, fu, &hint))
            }
            _ => {
                let notes = self.d.notes.as_ref().map(|n| {
                    let path = st.files()[r.file()].path();
                    let lines = [Side::Old, Side::New].map(|side| st.row_line(r, side).map(|n| (side, n)));
                    let commented = lines.map(|l| l.is_some_and(|(side, line)| n.commented(s, path, side, line)));
                    (n.version(s, path), commented)
                });
                let quiet = self.d.notes.as_ref().is_some_and(|n| n.plus_quiet(s));
                let version = (
                    self.look.version,
                    row_content_hash(st, r),
                    st.row_selected(i),
                    [Side::Old, Side::New].map(|side| st.row_line(r, side).is_some_and(|n| st.is_seen(r.file(), side, n))),
                    st.copy_side(),
                    st.selection().map(|sel| sel.start.side),
                    notes,
                    quiet,
                    view_w(st).map(f32::to_bits),
                );
                let commented = notes.map_or([false; 2], |(_, c)| c);
                let get_mut = self.d.get_mut.clone();
                let cursor = st.cursor_row() == Some(i);
                let height_key = key.to_owned();
                memo(key, (version, cursor, st.marked(i)), || {
                    let line = self.line_row(st, i, commented, quiet);
                    let row = self.line_stop(st, i, cursor, self.with_annotations(s, st, i, line));
                    crate::report_height(row, move |s: &mut S, h| get_mut(s).heights.record(&height_key, h))
                })
            }
        }
    }

    /// Line row `i` as the keyboard and a screen reader meet it: one Tab stop for the whole diff
    /// (the cursor's line; the rest are reached by Up and Down, `DiffDocState::line_key`), named
    /// by what it is and says (added, removed, or a line of context, its number and its code), and
    /// Return or C opens a comment on it, as the `+` beside it does under the pointer. No ring in
    /// the viewer (`packages/session-ui/src/components/file.css`): the keyboard's line shows as
    /// the pointer's does, by its fill.
    fn line_stop(&self, st: &DiffDocState, i: usize, cursor: bool, el: El) -> El {
        let f = st.rows[i].file();
        let (label, at) = line_stop_meta(st, i);
        let get_mut = self.d.get_mut.clone();
        let notes = self.d.notes.clone();
        let path = st.files()[f].path().to_owned();
        // Diff viewer takes focus on click for keyboard scroll/commenting and draws no ring,
        // without being a Tab stop (`packages/session-ui/src/components/file.tsx:904`, `opencode#65785`).
        let _ = cursor;
        el.focusable(true)
            .tab_index(-1)
            .focus_fill(self.look.hover)
            .no_focus_ring()
            .role("listitem")
            .label(label)
            .on_key(move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
                let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
                let comment = plain && (ev.key == rune::Key::Enter || matches!(&ev.key, rune::Key::Text(t) if t.eq_ignore_ascii_case("c")));
                if comment && let (Some(notes), Some((side, n))) = (&notes, at) {
                    notes.plus(s, &path, Some(side), n, tx);
                    return true;
                }
                let st = get_mut(s);
                // As in the file viewer: a line focused by a press becomes the cursor's line before
                // Tab leaves it, so Tab goes from this line, not from the old cursor line.
                if ev.key == rune::Key::Tab && st.cursor != Some(i as u32) {
                    st.cursor = Some(i as u32);
                    tx.send_key(ev.clone());
                    return true;
                }
                st.line_key(ev, tx)
            })
    }

    /// Row `i` with the annotations under its lines: one row across, or in a split diff a half
    /// under each side, the side without any empty (Pierre's annotation row and its buffer).
    fn with_annotations(&self, s: &S, st: &DiffDocState, i: usize, line: El) -> El {
        let Some(notes) = &self.d.notes else { return line };
        let r = st.rows[i];
        let f = r.file();
        let path = st.files()[f].path();
        let items = |side: Side| st.row_line(r, side).map_or_else(Vec::new, |n| notes.annotations(s, &self.pal, path, side, n));
        let (old, new) = (items(Side::Old), items(Side::New));
        if old.is_empty() && new.is_empty() {
            return line;
        }
        annotation_wrap(&self.pal, st, f, gutter_w(&self.look, st, f), line, old, new)
    }

    fn line_row(&self, st: &DiffDocState, i: usize, commented: [bool; 2], quiet: bool) -> El {
        let r = st.rows[i];
        let f = r.file();
        let (a, b) = cells(st, r);
        let Some(a) = a else { return col() };
        // rundr's patch: a commented line keeps its own tint under a wash of the accent (both halves of its row in a split diff), a selected one
        // under a stronger one (markCommentedDiffLines, session-ui pierre/commented-lines.ts, which paints the selection's colour over it instead).
        let wash = if st.row_selected(i) {
            Wash::Picked
        } else if commented.contains(&true) {
            Wash::Noted
        } else {
            Wash::No
        };
        let line = match st.mode() {
            DiffMode::Unified => self.unified_line(st, i, f, a, wash, quiet),
            DiffMode::Split => {
                let (old, new) = match (b, a.kind) {
                    (Some(b), _) => (Some(a), Some(b)),
                    (None, LineKind::Removed) => (Some(a), None),
                    (None, LineKind::Added) => (None, Some(a)),
                    (None, LineKind::Context) => (Some(a), Some(a)),
                };
                self.split_line(st, i, f, old, new, wash, quiet)
            }
        };
        // rundr's patch: the host's cursor: the hover fill over the row and a bar on its left edge in the accent.
        if st.marked(i) { line.child(cursor_mark(&self.pal)) } else { line }
    }

    /// A unified row: Pierre's one number column, a removed line's old number and any other's
    /// new one, then the code.
    fn unified_line(&self, st: &DiffDocState, i: usize, f: usize, c: CellData<'_>, wash: Wash, quiet: bool) -> El {
        let digits = st.digits(f);
        let copy = match c.kind {
            LineKind::Context => true,
            LineKind::Added => st.copy_side() == Side::New,
            LineKind::Removed => st.copy_side() == Side::Old,
        };
        // (A removed line the host draws as an unchanged one has no new number: it keeps its old.)
        let (side, n) = if c.kind == LineKind::Removed || c.new.is_none() { (Side::Old, c.old) } else { (Side::New, c.new) };
        let mut gutter = row()
            .key("gutter")
            .self_stretch()
            .items_stretch()
            // rundr's patch: a number cell has its row's number in its key (`nn-12`), so a pose can press and drag on the numbers.
            .child(self.number_cell(st, i, f, n, side, c.kind, wash == Wash::Picked, digits).key(format!("nn-{i}")))
            .child(plus_slot());
        // Unwrapped, the numbers hold to the left edge over the code scrolling under them.
        if !st.wraps() {
            gutter = gutter.fill(fill(&self.look, c.kind, wash)).sticky_left(0.0);
        }
        let line = row()
            .w_full()
            .min_h(LINE_H)
            .items_start()
            .fill(fill(&self.look, c.kind, wash))
            .role("listitem")
            .child(gutter)
            .child(self.code_cell(st, f, &c, copy, side, n.map(|n| LineRef::new(side, n))).key("code"));
        // rundr's patch: a line under the pointer washes its number cell (`number_cell_base`) and shows the gutter's `+`; its code takes no wash, so reading is untouched.
        self.plus(st, i, f, n, side, quiet, line)
    }

    #[allow(clippy::too_many_arguments)]
    fn split_line<'a>(
        &self,
        st: &'a DiffDocState,
        i: usize,
        f: usize,
        old: Option<CellData<'a>>,
        new: Option<CellData<'a>>,
        wash: Wash,
        quiet: bool,
    ) -> El {
        let digits = st.digits(f);
        let single = st.single_column(f);
        let half = |side: Side, c: Option<CellData<'a>>| -> El {
            let l = &self.look;
            let k = if side == Side::Old { "old" } else { "new" };
            let mut h = row()
                .key(k)
                .w_frac(if single.is_some() { 1.0 } else { 0.5 })
                .min_w(0.0)
                .min_h(LINE_H)
                .items_start()
                .self_stretch();
            // Session-ui's `--diffs-bg-context-gutter` where a side has no line
            // (`[data-content-buffer]`, `index.ts:175-178`).
            let Some(mut cell) = c else {
                return h.fill(l.empty_bg);
            };
            let kind = cell.kind;
            // Pierre selects rows: both sides of a split row light (`[data-selected-line]`).
            let n = if side == Side::Old { cell.old } else { cell.new };
            if kind == LineKind::Context && let Some(n) = n {
                cell.text = st.side_line(f, side, n).unwrap_or(cell.text);
            }
            let copy = st.copy_side() == side;
            h = h
                .fill(fill(l, kind, wash))
                .child(self.number_cell(st, i, f, n, side, kind, wash == Wash::Picked, digits).key("n"))
                .child(plus_slot())
                .child(self.code_cell(st, f, &cell, copy, side, n.map(|n| LineRef::new(side, n))).key("code"));
            self.plus(st, i, f, n, side, quiet, h)
        };
        // Two halves side by side, nothing between: session-ui takes away the 1 px of diff
        // background Pierre puts between them (`index.ts:167-173`). Desktop's review draws an
        // added or deleted file's one side as a single column.
        let line = row().w_full().min_h(LINE_H).items_stretch();
        match single {
            Some(Side::Old) => line.child(half(Side::Old, old)),
            Some(Side::New) => line.child(half(Side::New, new)),
            None => line.child(half(Side::Old, old)).child(half(Side::New, new)),
        }
    }
}

/// rundr's patch: the mark of the host's cursor on a line: the hover fill over the whole row, and the accent's bar on its left edge.
fn cursor_mark(p: &Pal) -> El {
    el().key("cursor")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(p.hover)
        // rundr's patch: the cursor's wash is drawn over the line's own buttons (the gutter's "+"): it takes no press.
        .inert()
        .a11y_hidden()
        .child(el().key("cursor-bar").absolute(0.0, 0.0).w(crate::BAR_W).h_full().fill(p.accent))
}
