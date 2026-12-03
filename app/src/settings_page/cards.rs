//! Picture cards: the choices of the Settings page that change how a view is laid out are cards, each with a small picture of the layout drawn from the theme's
//! tokens, as OpenCode's Settings › Preferences › Interface layout is (`shots/oc/sc-settings-preferences-*`). The card, its check and its rings are adapted from
//! `anomalyco/opencode-rune@be828df features/settings/src/mode_card.rs` (MIT, see `THIRD_PARTY_NOTICES.md`): a 120 pt `bg_base` card of 8 pt corners with a 1 pt
//! border that takes its room, 78 pt tall, the window sketched in `layer_01` with its navigation in `layer_02` fading into the card's name (12 pt, 530), the chosen
//! card with a 2 pt neutral border and a 16 pt accent check outside its corner. The pictures are rundr's own: the two Changes views, the diff's two layouts and the
//! walkthrough's two. A card is a radio of its group; a press chooses it and writes `settings.json` as every row does.

use super::rows;
use crate::settings::Settings;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use rune::{Color, El, TextStyle, col, el, icon, row, text};
use rundr_ui::tokens::motion;
use rundr_ui::tokens::border::Borders as _;
use rune_kit::Kit;

/// The card's name: 12 pt, medium (530), the compact line height.
const NAME: TextStyle = TextStyle::new(12.0, 530.0).lh(16.0);
/// The cards' distance in their row (`gap: 10px`).
pub const GAP: f32 = 10.0;
/// A card's width and its window's height (`height: 56px`); the name starts 14 pt above its foot.
pub const WIDTH: f32 = 120.0;
const WINDOW_H: f32 = 56.0;

/// What a card's window shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sketch {
    /// The classic Changes view: the header's two rows, the diff with its bars, the tree at the right.
    Classic,
    /// The Next Changes view: one toolbar, the tree at the left, the diff with its tinted rows.
    Next,
    /// One column of lines.
    Unified,
    /// The old text left, the new right.
    Split,
    /// A walkthrough read as a page: its steps at the left, a step's text and code.
    Read,
    /// A walkthrough played: the diagram stage, the caption band, the transport.
    Play,
}

/// One card of a group: the picture, its name, whether it is the chosen one.
pub struct Pick {
    pub sketch: Sketch,
    pub label: &'static str,
    pub on: bool,
}

/// A row of the page whose control is a group of cards: `pick` sets the setting from the index of the card pressed.
pub fn choice(k: &Kit, key: &'static str, title: &str, detail: &str, cards: Vec<Pick>, pick: fn(&mut Settings, usize)) -> El {
    let group = cards.into_iter().enumerate().fold(row().key(format!("{key}-cards")).gap(GAP).role("radiogroup").label(title.to_owned()), |g, (i, c)| {
        let card = card(k, format!("{key}-card-{i}"), c.label, c.sketch, c.on).on_press(move |s: &mut Rundr| {
            pick(&mut s.settings, i);
            s.settings_changed();
        });
        g.child(card)
    });
    rows::line(k, key, title, detail, group)
}

/// `interface-mode-option`: the card, its picture, its name, its rings and, where it is chosen, its check.
pub fn card(k: &Kit, key: String, label: &'static str, sketch: Sketch, checked: bool) -> El {
    let c = &k.c;
    let ease = motion::HOVER_FADE;
    let name = text(label).font(NAME).color(if checked { c.text_base } else { c.text_muted }).group_color(c.text_base).truncate_fade();
    let place = |e: El| e.pin(Some(10.0), Some(10.0), Some(10.0), None).h(WINDOW_H);
    // `mask-image: linear-gradient(to bottom, #000 45%, transparent calc(100% - 12px))`, as the card's ground laid over the window: fully faded before the name.
    let clear = c.bg_base.alpha(0.0);
    let fade = place(el().key("fade")).linear_gradient(std::f32::consts::PI, [(0.0, clear), (0.45, clear), ((WINDOW_H - 12.0) / WINDOW_H, c.bg_base), (1.0, c.bg_base)]);
    let body = col()
        .key("body")
        .w_full().line(Color::TRANSPARENT)
        .border_layout().clip_rounded(crate::tokens::radius::CARD_INNER)
        .child(el().key("sketch-box").w_full().h(10.0 + WINDOW_H - 14.0).a11y_hidden().child(place(window(k, sketch, checked)).opacity(if checked { 1.0 } else { 0.45 })).child(fade))
        .child(row().key("name").w_full().px(10.0).pb(8.0).center().child(name));
    let ring = |key: &'static str| el().key(key).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(crate::tokens::radius::CARD_INNER);
    el().key(key)
        .role("radio")
        .label_static(label)
        .focusable(true)
        .focus_selected(checked)
        .focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, c.border_focus)
        .w(WIDTH)
        .shrink()
        .min_w(0.0).radius(crate::tokens::radius::CARD_INNER)
        .fill(c.bg_base)
        .cursor(rune::Cursor::Pointer)
        .hover_group()
        .hover_motion(ease, ease)
        .child(body)
        .child(crate::tokens::motion::conceal(ring("border").line(c.border_muted)))
        .child(crate::tokens::motion::reveal(ring("hover-border").line(c.border_strong)))
        .child(ring("checked-border").selected(c.border_strong).opacity(if checked { 1.0 } else { 0.0 }).opacity_motion(ease))
        .children(checked.then(|| check_badge(k)))
}

/// `mode-option-check`: the chosen card's 16 pt check outside its top end corner, in the accent with the contrast ink, in a 2 pt ring of `layer_01` (a 20 pt disc under it).
fn check_badge(k: &Kit) -> El {
    let c = &k.c;
    el().key("check")
        .pin(None, Some(-8.0), Some(-8.0), None)
        .size(20.0, 20.0)
        .radius(crate::tokens::radius::round(20.0))
        .center()
        .fill(c.layer_01)
        .a11y_hidden()
        .child(el().size(16.0, 16.0).radius(crate::tokens::radius::round(16.0)).center().fill(c.bg_accent).child(icon(&rune_theme_opencode::icons::CHECK_SMALL, 16.0).color(c.text_contrast)))
}

/// The picture: colour gives the structure, the window on `layer_01`, its bars and columns on `layer_02`, the lines on `layer_04`, the diff's rows in the added and
/// removed tints; only the chosen card shows accent.
fn window(k: &Kit, sketch: Sketch, checked: bool) -> El {
    let c = &k.c;
    let accent = |f: f32| c.bg_accent.alpha(f * c.bg_accent.a);
    let frame = |inner: El| inner.key("sketch").corners([5.0, 5.0, 0.0, 0.0]).clip_corners([5.0, 5.0, 0.0, 0.0]).fill(c.layer_01).box_shadow(Pal::ring_in(c.border_muted));
    // The line of text, 2 pt high, `frac` of its column wide.
    let line = |frac: f32| el().h(2.0).w_frac(frac).radius(crate::tokens::radius::round(2.0)).fill(c.layer_04);
    // A diff row: 6 pt high, in `tint` where it has one, with a line of text in it.
    let added = c.success.fg.alpha(if checked { 0.38 } else { 0.28 });
    let removed = c.danger.fg.alpha(if checked { 0.38 } else { 0.28 });
    let diff_row = |tint: Option<Color>, frac: f32| {
        let r = row().w_full().h(6.0).px(2.0).center_y().radius(crate::tokens::radius::round(2.0)).child(line(frac));
        match tint {
            Some(t) => r.fill(t),
            None => r,
        }
    };
    // The bar of a mode or a tab: `n` small pills, the first the chosen one.
    let pills = |n: usize| {
        (0..n).fold(row().w_full().h(8.0).px(4.0).gap(3.0).center_y().fill(c.layer_02).rule_bottom(c.border_muted), |r, i| {
            let pill = el().w(14.0).h(4.0).radius(crate::tokens::radius::MARK);
            r.child(if i == 1 && checked { pill.fill(accent(0.55)) } else if i == 1 { pill.fill(c.text_faint) } else { pill.fill(c.layer_03) })
        })
    };
    // A column of navigation `w` wide: rows of a square and a line, the chosen one brightest.
    let rail = |w: f32, rows: usize, on: usize, end: bool| {
        let base = col().w(w).h_full().px(3.0).py(4.0).gap(3.0).fill(c.layer_02);
        (0..rows).fold(if end { base.rule_top(c.border_muted) } else { base.rule_end(c.border_muted) }, |r, i| {
            let ink = if i == on && checked { accent(0.55) } else if i == on { c.text_faint } else { c.layer_04 };
            r.child(row().h(4.0).w_full().gap(2.0).center_y().child(el().size(3.0, 3.0).radius(crate::tokens::radius::round(2.0)).fill(ink)).child(el().h(2.0).grow(1.0).radius(crate::tokens::radius::round(2.0)).fill(ink)))
        })
    };
    let lines = |rows: Vec<El>| col().grow(1.0).min_w(0.0).h_full().px(3.0).py(4.0).gap(2.0).children(rows);
    match sketch {
        Sketch::Classic => {
            // Two header rows over the diff, the tree at its right; the diff's lines are marked with bars at their edge, not tints.
            let bar = |color: Color| row().w_full().h(6.0).gap(2.0).center_y().child(el().w(1.5).h(6.0).fill(color)).child(line(0.7));
            let diff = lines(vec![bar(c.success.fg), bar(c.danger.fg), bar(c.layer_04), bar(c.success.fg)]);
            let head = col().w_full().child(pills(3)).child(row().w_full().h(5.0).px(4.0).center_y().fill(c.layer_01).child(line(0.5)));
            frame(col()).child(head).child(row().w_full().grow(1.0).min_h(0.0).child(diff).child(rail(26.0, 4, 1, false)))
        }
        Sketch::Next => {
            // One toolbar, the tree at the left, the diff's rows tinted across.
            let diff = lines(vec![diff_row(Some(added), 0.6), diff_row(Some(removed), 0.5), diff_row(None, 0.7), diff_row(Some(added), 0.4), diff_row(None, 0.55)]);
            frame(col()).child(pills(2)).child(row().w_full().grow(1.0).min_h(0.0).child(rail(26.0, 4, 1, true)).child(diff))
        }
        Sketch::Unified => frame(col()).child(lines(vec![diff_row(None, 0.5), diff_row(Some(removed), 0.7), diff_row(Some(added), 0.6), diff_row(Some(added), 0.4), diff_row(None, 0.65), diff_row(None, 0.3)])),
        Sketch::Split => {
            let side = |rows: Vec<El>| col().grow(1.0).min_w(0.0).h_full().px(3.0).py(4.0).gap(2.0).children(rows);
            let left = side(vec![diff_row(None, 0.5), diff_row(Some(removed), 0.7), diff_row(None, 0.4), diff_row(None, 0.65), diff_row(None, 0.3)]);
            let right = side(vec![diff_row(None, 0.5), diff_row(Some(added), 0.6), diff_row(Some(added), 0.4), diff_row(None, 0.65), diff_row(None, 0.3)]);
            frame(row()).child(left).child(el().w(0.5).h_full().fill(c.border_muted)).child(right)
        }
        Sketch::Read => {
            // The steps at the left, the page: a heading, a paragraph and the step's code under it.
            let heading = el().h(3.0).w_frac(0.45).radius(crate::tokens::radius::round(2.0)).fill(c.text_faint);
            let code = col().w_full().px(2.0).py(2.0).gap(2.0).radius(crate::tokens::radius::MARK).fill(c.layer_02).children([diff_row(Some(removed), 0.5), diff_row(Some(added), 0.6)]);
            let page = col().grow(1.0).min_w(0.0).h_full().px(4.0).py(4.0).gap(3.0).child(heading).child(line(0.9)).child(line(0.75)).child(code);
            frame(row()).child(rail(30.0, 4, 1, false)).child(page)
        }
        Sketch::Play => {
            // The stage with its nodes, the caption band, the transport with its scrubber.
            let node = |on: bool| el().size(14.0, 8.0).radius(crate::tokens::radius::MARK).fill(if on && checked { accent(0.55) } else { c.layer_03 });
            let stage = row().w_full().h(24.0).gap(8.0).center().radius(crate::tokens::radius::MARK).fill(c.layer_02).child(node(false)).child(el().w(8.0).h(1.0).fill(c.layer_04)).child(node(true)).child(el().w(8.0).h(1.0).fill(c.layer_04)).child(node(false));
            let transport = row().w_full().h(5.0).gap(3.0).center_y().child(el().size(4.0, 4.0).radius(crate::tokens::radius::round(4.0)).fill(c.text_faint)).child(el().h(2.0).grow(1.0).radius(crate::tokens::radius::round(2.0)).fill(c.layer_04));
            frame(col()).child(col().w_full().grow(1.0).min_h(0.0).px(4.0).py(4.0).gap(3.0).child(stage).child(line(0.8)).child(line(0.55)).child(transport))
        }
    }
}
