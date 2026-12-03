//! Font smoothing for the grid's text: the stem thickening macOS applies to every glyph, as rune applies
//! it to its own text (`rune/src/text/macos/smoothing.rs`, which this ports; it is not public).
//!
//! CoreText's grayscale antialiasing dilates each glyph outline before it takes coverage, by a radius
//! that grows with the ink's brightness and the size in pixels: light ink on a dark ground gets thicker
//! stems than dark ink on a light one, which is what makes herdr-app's and rune's text read as firm.
//! Every line, and every cubic piece that is monotonic in x and in y, is moved by the signs of its
//! direction: sides by plus or minus `d`, tops up by `2d`, bottoms stay; straight bevels join the pieces.
//! Rune says its masks land within 3/255 of CoreGraphics'.
//!
//! The radius, not the bucket, is what a glyph's mask depends on, so it is what keys the atlas: ink
//! buckets that reach the cap share masks, and nothing else about the ink (hue, alpha) matters.
//!
//! # Hinting, measured and left out
//!
//! swash can hint: `hint(true)` runs skrifa's hinter in smooth mode with LCD layout, which moves points vertically only. On the
//! `pane` scene (IBM Plex Mono 13 pt at 1x, dark theme) the top row of a lower-case stem ('p', 'n') at the x-height edge reads
//! 0.54 of full against 0.77 inside the stem when plain (soft), 0.77 hinted (crisp), and 0.92 against 0.93 once thickened,
//! because a top grows by twice the radius into the row (0.28 spills a row above when hinted outlines are then thickened).
//! Rune's own approach, a metric y autohinter at integer ppem 7 to 18 applied after dilation, was ported and tried too: it left
//! 0.77 against 0.93 in that row, worse than not hinting. So the default has no hinting, and the thickened outlines already
//! land crisply on the rows the hint would have snapped them to. Forced off keeps the old unhinted output exactly.

use crate::config::Rgb;
use swash::zeno::{Command, Format, Mask, Origin, Placement};

/// Rune draws exact outline coverage ("Windfoil") at 0.93 of CoreText's radius: CoreText flattens
/// curves into chords before it takes coverage, which takes ink off every curve, so exact coverage of
/// the full radius draws heavier. 0.93 puts the ink within 1% of CoreText's (`rune/src/text/outline.rs`,
/// `TEXT_WEIGHT`). This crate's coverage is exact too, so the same factor matches the ink of rune's
/// text on every platform, macOS's chord-flattened mode included.
pub(crate) const WEIGHT: f64 = 0.93;

/// The luminance bucket (the ink's brightness in quarters, 0 to 4) of a colour: Rec. 709 luminance of
/// the linear-sRGB colour, rounded to quarters half away from zero. Alpha and the background play no
/// part.
pub(crate) fn bucket(c: Rgb) -> u8 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let y = lin(c.2).mul_add(0.0722, lin(c.0).mul_add(0.2126, lin(c.1) * 0.7152));
    (y * 4.0).round().clamp(0.0, 4.0) as u8
}

/// The dilation radius in device pixels for ink in `bucket` at `ppem`: `min(ppem * (0.0058 + 0.01 q), 0.3)`
/// with `q = bucket / 4`, times [`WEIGHT`]. A radius, not total growth: a stem gains twice this.
pub(crate) fn radius(ppem: f32, bucket: u8) -> f32 {
    let q = bucket.min(4) as f64 * 0.25;
    ((q.mul_add(0.010000000000000002, 0.0058) * ppem as f64).min(0.3f32 as f64) * WEIGHT) as f32
}

pub(crate) type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cmd {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

pub(crate) type Path = Vec<Cmd>;

impl Cmd {
    fn end(self) -> Option<Point> {
        match self {
            Cmd::Move(p) | Cmd::Line(p) | Cmd::Quad(_, p) | Cmd::Cubic(_, _, p) => Some(p),
            Cmd::Close => None,
        }
    }
}

/// A zeno outline (y up, device pixels) as a path.
pub(crate) fn path_of(commands: impl Iterator<Item = Command>) -> Path {
    let p = |v: swash::zeno::Point| [v.x as f64, v.y as f64];
    commands
        .map(|c| match c {
            Command::MoveTo(a) => Cmd::Move(p(a)),
            Command::LineTo(a) => Cmd::Line(p(a)),
            Command::QuadTo(a, b) => Cmd::Quad(p(a), p(b)),
            Command::CurveTo(a, b, c) => Cmd::Cubic(p(a), p(b), p(c)),
            Command::Close => Cmd::Close,
        })
        .collect()
}

/// The coverage mask of a y-up path, placed as swash places a glyph bitmap (`top` is rows above the
/// baseline, `left` columns right of the pen).
pub(crate) fn mask(path: &[Cmd]) -> (Vec<u8>, Placement) {
    let p = |v: Point| swash::zeno::Point::new(v[0] as f32, v[1] as f32);
    let cmds: Vec<Command> = path
        .iter()
        .map(|c| match *c {
            Cmd::Move(a) => Command::MoveTo(p(a)),
            Cmd::Line(a) => Command::LineTo(p(a)),
            Cmd::Quad(a, b) => Command::QuadTo(p(a), p(b)),
            Cmd::Cubic(a, b, c) => Command::CurveTo(p(a), p(b), p(c)),
            Cmd::Close => Command::Close,
        })
        .collect();
    // `inspect` sizes the mask first: zeno's `render` alone places a y-up mask's top at its lowest point.
    Mask::new(&cmds[..]).format(Format::Alpha).origin(Origin::BottomLeft).inspect(|_, _, _| {}).render()
}

fn f32p(p: Point) -> Point {
    p.map(|v| v as f32 as f64)
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    [(b[0] - a[0]).mul_add(t, a[0]), (b[1] - a[1]).mul_add(t, a[1])]
}

fn split(p: [Point; 4], t: f64) -> ([Point; 4], [Point; 4]) {
    let a = lerp(p[0], p[1], t);
    let b = lerp(p[1], p[2], t);
    let c = lerp(p[2], p[3], t);
    let d = lerp(a, b, t);
    let e = lerp(b, c, t);
    let f = lerp(d, e, t);
    ([p[0], a, d, f], [f, e, c, p[3]])
}

/// Derivative roots of a cubic along `axis` inside 1e-10..=0.9999999999.
fn roots(p: [Point; 4], axis: usize) -> Vec<f64> {
    let [p0, p1, p2, p3] = p.map(|v| v[axis]);
    let a = (p1 - p2).mul_add(3.0, p3 - p0);
    let b = p1.mul_add(-2.0, p0 + p2);
    let disc = (p0 - p1).mul_add(p3, p2.mul_add(p2 - p0, (p1 - p2) * p1));
    if disc < 0.0 {
        return vec![];
    }
    let mut ts = if a == 0.0 {
        if b == 0.0 { vec![] } else { vec![(p0 - p1) * 0.5 / b] }
    } else if b == 0.0 && disc == 0.0 {
        vec![]
    } else {
        let q = -(if b < 0.0 { -1.0f64 } else { 1.0f64 }).mul_add(disc.sqrt(), b);
        // CoreGraphics' second root divides the y delta p1.y - p0.y for both axes; the x-split stage
        // inherits that quirk, which rune reproduces.
        vec![q / a, (p[1][1] - p[0][1]) / q]
    };
    ts.retain(|t| t.is_finite() && *t >= 1e-10 && *t <= 0.9999999999);
    ts.sort_by(|a, b| a.total_cmp(b));
    ts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    ts
}

fn monotonic_parts(p: [Point; 4], axis: usize) -> Vec<[Point; 4]> {
    let mut prev = 0.0;
    let mut rem = p;
    let mut out = vec![];
    for t in roots(p, axis) {
        let (a, b) = split(rem, (t - prev) / (1.0 - prev));
        out.push(a);
        rem = b;
        prev = t;
    }
    out.push(rem);
    out
}

/// Signed area integral of a cubic Bezier, exact in its polynomial form.
fn curve_area(p: [Point; 4]) -> f64 {
    let mut a = [[0.0; 2]; 4];
    for k in 0..2 {
        a[0][k] = p[0][k];
        a[1][k] = 3.0 * (p[1][k] - p[0][k]);
        a[2][k] = 3.0 * (p[0][k] - 2.0 * p[1][k] + p[2][k]);
        a[3][k] = -p[0][k] + 3.0 * p[1][k] - 3.0 * p[2][k] + p[3][k];
    }
    let mut area = 0.0;
    for (i, ai) in a.iter().enumerate() {
        for (j, aj) in a.iter().enumerate().skip(1) {
            area += (ai[0] * aj[1] - ai[1] * aj[0]) * j as f64 / (i + j) as f64;
        }
    }
    area
}

/// The whole glyph turned to positive signed area: all contours reverse together, so holes keep
/// winding against the outer contours.
fn normalize(path: &[Cmd]) -> Path {
    let mut area = 0.0;
    let mut prev = [0.0; 2];
    let mut first = prev;
    for c in path {
        match *c {
            Cmd::Move(p) => {
                prev = p;
                first = p;
            }
            Cmd::Line(p) => {
                area += prev[0] * p[1] - p[0] * prev[1];
                prev = p;
            }
            Cmd::Quad(q, p) => {
                area += curve_area([prev, lerp(prev, q, 2.0 / 3.0), lerp(p, q, 2.0 / 3.0), p]);
                prev = p;
            }
            Cmd::Cubic(a, b, p) => {
                area += curve_area([prev, a, b, p]);
                prev = p;
            }
            Cmd::Close => {
                area += prev[0] * first[1] - first[0] * prev[1];
                prev = first;
            }
        }
    }
    if area >= 0.0 {
        return path.to_vec();
    }
    fn flush(segs: &mut Vec<(Point, Cmd)>, out: &mut Path, cur: Point) {
        if segs.is_empty() {
            return;
        }
        out.push(Cmd::Move(cur));
        for (p, c) in segs.drain(..).rev() {
            out.push(match c {
                Cmd::Quad(a, _) => Cmd::Quad(a, p),
                Cmd::Cubic(a, b, _) => Cmd::Cubic(b, a, p),
                _ => Cmd::Line(p),
            });
        }
        out.push(Cmd::Close);
    }
    let mut out = vec![];
    let mut segs = vec![];
    let mut start = [0.0; 2];
    let mut cur = start;
    for c in path {
        match *c {
            Cmd::Move(p) => {
                flush(&mut segs, &mut out, cur);
                start = p;
                cur = p;
            }
            Cmd::Close => {
                flush(&mut segs, &mut out, cur);
                cur = start;
            }
            _ => {
                segs.push((cur, *c));
                cur = c.end().unwrap_or(cur);
            }
        }
    }
    flush(&mut segs, &mut out, cur);
    out
}

struct Dilator {
    out: Path,
    cur: Point,
    first: Point,
    started: bool,
    dx: f32,
    dy: f32,
}

impl Dilator {
    /// One translated piece from `cur` to `to`, joined to the previous one by a line.
    fn emit(&mut self, to: Point, controls: Option<(Point, Point)>) {
        let sign = |v: f32| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
        let delta = [(to[0] - self.cur[0]) as f32, (to[1] - self.cur[1]) as f32];
        let (sx, sy, dy) = (sign(delta[1]) * self.dx, -sign(delta[0]) * self.dy, self.dy);
        let start = [((self.cur[0] as f32 + sx) + 0.0) as f64, ((self.cur[1] as f32 + sy) + dy) as f64];
        self.out.push(if self.started { Cmd::Line(start) } else { Cmd::Move(start) });
        self.started = true;
        let shift = |p: Point| [(sx as f64 + p[0]) + 0.0, (sy as f64 + p[1]) + dy as f64];
        self.out.push(match controls {
            Some((a, b)) => Cmd::Cubic(shift(a), shift(b), shift(to)),
            None => Cmd::Line(shift(to)),
        });
        self.cur = f32p(to);
    }

    fn close(&mut self) {
        if self.started {
            self.emit(self.first, None);
            self.out.push(Cmd::Close);
            self.started = false;
        }
    }

    fn cubic(&mut self, p: [Point; 4]) {
        for xpart in monotonic_parts(p, 0) {
            for part in monotonic_parts(xpart, 1) {
                self.emit(part[3], Some((part[1], part[2])));
            }
        }
    }
}

/// CoreGraphics' direction-sign dilation of `path` (y up) by `radius`: sides move out by it, tops up by
/// twice it, bottoms stay. Quadratics become cubics; cubics split at their x then y extrema; pieces
/// join with bevel lines.
pub(crate) fn dilate(path: &[Cmd], radius: f64) -> Path {
    let mut d = Dilator { out: vec![], cur: [0.0; 2], first: [0.0; 2], started: false, dx: radius as f32, dy: radius as f32 };
    for c in normalize(path) {
        match c {
            Cmd::Move(p) => {
                d.close();
                d.cur = f32p(p);
                d.first = d.cur;
            }
            Cmd::Line(p) => d.emit(p, None),
            Cmd::Quad(q, p) => {
                let qc = q.map(|x| (2.0 * x / 3.0) as f32);
                let a = [(d.cur[0] as f32 / 3.0 + qc[0]) as f64, (d.cur[1] as f32 / 3.0 + qc[1]) as f64];
                let b = [p[0] / 3.0 + qc[0] as f64, p[1] / 3.0 + qc[1] as f64];
                d.cubic([d.cur, a, b, p]);
            }
            Cmd::Cubic(a, b, p) => d.cubic([d.cur, a, b, p]),
            Cmd::Close => d.close(),
        }
    }
    d.close();
    d.out
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, Smoothing};
    use std::sync::Arc;

    fn config(smoothing: Smoothing) -> Config {
        Config {
            font_family: "IBM Plex Mono".into(),
            font_size: 13.0,
            extra_fonts: vec![Arc::from(rune_theme_opencode::FONTS[1])],
            smoothing,
            padding: [0.0, 0.0],
            ..Config::default()
        }
    }

    #[test]
    fn changing_the_smoothing_redraws_the_text_without_resizing_the_grid() {
        let term = crate::Terminal::new(config(Smoothing::On));
        term.resize_to_px(800, 400, 1.0);
        assert!(term.take_resize().is_some());
        let size = term.size();
        term.set_config(Config { smoothing: Smoothing::Off, ..term.config() });
        assert_eq!(term.take_resize(), None, "the program is not told of a resize");
        assert_eq!(term.size(), size);
        assert_eq!(term.resize_to_px(800, 400, 1.0), None);
        term.set_config(Config { smoothing: Smoothing::On, ..term.config() });
        assert_eq!((term.take_resize(), term.size()), (None, size));
    }
}
