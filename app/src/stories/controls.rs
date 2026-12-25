//! Stories: the controls that need the window's keymap for their tooltips (the rest are `rundr_ui::control_stories`).

use super::{Ctx, Story};
use rundr_ui::story::states;
use rune::El;
use rune_kit::{ControlSize, IconButton, IconButtonVariant};
use rune_theme_opencode::icons as ic;

pub const STORIES: &[Story] = &[
    Story::new("icon-buttons", "Controls", "IconButton: variants and sizes, each with a tooltip (hover one)", icon_buttons),
    Story::new("tooltip", "Controls", "Tooltips: a label, a label with its keycaps (hover a button)", tooltip),
];

fn icon_buttons(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let one = |icon: &'static rune::Icon, v: IconButtonVariant, size: ControlSize, label: &'static str| {
        let b = IconButton::new(icon).variant(v).control_size(size).label(label).build(k);
        rundr_settings::keys::tip_keys(&ctx.s.keys.map, b, label, Some("app.palette"))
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

fn tooltip(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let k = ctx.k;
    let with_keys = rundr_settings::keys::tip_keys(&ctx.s.keys.map, IconButton::new(&ic::MAGNIFYING_GLASS).variant(IconButtonVariant::Neutral).label("Search in files").build(k).key("story-tooltip-keys"), "Search in files", Some("files.search"));
    let plain = rundr_ui::widgets::tip(IconButton::new(&ic::SIDEBAR).variant(IconButtonVariant::Neutral).label("Toggle sidebar").build(k).key("story-tooltip-plain"), "Toggle sidebar");
    states(ctx, "story-tooltip", vec![("a label (hover it)", plain), ("a label and its keys (hover it)", with_keys)])
}
