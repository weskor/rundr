//! No text of the board's is shown with a line break, a control character or a bidirectional control in it: that is how a title would tear a row or reorder the words around it.

use super::*;

#[test]
fn what_an_agent_wrote_is_one_line_of_plain_characters() {
    let table = [
        ("a title", "a title"),
        ("line1\nline2", "line1 line2"),
        ("line1\r\nline2", "line1  line2"),
        ("tab\there", "tab here"),
        ("paragraph\u{2029}separator\u{2028}here", "paragraph separator here"),
        ("next\u{85}line", "next line"),
        ("bell\u{7}escape\u{1b}[31mred", "bell\u{fffd}escape\u{fffd}[31mred"),
        ("nul\u{0}del\u{7f}c1\u{9b}", "nul\u{fffd}del\u{fffd}c1\u{fffd}"),
        ("rtl override \u{202e}gnp.exe", "rtl override \u{fffd}gnp.exe"),
        ("\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        ("\u{2066}\u{2067}\u{2068}\u{2069}", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        ("naïve – 日本語 🙂", "naïve – 日本語 🙂"),
        ("", ""),
    ];
    for (said, shown) in table {
        assert_eq!(plain(said), shown, "{said:?}");
        assert!(!plain(said).chars().any(|c| c.is_control() || is_bidi(c)), "{said:?}");
    }
}

#[test]
fn a_clean_text_is_not_copied() {
    assert!(matches!(plain("Merged as !142"), Cow::Borrowed(_)));
    assert!(matches!(plain("two\nlines"), Cow::Owned(_)));
}

#[test]
fn a_block_keeps_its_lines_and_indents_every_one_after_the_first() {
    assert_eq!(block("one\ntwo\r\nthree", "    "), "one\n    two\n    three");
    assert_eq!(block("#12  wes\u{1b}[2K", "  "), "#12  wes\u{fffd}[2K");
    assert_eq!(block("", "  "), "");
}
