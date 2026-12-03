//! What the Overview keeps per view: the row the cursor is on, the section the keys went to, the checks the person opened, a jump that waits for the page to be drawn, and where the last frame drew it.

use rune::Live;
use std::cell::Cell;
use std::rc::Rc;

pub const SCROLL: &str = "overview-scroll";
/// How far `j` and `k` scroll the page when no row has the cursor.
pub const STEP: f32 = 48.0;

/// The page's sections, in the order it draws them (and `]c` visits them): the request's checks first (collapsed to their summary while all of them
/// passed), then what people said, then the description and the commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Checks,
    /// The request's existing review threads (see `discuss`): only on a page whose request has some.
    Discussion,
    Description,
    Commits,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Checks, Section::Discussion, Section::Description, Section::Commits];

    pub fn parse(name: &str) -> Option<Section> {
        match name {
            "description" => Some(Section::Description),
            "discussion" => Some(Section::Discussion),
            "checks" => Some(Section::Checks),
            "commits" => Some(Section::Commits),
            _ => None,
        }
    }

    /// Where the section is in the page's order (and in `Frame::tops`).
    pub fn index(self) -> usize {
        Section::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// A row that acts: a thread of the discussion (by its place in the order the page lists them), a check (by its place in the order the page lists
/// them) or a commit (by its place in the list, newest first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Thread(usize),
    Check(usize),
    Commit(usize),
}

/// Where the last frame drew the page: its scroll, its viewport and each section, which `]c` and `[c` jump by.
#[derive(Clone)]
pub struct Frame {
    /// The scroll offset, its end and the viewport's height, as the scroll viewport last reported them.
    pub scroll: Rc<Cell<[f32; 3]>>,
    pub view: Live<[f32; 4]>,
    pub tops: [Live<[f32; 4]>; 4],
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { scroll: Rc::new(Cell::new([0.0; 3])), view: Live::new([0.0; 4]), tops: [Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4])] }
    }
}

impl Frame {
    /// Where the section starts in the page's own coordinates, once it has been drawn.
    pub fn top_of(&self, section: Section) -> Option<f32> {
        let (view, at) = (self.view.get(), self.tops[section.index()].get());
        (at[2] > 0.0 && view[2] > 0.0).then(|| at[1] - view[1] + self.scroll.get()[0])
    }
}

/// What a view keeps of its Overview.
#[derive(Default)]
pub struct State {
    /// The row `Enter` acts on: put there by `]c` and `[c` (and moved by `j` and `k` from there); none while the keys scroll the page.
    pub cursor: Option<Item>,
    /// The section the keys last went to; none while the page is above its first section.
    pub section: Option<Section>,
    /// Whether the person opened the checks of a request whose checks all passed (they are collapsed to their summary until then).
    pub checks_open: bool,
    /// A jump asked for before the page was drawn (by `change.overview`): made once it has been laid out.
    pub pending: Option<Section>,
    /// Where the pending jump's section was, and how far the page could scroll, at the last poll.
    pub settled: Option<(Section, f32, f32)>,
    pub frame: Frame,
}

