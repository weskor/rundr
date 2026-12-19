//! How the kit's diff is coloured: OpenCode's look of it (`opencode-code-view/src/diff/view.rs` at `015fd9139`, MIT), from rundr's palette (`opencode_ui::palette::Pal`).
//!
//! What the kit's `DiffLook` carries of what the vendored viewer drew (patches 0018, 0019, 0021), and what it cannot say:
//! - carried: the row, number and bar colours of added and removed lines, the word fill (a changed word keeps its syntax colour: the kit paints a fill behind it and no text colour), the Pierre
//!   colours the palette holds (`syntax_theme`), the faint number of an unchanged line, the separator, the empty side, the hover and the text selection;
//! - not carried: 0021's washes. A selected row takes one fill from the kit, `DiffLook::selected`, whatever the line is, and it replaces the row's tint (a changed line would turn neutral). So that fill is
//!   clear here: the kit still holds the selection (the drag on the numbers, shift-press, `selected_text`) and draws no lift, and `marks::mark_line` lays the lift over the row as the vendored viewer did,
//!   with the row's own red or green under it and the 2 pt accent bar beside the diff's bar. The kit's `hover` is a wash too, the palette's (`Pal::hover`, translucent): the kit lays it over a row under the
//!   pointer and over the cursor's row, and an opaque one (the diff's own `d.hover`) replaces the row's red or green with one grey.

use opencode_ui::palette::{Pal, flat, over};
use rune::Color;
use rune_kit::Kit;
use rune_kit::diff::DiffLook;

pub fn diff_look(p: &Pal, k: &Kit) -> DiffLook {
    let d = &p.diff;
    // The kit's own `border` setter, named as a function: not an element's border (`tokens` would read `.border(` as one).
    // The kit draws a separator's "N unchanged lines" in `faint` (the vendored viewer, in `muted`): `faint` is the palette's where it reads, and no fainter than 4.5:1 on the separator where it is the words.
    // The code's own ink, and the ink of a selected line's number: no fainter than 4.5:1 on a row the person has lifted (a selected line, the cursor's, one with a note: the text's ink at 16 %, as the
    // washes of `marks` stack) of each kind.
    let lifted = [d.add_row, d.del_row, p.code_bg].map(|row| over(row, p.text, 0.16));
    let code_ink = crate::tokens::ensure_all(p.syntax.parameter, p.text, &lifted.map(|row| (row, 4.5)));
    // A line's number stands in the gutter of its row, and the kit lays `hover` over the whole of the cursor's row, gutter and all (where find puts the cursor, where a jump lands), with a note's wash of
    // `marks` over that: no fainter than 4.5:1 there. `faint` is the number of an unchanged line too (4.18:1 on the cursor's row in light before this).
    let under_cursor = |row: Color| over(flat(p.hover, row), p.text, super::marks::LIFT_NOTED);
    let number = |ink: Color, row: Color| crate::tokens::ensure(ink, under_cursor(row), 4.5, p.text);
    let faint = crate::tokens::ensure_all(p.faint, p.text, &[(d.separator, 4.5), (under_cursor(p.code_bg), 4.5)]);
    let look = DiffLook::border(DiffLook::from_kit(k).bg(p.code_bg).text(code_ink).muted(p.muted).faint(faint), p.border);
    look.header(p.bg_base)
        .hover(p.hover)
        .added(d.add_row, d.add_row, d.add_word)
        .added_bar(d.add_bar)
        .added_number(number(d.add_bar, d.add_row))
        .added_count(p.success)
        .removed(d.del_row, d.del_row, d.del_word)
        .removed_bar(d.del_bar)
        .removed_number(number(d.del_bar, d.del_row))
        .removed_count(p.danger)
        .separator(d.separator)
        .empty(d.empty)
        .selected(Color::TRANSPARENT, Color::TRANSPARENT)
        .selection(p.timeline_selection)
        .accent(p.interactive, p.icon_contrast)
}
