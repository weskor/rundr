//! What the Overview keeps per view: the row the cursor is on, the section the keys went to, the checks and the resolved threads the person opened, a jump that waits for the page to be drawn, and where the last frame drew it.

use rune::Live;
use std::cell::Cell;
use std::rc::Rc;

pub const SCROLL: &str = "overview-scroll";
/// How far `j` and `k` scroll the page when no row has the cursor.
pub const STEP: f32 = 48.0;

/// The page's sections, in the order the cursor visits them (and `]c`): the request's checks first (in the right rail where the page is wide, else under the head;
/// only the ones that are not passing, until the person asks for all), then what people said, then the description and the commits.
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
    /// Whether the last frame put the checks in the right rail: the rail is beside the page's top whatever the scroll, so that is where `]c` takes the person to them.
    pub in_rail: Rc<Cell<bool>>,
}

impl Default for Frame {
    fn default() -> Frame {
        Frame {
            scroll: Rc::new(Cell::new([0.0; 3])),
            view: Live::new([0.0; 4]),
            tops: [Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4])],
            in_rail: Rc::new(Cell::new(false)),
        }
    }
}

impl Frame {
    /// Where the section starts in the page's own coordinates, once it has been drawn.
    pub fn top_of(&self, section: Section) -> Option<f32> {
        let (view, at) = (self.view.get(), self.tops[section.index()].get());
        let drawn = at[2] > 0.0 && view[2] > 0.0;
        if section == Section::Checks && self.in_rail.get() {
            return drawn.then_some(0.0);
        }
        drawn.then(|| at[1] - view[1] + self.scroll.get()[0])
    }
}

/// What a view keeps of its Overview.
#[derive(Default)]
pub struct State {
    /// The row `Enter` acts on: put there by `]c` and `[c` (and moved by `j` and `k` from there); none while the keys scroll the page.
    pub cursor: Option<Item>,
    /// The section the keys last went to; none while the page is above its first section.
    pub section: Option<Section>,
    /// Whether the person asked for every check (the page lists the ones that are not passing and, under their summary, "Show all" the rest).
    pub checks_open: bool,
    /// Whether the person opened the resolved threads (the page lists the ones that wait for an answer or are plain comments, then "N resolved").
    pub resolved_open: bool,
    /// Whether the person opened the whole description of the request (a long one shows its first twelve lines or so, then "Show all"). One flag per request, not saved.
    pub description_open: bool,
    /// A jump asked for before the page was drawn (by `change.overview`): made once it has been laid out.
    pub pending: Option<Section>,
    /// Where the pending jump's section was, and how far the page could scroll, at the last poll.
    pub settled: Option<(Section, f32, f32)>,
    pub frame: Frame,
}

