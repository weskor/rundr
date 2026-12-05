//! Stories: the controls (`rune-kit`'s, as the window sets them in the theme's tokens) and the small things that stand beside them.

use super::{Ctx, Story};
use rundr_ui::story::states;
use rundr_ui::widgets::{KeySize, KeyTone, key_hint};
use crate::state::Rundr;
use opencode_ui::popover;
use rune::{El, TextEdit, col, el, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, SegmentedControl, Switch, TextArea, TextInput};
use rune_theme_opencode::icons as ic;

pub const STORIES: &[Story] = &[
    Story::new("buttons", "Controls", "Button: every variant the window uses, at its sizes", buttons),
    Story::new("button-states", "Controls", "Button: with an icon, disabled, loading, the one filled button of a screen", button_states),
    Story::new("icon-buttons", "Controls", "IconButton: variants and sizes, each with a tooltip (hover one)", icon_buttons),
    Story::new("text-input", "Controls", "TextInput: empty, typed, invalid; and the search field of the lists", text_input),
    Story::new("text-area", "Controls", "TextArea: the walkthrough instructions field", text_area),
    Story::new("switch", "Controls", "Switch: on, off, disabled", switch),
    Story::new("segmented-control", "Controls", "SegmentedControl: two and three segments, with icons", segmented),
    Story::new("keybind", "Controls", "Keycaps: a chord, a key and a sequence, on a row, the lit row and a quiet one, at both sizes", keybind),
    Story::new("tooltip", "Controls", "Tooltips: a label, a label with its keycaps (hover a button)", tooltip),
    Story::new("focus-ring", "Controls", "The focus ring: 2 pt of border-focus, 2 out (press Tab)", focus_ring),
    Story::new("chips", "Controls", "Badges and chips: counts, a mark, a notice", chips),
    Story::new("code-weights", "Controls", "The mono weights the app sets (400 to 700) in OpenMono and IBM Plex Mono: which cut each lands on", rundr_ui::fonts::weights),
    Story::new("scroller", "Controls", "The scroller: a box that overflows (the 8 pt gutter, the pill, the fading edge) and one that fits (none of them)", scroller),
];

fn buttons(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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

fn button_states(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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

fn icon_buttons(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let one = |icon: &'static rune::Icon, v: IconButtonVariant, size: ControlSize, label: &'static str| {
        let b = IconButton::new(icon).variant(v).control_size(size).label(label).build(k);
        rundr_settings::keys::tip_keys(&ctx.s.keymap, b, label, Some("app.palette"))
    };
    states(
        ctx,
        "story-icon-buttons",
        vec![
            ("neutral", one(&ic::SETTINGS_GEAR, IconButtonVariant::Neutral, ControlSize::Regular, "Settings")),
            ("ghost", one(&ic::SETTINGS_GEAR, IconButtonVariant::Ghost, ControlSize::Regular, "Settings")),
            ("ghost muted", one(&ic::XMARK_SMALL, IconButtonVariant::GhostMuted, ControlSize::Regular, "Close pane")),
            ("small", one(&ic::EXPAND, IconButtonVariant::GhostMuted, ControlSize::Small, "Zoom pane")),
            ("large", one(&ic::MAGNIFYING_GLASS, IconButtonVariant::Ghost, ControlSize::Large, "Search")),
            ("contrast", one(&ic::PLUS, IconButtonVariant::Contrast, ControlSize::Regular, "New tab")),
        ],
    )
}

fn text_input(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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
            ("a list's search row", el().w(320.0).radius(rundr_ui::tokens::radius::POPOVER).fill(ctx.p.layer1).child(list_search)),
        ],
    )
}

fn text_area(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let edit = TextEdit::new("Stress what changes behaviour first.\nName the risky files before the renames.");
    states(ctx, "story-text-area", vec![("the walkthrough instructions field", TextArea::new(&edit).label("Instructions").placeholder("Your own text for how walkthroughs are written").width(Some(420.0)).build(k))])
}

fn switch(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let s = |on: bool, label: &'static str| rundr_ui::switch::build(k, Switch::new(on).label(label).hide_label().on_toggle(|_: &mut Rundr| {}));
    states(ctx, "story-switch", vec![("on", s(true, "On")), ("off", s(false, "Off")), ("disabled", s(true, "Disabled").disabled(true))])
}

fn segmented(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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

fn keybind(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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

fn tooltip(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let with_keys = rundr_settings::keys::tip_keys(&ctx.s.keymap, IconButton::new(&ic::MAGNIFYING_GLASS).variant(IconButtonVariant::Neutral).label("Search in files").build(k).key("story-tooltip-keys"), "Search in files", Some("files.search"));
    let plain = rundr_ui::widgets::tip(IconButton::new(&ic::SIDEBAR).variant(IconButtonVariant::Neutral).label("Toggle sidebar").build(k).key("story-tooltip-plain"), "Toggle sidebar");
    states(ctx, "story-tooltip", vec![("a label (hover it)", plain), ("a label and its keys (hover it)", with_keys)])
}

fn focus_ring(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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

fn chips(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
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
            ("a status tile", el().key("story-chip-dot").size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).fill(p.success)),
        ],
    )
}

/// The window's scroller (`scrolls::area`) in a box that overflows, which holds a gutter and shows the pill and the cut edge's fade (scroll it, or hover it), and in one whose content fits,
/// which keeps the whole width and has nothing to show.
fn scroller(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let (k, p) = (ctx.k, ctx.p);
    let rows = |n: usize| col().w_full().padding(8.0).gap(4.0).children((1..=n).map(|i| text(format!("Row {i}")).font(k.ty.ui).color(k.c.text_base).h(24.0).px(8.0)));
    let boxed = |key: &'static str, n: usize| {
        let viewport = col().w(280.0).h(200.0).radius(k.radius.md).fill(k.c.layer_01).edge(p.border_muted);
        rundr_ui::scrolls::area(p, key, rundr_ui::scrolls::Cue::Body, viewport, rows(n))
    };
    states(ctx, "story-scroller", vec![("overflows: gutter, pill, cut edge", boxed("story-scroller-long", 40)), ("fits: no gutter, no pill", boxed("story-scroller-fits", 3))])
}
