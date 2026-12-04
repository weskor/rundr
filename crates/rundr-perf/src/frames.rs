//! The last second of frames as rune reports them (`App::on_frame_encoded`): the update and the encode of each, whether it drew or only a timer asked, and whether the view was built again for it. The developer
//! overlay (`rundr_ui::frame_times`) draws them; nothing here draws, writes or asks for a frame.

use rune::{FrameEncoded, FrameOutcome};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

/// How many frames the ring holds: a second of a 120 Hz window.
pub const FRAMES: usize = 120;

/// A frame at 120 Hz: what the overlay holds a bar against (CPU work alone is held to half of it: `docs/architecture.md`, "Performance").
pub const BUDGET_MS: f64 = 1000.0 / 120.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub update_ms: f64,
    pub encode_ms: f64,
    pub kind: Kind,
    /// The view was built again for this frame.
    pub built: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drawn,
    /// Only a timer asked: it drew what was already there.
    Unchanged,
    Skipped,
}

thread_local! {
    static RING: RefCell<VecDeque<Frame>> = const { RefCell::new(VecDeque::new()) };
    static ON: Cell<bool> = const { Cell::new(false) };
    static BUILT: Cell<u64> = const { Cell::new(0) };
    static SEEN: Cell<u64> = const { Cell::new(0) };
}

/// Whether the overlay may be turned on here: a debug build, or `RUNDR_DEVELOPER=1`.
pub fn allowed() -> bool {
    cfg!(debug_assertions) || std::env::var("RUNDR_DEVELOPER").as_deref() == Ok("1")
}

/// Turns the overlay on or off. `Err` says why it cannot be turned on.
pub fn toggle() -> Result<bool, String> {
    if !allowed() {
        return Err("Developer tools are off: start rundr with RUNDR_DEVELOPER=1".to_owned());
    }
    let on = !ON.get();
    ON.set(on);
    Ok(on)
}

pub fn is_on() -> bool {
    ON.get()
}

/// Off, and the ring empty: what every scene starts from.
pub fn off() {
    ON.set(false);
    RING.with_borrow_mut(VecDeque::clear);
}

/// The view was built (a commit's work).
pub fn built() {
    BUILT.set(BUILT.get() + 1);
}

/// What rune says of a frame.
pub fn record(f: &FrameEncoded) {
    let kind = match f.outcome() {
        FrameOutcome::Drawn => Kind::Drawn,
        FrameOutcome::Unchanged => Kind::Unchanged,
        _ => Kind::Skipped,
    };
    push(Frame {
        update_ms: f.update_ms().unwrap_or(0.0),
        encode_ms: f.encode_ms().unwrap_or(0.0),
        kind,
        built: BUILT.get() != SEEN.replace(BUILT.get()),
    });
}

fn push(frame: Frame) {
    RING.with_borrow_mut(|r| {
        if r.len() == FRAMES {
            r.pop_front();
        }
        r.push_back(frame);
    });
}

/// The frames held, oldest first.
pub fn held() -> Vec<Frame> {
    RING.with_borrow(|r| r.iter().copied().collect())
}

/// What the graph shows, over the frames drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
    pub drawn: usize,
    pub unchanged: usize,
    pub built: usize,
}

pub fn stats() -> Stats {
    RING.with_borrow(|r| {
        let mut ms: Vec<f64> = r
            .iter()
            .filter(|f| f.kind == Kind::Drawn)
            .map(|f| f.update_ms + f.encode_ms)
            .collect();
        ms.sort_by(f64::total_cmp);
        Stats {
            p50: crate::measure::pct(&ms, 0.5),
            p95: crate::measure::pct(&ms, 0.95),
            max: crate::measure::pct(&ms, 1.0),
            drawn: ms.len(),
            unchanged: r.iter().filter(|f| f.kind == Kind::Unchanged).count(),
            built: r.iter().filter(|f| f.built).count(),
        }
    })
}

/// What a scene shows: a second of frames made up for it (`frame-times`), so the overlay can be looked at in a headless run, which reports no frames of its own.
pub fn fill_for_scene() {
    RING.with_borrow_mut(VecDeque::clear);
    for i in 0..FRAMES {
        let spike = if i % 37 == 0 { 5.5 } else { 0.0 };
        let update = 1.2 + 0.8 * ((i as f64) * 0.35).sin().abs() + spike;
        push(Frame {
            update_ms: update,
            encode_ms: 0.3 + 0.1 * ((i % 5) as f64),
            kind: if i % 9 == 4 {
                Kind::Unchanged
            } else {
                Kind::Drawn
            },
            built: i % 4 != 0,
        });
    }
    ON.set(true);
}
