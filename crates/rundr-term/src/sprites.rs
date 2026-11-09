//! Box drawing and block characters drawn as shapes that fill their cell
//! exactly, as Ghostty does. Font glyphs for these rarely span the whole
//! cell, so tables get gaps between rows and block art gets seams.
//!
//! Lines and blocks come out as device-pixel rectangles; powerline separators
//! and the record dot, whose edges aren't axis-aligned, as a coverage mask of
//! the cell.

/// Per direction (up, right, down, left): 0 none, 1 light, 2 heavy, 3 double.
fn lines(c: char) -> Option<[u8; 4]> {
    const LIGHT_HEAVY: &str = "\
        0101 0202 1010 2020 0101 0202 1010 2020 0101 0202 1010 2020 \
        0110 0210 0120 0220 0011 0012 0021 0022 1100 1200 2100 2200 \
        1001 1002 2001 2002 1110 1210 2110 1120 2120 2210 1220 2220 \
        1011 1012 2011 1021 2021 2012 1022 2022 0111 0112 0211 0212 \
        0121 0122 0221 0222 1101 1102 1201 1202 2101 2102 2201 2202 \
        1111 1112 1211 1212 2111 1121 2121 2112 2211 1122 1221 2212 \
        1222 2122 2221 2222 0101 0202 1010 2020";
    const DOUBLE: &str = "\
        0303 3030 0310 0130 0330 0013 0031 0033 1300 3100 3300 1003 \
        3001 3003 1310 3130 3330 1013 3031 3033 0313 0131 0333 1303 \
        3101 3303 1313 3131 3333 0110 0011 1001 1100";
    const SINGLES: &str = "0001 1000 0100 0010 0002 2000 0200 0020 0201 1020 0102 2010";
    let code = c as u32;
    let (table, base) = match code {
        0x2500..=0x254F => (LIGHT_HEAVY, 0x2500),
        0x2550..=0x2570 => (DOUBLE, 0x2550),
        0x2574..=0x257F => (SINGLES, 0x2574),
        _ => return None,
    };
    let word = table.split_whitespace().nth((code - base) as usize)?;
    let mut out = [0u8; 4];
    for (o, b) in out.iter_mut().zip(word.bytes()) {
        *o = b - b'0';
    }
    Some(out)
}

/// Rectangles in cell fractions (x0, y0, x1, y1) and an alpha, for block elements.
fn blocks(c: char) -> Option<(Vec<[f32; 4]>, f32)> {
    let e = 1.0 / 8.0;
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| [x0, y0, x1, y1];
    let quads = |ul: bool, ur: bool, ll: bool, lr: bool| {
        let mut v = Vec::new();
        if ul { v.push(r(0.0, 0.0, 0.5, 0.5)) }
        if ur { v.push(r(0.5, 0.0, 1.0, 0.5)) }
        if ll { v.push(r(0.0, 0.5, 0.5, 1.0)) }
        if lr { v.push(r(0.5, 0.5, 1.0, 1.0)) }
        v
    };
    Some(match c {
        '▀' => (vec![r(0.0, 0.0, 1.0, 0.5)], 1.0),
        '▁'..='█' => {
            let n = (c as u32 - '▁' as u32 + 1) as f32;
            (vec![r(0.0, 1.0 - n * e, 1.0, 1.0)], 1.0)
        }
        '▉'..='▏' => {
            let n = (8 - (c as u32 - '▉' as u32 + 1)) as f32;
            (vec![r(0.0, 0.0, n * e, 1.0)], 1.0)
        }
        '▐' => (vec![r(0.5, 0.0, 1.0, 1.0)], 1.0),
        '░' => (vec![r(0.0, 0.0, 1.0, 1.0)], 0.25),
        '▒' => (vec![r(0.0, 0.0, 1.0, 1.0)], 0.5),
        '▓' => (vec![r(0.0, 0.0, 1.0, 1.0)], 0.75),
        '▔' => (vec![r(0.0, 0.0, 1.0, e)], 1.0),
        '▕' => (vec![r(1.0 - e, 0.0, 1.0, 1.0)], 1.0),
        '▖' => (quads(false, false, true, false), 1.0),
        '▗' => (quads(false, false, false, true), 1.0),
        '▘' => (quads(true, false, false, false), 1.0),
        '▙' => (quads(true, false, true, true), 1.0),
        '▚' => (quads(true, false, false, true), 1.0),
        '▛' => (quads(true, true, true, false), 1.0),
        '▜' => (quads(true, true, false, true), 1.0),
        '▝' => (quads(false, true, false, false), 1.0),
        '▞' => (quads(false, true, true, false), 1.0),
        '▟' => (quads(false, true, true, true), 1.0),
        _ => return None,
    })
}

/// ⏺ (Claude Code marks every step with it): few terminal fonts have it, and
/// the fallback may draw nothing.
const RECORD: char = '\u{23FA}';

pub fn is_sprite(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => lines(c).is_some() || blocks(c).is_some() || is_mask(c),
        _ => false,
    }
}

/// Whether `c` is drawn as a coverage mask (see [`mask`]) rather than rectangles.
pub fn is_mask(c: char) -> bool {
    ('\u{E0B0}'..='\u{E0BF}').contains(&c) || c == RECORD
}

/// The rectangles that make `text` (one sprite character) in the cell at (`x`, `y`) of
/// `w` x `h` device pixels, as `[x0, y0, x1, y1]` with an alpha, snapped to whole pixels.
/// Empty for a character drawn as a mask.
pub fn rects(text: &str, (x, y, w, h): (f32, f32, f32, f32), out: &mut Vec<([f32; 4], f32)>) {
    let Some(c) = text.chars().next() else { return };
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, alpha: f32| {
        let (x0, y0, x1, y1) = (x0.round(), y0.round(), x1.round(), y1.round());
        if x1 > x0 && y1 > y0 {
            out.push(([x0, y0, x1, y1], alpha));
        }
    };
    if is_mask(c) {
        return;
    }
    if let Some((rects, alpha)) = blocks(c) {
        for [x0, y0, x1, y1] in rects {
            rect(x + x0 * w, y + y0 * h, x + x1 * w, y + y1 * h, alpha);
        }
        return;
    }
    let Some(dirs) = lines(c) else { return };
    let light = (w / 8.0).round().max(1.0);
    let thick = |k: u8| if k == 2 { light * 2.0 } else { light };
    let (cx, cy) = ((x + w / 2.0).round(), (y + h / 2.0).round());
    // Where a line along an arm starts, measured from the center toward the
    // arm: `before` and `after` are the crossing arms on this line's side and
    // the other side. Negative reaches past the center so joins close.
    let cover = |k: u8| if k == 3 { light * 1.5 } else { thick(k) / 2.0 };
    let start = |before: u8, after: u8, double: bool| -> f32 {
        match (before, after) {
            // A double line stops at a double crossing on its side (inner corner).
            (3, _) if double => light / 2.0,
            (0, 0) => 0.0,
            (0, k) | (k, _) => -cover(k),
        }
    };
    // Arms: (direction, sign along the axis, horizontal?).
    for (i, sign, horizontal) in [(0usize, -1.0f32, false), (1, 1.0, true), (2, 1.0, false), (3, -1.0, true)] {
        let k = dirs[i];
        if k == 0 {
            continue;
        }
        // The crossing arms on each side of this arm (up/down for a horizontal arm).
        let (side_a, side_b) = if horizontal { (dirs[0], dirs[2]) } else { (dirs[3], dirs[1]) };
        let lines: Vec<(f32, f32, u8, u8)> = if k == 3 {
            vec![(-light, light, side_a, side_b), (light, light, side_b, side_a)]
        } else {
            let (a, b) = if side_a >= side_b { (side_a, side_b) } else { (side_b, side_a) };
            vec![(0.0, thick(k), a, b)]
        };
        for (off, t, before, after) in lines {
            let near = start(before, after, k == 3);
            let (c, edge) = if horizontal { (cx, if sign > 0.0 { x + w } else { x }) } else { (cy, if sign > 0.0 { y + h } else { y }) };
            let from = c + sign * near;
            let (a0, a1) = if sign > 0.0 { (from, edge) } else { (edge, from) };
            if horizontal {
                rect(a0, cy + off - t / 2.0, a1, cy + off + t / 2.0, 1.0);
            } else {
                rect(cx + off - t / 2.0, a0, cx + off + t / 2.0, a1, 1.0);
            }
        }
    }
}

/// Coverage (0..=255, row-major) of a mask sprite in a `w` x `h` pixel cell: nerd font powerline
/// separators (U+E0B0..E0BF: arrows, half circles and slants) and the record dot, drawn to fill
/// the cell exactly as Ghostty does. Fonts that have the separators rarely match the cell, and
/// fonts that don't fall back to whatever font has those codes.
pub fn mask(c: char, w: u32, h: u32) -> Option<Vec<u8>> {
    if !is_mask(c) {
        return None;
    }
    let (fw, fh) = (w as f32, h as f32);
    let line = (fw / 8.0).round().max(1.0);
    let solid = (c as u32).is_multiple_of(2);
    // A solid shape reaches a pixel past its cell's sides, so its flat edge meets the neighbor's
    // color without an anti-aliased seam.
    let ext = if solid && c != RECORD { 1.0 } else { 0.0 };
    // Cell fractions to pixels; the sides of a solid shape are pushed out by `ext`.
    let p = |u: f32, v: f32| (u * fw + (u - 0.5) * 2.0 * ext, v * fh);
    let tri = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| Shape::Fill(vec![p(a.0, a.1), p(b.0, b.1), p(c.0, c.1)]);
    let shape = match c {
        '\u{E0B0}' => tri((0.0, 0.0), (1.0, 0.5), (0.0, 1.0)),
        '\u{E0B1}' => Shape::Stroke(vec![p(0.0, 0.0), p(1.0, 0.5), p(0.0, 1.0)], line),
        '\u{E0B2}' => tri((1.0, 0.0), (0.0, 0.5), (1.0, 1.0)),
        '\u{E0B3}' => Shape::Stroke(vec![p(1.0, 0.0), p(0.0, 0.5), p(1.0, 1.0)], line),
        // Half an ellipse filling the cell.
        '\u{E0B4}' | '\u{E0B5}' => Shape::Ellipse { cx: p(0.0, 0.5).0, cy: fh / 2.0, rx: fw + ext, ry: fh / 2.0, side: 1.0, line: (!solid).then_some(line) },
        '\u{E0B6}' | '\u{E0B7}' => Shape::Ellipse { cx: p(1.0, 0.5).0, cy: fh / 2.0, rx: fw + ext, ry: fh / 2.0, side: -1.0, line: (!solid).then_some(line) },
        '\u{E0B8}' => tri((0.0, 0.0), (1.0, 1.0), (0.0, 1.0)),
        '\u{E0BA}' => tri((1.0, 0.0), (1.0, 1.0), (0.0, 1.0)),
        '\u{E0BC}' => tri((0.0, 0.0), (1.0, 0.0), (0.0, 1.0)),
        '\u{E0BE}' => tri((0.0, 0.0), (1.0, 0.0), (1.0, 1.0)),
        '\u{E0B9}' | '\u{E0BF}' => Shape::Stroke(vec![p(0.0, 0.0), p(1.0, 1.0)], line),
        RECORD => {
            let d = (fw * 0.62).min(fh * 0.5).round();
            Shape::Ellipse { cx: (fw / 2.0).round(), cy: (fh / 2.0).round(), rx: d / 2.0, ry: d / 2.0, side: 0.0, line: None }
        }
        _ => Shape::Stroke(vec![p(0.0, 1.0), p(1.0, 0.0)], line), // E0BB, E0BD
    };
    // 4x4 samples a pixel.
    const N: u32 = 4;
    let mut out = vec![0u8; (w * h) as usize];
    for j in 0..h {
        for i in 0..w {
            let mut hits = 0u32;
            for sy in 0..N {
                for sx in 0..N {
                    let pt = (i as f32 + (sx as f32 + 0.5) / N as f32, j as f32 + (sy as f32 + 0.5) / N as f32);
                    hits += shape.covers(pt) as u32;
                }
            }
            out[(j * w + i) as usize] = (hits * 255 / (N * N)) as u8;
        }
    }
    Some(out)
}

enum Shape {
    /// A filled triangle.
    Fill(Vec<(f32, f32)>),
    /// A line along these points, this thick.
    Stroke(Vec<(f32, f32)>, f32),
    /// An ellipse, whole (`side` 0), or its half on one `side` of the center (+1: right).
    /// `line`: just its outline, this thick.
    Ellipse { cx: f32, cy: f32, rx: f32, ry: f32, side: f32, line: Option<f32> },
}

impl Shape {
    fn covers(&self, (x, y): (f32, f32)) -> bool {
        match self {
            Shape::Fill(t) => {
                let edge = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
                let (d0, d1, d2) = (edge(t[0], t[1]), edge(t[1], t[2]), edge(t[2], t[0]));
                (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
            }
            Shape::Stroke(points, width) => points.windows(2).any(|s| distance_to_segment((x, y), s[0], s[1]) <= width / 2.0),
            Shape::Ellipse { cx, cy, rx, ry, side, line } => {
                let (dx, dy) = (x - cx, y - cy);
                if *side != 0.0 && dx * side < 0.0 {
                    return false;
                }
                let k2 = (dx / rx).powi(2) + (dy / ry).powi(2);
                match line {
                    None => k2 <= 1.0,
                    // First-order distance to the outline: f / |grad f|.
                    Some(w) => {
                        let grad = 2.0 * ((dx / (rx * rx)).powi(2) + (dy / (ry * ry)).powi(2)).sqrt();
                        grad > 0.0 && ((k2 - 1.0) / grad).abs() <= w / 2.0
                    }
                }
            }
        }
    }
}

fn distance_to_segment((px, py): (f32, f32), (ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 { 0.0 } else { (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0) };
    ((px - (ax + t * vx)).powi(2) + (py - (ay + t * vy)).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_cover_their_ranges() {
        assert_eq!(lines('─'), Some([0, 1, 0, 1]));
        assert_eq!(lines('┼'), Some([1, 1, 1, 1]));
        assert_eq!(lines('╋'), Some([2, 2, 2, 2]));
        assert_eq!(lines('┌'), Some([0, 1, 1, 0]));
        assert_eq!(lines('┘'), Some([1, 0, 0, 1]));
        assert_eq!(lines('╏'), Some([2, 0, 2, 0]));
        assert_eq!(lines('╔'), Some([0, 3, 3, 0]));
        assert_eq!(lines('╬'), Some([3, 3, 3, 3]));
        assert_eq!(lines('╭'), Some([0, 1, 1, 0]));
        assert_eq!(lines('╰'), Some([1, 1, 0, 0]));
        assert_eq!(lines('╱'), None);
        assert_eq!(lines('╿'), Some([2, 0, 1, 0]));
        for c in ('\u{2500}'..='\u{2570}').chain('\u{2574}'..='\u{257F}') {
            assert!(lines(c).is_some(), "{c} has no entry");
        }
        for c in '\u{2580}'..='\u{259F}' {
            assert!(blocks(c).is_some(), "{c} has no entry");
        }
    }

    #[test]
    fn a_horizontal_line_spans_its_cell_at_whole_pixels() {
        let mut out = Vec::new();
        rects("─", (10.0, 20.0, 17.0, 34.0), &mut out);
        // Two arms meeting at the rounded center, 2 px thick (17 / 8 rounds to 2).
        assert_eq!(out, vec![([19.0, 36.0, 27.0, 38.0], 1.0), ([10.0, 36.0, 19.0, 38.0], 1.0)]);
    }

    #[test]
    fn partial_blocks_are_translucent_rectangles() {
        let mut out = Vec::new();
        rects("▒", (0.0, 0.0, 10.0, 20.0), &mut out);
        assert_eq!(out, vec![([0.0, 0.0, 10.0, 20.0], 0.5)]);
        out.clear();
        rects("▄", (0.0, 0.0, 10.0, 20.0), &mut out);
        assert_eq!(out, vec![([0.0, 10.0, 10.0, 20.0], 1.0)]);
    }

    #[test]
    fn powerline_arrows_fill_to_the_cell_edge() {
        let (w, h) = (12u32, 24u32);
        let arrow = mask('\u{E0B0}', w, h).unwrap();
        let at = |m: &[u8], x: u32, y: u32| m[(y * w + x) as usize];
        // The flat side is solid through the middle and runs to the cell's top and bottom edge
        // (the corner pixel is half covered by the slant); the tip is a point on the far side.
        assert!(at(&arrow, 0, h / 2) == 255 && at(&arrow, 0, 1) > 100 && at(&arrow, 0, h - 2) > 100);
        assert!(at(&arrow, w - 1, 0) == 0 && at(&arrow, w - 1, h - 1) == 0);
        assert!(at(&arrow, w - 1, h / 2) > 0);
        let dot = mask('\u{23FA}', w, h).unwrap();
        assert!(at(&dot, w / 2, h / 2) == 255 && at(&dot, 0, 0) == 0);
        assert!(mask('a', w, h).is_none());
    }
}
