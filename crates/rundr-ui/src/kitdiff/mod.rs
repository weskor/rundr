//! What every view drawn by the kit's diff view (`rune_kit::diff::DiffView`) shares, whichever feature draws it: the look, the syntax colour from a worker and the marks on a line.
//! The review's adapter (`crates/features/review/src/kit/`) and the walkthrough's excerpts (`crates/features/walkthrough/src/excerpt_kit.rs`) both stand on it; neither reads the other.
//!
//! - [`look`]: the colours of the diff, from rundr's palette;
//! - [`highlight`]: syntax colour lexed off the UI thread, for the kit's provider hook;
//! - [`marks`]: what a line carries that the kit has no place for (the seen bar, a note's wash, the cursor's bar, the plus's place) and the kit with no focus outline.

mod highlight;
mod look;
pub mod marks;

pub use highlight::Highlights;
pub use look::diff_look;
