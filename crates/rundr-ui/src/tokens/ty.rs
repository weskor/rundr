//! The type roles (Inter Variable, tracking −0.04 on 13): one voice for chrome, code and prose (`SPEC.md` 1.5). A view says which role a text is, not a size.
//! Retired in chrome: 10.5, 11/440/12, 12/500/18, 12/400/18 and weight 700.

use rune::TextStyle;

pub use opencode_ui::style::{CODE, H1, H2, MD, UI, UI_MED, UI_SMALL};

/// Tabular, lining figures: a count or a time in a column of them does not shift as it changes. Every style a number is set in carries it (letters are unaffected).
pub const TNUM: &str = "'tnum' 1, 'lnum' 1";
/// 12/530/16: sidebar section heads (Spaces, Agents), the count after the name in tabular figures.
pub const SECTION: TextStyle = TextStyle::new(12.0, 530.0).lh(16.0).features(TNUM);
/// 11/530/16, tabular, tracked +0.05: counts, avatar initials, keycaps, badges.
pub const COUNT: TextStyle = TextStyle::new(11.0, 530.0).lh(16.0).tracking(0.05).features(TNUM);
/// [`UI`] and [`UI_SMALL`] for a run that holds a number (a value, a size, a time).
pub const UI_TNUM: TextStyle = UI.features(TNUM);
pub const UI_SMALL_TNUM: TextStyle = UI_SMALL.features(TNUM);
/// 13/440/20: the sentences of a dialog or an empty state.
pub const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);
/// 15/530/20, tracked −0.13: a dialog's title, the empty card's title.
pub const TITLE: TextStyle = TextStyle::new(15.0, 530.0).lh(20.0).tracking(-0.13);

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(s: TextStyle) -> (f32, f32, f32) {
        (s.size, s.weight, s.line_px())
    }

    #[test]
    fn the_chrome_styles_are_opencodes_and_sit_on_a_16_line() {
        assert_eq!(shape(UI), (13.0, 440.0, 16.0));
        assert_eq!(shape(UI_MED), (13.0, 530.0, 16.0));
        assert_eq!(shape(SECTION), (12.0, 530.0, 16.0));
        assert_eq!(shape(UI_SMALL), (12.0, 440.0, 16.0));
        assert_eq!(shape(COUNT), (11.0, 530.0, 16.0));
        assert!(COUNT.features.contains("tnum"), "counts keep their columns");
    }

    #[test]
    fn code_and_prose_are_the_viewers_and_the_dialogs() {
        assert_eq!(shape(CODE), (13.0, 440.0, 20.0));
        assert_eq!(shape(BODY), (13.0, 440.0, 20.0));
        assert_eq!(shape(TITLE), (15.0, 530.0, 20.0));
        assert_eq!((shape(MD).0, shape(H1).0, shape(H2).0), (14.0, 17.0, 15.0));
    }
}
