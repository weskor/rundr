//! The playground's stories of the controls (`rune-kit`'s, as the window sets them in the theme's tokens) and the small things that stand beside them: buttons, fields, the switch, the segmented control, keycaps, the
//! focus ring, chips and the scroller. They are drawn by the real pieces with the real tokens; the window lists them after the pieces of [`crate::stories`] (`app/src/stories/ORDER`). The two that need the window's keymap
//! (icon buttons with their tooltips, the tooltip) are the window's own.

use crate::story::{Ctx, Registry, Story, states};
use crate::widgets::{KeySize, KeyTone, key_hint};
use opencode_ui::popover;
use rune::{El, TextEdit, col, el, row, text};
use crate::tokens::border::Borders as _;
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, SegmentedControl, Switch, TextArea, TextInput};
use rune_theme_opencode::icons as ic;

/// Lists these stories.
pub fn register<H: 'static>(r: &mut Registry<H>) {
    for story in [
        Story::new("buttons", "Controls", "Button: every variant the window uses, at its sizes", buttons::<H>),
        Story::new("button-states", "Controls", "Button: with an icon, disabled, loading, the one filled button of a screen", button_states::<H>),
        Story::new("text-input", "Controls", "TextInput: empty, typed, invalid; and the search field of the lists", text_input::<H>),
        Story::new("text-area", "Controls", "TextArea: the walkthrough instructions field", text_area::<H>),
        Story::new("switch", "Controls", "Switch: on, off, disabled", switch::<H>),
        Story::new("segmented-control", "Controls", "SegmentedControl: two and three segments, with icons", segmented::<H>),
        Story::new("keybind", "Controls", "Keycaps: a chord, a key and a sequence, on a row, the lit row and a quiet one, at both sizes", keybind::<H>),
        Story::new("focus-ring", "Controls", "The focus ring: 2 pt of border-focus, 2 out (press Tab)", focus_ring::<H>),
        Story::new("roving", "Controls", "roving: a list, a row of controls and a grid, each one Tab stop with the arrows inside (press Tab, then the arrows)", roving::<H>),
        Story::new("chips", "Controls", "Badges and chips: counts, a mark, a notice", chips::<H>),
        Story::new("code-weights", "Controls", "The mono weights the app sets (400 to 700) in OpenMono and IBM Plex Mono: which cut each lands on", crate::fonts::weights::<H>),
        Story::new("scroller", "Controls", "The scroller: a box that overflows (the 8 pt gutter, the pill, the fading edge) and one that fits (none of them)", scroller::<H>),
    ] {
        r.story(story);
    }
}

fn buttons<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let variants = [("Contrast", ButtonVariant::Contrast), ("Neutral", ButtonVariant::Neutral), ("Outline", ButtonVariant::Outline), ("Ghost", ButtonVariant::Ghost), ("Ghost muted", ButtonVariant::GhostMuted), ("Danger", ButtonVariant::Danger)];
    let sizes = [("Small", ControlSize::Small), ("Regular", ControlSize::Regular), ("Large", ControlSize::Large)];
    let mut rows = col().key("story-buttons").gap(18.0);
    for (size_name, size) in sizes {
        let mut r = row().key(format!("story-buttons-{size_name}")).gap(12.0).center_y();
        for (name, v) in variants {
            r = r.child(Button::new(name).variant(v).control_size(size).build(k));
        }
        rows = rows.child(r);
    }
    rows
}

fn button_states<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    states(
        ctx,
        "story-button-states",
        vec![
            ("with an icon", Button::new("Open files").icon(&ic::FILETREE).variant(ButtonVariant::Neutral).build(k)),
            ("disabled", Button::new("Send review").variant(ButtonVariant::Neutral).build(k).disabled(true)),
            ("loading", Button::new("Generating").variant(ButtonVariant::Loading).build(k)),
            ("the one filled button", Button::new("Create worktree").variant(ButtonVariant::Contrast).build(k)),
            ("destructive, named", Button::new("Close space").variant(ButtonVariant::Danger).build(k)),
        ],
    )
}

fn text_input<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let empty = TextEdit::new("");
    let typed = TextEdit::new("feature/files-search");
    let bad = TextEdit::new("not a branch name");
    let search = TextEdit::new("needle");
    let field = |edit: &TextEdit, placeholder: &str, label: &str, invalid: bool| TextInput::new(edit).placeholder(placeholder).label(label.to_owned()).width(Some(280.0)).invalid(invalid).build(k);
    let list_search = popover::search_row(ctx.p, "story-search-row", popover::search_field(ctx.p, "story-search", &search, "Search\u{2026}"), Vec::new());
    states(
        ctx,
        "story-text-input",
        vec![
            ("empty", field(&empty, "Branch name", "Branch name", false)),
            ("typed", field(&typed, "Branch name", "Branch name", false)),
            ("invalid", field(&bad, "Branch name", "Branch name", true)),
            ("a list's search row", el().w(320.0).radius(crate::tokens::radius::POPOVER).fill(ctx.p.layer1).child(list_search)),
        ],
    )
}

fn text_area<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let edit = TextEdit::new("Stress what changes behaviour first.\nName the risky files before the renames.");
    states(ctx, "story-text-area", vec![("the walkthrough instructions field", TextArea::new(&edit).label("Instructions").placeholder("Your own text for how walkthroughs are written").width(Some(420.0)).build(k))])
}

fn switch<H: 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let s = |on: bool, label: &'static str| crate::switch::build(k, Switch::new(on).label(label).hide_label().on_toggle(|_: &mut H| {}));
    states(ctx, "story-switch", vec![("on", s(true, "On")), ("off", s(false, "Off")), ("disabled", s(true, "Disabled").disabled(true))])
}

fn segmented<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    states(
        ctx,
        "story-segmented",
        vec![
            ("two", SegmentedControl::new(&["Source", "Preview"], Some(0)).label("View").build(k)),
            ("three", SegmentedControl::new(&["System", "Light", "Dark"], Some(2)).label("Appearance").build(k)),
            ("nothing chosen", SegmentedControl::new(&["Auto", "On", "Off"], None).label("Smoothing").build(k)),
            ("with icons", SegmentedControl::new(&["Unified", "Split"], Some(1)).icons(&[Some(&ic::LAYOUT_BOTTOM), Some(&ic::LAYOUT_RIGHT)]).label("Layout").build(k)),
        ],
    )
}

fn keybind<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    states(
        ctx,
        "story-keybind",
        vec![
            ("a chord", key_hint(p, "Ctrl+Shift+P", KeySize::Md, KeyTone::Row)),
            ("a key", key_hint(p, "?", KeySize::Md, KeyTone::Row)),
            ("a sequence", key_hint(p, "space f", KeySize::Md, KeyTone::Row)),
            ("the rewind chord", key_hint(p, "Ctrl+Alt+Shift+R", KeySize::Md, KeyTone::Row)),
            ("on the lit row", key_hint(p, "Ctrl+Enter", KeySize::Md, KeyTone::Selected)),
            ("quiet", key_hint(p, "Esc", KeySize::Md, KeyTone::Quiet)),
            ("small, in a tooltip", key_hint(p, "Ctrl+Shift+P", KeySize::Sm, KeyTone::Row)),
        ],
    )
}

fn focus_ring<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    states(
        ctx,
        "story-focus-ring",
        vec![
            ("a button", Button::new("Neutral").variant(ButtonVariant::Neutral).build(k).autofocus()),
            ("an icon button", IconButton::new(&ic::SETTINGS_GEAR).variant(IconButtonVariant::Ghost).label("Settings").build(k)),
            ("a field", TextInput::new(&TextEdit::new("focus")).label("Field").width(Some(200.0)).build(k)),
        ],
    )
}

fn chips<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, p) = (ctx.k, ctx.p);
    let count = |label: &str| popover::badge(p, label);
    let notice = |label: &str| {
        row().gap(6.0).center_y().h(24.0).px(8.0).radius(k.radius.md).fill(k.c.layer_02).edge(p.border_muted).child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted))
    };
    let added = row().gap(6.0).child(text("+68").font(k.ty.small).color(p.diff_add)).child(text("\u{2212}6").font(k.ty.small).color(p.diff_del));
    states(
        ctx,
        "story-chips",
        vec![
            ("a badge", count("Latest")),
            ("a count", count("12")),
            ("a notice chip", notice("Changed on disk")),
            ("lines added and removed", added),
            ("a status tile", el().key("story-chip-dot").size(8.0, 8.0).radius(crate::tokens::radius::round(8.0)).fill(p.success)),
        ],
    )
}

/// The window's scroller (`scrolls::area`) in a box that overflows, which holds a gutter and shows the pill and the cut edge's fade (scroll it, or hover it), and in one whose content fits,
/// which keeps the whole width and has nothing to show.
fn scroller<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (k, p) = (ctx.k, ctx.p);
    let rows = |n: usize| col().w_full().padding(8.0).gap(4.0).children((1..=n).map(|i| text(format!("Row {i}")).font(k.ty.ui).color(k.c.text_base).h(24.0).px(8.0)));
    let boxed = |key: &'static str, n: usize| {
        let viewport = col().w(280.0).h(200.0).radius(k.radius.md).fill(k.c.layer_01).edge(p.border_muted);
        crate::scrolls::area(p, key, crate::scrolls::Cue::Body, viewport, rows(n))
    };
    states(ctx, "story-scroller", vec![("overflows: gutter, pill, cut edge", boxed("story-scroller-long", 40)), ("fits: no gutter, no pill", boxed("story-scroller-fits", 3))])
}

/// The three shapes of a roving group (`crate::roving`): a list of rows, a row of icon buttons and a grid of buttons. Tab enters each once, on its selected member; the arrows move inside.
fn roving<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let rows = (0..4).map(|i| crate::rows::Row::new(format!("story-roving-row-{i}"), ["Spaces", "Agents", "Footer", "Board"][i]).selected(i == 1).build(k).label(["Spaces", "Agents", "Footer", "Board"][i].to_owned()));
    let list = crate::roving::list(col().w(220.0).children(rows), "A list");
    let tools = [&ic::SETTINGS_GEAR, &ic::PLUS, &ic::EXPAND].into_iter().enumerate().map(|(i, g)| IconButton::new(g).variant(IconButtonVariant::GhostMuted).label(["Settings", "New", "Zoom"][i]).build(k).key(format!("story-roving-tool-{i}")));
    let toolbar = crate::roving::toolbar(row().gap(4.0).children(tools), "A toolbar");
    let cells = (0..4).map(|i| Button::new(["One", "Two", "Three", "Four"][i]).variant(ButtonVariant::Neutral).build(k).key(format!("story-roving-cell-{i}")));
    let grid = crate::roving::grid(row().gap(8.0).flex_wrap().w(220.0).children(cells), "A grid");
    states(ctx, "story-roving", vec![("a list: ↑ ↓ Home End", list), ("a row of controls: ← →", toolbar), ("a grid", grid)])
}
