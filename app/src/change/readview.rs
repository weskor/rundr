//! Drawing the Read layout of Walkthrough mode (`read` is what it does): one step per page, in a column that scrolls vertically beside the steps'
//! rail (or without it, where the card is narrow and the steps are a dropdown of the strip). Kit tokens and components only; every button that presses
//! leaves the keyboard with the view (`view::leaves_keys`), and every row of code is on Review's column grid (`layout`).
//!
//! The page, top to bottom: a strip ("Step n of m", previous and next with their keys, the Read | Play control, the speaker), the step's title in the
//! kit's largest content heading and its narration as prose at a comfortable measure, the look-closely callout, the Map (the diagram, folded unless
//! opened), the excerpts (a header, a caption, the code with its lettered notes beside it or under it), "Also in this step", "Questions to consider"
//! and the footer with its one primary button. The rest of the walkthrough is a page of its own, in the same shapes.

use super::diagram::{self, Frame};
use super::layout::{self, GAP, ICON, TRAIL, space, ty};
use super::mermaid_view;
use super::read::{self, Stop, head_key};
use super::stack;
use super::stepstrip;
use super::view::{self, Look, leaves_keys, path_el, row_plain};
use super::{ChangeView, steps::Check};
use crate::icons;
use crate::settings::WalkLayout;
use crate::state::Rundr;
use crate::views;
use rune::{Cursor, El, ScrollPos, Span, TextHighlight, TextStyle, Tx, col, el, icon, rich, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, MarkdownStyle, Placement, SegmentedControl, popover, scrim};
use rune_theme_opencode::icons as ic;
use rundr_explain::model::{ExcerptNote, ExcerptRef, Look as StepLook, Step};
use serde_json::json;

/// The page's side padding and the room above its first block and below its last.
const PAGE_PAD: f32 = space::XL;
/// The column the notes of an excerpt stand in, to the right of it, and the gap before it.
const NOTES_W: f32 = layout::PANEL_W;
const NOTES_GAP: f32 = space::LG;
/// The height of a pressable row of a list (an also-file, a file of the rest, a step of the dropdown).
const ROW_H: f32 = layout::row::TALL;
/// The steps' dropdown: its width and the most of it that shows before its list scrolls.
const DROPDOWN_W: f32 = 440.0;
const DROPDOWN_LIST_MAX: f32 = 360.0;
/// Seventy-two characters of typical prose: what the measure is set by.
const SAMPLE: &str = "A step reads best at this width: long enough to hold a thought, short en";

/// Body copy as the kit's Markdown sets it (14 on a 22.4 line), for the narration, the callout and the captions of notes.
fn prose_style(k: &Kit) -> TextStyle {
    TextStyle { line_height: 22.4, ..k.ty.body }
}

/// How wide a line of prose is: about [`read::MEASURE_CHARS`] characters of the kit's body type.
fn measure(k: &Kit) -> f32 {
    debug_assert_eq!(SAMPLE.chars().count(), read::MEASURE_CHARS);
    rune::text::measure(SAMPLE, &[], prose_style(k), None).0.ceil()
}

/// The width the page's content has: the column the last layout reported, less the page's sides.
fn page_width(v: &ChangeView) -> f32 {
    if v.main_w > 0.0 { (v.main_w - 2.0 * PAGE_PAD).max(240.0) } else { 640.0 }
}

// ---- the page --------------------------------------------------------------------------------------------------------------------------

/// What a person sees in Walkthrough mode with the Read layout: the steps' rail (where the card has room for it) and the column of the page.
pub fn build(s: &Rundr, v: &ChangeView, k: &Kit, space: &str) -> El {
    let c = &k.c;
    let n = v.walk.step.min(v.steps().len().saturating_sub(1));
    let rest = v.walk.closing && !v.rest().is_empty();
    let side = (!read::rail_folded(v.tree.card_w)).then(|| stepstrip::rail_with(v, k, (!rest).then_some(n)));
    let key = space.to_owned();
    let page = v.read_page();
    let frame = v.read.frame.clone();
    let cell = frame.scroll.clone();
    let content = if rest { rest_page(s, v, k) } else { step_page(s, v, k, space, n) };
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(c.bg_base).on_scroll_offset(move |p: ScrollPos| cell.set([p.offset[1], p.max[1], p.viewport[1]])).drawn_rect_into(&frame.view);
    let scroll = crate::scrolls::area(crate::theme::pal(k.dark), &read::scroll_key(page), crate::scrolls::Cue::Body, viewport, content);
    let main = col()
        .key("walk-main")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .on_layout(move |s: &mut Rundr, r: [f32; 4]| s.walk_main_box(&key, [r[2], r[3]]))
        .child(strip(s, v, k, rest))
        .child(scroll);
    row().key("walk").w_full().grow(1.0).min_h(0.0).children(side).child(main)
}

/// The Read | Play control: the layout of Walkthrough mode (`v`), kept in settings.json. A press leaves the keyboard with the view.
pub(super) fn layout_control(k: &Kit, current: WalkLayout) -> El {
    let selected = WalkLayout::ALL.iter().position(|l| *l == current);
    let labels = WalkLayout::ALL.map(WalkLayout::label);
    let control = SegmentedControl::new(&labels, selected)
        .label("Layout")
        .width(Some(132.0))
        .on_pick(|s: &mut Rundr, i: usize, tx: &mut Tx| {
            s.run("change.walk", json!({ "to": if i == 0 { "layout-read" } else { "layout-play" } }), tx);
            tx.blur();
        })
        .build(k)
        .key("walk-layout");
    views::tip(control, "Layout: Read a page per step, or Play the narration").help_keys(["space", "p"])
}

/// The strip across the top of the page: where it is, previous and next (their keys are in the tooltips, as for every control), the layout control and the speaker.
fn strip(s: &Rundr, v: &ChangeView, k: &Kit, rest: bool) -> El {
    let c = &k.c;
    let count = v.steps().len();
    let folded = read::rail_folded(v.tree.card_w);
    let label = if rest { format!("After step {count}") } else { format!("Step {} of {count}", v.walk.step + 1) };
    let first = !rest && v.walk.previous_live().is_none();
    let last = v.read_next() == read::Next::Finish;
    let mut line = row().key("step-line").w_full().h(stepstrip::STRIP_LINE_H).px(space::INSET).gap(space::SM).center_y();
    line = line.child(stepstrip::step_count(v, k, label, folded));
    line = line.children(stepstrip::step_arrows(s, k, ["read-prev", "read-next-step"], first, last || (rest && count == 0))).child(row().key("step-space").grow(1.0).a11y_hidden()).child(layout_control(k, WalkLayout::Read));
    if crate::speech::supported() {
        let speaking = v.walk.playing;
        let b = IconButton::new(if s.settings.speak_narration { &icons::SPEAKER } else { &icons::SPEAKER_MUTED })
            .control_size(ControlSize::Large)
            .variant(IconButtonVariant::GhostMuted)
            .label(if speaking { "Pause narration" } else { "Speak this step" })
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", json!({ "to": "play" }), tx))
            .build(k)
            .key("read-speak");
        line = line.child(views::tip_keys(&s.keymap, leaves_keys(b), if speaking { "Pause narration" } else { "Speak this step" }, Some("change.walk:play")));
    }
    col().key("step-strip").w_full().child(line).child(el().key("rule").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden())
}

/// The page of step `n`.
fn step_page(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, n: usize) -> El {
    let step = &v.steps()[n];
    let l = {
        let mut l = Look::new(k, s.settings.change_style);
        l.wrap = v.wrap;
        l
    };
    let width = measure(k);
    let mut page = col().key("read-page").w_full().px(PAGE_PAD).pt(space::XL).pb(space::XXL).gap(space::XL);
    page = page.child(head(s, v, k, space, n, step, width));
    if let Some(look) = &step.look {
        page = page.child(callout(k, look, width));
    }
    if let Some(map) = map(s, v, k, n) {
        page = page.child(map);
    }
    let right = read::notes_right(v.tree.card_w);
    let letters = step.lettered_notes();
    let cursor = v.read_cursor();
    for (i, e) in step.excerpts().enumerate().take(read::MAX_BLOCKS) {
        page = page.child(excerpt(s, v, k, &l, step, i, &e, &letters, right, cursor));
    }
    if let Some(also) = also(s, v, k, &l, step, cursor) {
        page = page.child(also);
    }
    if let Some(questions) = questions(s, v, k, step, cursor) {
        page = page.child(questions);
    }
    page.child(footer(v, k, false))
}

/// The step's title and its narration. A fenced ```` ```mermaid ```` block in the narration is a diagram (see `mermaid_view`) and the prose around it stays
/// plain text, in full ink, with the word being spoken lit where it is; a narration with no such block is one paragraph, as it always was.
fn head(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, n: usize, step: &Step, width: f32) -> El {
    let c = &k.c;
    let title = text(step.title.clone()).font(ty::page_title(k)).color(c.text_base).wrap().key("read-title").max_w(width);
    let style = prose_style(k);
    let word = v.walk.word();
    // Spoken, the word being said is lit; at rest the prose is plain text in full ink.
    let lit = if s.speech.available() && v.walk.playing { usize::try_from(word).ok().and_then(|i| v.walk.schedule().and_then(|sc| sc.words.get(i))) } else { None };
    // `text` is a run of the narration that starts at `offset` in it.
    let paragraph = |text_of: &str, offset: usize, key: String| {
        let lit = lit.map(|w| w.range.clone()).filter(|r| r.start >= offset && r.end <= offset + text_of.len()).map(|r| r.start - offset..r.end - offset);
        let prose = match lit {
            Some(w) => {
                let wash = k.alpha(c.text_accent, if k.dark { 0.24 } else { 0.16 });
                rich(text_of.to_owned(), vec![Span::new(w.start, w.end).color(c.text_accent)]).font(style).color(c.text_base).text_highlight(TextHighlight::new(w, wash).color(c.text_accent).key(super::player::WORD_KEY))
            }
            None => text(text_of.to_owned()).font(style).color(c.text_base),
        };
        prose.wrap().key(key).max_w(width)
    };
    let site = mermaid_view::Site { panes: &v.mermaid, home: mermaid_view::Home::Change, k, style: MarkdownStyle::from_kit(k), space, scope: format!("read-{n}"), width };
    let head = col().key("read-head").w_full().gap(space::MD).child(title);
    match site.flow(&step.narration, |range, i| paragraph(&step.narration[range.clone()], range.start, if i == 0 { "read-prose".to_owned() } else { format!("read-prose-{i}") })) {
        Some(runs) => head.children(runs),
        None => head.child(paragraph(&step.narration, 0, "read-prose".to_owned())),
    }
}

/// A step that needs a close look: a neutral callout (the second layer and a hairline, no hue: warning yellow is for caveat marks and "Updated" only)
/// with an eye, the kind of judgement it is and why.
fn callout(k: &Kit, look: &StepLook, width: f32) -> El {
    let c = &k.c;
    let words = col()
        .key("read-look-words")
        .gap(space::XS)
        .shrink()
        .min_w(0.0)
        .child(text(look.kind().label()).font(ty::view_title(k)).color(c.text_base).key("read-look-kind"))
        .child(text(look.reason.clone()).font(prose_style(k)).color(c.text_base).wrap().key("read-look-reason"));
    row()
        .key("read-look")
        .role("status")
        .label(format!("Look closely: {}: {}", look.kind().label(), look.reason))
        .w_full()
        .max_w(width)
        .px(space::INSET)
        .py(space::MD)
        .gap(space::SM)
        .items_start()
        .radius(k.radius.md)
        .fill(c.layer_02)
        .border(space::HAIR, c.border_base)
        .child(row().key("read-look-icon").size(layout::icon::REGULAR, layout::control::SMALL).center().a11y_hidden().child(icon(&ic::EYE, layout::icon::MARK).color(c.icon_base)))
        .child(words)
}

// ---- the map ---------------------------------------------------------------------------------------------------------------------------

/// "Map · 6 nodes": a one-line row with a chevron that opens the diagram at this step's state, edges whole (nothing is drawn in over time here).
/// Folded unless `d` (or a press) opened it, which is remembered. A walkthrough with no nodes has none.
fn map(s: &Rundr, v: &ChangeView, k: &Kit, n: usize) -> Option<El> {
    let c = &k.c;
    let w = v.walkthrough.as_ref().filter(|w| !w.nodes.is_empty())?;
    let open = s.settings.walk_map;
    let words = format!("Map \u{b7} {} node{}", w.nodes.len(), if w.nodes.len() == 1 { "" } else { "s" });
    let head = row()
        .key("read-map-head")
        .w_full()
        .h(ROW_H)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .radius(k.radius.md)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{words}, {}", if open { "open" } else { "collapsed" }))
        .help(if open { "Collapse the map" } else { "Open the map" })
        .help_keys(["space", "m"])
        .hover(k.alpha(c.text_base, if k.dark { 0.06 } else { 0.035 }))
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", json!({ "to": "map" }), tx))
        .child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, layout::icon::REGULAR).color(c.icon_base).key("read-map-chevron"))
        .child(text(words).font(k.ty.ui_medium).color(c.text_muted).single_line().key("read-map-words"));
    let mut section = col().key("read-map").w_full().gap(space::SM).child(head);
    if open {
        let width = page_width(v);
        let column = if v.main_h > 0.0 { v.main_h } else { 600.0 };
        let need = v.need(width, column);
        let height = need.full.clamp(160.0, 480.0);
        if let (Some(placed), Some(total)) = (v.placed([width, height]), v.walk.schedule().map(|sc| sc.total)) {
            // At rest at the start of the step, its edges are whole.
            let frame = Frame { walkthrough: w, plan: &v.plan, step: n, t: 0.0, total, playing: false };
            let drawing = diagram::draw(&placed, &frame, k);
            let stage = col().key("read-map-stage").w_full().h(height).fill(c.bg_base).radius(k.radius.md).clip_rounded(k.radius.md).border(space::HAIR, c.border_weak);
            section = section.child(if placed.scrolls() { stage.child(col().key("read-map-pan").w_full().grow(1.0).min_h(0.0).scroll_xy().child(drawing)) } else { stage.child(drawing) });
        }
    }
    Some(section)
}

// ---- an excerpt ------------------------------------------------------------------------------------------------------------------------

/// A bordered block: the header (the file's icon and path, the hunk's signature, `+N −M`: a press opens the excerpt in Review), the caption, the
/// code on Review's grid with the lettered notes, and the notes themselves, to the right of the block where the card is wide and under it where not.
#[allow(clippy::too_many_arguments)]
fn excerpt(s: &Rundr, v: &ChangeView, k: &Kit, l: &Look, step: &Step, i: usize, e: &ExcerptRef, letters: &[(char, usize, &ExcerptNote)], right: bool, cursor: Option<Stop>) -> El {
    let key = format!("read-code-{i}");
    let view_w = rune::memo::layout(&key).map_or(0.0, |r| r[2]);
    let hot = v.read.hot;
    let at = match cursor {
        Some(Stop::Line(j, line)) if j == i => Some(line),
        _ => None,
    };
    let reading = stack::Reading { s, k, view_w, hot, cursor: at };
    let p = stack::part(v, l, k, i, e, letters, Some(&reading));
    let digits = v.gutter_digits();
    let on_head = cursor == Some(Stop::Excerpt(i));
    let head = p.head.key(head_key(i));
    // A stale excerpt is not a place in the diff: its header opens nothing, and is not a button.
    let mut head = if e.stale {
        head.label(format!("{}: outdated", e.path)).help("This excerpt no longer matches the change")
    } else {
        head.cursor(Cursor::Pointer).hover(l.hover).role("button").label(format!("{}: open in Review", e.path)).help("Open this excerpt in Review").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.read_cursor_to(Stop::Excerpt(i));
            if let Some(id) = s.change_front().map(str::to_owned) {
                s.read_open_excerpt(&id, i, tx);
            }
        })
    };
    if on_head {
        head = head.child(view::cursor_mark(l));
    }
    let rule = |key: String| el().key(key).w_full().h(space::HAIR).fill(l.border).a11y_hidden();
    let mut block = col().key(format!("read-excerpt-{i}")).w_full().min_w(0.0).radius(k.radius.md).clip_rounded(k.radius.md).border(1.0, l.border).fill(l.bg).drawn_rect_into(&v.read.frame.blocks[i.min(read::MAX_BLOCKS - 1)]);
    block = block.child(head).child(rule(format!("read-rule-{i}")));
    if e.stale {
        block = block.children(p.caption);
    } else if !e.caption.is_empty() {
        block = block.child(caption(l, digits, i, e.caption));
    }
    let content_w = layout::text_x(l.adv, digits, l.bar, l.cells()) + p.widest as f32 * l.adv + TRAIL;
    let lines = col().key("lines").w_full().role("list").label("Code of the excerpt").children(p.lines);
    let code = col().key(key).w_full().fill(l.bg);
    block = block.child(if l.wrap { code.child(lines) } else { code.scroll_x().child(lines.min_w(content_w.max(view_w))) });
    let notes: Vec<(char, &ExcerptNote)> = letters.iter().filter(|(_, at, _)| *at == i).map(|(ch, _, n)| (*ch, *n)).collect();
    if notes.is_empty() {
        return block;
    }
    if right {
        let mut column = col().key(format!("read-notes-{i}")).w(NOTES_W).gap(space::SM).role("list").label("Notes");
        for (ch, n) in notes {
            let number = p.numbers.get(n.line as usize).copied().flatten();
            column = column.child(note_card(k, l, ch, n, number, hot == Some(ch)));
        }
        return row().key(format!("read-excerpt-row-{i}")).w_full().gap(NOTES_GAP).items_start().child(block.grow(1.0)).child(column);
    }
    let mut under = col().key(format!("read-notes-{i}")).w_full().role("list").label("Notes");
    for (note, (ch, _)) in p.notes.into_iter().zip(notes) {
        let hover = move |s: &mut Rundr, over: bool, _tx: &mut Tx| s.read_hot(over.then_some(ch));
        under = under.child(if hot == Some(ch) { note.fill(l.cursor) } else { note }.on_hover_change(hover));
    }
    let _ = step;
    block.child(rule(format!("read-notes-rule-{i}"))).child(under)
}

/// The caption of an excerpt, above its code in muted words, in column C: all of it, wrapped.
fn caption(l: &Look, digits: u32, i: usize, words: &str) -> El {
    let [edge, slot, gutter] = stack::grid(l, digits, None);
    let shown = text(words.to_owned()).font(l.dir).color(l.muted).wrap().w_full().key("caption-words");
    let cell = row().key("cell").grow(1.0).min_w(0.0).items_start().pl(layout::TEXT_PAD).pr(TRAIL).py(space::XS).child(shown);
    row().key(format!("caption-{i}")).w_full().min_h(view::LINE_H).items_start().child(edge).child(slot).child(gutter).child(cell)
}

/// A note in the column beside its excerpt: its letter, its title (and the line it is on) and its body. Lit while the pointer is on it or on its line.
fn note_card(k: &Kit, l: &Look, letter: char, n: &ExcerptNote, number: Option<u32>, hot: bool) -> El {
    let c = &k.c;
    let mut title = row().key("note-head").items_center().gap(GAP).child(view::letter_chip(l, letter)).child(text(n.title.clone()).font(l.label).color(l.text).truncate().min_w(0.0).shrink().key("note-title"));
    if let Some(no) = number {
        title = title.child(text(format!("line {no}")).font(l.small).color(l.faint).single_line().key("note-line"));
    }
    let body = text(n.body.clone()).font(l.dir).color(l.muted).wrap().w_full().key("note-body");
    col()
        .key(format!("note-{letter}"))
        .w_full()
        .padding(space::MD)
        .gap(space::SM)
        .radius(k.radius.md)
        .border(1.0, if hot { c.icon_accent } else { l.border })
        .fill(if hot { l.cursor } else { l.bg })
        .role("listitem")
        .label(format!("Note {letter}: {}. {}", n.title, n.body))
        .on_hover_change(move |s: &mut Rundr, over: bool, _tx: &mut Tx| s.read_hot(over.then_some(letter)))
        .child(title)
        .child(body)
}

// ---- lists: also, questions ------------------------------------------------------------------------------------------------------------

/// A heading of a section of the page.
fn heading(k: &Kit, key: &'static str, words: &str) -> El {
    text(words.to_owned()).font(ty::section_heading(k)).color(k.c.text_base).key(key)
}

/// A bordered list: the rows, with a rule between them.
fn list(l: &Look, key: String, rows: Vec<El>) -> El {
    let mut out = col().key(key).w_full().radius(l.radius.md).clip_rounded(l.radius.md).border(1.0, l.border).fill(l.bg).role("list");
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            out = out.child(el().w_full().h(space::HAIR).fill(l.border).a11y_hidden());
        }
        out = out.child(r);
    }
    out
}

/// "Also in this step": the files the step is about without quoting them, in a bordered list: the file's icon and path, the note in muted words at the
/// right, `+N −M`. A press unfolds the file's diff under its row, read-only; folded again by a second press.
fn also(s: &Rundr, v: &ChangeView, k: &Kit, l: &Look, step: &Step, cursor: Option<Stop>) -> Option<El> {
    if step.also.is_empty() {
        return None;
    }
    let c = &k.c;
    let mut rows: Vec<El> = Vec::new();
    for (j, a) in step.also.iter().enumerate() {
        let open = v.read.also.contains(&j);
        let marks = v.rest_marks(&a.path);
        let here = cursor == Some(Stop::Also(j));
        let mut line = row()
            .key(read::also_key(j))
            .w_full()
            .h(ROW_H)
            .px(space::SM)
            .gap(space::SM)
            .items_center()
            .cursor(Cursor::Pointer)
            .hover(l.hover)
            .role("button")
            .label(format!("{}{}", a.path, if open { ", expanded" } else { "" }))
            .help(if open { "Collapse the diff" } else { "Expand the diff here (O opens it in Review)" })
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.read_toggle_also(&id, j, tx);
                }
            })
            .child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, ICON).color(l.icon).key("chevron"))
            .child(crate::icons::badge(&a.path, ICON, l.icon).key("file-icon").a11y_hidden())
            .child(row().key("path").items_center().min_w(0.0).shrink().child(path_el(l, &a.path)))
            .child(row().key("space").grow(1.0).a11y_hidden());
        if let Some(note) = a.note.as_deref().filter(|n| !n.is_empty()) {
            line = line.child(text(note.to_owned()).font(l.dir).color(l.muted).truncate().min_w(0.0).shrink().key("also-note"));
        }
        if let Some(d) = marks.as_ref().and_then(|m| view::delta(l, m.added as usize, m.removed as usize)) {
            line = line.child(d);
        }
        if here {
            line = line.child(view::cursor_mark(l));
        }
        let mut item = col().key(format!("read-also-item-{j}")).w_full().child(line);
        if open {
            item = item.child(el().w_full().h(space::HAIR).fill(l.border).a11y_hidden()).child(also_rows(s, v, k, l, j));
        }
        rows.push(item);
    }
    let _ = c;
    Some(col().key("read-also").w_full().gap(space::SM).child(heading(k, "read-also-head", "Also in this step")).child(list(l, "read-also-list".to_owned(), rows)))
}

/// The rows of also-file `j` as Review draws them, with no cursor and no presses of their own: its hunks, its bars of unmodified lines and its
/// code. At most [`read::ALSO_CAP`] of them; past that, "Open in Review".
fn also_rows(s: &Rundr, v: &ChangeView, k: &Kit, l: &Look, j: usize) -> El {
    let key = format!("read-also-rows-{j}");
    let Some(f) = v.also_file(j) else { return col().key(key) };
    let (range, total) = v.also_rows(f);
    let mut look = *l;
    look.split = v.drawn_split();
    let view_w = rune::memo::layout(&key).map_or(0.0, |r| r[2]);
    if look.split {
        let grids = layout::grid_w(look.adv, v.gutter_digits(), look.bar, layout::CELLS_SPLIT) + layout::DIVIDER + layout::new_gutter_w(look.adv, v.gutter_digits(), look.bar);
        look.half = if view_w > grids { ((view_w - grids) / 2.0).floor() } else { 0.0 };
    }
    let mut rows = col().key(key).w_full().fill(look.bg).role("list").label("Diff of the file");
    for i in range {
        let Some(r) = v.rows.get(i).copied() else { break };
        let el = row_plain(s, v, &look, k, i, r, view_w).key(view::row_key(r)).on_visible(move |s: &mut Rundr, visible: bool, _tx: &mut Tx| s.read_row_visible(i, visible));
        rows = rows.child(el);
    }
    if total > read::ALSO_CAP {
        let open = Button::new("Open in Review")
            .control_size(ControlSize::Small)
            .variant(ButtonVariant::Neutral)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.read_open_also(&id, j, tx);
                }
            })
            .build(k)
            .key("read-also-open");
        let words = format!("Showing the first {} of {total} rows.", read::ALSO_CAP);
        rows = rows.child(row().key("read-also-more").w_full().h(layout::row::TWO_LINE).px(space::MD).gap(space::SM).items_center().child(text(words).font(l.dir).color(l.muted).single_line().key("read-also-cap")).child(leaves_keys(open)));
    }
    rows
}

/// "Questions to consider": each a quiet bordered chip. A press asks it of the agent (typed into its terminal where the space has an agent and tells it,
/// else copied), and "Ask about this step" does the same with no question. Nothing here makes a walkthrough.
fn questions(s: &Rundr, v: &ChangeView, k: &Kit, step: &Step, cursor: Option<Stop>) -> Option<El> {
    let c = &k.c;
    let l = Look::new(k, s.settings.change_style);
    let mut section = col().key("read-questions").w_full().gap(space::SM).items_start();
    if !step.questions.is_empty() {
        section = section.child(heading(k, "read-questions-head", "Questions to consider"));
        let mut chips = col().key("read-question-list").w_full().max_w(measure(k)).gap(space::SM).role("list").label("Questions");
        for (q, words) in step.questions.iter().enumerate() {
            let here = cursor == Some(Stop::Question(q));
            let mut chip = row()
                .key(read::question_key(q))
                .w_full()
                .px(space::MD)
                .py(space::XS)
                .min_h(ROW_H)
                .items_center()
                .radius(k.radius.md)
                .border(1.0, c.border_weak)
                .cursor(Cursor::Pointer)
                .hover(l.hover)
                .role("button")
                .label(words.clone())
                .help("Ask the agent this: typed into its terminal when this space tells its agent, else copied")
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                    s.read_cursor_to(Stop::Question(q));
                    if let Some(id) = s.change_front().map(str::to_owned) {
                        s.read_ask(&id, Some(q), tx);
                    }
                })
                .child(text(words.clone()).font(k.ty.ui).color(c.text_muted).wrap().w_full().key("question"));
            if here {
                chip = chip.child(view::cursor_mark(&l));
            }
            chips = chips.child(chip);
        }
        section = section.child(chips);
    }
    let ask = Button::new("Ask about this step")
        .control_size(ControlSize::Small)
        .variant(ButtonVariant::Neutral)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| {
            if let Some(id) = s.change_front().map(str::to_owned) {
                s.read_ask(&id, None, tx);
            }
        })
        .build(k)
        .key("read-ask");
    let _ = v;
    Some(section.child(views::tip(leaves_keys(ask), "Types this step's reference into the agent's terminal, or copies it")))
}

// ---- the footer ------------------------------------------------------------------------------------------------------------------------

/// The footer of a page: Previous, quiet, on the left, and the one primary button on the right: "Next: <the next step's title>" (as many lines as the
/// title takes), "Next: the rest", or "Finish review".
fn footer(v: &ChangeView, k: &Kit, rest: bool) -> El {
    let c = &k.c;
    let next = v.read_next();
    let (label, key, to) = match next {
        read::Next::Step(title) => (format!("Next: {title}"), "read-next", "next"),
        read::Next::Rest => ("Next: the rest".to_owned(), "read-next", "next"),
        read::Next::Finish => ("Finish walkthrough".to_owned(), "read-finish", "finish"),
    };
    // The room the button's words have: the prose measure less Previous and its gap and the button's own padding, so the pager fits the column.
    let width = measure(k) - 160.0;
    let (one, height) = rune::text::measure(&label, &[], k.ty.ui_medium, Some(width));
    let button = Button::new(label.clone())
        .control_size(ControlSize::Large)
        .variant(ButtonVariant::Contrast)
        .label_with({
            let label = label.clone();
            move |font, ink| text(label).font(font).color(ink).wrap().max_w(width)
        })
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| if to == "finish" { s.read_finish(tx) } else { s.run("change.walk", json!({ "to": "next" }), tx) })
        .build(k)
        .key(key);
    // Where the title takes more than a line the button grows by whole lines.
    let lines = (height / k.ty.ui_medium.line_height.max(1.0)).round().max(1.0);
    let _ = one;
    let button = if lines > 1.0 { button.h(space::SM + lines * k.ty.ui_medium.line_height.max(layout::icon::REGULAR)).max_w(width + space::XXL) } else { button };
    let button = views::tip(leaves_keys(button), if to == "finish" { "Opens Review with the summary" } else { "The next page" });
    let button = if to == "finish" { button } else { button.help_keys(["l"]) };
    // The pager ends where the prose does: Previous at the column's left edge, the primary under the text's right edge, not at the page's.
    let mut bar = row().key("read-footer").w_full().max_w(measure(k)).items_center().pt(space::SM).gap(space::MD);
    let first = !rest && v.walk.step == 0;
    if !first {
        let previous = Button::new("Previous")
            .control_size(ControlSize::Large)
            .variant(ButtonVariant::GhostMuted)
            .icon(&icons::STEP_BACK)
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", json!({ "to": "previous" }), tx))
            .build(k)
            .key("read-previous");
        bar = bar.child(views::tip(leaves_keys(previous), "The previous page").help_keys(["h"]));
    }
    let _ = c;
    bar.child(row().key("space").grow(1.0).a11y_hidden()).child(button)
}

// ---- the rest --------------------------------------------------------------------------------------------------------------------------

/// The page of the rest: the groups of files that need no close reading, each with why and its files, in the lists of "Also in this step". A file opens
/// in Review.
fn rest_page(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let l = Look::new(k, s.settings.change_style);
    let groups = v.rest();
    let files: usize = groups.iter().map(|g| g.files.len()).sum();
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let mut page = col().key("read-page").w_full().px(PAGE_PAD).pt(space::XL).pb(space::XXL).gap(space::XL);
    page = page.child(
        col()
            .key("read-head")
            .w_full()
            .gap(space::MD)
            .child(text("The rest").font(ty::page_title(k)).color(c.text_base).key("read-title"))
            .child(text(format!("{} in {} need no close reading. Press a file to open it in Review.", plural(files, "file"), plural(groups.len(), "group"))).font(prose_style(k)).color(c.text_base).wrap().max_w(measure(k)).key("read-prose")),
    );
    for (g, group) in groups.iter().enumerate() {
        let mut rows: Vec<El> = Vec::new();
        for (i, path) in group.files.iter().enumerate() {
            let marks = v.rest_marks(path);
            let mut line = row()
                .key(format!("rest-card-file-{g}-{i}"))
                .w_full()
                .h(ROW_H)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .cursor(Cursor::Pointer)
                .hover(l.hover)
                .role("button")
                .label(if marks.is_some() { path.clone() } else { format!("{path}, not in this diff") })
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_rest_file(g, i, tx))
                .child(crate::icons::badge(path, ICON, l.icon).key("file-icon").a11y_hidden())
                .child(row().key("path").items_center().min_w(0.0).shrink().child(path_el(&l, path)))
                .child(row().key("space").grow(1.0).a11y_hidden());
            if let Some(d) = marks.as_ref().and_then(|m| view::delta(&l, m.added as usize, m.removed as usize)) {
                line = line.child(d);
            }
            rows.push(line);
        }
        let head = row()
            .key(format!("rest-card-{g}"))
            .w_full()
            .items_center()
            .gap(space::SM)
            .child(text(group.title.clone()).font(ty::section_heading(k)).color(c.text_base).truncate().min_w(0.0).shrink().key("title"))
            .child(text(plural(group.files.len(), "file")).font(k.ty.small).color(c.text_faint).single_line().key("count"))
            .children(super::restview::appended_mark(v, k, g));
        let section = col()
            .key(format!("rest-card-group-{g}"))
            .w_full()
            .gap(space::SM)
            .child(head)
            .child(text(group.note.clone()).font(k.ty.ui).color(c.text_muted).wrap().max_w(measure(k)).key("note"))
            .child(list(&l, format!("rest-card-files-{g}"), rows));
        page = page.child(section);
    }
    page.child(footer(v, k, true))
}

// ---- the steps' dropdown ---------------------------------------------------------------------------------------------------------------

/// The steps as a dropdown under the strip's "Step n of m", where the card is too narrow for the rail: "x of y read", a row per step (its number,
/// which becomes a check once the step is read, its title and, for a step that asks for a close look, the badge with its kind) and the rest. The
/// scrim under it closes it, a press on a step goes there.
pub(super) fn rail_popover(_s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) {
    layer.push(scrim("step-rail-scrim", |s: &mut Rundr| s.change_close_steps()));
    layer.push(popover::anchored(k, popover::raised(k, dropdown(v, k), k.radius.md), "step-rail-trigger", Placement::BottomStart, 4.0));
}

fn dropdown(v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let steps = v.steps().len();
    // An outdated step is none of the count: nothing of it is in this change to be read.
    let counted = (0..steps).filter(|n| v.check_of(*n) != Check::Outdated).count();
    let read = (0..steps).filter(|n| v.check_of(*n) == Check::Done).count();
    let current = if v.walk.closing { None } else { Some(v.walk.step) };
    let in_review = v.mode == super::Mode::Review;
    let current = if in_review { v.step_at_cursor() } else { current };
    let head = row()
        .key("step-rail-head")
        .w_full()
        .h(layout::band::SECOND)
        .px(space::MD)
        .items_center()
        .child(text("Steps").font(ty::group_label(k)).color(c.text_faint).key("steps-title"))
        .child(row().key("space").grow(1.0).a11y_hidden())
        .child(text(format!("{read} of {counted} steps done")).font(k.ty.small).color(c.text_faint).single_line().key("steps-read"));
    let mut rows = col().key("step-rail-list").w_full().padding(space::XS).role("list").label("Steps");
    for n in 0..steps {
        rows = rows.child(dropdown_row(v, k, n, current == Some(n), v.rail.cursor == n));
    }
    for g in 0..v.rest().len() {
        rows = rows.child(dropdown_rest(v, k, g, v.rail.cursor == steps + g, v.walk.closing && v.mode == super::Mode::Walkthrough));
    }
    let list = crate::scrolls::area(crate::theme::pal(k.dark), "step-rail-viewport", crate::scrolls::Cue::List, col().w_full().max_h(DROPDOWN_LIST_MAX).shrink().min_h(0.0), rows);
    col()
        .key("step-rail-popover")
        .role("dialog")
        .label("Steps")
        .w(DROPDOWN_W)
        .shrink()
        .min_h(0.0)
        .child(head)
        .child(el().key("divider").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden())
        .child(list)
}

/// One step of the dropdown: a round bullet with its number (a check once the step is read), its title and the badge of a step that asks for a close
/// look, with its kind.
fn dropdown_row(v: &ChangeView, k: &Kit, n: usize, current: bool, cursor: bool) -> El {
    let c = &k.c;
    let step = &v.steps()[n];
    let check = v.check_of(n);
    let bullet = row().key("bullet").size(layout::control::SMALL, layout::control::SMALL).radius(layout::radius::circle(layout::control::SMALL)).center();
    let bullet = match check {
        Check::Done => bullet.fill(c.success.bg).border(space::HAIR, c.success.border).help("Read").child(icon(k.glyph.check_small, layout::icon::SMALL).color(c.success.icon).key("done")),
        Check::Open | Check::Context => bullet.border(space::HAIR, c.border_base).child(text((n + 1).to_string()).font(k.ty.small_medium).color(c.text_muted).key("number")),
        Check::Outdated => bullet.border(space::HAIR, c.border_weak).help("Outdated").child(text((n + 1).to_string()).font(k.ty.small_medium).color(c.text_faint).key("number")),
    };
    let outdated = check == Check::Outdated;
    let ink = if outdated { c.text_faint } else if current { c.text_base } else { c.text_muted };
    let mut r = row()
        .key(view::step_key(n))
        .w_full()
        .min_h(ROW_H)
        .px(space::SM)
        .py(space::XS)
        .gap(space::SM)
        .items_center()
        .radius(k.radius.md)
        .motion(k.motion.control)
        .hover_group()
        .focusable(false)
        .preserve_focus_on_press(true)
        .role("listitem")
        .label(format!("Step {}: {}, {}{}", n + 1, step.title, match check { Check::Done => "done", Check::Outdated => "outdated", _ => "not done yet" }, v.look_of(n).map_or_else(String::new, |reason| format!(", look closely: {reason}"))))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(n, tx))
        .child(bullet)
        .child(stepstrip::step_title(k, &step.title, ink, if current { 560.0 } else { 400.0 }, outdated).key("label"))
        .children(outdated.then(|| text("outdated").font(k.ty.small).color(c.text_faint).single_line().key("outdated")));
    r = k.interactive(r);
    if current || cursor {
        r = r.fill(c.pressed);
    }
    if let Some(reason) = v.look_of(n) {
        let kind = v.look_kind_of(n).map(|kind| text(kind.label()).font(k.ty.small).color(c.text_muted).single_line().key("step-look-kind"));
        r = r.child(row().key("step-look").items_center().gap(space::SM).child(stepstrip::look_badge(k, reason)).children(kind));
    }
    if cursor {
        r = r.child(el().key("rail-cursor").absolute(0.0, 0.0).w(space::NUDGE).h_full().fill(c.border_focus).a11y_hidden());
    }
    r
}

/// A group of the rest in the dropdown: its title and how many files it has; a press goes to the page of the rest.
fn dropdown_rest(v: &ChangeView, k: &Kit, g: usize, cursor: bool, current: bool) -> El {
    let c = &k.c;
    let group = &v.rest()[g];
    let count = format!("{} file{}", group.files.len(), if group.files.len() == 1 { "" } else { "s" });
    let mut r = row()
        .key(super::rest::rail_key(super::rest::RailItem::Group(g)))
        .w_full()
        .min_h(ROW_H)
        .px(space::SM)
        .py(space::XS)
        .gap(space::SM)
        .items_center()
        .radius(k.radius.md)
        .hover_group()
        .focusable(false)
        .preserve_focus_on_press(true)
        .role("listitem")
        .label(format!("The rest: {}, {count}", group.title))
        .help(group.note.clone())
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.walk_rest_page(tx))
        .child(row().key("bullet").size(layout::control::SMALL, layout::control::SMALL).center().child(icon(&ic::CHEVRON_RIGHT, layout::icon::REGULAR).color(c.icon_base)))
        .child(text(group.title.clone()).font(k.ty.ui).color(if current { c.text_base } else { c.text_muted }).truncate().min_w(0.0).shrink().grow(1.0).key("label"))
        .child(text(count).font(k.ty.small).color(c.text_faint).single_line().key("count"))
        .children(super::restview::appended_mark(v, k, g));
    r = k.interactive(r);
    if cursor || current {
        r = r.fill(c.pressed);
    }
    r
}
