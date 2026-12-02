//! What a decision about typing reads off a terminal: its text rows, the same with the faint cells blank (a placeholder is not what someone typed), the alternate screen, bracketed paste, the
//! cursor and whether the viewport is scrolled back. Taking one is read-only.

use rundr_term::{Terminal, snapshot_of};

#[test]
fn a_core_paint_gives_the_text_with_faint_cells_blank_the_modes_and_the_cursor() {
    // What a core paints a new viewer: the modes, then the screen (a prompt with a faint placeholder), then the cursor.
    let paint = b"\x1b[?2004h\x1b[H\x1b[2J\xE2\x95\xAD\xE2\x94\x80\xE2\x94\x80\xE2\x94\x80\xE2\x95\xAE\r\n> \x1b[2mTry it\x1b[22m\r\n\x1b[2;3H";
    let s = snapshot_of(paint, 40, 6);
    assert_eq!(s.cols, 40);
    assert_eq!(s.lines.len(), 6);
    assert_eq!(s.lines[0].text, "╭───╮");
    assert_eq!((s.lines[1].text.as_str(), s.lines[1].solid.as_str()), ("> Try it", ">"), "the faint placeholder is text, and not solid");
    assert!(s.paste && !s.alt && !s.scrolled);
    assert_eq!(s.cursor, Some((2, 1)), "column 3, row 2, counted from zero");
}

#[test]
fn the_alternate_screen_and_bracketed_paste_off_are_seen() {
    let s = snapshot_of(b"\x1b[?1049h\x1b[H\x1b[2Jalt screen app\r\nline two", 30, 5);
    assert!(s.alt && !s.paste);
    assert_eq!(s.lines[0].text, "alt screen app");
    let main = snapshot_of(b"\x1b[?1049h\x1b[?1049lback on the main screen", 30, 5);
    assert!(!main.alt, "leaving the alternate screen is seen");
}

#[test]
fn rows_are_trimmed_at_the_end_and_wide_characters_are_one_cell() {
    let s = snapshot_of("a   \r\n\u{4f60}\u{597d}  x".as_bytes(), 20, 3);
    assert_eq!(s.lines[0].text, "a");
    assert_eq!(s.lines[1].text, "\u{4f60}\u{597d}  x");
}

#[test]
fn a_viewport_scrolled_back_is_not_the_live_screen_and_a_snapshot_changes_nothing() {
    let term = Terminal::new(Default::default());
    term.resize(30, 4);
    let lines: String = (1..=12).map(|n| format!("line {n}\r\n")).collect();
    term.write(lines.as_bytes());
    let live = term.snapshot();
    assert!(!live.scrolled);
    assert_eq!(live.lines.iter().rev().find(|l| !l.text.is_empty()).map(|l| l.text.as_str()), Some("line 12"));
    term.scroll_viewport(-3);
    let back = term.snapshot();
    assert!(back.scrolled, "the person scrolled back: what shows is history");
    assert_ne!(back.lines, live.lines);
    // Taking a snapshot did not move the viewport: still scrolled back, and back at the bottom when the person goes there.
    assert!(term.snapshot().scrolled);
    term.scroll_to_bottom();
    assert_eq!(term.snapshot(), live);
}
