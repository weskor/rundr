//! The type roles (Inter Variable, tracking −0.04 on 13): one voice for chrome, code and prose (`SPEC.md` 1.5). A view says which role a text is, not a size: no size, weight, line height or
//! tracking is set outside this file (the `tokens` guardrail counts it). Two weights in chrome (440, 530), 600 for headings; a row's height is the row's, never its text's line height.
//! Retired: 10.5, 11/440/12, 11/440/14, 11/450/14, 11/530/11, 12/400/18, 12/500/18, 12/500/28, 12/440/20, 13/400/24, weights 400, 420, 450, 500, 520, 560 and 700.

use rune::TextStyle;
use rune_kit::Type;

pub use opencode_ui::style::{CODE, H1, H2, MD, UI, UI_MED, UI_SMALL};
/// 13/440/20 and 13/530/20, tracked −0.04 (OpenCode's `text-13` on its large line): the sentences of a dialog, a page or an empty state.
pub use opencode_ui::widgets::{BODY, BODY_MED};

/// Tabular, lining figures: a count or a time in a column of them does not shift as it changes. Every style a number is set in carries it (letters are unaffected).
pub const TNUM: &str = "'tnum' 1, 'lnum' 1";
/// 12/530/16: sidebar section heads (Spaces, Agents), the count after the name in tabular figures; a small label and a group's name.
pub const SECTION: TextStyle = TextStyle::new(12.0, 530.0).lh(16.0).features(TNUM);
/// 11/530/16, tabular, tracked +0.05: counts, status letters, avatar initials, keycaps, badges.
pub const COUNT: TextStyle = TextStyle::new(11.0, 530.0).lh(16.0).tracking(0.05).features(TNUM);
/// 11/440/16, tabular, tracked +0.05: a caption, a chip's words, a figure beside a name (adds and removes, a step's phases).
pub const SMALL: TextStyle = TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features(TNUM);
/// [`SECTION`] and [`SMALL`] for a run that holds a name (a space's, a folder's, a program's): the tabular feature widens the hyphen of "herdr-core" into a gap, so a name is drawn without it.
pub const SECTION_NAME: TextStyle = SECTION.features("'lnum' 1");
pub const SMALL_NAME: TextStyle = SMALL.features("'lnum' 1");
/// 12/440/18: a hint, a note or a caption that wraps (a dialog's help line, a field's explanation, a card's detail).
pub const NOTE: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0);
/// [`UI`] and [`UI_SMALL`] for a run that holds a number (a value, a size, a time).
pub const UI_TNUM: TextStyle = UI.features(TNUM);
pub const UI_SMALL_TNUM: TextStyle = UI_SMALL.features(TNUM);
/// 15/530/20, tracked −0.13: a dialog's title, the empty card's title, a page's item title.
pub const TITLE: TextStyle = TextStyle::new(15.0, 530.0).lh(20.0).tracking(-0.13);
/// 12/440/16 in the code font: a path, a hash, a signature, a short piece of code or a code block inside the chrome.
pub const MONO: TextStyle = TextStyle::new(12.0, 440.0).mono().lh(16.0);
/// 13/440/16 in the code font: the name in a node of a drawn diagram (a node's box is 16 a line).
pub const MONO_NODE: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(16.0);
/// 13/440/24 in the code font: a line of the kit's diff (`rune_kit::diff::DiffView::code_font`; its rows are 24 pt).
pub const CODE_ROW: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(24.0);

/// A style for the weights probe (`rundr_ui::fonts::weights`), the one place a weight is a variable: [`BODY`] in `weight`.
pub const fn weighed(weight: f32) -> TextStyle {
    TextStyle { weight, ..BODY }
}

/// The kit's own scale (`Kit::ty`, which every kit widget and `k.ty.*` reads) set to the roles above, so a widget of the kit draws in a role and not in the kit's own sizes.
pub const fn kit() -> Type {
    Type {
        ui: BODY,
        ui_medium: BODY_MED,
        ui_compact: UI,
        small: SMALL,
        small_medium: COUNT,
        body: MD,
        body_medium: TITLE,
        text_small: BODY,
        text_small_medium: BODY_MED,
        text_xsmall: NOTE,
        text_xsmall_medium: SECTION,
        mono: MONO,
    }
}

/// The type the kit's tab sets its title in: the kit's compact UI type in its medium weight with no tracking (`rune:crates/rune-kit/src/shell/tab_strip/tab.rs`, `title`), which `tab_width` measures.
pub fn tab_title(k: &rune_kit::Kit) -> TextStyle {
    TextStyle { weight: k.ty.ui_medium.weight, tracking: 0.0, ..k.ty.ui_compact }
}
