//! The scenes of the tip card (`tools-tip*`) and its story: the window with a card in the toast stack.

use crate::{Tip, TipsHost, force};
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Ctx;
use rune::{El, el, text};

/// A scene's window and the tip that is forced over it.
pub trait Scene: TipsHost + SceneHost {}

impl<T: TipsHost + SceneHost> Scene for T {}

/// The window with a tip card in the toast stack.
pub fn tip<H: Scene>(s: &mut H) {
    s.scene_from("split");
    force(s, Tip::SearchFiles);
}

/// The tip that has no button of its own.
pub fn tip_plain<H: Scene>(s: &mut H) {
    s.scene_from("split");
    force(s, Tip::SpaceMenu);
}

/// A tip card over a window whose agents list overflows (its scroller holds the 8 pt strip): what the narrow drawer's idle checks open and close again.
pub fn tip_long<H: Scene>(s: &mut H) {
    s.scene_from("agents-long");
    force(s, Tip::SearchFiles);
}

/// The story starts from the forced card.
pub fn show_tip<H: TipsHost>(s: &mut H) {
    force(s, Tip::SearchFiles);
}

pub fn tip_card<H>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    el().key("story-tip").size(360.0, 28.0).child(text("Tips come as a toast, at most one a day").font(opencode_ui::style::UI).color(ctx.p.muted))
}
