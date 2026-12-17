//! What every view drawn by the kit's diff view (`rune_kit::diff::DiffView`) shares, whichever feature draws it: the switch, the look, the syntax colour from a worker and the marks on a line.
//! The review's adapter (`crates/features/review/src/kit/`) and the walkthrough's excerpts (`crates/features/walkthrough/src/excerpt_kit.rs`) both stand on it; neither reads the other.
//!
//! - the switch: `RUNDR_DIFF=kit`, read once at start ([`on`], [`wanted`]). There is no setting, no command and no row on the Settings page: it is for the owner and for the looks, and it goes with the
//!   vendored viewer;
//! - [`look`]: the colours of the diff, from rundr's palette;
//! - [`highlight`]: syntax colour lexed off the UI thread, for the kit's provider hook;
//! - [`marks`]: what a line carries that the kit has no place for (the seen bar, a note's wash, the cursor's bar, the plus's place) and the kit with no focus outline.

mod highlight;
mod look;
pub mod marks;

pub use highlight::Highlights;
pub use look::diff_look;

/// Whether the switch is on for this run: `RUNDR_DIFF=kit`, read once.
pub fn on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| wanted(std::env::var("RUNDR_DIFF").ok().as_deref()));
    *ON
}

/// What `RUNDR_DIFF` says: the kit's view for `kit`, the vendored one for anything else or nothing.
pub fn wanted(var: Option<&str>) -> bool {
    var == Some("kit")
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn the_switch_is_the_word_kit_and_nothing_else() {
        assert!(wanted(Some("kit")));
        assert!(!wanted(None));
        assert!(!wanted(Some("")));
        assert!(!wanted(Some("old")));
        assert!(!wanted(Some("KIT")));
    }
}
