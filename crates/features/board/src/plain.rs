//! What the page does to every text it did not write (a title, a hold's reason, an outcome, a label, a profile, a branch, a file name, a name): it is shown as one line of plain characters. The board is
//! written by agents and by other people's machines, so a text may hold a line break that tears a one-line row, a control character a terminal or a font would act on, or a bidirectional override
//! that reorders the words around it ("Trojan Source"). [`plain`] is the one function every such text goes through.

use std::borrow::Cow;

/// What stands for a control character or a bidirectional control that is not shown.
pub const REPLACEMENT: char = '\u{fffd}';

fn is_break(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\t' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn is_bidi(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `text` as one line: line breaks (and tabs) are spaces, every other control character and the bidirectional controls U+202A to U+202E and U+2066 to U+2069 are [`REPLACEMENT`]. A text that
/// has none is not copied.
pub fn plain(text: &str) -> Cow<'_, str> {
    if !text.chars().any(|c| c.is_control() || is_bidi(c) || is_break(c)) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.chars().map(|c| if is_break(c) { ' ' } else if c.is_control() || is_bidi(c) { REPLACEMENT } else { c }).collect())
}

#[cfg(test)]
#[path = "plain_tests.rs"]
mod tests;
