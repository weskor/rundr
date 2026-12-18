//! What the rail shows of the change: a summary of at most 128 bands (where lines were added or removed) and at most 64 ticks each for notes and for find, in the kit's rows as they are drawn now.
//! Pure: it reads the kit's `DiffState` and the lines marked on it and holds no state of the window, so a file folded, the layout, one file alone, a range opened and what `super::super::quiet` keeps out
//! of the rows move it by moving the rows. Made again only when its [`Key`] moves.

use rune_kit::diff::{DiffMode, DiffState, Line, LineKind, LineRef, Side};
use std::ops::Range;

/// How many slices of the track the bands are cut in.
pub(super) const BUCKETS: usize = 128;
/// How many places a tick can take on the track.
pub(super) const TICKS: usize = 64;
/// A band at most this many buckets wide is a marker a click snaps to; a wider one is a stretch a click lands inside of.
const NARROW: u8 = 4;

const ADD: u8 = 1;
const DEL: u8 = 2;

/// What a band of the track holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Added,
    Removed,
    Mixed,
}

/// One run of buckets `start..end` of the track where the diff changes, merged with its neighbours of the same kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub start: u8,
    pub end: u8,
    pub kind: Kind,
    /// The first row of the change in it: where a click on a narrow band goes.
    pub anchor: u32,
    pub adds: u16,
    pub dels: u16,
}

/// One note, thread or find match on the track: the first row in its place, and (for find) whether it is the lit match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    pub bucket: u8,
    pub active: bool,
    pub anchor: u32,
}

/// A line find matched: the kit's file, the side and the line's number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub file: usize,
    pub side: Side,
    pub line: u32,
    pub active: bool,
}

/// What the summary is made from. A summary kept while one of these moved shows a change that is not there:
/// - the kit's own state: the files (`files_ptr`, and `files_gen` and `diffs` for a state made afresh, whose revisions start again), their rows (`keys_rev`: a fold, a range opened, the layout's row count), the layout, the file shown alone;
/// - what is marked on the lines, which no revision of the kit names: the cards (`cards`: the model's rows they were made from) and find's matches and the lit one (`find`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    files_ptr: usize,
    files_gen: u64,
    diffs: u64,
    keys_rev: u64,
    mode: DiffMode,
    only: Option<usize>,
    cards: u64,
    find: u64,
}

impl Key {
    pub(super) fn new(st: &DiffState, files_gen: u64, diffs: u64, cards: u64, find: u64) -> Key {
        Key { files_ptr: st.files_ptr(), files_gen, diffs, keys_rev: st.keys_rev(), mode: st.mode(), only: st.only(), cards, find }
    }
}

/// The summary: how many rows there were when it was made, and what is on them.
#[derive(Clone, Debug)]
pub struct Index {
    pub(super) key: Key,
    pub(super) rows: usize,
    pub(super) bands: Vec<Band>,
    pub(super) notes: Vec<Tick>,
    pub(super) finds: Vec<Tick>,
}

pub(super) fn row_to_bucket(row: usize, total: usize) -> usize {
    row.saturating_mul(BUCKETS).checked_div(total).map_or(0, |b| b.min(BUCKETS - 1))
}

pub(super) fn row_to_tick(row: usize, total: usize) -> usize {
    row.saturating_mul(TICKS).checked_div(total).map_or(0, |b| b.min(TICKS - 1))
}

pub(super) fn frac_to_bucket(frac: f32) -> u8 {
    ((frac.clamp(0.0, 1.0) * BUCKETS as f32).floor() as usize).min(BUCKETS - 1) as u8
}

pub(super) fn frac_to_tick(frac: f32) -> u8 {
    ((frac.clamp(0.0, 1.0) * TICKS as f32).floor() as usize).min(TICKS - 1) as u8
}

/// The row at `frac` of the track, in a diff of `total` rows: the first at 0, the last at 1, and in between the row that far down (a folded file is the one row of its header).
pub(super) fn scrub_row(total: usize, frac: f32) -> usize {
    if total <= 1 || !frac.is_finite() { 0 } else { ((frac.clamp(0.0, 1.0) * (total - 1) as f32).round() as usize).min(total - 1) }
}

/// The tick within a bucket of `target`, the nearest, the lit one first.
pub(super) fn nearest_tick(ticks: &[Tick], target: u8) -> Option<&Tick> {
    ticks.iter().filter(|t| t.bucket.abs_diff(target) <= 1).min_by_key(|t| (t.bucket.abs_diff(target), !t.active))
}

/// The band `target` is in, else the nearest within a bucket of its ends.
pub(super) fn nearest_band(bands: &[Band], target: u8) -> Option<&Band> {
    if let Some(exact) = bands.iter().find(|b| target >= b.start && target < b.end) {
        return Some(exact);
    }
    bands
        .iter()
        .filter(|b| target.abs_diff(b.start) <= 1 || target.abs_diff(b.end.saturating_sub(1)) <= 1)
        .min_by_key(|b| target.abs_diff(b.start).min(target.abs_diff(b.end.saturating_sub(1))))
}

fn kind_of(mask: u8) -> Option<Kind> {
    match mask & (ADD | DEL) {
        ADD => Some(Kind::Added),
        DEL => Some(Kind::Removed),
        m if m == ADD | DEL => Some(Kind::Mixed),
        _ => None,
    }
}

fn line_ref(line: &Line) -> Option<LineRef> {
    match line.kind {
        LineKind::Added => line.new.map(|n| LineRef::new(Side::New, n)),
        LineKind::Removed => line.old.map(|o| LineRef::new(Side::Old, o)),
        LineKind::Context => None,
    }
}

/// A run of changed lines between unchanged ones, with the first and last of each side: in the split layout a run of more removed lines than added spans all the rows the removed ones take.
#[derive(Default)]
struct Run {
    first_del: Option<LineRef>,
    last_del: Option<LineRef>,
    first_add: Option<LineRef>,
    last_add: Option<LineRef>,
    adds: u32,
    dels: u32,
}

impl Run {
    fn is_empty(&self) -> bool {
        self.adds == 0 && self.dels == 0
    }

    fn push(&mut self, line: &Line) {
        let (first, last, count) = match line.kind {
            LineKind::Added => (&mut self.first_add, &mut self.last_add, &mut self.adds),
            LineKind::Removed => (&mut self.first_del, &mut self.last_del, &mut self.dels),
            LineKind::Context => return,
        };
        if let Some(at) = line_ref(line) {
            first.get_or_insert(at);
            *last = Some(at);
        }
        *count = count.saturating_add(1);
    }

    /// The first and last row of the run in the kit's rows.
    fn rows(&self, st: &DiffState, file: usize) -> Option<(usize, usize)> {
        let rows = [self.first_del, self.last_del, self.first_add, self.last_add].into_iter().flatten().filter_map(|at| st.row_of_line(file, at.side, at.line));
        rows.fold(None, |span, r| Some(span.map_or((r, r), |(lo, hi): (usize, usize)| (lo.min(r), hi.max(r)))))
    }
}

/// The files that have rows: the one shown alone, or all.
fn shown(st: &DiffState) -> Range<usize> {
    let n = st.files().len();
    match st.only() {
        Some(f) if f < n => f..f + 1,
        Some(_) => 0..0,
        None => 0..n,
    }
}

impl Index {
    /// The summary of the kit's rows `st` draws now, with a tick at each of `notes` (a line of a file, by the kit's numbers) and each of `finds`.
    pub(super) fn build(st: &DiffState, notes: &[(usize, LineRef)], finds: &[Hit], key: Key) -> Index {
        let total = st.row_count();
        if total == 0 {
            return Index { key, rows: 0, bands: Vec::new(), notes: Vec::new(), finds: Vec::new() };
        }
        let mut mask = [0u8; BUCKETS];
        let mut adds = [0u16; BUCKETS];
        let mut dels = [0u16; BUCKETS];
        let mut anchors = [u32::MAX; BUCKETS];
        let files = st.files();
        let range = shown(st);

        let mut flush = |file: usize, run: &Run| {
            if run.is_empty() {
                return;
            }
            let Some((lo, hi)) = run.rows(st, file) else { return };
            let (b0, b1) = (row_to_bucket(lo, total), row_to_bucket(hi, total));
            // A run over several buckets shares its counts among them.
            let span = (b1 - b0 + 1) as u32;
            let ((aq, ar), (dq, dr)) = ((run.adds / span, run.adds % span), (run.dels / span, run.dels % span));
            let kind = (if run.adds > 0 { ADD } else { 0 }) | (if run.dels > 0 { DEL } else { 0 });
            let anchor = (lo as u32).min(total.saturating_sub(1) as u32);
            for (off, b) in (b0..=b1).enumerate() {
                mask[b] |= kind;
                let da = aq + u32::from((off as u32) < ar);
                let dd = dq + u32::from((off as u32) < dr);
                adds[b] = adds[b].saturating_add(da.min(u32::from(u16::MAX)) as u16);
                dels[b] = dels[b].saturating_add(dd.min(u32::from(u16::MAX)) as u16);
                anchors[b] = anchors[b].min(anchor);
            }
        };
        for f in range.clone().filter(|&f| !st.collapsed(f)) {
            for hunk in &files[f].hunks {
                let mut run = Run::default();
                for line in &hunk.lines {
                    if line.kind == LineKind::Context {
                        flush(f, &run);
                        run = Run::default();
                    } else {
                        run.push(line);
                    }
                }
                flush(f, &run);
            }
        }
        let mut bands: Vec<Band> = Vec::new();
        for b in 0..BUCKETS {
            let Some(kind) = kind_of(mask[b]) else { continue };
            let anchor = if anchors[b] == u32::MAX { (b.saturating_mul(total) / BUCKETS) as u32 } else { anchors[b] };
            match bands.last_mut() {
                Some(prev) if prev.kind == kind && usize::from(prev.end) == b => {
                    prev.end = (b + 1) as u8;
                    prev.adds = prev.adds.saturating_add(adds[b]);
                    prev.dels = prev.dels.saturating_add(dels[b]);
                }
                _ => bands.push(Band { start: b as u8, end: (b + 1) as u8, kind, anchor, adds: adds[b], dels: dels[b] }),
            }
        }
        bands.shrink_to_fit();

        let mut slots = [u32::MAX; TICKS];
        for &(f, at) in notes {
            if !range.contains(&f) || st.collapsed(f) {
                continue;
            }
            if let Some(row) = st.row_of_line(f, at.side, at.line) {
                let t = row_to_tick(row, total);
                slots[t] = slots[t].min(row as u32);
            }
        }
        let notes = ticks(&slots, None);

        let mut slots = [u32::MAX; TICKS];
        let mut lit = [false; TICKS];
        let mut last: Option<(usize, Side, u32)> = None;
        for hit in finds {
            // A line with several matches is one tick, unless a later match of it is the lit one.
            if !range.contains(&hit.file) || st.collapsed(hit.file) || (last == Some((hit.file, hit.side, hit.line)) && !hit.active) {
                continue;
            }
            last = Some((hit.file, hit.side, hit.line));
            if let Some(row) = st.row_of_line(hit.file, hit.side, hit.line) {
                let t = row_to_tick(row, total);
                if hit.active {
                    lit[t] = true;
                    slots[t] = row as u32;
                } else if !lit[t] {
                    slots[t] = slots[t].min(row as u32);
                }
            }
        }
        let finds = ticks(&slots, Some(&lit));
        Index { key, rows: total, bands, notes, finds }
    }

    /// Nothing to show: no change, no note and no match in the rows.
    pub(super) fn is_empty(&self) -> bool {
        self.bands.is_empty() && self.notes.is_empty() && self.finds.is_empty()
    }

    /// The row a marker near `frac` of the track stands for: a note's, find's, or a narrow band's first row. `None` where there is none: the row is the proportional one.
    pub(super) fn marker_row(&self, frac: f32) -> Option<usize> {
        if self.rows <= 1 || !frac.is_finite() {
            return None;
        }
        let at = |anchor: u32| (anchor as usize).min(self.rows - 1);
        let tick = frac_to_tick(frac);
        if let Some(t) = nearest_tick(&self.notes, tick) {
            return Some(at(t.anchor));
        }
        if let Some(t) = nearest_tick(&self.finds, tick) {
            return Some(at(t.anchor));
        }
        nearest_band(&self.bands, frac_to_bucket(frac)).filter(|b| b.end.saturating_sub(b.start) <= NARROW).map(|b| at(b.anchor))
    }

    /// The row a click at `frac` of the track lands on: a nearby marker's, else the row that far down the diff.
    pub(super) fn click_row(&self, frac: f32) -> usize {
        self.marker_row(frac).unwrap_or_else(|| scrub_row(self.rows, frac))
    }
}

fn ticks(slots: &[u32; TICKS], lit: Option<&[bool; TICKS]>) -> Vec<Tick> {
    let mut out: Vec<Tick> = slots.iter().enumerate().filter(|&(_, &a)| a != u32::MAX).map(|(b, &anchor)| Tick { bucket: b as u8, active: lit.is_some_and(|l| l[b]), anchor }).collect();
    out.shrink_to_fit();
    out
}
