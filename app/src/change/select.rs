//! The selection of lines a note is written on, pure. It lies inside one hunk (a note is anchored to a hunk and to lines of
//! it), is made by pressing a line number (Shift extends) or from the keyboard (`V`, then `j` and `k`), and is the target
//! of the next note.

/// Lines `anchor` to `head` of hunk `h` of file `f` (the kit's file index, the hunk's index in it, indices into the hunk's
/// lines). `head` is the end that moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub f: u32,
    pub h: u32,
    pub anchor: u32,
    pub head: u32,
}

impl Selection {
    /// A selection of one line.
    pub fn at(f: u32, h: u32, line: u32) -> Selection {
        Selection { f, h, anchor: line, head: line }
    }

    /// First and last line, whichever way it was made.
    pub fn range(&self) -> (u32, u32) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    pub fn contains(&self, f: u32, h: u32, line: u32) -> bool {
        let (a, b) = self.range();
        self.f == f && self.h == h && (a..=b).contains(&line)
    }

    /// A press on the number of line `line` of hunk `h` of file `f`: with Shift, and a selection in the same hunk, the
    /// selection stretches from where it began to that line; otherwise it is that line alone (a selection never crosses
    /// from one hunk into another).
    pub fn press(current: Option<Selection>, f: u32, h: u32, line: u32, shift: bool) -> Selection {
        match current {
            Some(s) if shift && s.f == f && s.h == h => Selection { head: line, ..s },
            _ => Selection::at(f, h, line),
        }
    }

    /// `j` (down) or `k` (up) with a selection: the end that moves goes one line, and stops at the hunk's first and last
    /// line (`lines` of them).
    pub fn moved(self, down: bool, lines: u32) -> Selection {
        let last = lines.saturating_sub(1);
        let head = if down { (self.head + 1).min(last) } else { self.head.saturating_sub(1) };
        Selection { head, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_press_selects_that_line_alone_and_replaces_what_was_selected() {
        let first = Selection::press(None, 0, 1, 4, false);
        assert_eq!(first.range(), (4, 4));
        assert_eq!(Selection::press(Some(first), 0, 1, 7, false), Selection::at(0, 1, 7));
        assert_eq!(Selection::press(Some(first), 2, 0, 4, false), Selection::at(2, 0, 4), "another hunk, another file: a fresh one");
    }

    #[test]
    fn shift_extends_from_where_the_selection_began_in_either_direction_and_only_inside_its_hunk() {
        let s = Selection::at(0, 1, 4);
        let down = Selection::press(Some(s), 0, 1, 7, true);
        assert_eq!(down.range(), (4, 7));
        let up = Selection::press(Some(down), 0, 1, 2, true);
        assert_eq!((up.anchor, up.head, up.range()), (4, 2, (2, 4)), "past the anchor the other way: the anchor stays");
        assert_eq!(Selection::press(Some(s), 0, 2, 7, true), Selection::at(0, 2, 7), "another hunk of the same file starts again");
        assert_eq!(Selection::press(Some(s), 1, 1, 7, true), Selection::at(1, 1, 7), "so does another file");
        assert_eq!(Selection::press(None, 0, 1, 3, true), Selection::at(0, 1, 3), "Shift with nothing selected is a plain press");
    }

    #[test]
    fn j_and_k_move_the_end_one_line_and_stop_at_the_hunk_s_edges() {
        let s = Selection::at(0, 0, 1);
        let two = s.moved(true, 5);
        assert_eq!(two.range(), (1, 2));
        assert_eq!(two.moved(false, 5), s, "back to one line");
        let past = two.moved(false, 5).moved(false, 5);
        assert_eq!((past.anchor, past.head, past.range()), (1, 0, (0, 1)), "k past the anchor stretches the other way");
        assert_eq!(past.moved(false, 5).head, 0, "and stops at the first line");
        let mut end = Selection::at(0, 0, 3);
        for _ in 0..9 {
            end = end.moved(true, 5);
        }
        assert_eq!((end.head, end.range()), (4, (3, 4)), "and at the last");
        assert_eq!(Selection::at(0, 0, 0).moved(true, 1).head, 0, "a hunk of one line");
    }

    #[test]
    fn it_contains_the_lines_between_its_ends_of_its_own_hunk_only() {
        let s = Selection { f: 1, h: 2, anchor: 6, head: 3 };
        assert!([3, 4, 5, 6].iter().all(|i| s.contains(1, 2, *i)));
        assert!(!s.contains(1, 2, 2) && !s.contains(1, 2, 7));
        assert!(!s.contains(0, 2, 4) && !s.contains(1, 1, 4));
    }
}
