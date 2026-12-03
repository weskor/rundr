//! What the window keeps beside the model of each Change view (`rundr_change::Change::views`): the code view's documents, the frames the Overview and the Read layout measured (with rune's `Live`), the
//! diagram placed in the stage and its pan, the narration's spans, the zoom of the diagrams in prose. All of it is derived from the model, or measured by the last frame, and none of it is read by the
//! model but through [`rundr_change::Views`].

use super::{codeview, diagram, pan, play, read};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
pub struct Views {
    /// The diagram placed in the stage, for the stage's size when it was last laid out (see `playback::ChangeView::placed`).
    pub placed: RefCell<Option<([i32; 2], Rc<diagram::Placed>)>>,
    /// Where the stage is scrolled over a diagram larger than it, and what moves it (see `pan`).
    pub pan: pan::Pan,
    /// The size of the diagram's stage as the last layout reported it.
    pub stage: [f32; 2],
    /// The size of the Walkthrough's main column, as the last layout reported it: what the page and the player are laid out in.
    pub main_h: f32,
    pub main_w: f32,
    /// How tall the stage has to be for the diagram, for a stage of a width in a column of a height (see `playback::ChangeView::need`).
    pub needed: RefCell<Option<([i32; 2], diagram::Need)>>,
    /// The word being spoken moved: the caption band is to be scrolled to it by the next poll (`playback::Rundr::walk_follow`).
    pub follow: bool,
    /// The narration's spans for a step, word and appearance: built again only when one of them changes.
    pub spans: RefCell<Option<play::Spans>>,
    /// The Overview page: the row with the cursor, the section the keys went to and where the last frame drew the page (see [`overview`]).
    pub overview: rundr_feature_overview::State,
    /// The Read layout of Walkthrough mode: the page's cursor, what is lit, what is unfolded and where the last frame drew it (see `read`).
    pub read: read::State,
    /// The zoom of each diagram drawn from a fence of a step's narration or the description (see `mermaid_view`).
    pub mermaid: rundr_ui::mermaid_view::Panes,
    /// The Changes view's state: the code view's own copy of the diff and what it is brought up to date with.
    pub code: codeview::State,
}

impl rundr_change::Views for Views {
    fn wpm(&self) -> f64 {
        super::seams::wpm()
    }

    /// What was worked out for the last walkthrough (the placed diagram, how tall its stage has to be, the narration's spans, the pan) is dropped.
    fn forget_walkthrough(&mut self) {
        self.placed.borrow_mut().take();
        self.needed.borrow_mut().take();
        self.spans.borrow_mut().take();
        self.pan.forget();
    }
}
