//! Stories: marks of state that need the window: the loading state of the Changes view and the theme card. The rest of the status marks are `rundr_ui::stories`.

use super::{Ctx, Story};
use rune::{El, col, row};

pub const STORIES: &[Story] = &[
    Story::new("loading-state", "Status", "A loading state: the ring and what it waits for", loading),
    Story::new("theme-card", "Status", "A theme card: the picture in the theme\u{2019}s own ground, its name, an outline on the chosen one", theme_card),
];

fn loading(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    col().key("story-loading").w(420.0).h(220.0).child(crate::change::frame::loading(ctx.p))
}

fn theme_card(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    // The picker's own cards (`theme-<id>`): the Settings page's grid, from the page's state.
    let mut grid = row().key("story-theme-cards").gap(12.0).flex_wrap().w(760.0);
    for (i, t) in rundr_feature_settings::themes::matching("").into_iter().take(6).enumerate() {
        grid = grid.child(rundr_feature_settings::themes::card::<crate::state::Rundr>(ctx.k, t, i == 0, ctx.dark));
    }
    grid
}
