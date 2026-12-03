//! An edge's label as a chip: the shapes it can take (one line, or wrapped onto two or three) and the one a direction draws it in. The
//! chip's place is the layout's: an item in the band of the gap in the middle of its edge, whose line passes behind it (the chip has
//! an opaque fill, so the line does not strike through its words).

use super::{EDGE_LABEL_PAD, SMALL_ADV};

/// A chip's line height and the padding above and below its lines, in points.
const LINE_H: f32 = 16.0;
const PAD_Y: f32 = 2.0;
/// The longest line a chip is wrapped to when it is drawn along the ranks (left to right: a chip's width is the room it takes in
/// the gap) and across them (top to bottom), in characters.
const ALONG_CHARS: usize = 16;
const ACROSS_CHARS: usize = 26;

/// A label as drawn: its words on lines, and the chip's size at full scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub lines: Vec<String>,
    pub size: [f32; 2],
}

fn chip_of(lines: Vec<String>) -> Chip {
    let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let size = [widest * SMALL_ADV + 2.0 * EDGE_LABEL_PAD, lines.len() as f32 * LINE_H + 2.0 * PAD_Y];
    Chip { lines, size }
}

/// `words` on `n` lines with the widest as short as it can be (the first of the splits that do it).
fn split(words: &[&str], n: usize) -> Vec<String> {
    fn width(words: &[&str]) -> usize {
        words.iter().map(|w| w.chars().count()).sum::<usize>() + words.len().saturating_sub(1)
    }
    // Best (widest line, where each line ends) for `words[from..]` on `n` lines, by recursion over where the next line ends.
    fn best(words: &[&str], from: usize, n: usize) -> (usize, Vec<usize>) {
        if n == 1 {
            return (width(&words[from..]), vec![words.len()]);
        }
        let mut found: Option<(usize, Vec<usize>)> = None;
        for end in from + 1..=words.len() - (n - 1) {
            let (w, mut rest) = best(words, end, n - 1);
            let w = w.max(width(&words[from..end]));
            if found.as_ref().is_none_or(|(b, _)| w < *b) {
                rest.insert(0, end);
                found = Some((w, rest));
            }
        }
        found.unwrap_or((width(&words[from..]), vec![words.len()]))
    }
    let (_, ends) = best(words, 0, n);
    let mut out = Vec::with_capacity(n);
    let mut from = 0;
    for end in ends {
        out.push(words[from..end].join(" "));
        from = end;
    }
    out
}

/// The shapes `text` can take, fewest lines first: one line, two (when it has two words), three (when it has three and is long).
/// Never cut: the words of every shape are the text's words.
pub fn variants(text: &str) -> Vec<Chip> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let chars = words.join(" ").chars().count();
    let mut out = vec![chip_of(vec![words.join(" ")])];
    if words.len() >= 2 {
        out.push(chip_of(split(&words, 2)));
    }
    if words.len() >= 3 && chars > ACROSS_CHARS {
        out.push(chip_of(split(&words, 3)));
    }
    out
}

/// The shape of `shapes` a direction draws: the one with the fewest lines whose longest line is within the chars it allows, else the
/// narrowest. Along the ranks (`along`: left to right) a chip's width is room it takes between two ranks, so it is held narrower.
pub fn pick(shapes: &[Chip], along: bool) -> &Chip {
    let room = (if along { ALONG_CHARS } else { ACROSS_CHARS }) as f32 * SMALL_ADV + 2.0 * EDGE_LABEL_PAD;
    shapes.iter().find(|c| c.size[0] <= room).unwrap_or_else(|| shapes.iter().min_by(|a, b| a.size[0].total_cmp(&b.size[0])).expect("a label has a shape"))
}
