//! The one way the window writes a time (`docs/design-system.md`, "Times"). The words ([`ago`], [`until`], [`left`], [`duration`], [`short`], [`full`], [`capitalised`], [`next_change`]) are the kernel's
//! (`rundr_kernel::when`: pure, so the model writes its times with them too) and are re-exported here, so a caller says `rundr_ui::when::ago`. What is drawn is this module's: [`stamp`] is the text
//! element with the words in tabular figures and the full date as its tooltip.

use rune::{Color, El, TextStyle, text};

pub use rundr_kernel::when::*;

/// The time as a text element: [`ago`] in tabular figures in `font` and `ink`, and [`full`] as its tooltip. For a time that has not come, [`stamp_until`].
pub fn stamp(font: TextStyle, ink: Color, at_ms: i64, now_ms: i64) -> El {
    text(ago(at_ms, now_ms)).font(font.features(crate::tokens::ty::TNUM)).color(ink).single_line().help(full(at_ms))
}

/// [`stamp`] for a time that has not come: [`until`] ("in 23 h"), the same tabular figures and the full date as its tooltip.
pub fn stamp_until(font: TextStyle, ink: Color, at_ms: i64, now_ms: i64) -> El {
    text(until(at_ms, now_ms)).font(font.features(crate::tokens::ty::TNUM)).color(ink).single_line().help(full(at_ms))
}
