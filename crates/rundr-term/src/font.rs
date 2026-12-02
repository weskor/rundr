//! Fonts for the grid: families found on the system (fontique), glyph lookup with
//! fallbacks, cell metrics and glyph rasterizing (swash). Everything here is CPU work
//! shared by all terminals on a thread; the GPU atlas lives in `atlas.rs`.

use crate::config::Config;
use crate::smooth;
use fontique::{Blob, Collection, CollectionOptions, FontStyle, FontWeight, FontWidth, SourceCache};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Format, Transform};
use swash::{CacheKey, FontRef};

/// Platform monospace fonts, tried after the configured families so the grid never goes
/// proportional.
#[cfg(target_os = "macos")]
const MONO_DEFAULTS: &[&str] = &["SF Mono", "Menlo", "Monaco", "Courier New"];
#[cfg(windows)]
const MONO_DEFAULTS: &[&str] = &["Cascadia Mono", "Consolas", "Courier New"];
#[cfg(not(any(target_os = "macos", windows)))]
const MONO_DEFAULTS: &[&str] = &["DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono", "Ubuntu Mono"];

/// Fonts for what the mono fonts lack: symbols, CJK. The color emoji font comes last, so
/// symbols with a text form keep it (see `prefers_color`).
#[cfg(target_os = "macos")]
const FALLBACKS: &[&str] = &["Apple Symbols", "Hiragino Sans", "PingFang SC", "Apple SD Gothic Neo", "STIX Two Math", "Arial Unicode MS", "Apple Color Emoji"];
#[cfg(windows)]
const FALLBACKS: &[&str] = &["Segoe UI Symbol", "Microsoft YaHei", "Yu Gothic", "Malgun Gothic", "Segoe UI Emoji"];
#[cfg(not(any(target_os = "macos", windows)))]
const FALLBACKS: &[&str] =
    &["Noto Sans CJK SC", "Noto Sans Symbols2", "Noto Sans Symbols", "DejaVu Sans", "Noto Sans Math", "Noto Color Emoji"];

/// The color emoji family of the platform: where text asking for emoji presentation goes first.
const EMOJI_FAMILIES: &[&str] = &["Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji"];

thread_local! {
    static DB: RefCell<Db> = RefCell::new(Db::new());
    static SETS: RefCell<HashMap<SetKey, Rc<FontSet>>> = RefCell::new(HashMap::new());
}

/// What a font set is made of: the family list and the identities of the added font files.
type SetKey = (String, Vec<usize>);

struct Db {
    collection: Collection,
    sources: SourceCache,
    /// Blobs by (source, index), so styles in one file share a cache key.
    loaded: HashMap<(u64, u32), Option<(Blob<u8>, u32, CacheKey)>>,
    /// Family names of added font files, by their data's address.
    extra: HashMap<usize, Vec<String>>,
}

impl Db {
    fn new() -> Db {
        Db {
            collection: Collection::new(CollectionOptions { shared: false, system_fonts: true }),
            sources: SourceCache::default(),
            loaded: HashMap::new(),
            extra: HashMap::new(),
        }
    }

    /// The four styles (regular, bold, italic, bold italic) of a family, if installed.
    fn family(&mut self, name: &str) -> Option<[Option<Face>; 4]> {
        let family = self.collection.family_by_name(name)?;
        let mut faces: [Option<Face>; 4] = Default::default();
        for (slot, face) in faces.iter_mut().enumerate() {
            let (bold, italic) = (slot & 1 != 0, slot & 2 != 0);
            let weight = if bold { FontWeight::BOLD } else { FontWeight::NORMAL };
            let style = if italic { FontStyle::Italic } else { FontStyle::Normal };
            let Some(info) = family.match_font(FontWidth::NORMAL, style, weight, true) else { continue };
            let key = (info.source().id().to_u64(), info.index());
            let loaded = self
                .loaded
                .entry(key)
                .or_insert_with(|| {
                    let blob = info.load(Some(&mut self.sources))?;
                    let font = FontRef::from_index(blob.as_ref(), info.index() as usize)?;
                    let (offset, key) = (font.offset, font.key);
                    Some((blob.clone(), offset, key))
                })
                .clone();
            let Some((data, offset, cache_key)) = loaded else { continue };
            let synthesis = info.synthesis(FontWidth::NORMAL, style, weight);
            let variations = synthesis
                .variation_settings()
                .iter()
                .filter_map(|(tag, value)| {
                    let tag = tag.to_string();
                    ["wght", "ital", "slnt", "wdth"].into_iter().find(|t| *t == tag).map(|t| (t, *value))
                })
                .collect();
            *face = Some(Face { data, offset, key: cache_key, variations, embolden: synthesis.embolden(), skew: synthesis.skew() });
        }
        faces[0].is_some().then_some(faces)
    }

    /// Registers font files given by the app and says which families they added.
    fn add_fonts(&mut self, fonts: &[std::sync::Arc<[u8]>]) -> Vec<String> {
        let mut names = Vec::new();
        for font in fonts {
            let id = font.as_ptr() as usize;
            let families = self.extra.entry(id).or_insert_with(|| {
                let blob = Blob::new(std::sync::Arc::new(font.to_vec()) as std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>);
                self.collection
                    .register_fonts(blob, None)
                    .into_iter()
                    .filter_map(|(id, _)| self.collection.family_name(id).map(str::to_owned))
                    .collect()
            });
            names.extend(families.iter().cloned());
        }
        names
    }
}

/// One font file at one style: the data, how to cut it (variations, synthetic bold or skew).
pub struct Face {
    data: Blob<u8>,
    offset: u32,
    key: CacheKey,
    variations: Vec<(&'static str, f32)>,
    embolden: bool,
    skew: Option<f32>,
}

impl Face {
    fn font(&self) -> FontRef<'_> {
        FontRef { data: self.data.as_ref(), offset: self.offset, key: self.key }
    }
}

/// A glyph in a face of a [`FontSet`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GlyphRef {
    pub face: u32,
    pub glyph: u16,
}

/// A rasterized glyph: `left` and `top` are the bitmap's offset from the pen and baseline
/// (y up), as swash places it.
pub struct Bitmap {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// One byte of coverage per pixel, or premultiplied RGBA when `color`.
    pub data: Vec<u8>,
    pub color: bool,
}

/// In device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// The advance of a character cell, before rounding.
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
    /// Top of an underline above the baseline (negative: below it), and its thickness.
    pub underline_offset: f32,
    pub stroke: f32,
    /// Middle of a strikethrough above the baseline.
    pub strike_offset: f32,
}

/// The faces a config asks for, in the order they're tried for a character.
pub struct FontSet {
    names: Vec<String>,
    /// How many of `names` are the mono fonts (the rest are fallbacks).
    mono: usize,
    /// `names`, resolved on first need.
    families: RefCell<Vec<Option<Option<[u32; 4]>>>>,
    faces: RefCell<Vec<Face>>,
    /// The face (regular only) that is a color font, from its first use.
    color_faces: RefCell<HashMap<u32, bool>>,
    /// Characters looked up by style: ASCII straight from a table.
    ascii: RefCell<[Vec<Option<Option<GlyphRef>>>; 4]>,
    others: RefCell<HashMap<(String, u8), Option<GlyphRef>>>,
    scale: RefCell<ScaleContext>,
    shape: RefCell<swash::shape::ShapeContext>,
}

impl FontSet {
    /// The set for `config`'s fonts, shared by every terminal on this thread.
    pub fn get(config: &Config) -> Rc<FontSet> {
        let key: SetKey = (config.font_family.clone(), config.extra_fonts.iter().map(|f| f.as_ptr() as usize).collect());
        if let Some(set) = SETS.with(|s| s.borrow().get(&key).cloned()) {
            return set;
        }
        let added = DB.with(|db| db.borrow_mut().add_fonts(&config.extra_fonts));
        let mut names: Vec<String> =
            config.font_family.split(',').map(|n| n.trim().trim_matches(['"', '\'']).to_owned()).filter(|n| !n.is_empty()).collect();
        names.extend(added);
        names.extend(MONO_DEFAULTS.iter().map(|n| (*n).to_owned()));
        let mono = names.len();
        names.extend(FALLBACKS.iter().map(|n| (*n).to_owned()));
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.to_lowercase()));
        let mono = mono.min(names.len());
        let set = Rc::new(FontSet {
            families: RefCell::new(vec![None; names.len()]),
            names,
            mono,
            faces: RefCell::new(Vec::new()),
            color_faces: RefCell::new(HashMap::new()),
            ascii: RefCell::new(Default::default()),
            others: RefCell::new(HashMap::new()),
            scale: RefCell::new(ScaleContext::new()),
            shape: RefCell::new(swash::shape::ShapeContext::new()),
        });
        SETS.with(|s| s.borrow_mut().insert(key, set.clone()));
        set
    }

    /// The four faces of family `i`, loading it on first need.
    fn family(&self, i: usize) -> Option<[u32; 4]> {
        if let Some(done) = self.families.borrow()[i] {
            return done;
        }
        let loaded = DB.with(|db| db.borrow_mut().family(&self.names[i]));
        let ids = loaded.map(|faces| {
            let mut all = self.faces.borrow_mut();
            let regular = all.len() as u32;
            let mut ids = [regular; 4];
            let mut faces = faces;
            // A style the family lacks falls back to its regular face (the missing bold is
            // synthesized by `Db::family` when it can be).
            for (slot, face) in faces.iter_mut().enumerate() {
                if let Some(face) = face.take() {
                    ids[slot] = all.len() as u32;
                    all.push(face);
                }
            }
            ids
        });
        self.families.borrow_mut()[i] = Some(ids);
        ids
    }

    /// The primary font's metrics at `ppem` device pixels per em.
    pub fn metrics(&self, ppem: f32) -> FontMetrics {
        let fallback = FontMetrics {
            advance: ppem * 0.6,
            ascent: ppem * 0.8,
            descent: ppem * 0.2,
            underline_offset: -ppem * 0.1,
            stroke: (ppem / 14.0).max(1.0),
            strike_offset: ppem * 0.3,
        };
        let Some(ids) = (0..self.mono).find_map(|i| self.family(i)) else { return fallback };
        let faces = self.faces.borrow();
        let face = &faces[ids[0] as usize];
        let font = face.font();
        let m = font.metrics(&[]).scale(ppem);
        let g = font.glyph_metrics(&[]).scale(ppem);
        let glyph = font.charmap().map('0');
        let advance = if glyph != 0 { g.advance_width(glyph) } else { m.average_width };
        FontMetrics {
            advance: if advance > 0.0 { advance } else { fallback.advance },
            ascent: m.ascent,
            descent: m.descent,
            underline_offset: if m.stroke_size > 0.0 { m.underline_offset } else { fallback.underline_offset },
            stroke: if m.stroke_size > 0.0 { m.stroke_size } else { fallback.stroke },
            strike_offset: if m.strikeout_offset != 0.0 { m.strikeout_offset } else { fallback.strike_offset },
        }
    }

    /// The glyph's advance in device pixels at `ppem`.
    pub fn advance(&self, glyph: GlyphRef, ppem: f32) -> f32 {
        let faces = self.faces.borrow();
        faces.get(glyph.face as usize).map_or(0.0, |f| f.font().glyph_metrics(&[]).scale(ppem).advance_width(glyph.glyph))
    }

    fn has_glyph(&self, face: u32, c: char) -> u16 {
        self.faces.borrow()[face as usize].font().charmap().map(c)
    }

    /// Whether `face` draws in color (an emoji font).
    pub fn is_color(&self, face: u32) -> bool {
        *self.color_faces.borrow_mut().entry(face).or_insert_with(|| {
            let faces = self.faces.borrow();
            let f = &faces[face as usize];
            let mut ctx = self.scale.borrow_mut();
            let scaler = ctx.builder(f.font()).size(16.0).build();
            scaler.has_color_bitmaps() || scaler.has_color_outlines()
        })
    }

    /// The one glyph a face makes of `text`, if it makes one.
    fn shaped(&self, face: u32, text: &str) -> Option<u16> {
        let faces = self.faces.borrow();
        let mut ctx = self.shape.borrow_mut();
        let mut shaper = ctx.builder(faces.get(face as usize)?.font()).size(16.0).build();
        shaper.add_str(text);
        let mut ids = Vec::new();
        shaper.shape_with(|cluster| ids.extend(cluster.glyphs.iter().map(|g| g.id)));
        (ids.len() == 1 && ids[0] != 0).then_some(ids[0])
    }

    fn emoji_families(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.names.len()).filter(|i| EMOJI_FAMILIES.contains(&self.names[*i].as_str()))
    }

    /// The glyph that draws `text` (one grapheme: its first character picks the glyph, so
    /// combining marks and variation selectors are not drawn on their own), in the first
    /// family that has it. `None` draws nothing.
    pub fn lookup(&self, text: &str, bold: bool, italic: bool) -> Option<GlyphRef> {
        let style = bold as usize | (italic as usize) << 1;
        let mut chars = text.chars();
        let first = chars.next()?;
        let single = chars.as_str().is_empty();
        if single && first.is_ascii() {
            let cached = {
                let mut ascii = self.ascii.borrow_mut();
                let table = &mut ascii[style];
                if table.is_empty() {
                    table.resize(128, None);
                }
                table[first as usize]
            };
            if let Some(hit) = cached {
                return hit;
            }
            let found = self.find(text, first, style);
            self.ascii.borrow_mut()[style][first as usize] = Some(found);
            return found;
        }
        let key = (text.to_owned(), style as u8);
        if let Some(hit) = self.others.borrow().get(&key) {
            return *hit;
        }
        let found = self.find(text, first, style);
        self.others.borrow_mut().insert(key, found);
        found
    }

    fn find(&self, text: &str, first: char, style: usize) -> Option<GlyphRef> {
        let emoji = prefers_color(text);
        let pick = |i: usize| -> Option<GlyphRef> {
            let ids = self.family(i)?;
            // A color font has no bold or italic: its regular face.
            let face = if self.is_color(ids[0]) { ids[0] } else { ids[style] };
            let glyph = self.has_glyph(face, first);
            (glyph != 0).then_some(GlyphRef { face, glyph })
        };
        if emoji && let Some(hit) = self.emoji_families().find_map(pick) {
            // A sequence (flag, family, skin tone, keycap) is one glyph of the font when it has one.
            if text.chars().nth(1).is_some_and(|c| c != '\u{FE0F}')
                && let Some(glyph) = self.shaped(hit.face, text)
            {
                return Some(GlyphRef { face: hit.face, glyph });
            }
            return Some(hit);
        }
        // Color fonts are only for emoji; a plain symbol takes a text font that has it.
        let skip_color = |i: &usize| emoji || !self.family(*i).is_some_and(|ids| self.is_color(ids[0]));
        (0..self.names.len()).filter(skip_color).find_map(pick)
    }

    /// Rasterizes `glyph` at `ppem` device pixels per em. A color glyph is scaled down to
    /// fit `fit` (width, height in pixels) when it is larger. `radius` (device pixels, 0 for none) is how far a
    /// mask glyph's outline is thickened (`smooth`); color glyphs ignore it.
    pub fn raster(&self, glyph: GlyphRef, ppem: f32, fit: (f32, f32), radius: f32) -> Option<Bitmap> {
        let faces = self.faces.borrow();
        let face = faces.get(glyph.face as usize)?;
        let font = face.font();
        let mut ctx = self.scale.borrow_mut();
        if radius > 0.0
            && !self.is_color(glyph.face)
            && let Some(bitmap) = thickened(&mut ctx, face, glyph.glyph, ppem, radius)
        {
            return Some(bitmap);
        }
        let draw = |ctx: &mut ScaleContext, ppem: f32| {
            let mut scaler = ctx.builder(font).size(ppem).hint(false).variations(face.variations.iter().copied()).build();
            let mut render = Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]);
            render.format(Format::Alpha);
            if face.embolden {
                render.embolden(ppem / 24.0);
            }
            if let Some(angle) = face.skew {
                render.transform(Some(Transform::skew(swash::zeno::Angle::from_degrees(angle), swash::zeno::Angle::from_degrees(0.0))));
            }
            render.render(&mut scaler, glyph.glyph)
        };
        let mut image = draw(&mut ctx, ppem)?;
        let color = matches!(image.content, swash::scale::image::Content::Color);
        // Emoji bitmaps come in their own size: shrink to the cell.
        if color {
            let (w, h) = (image.placement.width as f32, image.placement.height as f32);
            let k = (fit.0 / w).min(fit.1 / h);
            if k < 1.0 {
                image = draw(&mut ctx, ppem * k)?;
            }
        }
        let color = matches!(image.content, swash::scale::image::Content::Color);
        let (width, height) = (image.placement.width, image.placement.height);
        if width == 0 || height == 0 {
            return None;
        }
        let mut data = image.data;
        if color {
            // swash gives straight alpha; the atlas holds premultiplied.
            for px in data.as_chunks_mut::<4>().0 {
                let a = px[3] as u32;
                for c in &mut px[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }
        Some(Bitmap { left: image.placement.left, top: image.placement.top, width, height, data, color })
    }
}

/// `glyph`'s outline in `face` at `ppem`, embolden and skew as `raster` has them, dilated by `radius` (`smooth`)
/// and rasterized. `None` when the face has no outline for it (a bitmap font): the caller draws it plainly.
fn thickened(ctx: &mut ScaleContext, face: &Face, glyph: u16, ppem: f32, radius: f32) -> Option<Bitmap> {
    let mut scaler = ctx.builder(face.font()).size(ppem).hint(false).variations(face.variations.iter().copied()).build();
    let mut outline = scaler.scale_outline(glyph)?;
    if face.embolden {
        // As `Render::embolden` grows it.
        outline.embolden(ppem / 24.0, ppem / 24.0);
    }
    let mut path = smooth::path_of(swash::zeno::PathData::commands(&outline.path()));
    if let Some(angle) = face.skew {
        // A synthetic oblique leans before it thickens, as rune's does.
        let lean = (angle as f64).to_radians().tan();
        let slant = |p: smooth::Point| [p[1].mul_add(lean, p[0]), p[1]];
        for c in &mut path {
            *c = match *c {
                smooth::Cmd::Move(a) => smooth::Cmd::Move(slant(a)),
                smooth::Cmd::Line(a) => smooth::Cmd::Line(slant(a)),
                smooth::Cmd::Quad(a, b) => smooth::Cmd::Quad(slant(a), slant(b)),
                smooth::Cmd::Cubic(a, b, c) => smooth::Cmd::Cubic(slant(a), slant(b), slant(c)),
                smooth::Cmd::Close => smooth::Cmd::Close,
            };
        }
    }
    if path.is_empty() {
        return None;
    }
    let (data, at) = smooth::mask(&smooth::dilate(&path, radius as f64));
    if at.width == 0 || at.height == 0 {
        return None;
    }
    Some(Bitmap { left: at.left, top: at.top, width: at.width, height: at.height, data, color: false })
}

/// Text that asks for (or defaults to) emoji presentation: a variation selector 16, a
/// regional indicator, or a character from the emoji blocks.
pub fn prefers_color(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0xFE0F | 0x1F1E6..=0x1F1FF | 0x1F300..=0x1F64F | 0x1F680..=0x1F6FF | 0x1F900..=0x1FAFF | 0x2705 | 0x274C | 0x2B50 | 0x231A..=0x231B | 0x23E9..=0x23F3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// OpenMono as the app bundles it: regular, bold, italic and the Nerd Font icons (one cell wide), as `extra_fonts`.
    fn open_mono() -> Config {
        let files: [&[u8]; 4] = [
            include_bytes!("../../../app/assets/fonts/OpenMono-Regular.ttf"),
            include_bytes!("../../../app/assets/fonts/OpenMono-Bold.ttf"),
            include_bytes!("../../../app/assets/fonts/OpenMono-Italic.ttf"),
            include_bytes!("../../../app/assets/fonts/OpenMono-Icons.ttf"),
        ];
        Config { font_family: "OpenMono".into(), font_size: 14.0, extra_fonts: files.map(Arc::from).to_vec(), ..Config::default() }
    }

    #[test]
    fn nerd_font_glyphs_draw_from_the_added_icons_with_no_system_nerd_font() {
        let set = FontSet::get(&open_mono());
        let ppem = 28.0;
        let cell = set.metrics(ppem).advance;
        assert!(set.lookup("a", false, false).is_some_and(|g| set.advance(g, ppem) > 0.0), "OpenMono itself is the primary face");
        // Powerline arrow, a terminal prompt icon of Font Awesome, the git branch of Devicons.
        for c in ['\u{E0B0}', '\u{F121}', '\u{E725}'] {
            let glyph = set.lookup(&c.to_string(), false, false).unwrap_or_else(|| panic!("U+{:04X} has a glyph", c as u32));
            assert!(!set.is_color(glyph.face));
            assert!((set.advance(glyph, ppem) - cell).abs() < 0.5, "U+{:04X} is one cell wide: {} of {cell}", c as u32, set.advance(glyph, ppem));
            let bitmap = set.raster(glyph, ppem, (cell, ppem), 0.0).unwrap_or_else(|| panic!("U+{:04X} rasterizes", c as u32));
            let ink: u32 = bitmap.data.iter().map(|b| *b as u32).sum();
            assert!(bitmap.width > 2 && bitmap.height > 2 && ink > 2000, "U+{:04X} draws ink, not a blank cell: {}x{}, {ink}", c as u32, bitmap.width, bitmap.height);
        }
    }

    #[test]
    fn open_mono_draws_its_bold_and_italic_faces() {
        let set = FontSet::get(&open_mono());
        let [regular, bold, italic] = [(false, false), (true, false), (false, true)].map(|(b, i)| set.lookup("g", b, i).expect("a glyph").face);
        assert!(regular != bold && regular != italic && bold != italic, "three faces of one family");
    }
}
