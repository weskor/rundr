//! The steps of a walkthrough as the Review draws them: the strip above the diff ("Step n of m", the step's title and look, the arrows), the steps
//! rail (a row per step, its check and its look) and the marks they share. Walkthrough mode's Read and Play layouts draw the same pieces.

use super::layout::{self, band, control, space};
use super::steps::Check;
use super::view::{BADGE_H, PANEL_ROW_PAD, RAIL_W, leaves_keys, step_key};
use super::{ChangeView, Mode};
use crate::settings::WalkLayout;
use crate::state::Rundr;
use crate::{icons, views};
use rune::{Color, Cursor, El, TextStyle, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::shell::SidebarHeader;
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;

/// Above the diff: the step the hunk under the cursor belongs to, or, with the cursor outside every step, the nearest one in muted words (a press goes to
/// it): the strip is never a blank band, and the diff does not jump as the cursor crosses hunks.
pub(super) fn step_strip(s: &Rundr, v: &ChangeView, k: &Kit, folded: bool) -> El {
    let (step, nearest) = v.strip_step().unwrap_or((0, false));
    strip(s, v, k, step, nearest, None, folded)
}

/// The most of the strip a step's look (its badge, its kind and its reason) takes: 480 pt, and never more than half of what the strip has
/// beside "Step n of m" and the layout control, so that the step's title keeps the other half and is not cut to an ellipsis by a long reason.
/// The reason is what gives way first (it is in the badge's tooltip and in the narration), then the kind word; the title is never cut below its
/// first word ([`TITLE_LEAST`]).
const STRIP_LOOK_W: f32 = 480.0;

/// What a title is given at least in the strip, in points: its first word.
const TITLE_LEAST: f32 = 96.0;

/// What the look's reason is given at least before it is dropped from the strip (the badge's tooltip has it whole).
const REASON_LEAST: f32 = 64.0;

/// What the strip's row has for the title and the look together: the card's width less the rail, the 14 pt sides, "Step n of m", the step arrows and the
/// layout control (Walkthrough mode) and the gaps between them.
fn strip_room(v: &ChangeView, layout: bool, folded: bool) -> f32 {
    let rail = if v.has_rail() && !folded { RAIL_W } else { 0.0 };
    let controls = if layout { 150.0 + 2.0 * control::LARGE + 2.0 * space::SM } else { 0.0 };
    (v.tree.card_w - rail - 2.0 * space::INSET - 78.0 - controls - 3.0 * space::SM).max(0.0)
}

/// The height of the strip's row (its rule not counted): it holds the Read | Play control, which is 28 pt tall, in a band of 36. The same in Review and in
/// Walkthrough mode, with a step or without one.
pub(super) const STRIP_LINE_H: f32 = band::SECOND;

/// The strip above Review's diff and the player's stage: "Step n of m" and the step's title (the same row, the same paddings). In Walkthrough mode
/// (`layout`: the layout the player is in) the previous and next step arrows follow the count, where Read has them too (see [`step_arrows`]), and the strip
/// ends with the Read | Play control. Where the Change card is too narrow for the rail, "Step n of m" is the button that opens the steps as a dropdown.
/// `nearest`: the cursor is outside every step and `step` is the nearest one, said in muted words that a press goes to.
pub(super) fn strip(s: &Rundr, v: &ChangeView, k: &Kit, step: usize, nearest: bool, layout: Option<WalkLayout>, rail_folded: bool) -> El {
    let c = &k.c;
    let mut line = row().key("step-line").w_full().h(STRIP_LINE_H).px(space::INSET).gap(space::SM).center_y();
    let folded = rail_folded && !v.steps().is_empty();
    if let Some(st) = v.steps().get(step) {
        let n = step;
        let title = st.title.clone();
        line = line.child(step_count(v, k, format!("Step {} of {}", n + 1, v.steps().len()), folded));
        if layout.is_some() {
            let closing = v.walk.closing;
            let first = v.walk.previous_live().is_none() && !closing;
            let last = closing || (v.walk.next_live().is_none() && v.rest().is_empty());
            line = line.children(step_arrows(s, k, ["walk-prev", "walk-next"], first, last));
        }
        if nearest {
            line = line.child(nearest_title(k, n, &title, st.is_outdated()));
        } else if st.is_outdated() {
            // Picked directly: shown, and said to be outdated beside its struck-through title.
            line = line.child(text(title.clone()).font(k.ty.ui_medium).color(c.text_faint).truncate().key("step-title").min_w(0.0).shrink().strike(0, title.len(), None));
            line = line.child(text("outdated").font(k.ty.text_xsmall).color(c.text_faint).single_line().key("step-outdated"));
            line = line.child(el().key("step-title-space").grow(1.0).min_w(0.0).a11y_hidden());
        } else {
            line = line.child(text(title).font(k.ty.ui_medium).color(c.text_base).truncate().key("step-title").min_w(TITLE_LEAST).grow(1.0));
        }
        // A step that asks for a close look says so next to its title, with why. The look has at most half of the strip, and gives way in order: the
        // reason first (the badge's tooltip has it whole), then the kind word, so the title keeps its half and never less than its first word.
        if let Some(reason) = v.look_of(n).filter(|_| !nearest) {
            let cap = if v.tree.card_w > 0.0 { STRIP_LOOK_W.min(strip_room(v, layout.is_some(), rail_folded) / 2.0) } else { STRIP_LOOK_W };
            let width = |words: &str, font: TextStyle| rune::text::measure(words, &[], font, None).0.ceil();
            let badge_w = width("Look closely", TextStyle { line_height: 11.0, ..k.ty.small_medium }) + 2.0 * space::XS + layout::icon::MARK + space::XS + space::HAIR;
            let kind = v.look_kind_of(n).filter(|kind| badge_w + space::SM + width(kind.label(), k.ty.text_xsmall_medium) <= cap);
            let used = badge_w + kind.map_or(0.0, |kind| space::SM + width(kind.label(), k.ty.text_xsmall_medium));
            let mut look = row().key("step-look").items_center().gap(space::SM).min_w(0.0).max_w(cap.max(badge_w)).shrink().help(reason.to_owned()).child(look_badge(k, reason));
            if let Some(kind) = kind {
                look = look.child(text(kind.label()).font(k.ty.text_xsmall_medium).color(c.text_base).single_line().key("step-look-kind"));
            }
            if cap - used - space::SM >= REASON_LEAST {
                look = look.child(text(reason.to_owned()).font(k.ty.text_xsmall).color(c.text_muted).truncate().min_w(0.0).shrink().key("step-look-reason"));
            }
            line = line.child(look);
        }
    }
    if let Some(layout) = layout {
        line = line.child(super::readview::layout_control(k, layout));
    }
    // Review, opened from the player: the way back is in the strip, at its end (`w` does the same, and the footer says so).
    if layout.is_none()
        && v.mode == Mode::Review
        && let Some(back) = v.back
    {
        let label = match back {
            super::Back::Step(n) => format!("Back to step {}", n + 1),
            super::Back::Rest => "Back to the rest".to_owned(),
        };
        let button = Button::new(label.clone()).variant(ButtonVariant::GhostMuted).control_size(ControlSize::Regular).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.mode", serde_json::json!({ "mode": "walkthrough" }), tx)).build(k).key("step-back");
        line = line.child(views::tip(leaves_keys(button), &label).help_keys(["w"]));
    }
    col().key("step-strip").w_full().child(line).child(el().key("rule").w_full().h(space::HAIR).fill(c.border_muted).a11y_hidden())
}

/// The title of the nearest step, in the strip of a cursor that is outside every step: `· title` in muted words after "Step n of m", and a press goes to that
/// step (the Walkthrough mode's own jump is not it: this is Review's, the cursor to the step's first line).
fn nearest_title(k: &Kit, n: usize, title: &str, outdated: bool) -> El {
    let c = &k.c;
    let words = text(format!("\u{b7} {title}")).font(k.ty.ui).color(c.text_muted).truncate().min_w(0.0).shrink().key("step-title");
    let words = if outdated { words.strike(2, title.len() + 2, None) } else { words };
    let said = format!("Go to step {}: {title}", n + 1);
    let press = row().key("step-nearest").grow(1.0).min_w(TITLE_LEAST).h(control::REGULAR).items_center().px(space::XS).radius(k.radius.md).cursor(Cursor::Pointer).role("button").label(said.clone()).help(said).child(words);
    k.interactive(leaves_keys(press)).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(n, tx))
}

/// The previous and next step arrows of Read and Play: the strip's two icon buttons right after "Step n of m", 28 pt, the same at the same place in both layouts
/// (`keys` are their element keys, which a script presses by). Their tooltips carry the live keys. A press does not take the keyboard.
pub(super) fn step_arrows(s: &Rundr, k: &Kit, keys: [&'static str; 2], first: bool, last: bool) -> [El; 2] {
    let arrow = |glyph: &'static rune::Icon, key: &'static str, label: &'static str, to: &'static str, off: bool| {
        let b = IconButton::new(glyph)
            .control_size(ControlSize::Large)
            .variant(IconButtonVariant::GhostMuted)
            .label(label)
            .disabled(off)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": to }), tx))
            .build(k)
            .key(key);
        views::tip_keys(&s.keymap, leaves_keys(b), label, Some(if to == "next" { "change.walk:next" } else { "change.walk:previous" }))
    };
    [arrow(&icons::STEP_BACK, keys[0], "Previous step", "previous", first), arrow(&icons::STEP_FORWARD, keys[1], "Next step", "next", last)]
}

/// "Step n of m" in the strip: plain words where the rail is beside the diff; where it is folded, the button that opens the steps as a dropdown
/// (`space s` in Review, `s` in Walkthrough mode, where `space` plays), which does not take the keyboard.
pub(super) fn step_count(v: &ChangeView, k: &Kit, label: String, folded: bool) -> El {
    let c = &k.c;
    let steps = v.steps().len();
    if !folded {
        // As wide as the widest count the walkthrough can have, so the step arrows after it stand at one x whatever step it is on (the digits are not all as wide).
        let room = count_room(steps, |words| rune::text::measure(words, &[], k.ty.text_xsmall_medium, None).0.ceil());
        return text(label).font(k.ty.text_xsmall_medium).color(c.text_muted).single_line().min_w(room).key("step-count");
    }
    let (muted, words, said) = (c.icon_muted, label.clone(), label.clone());
    let button = Button::new(label)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .expanded(v.rail.focus)
        .label_with(move |font, ink| {
            let font = TextStyle { weight: 560.0, ..font };
            let room = count_room(steps, |words| rune::text::measure(words, &[], font, None).0.ceil());
            row().key("source").gap(space::XS).center_y().child(text(words).font(font).color(ink).single_line().min_w(room).key("step-count")).child(icon(&ic::CHEVRON_DOWN, layout::icon::REGULAR).color(muted).key("step-chevron"))
        })
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| s.change_steps_dropdown())
        .build(k)
        .key("step-rail-button");
    let keys = ["space", "s"];
    let tip = views::tip(leaves_keys(button), &format!("Steps: {said}")).help_keys(keys);
    row().key("step-rail-trigger").shrink().child(tip)
}

/// The width of the widest "Step n of m" a walkthrough of `steps` steps can say (`width` measures words): the widest digit, as many times as the count has digits.
fn count_room(steps: usize, width: impl Fn(&str) -> f32) -> f32 {
    let digits = steps.max(1).to_string().len();
    (0..10).map(|d| d.to_string().repeat(digits)).map(|n| width(&format!("Step {n} of {n}"))).fold(0.0, f32::max)
}

/// The walkthrough's steps as a checklist, left of the diff.
pub(super) fn rail(v: &ChangeView, k: &Kit) -> El {
    rail_with(v, k, v.step_at_cursor())
}

/// The rail of steps with `current` selected. The same rows, the same checks, in Review and in the player.
pub(super) fn rail_with(v: &ChangeView, k: &Kit, current: Option<usize>) -> El {
    let c = &k.c;
    let rows: Vec<El> = (0..v.steps().len()).map(|n| step_row(v, k, n, current)).collect();
    // The kit's section (a header over its rows) as `SidebarSection` draws it, with two differences: the heading is on the card's glyph line (the kit's header
    // insets itself `space::SM`, and the list `space::SM` more, so it gives back what `space::INSET` leaves) and the rows have no gap between them: a step's row is its pitch.
    let heading = SidebarHeader::new("Steps").count(rows.len()).build(k).pl(PANEL_ROW_PAD);
    let list = col().key("steps").role("group").label("Steps").w_full().motion(k.motion.disclosure).child(heading).children(rows);
    let mut content = col().key("step-scroll-content").w_full().px(space::SM).py(space::SM).child(list);
    // Under the steps, the files that need no close reading, in the groups the walkthrough made of them.
    if let Some(rest) = super::restview::rail_section(v, k) {
        content = content.child(rest);
    }
    let scroll = crate::scrolls::area(crate::theme::pal(k.dark), "step-scroll", crate::scrolls::Cue::Body, col().w_full().min_h(0.0).grow(1.0), content);
    let body = col().key("step-rail").w(RAIL_W - space::HAIR).h_full().fill(c.layer_01).child(scroll);
    row().key("rail").w(RAIL_W).h_full().child(body).child(el().key("rule").w(space::HAIR).h_full().fill(c.border_muted).a11y_hidden())
}

/// A step's row at least as tall as the kit's two-line row, taller where its title wraps (to two lines at most, then cut): the kit's `SidebarRow`
/// cuts a title to one line, which hides most of what a step is called. Its look is the kit's: the number in the leading slot, the file as
/// the caption, the box in the 20 pt status slot, the pressed fill when selected.
const STEP_ROW_H: f32 = layout::row::TWO_LINE;

/// One step: its number, title and file, and its box. Selected is the step that owns the cursor's hunk, or, while the
/// rail has the keys, the one its own cursor is on.
fn step_row(v: &ChangeView, k: &Kit, n: usize, current: Option<usize>) -> El {
    let c = &k.c;
    let step = &v.steps()[n];
    let notes: usize = step.live_excerpts().map(|e| v.notes.count_in_lines(e.hunk_id, e.line_start, e.line_end)).sum();
    let counted = match notes {
        0 => String::new(),
        1 => "1 note".to_owned(),
        n => format!("{n} notes"),
    };
    let check = v.check_of(n);
    let focused = v.rail.focus && v.rail.cursor == n;
    let selected = if v.rail.focus { focused } else { current == Some(n) };
    let file = {
        let mut files: Vec<&str> = Vec::new();
        for e in step.excerpts() {
            if !files.contains(&e.path) {
                files.push(e.path);
            }
        }
        let first = files.first().map_or(step.path.as_str(), |p| p.rsplit('/').next().unwrap_or(p)).to_owned();
        if files.len() > 1 { format!("{first} +{}", files.len() - 1) } else { first }
    };
    let number = text((n + 1).to_string()).font(k.ty.small_medium).color(c.text_faint).key("number");
    let outdated = check == Check::Outdated;
    let state = match check {
        Check::Done => "done",
        Check::Open => "not done yet",
        Check::Context => "context only",
        Check::Outdated => "outdated",
    };
    // An outdated step says so where the file would go and has its title struck through: nothing of it is in this change.
    let subtitle = if outdated { format!("{file} \u{b7} outdated") } else if notes == 0 { file.clone() } else { format!("{file} \u{b7} {counted}") };
    let ink = if outdated { c.text_faint } else if selected { c.text_base } else { c.text_muted };
    let mut title = text(step.title.clone()).key("label").font(TextStyle { weight: 500.0, ..k.ty.ui_compact }).color(ink).max_lines(2).w_full().a11y_hidden();
    if outdated {
        title = title.strike(0, step.title.len(), None);
    }
    let subtitle = text(subtitle).key("subtitle").font(k.ty.caption()).color(c.text_faint).truncate().min_w(0.0).shrink().a11y_hidden();
    // The file (and the notes) first, then, for a step that asks for a close look, its badge (the tooltip is the reason).
    let mut under = row().key("under").w_full().items_center().gap(space::SM).child(subtitle);
    if let Some(reason) = v.look_of(n) {
        under = under.child(look_badge(k, reason));
    }
    let lines = col().key("lines").grow(1.0).shrink().min_w(0.0).child(title).child(under);
    let lead = row().key("avatar").size(control::BOX, control::BOX).center().child(number).a11y_hidden();
    let status = row().key("status").size(control::SMALL, control::SMALL).center().child(row().key("status-mark").size(control::SMALL, control::SMALL).center().child(step_mark(k, check, v.unread_of(n))));
    let mut r = row()
        .label(format!(
            "Step {}: {}, {file}, {state}{}{}",
            n + 1,
            step.title,
            if notes == 0 { String::new() } else { format!(", {counted}") },
            v.look_of(n).map_or_else(String::new, |reason| format!(", look closely: {reason}"))
        ))
        .w_full()
        .min_h(STEP_ROW_H)
        .px(PANEL_ROW_PAD)
        .py(space::XS)
        .gap(space::SM)
        .center_y()
        .radius(k.radius.md)
        .motion(k.motion.control)
        .hover_group()
        .focusable(false)
        .focus_selected(selected)
        .preserve_focus_on_press(true);
    r = k.interactive(r);
    if selected {
        r = r.fill(c.pressed);
    }
    let r = r
        .child(lead)
        .child(lines)
        .child(status)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(n, tx))
        .role("listitem")
        .key(step_key(n))
        .help(step.path.clone());
    if focused { r.child(el().key("rail-cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(c.border_focus).a11y_hidden()) } else { r }
}

/// A step's box: a check when it is read, a dash (with its tooltip) when its excerpt has nothing to see, else empty with a tooltip that says what
/// is left (`unread` changed lines of its excerpt, where its hunk is in the diff).
pub(super) fn step_mark(k: &Kit, check: Check, unread: Option<usize>) -> El {
    let c = &k.c;
    let base = el().size(control::BOX, control::BOX).radius(k.radius.sm).center();
    match check {
        Check::Done => base.key("done").fill(c.success.bg).line(c.success.border).child(icon(k.glyph.check_small, layout::icon::SMALL).color(c.success.icon)),
        Check::Open => {
            let why = match unread {
                Some(1) => "1 line not seen yet".to_owned(),
                Some(n) if n > 1 => format!("{n} lines not seen yet"),
                _ => "Not done yet".to_owned(),
            };
            base.key("open").line(c.border_base).help(why)
        }
        Check::Context => base.key("context").line(c.border_muted).help("context only").child(icon(k.glyph.dash, layout::icon::SMALL).color(c.icon_faint)),
        Check::Outdated => base.key("outdated").line(c.border_muted).help("Outdated: no excerpt of this step is in this change").child(icon(k.glyph.dash, layout::icon::SMALL).color(c.icon_faint)),
    }
}

/// A step's title in the steps' dropdown: one line cut with an ellipsis, struck through when the step is outdated.
pub(super) fn step_title(k: &Kit, title: &str, ink: Color, weight: f32, outdated: bool) -> El {
    let t = text(title.to_owned()).font(TextStyle { weight, ..k.ty.ui }).color(ink).truncate().min_w(0.0).shrink().grow(1.0);
    if outdated { t.strike(0, title.len(), None) } else { t }
}

/// "Look closely": the badge of a step that needs a reviewer's judgement (a behaviour change, a trade-off, a risk, a contract others rely on). The
/// kit's `Badge` geometry (16 pt high, 4 pt padding, radius 2, `small_medium` at 11 pt line height, 0.5 pt outline) in neutral tokens (the second
/// layer, the base border, the base text and icon: warning yellow is for caveat marks and "Updated" only), with the eye glyph (`ic::EYE`, 12 pt)
/// before the words. Its tooltip is the reason.
pub(super) fn look_badge(k: &Kit, reason: &str) -> El {
    let c = &k.c;
    row()
        .key("look")
        .role("status")
        .label(format!("Look closely: {reason}"))
        .help(reason.to_owned())
        .h(BADGE_H)
        .px(space::XS)
        .gap(space::XS)
        .center()
        .radius(k.radius.xs)
        .fill(c.layer_02).edge(c.border_base)
        .child(icon(&ic::EYE, layout::icon::MARK).color(c.icon_base).key("look-icon").a11y_hidden())
        .child(text("Look closely").font(TextStyle { line_height: 11.0, ..k.ty.small_medium }).color(c.text_base).single_line().key("look-words").a11y_hidden())
}
