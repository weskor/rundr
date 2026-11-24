//! Drawing the Walkthrough player, in the Change view's card in place of Review's diff. Left, the step rail (Review's own,
//! [`view::rail_with`]: the same rows and checks) with the narration under it, whose words light up as they are spoken; right, a
//! strip ("Step n of m" and the title, Review's own too), the diagram stage, the transport bar and the code of the step on
//! Review's column grid. A change that has no walkthrough, or only a summary, says so instead. Kit tokens and components only;
//! the one motion is a node coming in, on the kit's overlay spring (see [`super::diagram`]).

use super::diagram;
use super::genview;
use super::layout::{self, GAP, ICON, SLOT, TEXT_PAD, TRAIL};
use super::pan;
use super::view::{self, CodeLine, Look};
use super::generate::Last;
use super::plan::PlanState;
use super::ChangeView;
use crate::icons;
use crate::state::Rundr;
use crate::views;
use rune::{Color, Cursor, Drag, El, Phase, ScrollSpec, Span, TextHighlight, TextStyle, Tx, col, el, icon, rich, row, text};
use rune_kit::diff::LineKind;
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::file_icons;
use rundr_explain::model::{Step, Walkthrough};

/// The key a script finds the lit word's mark by, and the narration scrolls to.
pub const WORD_KEY: &str = "walk-word";
/// The narration's type: body copy at 17 on a 26 line (1.5), and the longest line it is set to, about 70 characters of it.
const NARRATION_SIZE: f32 = 17.0;
const NARRATION_LINE: f32 = 26.0;
const NARRATION_MEASURE: f32 = 640.0;
/// The caption band's padding above and below the text and beside it, and how many lines it is as tall as at least and at most (it
/// scrolls past that, its edges fading where more is hidden). Three lines is what it asks for at least; two is all it keeps when the stage
/// needs the room.
const NARRATION_PAD: f32 = 12.0;
const NARRATION_SIDE: f32 = 24.0;
const NARRATION_ASKS_LINES: usize = 3;
const NARRATION_MIN_LINES: usize = 2;
const NARRATION_MAX_LINES: usize = 6;
const TRANSPORT_H: f32 = 44.0;
const HEAD_H: f32 = 36.0;
/// The strip above the stage (`view::strip`): 27 and its rule.
const STRIP_H: f32 = 28.0;
/// The stage is never left less than this tall by the code panel and the caption band.
const STAGE_MIN_H: f32 = 120.0;
/// The code panel takes this share of the player's column by default (`Ui::walk_code`), at least [`CODE_SHARE_MIN`] and at most [`CODE_SHARE_MAX`].
pub const CODE_SHARE: f32 = 0.35;
const CODE_SHARE_MIN: f32 = 0.15;
const CODE_SHARE_MAX: f32 = 0.7;
/// As short as this: its header and two lines.
const CODE_MIN_H: f32 = 96.0;
/// The grab area of the boundary between the stage and the code, over the code's top edge.
const GRAB_H: f32 = 8.0;

/// The saved share held to its range.
pub fn clamp_share(share: f32) -> f32 {
    share.clamp(CODE_SHARE_MIN, CODE_SHARE_MAX)
}

/// The key of a step's code scroller (a step starts at the top of its excerpt).
pub fn code_key(step: usize) -> String {
    format!("walk-code-{step}")
}

/// The narration's colours for a step, a lit word and an appearance: rebuilt only when one of them changes.
#[derive(Clone, Debug, Default)]
pub struct Spans {
    pub key: (usize, isize, bool),
    pub spans: Vec<Span>,
    /// How many times they have been built (the test that frames within one word do not build them again).
    pub built: u32,
}

/// What a person sees in Walkthrough mode.
pub fn build(s: &Rundr, v: &ChangeView, k: &Kit, space: &str) -> El {
    match v.walkthrough.as_ref() {
        None => none_state(s, v, k),
        Some(w) if v.steps().is_empty() => summary_state(s, w, v, k),
        Some(w) => player(s, v, w, k, space),
    }
}

// ---- the states that are not the player ---------------------------------------------------------------------------------------

/// A centred card: a title, paragraphs, and `extra` under them.
fn card(k: &Kit, key: &'static str, title: &str, paragraphs: Vec<(&'static str, String, Color)>, extra: Option<El>) -> El {
    let c = &k.c;
    let mut card = col().key(key).w(460.0).gap(10.0).child(text(title.to_owned()).font(k.ty.body_medium).color(c.text_base).key("title").wrap());
    for (key, words, color) in paragraphs {
        card = card.child(text(words).font(k.ty.ui).color(color).key(key).wrap());
    }
    if let Some(extra) = extra {
        card = card.child(extra);
    }
    col().key("change-body").w_full().grow(1.0).min_h(0.0).center().child(card)
}

/// No `walkthrough.json` for this change: what a walkthrough is and how one is made, what will make it (found before the run, see
/// [`super::plan`]), and the button that makes it. While a run is going on the card shows its phases and "Cancel" instead; after a run that could
/// not use its model CLI it shows why, whole, with "Try again" and "Choose model…".
fn none_state(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let what = ("what", "A walkthrough is a guided tour of a change: it is cut into steps, each with a short narration that lights up word by word, a diagram that builds up as you go and the code the step is about.".to_owned(), c.text_muted);
    if v.generation.running() {
        let how = ("how", format!("{} is writing it for this change. It checks what it wrote against the diff before anything is saved, and the walkthrough shows here when it is done.", genview::who(s, v)), c.text_muted);
        return card(k, "change-generating-card", "Generating the walkthrough\u{2026}", vec![what, how], Some(genview::card_extra(v, k)));
    }
    if let Some(Last::Failed(error)) = &v.generation.last {
        let after = col().key("after").gap(16.0).child(genview::failure_text(error, k)).child(genview::failure_actions(k, ControlSize::Regular));
        return card(k, "change-walkthrough-failed", "The walkthrough could not be made", Vec::new(), Some(after));
    }
    let how = ("how", "Writing one takes a model, so it is made on request: rundr asks claude or omp (the Settings window says which), signed in with your subscription and with its tools off, and checks the answer against the diff before it saves anything.".to_owned(), c.text_muted);
    let mut after = col().key("after").gap(10.0);
    if let Some(plan) = genview::plan_line(s, k) {
        after = after.child(plan);
    }
    let mut actions = row().key("generate-actions").gap(8.0).child(genview::button(k));
    if matches!(s.walk_plan.state, PlanState::Failed(_)) {
        actions = actions.child(genview::choose_model(k, ControlSize::Regular));
    }
    after = after.child(actions).child(text("Press 2 to read the diff in the meantime.").font(k.ty.ui).color(c.text_faint).key("read").wrap());
    card(k, "change-walkthrough", "No walkthrough yet", vec![what, how], Some(after))
}

/// A walkthrough the generator could only make a summary of: the summary, why there are no steps, and the button to try again (which
/// asks first, as for any file there). While a run is going on the card shows its phases and "Cancel" instead.
fn summary_state(s: &Rundr, w: &Walkthrough, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let mut extra = col().key("reasons").gap(4.0);
    let reasons: &[String] = w.meta.fallback_reasons.as_deref().unwrap_or(&[]);
    if !reasons.is_empty() {
        extra = extra.child(text("Why there are no steps").font(k.ty.small_medium).color(c.text_muted).key("reasons-title"));
        for (i, r) in reasons.iter().enumerate() {
            extra = extra.child(text(r.clone()).font(k.ty.small).color(c.text_faint).key(format!("reason-{i}")).wrap());
        }
    }
    let mut paragraphs = vec![("summary", w.summary.clone(), c.text_base)];
    paragraphs.push(("read", "This is a summary: the model\u{2019}s steps did not pass the checks. Press 2 to read the diff.".to_owned(), c.text_muted));
    if v.generation.running() {
        return card(k, "change-generating-card", &w.title, paragraphs, Some(col().key("after").gap(16.0).child(extra).child(genview::card_extra(v, k))));
    }
    if let Some(Last::Failed(error)) = &v.generation.last {
        let failed = col().key("failed").gap(8.0).child(text("The walkthrough could not be made again").font(k.ty.small_medium).color(c.text_muted).key("failed-title")).child(genview::failure_text(error, k));
        let after = col().key("after").gap(16.0).child(extra).child(failed).child(genview::failure_actions(k, ControlSize::Regular));
        return card(k, "change-walkthrough-summary", &w.title, paragraphs, Some(after));
    }
    let mut after = col().key("after").gap(16.0).child(extra);
    if let Some(plan) = genview::plan_line(s, k) {
        after = after.child(plan);
    }
    let mut actions = row().key("generate-actions").gap(8.0).child(genview::button(k));
    if matches!(s.walk_plan.state, PlanState::Failed(_)) {
        actions = actions.child(genview::choose_model(k, ControlSize::Regular));
    }
    let after = after.child(actions);
    card(k, "change-walkthrough-summary", &w.title, paragraphs, Some(after))
}

// ---- the player ---------------------------------------------------------------------------------------------------------------

fn player(s: &Rundr, v: &ChangeView, w: &Walkthrough, k: &Kit, space: &str) -> El {
    let n = v.walk.step.min(w.steps.len() - 1);
    let step = &w.steps[n];
    let side = view::rail_with(v, k, Some(n));
    let heights = heights(s, v, step, k);
    let key = space.to_owned();
    let cap = heights.code_cap;
    let main = col()
        .key("walk-main")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .on_layout(move |s: &mut Rundr, r: [f32; 4]| s.walk_main_box(&key, [r[2], r[3]], cap))
        .child(view::strip(v, k, Some(n)))
        .child(stage(s, v, k, space))
        .child(narration(v, step, k, heights.band))
        .child(transport(s, v, k, n))
        .child(code(s, v, step, n, k, space, heights.code));
    row().key("walk").w_full().grow(1.0).min_h(0.0).child(side).child(main)
}

/// How the player's column is shared out, tallest claim first: the strip and the transport bar; the stage, as tall as its drawing has to be
/// to be shown whole at its smallest scale (never under [`STAGE_MIN_H`]); the code panel's [`CODE_MIN_H`]; the caption band's two lines;
/// then the band up to the lines the text takes at the width it has, and the code panel up to its saved share.
struct Heights {
    band: f32,
    code: f32,
    /// The tallest the code panel can be made now (its share and a drag are held to it).
    code_cap: f32,
}

fn heights(s: &Rundr, v: &ChangeView, step: &Step, k: &Kit) -> Heights {
    let column = if v.main_h > 0.0 { v.main_h } else { 600.0 };
    let need = v.placed(v.stage).map_or(0.0, |p| p.need_h.ceil()).max(STAGE_MIN_H);
    let spare = column - STRIP_H - TRANSPORT_H - need;
    let band_of = |lines: usize| lines as f32 * NARRATION_LINE + 2.0 * NARRATION_PAD + 1.0;
    // Whole lines only: a line cut through is worse than one fewer. Room for them is what the code panel's minimum leaves.
    let room = ((spare - CODE_MIN_H - 2.0 * NARRATION_PAD - 1.0) / NARRATION_LINE).floor().max(0.0) as usize;
    let band = band_of(narration_lines(v, step, k).min(room).max(NARRATION_MIN_LINES));
    let code_cap = (spare - band).max(CODE_MIN_H).round();
    let code = (clamp_share(s.ui.walk_code) * column).min(code_cap).max(CODE_MIN_H).round();
    Heights { band, code, code_cap }
}

/// The narration's type.
fn narration_style(k: &Kit) -> TextStyle {
    TextStyle { size: NARRATION_SIZE, line_height: NARRATION_LINE, ..k.ty.body }
}

/// How many lines the narration takes at the width the band has (the column the last layout reported, less the band's sides, and no wider
/// than [`NARRATION_MEASURE`]), held to what the band asks for at least and holds at most. Before the first layout, a column of the measure.
fn narration_lines(v: &ChangeView, step: &Step, k: &Kit) -> usize {
    let width = if v.main_w > 0.0 { (v.main_w - 2.0 * NARRATION_SIDE).clamp(1.0, NARRATION_MEASURE) } else { NARRATION_MEASURE };
    let (_, height) = rune::text::measure(&step.narration, &[], narration_style(k), Some(width));
    ((height / NARRATION_LINE).round() as usize).clamp(NARRATION_ASKS_LINES, NARRATION_MAX_LINES)
}

/// The step's narration as a caption band under the diagram, `height` tall: the words spoken in full ink, the one being spoken in the accent
/// on a soft accent fill, the ones to come muted. One text, its colours respanned when the lit word changes, not every frame. The lit word
/// changes colour and background only, never weight or size, so no word's advance changes and the lines never re-wrap as the words light up.
pub(super) fn narration(v: &ChangeView, step: &Step, k: &Kit, height: f32) -> El {
    let c = &k.c;
    let word = v.walk.word();
    let Some(schedule) = v.walk.schedule() else { return el() };
    let key = (v.walk.step, word, k.dark);
    let mut cache = v.spans.borrow_mut();
    if cache.as_ref().is_none_or(|s| s.key != key) {
        let built = cache.as_ref().map_or(0, |s| s.built) + 1;
        let words = &schedule.words;
        let cut = word.clamp(0, words.len() as isize) as usize;
        let mut spans = Vec::new();
        if cut > 0 {
            spans.push(Span::new(words[0].range.start, words[cut - 1].range.end).color(c.text_base));
        }
        if let Some(w) = usize::try_from(word).ok().and_then(|i| words.get(i)) {
            spans.push(Span::new(w.range.start, w.range.end).color(c.text_accent));
        }
        *cache = Some(Spans { key, spans, built });
    }
    let spans = cache.as_ref().map(|s| s.spans.clone()).unwrap_or_default();
    let style = narration_style(k);
    let mut words = rich(step.narration.clone(), spans).font(style).color(c.text_muted).key("narration").w_full().max_w(NARRATION_MEASURE);
    if let Some(w) = usize::try_from(word).ok().and_then(|i| schedule.words.get(i)) {
        let wash = k.alpha(c.text_accent, if k.dark { 0.24 } else { 0.16 });
        words = words.text_highlight(TextHighlight::new(w.range.clone(), wash).color(c.text_accent).key(WORD_KEY));
    }
    let scroll = col().key("walk-words").w_full().grow(1.0).min_h(0.0).items_center().px(NARRATION_SIDE).py(NARRATION_PAD).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(NARRATION_PAD * 1.5).child(words);
    // The lit word is also named for a script (and a screen reader): its number among the words, `-1` before the first.
    let mark = el().key("walk-word-mark").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden().label(format!("{word}/{}", schedule.words.len()));
    col().key("walk-narration").w_full().h(height).fill(c.bg_base).child(el().key("rule").w_full().h(1.0).fill(c.border_weak).a11y_hidden()).child(scroll).child(mark)
}

/// The stage: the diagram of the walkthrough in the room there is. Its size is what the layout last reported; the diagram is
/// placed once for that size and stays where it is while the steps change what shows. One that does not fit at the scale its text
/// reads at is larger than the stage: the stage is then a scroll viewport over it (the wheel and a trackpad move it both ways, a drag of its
/// background too, `shift-h` `shift-j` `shift-k` `shift-l` by 64 points), with a fade on each side that has more behind it, and a
/// "Recentre" button while the view is away from the step's focus (see [`super::pan`]). A drawing that fits is shown whole, with none of it.
fn stage(s: &Rundr, v: &ChangeView, k: &Kit, space: &str) -> El {
    let c = &k.c;
    let (at, laid) = (space.to_owned(), space.to_owned());
    let mut stage = col().key("walk-stage").w_full().grow(1.0).min_h(120.0).fill(c.bg_base).clip_rounded(0.0).on_layout(move |s: &mut Rundr, r: [f32; 4]| s.walk_stage(&laid, r));
    let (Some(placed), Some(frame)) = (v.placed(v.stage), v.frame()) else { return stage };
    let drawing = diagram::draw(&placed, &frame, k).on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| s.walk_diagram(&at, r, tx));
    if !placed.scrolls() {
        return stage.child(drawing);
    }
    let key = space.to_owned();
    let drawing = drawing.cursor(Cursor::Grab).on_drag(move |s: &mut Rundr, d: &mut Drag, tx: &mut Tx| s.walk_drag(&key, d, tx));
    stage = stage.child(col().key(pan::KEY).w_full().grow(1.0).min_h(0.0).scroll_xy().scroll_edge_fade(diagram::PAD / 2.0).child(drawing));
    if v.pan.away() {
        let button = IconButton::new(&icons::RECENTRE)
            .control_size(ControlSize::Small)
            .variant(IconButtonVariant::Neutral)
            .label("Recentre")
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": "recentre" }), tx))
            .build(k)
            .key("walk-recentre");
        stage = stage.child(views::tip_keys(&s.keymap, button, "Recentre", Some("change.walk:recentre")).pin(None, Some(8.0), Some(8.0), None));
    }
    stage
}

// ---- the transport ------------------------------------------------------------------------------------------------------------

fn transport(s: &Rundr, v: &ChangeView, k: &Kit, n: usize) -> El {
    let c = &k.c;
    let count = v.steps().len();
    let playing = v.walk.playing;
    let button = |icon: &'static rune::Icon, key: &'static str, label: &str, action: &'static str, off: bool, variant: IconButtonVariant| {
        let b = IconButton::new(icon)
            .control_size(ControlSize::Large)
            .variant(variant)
            .label(label.to_owned())
            .disabled(off)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": action.rsplit(':').next().unwrap_or_default() }), tx))
            .build(k)
            .key(key);
        views::tip_keys(&s.keymap, b, label, Some(action))
    };
    let previous = button(&icons::STEP_BACK, "walk-prev", "Previous step", "change.walk:previous", n == 0, IconButtonVariant::GhostMuted);
    let play = button(
        if playing { &icons::PAUSE } else { &icons::PLAY },
        "walk-play",
        if playing { "Pause" } else { "Play" },
        "change.walk:play",
        false,
        IconButtonVariant::Contrast,
    );
    let next = button(&icons::STEP_FORWARD, "walk-next", "Next step", "change.walk:next", n + 1 >= count, IconButtonVariant::GhostMuted);
    // One segment per step: the ones before this one full, this one filling with the position inside the step.
    let progress = v.walk.progress() as f32;
    let segments: Vec<El> = (0..count)
        .map(|i| {
            let fill = if i < n { 1.0 } else if i == n { progress } else { 0.0 };
            let mut track = row().key("track").w_full().h(4.0).radius(k.radius.xs).fill(c.layer_03);
            if fill > 0.0 {
                track = track.child(el().key("fill").grow(fill).h(4.0).radius(k.radius.xs).fill(c.icon_accent).a11y_hidden());
            }
            if fill < 1.0 {
                track = track.child(el().grow(1.0 - fill).h(4.0).a11y_hidden());
            }
            let title = v.steps()[i].title.clone();
            row()
                .key(format!("scrub-{i}"))
                .grow(1.0)
                .min_w(0.0)
                .h(TRANSPORT_H - 12.0)
                .items_center()
                .cursor(rune::Cursor::Pointer)
                .label(format!("Step {}: {title}", i + 1))
                .help(format!("Step {}: {title}", i + 1))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(i, tx))
                .child(track)
        })
        .collect();
    let scrub = row()
        .key("walk-scrub")
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .role("progressbar")
        .label(format!("Step {} of {count}, {}%", n + 1, (progress * 100.0).round()))
        .children(segments);
    let speed = {
        let label = format!("{}x", walk_speed(v));
        let b = Button::new(label.clone())
            .control_size(ControlSize::Small)
            .variant(ButtonVariant::GhostMuted)
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": "speed" }), tx))
            .build(k)
            .key("walk-speed");
        views::tip(b, "Speed: < slower, > faster")
    };
    let mute = crate::speech::supported().then(|| {
        let speaking = s.settings.speak_narration;
        let b = IconButton::new(if speaking { &icons::SPEAKER } else { &icons::SPEAKER_MUTED })
            .control_size(ControlSize::Small)
            .variant(IconButtonVariant::GhostMuted)
            .label(if speaking { "Mute narration" } else { "Speak narration" })
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": "mute" }), tx))
            .build(k)
            .key("walk-mute");
        views::tip(b, if speaking { "Mute narration: M" } else { "Speak narration: M" })
    });
    let open = {
        let b = Button::new("Open in Review")
            .control_size(ControlSize::Small)
            .variant(ButtonVariant::Neutral)
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": "open" }), tx))
            .build(k)
            .key("walk-open");
        views::tip(b, "Open this step in Review: Enter or O")
    };
    let rule = || el().w_full().h(1.0).fill(c.border_weak).a11y_hidden();
    let bar = row().key("walk-transport").w_full().h(TRANSPORT_H - 2.0).px(14.0).gap(8.0).center_y().child(previous).child(play).child(next).child(scrub).child(speed).children(mute).child(open);
    col().key("walk-transport-bar").w_full().child(rule().key("rule-top")).child(bar).child(rule().key("rule-bottom"))
}

/// The speed as the button says it (`1x`, `1.25x`).
fn walk_speed(v: &ChangeView) -> String {
    let f = v.walk.factor();
    if f.fract() == 0.0 { format!("{f:.0}") } else { format!("{f}") }
}

// ---- the code ----------------------------------------------------------------------------------------------------------------

/// The step's excerpt: where it is (the file's icon and path, the signature of the hunk, what the excerpt adds and removes), then its
/// lines on Review's column grid: the bar, column A (a seen line's mark), the two numbers, the code with its syntax colours and
/// the change style's tints. When the hunk is not in the diff the excerpt's own text is shown, without numbers.
fn code(s: &Rundr, v: &ChangeView, step: &Step, n: usize, k: &Kit, space: &str, height: f32) -> El {
    let c = &k.c;
    let l = Look::new(k, s.settings.change_style);
    let place = v.step_place(n);
    let mut rows: Vec<El> = Vec::new();
    let (mut adds, mut dels, mut widest) = (0usize, 0usize, 0u32);
    let title = match place {
        Some((f, h)) => {
            let (f, h) = (f as usize, h as usize);
            let hunk = &v.diff.files()[f].hunks[h];
            let end = (step.line_end as usize).min(hunk.lines.len().saturating_sub(1));
            for i in step.line_start as usize..=end {
                let Some(ln) = hunk.lines.get(i) else { break };
                match ln.kind {
                    LineKind::Added => adds += 1,
                    LineKind::Removed => dels += 1,
                    LineKind::Context => {}
                }
                widest = widest.max(super::columns(&ln.text));
                let colours = v.line_colours(f, h, i);
                let spec = CodeLine {
                    kind: ln.kind,
                    old: ln.old,
                    new: ln.new,
                    code: &ln.text,
                    colours: &colours,
                    words: &ln.changes,
                    no_newline: ln.no_newline,
                    seen: v.line_seen(f, h, i),
                    note: false,
                    selected: false,
                    emphasised: false,
                    selectable: false,
                    buffer: false,
                };
                rows.push(view::code_row(v, &l, usize::MAX, &spec, false).key(format!("l{i}")));
            }
            v.hunk_title(f, h)
        }
        None => {
            for (i, raw) in step.excerpt.lines().enumerate() {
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
                let spec = CodeLine { kind, old: None, new: None, code, colours: &[], words: &[], no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: false };
                rows.push(view::code_row(v, &l, usize::MAX, &spec, false).key(format!("l{i}")));
            }
            step.hunk_ref.clone()
        }
    };
    let digits = v.gutter_digits();
    // The viewport's width as the last frame laid it out, so the rows fill it when the code is narrower than it.
    let view_w = rune::memo::layout(&code_key(n)).map_or(0.0, |r| r[2]);
    let content_w = layout::text_x(l.adv, digits, l.bar) + widest as f32 * l.adv + TRAIL;
    let kind = icon(file_icons::file(&step.path), ICON).key("file-icon").a11y_hidden();
    let mut cell = row()
        .key("cell")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(GAP)
        .pl(TEXT_PAD)
        .pr(TRAIL)
        .child(row().key("path").items_center().min_w(0.0).shrink().child(view::path_el(&l, &step.path)))
        .child(text(title).font(l.small).color(l.muted).truncate().min_w(0.0).shrink().key("signature"))
        .child(row().key("space").grow(1.0).a11y_hidden());
    if let Some(d) = view::delta(&l, adds, dels) {
        cell = cell.child(d);
    }
    let lead = view::lead(&l, digits, HEAD_H - 1.0, el().key("slot").size(SLOT, SLOT).a11y_hidden(), Some(kind));
    let head = row().key("walk-code-head").w_full().h(HEAD_H - 1.0).items_center().fill(l.header_bg).child(lead).child(cell);
    let key = space.to_owned();
    let scroll = col()
        .key(code_key(n))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(l.bg)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_xy()
        .on_layout(move |s: &mut Rundr, r: [f32; 4]| s.walk_code_box(&key, r[3]))
        .child(col().key("lines").w_full().min_w(content_w.max(view_w)).role("list").label("Code of the step").children(rows));
    let rule = |key: &'static str| el().key(key).w_full().h(1.0).fill(c.border_weak).a11y_hidden();
    // Its top edge is the boundary with the stage: a grab area over it (the cursor is the resize one) takes the drag that moves it.
    let drag_space = space.to_owned();
    let grab = el().key("walk-code-resize").absolute(0.0, 0.0).w_full().h(GRAB_H).cursor(Cursor::ResizeRow).on_drag(move |s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| match d.phase {
        Phase::Down => s.walk_drag_from = Some(height),
        Phase::Move => {
            if let Some(from) = s.walk_drag_from {
                s.walk_code_drag(&drag_space, from, d.dy);
            }
        }
        Phase::Up => {
            s.walk_drag_from = None;
            s.walk_code_drag_done();
        }
    });
    col().key("walk-code").w_full().h(height).child(head).child(rule("rule")).child(scroll).child(grab)
}

// ---- the footer ---------------------------------------------------------------------------------------------------------------

/// Where the player is and the keys it has, as the footer of Review says its own.
pub fn footer(_s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let place = format!("Step {} of {} \u{b7} {}x \u{b7} {}", v.walk.step + 1, v.steps().len(), walk_speed(v), if v.walk.playing { "playing" } else { "paused" });
    let hint = "space play or pause \u{b7} n next \u{b7} p previous \u{b7} r replay \u{b7} < > speed \u{b7} m mute \u{b7} j k scroll the code \u{b7} Enter open in Review";
    row()
        .key("change-footer")
        .w_full()
        .h(28.0)
        .px(14.0)
        .gap(12.0)
        .center_y()
        .fill(c.layer_01)
        .child(text(place).font(k.ty.text_xsmall_medium).color(c.text_base).single_line().key("walk-position"))
        .child(text(hint).font(k.ty.text_xsmall).color(c.text_muted).truncate().key("change-hint").grow(1.0).min_w(0.0))
}
