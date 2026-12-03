//! What the window keeps beside the model of each Change view for the Walkthrough (`WalkViews::walk`): the diagram placed in the stage and its pan, the size of the stage and of the main column as the
//! last layout reported them, the narration's spans, the Read layout's page and the documents of the excerpts and of the player's code pane. All of it is derived from the model, or measured by the last
//! frame, and none of it is read by the model.

use crate::{diagram, excerpt, pan, play, read};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
pub struct View {
    /// The diagram placed in the stage, for the stage's size when it was last laid out (see `playback::PlaybackExt::placed`).
    pub placed: RefCell<Option<([i32; 2], Rc<diagram::Placed>)>>,
    /// Where the stage is scrolled over a diagram larger than it, and what moves it (see `pan`).
    pub pan: pan::Pan,
    /// The size of the diagram's stage as the last layout reported it.
    pub stage: [f32; 2],
    /// The size of the Walkthrough's main column, as the last layout reported it: what the page and the player are laid out in.
    pub main_h: f32,
    pub main_w: f32,
    /// How tall the stage has to be for the diagram, for a stage of a width in a column of a height (see `playback::PlaybackExt::need`).
    pub needed: RefCell<Option<([i32; 2], diagram::Need)>>,
    /// The word being spoken moved: the caption band is to be scrolled to it by the next poll (`playback::PlaybackActs::walk_follow`).
    pub follow: bool,
    /// The narration's spans for a step, word and appearance: built again only when one of them changes.
    pub spans: RefCell<Option<play::Spans>>,
    /// The Read layout of Walkthrough mode: the page's cursor, what is lit, what is unfolded and where the last frame drew it (see `read`).
    pub read: read::State,
    /// The excerpts of the Walkthrough's step on the page (see [`excerpt`]).
    pub ex: excerpt::Docs,
    /// The Play layout's code pane (see [`play`]).
    pub play: play::Pane,
}

impl View {
    /// What was worked out for the last walkthrough (the placed diagram, how tall its stage has to be, the narration's spans, the pan) is dropped.
    pub fn forget(&mut self) {
        self.placed.borrow_mut().take();
        self.needed.borrow_mut().take();
        self.spans.borrow_mut().take();
        self.pan.forget();
    }
}
