//! SPIKE (the proof folder s27-diffview-spike): Review's large unified diff drawn by `rune_kit::diff::DiffView` over a `DiffState`, beside the vendored viewer, for the scenes `perf-review-unified-kit*`. The
//! product's review is not switched: a view draws this only when `State::kit` is set, which only those scenes do. What it holds, and the hooks it answers, are the table of the plan (`s24-diffview/PLAN.md`):
//! rundr's own file header, syntax colour from a worker (`Highlights`), the lines in view told to the model, the seen line's bar and the cards under a line through `decorate_row`, the cards by
//! `set_annotations`, the cursor, the lines with a note.

use crate::cards;
use crate::prelude::*;
use opencode_code_view::{CHUNK_LINES, HEADER_H, HighlightChunk};
use opencode_ui::palette::{Pal, kit};
use rundr_change::codeview::DIFF_KEY;
use rundr_change::note::Target;
use rundr_ui::tokens::ty;
use rundr_change::rows::Row;
use rune::{El, Tx, col, el, row};
use rune_kit::diff::{Annotation, DiffHighlightProvider, DiffLine, DiffLook, DiffRowKind, DiffRowMeta, DiffState, DiffView, FoldRow, LineKind, LineRef, ProvidedHighlights, Side};
use rune_kit::syntax::SyntaxTheme;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};

/// Where the cards under a line (a note, the composer) come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Road {
    /// `DiffState::set_annotations` and `DiffView::annotation`.
    Annotations,
    /// The line's row wrapped in `decorate_row`, as OpenCode does.
    Decorate,
    /// No cards at all.
    Bare,
}

type Key = (usize, Side, u32);

fn side_index(side: Side) -> usize {
    usize::from(side == Side::New)
}

/// The side a line is drawn on and its number there: a removed line's old one, any other's new one (`code_sync`'s rule).
fn drawn(kind: LineKind, old: Option<u32>, new: Option<u32>) -> Option<(Side, u32)> {
    match (kind, old, new) {
        (LineKind::Removed, Some(n), _) => Some((Side::Old, n)),
        (_, _, Some(n)) => Some((Side::New, n)),
        _ => None,
    }
}

/// Syntax colour for the kit's view, lexed on a thread of its own (`HighlightChunk::lines_worker`): a line whose chunk is not there yet is plain and asks for it; the chunk's arrival is read by `poll`.
pub struct Highlights {
    jobs: mpsc::Sender<Key>,
    done: Arc<Mutex<HashMap<Key, Arc<HighlightChunk>>>>,
    arrived: mpsc::Receiver<()>,
    asked: RefCell<HashSet<Key>>,
}

impl Highlights {
    fn new(files: &[rune_kit::diff::FileDiff]) -> Highlights {
        // The text of each file by side, as the worker reads it (a copy: the files are `Rc`s of the window's thread).
        let texts: Vec<[Vec<(u32, String)>; 2]> = files
            .iter()
            .map(|f| {
                let mut by: [Vec<(u32, String)>; 2] = [Vec::new(), Vec::new()];
                for l in f.hunks.iter().flat_map(|h| &h.lines) {
                    if let Some(n) = l.old {
                        by[0].push((n, l.text.clone()));
                    }
                    if let Some(n) = l.new {
                        by[1].push((n, l.text.clone()));
                    }
                }
                by.iter_mut().for_each(|v| v.sort_by_key(|(n, _)| *n));
                by
            })
            .collect();
        let langs: Vec<Option<&'static str>> = files.iter().map(|f| opencode_code_view::lang_for_path(f.path())).collect();
        let (jobs, rx) = mpsc::channel::<Key>();
        let done: Arc<Mutex<HashMap<Key, Arc<HighlightChunk>>>> = Arc::default();
        let (told, arrived) = mpsc::channel::<()>();
        let d = done.clone();
        std::thread::Builder::new()
            .name("kit-highlight".into())
            .spawn(move || {
                for key @ (file, side, chunk) in rx {
                    let src = &texts[file][side_index(side)];
                    let line = |m: u32| src.binary_search_by_key(&m, |(n, _)| *n).ok().map_or("", |i| src[i].1.as_str());
                    let first = chunk * CHUNK_LINES + 1;
                    let built = HighlightChunk::lines_worker(langs[file], first, first + CHUNK_LINES - 1, line);
                    d.lock().expect("the highlight map").insert(key, built);
                    let _ = told.send(());
                }
            })
            .expect("the highlight thread");
        Highlights { jobs, done, arrived, asked: RefCell::default() }
    }

    /// Whether chunks arrived since the last call: the view is built again for them.
    fn poll(&self) -> bool {
        self.arrived.try_iter().count() > 0
    }

    /// Asks for every chunk of every file and waits for them: the scene's steady state, where the old viewer's chunks are warm too.
    fn prime(&self, files: &[rune_kit::diff::FileDiff]) {
        let mut want = 0;
        for (f, file) in files.iter().enumerate() {
            for side in [Side::Old, Side::New] {
                let last = file.hunks.iter().flat_map(|h| &h.lines).filter_map(|l| if side == Side::Old { l.old } else { l.new }).max();
                for c in 0..last.map_or(0, |n| (n - 1) / CHUNK_LINES + 1) {
                    if self.asked.borrow_mut().insert((f, side, c)) {
                        self.jobs.send((f, side, c)).expect("the highlight thread");
                        want += 1;
                    }
                }
            }
        }
        for _ in 0..want {
            self.arrived.recv().expect("the highlight thread");
        }
    }

    fn chunk(&self, file: usize, at: LineRef) -> Option<Arc<HighlightChunk>> {
        let key = (file, at.side, (at.line.max(1) - 1) / CHUNK_LINES);
        let found = self.done.lock().expect("the highlight map").get(&key).cloned();
        if found.is_none() && self.asked.borrow_mut().insert(key) {
            let _ = self.jobs.send(key);
        }
        found
    }
}

impl DiffHighlightProvider for Highlights {
    fn line_version(&self, file: usize, at: LineRef) -> u64 {
        self.chunk(file, at).map_or(0, |c| c.line_hash(((at.line.max(1) - 1) % CHUNK_LINES) as usize) | 1)
    }

    fn line_highlights(&self, file: usize, at: LineRef, _text: &str) -> ProvidedHighlights {
        match self.chunk(file, at) {
            Some(c) => ProvidedHighlights { runs: c.line_highlights(((at.line.max(1) - 1) % CHUNK_LINES) as usize), pending: false },
            None => ProvidedHighlights { runs: Vec::new(), pending: true },
        }
    }
}

/// The kit's state of one view and what the adapter keeps beside it.
pub struct KitDoc {
    pub state: DiffState,
    pub road: Road,
    hl: Rc<Highlights>,
    /// The model's rows that hang under a line: an annotation's id is an index into it.
    rows: Vec<Row>,
    /// The same by the line they hang under (the `decorate_row` road).
    at: HashMap<Key, Vec<usize>>,
    under_seen: u64,
    seen: HashSet<Key>,
    cover_seen: u64,
}

/// The scene's entry: the view `sp1` (already loaded, unified) is drawn by the kit from now on, with a note under a line of file 0 and the composer open under a line of file 2.
pub fn enter<H: ReviewHost>(s: &mut H, road: Road) {
    let wrap = s.views_map().get("sp1").map(|v| v.body.wrap);
    let Some(v) = s.views_map().get_mut("sp1") else { return };
    if road != Road::Bare {
        for (f, note) in [(0, true), (2, false)] {
            v.compose_open(Target::Lines { f, h: 0, start: 3, end: 3 }, None);
            if note {
                v.compose_save("This reads `v3` before it is set: should it come after the loop?", 0.0);
            }
        }
    }
    let mut state = DiffState::new(v.body.diff.files().to_vec());
    state.set_wrap(wrap.unwrap_or(false));
    let hl = Rc::new(Highlights::new(state.files()));
    hl.prime(state.files());
    state.set_highlight_provider(hl.clone());
    v.views.review_mut().kit = Some(Box::new(KitDoc { state, road, hl, rows: Vec::new(), at: HashMap::new(), under_seen: u64::MAX, seen: HashSet::new(), cover_seen: u64::MAX }));
}

/// The kit's state of the view of `space`, for a view with none a state that is empty.
fn state<'a, H: ReviewHost>(s: &'a H, space: &str) -> &'a DiffState {
    s.view(space).and_then(|v| v.views.review().kit.as_deref()).map_or(&s.review().kit_none, |k| &k.state)
}

fn state_mut<'a, H: ReviewHost>(s: &'a mut H, space: &str) -> &'a mut DiffState {
    if s.view(space).is_none_or(|v| v.views.review().kit.is_none()) {
        return &mut s.review_mut().kit_none;
    }
    &mut s.view_mut(space).expect("the view is there: checked above").views.review_mut().kit.as_mut().expect("the kit is there: checked above").state
}

/// The diff of `space` drawn by the kit.
pub fn column<H: ReviewHost>(s: &H, space: &str, p: &'static Pal) -> El {
    let k = kit(p);
    let road = s.view(space).and_then(|v| v.views.review().kit.as_deref()).map_or(Road::Bare, |k| k.road);
    let (sp, sg, sm) = (space.to_owned(), space.to_owned(), space.to_owned());
    let mut dv = DiffView::new(move |s: &H| state(s, &sg), move |s: &mut H| state_mut(s, &sm))
        .key(DIFF_KEY)
        .look(diff_look(p, k))
        .syntax_theme(p.syntax.syntax(SyntaxTheme::from_kit(k), p.diff_add, p.diff_del))
        .code_font(ty::CODE_ROW)
        .fold_row(FoldRow::LineInfo)
        .header_height(HEADER_H)
        .scroll_bar_styled(opencode_code_view::scroll_bar(p));
    dv = dv.file_header({
        let sp = sp.clone();
        move |s: &H, f: usize, collapsed: bool| {
            let sp = sp.clone();
            crate::diff::file_header(s, &sp.clone(), p, f, false).on_press(move |s: &mut H, tx: &mut Tx| {
                tx.instant();
                state_mut(s, &sp).set_collapsed(f, !collapsed);
            })
        }
    });
    dv = dv.on_visible_rows({
        let sp = sp.clone();
        move |s: &mut H, rows: std::ops::Range<usize>| s.kit_rows_visible(&sp, rows)
    });
    dv = dv.marked_line({
        let sp = sp.clone();
        move |s: &H, f: usize, side: Side, line: u32| s.view(&sp).is_some_and(|v| v.code_line_at(f, side, line).is_some_and(|(h, i)| v.has_note(f, h as usize, i)))
    });
    let gutters: Vec<f32> = if road == Road::Bare { Vec::new() } else { (0..state(s, space).files().len()).map(|f| dv.annotation_gutter_w(state(s, space), f)).collect() };
    let card_row = move |s: &H, sp: &str, id: usize, gutter: f32| -> El {
        let Some(v) = s.view(sp) else { return el() };
        let Some(&at) = v.views.review().kit.as_deref().and_then(|k| k.rows.get(id)) else { return el() };
        row().key(format!("kit-card-{id}")).w_full().pl(gutter + 12.0).pr(12.0).py(6.0).items_stretch().child(cards::card(s, v, p, at))
    };
    if road == Road::Annotations {
        let (sp, gutters) = (sp.clone(), gutters.clone());
        dv = dv.annotation(move |s: &H, a: &Annotation| card_row(s, &sp, a.id.parse().unwrap_or(usize::MAX), gutters.get(a.file).copied().unwrap_or(0.0)));
    }
    dv = dv.decorate_row({
        let sp = sp.clone();
        move |s: &H, meta: DiffRowMeta, row_el: El| {
            if meta.kind != DiffRowKind::Line {
                return row_el;
            }
            let Some(kit) = s.view(&sp).and_then(|v| v.views.review().kit.as_deref()) else { return row_el };
            let is_seen = meta.old_line.is_some_and(|n| kit.seen.contains(&(meta.file, Side::Old, n))) || meta.new_line.is_some_and(|n| kit.seen.contains(&(meta.file, Side::New, n)));
            let row_el = if is_seen { row_el.child(el().key("seen").absolute(0.0, 0.0).w(2.0).h_full().fill(p.code_bg.alpha(0.55)).a11y_hidden()) } else { row_el };
            if road != Road::Decorate {
                return row_el;
            }
            let ids = meta.old_line.and_then(|n| kit.at.get(&(meta.file, Side::Old, n))).into_iter().chain(meta.new_line.and_then(|n| kit.at.get(&(meta.file, Side::New, n)))).flatten();
            let cards: Vec<El> = ids.map(|&id| card_row(s, &sp, id, gutters.get(meta.file).copied().unwrap_or(0.0))).collect();
            if cards.is_empty() {
                return row_el;
            }
            col().w_full().child(row_el.key("line")).child(DiffView::<H>::sticky_annotation(&kit.state, col().key("annotation").w_full().children(cards)))
        }
    });
    col().key("chg-diff-col").w_full().grow(1.0).min_w(0.0).min_h(0.0).child(dv.build(s, k))
}

/// OpenCode's look of the kit's diff (`opencode-code-view/src/diff/view.rs` at `015fd9139`, MIT), from the palette.
fn diff_look(p: &Pal, k: &rune_kit::Kit) -> DiffLook {
    let d = &p.diff;
    // The kit's own `border` setter, named as a function: not an element's border (`tokens` would read `.border(` as one).
    let look = DiffLook::border(DiffLook::from_kit(k).bg(p.code_bg).text(p.syntax.parameter).muted(p.muted).faint(p.faint), p.border);
    look.header(p.bg_base)
        .hover(d.hover)
        .added(d.add_row, d.add_row, d.add_word)
        .added_bar(d.add_bar)
        .added_number(d.add_bar)
        .added_count(p.success)
        .removed(d.del_row, d.del_row, d.del_word)
        .removed_bar(d.del_bar)
        .removed_number(d.del_bar)
        .removed_count(p.danger)
        .separator(d.separator)
        .empty(d.empty)
        .selected(d.selected, d.selected)
        .selection(p.timeline_selection)
        .accent(p.interactive, p.icon_contrast)
}

/// The kit's row key of the model's row `at`, to scroll to (`df{file}` for a header, `df{file}.n{line}` or `.o{line}` for a line).
pub fn key_of<V: ReviewViews>(v: &Change<V>, at: usize) -> Option<String> {
    match *v.body.rows.get(at)? {
        Row::File(f) => Some(format!("df{f}")),
        Row::Line { f, h, i } => {
            let l = v.body.diff.files().get(f as usize)?.hunks.get(h as usize)?.lines.get(i as usize)?;
            drawn(l.kind, l.old, l.new).map(|(side, n)| format!("df{f}.{}{n}", if side == Side::Old { 'o' } else { 'n' }))
        }
        _ => None,
    }
}

/// The model's rows the kit has in view: the first to the last row of `rows` that is one of the model's, and the cards under the last.
pub fn rows_in_view<V: ReviewViews>(v: &Change<V>, rows: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let Some(kit) = v.views.review().kit.as_deref() else { return 0..0 };
    let (mut first, mut last) = (None, None);
    for r in rows {
        let Some(meta) = kit.state.row_meta(r) else { continue };
        let model = match meta.kind {
            DiffRowKind::FileHeader => Row::File(meta.file as u32),
            DiffRowKind::Line => {
                let (side, n) = match (meta.old_line, meta.new_line) {
                    (_, Some(n)) => (Side::New, n),
                    (Some(n), None) => (Side::Old, n),
                    _ => continue,
                };
                let Some((h, i)) = v.code_line_at(meta.file, side, n) else { continue };
                Row::Line { f: meta.file as u32, h, i }
            }
            _ => continue,
        };
        let Some(&i) = v.views.review().index_of(&model) else { continue };
        first = Some(first.map_or(i, |f: usize| f.min(i)));
        last = Some(last.map_or(i, |l: usize| l.max(i)));
    }
    match (first, last) {
        (Some(a), Some(b)) => a..(b + 1 + v.body.rows[b + 1..].iter().take_while(|r| matches!(r, Row::Saved { .. } | Row::Thread { .. } | Row::Compose { .. })).count()),
        _ => 0..0,
    }
}

/// Brings the kit's state up to date with the model: the cards under lines, the lines seen, the cursor, the chunks that arrived. True when something it draws changed.
pub fn sync<V: ReviewViews>(v: &mut Change<V>) -> bool {
    let Some(mut kit) = v.views.review_mut().kit.take() else { return false };
    let mut changed = kit.hl.poll();
    let files = v.body.diff.files();
    if kit.under_seen != v.body.rows_rev {
        kit.under_seen = v.body.rows_rev;
        let mut keys: Vec<(u32, u32, u32)> = v.views.review().under.keys().copied().collect();
        keys.sort_unstable();
        kit.rows.clear();
        kit.at.clear();
        let mut annotations = Vec::new();
        for key @ (f, h, i) in keys {
            let Some(l) = files.get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)) else { continue };
            let Some((side, n)) = drawn(l.kind, l.old, l.new) else { continue };
            for &r in &v.views.review().under[&key] {
                let id = kit.rows.len();
                kit.rows.push(r);
                kit.at.entry((f as usize, side, n)).or_default().push(id);
                annotations.push(Annotation::new(f as usize, LineRef::new(side, n), id.to_string()));
            }
        }
        if kit.road == Road::Annotations {
            kit.state.set_annotations(annotations);
        }
        changed = true;
    }
    if kit.cover_seen != v.reading.cover.generation() {
        kit.cover_seen = v.reading.cover.generation();
        let mut seen = HashSet::new();
        for (f, file) in files.iter().enumerate() {
            for (h, hunk) in file.hunks.iter().enumerate() {
                for (i, l) in hunk.lines.iter().enumerate() {
                    if l.kind != LineKind::Context && v.line_seen(f, h, i) && let Some((side, n)) = drawn(l.kind, l.old, l.new) {
                        seen.insert((f, side, n));
                    }
                }
            }
        }
        changed |= seen != kit.seen;
        kit.seen = seen;
    }
    let want = match v.row(v.nav.cursor) {
        Some(Row::Line { f, h, i }) => files.get(f as usize).and_then(|file| file.hunks.get(h as usize)).and_then(|hunk| hunk.lines.get(i as usize)).and_then(|l| drawn(l.kind, l.old, l.new).map(|(side, n)| DiffLine { file: f as usize, at: LineRef::new(side, n) })),
        _ => None,
    };
    if kit.state.cursor() != want {
        kit.state.set_cursor(want);
        changed = true;
    }
    v.views.review_mut().kit = Some(kit);
    changed
}
