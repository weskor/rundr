//! The split layout as a presentation of the same rows, pure. Review's model is one list of [`super::rows::Row`]s over the kit's files
//! and hunks; a line of it is named by its file, its hunk and its index in the hunk's lines. The split layout changes nothing of that
//! naming: it only sets a removed line beside the added line it was replaced by, so the two share one row, and a row names the pair by
//! one of the two (its anchor: the added line, the new side, or the one line a row has).
//!
//! Which lines share a row is the kit's own pairing (`Line::pair`, which is what puts the word marks on both), except where "hide
//! whitespace changes" is on: a removed and an added line that differ in whitespace only are paired by that rule
//! ([`rundr_explain::whitespace`]), so the pair shows as one untinted row, and the kit's partners of those two lines are left alone on
//! rows of their own. A file with one side only (added or deleted) has no split: it is drawn in the unified layout, as the kit's
//! `single_column` does.
//!
//! The hunk's rows are in the order of its lines, a pair standing where its removed line is: `-a -b -c +A +B` is the rows `a|A`, `b|B`,
//! `c|` and every line of the hunk is on exactly one row.

use rundr_explain::whitespace::Ws;
use rune_kit::diff::{FileDiff, Hunk, LineKind};

pub use rune_kit::diff::Side;

/// The lines on a split row, by their index in the hunk: the old half's and the new half's. An unchanged line is on both halves (the
/// same index); a pure removal has no new half and a pure addition no old one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub old: Option<u32>,
    pub new: Option<u32>,
}

impl Pair {
    /// The line a row is named by: the new half's, else the old's.
    pub fn anchor(self) -> u32 {
        self.new.or(self.old).unwrap_or(0)
    }

    /// The line on `side`.
    pub fn on(self, side: Side) -> Option<u32> {
        match side {
            Side::Old => self.old,
            Side::New => self.new,
        }
    }

    /// Whether the row holds a removed line beside an added one (two lines, not the one an unchanged line is on both halves).
    pub fn is_change(self) -> bool {
        matches!((self.old, self.new), (Some(o), Some(n)) if o != n)
    }

    /// The row's distinct lines: its old half's, then its new half's when that is another line.
    pub fn lines(self) -> impl Iterator<Item = u32> {
        let second = self.new.filter(|n| Some(*n) != self.old);
        self.old.into_iter().chain(second)
    }
}

/// For each file that is drawn split, each hunk's lines' partners: the line a changed line shares its row with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mates {
    files: Vec<Option<Vec<Vec<Option<u32>>>>>,
}

impl Mates {
    /// The partners of every file of `files`. `ws`, with "hide whitespace changes" on, is what each line is under that option, by file and
    /// hunk (see [`super::rows::classify_kit`]). A file with one side only has none: it is not drawn split.
    pub fn build(files: &[FileDiff], ws: Option<&[Vec<Vec<Ws>>]>) -> Mates {
        let table = |f: usize, file: &FileDiff| {
            if file.sole_side().is_some() {
                return None;
            }
            let of = |h: usize| ws.and_then(|w| w.get(f)).and_then(|hunks| hunks.get(h)).map_or(&[][..], Vec::as_slice);
            Some(file.hunks.iter().enumerate().map(|(h, hunk)| hunk_mates(hunk, of(h))).collect())
        };
        Mates { files: files.iter().enumerate().map(|(f, file)| table(f, file)).collect() }
    }

    /// Whether file `f` is drawn split.
    pub fn splits(&self, f: usize) -> bool {
        self.files.get(f).is_some_and(Option::is_some)
    }

    /// The line that shares a row with line `i` of hunk `h` of file `f`.
    pub fn mate(&self, f: usize, h: usize, i: usize) -> Option<u32> {
        self.files.get(f)?.as_ref()?.get(h)?.get(i).copied().flatten()
    }

    /// The rows of hunk `h` of file `f`, in order: each line once. `hunk` is that hunk.
    pub fn rows(&self, hunk: &Hunk, f: usize, h: usize) -> Vec<Pair> {
        let Some(mates) = self.files.get(f).and_then(Option::as_ref).and_then(|hunks| hunks.get(h)) else {
            return (0..hunk.lines.len() as u32).map(|i| row_of(hunk, &[], i)).collect();
        };
        (0..hunk.lines.len() as u32).filter(|&i| !is_second(mates, i)).map(|i| row_of(hunk, mates, i)).collect()
    }

    /// The row line `i` of hunk `h` of file `f` is on (whichever of its two lines `i` is).
    pub fn pair(&self, hunk: &Hunk, f: usize, h: usize, i: u32) -> Pair {
        let mates = self.files.get(f).and_then(Option::as_ref).and_then(|hunks| hunks.get(h)).map_or(&[][..], Vec::as_slice);
        row_of(hunk, mates, i)
    }
}

/// Whether line `i` stands on the row of a partner before it, so it is not where a row starts.
fn is_second(mates: &[Option<u32>], i: u32) -> bool {
    mates.get(i as usize).copied().flatten().is_some_and(|p| p < i)
}

/// The row line `i` is on, from the hunk's partners.
fn row_of(hunk: &Hunk, mates: &[Option<u32>], i: u32) -> Pair {
    let Some(line) = hunk.lines.get(i as usize) else { return Pair { old: None, new: None } };
    let mate = mates.get(i as usize).copied().flatten();
    match (line.kind, mate) {
        (LineKind::Context, _) => Pair { old: Some(i), new: Some(i) },
        (LineKind::Removed, None) => Pair { old: Some(i), new: None },
        (LineKind::Added, None) => Pair { old: None, new: Some(i) },
        (LineKind::Removed, Some(j)) => Pair { old: Some(i), new: Some(j) },
        (LineKind::Added, Some(j)) => Pair { old: Some(j), new: Some(i) },
    }
}

/// Which line each line of `hunk` is beside: the kit's pairs, with the whitespace-only pairs of `ws` (empty: none) taking over from them.
fn hunk_mates(hunk: &Hunk, ws: &[Ws]) -> Vec<Option<u32>> {
    let mut mates: Vec<Option<u32>> = hunk.lines.iter().map(|l| l.pair.map(|p| p as u32)).collect();
    let paired = |i: usize| matches!(ws.get(i), Some(Ws::Pair(_)));
    // A line the whitespace rule pairs elsewhere frees the partner the kit gave it.
    for i in (0..mates.len()).filter(|&i| paired(i)) {
        if let Some(old) = mates[i]
            && mates.get(old as usize).copied().flatten() == Some(i as u32)
        {
            mates[old as usize] = None;
        }
    }
    for (i, w) in ws.iter().enumerate().take(mates.len()) {
        if let Ws::Pair(p) = w {
            mates[i] = Some(*p);
        }
    }
    // Only a removed line beside an added one is a pair: whatever the kit's data says, the partner has to say the same.
    for i in 0..mates.len() {
        if let Some(j) = mates[i]
            && (mates.get(j as usize).copied().flatten() != Some(i as u32) || hunk.lines.get(j as usize).map(|l| l.kind) == Some(hunk.lines[i].kind) || hunk.lines[i].kind == LineKind::Context)
        {
            mates[i] = None;
        }
    }
    mates
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::diff::parse;

    /// A hunk with a changed pair, a longer run (three removed lines, two added), a pure addition, a pure removal and unchanged lines.
    const PATCH: &str = "\
diff --git a/a.rs b/a.rs
index 1111111..2222222 100644
--- a/a.rs
+++ b/a.rs
@@ -1,12 +1,11 @@ fn main()
 keep
-let a = 1;
+let a = 2;
 mid
-first();
-second();
-third();
+first(1);
+second(2);
 gap
+only added
 gap2
-only removed
 end
";

    fn first_hunk() -> (FileDiff, Mates) {
        let files = parse(PATCH);
        let mates = Mates::build(&files, None);
        (files[0].clone(), mates)
    }

    fn row(old: Option<u32>, new: Option<u32>) -> Pair {
        Pair { old, new }
    }

    #[test]
    fn a_removed_line_shares_its_row_with_the_added_line_the_kit_paired_it_with_and_the_rest_stand_alone() {
        let (file, mates) = first_hunk();
        let hunk = &file.hunks[0];
        let text = |i: u32| hunk.lines[i as usize].text.as_str();
        let rows = mates.rows(hunk, 0, 0);
        let shown: Vec<(Option<&str>, Option<&str>)> = rows.iter().map(|r| (r.old.map(text), r.new.map(text))).collect();
        assert_eq!(
            shown,
            [
                (Some("keep"), Some("keep")),
                (Some("let a = 1;"), Some("let a = 2;")),
                (Some("mid"), Some("mid")),
                (Some("first();"), Some("first(1);")),
                (Some("second();"), Some("second(2);")),
                (Some("third();"), None),
                (Some("gap"), Some("gap")),
                (None, Some("only added")),
                (Some("gap2"), Some("gap2")),
                (Some("only removed"), None),
                (Some("end"), Some("end")),
            ],
            "context on both halves, a pair on one row, a pure removal has no new half and a pure addition no old one"
        );
        assert!(rows[1].is_change() && !rows[0].is_change() && !rows[5].is_change() && !rows[7].is_change());
    }

    #[test]
    fn every_line_of_the_hunk_is_on_exactly_one_row_and_a_row_is_named_by_its_new_line() {
        let (file, mates) = first_hunk();
        let hunk = &file.hunks[0];
        let rows = mates.rows(hunk, 0, 0);
        let mut seen: Vec<u32> = rows.iter().flat_map(|r| r.lines()).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..hunk.lines.len() as u32).collect::<Vec<_>>(), "the unified lines, each once");
        for r in &rows {
            let anchor = r.anchor();
            assert_eq!(Some(anchor), r.new.or(r.old));
            assert_eq!(mates.pair(hunk, 0, 0, anchor), *r, "the row an anchor names is that row");
            // The other half's line finds the same row.
            for line in r.lines() {
                assert_eq!(mates.pair(hunk, 0, 0, line), *r, "line {line} is on the row {r:?}");
            }
        }
    }

    #[test]
    fn a_cell_maps_back_to_the_hunk_and_line_it_shows() {
        let (file, mates) = first_hunk();
        let hunk = &file.hunks[0];
        let rows = mates.rows(hunk, 0, 0);
        let pair = rows[1];
        let (old, new) = (pair.on(Side::Old).unwrap(), pair.on(Side::New).unwrap());
        assert_eq!((hunk.lines[old as usize].text.as_str(), hunk.lines[new as usize].text.as_str()), ("let a = 1;", "let a = 2;"));
        assert_eq!((hunk.lines[old as usize].kind, hunk.lines[new as usize].kind), (LineKind::Removed, LineKind::Added));
        assert_eq!((mates.mate(0, 0, old as usize), mates.mate(0, 0, new as usize)), (Some(new), Some(old)));
        // An unchanged line is on both halves by one index.
        assert_eq!((rows[0].on(Side::Old), rows[0].on(Side::New)), (Some(0), Some(0)));
        assert_eq!(rows[0].lines().count(), 1);
        // A pure removal has nothing on the new half.
        assert_eq!(rows[5].on(Side::New), None);
        assert_eq!(mates.mate(0, 0, rows[5].old.unwrap() as usize), None);
    }

    /// Reindented lines, a changed one among them, and a blank one.
    const WS_PATCH: &str = "\
diff --git a/w.rs b/w.rs
index 1111111..2222222 100644
--- a/w.rs
+++ b/w.rs
@@ -1,5 +1,5 @@
 keep
-a();
-b();
-c();
+    a();
+    b();
+    c(1);
 end
";

    #[test]
    fn with_whitespace_hidden_a_whitespace_only_pair_is_one_row_and_the_real_change_keeps_its_own() {
        let files = parse(WS_PATCH);
        let ws: Vec<Vec<Vec<Ws>>> = files.iter().map(|f| f.hunks.iter().map(super::super::rows::classify_kit).collect()).collect();
        let hunk = &files[0].hunks[0];
        let text = |i: Option<u32>| i.map(|i| hunk.lines[i as usize].text.trim().to_owned());
        let shown = |mates: &Mates| mates.rows(hunk, 0, 0).iter().map(|r| (text(r.old), text(r.new))).collect::<Vec<_>>();
        let plain = shown(&Mates::build(&files, None));
        assert_eq!(plain[1], (Some("a();".into()), Some("a();".into())), "by the kit's pairing a pair is in order");
        let quiet = shown(&Mates::build(&files, Some(&ws)));
        assert_eq!(quiet[1], (Some("a();".into()), Some("a();".into())));
        assert_eq!(quiet[2], (Some("b();".into()), Some("b();".into())));
        assert_eq!(quiet[3], (Some("c();".into()), Some("c(1);".into())), "a real change stays a changed pair");
        assert_eq!(quiet.len(), 5);
    }

    #[test]
    fn a_whitespace_pair_that_the_kit_paired_otherwise_takes_over_and_frees_the_lines_it_left() {
        // The kit pairs the lines by position (x with `  y`, y with a); the whitespace rule pairs y with `  y`.
        let patch = "\
diff --git a/p.rs b/p.rs
index 1111111..2222222 100644
--- a/p.rs
+++ b/p.rs
@@ -1,2 +1,2 @@
-x
-y
+  y
+a
";
        let files = parse(patch);
        let hunk = &files[0].hunks[0];
        let ws: Vec<Vec<Vec<Ws>>> = vec![vec![super::super::rows::classify_kit(hunk)]];
        let rows = Mates::build(&files, Some(&ws)).rows(hunk, 0, 0);
        let names: Vec<(Option<&str>, Option<&str>)> = rows.iter().map(|r| (r.old.map(|i| hunk.lines[i as usize].text.as_str()), r.new.map(|i| hunk.lines[i as usize].text.as_str()))).collect();
        assert_eq!(names, [(Some("x"), None), (Some("y"), Some("  y")), (None, Some("a"))], "y|  y is the pair; x and a are alone");
        let mut all: Vec<u32> = rows.iter().flat_map(|r| r.lines()).collect();
        all.sort_unstable();
        assert_eq!(all, [0, 1, 2, 3]);
    }

    #[test]
    fn a_file_with_one_side_has_no_split_and_its_rows_are_one_line_each() {
        let patch = "\
diff --git a/n.rs b/n.rs
new file mode 100644
index 0000000..2222222
--- /dev/null
+++ b/n.rs
@@ -0,0 +1,2 @@
+one
+two
";
        let files = parse(patch);
        let mates = Mates::build(&files, None);
        assert!(!mates.splits(0), "an added file is drawn in the unified layout");
        assert_eq!(mates.rows(&files[0].hunks[0], 0, 0), [row(None, Some(0)), row(None, Some(1))]);
        let both = parse(PATCH);
        assert!(Mates::build(&both, None).splits(0));
    }
}
