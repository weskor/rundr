//! Frames of cells as quads, in device pixels from the grid's top-left: rectangles for
//! backgrounds, decorations and box-drawing sprites, atlas glyphs for text. Nothing here
//! touches the GPU: the atlas that holds the glyphs is behind [`Atlas`].

use crate::config::{Config, Rgb};
use crate::font::{FontSet, GlyphRef, prefers_color};
use crate::smooth;
use crate::sprites;
use crate::vt::Cell;
use bytemuck::{Pod, Zeroable};
use unicode_width::UnicodeWidthChar;
use std::ops::Range;

pub const SOLID: u32 = 0;
/// Coverage from the mask atlas, in the instance's color.
pub const MASK: u32 = 1;
/// Premultiplied color from the color atlas (emoji).
pub const COLOR: u32 = 2;
/// A kitty graphics image, from its own texture.
pub const IMAGE: u32 = 3;

/// One quad. `uv` is the glyph's top-left texel in its atlas (`MASK`, `COLOR`; the quad is
/// the glyph's own size, so texels map one to one) or 0,0..1,1 (`IMAGE`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct Inst {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [u8; 4],
    pub kind: u32,
}

impl Inst {
    pub fn solid(x0: f32, y0: f32, x1: f32, y1: f32, color: Rgb, alpha: u8) -> Inst {
        Inst { rect: [x0, y0, x1 - x0, y1 - y0], uv: [0.0; 4], color: [color.0, color.1, color.2, alpha], kind: SOLID }
    }
}

/// A glyph placed in an atlas page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasGlyph {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// The bitmap's offset from the pen and from the baseline (y up).
    pub left: i32,
    pub top: i32,
    pub color: bool,
}

/// Where glyph bitmaps are kept. `None`: nothing to draw (blank glyph, or no room left).
pub trait Atlas {
    /// A font glyph at `ppem`; a color glyph is scaled down to fit `fit` pixels. A mask glyph's outline is thickened
    /// by `radius` device pixels (0: not at all; a color glyph never is).
    fn glyph(&mut self, set: &FontSet, glyph: GlyphRef, ppem: f32, fit: (u32, u32), radius: f32) -> Option<AtlasGlyph>;
    /// A sprite's coverage mask, `w` x `h` pixels (`top` = `h`: it fills the cell).
    fn sprite(&mut self, c: char, w: u32, h: u32) -> Option<AtlasGlyph>;
    /// Changes when the atlas was emptied: placed glyphs are stale.
    fn generation(&self) -> u64;
}

/// The grid's pixel geometry for one font size and scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub cell_w: u32,
    pub cell_h: u32,
    /// From the top of a cell to the baseline.
    pub baseline: i32,
    pub ppem: f32,
    /// Top of an underline and its thickness, from the top of a cell.
    pub underline: (i32, u32),
    /// Top of a strikethrough and its thickness.
    pub strike: (i32, u32),
    /// Whether mask glyphs are thickened (`Config::smoothing`).
    pub thicken: bool,
}

impl Geometry {
    pub fn new(set: &FontSet, config: &Config, scale: f32) -> Geometry {
        let ppem = (config.font_size * scale).max(1.0);
        let m = set.metrics(ppem);
        // The width is the font's advance rounded to whole pixels, so columns land on the
        // pixel grid; the height gets the line spacing on top of the font's own.
        let cell_w = m.advance.round().max(1.0);
        let natural = m.ascent + m.descent;
        let cell_h = (natural * config.line_height.max(0.5)).ceil().max(2.0);
        let baseline = ((cell_h - natural) / 2.0 + m.ascent).round().clamp(1.0, cell_h - 1.0);
        let thick = m.stroke.round().max(1.0);
        let underline = (baseline - m.underline_offset.round()).clamp(0.0, cell_h - thick);
        let strike = (baseline - m.strike_offset.round() - (thick / 2.0).floor()).clamp(0.0, cell_h - thick);
        Geometry {
            cell_w: cell_w as u32,
            cell_h: cell_h as u32,
            baseline: baseline as i32,
            ppem,
            underline: (underline as i32, thick as u32),
            strike: (strike as i32, thick as u32),
            thicken: config.smoothing.thickens(),
        }
    }
}

/// Backgrounds, and everything drawn over them, of one row.
#[derive(Default, Clone)]
pub struct RowInsts {
    pub bg: Vec<Inst>,
    pub text: Vec<Inst>,
}

pub struct Painter<'a> {
    pub geo: &'a Geometry,
    pub set: &'a FontSet,
    pub atlas: &'a mut dyn Atlas,
}

fn alpha(faint: bool) -> u8 {
    if faint { 153 } else { 255 }
}

impl Painter<'_> {
    /// Row `y` of `cells`, starting at column `x0`.
    pub fn row(&mut self, cells: &[Cell], x0: usize, y: usize) -> RowInsts {
        let mut out = RowInsts::default();
        let (cw, ch) = (self.geo.cell_w as f32, self.geo.cell_h as f32);
        let mut x = 0;
        while x < cells.len() {
            let Some(bg) = cells[x].bg else {
                x += 1;
                continue;
            };
            let start = x;
            while x < cells.len() && cells[x].bg == Some(bg) {
                x += 1;
            }
            let (px, py) = ((x0 + start) as f32 * cw, y as f32 * ch);
            out.bg.push(Inst::solid(px, py, px + (x - start) as f32 * cw, py + ch, bg, 255));
        }
        for (i, c) in cells.iter().enumerate() {
            self.cell(c, c.fg, x0 + i, y, &mut out.text);
        }
        out
    }

    /// Cell (`x`, `y`)'s text, sprite and lines in `color`.
    pub fn cell(&mut self, c: &Cell, color: Rgb, x: usize, y: usize, out: &mut Vec<Inst>) {
        if c.text.is_empty() && !c.underline && !c.strike {
            return;
        }
        let g = *self.geo;
        let (cw, ch) = (g.cell_w as f32, g.cell_h as f32);
        let span = if c.wide { 2.0 * cw } else { cw };
        let (px, py) = (x as f32 * cw, y as f32 * ch);
        let a = alpha(c.faint);
        if !c.text.is_empty() && !c.text.trim().is_empty() {
            if sprites::is_sprite(&c.text) {
                self.sprite(&c.text, (px, py), color, a, out);
            } else if let Some(glyph) = self.set.lookup(&c.text, c.bold, c.italic) {
                let color_glyph = self.set.is_color(glyph.face);
                let fit = (span as u32, g.cell_h);
                let radius = self.radius(color, color_glyph);
                if let Some(ag) = self.atlas.glyph(self.set, glyph, g.ppem, fit, radius) {
                    let mut left = ag.left as f32;
                    if ag.color || (c.wide && !color_glyph) {
                        // A color bitmap sits centered in its cells, and so does a wide glyph a
                        // font drew with less advance than two cells.
                        let advance = if ag.color { ag.w as f32 } else { self.set.advance(glyph, g.ppem) };
                        if advance < span {
                            left = if ag.color { (span - ag.w as f32) / 2.0 } else { left + (span - advance) / 2.0 };
                            left = left.floor();
                        }
                    }
                    let (gx, gy) = (px + left, py + g.baseline as f32 - ag.top as f32);
                    let kind = if ag.color { COLOR } else { MASK };
                    out.push(Inst {
                        rect: [gx, gy, ag.w as f32, ag.h as f32],
                        uv: [ag.x as f32, ag.y as f32, 0.0, 0.0],
                        color: [color.0, color.1, color.2, a],
                        kind,
                    });
                }
                // Combining marks sit on the same pen, drawn by the font over its base.
                if !color_glyph && !prefers_color(&c.text) {
                    for mark in c.text.chars().skip(1).filter(|m| m.width() == Some(0) && !matches!(*m as u32, 0x200D | 0xFE0E | 0xFE0F)) {
                        let mut buf = [0u8; 4];
                        let Some(glyph) = self.set.lookup(mark.encode_utf8(&mut buf), c.bold, c.italic) else { continue };
                        if let Some(ag) = self.atlas.glyph(self.set, glyph, g.ppem, fit, self.radius(color, false)) {
                            out.push(Inst {
                                rect: [px + ag.left as f32, py + g.baseline as f32 - ag.top as f32, ag.w as f32, ag.h as f32],
                                uv: [ag.x as f32, ag.y as f32, 0.0, 0.0],
                                color: [color.0, color.1, color.2, a],
                                kind: if ag.color { COLOR } else { MASK },
                            });
                        }
                    }
                }
            }
        }
        if c.underline {
            let (top, thick) = g.underline;
            out.push(Inst::solid(px, py + top as f32, px + span, py + (top + thick as i32) as f32, color, a));
        }
        if c.strike {
            let (top, thick) = g.strike;
            out.push(Inst::solid(px, py + top as f32, px + span, py + (top + thick as i32) as f32, color, a));
        }
    }

    /// How far a glyph drawn in `color` is thickened: by its ink's brightness, never a color glyph's.
    fn radius(&self, color: Rgb, color_glyph: bool) -> f32 {
        if self.geo.thicken && !color_glyph { smooth::radius(self.geo.ppem, smooth::bucket(color)) } else { 0.0 }
    }

    fn sprite(&mut self, text: &str, (px, py): (f32, f32), color: Rgb, a: u8, out: &mut Vec<Inst>) {
        let g = *self.geo;
        let (cw, ch) = (g.cell_w as f32, g.cell_h as f32);
        let Some(c) = text.chars().next() else { return };
        if sprites::is_mask(c) {
            if let Some(ag) = self.atlas.sprite(c, g.cell_w, g.cell_h) {
                out.push(Inst {
                    rect: [px, py, ag.w as f32, ag.h as f32],
                    uv: [ag.x as f32, ag.y as f32, 0.0, 0.0],
                    color: [color.0, color.1, color.2, a],
                    kind: MASK,
                });
            }
            return;
        }
        let mut rects = Vec::new();
        sprites::rects(text, (px, py, cw, ch), &mut rects);
        for ([x0, y0, x1, y1], alpha) in rects {
            out.push(Inst::solid(x0, y0, x1, y1, color, (alpha * a as f32).round() as u8));
        }
    }
}

/// Which part of a draw is which, in order: what the compositor records.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Quads(Range<u32>),
    Image(usize),
}

/// A kitty image placement of a scene: `inst` is its quad.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageDraw {
    pub image: u32,
    pub generation: u64,
    pub source: [u32; 4],
    pub inst: u32,
}

/// One terminal's frame as the compositor draws it: all quads, and the order to draw them in.
#[derive(Default)]
pub struct Scene {
    pub insts: Vec<Inst>,
    pub steps: Vec<Step>,
    pub images: Vec<ImageDraw>,
    /// Where the grid starts inside the slot, device pixels.
    pub origin: [f32; 2],
}

impl Scene {
    pub(crate) fn quads(&mut self, from: usize) {
        let to = self.insts.len();
        if to > from {
            self.steps.push(Step::Quads(from as u32..to as u32));
        }
    }
}
