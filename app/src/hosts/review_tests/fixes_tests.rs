//! Slice 2a, the polish the second round left: what can be read back from the elements of a frame (the tabs' gap, the
//! hairline, the cards' padding, "Show all" under its text, the `⋯` of a note and its menu, the ghost button, the file header's chevron, the colours of the
//! inks) and what the palette's inks measure under the WCAG ratio. What only a picture shows (the fold's text, the find bar's fill, a rule at scale 1) is in
//! `app/tests/next.rs`.

use rundr_feature_review::cards::preview;

// ---- 1. the tabs ---------------------------------------------------------------------------------------------------------------------------

// ---- 2. the hairline -----------------------------------------------------------------------------------------------------------------------

// ---- 6. the cards' padding ------------------------------------------------------------------------------------------------------------------

// ---- 7. "Show all" ---------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_long_note_is_shown_by_whole_blocks_and_a_block_that_does_not_fit_is_cut_at_a_word_or_a_line() {
    // Whole blocks while they fit in three lines: the first paragraph, and not the fenced code after it.
    let body = "Do we still need `old_len`?\n\n```rust\nSome(Header { old_start })\n```";
    assert_eq!(preview(body), "Do we still need `old_len`?");
    // Two short paragraphs fit in three lines (a blank one counts), a third does not.
    assert_eq!(preview("one\n\ntwo\n\nthree"), "one\n\ntwo");
    // One paragraph longer than 280 characters is cut at a space, and says so.
    let long = "word ".repeat(120);
    let cut = preview(&long);
    assert!(cut.chars().count() <= 281 && cut.ends_with('\u{2026}') && !cut.contains("\u{2026} "), "{cut:?}");
    assert!(cut.trim_end_matches('\u{2026}').trim_end().split(' ').all(|w| w == "word"), "cut between words: {cut:?}");
    // A fenced block of many lines: its first three, and the fence closed again, so what the card draws is a whole code block.
    let code = format!("```rust\n{}```", (1..=9).map(|i| format!("line {i}\n")).collect::<String>());
    assert_eq!(preview(&code), "```rust\nline 1\nline 2\nline 3\n```");
    // A paragraph of several lines is cut at its third, with an ellipsis.
    assert_eq!(preview("a\nb\nc\nd\ne"), "a\nb\nc\u{2026}");
}

// ---- 8. the note's `⋯` ----------------------------------------------------------------------------------------------------------------------

// ---- 9. the empty state's button ----------------------------------------------------------------------------------------------------------------

// ---- 11. the file header's chevron ----------------------------------------------------------------------------------------------------------------

// ---- 4 and 10. contrast ----------------------------------------------------------------------------------------------------------------------

