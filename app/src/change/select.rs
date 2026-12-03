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
    fn it_contains_the_lines_between_its_ends_of_its_own_hunk_only() {
        let s = Selection { f: 1, h: 2, anchor: 6, head: 3 };
        assert!([3, 4, 5, 6].iter().all(|i| s.contains(1, 2, *i)));
        assert!(!s.contains(1, 2, 2) && !s.contains(1, 2, 7));
        assert!(!s.contains(0, 2, 4) && !s.contains(1, 1, 4));
    }
}
