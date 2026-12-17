//! A walkthrough's excerpts in the Changes view, drawn by `opencode_code_view::diff::DiffViewer` as OpenCode draws an edit in its session timeline: an inline
//! card with a 32 pt header (the grey type badge, the folder muted and the name medium, `+1 −1`, the chevron) over 24 pt rows, the caption above the card in
//! muted 13. Each excerpt of the step on the page has a code view document of its own ([`Ex`]): the lines of its hunk it quotes, with no separators and no
//! unchanged lines opened around them ([`DiffDocState::set_bare`]), the rows' keys counting files from the excerpt's number (`df<i>.n12`).
//!
//! Notes hang under their line as they do in Review (the code view's annotation row, a `layer1` card in it): the walkthrough's own remarks on a line
//! of the excerpt ([`remark`]), the person's saved notes, the request's threads and the composer, which are the same cards ([`super::cards`]).
//!
//! What the model keeps ([`Docs`]) is rebuilt when the step, the files or the excerpts change, and refreshed when the notes, the coverage or the
//! cursor change ([`ChangeView::walk_sync`]); the highlight of the lines the narration has reached in Play is the doc's selection.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use crate::read::Stop;
use rundr_change::rows::Row;
use opencode_code_view::diff::{DiffDocState, DiffViewer, RowLoc};
use opencode_code_view::notes::{Handoff, LineNotes, LineRange};
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{El, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::diff::{FileDiff, LineKind, Side};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::model::{ExcerptNote, ExcerptRef};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
pub use crate::excerpt_kit::KitEx;

/// The most excerpts a step has.
pub const MAX: usize = crate::read::MAX_BLOCKS;

const COUNT: rune::TextStyle = ty::SMALL;
const FILE_NAME: rune::TextStyle = ty::UI_MED;
const FILE_PATH: rune::TextStyle = ty::UI;
const SMALL: rune::TextStyle = ty::SMALL;
const BODY: rune::TextStyle = ty::BODY;

/// An excerpt's lines as a file of one hunk, the side and number each is drawn with, what kind each is, and how many it adds and removes.
type Built = (FileDiff, Vec<(Side, u32)>, Vec<LineKind>, usize, usize);

/// An inline card's header is 32 tall (OpenCode's edit tool).
pub const HEAD_H: f32 = 32.0;

/// The gap between the header's icon, directory, name and signature.
const TITLE_GAP: f32 = 6.0;
/// The gap the header's own children (the title, the counts, the words and the chevron) keep.
const HEAD_GAP: f32 = 8.0;
/// The words that stand for the directory's start when it is cut.
const CUT: &str = "\u{2026}/";
const SIGNATURE: rune::TextStyle = ty::MONO;
const OPEN_WORDS: &str = "Open in Review";

fn width_of(words: &str, style: rune::TextStyle) -> f32 {
    rune::text::measure(words, &[], style, None).0
}

/// What the header's title shows of an excerpt at its width: the directory (whole, cut from its start as `…/regions/`, or none) and whether the signature
/// fits after the name on the same line (else it is a line of its own, whole).
#[derive(Debug, PartialEq)]
pub struct Fit {
    pub dir: String,
    pub inline: bool,
}

/// The directory of `path` at `room` points of title after the icon, with the file name's width kept first: the signature stays on the name's line only where it fits there whole (it is never
/// cut: where it does not it has a line of its own); then the directory loses its leading folders (`…/regions/`, the last folder that still fits with the name, whole folders only); then the
/// directory goes. The name is never cut while a directory is still shown.
pub fn fit_dir(path: &str, signature: &str, room: f32) -> Fit {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    let name_w = width_of(name, FILE_NAME);
    let whole = if dir.is_empty() { 0.0 } else { width_of(dir, FILE_PATH) + TITLE_GAP };
    if whole + name_w <= room {
        let inline = !signature.is_empty() && whole + name_w + TITLE_GAP + width_of(signature, SIGNATURE) <= room;
        return Fit { dir: dir.to_owned(), inline };
    }
    let folders: Vec<&str> = dir.trim_end_matches('/').split('/').filter(|f| !f.is_empty()).collect();
    for keep in (1..folders.len()).rev() {
        let cut = format!("{CUT}{}/", folders[folders.len() - keep..].join("/"));
        if width_of(&cut, FILE_PATH) + TITLE_GAP + name_w <= room {
            return Fit { dir: cut, inline: false };
        }
    }
    Fit { dir: String::new(), inline: false }
}

/// The width under which "Open in Review" is the chevron alone.
const WORDS_FROM: f32 = 420.0;

/// What an excerpt's header has for its title, in a card `width` wide: the card less the header's padding, its counts, the words and the chevron at the
/// right, then what is after the title's icon.
fn fit_title(ex: &Ex, width: f32, words: bool) -> Fit {
    let counts = if ex.adds + ex.dels > 0 { width_of(&format!("+{}", ex.adds), COUNT) + HEAD_GAP + width_of(&format!("\u{2212}{}", ex.dels), COUNT) } else { 0.0 };
    let mut room = width - 12.0 - 8.0 - counts - HEAD_GAP;
    if ex.stale {
        room -= TITLE_GAP + width_of("outdated", COUNT);
    } else {
        room -= HEAD_GAP + if words && width >= WORDS_FROM { width_of(OPEN_WORDS, SMALL) + 2.0 } else { 0.0 } + 16.0;
    }
    // A pixel of room for the rounding of the measure.
    fit_dir(&ex.path, if ex.stale { "" } else { &ex.signature }, room - 16.0 - TITLE_GAP - 1.0)
}

/// What a step's page holds of one excerpt.
pub struct Ex {
    pub doc: DiffDocState,
    pub path: String,
    pub signature: String,
    pub adds: usize,
    pub dels: usize,
    /// The file and hunk of the model's diff the lines are in; none for an excerpt that is not in this change.
    pub place: Option<(u32, u32)>,
    /// The hunk's line index of the excerpt's first line.
    pub first: u32,
    /// The side and number each line of the excerpt is drawn with.
    pub at: Vec<(Side, u32)>,
    pub kinds: Vec<LineKind>,
    pub(crate) by_line: HashMap<(Side, u32), u32>,
    /// The cards the person's own notes make under each line (a note, a thread, the composer), by the excerpt's line.
    under: HashMap<u32, Vec<Row>>,
    pub notes: Vec<ExcerptNote>,
    pub caption: String,
    pub stale: bool,
    /// What the kit's diff view keeps for the excerpt (with `RUNDR_DIFF=kit`; the vendored viewer's `doc` is then empty).
    pub kit: Option<KitEx>,
}

impl Ex {
    /// How many lines the excerpt draws.
    pub fn len(&self) -> usize {
        self.at.len()
    }

    pub fn is_empty(&self) -> bool {
        self.at.is_empty()
    }

    /// Whether a note, a thread or the composer hangs under line `k`.
    pub fn has_cards_under(&self, k: u32) -> bool {
        self.under.contains_key(&k)
    }

    /// The key of the row of line `k` of the excerpt.
    pub fn row_key(&self, k: u32) -> Option<String> {
        if let Some(kit) = &self.kit {
            return kit.row_key(k);
        }
        let (side, n) = *self.at.get(k as usize)?;
        let r = self.doc.row_of_line(0, side, n)?;
        self.doc.row_key(r).map(str::to_owned)
    }
}

/// A stretch of lines the narration is about: changed lines that follow each other in one excerpt (or an excerpt with no change, whole).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub ex: usize,
    pub from: u32,
    pub to: u32,
}

/// The excerpts of the step on the page.
#[derive(Default)]
pub struct Docs {
    key: Option<u64>,
    pub list: Vec<Ex>,
    pub runs: Vec<Run>,
    rows_seen: u64,
    cover_seen: u64,
    compose_seen: bool,
    /// The run the narration has reached, as the selection shows it, and whether the page is to scroll to it.
    pub lit: Option<Run>,
    pub follow: Option<String>,
    /// Excerpts are drawn by the kit's diff view in this view whatever the switch says (a perf scene's entry, `kit::enter`).
    pub kit: bool,
}

/// What a step's excerpts are, for knowing when to build them again.
fn identity<V: WalkViews>(v: &Change<V>) -> u64 {
    let mut h = DefaultHasher::new();
    v.lesson.walk.step.hash(&mut h);
    rundr_change::codeview::fingerprint(v.body.diff.files()).hash(&mut h);
    if let Some(step) = v.steps().get(v.lesson.walk.step) {
        for (i, e) in step.excerpts().enumerate() {
            (e.hunk_id, e.line_start, e.line_end, e.stale, e.path, e.excerpt.len()).hash(&mut h);
            v.lesson.stale_open.contains(&(v.lesson.walk.step, i)).hash(&mut h);
        }
    }
    h.finish()
}

/// The lines `e` quotes, as a file of one hunk of those lines alone.
fn live_file<V: WalkViews>(v: &Change<V>, e: &ExcerptRef, f: usize, h: usize) -> Option<Built> {
    let file = v.body.diff.files().get(f)?;
    let hunk = file.hunks.get(h)?;
    let (from, to) = rundr_change::steps::span(e, hunk.lines.len())?;
    let (from, to) = (from as usize, to as usize);
    let mut one = hunk.clone();
    one.lines = hunk.lines[from..=to].to_vec();
    for line in &mut one.lines {
        line.pair = line.pair.and_then(|p| p.checked_sub(from)).filter(|p| *p < to - from + 1);
    }
    let old: Vec<u32> = one.lines.iter().filter_map(|l| l.old).collect();
    let new: Vec<u32> = one.lines.iter().filter_map(|l| l.new).collect();
    one.old_count = old.len() as u32;
    one.new_count = new.len() as u32;
    one.old_start = old.first().copied().unwrap_or(0);
    one.new_start = new.first().copied().unwrap_or(0);
    one.section = String::new();
    let at = one
        .lines
        .iter()
        .map(|l| match (l.kind, l.old, l.new) {
            (LineKind::Removed, Some(n), _) => (Side::Old, n),
            (_, _, Some(n)) => (Side::New, n),
            (_, Some(n), None) => (Side::Old, n),
            _ => (Side::New, 0),
        })
        .collect();
    let kinds = one.lines.iter().map(|l| l.kind).collect();
    let (adds, dels) = (one.lines.iter().filter(|l| l.kind == LineKind::Added).count(), one.lines.iter().filter(|l| l.kind == LineKind::Removed).count());
    let mut out = file.clone();
    out.hunks = vec![one];
    Some((out, at, kinds, adds, dels))
}

/// The excerpt's own text (a hunk that is not in this diff, or an outdated excerpt's old words) as a file whose lines are numbered from one.
fn text_file(path: &str, quoted: &str) -> Option<Built> {
    let body: Vec<&str> = quoted.lines().collect();
    if body.is_empty() {
        return None;
    }
    let (mut old, mut new) = (0, 0);
    let mut patch = String::new();
    let mut lines = String::new();
    for raw in &body {
        let (marker, rest) = match raw.chars().next() {
            Some(m @ ('+' | '-' | ' ')) => (m, &raw[1..]),
            Some(_) => (' ', &raw[raw.char_indices().nth(1).map_or(raw.len(), |(at, _)| at)..]),
            None => (' ', ""),
        };
        match marker {
            '+' => new += 1,
            '-' => old += 1,
            _ => {
                old += 1;
                new += 1;
            }
        }
        lines.push(marker);
        lines.push_str(rest);
        lines.push('\n');
    }
    patch.push_str(&format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1,{old} +1,{new} @@\n{lines}"));
    let file = rune_kit::diff::parse(&patch).into_iter().next()?;
    let hunk = file.hunks.first()?;
    let at = hunk.lines.iter().map(|l| if l.kind == LineKind::Removed { (Side::Old, l.old.unwrap_or(0)) } else { (Side::New, l.new.or(l.old).unwrap_or(0)) }).collect();
    let kinds = hunk.lines.iter().map(|l| l.kind).collect();
    let (adds, dels) = (file.additions(), file.deletions());
    Some((file, at, kinds, adds, dels))
}
// ---- drawing -------------------------------------------------------------------------------------------------------------------------

/// The code view's state of excerpt `i` of the view of `space`; where there is none, an empty one.
fn doc<'a, H: WalkHost>(s: &'a H, space: &str, i: usize) -> &'a DiffDocState {
    s.view(space).and_then(|v| v.views.walk().ex.list.get(i)).map_or(&s.walk().doc_none, |ex| &ex.doc)
}

fn doc_mut<'a, H: WalkHost>(s: &'a mut H, space: &str, i: usize) -> &'a mut DiffDocState {
    if s.view(space).and_then(|v| v.views.walk().ex.list.get(i)).is_none() {
        return &mut s.walk_mut().doc_none;
    }
    &mut s.view_mut(space).and_then(|v| v.views.walk_mut().ex.list.get_mut(i)).expect("the excerpt is there: checked above").doc
}

/// The key of excerpt `i`'s code view.
pub fn code_key(i: usize) -> String {
    format!("read-code-{i}")
}

/// Which excerpt's card is drawn, and how: the space it is in, its index in the step, whether the read cursor is on it, the width of the card, and `words`: the header says "Open in Review" where it has the
/// room; Play's does not (the bar has that button).
pub struct CardAt<'a> {
    pub space: &'a str,
    pub i: usize,
    pub cursor: bool,
    pub width: f32,
    pub words: bool,
}

/// What the person sees of an excerpt: the card (its header and its rows), and above it the caption.
pub fn card<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, at: &CardAt) -> El {
    let CardAt { space, i, cursor, width, words } = *at;
    let Some(ex) = v.views.walk().ex.list.get(i) else { return col() };
    let caption = (!ex.caption.is_empty()).then(|| text(ex.caption.clone()).font(UI).color(p.muted).wrap().w_full().key(format!("caption-{i}")));
    let mut body = col().key(format!("read-excerpt-{i}")).w_full().radius(rundr_ui::tokens::radius::CONTROL).clip_rounded(rundr_ui::tokens::radius::CONTROL).edge(p.border).border_layout().fill(p.code_bg).drawn_rect_into(&v.views.walk().read.frame.blocks[i.min(MAX - 1)]);
    body = body.child(header::<H>(p, space, i, ex, cursor, width - 2.0, words));
    if !ex.is_empty() {
        body = body.child(rundr_ui::tokens::border::line_h(p.border).key(format!("read-rule-{i}")));
    }
    if ex.stale {
        body = body.child(stale_row::<H>(p, v, i));
    }
    if let Some(kx) = &ex.kit {
        let code = crate::excerpt_kit::code(s, p, space, i, kx, width - 2.0);
        body = body.child(if ex.stale { code.opacity(0.55) } else { code });
    } else if !ex.is_empty() {
        let sp = space.to_owned();
        let viewer = DiffViewer::<H>::new(
            code_key(i),
            {
                let sp = sp.clone();
                move |s: &H| doc(s, &sp, i)
            },
            {
                let sp = sp.clone();
                move |s: &mut H| doc_mut(s, &sp, i)
            },
        )
        .whole(true)
        .sticky_headers(false)
        .notes(Rc::new(Notes { space: sp, i }));
        let code = viewer.build(s, p);
        body = body.child(if ex.stale { code.opacity(0.55) } else { code });
    }
    col().key(format!("read-block-{i}")).w_full().gap(8.0).children(caption).child(body)
}

/// The header: badge, path, counts, and at the right what a press does ("Open in Review", in words from 420 points of card). The signature (what the hunk is in) is on the name's line where it fits
/// whole, else a line of its own under it, wrapped, never cut. A stale excerpt's is not a press.
fn header<H: WalkHost>(p: &Pal, space: &str, i: usize, ex: &Ex, cursor: bool, width: f32, words: bool) -> El {
    let fit = fit_title(ex, width, words);
    let name = ex.path.rsplit_once('/').map_or(ex.path.as_str(), |(_, n)| n);
    let mut title = row().key("title").grow(1.0).shrink().min_w(0.0).gap(TITLE_GAP).center_y();
    title = title.child(icon(tree_icons::file(&ex.path).icon(), 16.0).key("file-icon").color(p.icon_muted));
    // One file label, folder faint then the name, no gap between them (the Files pane's form).
    let mut label = row().key("file-label").min_w(0.0).shrink().center_y();
    if !fit.dir.is_empty() {
        label = label.child(text(fit.dir).key("dir").font(FILE_PATH).color(p.muted).single_line());
    }
    title = title.child(label.child(text(name.to_owned()).key("name").font(FILE_NAME).color(p.text).truncate_fade().min_w(0.0).shrink()));
    let signature = (!ex.stale && !ex.signature.is_empty()).then_some(ex.signature.as_str());
    if let Some(sig) = signature.filter(|_| fit.inline) {
        title = title.child(text(sig.to_owned()).key("signature").font(SIGNATURE).color(p.muted).single_line());
    }
    if ex.stale {
        title = title.child(text("outdated").key("outdated").font(COUNT).color(p.muted).single_line());
    }
    let counts = row()
        .key("counts")
        .gap(8.0)
        .center_y()
        .children((ex.adds > 0).then(|| text(format!("+{}", ex.adds)).dir(rune::Direction::Ltr).key("adds").font(COUNT).color(rundr_ui::tokens::colors(p.dark).success_text)))
        .children((ex.dels > 0).then(|| text(format!("\u{2212}{}", ex.dels)).dir(rune::Direction::Ltr).key("dels").font(COUNT).color(rundr_ui::tokens::colors(p.dark).danger_text)));
    let mut top = row().key("top").w_full().h(HEAD_H).pl(12.0).pr(8.0).gap(8.0).center_y().child(title).child(counts);
    if !ex.stale {
        let open = row().key("open").gap(2.0).center_y().children((words && width >= WORDS_FROM).then(|| text(OPEN_WORDS).font(SMALL).color(p.muted).single_line().key("open-words"))).child(icon(&ic::CHEVRON_RIGHT, 16.0).key("chevron").color(p.icon_muted));
        top = top.child(open);
    }
    let mut bar = col().key(crate::read::head_key(i)).w_full().fill(p.bg_base).child(top);
    // The signature that did not fit on the name's line: its own, whole.
    if let Some(sig) = signature.filter(|_| !fit.inline) {
        bar = bar.child(text(sig.to_owned()).key("signature").font(SIGNATURE).color(p.muted).wrap().w_full().pl(34.0).pr(12.0).pb(8.0));
    }
    if cursor {
        bar = bar.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
    }
    if ex.stale {
        return bar.label(format!("{}: outdated", ex.path)).help("This excerpt no longer matches the change");
    }
    let bar = bar
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .cursor(rune::Cursor::Pointer)
        .role("button")
        .label(format!("{}: open in Review", ex.path))
        .help(format!("Open this excerpt in Review{}", if ex.signature.is_empty() { String::new() } else { format!("\n{}", ex.signature) }));
    let _ = space;
    rundr_ui::buttons::leaves_keys(bar).on_press(move |s: &mut H, tx: &mut Tx| {
        s.read_cursor_to(Stop::Excerpt(i));
        if let Some(id) = s.change_front().map(str::to_owned) {
            s.read_open_excerpt(&id, i, tx);
        }
    })
}

/// "This excerpt no longer matches the change", and what shows or hides the old text.
fn stale_row<H: WalkHost>(p: &Pal, v: &CV<H>, i: usize) -> El {
    let open = v.lesson.stale_open.contains(&(v.lesson.walk.step, i));
    let toggle = rundr_ui::buttons::leaves_keys(
        row()
            .key(format!("stale-toggle-{i}"))
            .h(24.0)
            .px(8.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(if open { "Hide old text" } else { "Show old text" })
            .child(text(if open { "Hide old text" } else { "Show old text" }).font(UI_MED).color(p.muted)),
    )
    .on_press(move |s: &mut H, _tx: &mut Tx| s.change_stale_toggle(i));
    row()
        .key(format!("stale-{i}"))
        .w_full()
        .min_h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .label("This excerpt no longer matches the change")
        .child(text("This excerpt no longer matches the change").font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("stale-words"))
        .child(el().key("grow").grow(1.0).a11y_hidden())
        .child(toggle)
}

/// The walkthrough's remark on a line, a band across the code under it (the left edge of the code, not the gutter's): a stripe in the accent, its words aligned with the code's text. A remark whose
/// title is a question is marked "Question" and its body is the "Answer"; any other is a "Remark". `indent` is the width of the code's number column plus the annotation slot's padding, which
/// the band takes back so it starts where the code does.
pub(crate) fn remark(p: &Pal, i: usize, n: usize, note: &ExcerptNote, line: u32, indent: f32) -> El {
    let question = note.title.trim_end().ends_with('?');
    let mark = if question { "Question" } else { "Remark" };
    let mut words = col()
        .key("remark-words")
        .grow(1.0)
        .min_w(0.0)
        .pl(indent - 15.0)
        .pr(24.0)
        .py(10.0)
        .gap(4.0)
        .child(row().key("head").w_full().gap(8.0).center_y().child(text(mark).font(UI_MED).color(p.text).single_line().key("remark-mark")).child(text(format!("line {line}")).font(SMALL).color(p.muted).single_line().key("remark-line")))
        .child(text(note.title.clone()).font(UI_MED).color(p.text).wrap().w_full().key("remark-title"));
    if question {
        words = words.child(text("Answer").font(SMALL).color(p.muted).single_line().key("remark-answer"));
    }
    row()
        .key(format!("remark-{i}-{n}"))
        .ml(-indent)
        .mr(-12.0)
        .items_stretch()
        .fill(p.layer1)
        .role("note")
        .label(format!("{mark}: {}. {}", note.title, note.body))
        .child(el().key("remark-stripe").w(3.0).self_stretch().fill(p.accent).a11y_hidden())
        .child(words.child(text(note.body.clone()).font(BODY).color(p.text).wrap().w_full().key("remark-body")))
}

/// The host of an excerpt's line notes: which lines carry one, what hangs under a line, and what a press on the numbers means.
pub struct Notes {
    pub space: String,
    pub i: usize,
}

impl Notes {
    pub(crate) fn ex<'a, H: WalkHost>(&self, s: &'a H) -> Option<(&'a CV<H>, &'a Ex)> {
        let v = s.view(&self.space)?;
        Some((v, v.views.walk().ex.list.get(self.i)?))
    }
}

impl<H: WalkHost> LineNotes<H> for Notes {
    fn text_selection(&self, _s: &mut H, _viewer: &str, _dragging: bool, _selected: Option<(&str, LineRange, bool)>, _tx: &mut Tx) {}

    fn version(&self, s: &H, _path: &str) -> u64 {
        let Some((v, ex)) = self.ex(s) else { return 0 };
        let mut h = DefaultHasher::new();
        (v.body.rows_rev, v.lesson.walk.step, ex.under.len(), ex.notes.len()).hash(&mut h);
        if v.writing.compose.is_some() {
            let edit = s.note_edit();
            (&edit.text, edit.focused, edit.anchor, edit.focus).hash(&mut h);
        }
        for t in 0..v.discuss.list.len() {
            (v.discuss.folded(t), v.discuss.replies_open(t), v.discuss.whole_open(t)).hash(&mut h);
        }
        h.finish()
    }

    fn commented(&self, s: &H, _path: &str, side: Side, line: u32) -> bool {
        let Some((v, ex)) = self.ex(s) else { return false };
        let Some(k) = ex.by_line.get(&(side, line)).copied() else { return false };
        ex.notes.iter().any(|n| n.line == k) || ex.place.is_some_and(|(f, h)| v.has_note(f as usize, h as usize, ex.first + k))
    }

    fn annotations(&self, s: &H, p: &Pal, _path: &str, side: Side, line: u32) -> Vec<El> {
        let Some((_, ex)) = self.ex(s) else { return Vec::new() };
        let Some(k) = ex.by_line.get(&(side, line)).copied() else { return Vec::new() };
        // Under the number cell and the slot of the `+` (vendor patch 0032), where the code starts, and its 12 pt padding.
        let indent = opencode_code_view::CodeLook::new(p).number_w(ex.doc.digits(0)) + opencode_code_view::diff::view::PLUS_SLOT + 12.0;
        let mut out: Vec<El> = ex.notes.iter().enumerate().filter(|(_, n)| n.line == k).map(|(n, note)| remark(p, self.i, n, note, line, indent)).collect();
        if let Some(rows) = ex.under.get(&k) {
            for r in rows {
                let card = s.line_card(p, &self.space, *r);
                out.push(if matches!(r, Row::Compose { .. }) { col().key(crate::read::READ_COMPOSE).w_full().child(card) } else { card });
            }
        }
        out
    }

    fn handoff(&self, s: &mut H, _path: &str, h: Handoff, _tx: &mut Tx) {
        let range = match h {
            Handoff::Selected(Some(r)) | Handoff::Ended(Some(r)) => r,
            _ => return,
        };
        let Some(k) = self.ex(s).and_then(|(_, ex)| ex.by_line.get(&(range.anchor_side(), range.anchor_line())).copied()) else { return };
        s.read_cursor_to(Stop::Line(self.i, k));
        // The doc's own selection is the gesture's; the cursor is the model's, and is what is drawn.
        let space = self.space.clone();
        if let Some(ex) = s.view_mut(&space).and_then(|v| v.views.walk_mut().ex.list.get_mut(self.i)) {
            ex.doc.set_selection(None);
        }
    }

    /// The gutter's `+`: the cursor goes to the line and the composer opens under it.
    fn plus(&self, s: &mut H, _path: &str, side: Option<Side>, line: u32, tx: &mut Tx) {
        crate::excerpt_kit::plus(s, &self.space, self.i, side.unwrap_or(Side::New), line, tx);
    }

    fn plus_quiet(&self, _s: &H) -> bool {
        false
    }

    fn pointer_moved(&self, _s: &mut H, _tx: &mut Tx) {}
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait ExcerptExt {
    /// The excerpts of the page, built again where the step, the files or the excerpts changed, and brought up to date with the notes, the coverage and
    /// the cursor. `play`: the Play layout is showing, whose code pane lights the lines the narration has reached. True when something drawn changed.
    fn walk_sync(&mut self, play: bool) -> bool;
    fn walk_build(&mut self);
    /// The person's own cards (notes, threads, the composer) under the lines of the excerpts.
    fn walk_under(&mut self);
    /// The run the narration has reached: none at rest at the start, else the one that the share of the narration said so far points to (the runs
    /// share the narration equally, in order). It is the doc's selection, so it is washed as a selection is, and the page scrolls to it.
    fn walk_light(&mut self, play: bool) -> bool;
    /// The key of the element a stop of the Read page is, for scrolling it into view.
    fn stop_key(&self, stop: Stop) -> String;
}

impl<V: WalkViews> ExcerptExt for Change<V> {
    /// The excerpts of the page, built again where the step, the files or the excerpts changed, and brought up to date with the notes, the coverage and
    /// the cursor. `play`: the Play layout is showing, whose code pane lights the lines the narration has reached. True when something drawn changed.
    fn walk_sync(&mut self, play: bool) -> bool {
        if self.mode != rundr_change::Mode::Walkthrough || !self.walk_ready() || self.lesson.walk.closing {
            if self.views.walk_mut().ex.key.take().is_some() {
                self.views.walk_mut().ex.list.clear();
                self.views.walk_mut().ex.runs.clear();
                self.views.walk_mut().ex.lit = None;
                return true;
            }
            return false;
        }
        let mut changed = false;
        let id = identity(self);
        if self.views.walk_mut().ex.key != Some(id) {
            self.walk_build();
            self.views.walk_mut().ex.key = Some(id);
            self.views.walk_mut().ex.rows_seen = u64::MAX;
            self.views.walk_mut().ex.cover_seen = u64::MAX;
            changed = true;
        }
        if self.views.walk_mut().ex.rows_seen != self.body.rows_rev || self.views.walk_mut().ex.compose_seen != self.writing.compose.is_some() {
            self.views.walk_mut().ex.rows_seen = self.body.rows_rev;
            self.views.walk_mut().ex.compose_seen = self.writing.compose.is_some();
            self.walk_under();
            changed = true;
        }
        if self.views.walk_mut().ex.cover_seen != self.reading.cover.generation() {
            self.views.walk_mut().ex.cover_seen = self.reading.cover.generation();
            let mut seen: Vec<HashSet<(usize, Side, u32)>> = Vec::new();
            for ex in &self.views.walk().ex.list {
                let mut set = HashSet::new();
                if let Some((f, h)) = ex.place {
                    for k in 0..ex.len() {
                        let at = ex.first as usize + k;
                        if ex.kinds[k] != LineKind::Context && self.line_seen(f as usize, h as usize, at) {
                            let (side, n) = ex.at[k];
                            set.insert((0, side, n));
                        }
                    }
                }
                seen.push(set);
            }
            for (ex, set) in self.views.walk_mut().ex.list.iter_mut().zip(seen) {
                changed |= match &mut ex.kit {
                    Some(kit) => kit.set_seen(set.into_iter().map(|(_, side, n)| (side, n)).collect()),
                    None => ex.doc.set_seen(set),
                };
            }
        }
        // The cursor of the Read layout: a line of an excerpt, or an excerpt's header (which its card draws).
        let cursor = if play { None } else { self.read_cursor() };
        for (i, ex) in self.views.walk_mut().ex.list.iter_mut().enumerate() {
            let at = match cursor {
                Some(Stop::Line(j, k)) if j == i => Some(k),
                _ => None,
            };
            changed |= match &mut ex.kit {
                Some(kit) => kit.set_cursor(at),
                None => ex.doc.set_mark(at.map(|line| RowLoc::Line { file: 0, hunk: 0, line: line as usize })),
            };
        }
        changed |= self.walk_light(play);
        changed
    }

    fn walk_build(&mut self) {
        let step = self.lesson.walk.step;
        let Some(s) = self.steps().get(step) else { return };
        let mut list: Vec<Ex> = Vec::new();
        let kit = self.views.walk().ex.kit || rundr_ui::kitdiff::on();
        for (i, e) in s.excerpts().enumerate().take(MAX) {
            let place = self.excerpt_place(&e);
            let built = match place {
                Some((f, h)) => live_file(self, &e, f as usize, h as usize),
                None if e.stale && !self.lesson.stale_open.contains(&(step, i)) => None,
                None => text_file(e.path, e.excerpt),
            };
            let (doc, kit_ex, at, kinds, adds, dels) = match built {
                Some((file, at, kinds, adds, dels)) if kit => (DiffDocState::default(), Some(KitEx::new(i, file, &at)), at, kinds, adds, dels),
                Some((file, at, kinds, adds, dels)) => {
                    let mut doc = DiffDocState::inline(file);
                    doc.set_bare(i);
                    (doc, None, at, kinds, adds, dels)
                }
                None => (DiffDocState::default(), None, Vec::new(), Vec::new(), 0, 0),
            };
            let signature = place.map(|(f, h)| self.hunk_title(f as usize, h as usize)).unwrap_or_default();
            let mut by_line: HashMap<(Side, u32), u32> = at.iter().enumerate().map(|(k, a)| (*a, k as u32)).collect();
            if let Some(file) = kit_ex.as_ref().and_then(|k| k.file_of(i)) {
                // The kit's gutter has an old number on an unchanged line too: either names the line.
                for (k, l) in file.hunks[0].lines.iter().enumerate().filter(|(_, l)| l.kind == LineKind::Context) {
                    by_line.entry((Side::Old, l.old.unwrap_or(0))).or_insert(k as u32);
                }
            }
            let first = place.and_then(|(f, h)| self.body.diff.files().get(f as usize)?.hunks.get(h as usize).map(|_| ())).map_or(0, |_| e.line_start);
            list.push(Ex { doc, path: e.path.to_owned(), signature, adds, dels, place: if e.stale { None } else { place }, first, at, kinds, by_line, under: HashMap::new(), notes: e.notes.to_vec(), caption: e.caption.to_owned(), stale: e.stale, kit: kit_ex });
        }
        // The runs the narration moves over: the changed lines that follow each other, or an excerpt with none changed, whole.
        let mut runs = Vec::new();
        for (i, ex) in list.iter().enumerate() {
            let mut from: Option<u32> = None;
            for k in 0..ex.len() as u32 {
                let changed = ex.kinds[k as usize] != LineKind::Context;
                match (changed, from) {
                    (true, None) => from = Some(k),
                    (false, Some(a)) => {
                        runs.push(Run { ex: i, from: a, to: k - 1 });
                        from = None;
                    }
                    _ => {}
                }
            }
            if let Some(a) = from {
                runs.push(Run { ex: i, from: a, to: ex.len() as u32 - 1 });
            } else if !runs.iter().any(|r| r.ex == i) && !ex.is_empty() {
                runs.push(Run { ex: i, from: 0, to: ex.len() as u32 - 1 });
            }
        }
        for (i, ex) in list.iter_mut().enumerate() {
            if let Some(kit) = &mut ex.kit {
                kit.set_cards(i, &ex.at, &ex.notes, &ex.under);
            }
        }
        self.views.walk_mut().ex.list = list;
        self.views.walk_mut().ex.runs = runs;
        self.views.walk_mut().ex.lit = None;
    }

    /// The person's own cards (notes, threads, the composer) under the lines of the excerpts.
    fn walk_under(&mut self) {
        let inserts = self.inserts();
        let mut maps: Vec<HashMap<u32, Vec<Row>>> = vec![HashMap::new(); self.views.walk_mut().ex.list.len()];
        for (i, ex) in self.views.walk_mut().ex.list.iter().enumerate() {
            let Some((f, h)) = ex.place else { continue };
            let k_of = |after: u32| after.checked_sub(ex.first).filter(|k| (*k as usize) < ex.len());
            for t in inserts.threads.iter().filter(|t| (t.f, t.h) == (f, h)) {
                if let Some(k) = k_of(t.after) {
                    maps[i].entry(k).or_default().push(Row::Thread { f, h, t: t.t });
                }
            }
            for p in inserts.notes.iter().filter(|p| (p.f, p.h) == (f, h)) {
                if inserts.compose.is_some_and(|c| c.editing == Some(p.n)) {
                    continue;
                }
                if let Some(k) = k_of(p.after.unwrap_or(ex.first)) {
                    maps[i].entry(k).or_default().push(Row::Saved { f, h, n: p.n });
                }
            }
            if let Some(c) = inserts.compose.filter(|c| (c.f, c.h) == (f, h))
                && let Some(k) = k_of(c.after.unwrap_or(ex.first))
            {
                maps[i].entry(k).or_default().push(Row::Compose { f, h });
            }
        }
        for (i, (ex, m)) in self.views.walk_mut().ex.list.iter_mut().zip(maps).enumerate() {
            ex.under = m;
            if let Some(kit) = &mut ex.kit {
                kit.set_cards(i, &ex.at, &ex.notes, &ex.under);
            }
        }
    }

    /// The run the narration has reached: none at rest at the start, else the one that the share of the narration said so far points to (the runs
    /// share the narration equally, in order). It is the doc's selection, so it is washed as a selection is, and the page scrolls to it.
    fn walk_light(&mut self, play: bool) -> bool {
        let at = if play && (self.lesson.walk.playing || self.lesson.walk.head.t > 0.0) && !self.views.walk_mut().ex.runs.is_empty() {
            let n = self.views.walk_mut().ex.runs.len();
            let i = ((self.lesson.walk.progress() * n as f64) as usize).min(n - 1);
            Some(self.views.walk_mut().ex.runs[i])
        } else {
            None
        };
        if at == self.views.walk_mut().ex.lit {
            return false;
        }
        self.views.walk_mut().ex.lit = at;
        let mut follow = None;
        for (i, ex) in self.views.walk_mut().ex.list.iter_mut().enumerate() {
            let want = at.filter(|r| r.ex == i).and_then(|r| {
                let (a, b) = (*ex.at.get(r.from as usize)?, *ex.at.get(r.to as usize)?);
                follow = ex.row_key(r.from);
                Some((r, a, b))
            });
            match &mut ex.kit {
                Some(kit) => {
                    kit.set_lit(want.map(|(r, ..)| (r.from, r.to)));
                }
                None => {
                    let want = want.map(|(_, a, b)| rune_kit::diff::LineRange { file: 0, start: rune_kit::diff::LineRef::new(a.0, a.1), end: rune_kit::diff::LineRef::new(b.0, b.1) });
                    if ex.doc.selection() != want {
                        ex.doc.set_selection(want);
                    }
                }
            }
        }
        self.views.walk_mut().ex.follow = follow;
        true
    }

    /// The key of the element a stop of the Read page is, for scrolling it into view.
    fn stop_key(&self, stop: Stop) -> String {
        match stop {
            Stop::Excerpt(i) => crate::read::head_key(i),
            Stop::Line(i, k) => self.views.walk().ex.list.get(i).and_then(|ex| ex.row_key(k)).unwrap_or_else(|| crate::read::head_key(i)),
            Stop::Also(j) => crate::read::also_key(j),
            Stop::Question(q) => crate::read::question_key(q),
        }
    }
}
