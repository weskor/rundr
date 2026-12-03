//! What the features that draw the Changes view (Review, the Walkthrough, the Overview) share of the window: the Change views it holds and which is in front, where a space is, the
//! `ui.json` entry of a view, and the two verbs every mode of the view has (show a mode, remember where the person is). One trait for it, here, so no feature declares its own copy;
//! what is only a fact comes as a plain value ([`Around`]) instead of a method each.

use crate::{Change, ChangeUi, Mode, Views};
use rune::Tx;

/// Where a space is, as the Change view needs to know it: not at all, on this computer (its repository is read here) or on another machine (it is not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Gone,
    Here,
    Remote,
}

/// What the window says of itself that the view's code reads, as one value: cheap to make, read as often as it is wanted.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    /// This run is a headless scene (`--scene`): nothing starts a git, a model or a thread that a scene would not wait for.
    pub scene: bool,
    /// The window is the one the person is at (a scene's is not).
    pub active: bool,
    /// The space the sidebar has selected.
    pub selected: Option<&'a str>,
    /// How much of the window the sidebar takes, in points.
    pub sidebar_taken: f32,
    /// The width `ui.json` keeps for the file tree.
    pub tree_width: f32,
    /// What `ui.json` keeps of the Play divider (the share of the code pane), if the person moved it.
    pub walk_split: Option<f32>,
}

/// The Change views of the window and what goes with them.
pub trait ChangeHost: Sized + 'static {
    /// What the window keeps beside the model of each view (one piece for each feature).
    type Views: Views;

    /// The Change view of `space` (only for a space on this computer, made when its Changes view is opened).
    fn view(&self, space: &str) -> Option<&Change<Self::Views>>;
    fn view_mut(&mut self, space: &str) -> Option<&mut Change<Self::Views>>;
    /// Every Change view, by space.
    fn views(&self) -> impl Iterator<Item = (&String, &Change<Self::Views>)>;
    fn views_mut(&mut self) -> impl Iterator<Item = (&String, &mut Change<Self::Views>)>;
    /// The space whose Change view is in front.
    fn change_front(&self) -> Option<&str>;
    /// Where `space` is.
    fn place(&self, space: &str) -> Place;
    /// What the window says of itself.
    fn around(&self) -> Around<'_>;
    /// What `ui.json` keeps of a space's view (whether it is open, the tree's state, the mode it restores to, the cursor).
    fn change_ui(&self, space: &str) -> Option<&ChangeUi>;
    fn change_ui_mut(&mut self, space: &str) -> &mut ChangeUi;
    /// The front view goes to `mode`.
    fn change_mode(&mut self, mode: Mode, tx: &mut Tx);
    /// The front view's cursor and mode are written into `ui.json`, to be saved a moment later.
    fn change_remember(&mut self, tx: &mut Tx);
}
