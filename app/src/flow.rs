//! The review board's diagram, worked out from plain facts (pure, so it is tested): the stations a work item
//! moves through, the lines between them, where everything sits in a project's lane, and the trips an item
//! makes along those lines when its request changes state.
//!
//! ```text
//!  lead ──▶ Drafting ──▶ In review ──▶ Ready ──▶ Merged            Closed
//!                         │  ▲  ╰───────────────────────────────────╯ (exit, drawn over the line)
//!                         ▼  │
//!                       Needs fixing          (the fix loop: out on the left, back on the right)
//! ```
//!
//! Every position is in a lane's own points (its top-left is 0, 0) and follows from the lane's width and how
//! many items stand at each station, so the view draws with these numbers and a trip travels over the very
//! lines the view draws.

use rune::Tween;
use rune_kit::shell::{INDENT, ROW_HEIGHT};
use rundr_lead::ReviewState;
use std::time::Duration;

// ---- stations and the lines between them ---------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Station {
    Drafting,
    InReview,
    Ready,
    Merged,
    /// The detour under "in review": comments to answer, checks to fix.
    Fixing,
    /// The exit: closed without being merged.
    Closed,
}

pub const STATIONS: [Station; 6] = [Station::Drafting, Station::InReview, Station::Ready, Station::Merged, Station::Fixing, Station::Closed];

impl Station {
    /// Where an item whose request is in `state` stands (`None`: not looked at yet).
    pub fn of(state: Option<ReviewState>) -> Station {
        match state {
            Some(ReviewState::Comments | ReviewState::ChecksFailing) => Station::Fixing,
            Some(ReviewState::InReview) => Station::InReview,
            Some(ReviewState::Ready) => Station::Ready,
            Some(ReviewState::Merged) => Station::Merged,
            Some(ReviewState::Closed) => Station::Closed,
            Some(ReviewState::Draft | ReviewState::NoRequest) | None => Station::Drafting,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Station::Drafting => "drafting",
            Station::InReview => "in-review",
            Station::Ready => "ready",
            Station::Merged => "merged",
            Station::Fixing => "fixing",
            Station::Closed => "closed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Station::Drafting => "Drafting",
            Station::InReview => "In review",
            Station::Ready => "Ready",
            Station::Merged => "Merged",
            Station::Fixing => "Needs fixing",
            Station::Closed => "Closed",
        }
    }

    /// The state whose colour marks the station.
    pub fn state(self) -> ReviewState {
        match self {
            Station::Drafting => ReviewState::Draft,
            Station::InReview => ReviewState::InReview,
            Station::Ready => ReviewState::Ready,
            Station::Merged => ReviewState::Merged,
            Station::Fixing => ReviewState::Comments,
            Station::Closed => ReviewState::Closed,
        }
    }

    /// The station's place in [`STATIONS`] (and in a lane's counts).
    pub fn index(self) -> usize {
        STATIONS.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Where a trip starts or ends: a project's lead, or a station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Lead,
    At(Station),
}

/// The lines. Each is drawn once and travelled in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The lead to Drafting: where a new item enters.
    Enter,
    Review,
    Approve,
    Merge,
    /// Out of "in review" down the left side to "needs fixing".
    LoopOut,
    /// Back up the right side into "in review".
    LoopBack,
    /// Over the line to "closed".
    Exit,
}

pub const EDGES: [Edge; 7] = [Edge::Enter, Edge::Review, Edge::Approve, Edge::Merge, Edge::LoopOut, Edge::LoopBack, Edge::Exit];

impl Edge {
    /// The nodes it joins, in its own direction.
    fn ends(self) -> (Node, Node) {
        use Station::*;
        match self {
            Edge::Enter => (Node::Lead, Node::At(Drafting)),
            Edge::Review => (Node::At(Drafting), Node::At(InReview)),
            Edge::Approve => (Node::At(InReview), Node::At(Ready)),
            Edge::Merge => (Node::At(Ready), Node::At(Merged)),
            Edge::LoopOut => (Node::At(InReview), Node::At(Fixing)),
            Edge::LoopBack => (Node::At(Fixing), Node::At(InReview)),
            Edge::Exit => (Node::At(InReview), Node::At(Closed)),
        }
    }
}

/// One line on a route, travelled backwards when `reverse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub edge: Edge,
    pub reverse: bool,
}

/// The shortest way from `from` to `to` along the lines. A line is preferred in its own direction, so fixing →
/// in review takes the loop's way back and in review → fixing its way out; only where there is no other way
/// (ready → in review) is a line travelled backwards. `None` when `from == to`.
pub fn route(from: Node, to: Node) -> Option<Vec<Step>> {
    if from == to {
        return None;
    }
    let nodes: Vec<Node> = std::iter::once(Node::Lead).chain(STATIONS.iter().map(|s| Node::At(*s))).collect();
    let at = |n: Node| nodes.iter().position(|m| *m == n).unwrap_or(0);
    // Breadth first; each node tries the lines that leave it forwards before the ones it can only back along.
    let mut came: Vec<Option<(usize, Step)>> = vec![None; nodes.len()];
    let mut seen = vec![false; nodes.len()];
    let mut queue = std::collections::VecDeque::from([at(from)]);
    seen[at(from)] = true;
    while let Some(i) = queue.pop_front() {
        let here = nodes[i];
        let forward = EDGES.iter().filter(|e| e.ends().0 == here).map(|e| (Step { edge: *e, reverse: false }, e.ends().1));
        let backward = EDGES.iter().filter(|e| e.ends().1 == here).map(|e| (Step { edge: *e, reverse: true }, e.ends().0));
        for (step, next) in forward.chain(backward) {
            let j = at(next);
            if !seen[j] {
                seen[j] = true;
                came[j] = Some((i, step));
                queue.push_back(j);
            }
        }
    }
    let mut steps = Vec::new();
    let mut j = at(to);
    came[j]?;
    while let Some((i, step)) = came[j] {
        steps.push(step);
        j = i;
    }
    steps.reverse();
    Some(steps)
}

// ---- geometry --------------------------------------------------------------------------

/// A work item's token: a kit row high.
pub const TOKEN_H: f32 = ROW_HEIGHT;
/// A station's label.
pub const NODE_H: f32 = 24.0;
/// Between tokens, and the unit of the lane's other spacing.
pub const GAP: f32 = 4.0;
/// A lane's padding: the kit's indent.
pub const PAD: f32 = INDENT;
/// The lead's column.
pub const LEAD_W: f32 = 148.0;
/// Room over the nodes for the exit line's arch.
pub const ARC: f32 = 28.0;
/// Between a station's side and the line of the fix loop.
const GUT: f32 = 12.0;
/// Between the tallest stack and the loop's bottom.
const LOOP: f32 = 4.0 * GAP;
/// The narrowest and the widest a station's column goes.
pub const COL_MIN: f32 = 120.0;
pub const COL_MAX: f32 = 240.0;
/// Columns: drafting, in review (and under it, needs fixing), ready, merged, closed.
const COLS: usize = 5;
const ARROW: f32 = 5.0;

type P = [f32; 2];

/// Where everything in one project's lane sits: from the width the lane has and the number of tokens at each
/// station.
#[derive(Clone, Debug, PartialEq)]
pub struct Geo {
    pub colw: f32,
    /// How many tokens stand at each station, in [`STATIONS`] order.
    pub counts: [usize; 6],
}

impl Geo {
    /// A lane in `avail` points of width (the columns share what the lead's column leaves).
    pub fn new(avail: f32, counts: [usize; 6]) -> Geo {
        Geo { colw: ((avail - 2.0 * PAD - LEAD_W) / COLS as f32).clamp(COL_MIN, COL_MAX), counts }
    }

    pub fn width(&self) -> f32 {
        2.0 * PAD + LEAD_W + COLS as f32 * self.colw
    }

    /// The station label's width: what leaves room for the line between two.
    pub fn node_w(&self) -> f32 {
        (self.colw * 0.66).clamp(88.0, 124.0)
    }

    pub fn token_w(&self) -> f32 {
        self.colw - 2.0 * GUT
    }

    fn col_x(&self, i: usize) -> f32 {
        PAD + LEAD_W + i as f32 * self.colw
    }

    fn col_of(station: Station) -> usize {
        match station {
            Station::Drafting => 0,
            Station::InReview | Station::Fixing => 1,
            Station::Ready => 2,
            Station::Merged => 3,
            Station::Closed => 4,
        }
    }

    fn centre_x(&self, station: Station) -> f32 {
        self.col_x(Self::col_of(station)) + self.colw / 2.0
    }

    fn stack(n: usize) -> f32 {
        n as f32 * (TOKEN_H + GAP)
    }

    /// The tallest stack of the main row.
    fn row_a(&self) -> f32 {
        [Station::Drafting, Station::InReview, Station::Ready, Station::Merged, Station::Closed].iter().map(|s| Self::stack(self.counts[s.index()])).fold(0.0, f32::max)
    }

    /// The top of "needs fixing"'s label.
    fn fix_y(&self) -> f32 {
        ARC + NODE_H + 2.0 * GAP + self.row_a() + LOOP
    }

    fn node_y(&self, station: Station) -> f32 {
        if station == Station::Fixing { self.fix_y() } else { ARC }
    }

    pub fn height(&self) -> f32 {
        self.fix_y() + NODE_H + 2.0 * GAP + Self::stack(self.counts[Station::Fixing.index()]) + PAD / 2.0
    }

    /// The lead's node, level with the stations' labels.
    pub fn lead_rect(&self) -> [f32; 4] {
        let w = LEAD_W - 2.0 * GAP * 2.0;
        [PAD, ARC + NODE_H / 2.0 - TOKEN_H / 2.0, w, TOKEN_H]
    }

    /// A station's label.
    pub fn node_rect(&self, station: Station) -> [f32; 4] {
        [self.centre_x(station) - self.node_w() / 2.0, self.node_y(station), self.node_w(), NODE_H]
    }

    /// The `i`th token (from the top) at a station.
    pub fn token_rect(&self, station: Station, i: usize) -> [f32; 4] {
        let top = self.node_y(station) + NODE_H + 2.0 * GAP;
        [self.col_x(Self::col_of(station)) + GUT, top + i as f32 * (TOKEN_H + GAP), self.token_w(), TOKEN_H]
    }

    fn mid_y(&self, station: Station) -> f32 {
        self.node_y(station) + NODE_H / 2.0
    }

    /// The line `edge` as a polyline, in its own direction.
    pub fn edge_points(&self, edge: Edge) -> Vec<P> {
        let left = |s: Station| self.node_rect(s)[0];
        let right = |s: Station| self.node_rect(s)[0] + self.node_w();
        let lead = self.lead_rect();
        let line = |from_x: f32, to_x: f32, y: f32| vec![[from_x, y], [to_x, y]];
        let yc = ARC + NODE_H / 2.0;
        match edge {
            Edge::Enter => line(lead[0] + lead[2], left(Station::Drafting), yc),
            Edge::Review => line(right(Station::Drafting), left(Station::InReview), yc),
            Edge::Approve => line(right(Station::InReview), left(Station::Ready), yc),
            Edge::Merge => line(right(Station::Ready), left(Station::Merged), yc),
            Edge::LoopOut => {
                let (x, yf) = (self.col_x(1) + GUT / 3.0, self.mid_y(Station::Fixing));
                let r = ((left(Station::InReview) - x) / 2.0).clamp(1.0, 8.0);
                let mut p = vec![[left(Station::InReview), yc], [x + r, yc]];
                p.extend(quarter([x + r, yc], [x, yc], [x, yc + r]));
                p.push([x, yf - r]);
                p.extend(quarter([x, yf - r], [x, yf], [x + r, yf]));
                p.push([left(Station::Fixing), yf]);
                p
            }
            Edge::LoopBack => {
                let (x, yf) = (self.col_x(1) + self.colw - GUT / 3.0, self.mid_y(Station::Fixing));
                let r = ((x - right(Station::InReview)) / 2.0).clamp(1.0, 8.0);
                let mut p = vec![[right(Station::Fixing), yf], [x - r, yf]];
                p.extend(quarter([x - r, yf], [x, yf], [x, yf - r]));
                p.push([x, yc + r]);
                p.extend(quarter([x, yc + r], [x, yc], [x - r, yc]));
                p.push([right(Station::InReview), yc]);
                p
            }
            Edge::Exit => {
                let (a, b) = (self.centre_x(Station::InReview), self.centre_x(Station::Closed));
                let lift = ARC * 1.15;
                cubic([a, ARC], [a, ARC - lift], [b, ARC - lift], [b, ARC])
            }
        }
    }

    /// The route's lines joined end to end, each in the direction it is travelled.
    pub fn route_points(&self, steps: &[Step]) -> Vec<P> {
        let mut out: Vec<P> = Vec::new();
        for step in steps {
            let mut points = self.edge_points(step.edge);
            if step.reverse {
                points.reverse();
            }
            if out.last().is_some_and(|l| near(*l, points[0])) {
                points.remove(0);
            }
            out.extend(points);
        }
        out
    }

    /// The arrowhead at the end of `edge`: a triangle pointing the way the line goes.
    pub fn arrow(&self, edge: Edge) -> [P; 3] {
        let p = self.edge_points(edge);
        let (tip, before) = (p[p.len() - 1], p[p.len() - 2]);
        let (dx, dy) = (tip[0] - before[0], tip[1] - before[1]);
        let len = dx.hypot(dy).max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        let base = [tip[0] - ux * ARROW * 1.4, tip[1] - uy * ARROW * 1.4];
        [tip, [base[0] - uy * ARROW * 0.8, base[1] + ux * ARROW * 0.8], [base[0] + uy * ARROW * 0.8, base[1] - ux * ARROW * 0.8]]
    }
}

fn near(a: P, b: P) -> bool {
    (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
}

/// The length of a polyline.
pub fn length(points: &[P]) -> f32 {
    points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

/// A cubic Bézier as a polyline (the curves the diagram's loops and exit are made of).
fn cubic(p0: P, p1: P, p2: P, p3: P) -> Vec<P> {
    const N: usize = 20;
    (0..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            let u = 1.0 - t;
            let f = |k: usize| u * u * u * p0[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t * t * t * p3[k];
            [f(0), f(1)]
        })
        .collect()
}

/// A rounded corner from `a` through the corner `c` to `b` (a quarter turn), without its first point (`a`).
fn quarter(a: P, c: P, b: P) -> Vec<P> {
    const K: f32 = 0.5523;
    let m = |from: P, to: P| [from[0] + (to[0] - from[0]) * K, from[1] + (to[1] - from[1]) * K];
    cubic(a, m(a, c), m(b, c), b).into_iter().skip(1).collect()
}

/// A polyline cut into dashes `dash` long with `gap` between them (the exit line is drawn so).
pub fn dashes(points: &[P], dash: f32, gap: f32) -> Vec<Vec<P>> {
    let mut out: Vec<Vec<P>> = Vec::new();
    let mut current: Vec<P> = Vec::new();
    let (mut on, mut left) = (true, dash);
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut at = 0.0;
        if on && current.is_empty() {
            current.push(a);
        }
        while seg - at > left {
            at += left;
            let q = [a[0] + (b[0] - a[0]) * at / seg, a[1] + (b[1] - a[1]) * at / seg];
            if on {
                current.push(q);
                out.push(std::mem::take(&mut current));
            } else {
                current.push(q);
            }
            on = !on;
            left = if on { dash } else { gap };
        }
        left -= seg - at;
        if on {
            current.push(b);
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

// ---- trips -------------------------------------------------------------------------------

/// What a trip is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An item changed station (or was started, from its lead).
    Move,
    /// News of the item on its way to its lead.
    News,
}

/// The seconds a trip takes per line it follows, and the least and most it takes.
const PER_LINE: f64 = 0.32;
const DUR_MIN: f64 = 0.45;
const DUR_MAX: f64 = 1.3;
/// How long a travelling spark is when it sets off, in points (it shrinks into where it arrives).
const SPARK_LEN: f32 = 26.0;
/// How long after it ends a trip stays (its glow fades over twice its time).
const GLOW: f64 = 2.2;
/// News leaves after the move that caused it has arrived.
const NEWS_AFTER: f64 = 0.9;

/// One item's trip along the lines: what draws it (render-time tweens, so nothing is stepped per frame and the
/// window goes back to drawing nothing when it ends), and its place in time on the window's clock.
#[derive(Clone)]
pub struct Trip {
    pub id: u64,
    pub item: String,
    pub kind: Kind,
    pub from: Node,
    pub to: Node,
    /// The state whose colour the line lights in.
    pub state: Option<ReviewState>,
    /// When it starts and how long it takes, in seconds of the window's clock.
    pub starts: f64,
    pub dur: f64,
    /// The route's lit stretch, growing behind the spark.
    pub lit: Tween<[f32; 2]>,
    /// How bright it is: from full, fading out after the spark has arrived.
    pub glow: Tween<f32>,
    /// The spark: a short stretch of the route that travels along it and shrinks into where it arrives.
    pub spark: Tween<[f32; 2]>,
}

impl Trip {
    pub fn steps(&self) -> Vec<Step> {
        match self.kind {
            Kind::Move => route(self.from, self.to).unwrap_or_default(),
            // News goes back along the way the item would have come from its lead.
            Kind::News => {
                let mut steps = route(Node::Lead, self.from).unwrap_or_default();
                steps.reverse();
                steps.iter_mut().for_each(|s| s.reverse = !s.reverse);
                steps
            }
        }
    }

    /// The seconds a token that arrives by this trip waits before it shows.
    pub fn arrival(&self) -> f32 {
        (self.dur * 0.88) as f32
    }
}

/// The board's own state: the trips under way, and the token shown in detail.
#[derive(Default)]
pub struct Flow {
    pub trips: Vec<Trip>,
    pub serial: u64,
    /// The work item whose detail is open.
    pub selected: Option<String>,
    /// News held back until the move that caused it has arrived: `(item, at, state, due)`.
    waiting: Vec<(String, Station, Option<ReviewState>, f64)>,
}

fn duration_of(steps: usize) -> f64 {
    (PER_LINE * steps as f64 + 0.15).clamp(DUR_MIN, DUR_MAX)
}

impl Flow {
    fn trip(&mut self, item: &str, kind: Kind, from: Node, to: Node, state: Option<ReviewState>, starts: f64) -> bool {
        let steps = match kind {
            Kind::Move => route(from, to),
            Kind::News => route(Node::Lead, from),
        };
        let Some(steps) = steps else { return false };
        let dur = duration_of(steps.len());
        // The spark's length is the same on every route: a fraction of this one, from the lines as a lane of nominal width draws them.
        let nominal = Geo::new(1100.0, [0; 6]).route_points(&steps);
        let spark = (SPARK_LEN / length(&nominal).max(1.0)).clamp(0.02, 0.4);
        self.serial += 1;
        self.trips.push(Trip {
            id: self.serial,
            item: item.to_owned(),
            kind,
            from,
            to,
            state,
            starts,
            dur,
            lit: Tween::linear([0.0, 0.0], [0.0, 1.0], Duration::from_secs_f64(dur)),
            glow: Tween::linear(1.0, 0.0, Duration::from_secs_f64(dur * GLOW)),
            spark: Tween::linear([0.0, spark], [1.0, 1.0], Duration::from_secs_f64(dur)),
        });
        true
    }

    /// An item that changed station (a new one: `from` is `Node::Lead`). Returns whether it has a way to go.
    pub fn moved(&mut self, item: &str, from: Node, to: Node, state: Option<ReviewState>, clock: f64) -> bool {
        // An earlier trip of the item that is still on its way gives way to this one.
        self.trips.retain(|t| !(t.item == item && t.kind == Kind::Move));
        self.trip(item, Kind::Move, from, to, state, clock)
    }

    /// News of `item`, at `at`, sent to its lead: it leaves once the item's own move has arrived.
    pub fn news(&mut self, item: &str, at: Station, state: Option<ReviewState>, clock: f64) {
        let due = self.trips.iter().filter(|t| t.item == item && t.kind == Kind::Move).map(|t| t.starts + t.dur * NEWS_AFTER).fold(clock, f64::max);
        self.waiting.retain(|w| w.0 != item);
        self.waiting.push((item.to_owned(), at, state, due));
    }

    /// Starts the news that is due, drops the trips that are over and asks for a wake for what comes next.
    /// True when the board has something new to show.
    pub fn tick(&mut self, clock: f64, tx: &mut rune::Tx) -> bool {
        let mut changed = false;
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.retain(|(item, at, state, due)| {
            if clock >= *due {
                changed |= self.trip(item, Kind::News, Node::At(*at), Node::Lead, *state, clock);
                false
            } else {
                tx.wake_at(*due);
                true
            }
        });
        self.waiting = waiting;
        let before = self.trips.len();
        self.trips.retain(|t| clock < t.starts + t.dur * (GLOW + 0.2) + 0.1);
        if let Some(end) = self.trips.iter().map(|t| t.starts + t.dur * (GLOW + 0.2) + 0.1).reduce(f64::min) {
            tx.wake_at(end);
        }
        changed || self.trips.len() != before
    }

    /// The trip a token that has just arrived at `station` came by (it waits for the spark).
    pub fn arriving(&self, item: &str, station: Station) -> Option<&Trip> {
        self.trips.iter().find(|t| t.item == item && t.kind == Kind::Move && t.to == Node::At(station))
    }

    pub fn select(&mut self, item: &str) {
        self.selected = if self.selected.as_deref() == Some(item) { None } else { Some(item.to_owned()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Station::*;

    fn steps(from: Node, to: Node) -> Vec<(Edge, bool)> {
        route(from, to).unwrap().into_iter().map(|s| (s.edge, s.reverse)).collect()
    }

    #[test]
    fn states_stand_at_the_station_of_their_stage() {
        assert_eq!(Station::of(None), Drafting);
        assert_eq!(Station::of(Some(ReviewState::NoRequest)), Drafting);
        assert_eq!(Station::of(Some(ReviewState::Comments)), Fixing);
        assert_eq!(Station::of(Some(ReviewState::ChecksFailing)), Fixing);
        assert_eq!(Station::of(Some(ReviewState::InReview)), InReview);
        assert_eq!(Station::of(Some(ReviewState::Merged)), Merged);
        assert_eq!(Station::of(Some(ReviewState::Closed)), Closed);
    }

    #[test]
    fn the_fix_cycle_goes_out_and_back_through_the_loop() {
        assert_eq!(steps(Node::At(InReview), Node::At(Fixing)), [(Edge::LoopOut, false)]);
        assert_eq!(steps(Node::At(Fixing), Node::At(InReview)), [(Edge::LoopBack, false)], "comments → in review takes the way back, not the way out backwards");
        assert_eq!(steps(Node::At(Fixing), Node::At(Ready)), [(Edge::LoopBack, false), (Edge::Approve, false)]);
        assert_eq!(steps(Node::At(Ready), Node::At(Fixing)), [(Edge::Approve, true), (Edge::LoopOut, false)], "back along the line, then out");
    }

    #[test]
    fn a_new_item_enters_from_its_lead_and_every_station_is_reachable() {
        assert_eq!(steps(Node::Lead, Node::At(Drafting)), [(Edge::Enter, false)]);
        assert_eq!(steps(Node::Lead, Node::At(Merged)), [(Edge::Enter, false), (Edge::Review, false), (Edge::Approve, false), (Edge::Merge, false)]);
        assert_eq!(steps(Node::At(InReview), Node::At(Closed)), [(Edge::Exit, false)]);
        for s in STATIONS {
            for t in STATIONS {
                if s != t {
                    assert!(route(Node::At(s), Node::At(t)).is_some(), "{s:?} → {t:?}");
                }
            }
            assert!(route(Node::Lead, Node::At(s)).is_some());
        }
        assert_eq!(route(Node::Lead, Node::Lead), None);
    }

    #[test]
    fn a_route_is_one_unbroken_line_that_ends_where_it_should() {
        let geo = Geo::new(1100.0, [2, 3, 1, 4, 2, 2]);
        for (from, to) in [(Node::At(Fixing), Node::At(InReview)), (Node::At(Ready), Node::At(Fixing)), (Node::Lead, Node::At(Merged)), (Node::At(Drafting), Node::At(Closed))] {
            let steps = route(from, to).unwrap();
            let points = geo.route_points(&steps);
            // One line from end to end: as long as its lines (and the stations' labels it crosses), not a jump over the lane.
            let lines: f32 = steps.iter().map(|s| length(&geo.edge_points(s.edge))).sum();
            assert!(length(&points) <= lines + geo.node_w() * steps.len() as f32, "no jump in {from:?} → {to:?}");
            assert!(length(&points) >= lines - 0.5, "all of it is travelled in {from:?} → {to:?}");
        }
        // Fixing → in review: starts at the fix label's right side, ends at the in-review label's right side.
        let back = geo.route_points(&route(Node::At(Fixing), Node::At(InReview)).unwrap());
        let (f, r) = (geo.node_rect(Fixing), geo.node_rect(InReview));
        assert_eq!(back[0], [f[0] + f[2], f[1] + f[3] / 2.0]);
        assert_eq!(back[back.len() - 1], [r[0] + r[2], r[1] + r[3] / 2.0]);
        // It goes by the right-hand side, outside the tokens, and up: the loop is a cycle with two different lines.
        let out = geo.edge_points(Edge::LoopOut);
        let max_x = back.iter().map(|p| p[0]).fold(0.0, f32::max);
        let min_x = out.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let token = geo.token_rect(InReview, 0);
        assert!(max_x > token[0] + token[2] && min_x < token[0], "the loop passes around the in-review tokens ({min_x} < {} .. {} < {max_x})", token[0], token[0] + token[2]);
    }

    #[test]
    fn stations_line_up_across_lanes_and_tokens_stack_without_overlap() {
        let a = Geo::new(1100.0, [3, 5, 0, 1, 2, 0]);
        let b = Geo::new(1100.0, [0, 1, 4, 0, 1, 0]);
        for s in STATIONS {
            assert_eq!(a.node_rect(s)[0], b.node_rect(s)[0], "{s:?} has one x in every lane");
        }
        // Tokens of a station are one under the other with a gap; none touches a station's label or the loop's label.
        for s in STATIONS {
            let n = a.counts[s.index()];
            for i in 1..n {
                let (p, q) = (a.token_rect(s, i - 1), a.token_rect(s, i));
                assert!(q[1] >= p[1] + p[3] + 1.0 && q[0] == p[0], "{s:?} {i}");
            }
            if n > 0 {
                let last = a.token_rect(s, n - 1);
                assert!(last[1] + last[3] <= a.height());
                assert!(a.token_rect(s, 0)[1] >= a.node_rect(s)[1] + NODE_H + 1.0, "{s:?}: under its label");
            }
        }
        // The loop's label sits under the tallest stack of the main row (5 tokens in review) with room for the loop.
        let (tall, fix) = (a.token_rect(InReview, 4), a.node_rect(Fixing));
        assert!(fix[1] > tall[1] + tall[3], "the fix label is below every main-row token");
        assert!(a.height() > a.token_rect(Fixing, 1)[1] + TOKEN_H);
    }

    #[test]
    fn the_columns_share_what_the_lead_leaves_and_never_go_off_their_limits() {
        assert_eq!(Geo::new(10_000.0, [0; 6]).colw, COL_MAX);
        assert_eq!(Geo::new(300.0, [0; 6]).colw, COL_MIN);
        let g = Geo::new(1000.0, [0; 6]);
        assert!((g.width() - 1000.0).abs() < 1.0 || g.colw == COL_MAX, "{}", g.width());
    }

    #[test]
    fn dashes_cover_the_line_in_equal_pieces() {
        let line: Vec<P> = vec![[0.0, 0.0], [100.0, 0.0]];
        let d = dashes(&line, 6.0, 4.0);
        assert_eq!(d.len(), 10);
        assert!(d.iter().all(|s| (length(s) - 6.0).abs() < 0.01));
        assert!((d[1][0][0] - 10.0).abs() < 0.01);
    }

    #[test]
    fn a_trip_lasts_longer_over_more_lines_and_news_goes_back_the_way_the_item_came() {
        assert!(duration_of(4) > duration_of(1));
        assert!(duration_of(1) >= DUR_MIN && duration_of(40) <= DUR_MAX);
        let mut flow = Flow::default();
        assert!(flow.moved("w1", Node::At(Fixing), Node::At(InReview), Some(ReviewState::InReview), 0.0));
        let trip = &flow.trips[0];
        assert_eq!(trip.steps(), route(Node::At(Fixing), Node::At(InReview)).unwrap());
        assert!(!flow.moved("w1", Node::At(Ready), Node::At(Ready), None, 0.0), "nowhere to go: no trip");
        let mut news = Flow::default();
        news.trip("w1", Kind::News, Node::At(Fixing), Node::Lead, None, 0.0);
        let back: Vec<_> = news.trips[0].steps().iter().map(|s| (s.edge, s.reverse)).collect();
        assert_eq!(back, [(Edge::LoopOut, true), (Edge::Review, true), (Edge::Enter, true)], "from the item to the lead, over the lines in reverse");
    }

    #[test]
    fn a_second_change_replaces_a_trip_still_on_its_way_and_news_waits_for_the_move() {
        let mut flow = Flow::default();
        flow.moved("w1", Node::At(Drafting), Node::At(InReview), None, 1.0);
        flow.moved("w1", Node::At(InReview), Node::At(Fixing), None, 1.2);
        assert_eq!(flow.trips.len(), 1);
        assert_eq!(flow.trips[0].to, Node::At(Fixing));
        flow.news("w1", Fixing, None, 1.2);
        let (_, _, _, due) = flow.waiting[0];
        assert!(due > 1.2 + flow.trips[0].dur * 0.5, "after the move has (nearly) arrived: {due}");
        assert!(flow.arriving("w1", Fixing).is_some() && flow.arriving("w1", Ready).is_none());
    }

    #[test]
    fn selecting_a_token_twice_closes_its_detail() {
        let mut flow = Flow::default();
        flow.select("w1");
        assert_eq!(flow.selected.as_deref(), Some("w1"));
        flow.select("w2");
        assert_eq!(flow.selected.as_deref(), Some("w2"));
        flow.select("w2");
        assert_eq!(flow.selected, None);
    }
}
