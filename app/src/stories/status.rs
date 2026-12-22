//! Stories: marks of state that need the window: the loading state of the Changes view and the theme card. The rest of the status marks are `rundr_ui::stories`.

use super::{Ctx, Story};
use rune::{El, col};

pub const STORIES: &[Story] = &[
    Story::new("loading-state", "Status", "A loading state: the ring and what it waits for", loading),
];

fn loading(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    col().key("story-loading").w(420.0).h(220.0).child(crate::change::frame::loading(ctx.p))
}
