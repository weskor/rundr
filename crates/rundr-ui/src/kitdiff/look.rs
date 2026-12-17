//! How the kit's diff is coloured: OpenCode's look of it (`opencode-code-view/src/diff/view.rs` at `015fd9139`, MIT), from rundr's palette (`opencode_ui::palette::Pal`).
//!
//! What the kit's `DiffLook` carries of what the vendored viewer drew (patches 0018, 0019, 0021), and what it cannot say:
//! - carried: the row, number and bar colours of added and removed lines, the word fill (a changed word keeps its syntax colour: the kit paints a fill behind it and no text colour), the Pierre
//!   colours the palette holds (`syntax_theme`), the faint number of an unchanged line, the separator, the empty side, the hover and the text selection;
//! - not carried: 0021's washes. A line a note is on and the line the cursor is on take one fill, `DiffLook::selected`, whatever the line is (the vendored viewer lifted the row's own tint, so a changed
//!   line stayed green or red); here they are the neutral lift of the code's ground, which paints over the green or red of a changed line. 0021's accent bar in the number cell of a selected line, and
//!   the accent bar of a held range, are not there either.

use opencode_ui::palette::{Pal, over};
use rune_kit::Kit;
use rune_kit::diff::DiffLook;

pub fn diff_look(p: &Pal, k: &Kit) -> DiffLook {
    let d = &p.diff;
    // The kit's own `border` setter, named as a function: not an element's border (`tokens` would read `.border(` as one).
    // The kit draws a separator's "N unchanged lines" in `faint` (the vendored viewer, in `muted`): `faint` is the palette's where it reads, and no fainter than 4.5:1 on the separator where it is the words.
    let faint = crate::tokens::ensure(p.faint, d.separator, 4.5, p.text);
    let look = DiffLook::border(DiffLook::from_kit(k).bg(p.code_bg).text(p.syntax.parameter).muted(p.muted).faint(faint), p.border);
    look.header(p.bg_base)
        .hover(d.hover)
        .added(d.add_row, d.add_row, d.add_word)
        .added_bar(d.add_bar)
        .added_number(d.add_bar)
        .added_count(p.success)
        .removed(d.del_row, d.del_row, d.del_word)
        .removed_bar(d.del_bar)
        .removed_number(d.del_bar)
        .removed_count(p.danger)
        .separator(d.separator)
        .empty(d.empty)
        .selected(over(p.code_bg, p.text, 0.08), over(p.code_bg, p.text, 0.12))
        .selection(p.timeline_selection)
        .accent(p.interactive, p.icon_contrast)
}
