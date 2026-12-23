//! The glyph atlas: two textures (coverage masks, premultiplied color bitmaps) packed in
//! shelves, filled glyph by glyph as terminals first need them.

use crate::draw::{Atlas, AtlasGlyph};
use crate::font::{FontSet, GlyphRef};
use crate::sprites;
use rune::wgpu;
use std::collections::HashMap;

const MASK_SIZE: u32 = 2048;
const COLOR_SIZE: u32 = 1024;

struct Shelf {
    y: u32,
    h: u32,
    x: u32,
}

pub(crate) struct Page {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    size: u32,
    bytes: u32,
    shelves: Vec<Shelf>,
    next_y: u32,
}

impl Page {
    fn new(device: &wgpu::Device, label: &str, size: u32, format: wgpu::TextureFormat, bytes: u32) -> Page {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Page { texture, view, size, bytes, shelves: Vec::new(), next_y: 0 }
    }

    fn reset(&mut self) {
        self.shelves.clear();
        self.next_y = 0;
    }

    /// Room for `w` x `h` plus a pixel of border, on the first shelf that fits without
    /// wasting more than a quarter of its height.
    fn alloc(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let (bw, bh) = (w + 1, h + 1);
        if bw > self.size || bh > self.size {
            return None;
        }
        let size = self.size;
        if let Some(shelf) = self.shelves.iter_mut().find(|s| s.h >= bh && s.h <= bh + bh / 4 + 2 && s.x + bw <= size) {
            let at = (shelf.x, shelf.y);
            shelf.x += bw;
            return Some(at);
        }
        // Shelves come in steps of 4 rows, so similar glyphs share them.
        let shelf_h = bh.div_ceil(4) * 4;
        if self.next_y + shelf_h > size {
            return None;
        }
        let y = self.next_y;
        self.next_y += shelf_h;
        self.shelves.push(Shelf { y, h: shelf_h, x: bw });
        Some((0, y))
    }

    fn upload(&self, queue: &wgpu::Queue, (x, y): (u32, u32), w: u32, h: u32, data: &[u8]) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.texture, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * self.bytes), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
}

/// Face, glyph, ppem bits, the size a color glyph is cut to, and the thickening radius's bits (0 for none): the
/// radius is a pure function of the ink's luminance bucket and the ppem, and buckets that reach its cap share
/// one mask, so a glyph at a size has at most five masks (four at 2x scale, one for a big font) and usually two
/// or three, since a theme's text colors cluster in a few buckets.
type Key = (u32, u16, u32, (u32, u32), u32);

pub struct GlyphAtlas {
    queue: wgpu::Queue,
    pub(crate) mask: Page,
    pub(crate) color: Page,
    glyphs: HashMap<Key, Option<AtlasGlyph>>,
    sprites: HashMap<(char, u32, u32), Option<AtlasGlyph>>,
    generation: u64,
    /// A glyph didn't fit: the atlas starts over before the next frame.
    full: bool,
    /// The atlas was emptied since a frame last reported it.
    pub(crate) emptied: bool,
}

impl GlyphAtlas {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> GlyphAtlas {
        GlyphAtlas {
            queue: queue.clone(),
            mask: Page::new(device, "term glyph masks", MASK_SIZE, wgpu::TextureFormat::R8Unorm, 1),
            color: Page::new(device, "term color glyphs", COLOR_SIZE, wgpu::TextureFormat::Rgba8Unorm, 4),
            glyphs: HashMap::new(),
            sprites: HashMap::new(),
            generation: 0,
            full: false,
            emptied: false,
        }
    }

    /// Empties the atlas if the last frame ran out of room.
    pub fn begin_frame(&mut self) {
        if std::mem::take(&mut self.full) {
            self.glyphs.clear();
            self.sprites.clear();
            self.mask.reset();
            self.color.reset();
            self.generation += 1;
            self.emptied = true;
            tracing::debug!("terminal glyph atlas emptied");
        }
    }

    fn place(&mut self, w: u32, h: u32, color: bool, data: &[u8]) -> Option<(u32, u32)> {
        let page = if color { &mut self.color } else { &mut self.mask };
        let Some(at) = page.alloc(w, h) else {
            self.full = true;
            return None;
        };
        page.upload(&self.queue, at, w, h, data);
        Some(at)
    }
}

impl Atlas for GlyphAtlas {
    fn glyph(&mut self, set: &FontSet, glyph: GlyphRef, ppem: f32, fit: (u32, u32), radius: f32) -> Option<AtlasGlyph> {
        // Only a color glyph is cut to a size, and none is thickened: the others share one entry for any cell width.
        let color = set.is_color(glyph.face);
        let (fit, radius) = if color { (fit, 0.0) } else { ((0, 0), radius) };
        let key = (glyph.face, glyph.glyph, ppem.to_bits(), fit, radius.to_bits());
        if let Some(hit) = self.glyphs.get(&key) {
            return *hit;
        }
        let Some(bitmap) = set.raster(glyph, ppem, (fit.0 as f32, fit.1 as f32), radius) else {
            self.glyphs.insert(key, None);
            return None;
        };
        let (x, y) = self.place(bitmap.width, bitmap.height, bitmap.color, &bitmap.data)?;
        let placed = AtlasGlyph { x, y, w: bitmap.width, h: bitmap.height, left: bitmap.left, top: bitmap.top, color: bitmap.color };
        self.glyphs.insert(key, Some(placed));
        Some(placed)
    }

    fn sprite(&mut self, c: char, w: u32, h: u32) -> Option<AtlasGlyph> {
        if let Some(hit) = self.sprites.get(&(c, w, h)) {
            return *hit;
        }
        let mask = sprites::mask(c, w, h)?;
        let (x, y) = self.place(w, h, false, &mask)?;
        let placed = AtlasGlyph { x, y, w, h, left: 0, top: h as i32, color: false };
        self.sprites.insert((c, w, h), Some(placed));
        Some(placed)
    }

    fn generation(&self) -> u64 {
        self.generation
    }
}
