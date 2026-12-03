//! The Walkthrough player's code panel: a step's excerpts stacked, each under its own header (the file's icon and path, the signature of its hunk
//! and what the excerpt adds and removes), with its caption under the header, its lines on Review's column grid and its notes listed under the lines.
//! A step with one excerpt and no caption or notes is what the panel always was. The first excerpt's header is the panel's fixed head; the
//! others scroll with the lines. In the player a header is the press that opens its excerpt in Review ([`open_head`]); Read draws its own.
//!
//! A note's letter (A, B, C... in order across the whole step, `rundr_explain::model::note_letter`) stands in column A of the line it is on, in
//! place of the seen mark, and again in column A before the note's words under the excerpt: the same grid as the lines, so nothing here is off it.
//! When an excerpt's hunk is not in this diff the excerpt's own text is shown, without numbers.

use super::layout::{self, COUNTS_END, GAP, ICON, SLOT, TEXT_PAD, TRAIL, space};
use super::sizing::{HEAD_H, Sizes};
use super::stale;
use super::steps;
use super::view::{self, ADV, CodeLine, LINE_H, Look};
use super::ChangeView;
use crate::state::Rundr;
use crate::views;
use rune::{Cursor, ScrollSpec, Tx, col, el, row, text, El};
use rune_kit::diff::LineKind;
use rune_kit::Kit;
use rundr_explain::model::{ExcerptNote, ExcerptRef, Step};

/// The rows a header and its rule take in the scroll (`HEAD_H` is 41 and a row 20, so a header rounds up to three).
const HEADER_ROWS: usize = 3;
/// How wide a character of a note's words is taken to be when counting how many lines they wrap to: the proportional face is a little narrower
/// than the code's.
const NOTE_ADV: f32 = ADV * 0.9;
/// What column C starts at, about, for counting a note's lines before a layout has said (the grid, its padding and the trailing space).
const NOTE_SIDE: f32 = 120.0;

/// The key of the n-th excerpt's header: the fixed head of the panel for the first, a row of the scroll for the others.
fn head_key(i: usize) -> String {
    if i == 0 { "walk-code-head".to_owned() } else { format!("walk-code-head-{i}") }
}

/// The key of the "Open in Review" words in the n-th excerpt's header (the player's only: Read's headers say nothing of it).
fn open_key(i: usize) -> String {
    if i == 0 { "walk-code-open".to_owned() } else { format!("walk-code-open-{i}") }
}

/// The key of a line's row: `l<line>` in the first excerpt (as it always was), `e<n>l<line>` in the others.
pub(super) fn line_key(excerpt: usize, line: usize) -> String {
    if excerpt == 0 { format!("l{line}") } else { format!("e{excerpt}l{line}") }
}

/// How many lines a text of `chars` characters takes in a column of `cols` (at least one).
fn wrapped(chars: usize, cols: usize) -> usize {
    chars.div_ceil(cols.max(1)).max(1)
}

/// How many characters of a note's words fit on a line of the panel, about.
fn note_cols(v: &ChangeView) -> usize {
    if v.main_w > 0.0 { (((v.main_w - NOTE_SIDE) / NOTE_ADV).floor() as usize).max(20) } else { 100 }
}

/// How many lines of `excerpt` the panel draws: those of its hunk when the hunk is in the diff (the range held to it), else those of its own text.
pub(super) fn line_count(v: &ChangeView, excerpt: &ExcerptRef) -> usize {
    // A stale excerpt has no lines of the change to move over: its old text is shown folded, dimmed, and the cursor never goes into it.
    if excerpt.stale {
        return 0;
    }
    match steps::hunk_len(&v.index, excerpt.hunk_id) {
        Some(len) => steps::span(excerpt, len).map_or(0, |(a, b)| (b - a) as usize + 1),
        None => excerpt.excerpt.split('\n').count(),
    }
}

/// How many rows of [`LINE_H`] the panel's scroll holds for `step`: for each excerpt its header (all but the first, whose header is the panel's
/// head), its caption row, its lines and its notes (a title row and the lines the body wraps to, estimated from the panel's width). What the
/// panel's height and its scroll are worked out from.
pub(super) fn rows_of(v: &ChangeView, step: &Step) -> usize {
    let cols = note_cols(v);
    step.excerpts()
        .enumerate()
        .map(|(i, e)| {
            let header = usize::from(i > 0) * HEADER_ROWS;
            if e.stale {
                // The one row of its words and the old text where it is shown.
                let shown = if v.stale_open.contains(&(v.walk.step, i)) { e.excerpt.split('\n').count() } else { 0 };
                return header + 1 + shown;
            }
            let notes: usize = e.notes.iter().map(|n| 1 + wrapped(n.body.chars().count(), cols)).sum();
            header + usize::from(!e.caption.is_empty()) + line_count(v, &e) + notes
        })
        .sum()
}

/// One excerpt's pieces.
pub(super) struct Part {
    pub(super) head: El,
    pub(super) caption: Option<El>,
    pub(super) lines: Vec<El>,
    pub(super) notes: Vec<El>,
    /// The widest line, in columns.
    pub(super) widest: u32,
    /// The number each line of the excerpt has (the new side's, else the old), for the notes that name a line.
    pub(super) numbers: Vec<Option<u32>>,
}

/// What the Read layout gives [`part`] besides the lines: where its cursor is, which note is lit, and what it needs to draw the notes the person
/// has written (saved ones under their line, the composer) the way Review does.
pub(super) struct Reading<'a> {
    pub(super) s: &'a Rundr,
    pub(super) k: &'a Kit,
    /// The width the code scrolls in, for the cards pinned under a line.
    pub(super) view_w: f32,
    /// The letter of the note that is lit (the pointer is on it or on its line).
    pub(super) hot: Option<char>,
    /// The line of this excerpt the cursor is on, counted from its first.
    pub(super) cursor: Option<u32>,
}

/// The header of an excerpt: the file's icon and path, the signature, what the excerpt adds and removes, on a row [`HEAD_H`] less its rule tall. With
/// `open` (the key of its words) it says "Open in Review" in small muted text before the counts: the player's header is the press that opens it
/// (see [`open_head`]), and the words are in the trailing space, so `+N −M` stays on column D.
#[allow(clippy::too_many_arguments)]
pub(super) fn head(l: &Look, digits: u32, key: String, path: &str, title: String, adds: usize, dels: usize, open: Option<String>) -> El {
    let kind = crate::icons::badge(path, ICON, l.icon).key("file-icon").a11y_hidden();
    let mut cell = row()
        .key("cell")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(GAP)
        .pl(TEXT_PAD)
        .pr(COUNTS_END)
        // The path keeps its width (its directory still gives way inside it, see `path_el`) and the signature is what is cut first.
        .child(row().key("path").items_center().child(view::path_el(l, path)))
        .child(text(title).font(l.small).color(l.muted).truncate().min_w(0.0).shrink().key("signature"))
        .child(row().key("space").grow(1.0).a11y_hidden());
    if let Some(key) = open {
        cell = cell.child(text("Open in Review").font(l.small).color(l.muted).single_line().key(key));
    }
    if let Some(d) = view::delta(l, adds, dels) {
        cell = cell.child(d);
    }
    let lead = view::lead(l, digits, HEAD_H - space::HAIR, el().key("slot").size(SLOT, SLOT).a11y_hidden(), Some(kind));
    row().key(key).w_full().h(HEAD_H - space::HAIR).items_center().fill(l.header_bg).child(lead).child(cell)
}

/// The player's header of excerpt `i` of the step as a press: it opens that excerpt in Review (the first, the step, which is what `Enter` does and
/// what the transport's "Open in Review" button did). Pointer cursor and the kit's hover fill as Read's header, a button for assistive technology
/// named for the path, and a tooltip (with the key for the first); it leaves the keys with the view.
fn open_head(l: &Look, head: El, i: usize, path: &str) -> El {
    let head = head.cursor(Cursor::Pointer).hover(l.hover).role("button").label(format!("Open in Review: {path}"));
    if i == 0 {
        let head = head.on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": "open" }), tx));
        return views::tip(super::view::leaves_keys(head), "Open this step in Review").help_keys(["Enter"]);
    }
    let head = head.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
        if let Some(id) = s.change_front().map(str::to_owned) {
            s.read_open_excerpt(&id, i, tx);
        }
    });
    views::tip(super::view::leaves_keys(head), "Open this excerpt in Review")
}

/// The columns A and B of a row that has none of their contents (a caption's, a note's text): the bar's width, the slot (with `mark` in it) and
/// the gutter, so the words that follow start where the code does.
pub(super) fn grid(l: &Look, digits: u32, mark: Option<El>) -> [El; 3] {
    let slot = row().key("mark").w(SLOT).self_stretch().justify_center().items_start().a11y_hidden();
    let slot = match mark {
        Some(m) => slot.pt((LINE_H - ICON) / 2.0).child(m),
        None => slot,
    };
    [el().key("edge").w(l.bar).self_stretch().a11y_hidden(), slot, el().key("gutter").w(layout::gutter_w(l.adv, digits, l.cells())).self_stretch().a11y_hidden()]
}

/// The caption of an excerpt: one row of its words in column C, cut with an ellipsis (the tooltip has them whole).
fn caption(l: &Look, digits: u32, key: String, words: &str) -> El {
    let [edge, slot, gutter] = grid(l, digits, None);
    let shown = text(words.to_owned()).font(l.dir).color(l.muted).truncate().min_w(0.0).shrink().key("caption-words");
    let cell = row().key("cell").grow(1.0).min_w(0.0).items_start().pl(TEXT_PAD).pr(TRAIL).child(shown);
    row().key(key).w_full().min_h(LINE_H).items_start().help(words.to_owned()).child(edge).child(slot).child(gutter).child(cell)
}

/// A note under its excerpt: its letter in column A, then its title (with the line it is on) and its body, wrapped, in column C.
pub(super) fn note(l: &Look, digits: u32, key: String, letter: char, n: &ExcerptNote, number: Option<u32>) -> El {
    let [edge, slot, gutter] = grid(l, digits, Some(view::letter_chip(l, letter)));
    let mut title = row().key("note-head").items_center().gap(GAP).child(text(n.title.clone()).font(l.label).color(l.text).single_line().key("note-title"));
    if let Some(no) = number {
        title = title.child(text(format!("line {no}")).font(l.small).color(l.faint).single_line().key("note-line"));
    }
    let body = text(n.body.clone()).font(l.dir).color(l.muted).wrap().w_full().key("note-body");
    let cell = col().key("cell").grow(1.0).min_w(0.0).pl(TEXT_PAD).pr(TRAIL).child(title).child(body);
    row()
        .key(key)
        .w_full()
        .min_h(2.0 * LINE_H)
        .items_start()
        .role("listitem")
        .label(format!("Note {letter}: {}. {}", n.title, n.body))
        .child(edge)
        .child(slot)
        .child(gutter)
        .child(cell)
}

/// The pieces of excerpt `i` of step `n`. `reading` is the Read layout's: its cursor and lit note on the lines, and the person's notes among them.
pub(super) fn part(v: &ChangeView, l: &Look, k: &Kit, i: usize, e: &ExcerptRef, letters: &[(char, usize, &ExcerptNote)], reading: Option<&Reading>) -> Part {
    if e.stale {
        return stale_part(v, l, k, i, e);
    }
    let digits = v.gutter_digits();
    let letter_at = |line: u32| letters.iter().find(|(_, at, n)| *at == i && n.line == line).map(|(ch, _, _)| *ch);
    // A line in the Read layout is pressed to put the cursor on it, and a lettered one lights its note while the pointer is on it.
    let wired = |row: El, inside: u32, letter: Option<char>| -> El {
        if reading.is_none() {
            return row;
        }
        let row = row.on_press_tx(move |s: &mut Rundr, _tx: &mut Tx| s.read_cursor_to(super::read::Stop::Line(i, inside)));
        match letter {
            Some(ch) => row.on_hover_change(move |s: &mut Rundr, over: bool, _tx: &mut Tx| s.read_hot(over.then_some(ch))),
            None => row,
        }
    };
    let mut lines: Vec<El> = Vec::new();
    let (mut adds, mut dels, mut widest) = (0usize, 0usize, 0u32);
    let mut numbers: Vec<Option<u32>> = Vec::new();
    let title = match v.excerpt_place(e) {
        Some((f, h)) => {
            let (f, h) = (f as usize, h as usize);
            let hunk = &v.diff.files()[f].hunks[h];
            let end = (e.line_end as usize).min(hunk.lines.len().saturating_sub(1));
            let inserts = reading.map(|_| v.inserts());
            for at in e.line_start as usize..=end {
                let Some(ln) = hunk.lines.get(at) else { break };
                match ln.kind {
                    LineKind::Added => adds += 1,
                    LineKind::Removed => dels += 1,
                    LineKind::Context => {}
                }
                widest = widest.max(super::columns(&ln.text));
                let colours = v.line_colours(f, h, at);
                let inside = (at - e.line_start as usize) as u32;
                let letter = letter_at(inside);
                let spec = CodeLine {
                    kind: ln.kind,
                    old: ln.old,
                    new: ln.new,
                    code: &ln.text,
                    colours: &colours,
                    words: &ln.changes,
                    no_newline: ln.no_newline,
                    seen: v.line_seen(f, h, at),
                    note: reading.is_some() && v.has_note(f, h, at as u32),
                    selected: false,
                    emphasised: reading.is_some_and(|r| r.hot.is_some() && r.hot == letter),
                    selectable: false,
                    buffer: false,
                    quiet: false,
                };
                numbers.push(ln.new.or(ln.old));
                let here = reading.is_some_and(|r| r.cursor == Some(inside));
                lines.push(wired(view::code_row_with(v, l, usize::MAX, &spec, here, letter).key(line_key(i, at)), inside, letter));
                // The notes the person wrote on this line sit under it, as in Review, and so does the composer that is writing one.
                if let (Some(r), Some(inserts)) = (reading, inserts.as_ref()) {
                    // The request's threads on this line sit under it too, read-only (the same rows Review draws).
                    for placed in inserts.threads.iter().filter(|p| (p.f, p.h) == (f as u32, h as u32) && p.after == at as u32) {
                        lines.push(super::discussview::thread_row(v, l, k, placed.t as usize, false, r.view_w).key(format!("read-thread-{}", placed.t)));
                    }
                    for placed in inserts.notes.iter().filter(|p| (p.f, p.h) == (f as u32, h as u32) && p.after == Some(at as u32)) {
                        if inserts.compose.is_some_and(|c| c.editing == Some(placed.n)) {
                            continue;
                        }
                        lines.push(super::panels::saved_row(v, l, placed.n as usize, false, r.view_w));
                    }
                    if inserts.compose.is_some_and(|c| (c.f, c.h) == (f as u32, h as u32) && c.after == Some(at as u32)) {
                        lines.push(super::panels::compose_row(r.s, v, l, r.k, r.view_w).key(super::read::READ_COMPOSE));
                    }
                }
            }
            v.hunk_title(f, h)
        }
        None => {
            for (at, raw) in e.excerpt.lines().enumerate() {
                let (kind, code) = match raw.chars().next() {
                    Some('+') => (LineKind::Added, &raw[1..]),
                    Some('-') => (LineKind::Removed, &raw[1..]),
                    Some(_) => (LineKind::Context, &raw[raw.char_indices().nth(1).map_or(raw.len(), |(at, _)| at)..]),
                    None => (LineKind::Context, raw),
                };
                match kind {
                    LineKind::Added => adds += 1,
                    LineKind::Removed => dels += 1,
                    LineKind::Context => {}
                }
                widest = widest.max(super::columns(code));
                let letter = letter_at(at as u32);
                let spec = CodeLine {
                    kind,
                    old: None,
                    new: None,
                    code,
                    colours: &[],
                    words: &[],
                    no_newline: false,
                    seen: false,
                    note: false,
                    selected: false,
                    emphasised: reading.is_some_and(|r| r.hot.is_some() && r.hot == letter),
                    selectable: false,
                    buffer: false,
                    quiet: false,
                };
                numbers.push(None);
                let here = reading.is_some_and(|r| r.cursor == Some(at as u32));
                lines.push(wired(view::code_row_with(v, l, usize::MAX, &spec, here, letter).key(line_key(i, at)), at as u32, letter));
            }
            e.hunk_ref.to_owned()
        }
    };
    let notes = letters
        .iter()
        .filter(|(_, at, _)| *at == i)
        .map(|(letter, _, n)| note(l, digits, format!("note-{letter}"), *letter, n, numbers.get(n.line as usize).copied().flatten()))
        .collect();
    let caption = (!e.caption.is_empty()).then(|| caption(l, digits, format!("caption-{i}"), e.caption));
    Part { head: head(l, digits, head_key(i), e.path, title, adds, dels, reading.is_none().then(|| open_key(i))), caption, lines, notes, widest, numbers }
}

/// The pieces of a stale excerpt (see [`stale`]): its header (the path, "outdated"), the one row that says it no longer matches the change and holds
/// the disclosure, and, where the person asked for it, the old text, dimmed. No row of it is pressable, none marks anything seen, and it has no notes: all
/// of that is about lines the change no longer has.
fn stale_part(v: &ChangeView, l: &Look, k: &Kit, i: usize, e: &ExcerptRef) -> Part {
    let digits = v.gutter_digits();
    let open = v.stale_open.contains(&(v.walk.step, i));
    let mut lines: Vec<El> = Vec::new();
    let mut widest = 0u32;
    if open {
        for (at, raw) in e.excerpt.lines().enumerate() {
            let (kind, code) = match raw.chars().next() {
                Some('+') => (LineKind::Added, &raw[1..]),
                Some('-') => (LineKind::Removed, &raw[1..]),
                Some(_) => (LineKind::Context, &raw[raw.char_indices().nth(1).map_or(raw.len(), |(at, _)| at)..]),
                None => (LineKind::Context, raw),
            };
            widest = widest.max(super::columns(code));
            let spec = CodeLine { kind, old: None, new: None, code, colours: &[], words: &[], no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: false, quiet: false };
            lines.push(view::code_row_with(v, l, usize::MAX, &spec, false, None).key(line_key(i, at)).opacity(view::DIMMED));
        }
    }
    Part { head: head(l, digits, head_key(i), e.path, "outdated".to_owned(), 0, 0, None), caption: Some(stale::excerpt_row(l, k, digits, i, open)), lines, notes: Vec::new(), widest, numbers: Vec::new() }
}

/// The code panel of step `n`: its first excerpt's header fixed on top, then, in one scroll, everything the step quotes. `sizes.code` is its
/// height, header included.
pub(super) fn panel(s: &Rundr, v: &ChangeView, step: &Step, n: usize, k: &Kit, sizes: Sizes) -> El {
    let c = &k.c;
    let l = Look::new(k, s.settings.change_style);
    let letters = step.lettered_notes();
    let mut fixed: Option<El> = None;
    let mut body: Vec<El> = Vec::new();
    let mut widest = 0u32;
    let rule = |key: String| el().key(key).w_full().h(space::HAIR).fill(c.border_muted).a11y_hidden();
    // The viewport's width as the last frame laid it out, so the rows fill it when the code is narrower than it.
    let view_w = rune::memo::layout(&super::player::code_key(n)).map_or(0.0, |r| r[2]);
    // What is not code (a header, a caption, a note) is as wide as the viewport and stays at its left edge while long lines scroll sideways under
    // it, so a note's words wrap at the width the person sees.
    let pin = |e: El| view::pinned(e, view_w);
    for (i, e) in step.excerpts().enumerate() {
        let p = part(v, &l, k, i, &e, &letters, None);
        widest = widest.max(p.widest);
        // A header presses open its excerpt in Review; a stale one is not a place in the diff and opens nothing.
        let head = if e.stale { p.head } else { open_head(&l, p.head, i, e.path) };
        if i == 0 {
            fixed = Some(head);
        } else {
            body.push(pin(head));
            body.push(pin(rule(format!("rule-{i}"))));
        }
        body.extend(p.caption.map(pin));
        body.extend(p.lines);
        body.extend(p.notes.into_iter().map(pin));
    }
    let content_w = layout::text_x(l.adv, v.gutter_digits(), l.bar, l.cells()) + widest as f32 * l.adv + TRAIL;
    let scroll = col()
        .key(super::player::code_key(n))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(l.bg)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_xy()
        .child(col().key("lines").w_full().min_w(content_w.max(view_w)).role("list").label("Code of the step").children(body));
    let scroll = crate::scrolls::bar(crate::theme::pal(k.dark), scroll);
    col().key("walk-code").w_full().h(sizes.code).children(fixed).child(rule("rule".to_owned())).child(scroll)
}
