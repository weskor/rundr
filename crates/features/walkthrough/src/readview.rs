//! Walkthrough · Read in the Changes view (STUDY 4.5): the step list at the left (see [`crate::stepsview`]) and the page of one step, centred in at most 696,
//! as OpenCode sets prose and the tools it quotes: the title 17/600, the narration 14/440 on 22.4, a callout as a `layer1` fill with no outline, "Map · 6
//! nodes" as a collapsible row, the excerpts as inline cards drawn by the code view ([`crate::excerpt`]) with their caption above and their notes under
//! their lines, "Also in this step" and "Questions to consider", and after the last block the one filled button, "Next step →".
//!
//! What the page does is in `change::read` (its cursor, its keys, the dwell that counts an excerpt as seen, the question that is typed to
//! the agent): this file draws it.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_ui::caveat;
use crate::{diagram::{self, Frame}, layout};
use rundr_ui::mermaid_view;
use crate::read::{self, Stop};
use rundr_ui::buttons::leaves_keys;
use rundr_ui::layout::bar::{BAR_PAD, ROW_H};
use rundr_ui::buttons::{icon_button, text_button};
use super::{excerpt, stepsview};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{INSTANT, MD, UI, UI_MED, markdown_style};
use rune::{El, ScrollPos, Span, TextHighlight, Tx, col, el, icon, rich, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_change::reveal::NodeState;
use rundr_explain::model::{Look as StepLook, Step};
use serde_json::json;

/// The page's side padding and its room above the first block.
const SIDE: f32 = layout::SIDE;
/// The space between two blocks of the page.
const GAP: f32 = 24.0;
/// How far the quiet "Previous" button's box hangs left of the page's text, so that its label lines up with it (its padding), and so how far the page's box reaches past its text: the page has that much padding, and
/// the pager (the one that holds the button) a margin and the padding of it. A box that hangs past its parent's edge is a layout overflow.
const HANG: f32 = 11.0;
/// The same for the "Ask about this step" button.
const ASK_HANG: f32 = 10.0;
/// The tallest the Map's stage is on the page.
const MAP_MAX_H: f32 = 220.0;

const HEAD: rune::TextStyle = opencode_ui::style::H1;
const SMALL: rune::TextStyle = ty::SMALL;

/// Read: the list and the page (or, where the card is narrow, the page alone: the bar's steps button stands for the list).
pub fn build<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str) -> El {
    let listed = stepsview::list_shown(v);
    let rest = v.lesson.walk.closing && !v.rest().is_empty();
    let key = space.to_owned();
    let page = v.read_page();
    let frame = v.views.walk().read.frame.clone();
    let cell = frame.scroll.clone();
    let content = if rest { rest_page(s, v, p) } else { step_page(s, v, p, space) };
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(p.bg_base).on_scroll_offset(move |pos: ScrollPos| cell.set([pos.offset[1], pos.max[1], pos.viewport[1]])).drawn_rect_into(&frame.view);
    let scroll = rundr_ui::scrolls::area(p, &read::scroll_key(page), rundr_ui::scrolls::Cue::Body, viewport, content);
    let mut main = col().key("walk-main").grow(1.0).min_w(0.0).min_h(0.0).on_layout(move |s: &mut H, r: [f32; 4]| s.walk_main_box(&key, [r[2], r[3]]));
    if !listed {
        main = main.child(col().key("walk-notes-bar").w_full().px(BAR_PAD).children(stepsview::notes(s, v, p)));
    }
    main = main.child(scroll);
    let mut body = row().key("walk").w_full().grow(1.0).min_h(0.0);
    if listed {
        body = body.child(stepsview::column(s, v, p));
    }
    body.child(main)
}

/// The speaker: speak this step (where the system speaks). A press leaves the keys with the view.
pub(crate) fn speaker<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> Option<El> {
    s.voice().supported.then(|| {
        let speaking = v.lesson.walk.playing;
        let label = if speaking { "Pause narration" } else { "Speak this step" };
        let b = rundr_ui::buttons::member(icon_button(p, "read-speak", if s.settings().speak_narration { &rundr_ui::icons::SPEAKER } else { &rundr_ui::icons::SPEAKER_MUTED }, label, 28.0, speaking), p).on_press(|s: &mut H, tx: &mut Tx| {
            s.run("change.walk", json!({ "to": "play" }), tx);
            tx.blur();
        });
        rundr_settings::keys::tip_keys(s.keymap(), b, label, Some("change.walk:play"))
    })
}

/// The page of the step on screen.
fn step_page<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str) -> El {
    let n = v.lesson.walk.step.min(v.steps().len().saturating_sub(1));
    let step = &v.steps()[n];
    let plan = layout::plan(v.browse.tree.card_w, v.views.walk().main_w);
    let cursor = v.read_cursor();
    let mut page = col().key("read-page").w_full().max_w(plan.page + 2.0 * HANG).px(HANG).pt(SIDE).pb(40.0).gap(GAP);
    page = page.child(head(s, v, p, &Lead { space, n, step, plan: &plan, cursor }));
    if let Some(m) = map(s, v, p, n, &plan) {
        page = page.child(m);
    }
    for i in 0..step.excerpt_count().min(read::MAX_BLOCKS) {
        page = page.child(excerpt::card(s, v, p, &excerpt::CardAt { space, i, cursor: cursor == Some(Stop::Excerpt(i)), width: plan.page, words: true }));
    }
    if let Some(also) = also::<H>(v, p, step, cursor) {
        page = page.child(also);
    }
    if let Some(q) = questions::<H>(v, p, step, cursor) {
        page = page.child(q);
    }
    page = page.child(footer::<H>(v, p, false));
    row().key("read-center").w_full().justify_center().px(SIDE - HANG).child(page)
}

/// The files the step quotes, a chip each: a press goes to that excerpt on the page.
fn files<H: WalkHost>(v: &CV<H>, p: &Pal, step: &Step, cursor: Option<Stop>) -> Option<El> {
    let count = step.excerpt_count().min(read::MAX_BLOCKS);
    let list = &v.views.walk().ex.list;
    if list.is_empty() {
        return None;
    }
    let mut chips = row().key("read-files").w_full().gap(8.0).flex_wrap().center_y().role("list").label("Files of this step");
    for i in 0..count {
        let Some(ex) = list.get(i) else { continue };
        let name = ex.path.rsplit('/').next().unwrap_or(&ex.path).to_owned();
        let mut chip = row()
            .key(format!("read-chip-{i}"))
            .h(24.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(rundr_ui::tokens::radius::SMALL)
            .edge(p.border)
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .cursor(rune::Cursor::Pointer)
            .role("button")
            .label(format!("{}: go to its excerpt", ex.path))
            .help(format!("Go to this excerpt\n{}", ex.path))
            .child(icon(tree_icons::file(&ex.path).icon(), 14.0).key("file-icon").color(p.icon_muted))
            .child(text(name).font(UI).color(p.text).single_line().key("name"));
        if ex.adds + ex.dels > 0 {
            chip = chip.children((ex.adds > 0).then(|| text(format!("+{}", ex.adds)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).success_text).single_line().key("adds"))).children((ex.dels > 0).then(|| text(format!("\u{2212}{}", ex.dels)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).danger_text).single_line().key("dels")));
        }
        if ex.stale {
            chip = chip.child(text("changed since").font(SMALL).color(p.faint).single_line().key("stale"));
        }
        if cursor == Some(Stop::Excerpt(i)) {
            chip = chip.edge(p.q.border_strong);
        }
        chips = chips.child(leaves_keys(chip).on_press(move |s: &mut H, tx: &mut Tx| {
            s.read_cursor_to(Stop::Excerpt(i));
            tx.scroll_into_view(read::head_key(i));
            tx.blur();
        }));
    }
    Some(chips)
}

/// What the lead of the page is made of: the space, the number of the step and the step, the page's plan, and where the read cursor is.
struct Lead<'a> {
    space: &'a str,
    n: usize,
    step: &'a Step,
    plan: &'a layout::Plan,
    cursor: Option<Stop>,
}

/// The lead of the page: where the step is, the title and the narration (spoken, the word being said is lit; at rest the prose is plain; a fenced ```` ```mermaid ```` block in the narration is a
/// diagram, see `mermaid_view`), the callout for a step that needs a close look, and the files the step quotes. The prose is as wide as the measure; a diagram in it is as wide as the Map.
fn head<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal, lead: &Lead) -> El {
    let Lead { space, n, step, plan, cursor } = *lead;
    let width = plan.prose;
    let nk = kit(p);
    let word = v.lesson.walk.word();
    let lit = if s.voice().available && v.lesson.walk.playing { usize::try_from(word).ok().and_then(|i| v.lesson.walk.schedule().and_then(|sc| sc.words.get(i))) } else { None };
    // A run of the narration that starts at `offset` in it.
    let paragraph = |run: &str, offset: usize, key: String| {
        let lit = lit.map(|w| w.range.clone()).filter(|r| r.start >= offset && r.end <= offset + run.len()).map(|r| r.start - offset..r.end - offset);
        let prose = match lit {
            Some(w) => {
                let wash = nk.alpha(nk.c.text_accent, if nk.dark { 0.24 } else { 0.16 });
                rich(run.to_owned(), vec![Span::new(w.start, w.end).color(rundr_ui::tokens::colors(nk.dark).accent_text)]).font(MD).color(p.text).text_highlight(TextHighlight::new(w, wash).color(rundr_ui::tokens::colors(nk.dark).accent_text).key(crate::play::WORD_KEY))
            }
            None => text(run.to_owned()).font(MD).color(p.text),
        };
        prose.wrap().key(key).max_w(width.min(layout::READ_MEASURE))
    };
    let site = mermaid_view::Site { panes: v.views.mermaid(), home: mermaid_view::Home::Change, ui: Some(&rundr_ui::richview::BLOCKS), k: nk, style: markdown_style(p, p.text, plan.page), space, scope: format!("read-{n}"), width: plan.page };
    let head = col()
        .key("read-head")
        .w_full()
        .gap(12.0)
        .child(text(step.title.clone()).font(HEAD).color(p.text).wrap().key("read-title").max_w(width));
    let mut head = match site.flow::<H>(&step.narration, |range, i| paragraph(&step.narration[range.clone()], range.start, if i == 0 { "read-prose".to_owned() } else { format!("read-prose-{i}") })) {
        Some(runs) => head.children(runs),
        None => head.child(paragraph(&step.narration, 0, "read-prose".to_owned())),
    };
    if let Some(look) = &step.look {
        head = head.child(callout(p, look, width));
    }
    head.children(files::<H>(v, p, step, cursor))
}

/// A step that needs a close look, as a notice of the design system: an inner card (`layer1` under the 0.5 `border_muted` ring) with a stripe at its edge, the eye, the kind of judgement it is
/// and why. No warning hue: the stripe is the accent.
fn callout(p: &Pal, look: &StepLook, width: f32) -> El {
    row()
        .key("read-look")
        .role("status")
        .label(format!("Look closely: {}: {}", look.kind().label(), look.reason))
        .w_full()
        .max_w(width)
        .radius(rundr_ui::tokens::radius::CONTROL)
        .clip_rounded(rundr_ui::tokens::radius::CONTROL)
        .fill(p.layer1)
        .box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted))
        .child(el().key("read-look-stripe").w(3.0).self_stretch().fill(p.accent).a11y_hidden())
        .child(
            row()
                .key("read-look-body")
                .grow(1.0)
                .min_w(0.0)
                .px(12.0)
                .py(12.0)
                .gap(10.0)
                .items_start()
                .child(row().key("read-look-icon").size(16.0, 20.0).center().a11y_hidden().child(icon(&ic::EYE, 16.0).color(p.icon)))
                .child(
                    col()
                        .key("read-look-words")
                        .gap(2.0)
                        .shrink()
                        .min_w(0.0)
                        .child(text(look.kind().label()).font(UI_MED).color(p.text).key("read-look-kind"))
                        .child(text(look.reason.clone()).font(MD).color(p.text).wrap().key("read-look-reason")),
                ),
        )
}

/// "Map · 3 of 6 parts so far": a collapsible row like OpenCode's "Edited 4 files ▾" (the rail's chevron before the words), the diagram at this step's state under it while it is open, and under that what
/// lit, grey and absent mean.
fn map<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, n: usize, plan: &layout::Plan) -> Option<El> {
    let (width, max_h) = (plan.page, MAP_MAX_H);
    let w = v.lesson.walkthrough.as_ref().filter(|w| !w.nodes.is_empty())?;
    let open = map_open(s, v, plan);
    // The parts the diagram has so far at this step: a part that is not introduced yet is not drawn, so the label counts what the picture shows.
    let shown = w.steps.get(n).map_or(w.nodes.len(), |step| w.nodes.iter().filter(|node| v.lesson.plan.node(step, n, &node.id) != NodeState::Hidden).count());
    let part = |k: usize| if k == 1 { "part" } else { "parts" };
    let words = if shown >= w.nodes.len() { format!("Map \u{b7} {} {}", w.nodes.len(), part(w.nodes.len())) } else { format!("Map \u{b7} {shown} of {} {} so far", w.nodes.len(), part(w.nodes.len())) };
    let head = leaves_keys(rundr_ui::widgets::help_keys(
        row()
            .key("read-map-head")
            .h(ROW_H)
            .pl(4.0)
            .pr(8.0)
            .gap(4.0)
            .center_y()
            .self_start().radius(rundr_ui::tokens::radius::CONTROL)
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(format!("{words}, {}", if open { "open" } else { "collapsed" }))
            .help(if open { "Collapse the map" } else { "Open the map" })
            .child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, 14.0).key("read-map-chevron").color(p.icon_muted).a11y_hidden())
            .child(text(words).font(UI).color(p.muted).single_line().key("read-map-words")),
        ["space", "m"],
    ))
    .on_press(|s: &mut H, tx: &mut Tx| {
        s.run("change.walk", json!({ "to": "map" }), tx);
        tx.blur();
    });
    let mut section = col().key("read-map").w_full().gap(8.0).child(head);
    if open {
        let nk = kit(p);
        let column = if v.views.walk().main_h > 0.0 { v.views.walk().main_h } else { 600.0 };
        let need = v.need(width, column * crate::playback::STAGE_SHARE_MAX);
        // Sized to its drawing: no taller than it needs, and never a sliver.
        let height = need.full.clamp(160.0, max_h);
        if let (Some(placed), Some(total)) = (v.placed([width, height], diagram::UPSCALE_MAX), v.lesson.walk.schedule().map(|sc| sc.total)) {
            // At rest at the start of the step, its edges are whole, and the step's nodes are the lit ones.
            let frame = Frame { walkthrough: w, plan: &v.lesson.plan, step: n, t: 0.0, total, playing: false };
            let drawing = diagram::draw(&placed, &frame, nk);
            let stage = col().key("read-map-stage").w_full().h(height).fill(p.bg_base).radius(rundr_ui::tokens::radius::CONTROL).clip_rounded(rundr_ui::tokens::radius::CONTROL).edge(p.border);
            section = section.child(if placed.scrolls() { stage.child(col().key("read-map-pan").w_full().grow(1.0).min_h(0.0).scroll_xy().child(drawing)) } else { stage.child(drawing) });
            let words = legend(v, w, n);
            if !words.is_empty() {
                section = section.child(text(words).font(ty::UI_SMALL).color(p.muted).single_line().key("read-map-legend"));
            }
        }
    }
    Some(section)
}

/// What lit, grey and absent mean at step `n`, for the states the picture has: a grey part was lit by an earlier step, or is context (introduced here, not in focus); a clause whose state is absent is left out.
fn legend<V: WalkViews>(v: &Change<V>, w: &rundr_explain::model::Walkthrough, n: usize) -> String {
    let (mut lit, mut earlier, mut context, mut absent) = (false, false, false, false);
    if let Some(step) = w.steps.get(n) {
        for node in &w.nodes {
            match v.lesson.plan.node(step, n, &node.id) {
                NodeState::Hidden => absent = true,
                NodeState::Lit => lit = true,
                NodeState::Dim if n > 0 && w.steps.get(n - 1).is_some_and(|before| v.lesson.plan.node(before, n - 1, &node.id) != NodeState::Hidden) => earlier = true,
                NodeState::Dim => context = true,
            }
        }
    }
    let clauses = [(lit, "Lit: this step"), (earlier, "grey: earlier steps"), (context, "grey: context"), (absent, "not drawn: not introduced yet")];
    clauses.iter().filter(|(on, _)| *on).map(|(_, words)| *words).collect::<Vec<_>>().join(" \u{b7} ")
}

/// Whether the Map is open: the setting says where the page has room; a narrow panel folds it until the person opens it there.
fn map_open<H: WalkHost>(s: &H, v: &CV<H>, plan: &layout::Plan) -> bool {
    if plan.narrow { v.views.walk().read.map_narrow } else { s.settings().walk_map }
}

/// A heading of a section of the page: 13/530.
fn heading(p: &Pal, key: &'static str, words: &str) -> El {
    text(words.to_owned()).font(UI_MED).color(p.text).key(key)
}

/// "Also in this step": the files the step is about without quoting them, as 28 pt rows (the badge, the path, the note muted, `+N −M`); a press opens the
/// file in Review.
fn also<H: WalkHost>(v: &CV<H>, p: &Pal, step: &Step, cursor: Option<Stop>) -> Option<El> {
    if step.also.is_empty() {
        return None;
    }
    let mut list = col().key("read-also-list").w_full().role("list").label("Also in this step");
    for (j, a) in step.also.iter().enumerate() {
        let marks = v.rest_marks(&a.path);
        let (dir, name) = a.path.rsplit_once('/').map_or(("", a.path.as_str()), |(d, n)| (&a.path[..d.len() + 1], n));
        let mut line = row()
            .key(read::also_key(j))
            .w_full()
            .h(ROW_H)
            .px(8.0)
            .gap(6.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .cursor(rune::Cursor::Pointer)
            .role("button")
            .label(a.path.clone())
            .help("Open this file in Review")
            .child(icon(tree_icons::file(&a.path).icon(), 16.0).key("file-icon").color(p.icon_muted))
            .child(text(dir.to_owned()).font(UI).color(p.muted).truncate_head().min_w(0.0).shrink().key("dir"))
            .child(text(name.to_owned()).font(UI_MED).color(p.text).single_line().key("name"))
            .child(el().key("space").grow(1.0).a11y_hidden());
        if let Some(note) = a.note.as_deref().filter(|n| !n.is_empty()) {
            line = line.child(text(note.to_owned()).font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("also-note"));
        }
        if let Some(m) = marks.filter(|m| m.added + m.removed > 0) {
            line = line.children((m.added > 0).then(|| text(format!("+{}", m.added)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).success_text).single_line().key("adds"))).children((m.removed > 0).then(|| text(format!("\u{2212}{}", m.removed)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).danger_text).single_line().key("dels")));
        }
        if cursor == Some(Stop::Also(j)) {
            line = line.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
        }
        let line = leaves_keys(line).on_press(move |s: &mut H, tx: &mut Tx| {
            s.read_cursor_to(Stop::Also(j));
            if let Some(id) = s.change_front().map(str::to_owned) {
                s.read_open_also(&id, j, tx);
            }
        });
        list = list.child(line);
    }
    Some(col().key("read-also").w_full().gap(4.0).child(heading(p, "read-also-head", "Also in this step")).child(list))
}

/// "Questions to consider" as quiet rows, and "Ask about this step" as a ghost button. A press asks the agent (typed into its terminal where the space has
/// one and tells it, else copied). Nothing here makes a walkthrough.
fn questions<H: WalkHost>(v: &CV<H>, p: &Pal, step: &Step, cursor: Option<Stop>) -> Option<El> {
    let mut section = col().key("read-questions").ml(-ASK_HANG).pl(ASK_HANG).gap(8.0).items_start();
    if !step.questions.is_empty() {
        section = section.child(heading(p, "read-questions-head", "Questions to consider"));
        let mut chips = col().key("read-question-list").w_full().gap(8.0).role("list").label("Questions");
        for (q, words) in step.questions.iter().enumerate() {
            let mut chip = row()
                .key(read::question_key(q))
                .w_full()
                .px(12.0)
                .py(4.0)
                .min_h(ROW_H)
                .center_y().radius(rundr_ui::tokens::radius::CONTROL).edge(p.border)
                .cursor(rune::Cursor::Pointer)
                .hover(p.hover)
                .hover_motion(INSTANT, INSTANT)
                .role("button")
                .label(words.clone())
                .help("Ask the agent this: sent to its agent when this space tells its agent, else copied")
                .on_press(move |s: &mut H, tx: &mut Tx| {
                    s.read_cursor_to(Stop::Question(q));
                    if let Some(id) = s.change_front().map(str::to_owned) {
                        s.read_ask(&id, Some(q), tx);
                    }
                })
                .child(text(words.clone()).font(UI).color(p.muted).wrap().w_full().key("question"));
            if cursor == Some(Stop::Question(q)) {
                chip = chip.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden());
            }
            chips = chips.child(leaves_keys(chip));
        }
        section = section.child(chips);
    }
    let _ = v;
    let ask = leaves_keys(
        row()
            .key("read-ask")
            .h(28.0)
            .px(ASK_HANG)
            .gap(6.0)
            .center_y()
            .self_start()
            .ml(-ASK_HANG)
            .radius(rundr_ui::tokens::radius::CONTROL)
            .hover(p.layer1)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label("Ask about this step")
            .child(icon(&ic::COMMENT, 16.0).color(p.icon_muted).a11y_hidden())
            .child(text("Ask about this step").font(UI_MED).color(p.text).single_line()),
    )
    .on_press(|s: &mut H, tx: &mut Tx| {
        if let Some(id) = s.change_front().map(str::to_owned) {
            s.read_ask(&id, None, tx);
        }
    });
    Some(section.child(rundr_ui::widgets::tip(ask, "Types this step's reference into the agent's terminal, or copies it")))
}

/// The pager: Previous, quiet, at the left, and at the right what comes next (its title, muted) and the one filled button: "Next step →", "Open the rest →" or "Finish walkthrough".
fn footer<H: WalkHost>(v: &CV<H>, p: &Pal, rest: bool) -> El {
    let next_title = match v.read_next() {
        read::Next::Step(title) => Some(title.to_owned()),
        _ => None,
    };
    let (label, key, to) = match v.read_next() {
        read::Next::Step(_) => ("Next step \u{2192}", "read-next", "next"),
        read::Next::Rest => ("Open the rest \u{2192}", "read-next", "next"),
        read::Next::Finish => ("Finish walkthrough", "read-finish", "finish"),
    };
    let next = text_button(p, key, label, true).on_press(move |s: &mut H, tx: &mut Tx| {
        if to == "finish" {
            s.read_finish(tx);
        } else {
            s.run("change.walk", json!({ "to": "next" }), tx);
        }
    });
    let next = if to == "finish" { rundr_ui::widgets::tip(next, "Opens Review with the summary") } else { rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(next, "The next page"), ["l"]) };
    let mut bar = row().key("read-footer").ml(-HANG).pl(HANG).gap(12.0).center_y();
    if rest || v.lesson.walk.step > 0 {
        let previous = rundr_ui::buttons::ghost_button(p, "read-previous", "Previous").ml(-HANG).on_press(|s: &mut H, tx: &mut Tx| s.run("change.walk", json!({ "to": "previous" }), tx));
        bar = bar.child(rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(previous, "The previous page"), ["h"]));
    }
    bar = bar.child(el().key("space").grow(1.0).a11y_hidden());
    if let Some(title) = next_title {
        bar = bar.child(text(title).font(UI).color(p.muted).truncate().min_w(0.0).shrink().key("read-next-title"));
    }
    col().key("read-pager").ml(-HANG).pl(HANG).gap(16.0).child(rundr_ui::tokens::border::line_h(p.border_muted).key("read-pager-rule")).child(bar.child(next))
}

// ---- the rest --------------------------------------------------------------------------------------------------------------------------

/// The page of the rest: the groups of files that need no close reading, each with why and its files as 28 pt rows. A file opens in Review.
pub fn rest_page<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal) -> El {
    let _ = s;
    let plan = layout::plan(v.browse.tree.card_w, v.views.walk().main_w);
    let width = plan.prose;
    let groups = v.rest();
    let files: usize = groups.iter().map(|g| g.files.len()).sum();
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut page = col().key("read-page").w_full().max_w(plan.page + 2.0 * HANG).px(HANG).pt(SIDE).pb(40.0).gap(GAP);
    page = page.child(
        col()
            .key("read-head")
            .w_full()
            .gap(12.0)
            .child(text("The rest").font(HEAD).color(p.text).key("read-title"))
            .child(text(format!("{} in {} need no close reading. Press a file to open it in Review.", plural(files, "file", "files"), plural(groups.len(), "group", "groups"))).font(MD).color(p.text).wrap().key("read-prose").max_w(width.min(layout::READ_MEASURE))),
    );
    for (g, group) in groups.iter().enumerate() {
        let mut list = col().key("files").w_full().role("list").label(format!("Files of {}", group.title));
        for (i, path) in group.files.iter().enumerate() {
            let marks = v.rest_marks(path);
            let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
            let known = marks.is_some();
            let mut line = row()
                .key(format!("rest-card-file-{g}-{i}"))
                .w_full()
                .h(ROW_H)
                .px(8.0)
                .gap(6.0)
                .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                .hover(p.hover)
                .hover_motion(INSTANT, INSTANT)
                .cursor(rune::Cursor::Pointer)
                .role("button")
                .label(if known { path.clone() } else { format!("{path}, not in this diff") })
                .child(icon(tree_icons::file(path).icon(), 16.0).key("file-icon").color(p.icon_muted))
                .child(text(dir.to_owned()).font(UI).color(p.muted).truncate_head().min_w(0.0).shrink().key("dir"))
                .child(text(name.to_owned()).font(UI_MED).color(if known { p.text } else { p.muted }).single_line().key("name"))
                .child(el().key("space").grow(1.0).a11y_hidden());
            if let Some(m) = marks.filter(|m| m.added + m.removed > 0) {
                line = line.children((m.added > 0).then(|| text(format!("+{}", m.added)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).success_text).single_line().key("adds"))).children((m.removed > 0).then(|| text(format!("\u{2212}{}", m.removed)).font(SMALL).color(rundr_ui::tokens::colors(p.dark).danger_text).single_line().key("dels")));
            }
            // A file the diff does not have (a walkthrough carried over a refresh) is dim.
            let line = if known { line } else { line.opacity(0.6) };
            list = list.child(leaves_keys(line).on_press(move |s: &mut H, tx: &mut Tx| {
                s.change_rest_file(g, i, tx);
                tx.blur();
            }));
        }
        let head = row()
            .key(format!("rest-card-{g}"))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(heading(p, "title", &group.title))
            .child(text(plural(group.files.len(), "file", "files")).font(UI).color(p.muted).single_line().key("count"))
            .children(v.appended_caveat(g).map(|what| caveat::mark(kit(p), rundr_change::caveat::KEY_APPENDED, what)));
        page = page.child(col().key(format!("rest-card-group-{g}")).w_full().gap(4.0).child(head).child(text(group.note.clone()).font(UI).color(p.muted).wrap().w_full().key("note")).child(list));
    }
    page = page.child(footer::<H>(v, p, true));
    row().key("read-center").w_full().justify_center().px(SIDE - HANG).child(page)
}
