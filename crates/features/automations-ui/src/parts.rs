//! The pieces the Automations page is made of, in OpenCode's measures (`packages/app/src/automations/automations.css`, the Rune rewrite's `surfaces/automations/parts.rs`): the 15/560 title, the
//! 13/440 body, the 12/440 meta, the 12 mono code, the status dot, the labelled rows of the quiet footer, the section (a 13/530 title over its words over its content), a code surface with
//! its copy button, and the banner of a failure or of something that waits for the person. Colours are the theme's `Pal`.

use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, BODY_MED};
use rune::{Color, El, Span, TextStyle, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

use super::model::Dot;
use rundr_automations::listening::Listens;
use crate::*;

/// What makes a hand-built control (a row that is a button) something the keyboard reaches: it takes Tab and Space/Enter, and a press moves the keyboard to it (the window's focus ring draws on it).
pub trait Reach {
    fn reach(self) -> Self;
}

impl Reach for El {
    fn reach(self) -> El {
        self.focusable(true).preserve_focus_on_press(false)
    }
}

pub const TITLE: TextStyle = TextStyle::new(15.0, 560.0).lh(20.0).tracking(-0.13);
pub const META: TextStyle = TextStyle::new(12.0, 440.0).lh(20.0);
pub const META_MED: TextStyle = TextStyle::new(12.0, 530.0).lh(20.0);
pub const CODE: TextStyle = TextStyle::new(12.0, 440.0).lh(20.0).mono();
pub const ROW_TITLE: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
pub const ROW_SUB: TextStyle = TextStyle::new(11.0, 440.0).lh(14.0).tracking(-0.02);
pub const GROUP: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).tracking(-0.04);

/// The width of a labelled row's label (OpenCode: `grid-cols-[88px_minmax(0,1fr)]`) and the gap after it.
pub const LABEL_W: f32 = 88.0;
pub const LABEL_GAP: f32 = 16.0;

/// A long text is folded to this many lines until the reader opens it.
pub const FOLD_LINES: usize = 12;

/// The status dot, 8 pt: success for active; the warning role for what waits for the person; the danger role for what paused itself; faint for what the person paused; a ring for what is
/// finished or off.
pub fn dot(p: &Pal, d: Dot) -> El {
    let base = el().key("status-dot").size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).a11y_hidden();
    match d {
        Dot::Active => base.fill(p.success),
        Dot::Paused => base.fill(p.faint),
        Dot::Waiting => base.fill(p.warning),
        Dot::Failed => base.fill(p.danger),
        Dot::Done => base.ring(p.faint),
        Dot::Expired => base.ring(p.faint).fill(p.border),
        Dot::Off => base.ring(p.icon_faint),
    }
}

/// A row's dot: [`dot`], except that an active automation that is **not listening** (no engine runs, it is an older build, its source is down) is the muted "would be active" ring: a hollow 8 pt ring in the
/// `success` role at half strength. Its status stays "Active" in words; the colour no longer says that anything is happening.
pub fn row_dot(p: &Pal, d: Dot, listens: &Listens) -> El {
    if d == Dot::Active && !listens.is_yes() {
        return el().key("status-dot").size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).a11y_hidden().ring(p.success.alpha(0.55));
    }
    dot(p, d)
}

/// What a row's dot says in a tooltip: the status, and for an active automation that does not listen, why.
pub fn row_dot_words(d: Dot, listens: &Listens) -> String {
    match (d, listens.words()) {
        (Dot::Active, Some(why)) => format!("Active. {why}"),
        _ => dot_words(d).to_owned(),
    }
}

/// The word that says what a dot says, for its tooltip and its accessible name.
pub fn dot_words(d: Dot) -> &'static str {
    match d {
        Dot::Active => "Active",
        Dot::Paused => "Paused by you",
        Dot::Waiting => "Waiting for your review",
        Dot::Failed => "Paused with a reason",
        Dot::Done => "Completed",
        Dot::Expired => "Expired",
        Dot::Off => "Off for this workspace",
    }
}

/// A labelled row of the quiet footer: the label in the faint ink in an 88 pt column, the values after it.
pub fn field(p: &Pal, key: &'static str, label: &str, values: El) -> El {
    row().key(key).w_full().gap(LABEL_GAP).items_start().child(text(label.to_owned()).w(LABEL_W).font(META).color(p.faint)).child(values.grow(1.0).shrink().min_w(0.0))
}

/// A section: its title (13/530), its words under it, then its content.
pub fn section(key: &'static str, p: &Pal, title: &str, words: Option<El>, content: El) -> El {
    col().key(key).w_full().gap(10.0).child(col().w_full().child(text(title.to_owned()).font(BODY_MED).color(p.text)).children(words)).child(content)
}

/// The warning role as words. The role's own amber is for a dot or a ring; as text on a light ground it is 2.1:1, so words take the palette's darker yellow there (`cancelled`: `yellow-900` in light, the
/// warning itself in dark), the one OpenCode reads a warning's words in.
pub fn warn(p: &Pal) -> Color {
    p.cancelled
}

/// The kind of a banner: what it is about decides its ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something waits for the person (the warning role).
    Warning,
    /// Something stopped by itself (the danger role).
    Danger,
    /// Something to know.
    Neutral,
}

/// A banner: a dot in its tone, a title in the tone's ink, a muted line under it, and its actions at the right. `layer1`, 8 pt corners, a hairline: OpenCode's calm failure card.
pub fn banner(p: &Pal, key: &'static str, tone: Tone, title: &str, body: &str, actions: Vec<El>) -> El {
    let (dot_ink, ink) = match tone {
        Tone::Warning => (p.warning, warn(p)),
        Tone::Danger => (p.danger, p.danger),
        Tone::Neutral => (p.text, p.text),
    };
    let mut words = col().grow(1.0).shrink().min_w(0.0).gap(4.0).child(
        row().w_full().gap(8.0).center_y().child(el().size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).fill(dot_ink).a11y_hidden()).child(text(title.to_owned()).font(BODY_MED).color(ink).grow(1.0).shrink().min_w(0.0).wrap()),
    );
    if !body.is_empty() {
        words = words.child(text(body.to_owned()).font(BODY).color(p.muted).wrap().selectable(true));
    }
    row()
        .key(key)
        .role("alert")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(16.0)
        .items_start().radius(rundr_ui::tokens::radius::CARD_INNER)
        .fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted))
        .child(words)
        .child(row().gap(8.0).center_y().flex_wrap().children(actions))
}

/// A text that is code or a prompt, as a surface: `layer1`, 6 pt corners, a hairline, selectable, a copy button at its top right; folded past [`FOLD_LINES`] lines until opened.
pub fn code_card<H: AutosView>(s: &H, p: &Pal, slot: &str, body: &str, style: TextStyle) -> El {
    let lines = body.lines().count();
    let long = lines > FOLD_LINES;
    let open = s.autos().open_folds.contains(slot);
    let words = text(body.to_owned()).font(style).color(p.text).w_full().wrap_anywhere().selectable(true);
    let mut clip = col().key(format!("{slot}-text")).w_full().child(words);
    if long && !open {
        clip = clip.max_h(FOLD_LINES as f32 * style.line_px()).clip_fade(0.0, 0.0, 0.0, 24.0);
    }
    let mut main = col().grow(1.0).shrink().min_w(0.0).pl(6.0).pt(2.0).child(clip);
    if long {
        let key = slot.to_owned();
        let label = if open { "Show less" } else { "Read more" };
        main = main.child(
            row()
                .key("fold-toggle")
                .role("button")
                .reach()
                .label(label)
                .expanded(open)
                .self_start()
                .h(24.0)
                .mt(4.0)
                .gap(2.0)
                .center_y().radius(rundr_ui::tokens::radius::SMALL)
                .hover(p.hover)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    if !s.autos_mut().open_folds.remove(&key) {
                        s.autos_mut().open_folds.insert(key.clone());
                    }
                })
                .child(text(label).font(BODY_MED).color(p.muted))
                .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if open { std::f32::consts::PI } else { 0.0 })),
        );
    } else {
        main = main.pb(2.0);
    }
    row().key(slot.to_owned()).w_full().items_start().gap(8.0).padding(8.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted)).child(main).child(copy_button(s, p, slot, body))
}

/// The 24 pt copy button of a code card: the copy icon, and a check for a moment after it copied (`autos_tick` takes it back).
pub fn copy_button<H: AutosView>(s: &H, p: &Pal, slot: &str, body: &str) -> El {
    let body = body.to_owned();
    let slot_key = slot.to_owned();
    let done = s.autos().copied.as_ref().is_some_and(|(k, _)| k == slot);
    row()
        .key(format!("{slot}-copy"))
        .role("button")
        .reach()
        .label(if done { "Copied" } else { "Copy" })
        .help(if done { "Copied" } else { "Copy" })
        .size(24.0, 24.0)
        .center().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .press(p.pressed)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
            tx.copy(body.clone());
            s.autos_mut().copied = Some((slot_key.clone(), autos_now(s)));
        })
        .child(if done { icon(&ic::CHECK, 14.0).color(p.icon) } else { icon(&ic::COPY, 14.0).color(p.icon_muted) })
}

/// The spans that colour `code` as JavaScript in the kit's syntax theme, every byte of it in the mono face (the gaps between the coloured pieces too, so the text is one face).
pub fn code_spans(k: &Kit, code: &str) -> Vec<Span> {
    let lit = rune_kit::syntax::highlight(Some("javascript"), code);
    let theme = rune_kit::syntax::SyntaxTheme::from_kit(k);
    let mut coloured = theme.spans(&lit, 0);
    coloured.sort_by_key(|s| s.start);
    let mut out: Vec<Span> = Vec::new();
    let mut at = 0usize;
    for s in coloured {
        let (start, end) = (s.start as usize, (s.end as usize).min(code.len()));
        if start < at || start >= end {
            continue;
        }
        if start > at {
            out.push(Span::new(at, start).mono());
        }
        let mut span = s;
        span.mono = true;
        out.push(span);
        at = end;
    }
    if at < code.len() {
        out.push(Span::new(at, code.len()).mono());
    }
    out
}

/// The 24 pt `⋯` button of a row: ghost, `layer2` while its menu is open. Its menu is attached by the caller (`menu_button`).
pub fn more_button(p: &Pal, key: &str, open: bool) -> El {
    row()
        .key(key.to_owned())
        .size(24.0, 24.0)
        .center().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if open { p.layer2 } else { Color::TRANSPARENT })
        .hover(p.hover)
        .press(p.pressed)
        .role("button")
        .reach()
        .label("More")
        .help("More")
        .expanded(open)
        .child(icon(&ic::OUTLINE_DOTS, 16.0).color(p.icon))
}

/// A template split into its words and its data references: `{job}` is a field (shaped as [`rundr_automations::prompt::braces`] reads one), everything else is prose.
fn pieces(template: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let field = after.find('}').map(|end| &after[..end]).filter(|n| n.bytes().next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_') && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
        match field {
            Some(name) => {
                out.push((false, rest[..open].to_owned()));
                out.push((true, name.to_owned()));
                rest = &after[name.len() + 1..];
            }
            None => {
                out.push((false, rest[..=open].to_owned()));
                rest = after;
            }
        }
    }
    out.push((false, rest.to_owned()));
    out
}

/// The message of an automation as a surface (the same card as [`code_card`], with its copy button): the template's words as prose and each data reference (`{job}`, `{request}`) as a chip, so what is the
/// automation's own text and what is the event's data can be told apart. Long templates fold as code does.
pub fn message_card<H: AutosView>(s: &H, p: &Pal, slot: &str, template: &str) -> El {
    let lines = template.lines().count();
    let long = lines > FOLD_LINES;
    let open = s.autos().open_folds.contains(slot);
    let mut flow = col().key(format!("{slot}-text")).w_full().gap(2.0);
    for (n, line) in template.split('\n').enumerate() {
        let mut line_row = row().key(format!("{slot}-line-{n}")).w_full().flex_wrap().center_y().gap(4.0);
        // Words and chips are laid out as a wrapping row; punctuation that touches a chip stays with it (`{job}:` is one unit).
        let mut group: Vec<El> = Vec::new();
        let flush = |group: &mut Vec<El>, line_row: El| -> El {
            if group.is_empty() {
                return line_row;
            }
            line_row.child(row().gap(0.0).center_y().children(std::mem::take(group)))
        };
        for (is_field, piece) in pieces(line) {
            if is_field {
                group.push(row().px(6.0).h(20.0).radius(rundr_ui::tokens::radius::SMALL).center().fill(p.layer2).edge(p.border).child(text(piece).font(META).color(p.text)));
                continue;
            }
            let leading = piece.starts_with(char::is_whitespace);
            let trailing = piece.ends_with(char::is_whitespace);
            let tokens: Vec<&str> = piece.split_whitespace().collect();
            if tokens.is_empty() {
                line_row = flush(&mut group, line_row);
                continue;
            }
            for (i, word) in tokens.iter().enumerate() {
                if i > 0 || leading {
                    line_row = flush(&mut group, line_row);
                }
                group.push(text((*word).to_owned()).font(BODY).color(p.text));
            }
            if trailing {
                line_row = flush(&mut group, line_row);
            }
        }
        line_row = flush(&mut group, line_row);
        flow = flow.child(line_row);
    }
    if long && !open {
        flow = flow.max_h(FOLD_LINES as f32 * BODY.line_px()).clip_fade(0.0, 0.0, 0.0, 24.0);
    }
    let mut main = col().grow(1.0).shrink().min_w(0.0).pl(6.0).pt(2.0).pb(2.0).child(flow);
    if long {
        let key = slot.to_owned();
        let label = if open { "Show less" } else { "Read more" };
        main = main.child(
            row()
                .key("fold-toggle")
                .role("button")
                .reach()
                .label(label)
                .expanded(open)
                .self_start()
                .h(24.0)
                .mt(4.0)
                .gap(2.0)
                .center_y().radius(rundr_ui::tokens::radius::SMALL)
                .hover(p.hover)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    tx.instant();
                    if !s.autos_mut().open_folds.remove(&key) {
                        s.autos_mut().open_folds.insert(key.clone());
                    }
                })
                .child(text(label).font(BODY_MED).color(p.muted))
                .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if open { std::f32::consts::PI } else { 0.0 })),
        );
    }
    row().key(slot.to_owned()).w_full().items_start().gap(8.0).padding(8.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted)).child(main).child(copy_button(s, p, slot, template))
}

/// A small pill of words (a chip): `layer2`, 4 pt corners.
pub fn chip(p: &Pal, words: &str) -> El {
    row().px(6.0).h(18.0).radius(rundr_ui::tokens::radius::SMALL).center().fill(p.layer2).child(text(words.to_owned()).font(ROW_SUB).color(p.muted))
}
