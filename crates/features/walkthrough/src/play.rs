//! Walkthrough · Play in the Changes view (STUDY 4.6, alternative A): the card splits into two panes the way OpenCode's session and side panels do.
//!
//! - **Left** (at least 400): a 48 pt header with the steps as a `Step 2 of 3 ▾` button, the arrows and the Read | Play pair; the diagram's stage on the pane's
//!   own fill; the narration under it, 14/440 on 22.4 within 696 and centred, the word being said lit; and at the bottom the transport as OpenCode's composer
//!   is built: a capsule of 10 pt corners on `layer1`, 12 from the pane's edges, with the play button (the one filled 28 pt button, in the look of the
//!   composer's send button), a scrub line with a dot at each step, the time, `1x ▾` and, where the system speaks, the speaker.
//! - **Right**: the step's excerpts as the code view draws them ([`crate::excerpt`]), under a header of its own, `Step 2 · parse.rs`, with `Open in Review`.
//!   The lines the narration has reached are washed and scrolled to.
//!
//! The divider between the panes drags, and where it was left is remembered (`ui.json`'s `walk_split`, the code pane's share of the card). Under 1000
//! points the panes stack: the stage, the narration and the transport above, the code below, the divider horizontal. At 1000x700 both are on screen: the stage
//! keeps at least 150 pt, the narration is cut to three lines (two under 640 pt of height) that scroll with the word, and the code has about 40 % of the height.

use crate::prelude::*;
use crate::diagram;
use rundr_change::walk;
use rundr_ui::buttons::leaves_keys;
use rundr_ui::layout::bar::{BAR_H, BAR_PAD};
use rundr_ui::buttons::{CONTROL_H, icon_button};
use super::{excerpt, stepsview};
use rundr_settings::WalkLayout;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{COMPOSER_RADIUS, CONTENT_W, INSTANT, MD, UI_MED, composer_fill};
use rune::{Color, Cursor, Drag, El, Phase, ScrollPos, ScrollSpec, Span, TextHighlight, Tx, col, el, icon, rich, row, text};
use rundr_ui::tokens::border::Borders as _;
use opencode_ui::popup::MenuButton as _;
use rune_theme_opencode::icons as ic;
use rundr_explain::model::Step;
use serde_json::json;
use std::cell::Cell;
use std::rc::Rc;

/// The left pane's least width, the code pane's least width, and the card's width under which the panes stack.
pub const LEFT_MIN: f32 = 400.0;
pub const RIGHT_MIN: f32 = 320.0;
pub const STACK_BELOW: f32 = 1000.0;
/// The code pane's share of the card until the divider is dragged: side by side, and stacked.
pub const SHARE: f32 = 0.42;
pub const SHARE_STACKED: f32 = 0.40;
/// The narration's line, and the room above and below it.
const LINE: f32 = 22.4;
const NARRATION_PAD: f32 = 12.0;
/// What the stage keeps, however much the code takes.
const STAGE_MIN: f32 = 150.0;
/// The capsule's height: 8 around a 28 pt control.
const CAPSULE_H: f32 = 44.0;

const SMALL: rune::TextStyle = rune::TextStyle::new(11.0, 440.0).lh(16.0).features("'tnum' 1");

/// What the panes' sizes come to for the card as the last layout reported it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub w: f32,
    pub h: f32,
    pub stacked: bool,
    /// The code pane's width (side by side) or height (stacked); the left pane has the rest.
    pub code: f32,
    pub narration_w: f32,
    pub lines: usize,
    pub lines_shown: usize,
}

/// Whether the panes stack: the card is laid out and is under [`STACK_BELOW`] wide.
pub fn stacked<V: WalkViews>(v: &Change<V>) -> bool {
    v.browse.tree.card_w > 0.0 && v.browse.tree.card_w < STACK_BELOW
}

/// How many lines `words` take at `width` of the narration's type.
fn lines_of(words: &str, width: f32) -> usize {
    let (_, height) = rune::text::measure(words, &[], MD, Some(width));
    ((height / LINE).round() as usize).max(1)
}

/// The panes' sizes for step `n`.
pub fn geo<H: WalkHost>(s: &H, v: &CV<H>, n: usize) -> Geo {
    let w = if v.views.walk().main_w > 0.0 { v.views.walk().main_w } else if v.browse.tree.card_w > 0.0 { v.browse.tree.card_w } else { 1000.0 };
    let h = if v.views.walk().main_h > 0.0 { v.views.walk().main_h } else { 600.0 };
    let stacked = stacked(v);
    let share = s.around().walk_split.unwrap_or(if stacked { SHARE_STACKED } else { SHARE });
    let words = v.steps().get(n).map_or("", |st| st.narration.as_str());
    // Side by side the left pane is what the code leaves; stacked it is the card's width.
    let side_code = (share * w).clamp(RIGHT_MIN, (w - LEFT_MIN).max(RIGHT_MIN));
    let left = if stacked { w } else { w - side_code };
    let narration_w = (left - 2.0 * 24.0).clamp(160.0, CONTENT_W);
    let lines = lines_of(words, narration_w);
    // Stacked, in a short card the narration gives up a line before the stage or the code does.
    let lines_shown = lines.min(if !stacked { 4 } else if h < 640.0 { 2 } else { 3 });
    let code = if stacked {
        // What leaves the stage its least with the header, the narration and the capsule above, and the code at least 140.
        let most = (h - BAR_H - STAGE_MIN - lines_shown as f32 * LINE - 2.0 * NARRATION_PAD - CAPSULE_H - 24.0).max(140.0);
        (share * h).clamp(140.0_f32.min(most), most)
    } else {
        side_code
    };
    Geo { w, h, stacked, code, narration_w, lines, lines_shown }
}

/// What a view keeps of the code pane's scroll: its offset, its end and its viewport's height, as the last frame laid them out.
#[derive(Clone, Default)]
pub struct Pane {
    pub scroll: Rc<Cell<[f32; 3]>>,
}

/// The key of the code pane's scroll viewport for a step (a step starts at the top).
pub fn code_scroll_key(step: usize) -> String {
    code_key(step)
}

// ---- the page ---------------------------------------------------------------------------------------------------------------------

/// Play: the two panes. After the last step of a walkthrough that has a rest, the page of the rest.
pub fn build<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str, layer: &mut Vec<El>) -> El {
    if v.lesson.walk.closing && !v.rest().is_empty() {
        return crate::readview::build(s, v, p, space, layer, WalkLayout::Play);
    }
    let n = v.lesson.walk.step.min(v.steps().len().saturating_sub(1));
    let g = geo(s, v, n);
    stepsview::popover_layer(s, v, p, layer);
    let key = space.to_owned();
    let left = left_pane(s, v, p, space, n, &g);
    let right = code_pane(s, v, p, space, n, &g);
    let divider = divider(s, p, &g);
    let mut body = if g.stacked { col() } else { row() };
    body = body.key("walk").w_full().grow(1.0).min_h(0.0).on_layout(move |s: &mut H, r: [f32; 4]| s.walk_main_box(&key, [r[2], r[3]]));
    body.child(left).child(divider).child(right)
}

/// The left pane.
fn left_pane<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str, n: usize, g: &Geo) -> El {
    let head = row()
        .key("steps-head")
        .w_full()
        .h(BAR_H)
        .px(BAR_PAD)
        .gap(8.0)
        .center_y()
        .child(stepsview::menu_button::<H>(v, p))
        .child(stepsview::arrows(s, v, p, ["walk-prev", "walk-next"]))
        .child(row().key("grow").grow(1.0).min_w(0.0).a11y_hidden())
        .child(stepsview::layout_pair(s, p, WalkLayout::Play));
    let mut pane = col().key("walk-left").grow(1.0).min_w(0.0).min_h(0.0).fill(p.bg_base).child(head);
    pane = pane.child(col().key("walk-notes-bar").w_full().px(BAR_PAD).children(stepsview::notes(s, v, p)));
    let step = &v.steps()[n];
    pane.child(stage(s, v, p, space)).child(narration(v, p, step, g)).child(capsule(s, v, p, n))
}

/// The stage: the diagram of the walkthrough in the room there is, on the pane's own fill. One that does not fit at the scale its text reads at is larger than
/// the stage, which is then a scroll viewport over it (the wheel, a drag of its background, `shift-h` `shift-j` `shift-k` `shift-l`), with a Recentre button
/// while the view is away from the step's focus (see [`crate::pan`]).
fn stage<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str) -> El {
    let nk = kit(p);
    let (at, laid) = (space.to_owned(), space.to_owned());
    let stage = col().key("walk-stage").w_full().grow(1.0).min_h(80.0).fill(p.bg_base).clip_rounded(0.0).on_layout(move |s: &mut H, r: [f32; 4]| s.walk_stage(&laid, r));
    let h = if v.views.walk().stage[1] > 0.0 { v.views.walk().stage[1] } else { 240.0 };
    let w = if v.views.walk().stage[0] > 0.0 { v.views.walk().stage[0] } else { 480.0 };
    let (Some(placed), Some(frame)) = (v.placed([w, h]), v.frame()) else { return stage };
    let drawing = diagram::draw(&placed, &frame, nk).on_layout_tx(move |s: &mut H, r: [f32; 4], tx: &mut Tx| s.walk_diagram(&at, r, tx));
    if !placed.scrolls() {
        return stage.child(drawing);
    }
    let key = space.to_owned();
    let drawing = drawing.cursor(Cursor::Grab).on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| s.walk_drag(&key, d, tx));
    let mut stage = stage.child(col().key(crate::pan::KEY).w_full().grow(1.0).min_h(0.0).scroll_xy().scroll_edge_fade(diagram::PAD / 2.0).child(drawing));
    if v.views.walk().pan.away() {
        let b = icon_button(p, "walk-recentre", &rundr_ui::icons::RECENTRE, "Recentre", 28.0, false).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.walk", json!({ "to": "recentre" }), tx));
        stage = stage.child(rundr_settings::keys::tip_keys(s.keymap(), b, "Recentre", Some("change.walk:recentre")).pin(None, Some(8.0), Some(8.0), None));
    }
    stage
}

/// The narration: 14/440 on 22.4, centred within 696, the words said in full ink, the one being said on a soft accent fill, the rest muted. One text whose
/// colours are respanned when the lit word changes; the viewport is whole lines, and follows the word by whole lines.
fn narration<V: WalkViews>(v: &Change<V>, p: &Pal, step: &Step, g: &Geo) -> El {
    let nk = kit(p);
    let word = v.lesson.walk.word();
    let Some(schedule) = v.lesson.walk.schedule() else { return el() };
    let key = (v.lesson.walk.step, word, nk.dark);
    let mut cache = v.views.walk().spans.borrow_mut();
    if cache.as_ref().is_none_or(|c| c.key != key) {
        let built = cache.as_ref().map_or(0, |c| c.built) + 1;
        let words = &schedule.words;
        let cut = word.clamp(0, words.len() as isize) as usize;
        let mut spans = Vec::new();
        if cut > 0 {
            spans.push(Span::new(words[0].range.start, words[cut - 1].range.end).color(p.text));
        }
        if let Some(w) = usize::try_from(word).ok().and_then(|i| words.get(i)) {
            spans.push(Span::new(w.range.start, w.range.end).color(nk.c.text_accent));
        }
        *cache = Some(Spans { key, spans, built });
    }
    let spans = cache.as_ref().map(|c| c.spans.clone()).unwrap_or_default();
    let mut words = rich(step.narration.clone(), spans).font(MD).color(p.muted).key("narration").w_full().max_w(CONTENT_W);
    if let Some(w) = usize::try_from(word).ok().and_then(|i| schedule.words.get(i)) {
        let wash = nk.alpha(nk.c.text_accent, if nk.dark { 0.24 } else { 0.16 });
        words = words.text_highlight(TextHighlight::new(w.range.clone(), wash).color(nk.c.text_accent).key(WORD_KEY));
    }
    let scroll = rundr_ui::scrolls::bar(
        p,
        col().key(words_key(v.lesson.walk.step)).w_full().h(g.lines_shown as f32 * LINE).min_h(0.0).items_center().px(24.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(NARRATION_PAD).child(words),
    );
    let mark = el().key("walk-word-mark").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden().label(format!("{word}/{}", schedule.words.len()));
    col().key("walk-narration").w_full().py(NARRATION_PAD).fill(p.bg_base).child(scroll).child(mark)
}

// ---- the transport ---------------------------------------------------------------------------------------------------------------

/// `m:ss`.
fn clock(seconds: f64) -> String {
    let t = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", t / 60, t % 60)
}

/// The play button in the look of the composer's send button (`submit_surface` of `session-view`): the submit fill, its ring and its lit edge, 28 square.
fn submit(p: &Pal, playing: bool, label: &str, tip: String) -> El {
    let (white, black) = (rundr_ui::theme::WHITE, rundr_ui::theme::BLACK);
    let elevation = rundr_ui::tokens::elevation::submit(p);
    let (hover, pressed) = if p.dark { (black.alpha(0.08), black.alpha(0.4)) } else { (white.alpha(0.12), white.alpha(0.24)) };
    let b = el().key("walk-play").size(CONTROL_H, CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL).center().role("button").label(label.to_owned()).help(tip);
    let b = elevation.into_iter().fold(b.fill(p.q.submit), El::box_shadow).gradient(white.alpha(if p.dark { 0.6 } else { 0.2 }), white.alpha(0.0));
    let glyph = if playing { &rundr_ui::icons::PAUSE } else { &rundr_ui::icons::PLAY };
    b.hover(hover).press(pressed).hover_motion(INSTANT, INSTANT).child(icon(glyph, 16.0).color(p.q.submit_text))
}

/// The scrub line: 4 pt tall, one stretch for each step as long as its narration, a dot where each begins (a ring for a step that asks for a close look).
/// Each stretch is a press that goes to its step; the ones before the step on screen are full, and the one on screen fills with the position in it.
fn scrub<H: WalkHost>(v: &CV<H>, p: &Pal, totals: &[f64], n: usize) -> El {
    let count = v.steps().len();
    let closing = v.lesson.walk.closing;
    let progress = v.lesson.walk.progress() as f32;
    let mut line = row().key("walk-scrub").grow(1.0).min_w(0.0).h(CONTROL_H).center_y().role("progressbar").label(format!("Step {} of {count}, {}%", n + 1, (progress * 100.0).round()));
    for i in 0..count {
        let fill = if i < n || closing { 1.0 } else if i == n { progress } else { 0.0 };
        let weight = totals.get(i).copied().unwrap_or(1.0).max(1.0) as f32;
        let mut track = row().key("track").w_full().h(4.0).fill(p.border);
        if fill > 0.0 {
            track = track.child(el().key("fill").grow(fill).h(4.0).fill(p.icon).a11y_hidden());
        }
        if fill < 1.0 {
            track = track.child(el().grow(1.0 - fill).h(4.0).a11y_hidden());
        }
        let title = v.steps()[i].title.clone();
        let (said, look) = match v.look_of(i) {
            Some(reason) => (format!("Step {}: {title}. Look closely: {reason}", i + 1), true),
            None => (format!("Step {}: {title}", i + 1), false),
        };
        let reached = i <= n || closing;
        let dot = if look {
            el().key(format!("scrub-look-{i}")).absolute(0.0, 10.0).size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).fill(p.layer1).ring(if reached { p.icon } else { p.faint }).a11y_hidden()
        } else {
            el().key(format!("scrub-dot-{i}")).absolute(0.0, 11.0).size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).fill(if reached { p.icon } else { p.faint }).a11y_hidden()
        };
        let seg = row()
            .key(format!("scrub-{i}"))
            .grow(weight)
            .min_w(0.0)
            .h(CONTROL_H)
            .items_center()
            .cursor(Cursor::Pointer)
            .label(said.clone())
            .help(said)
            .child(track)
            .child(dot)
            .on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_step(i, tx));
        line = line.child(leaves_keys(seg));
    }
    line
}

/// `1x ▾`: the speed as a ghost text menu, like `High ▾` in the composer; its menu opens above it (`opencode-ui`'s popup) with the speed in force checked.
fn speed<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal) -> El {
    let open = s.popup().open_at("walk-speed");
    leaves_keys(
        row()
            .key("walk-speed")
            .h(CONTROL_H)
            .px(8.0)
            .gap(2.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .fill(if open { p.hover } else { Color::TRANSPARENT })
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .expanded(open)
            .label(format!("Speed {}", said(v.lesson.walk.factor())))
            .help("Speed (< slower, > faster)")
            .child(text(said(v.lesson.walk.factor())).font(UI_MED).color(p.muted).single_line().key("speed-words"))
            .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted)),
    )
    .menu_button("walk-speed", |s: &mut H, tx: &mut Tx| open_speed(s, tx))
}

fn said(f: f64) -> String {
    if f.fract() == 0.0 { format!("{f:.0}x") } else { format!("{f}x") }
}

/// The speeds, as a menu above the button: the one in force is checked and lit as it opens.
fn open_speed<H: WalkHost>(s: &mut H, tx: &mut Tx) {
    let Some(now) = s.change_front().and_then(|id| s.view(id)).map(|v| v.lesson.walk.speed) else { return };
    let mut menu = opencode_ui::popup::Menu::new("Speed").above().align(opencode_ui::popup::Align::End).min_width(96.0);
    for (i, f) in walk::SPEEDS.iter().enumerate() {
        menu = menu.item(opencode_ui::popup::Item::new(i.to_string(), said(*f)).checked(i == now));
    }
    s.show_menu(menu, "walk-speed", tx, |s: &mut H, id: Option<&str>, tx: &mut Tx| {
        if let Some(i) = id.and_then(|id| id.parse::<usize>().ok()) {
            s.set_speed(i, tx);
        }
    });
}

/// The transport capsule: the composer's anatomy (10 pt corners, `layer1` in dark and `bg_base` in light, 12 from the pane's edges and the raised ring).
fn capsule<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, n: usize) -> El {
    use opencode_ui::palette::Elevate as _;
    let playing = v.lesson.walk.playing;
    let closing = v.lesson.walk.closing;
    let wpm = v.views.wpm();
    let totals: Vec<f64> = v.steps().iter().map(|st| walk::schedule(&st.narration, wpm).total).collect();
    let factor = v.lesson.walk.factor();
    let all: f64 = totals.iter().sum();
    let before: f64 = totals.iter().take(n).sum();
    let at = if closing { all } else { before + v.lesson.walk.head.t };
    let label = if playing { "Pause" } else { "Play" };
    let play = leaves_keys(submit(p, playing, label, format!("{label} (p)"))).on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.run("change.walk", json!({ "to": "play" }), tx);
        tx.blur();
    });
    let play = rundr_settings::keys::tip_keys(s.keymap(), play, label, Some("change.walk:play"));
    let time = text(format!("{} / {}", clock(at / factor), clock(all / factor))).font(SMALL).color(p.muted).single_line().key("walk-time");
    let mut bar = row()
        .key("walk-transport")
        .w_full()
        .h(CAPSULE_H)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(COMPOSER_RADIUS)
        .fill(composer_fill(p))
        .elevate(p.raised)
        .child(play)
        .child(scrub::<H>(v, p, &totals, n))
        .child(time)
        .child(speed(s, v, p));
    if s.voice().supported {
        let speaking = s.settings().speak_narration;
        let tip = if speaking { "Mute narration" } else { "Speak narration" };
        let b = icon_button(p, "walk-mute", if speaking { &rundr_ui::icons::SPEAKER } else { &rundr_ui::icons::SPEAKER_MUTED }, tip, 28.0, false).on_press_tx(|s: &mut H, tx: &mut Tx| {
            s.run("change.walk", json!({ "to": "mute" }), tx);
            tx.blur();
        });
        bar = bar.child(rundr_ui::widgets::tip(b, tip).help_keys(["space", "u"]));
    }
    col().key("walk-transport-bar").w_full().padding(12.0).child(bar)
}

// ---- the code pane and the divider ---------------------------------------------------------------------------------------------

/// The right pane: its header (`Step 2 · parse.rs`, and `Open in Review`) over the excerpts of the step, the lines the narration has reached lit.
fn code_pane<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str, n: usize, g: &Geo) -> El {
    let step = &v.steps()[n];
    let file = step.excerpts().next().map(|e| e.path.rsplit('/').next().unwrap_or(e.path).to_owned()).unwrap_or_default();
    let words = if file.is_empty() { format!("Step {}", n + 1) } else { format!("Step {} \u{b7} {file}", n + 1) };
    let open = rundr_ui::buttons::ghost_button(p, "walk-code-open", "Open in Review").on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.run("change.walk", json!({ "to": "open" }), tx);
        tx.blur();
    });
    let head = row()
        .key("walk-code-head")
        .w_full()
        .h(BAR_H)
        .px(BAR_PAD)
        .gap(8.0)
        .center_y()
        .child(text(words).font(UI_MED).color(p.text).truncate_fade().min_w(0.0).shrink().key("walk-code-title"))
        .child(row().key("grow").grow(1.0).min_w(0.0).a11y_hidden())
        .child(rundr_ui::widgets::tip(open, "Open this step in Review").help_keys(["Enter"]));
    let cell = v.views.walk().play.scroll.clone();
    let mut list = col().key("walk-code-list").w_full().padding(12.0).gap(16.0);
    for i in 0..step.excerpt_count().min(excerpt::MAX) {
        list = list.child(excerpt::card(s, v, p, space, i, false, (if g.stacked { g.w } else { g.code }) - 24.0));
    }
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(p.bg_base).on_scroll_offset(move |pos: ScrollPos| cell.set([pos.offset[1], pos.max[1], pos.viewport[1]]));
    let scroll = rundr_ui::scrolls::area(p, &code_scroll_key(n), rundr_ui::scrolls::Cue::Body, viewport, list);
    let pane = col().key("walk-code").min_w(0.0).min_h(0.0).fill(p.bg_base).child(head).child(scroll);
    if g.stacked { pane.w_full().h(g.code).rule_top(p.border_muted).border_layout() } else { pane.w(g.code).h_full() }
}

/// The divider between the panes: 9 pt to grab, a hairline in it, drawn in the accent while the pointer is on it or drags it. A double press gives the panes
/// back to their default shares.
fn divider<H: WalkHost>(s: &H, p: &Pal, g: &Geo) -> El {
    let dragging = s.walk().split_from.is_some();
    let (w, h, stacked, now) = (g.w, g.h, g.stacked, g.code);
    let line = el().key("walk-split-line").fill(if dragging { p.accent } else { p.border }).inert().a11y_hidden();
    let line = if stacked { line.h(0.5).w_full() } else { line.w(0.5).h_full() };
    let hit = if stacked { col().w_full().h(9.0).justify_center() } else { row().h_full().w(9.0).justify_center() };
    let hit = hit
        .key("walk-split")
        .cursor(if stacked { Cursor::ResizeRow } else { Cursor::ResizeColumn })
        .hover_group()
        .label("Resize the panes")
        .child(line);
    // In a row, the hit area overlaps the panes' edge: it is zero-width in the flow, so the panes keep their sizes.
    let hit = if stacked { hit } else { hit.mx(-4.5) };
    hit.on_drag(move |s: &mut H, d: &mut Drag, _tx: &mut Tx| match d.phase {
        Phase::Down => {
            if d.clicks >= 2 {
                s.set_walk_split(None);
                s.save_ui();
                s.walk_mut().split_from = None;
            } else {
                s.walk_mut().split_from = Some(now);
            }
        }
        Phase::Move => {
            if let Some(from) = s.walk_mut().split_from {
                let share = if stacked { (from - d.dy) / h.max(1.0) } else { (from - d.dx) / w.max(1.0) };
                s.set_walk_split(Some(share.clamp(0.1, 0.9)));
            }
        }
        Phase::Up => {
            if s.walk_mut().split_from.take().is_some() {
                s.save_ui();
            }
        }
    })
}

pub trait PlayActs: WalkHost {
    /// A speed picked in the capsule's menu: the voice goes on at the new rate.
    fn set_speed(&mut self, i: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if let Some(v) = self.view_mut(&id) {
            v.lesson.walk.update(now);
            v.lesson.walk.speed = i.min(walk::SPEEDS.len() - 1);
        }
        self.speech_sync(tx);
        tx.blur();
    }

    /// The narration scrolls to the word being spoken, by whole lines (the poll said the word moved), and the code pane to the lines it has reached.
    fn walk_follow(&mut self, id: &str, tx: &mut Tx) {
        let play = !self.walk_is_read();
        let geo = self.view(id).filter(|v| v.walk_ready() && play).map(|v| geo(self, v, v.lesson.walk.step.min(v.steps().len().saturating_sub(1))));
        let Some(v) = self.view_mut(id) else { return };
        if let Some(key) = v.views.walk_mut().ex.follow.take() {
            tx.scroll_into_view(key);
        }
        if let (true, Some(g), Some(step)) = (std::mem::take(&mut v.views.walk_mut().follow), geo, v.steps().get(v.lesson.walk.step)) {
            tx.scroll_to_y(words_key(v.lesson.walk.step), narration_top(v, step, &g));
        }
    }
}
impl<H: WalkHost> PlayActs for H {}

/// The key of a step's code scroller (a step starts at the top of its excerpt).
pub fn code_key(step: usize) -> String {
    format!("walk-code-{step}")
}

/// The key of a step's narration scroller (a step starts at the top of its text).
pub fn words_key(step: usize) -> String {
    format!("walk-words-{step}")
}

/// The key a script finds the lit word's mark by.
pub const WORD_KEY: &str = "walk-word";

/// The narration's colours for a step, a lit word and an appearance: rebuilt only when one of them changes.
#[derive(Clone, Debug, Default)]
pub struct Spans {
    pub key: (usize, isize, bool),
    pub spans: Vec<Span>,
    /// How many times they have been built (the test that frames within one word do not build them again).
    pub built: u32,
}

/// The first caption line the band shows when the word being spoken is on `line` (from 0) of `total`, `visible` lines at a time: the text
/// scrolls by whole lines, keeps one line before the word in view where the band has room for two, and stops at the last line.
pub fn top_line(line: usize, total: usize, visible: usize) -> usize {
    let visible = visible.max(1);
    let behind = usize::from(visible > 1);
    line.saturating_sub(behind).min(total.saturating_sub(visible))
}

/// How far the narration's viewport is scrolled for the word being spoken: a whole number of lines, so no line is cut at the top or bottom.
pub fn narration_top<V: WalkViews>(v: &Change<V>, step: &Step, g: &Geo) -> f32 {
    let Some(word) = usize::try_from(v.lesson.walk.word()).ok().and_then(|i| v.lesson.walk.schedule().and_then(|s| s.words.get(i))) else { return 0.0 };
    let line = lines_of(&step.narration[..word.range.end], g.narration_w) - 1;
    top_line(line, g.lines, g.lines_shown) as f32 * LINE
}
