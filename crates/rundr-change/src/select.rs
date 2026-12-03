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

    /// `j` (down) or `k` (up) with a selection: the end that moves goes one line, and stops at the hunk's first and last
    /// line (`lines` of them).
    pub fn moved(self, down: bool, lines: u32) -> Selection {
        let last = lines.saturating_sub(1);
        let head = if down { (self.head + 1).min(last) } else { self.head.saturating_sub(1) };
        Selection { head, ..self }
    }
}
