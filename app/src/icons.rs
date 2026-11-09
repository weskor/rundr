//! herdr's program icons (the SVGs of `herdr-app/defaults/icons`), embedded, and what draws
//! them: a one-colour glyph takes the colour it sits in (`tint`), a brand mark keeps its own.
//! Rasterised through rune's `ImageCache`, once per icon, colour and size.

use rune::{Image, ImageCache};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The SVG source of a shipped icon (`claude` for `icons/claude.svg`).
pub fn source(name: &str) -> Option<&'static str> {
    SOURCES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// `svg` with every painted fill and stroke (and `currentColor`) in `hex`: the icon as a
/// one-colour mask drawn in that colour, which is what herdr-app's tinted icons are. A root
/// without a `fill` gets one, since the drawing's paths inherit it.
pub fn tinted(svg: &str, hex: &str) -> String {
    let mut out = svg.replace("currentColor", hex);
    for attribute in ["fill=\"", "stroke=\""] {
        let mut done = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(at) = rest.find(attribute) {
            let value_at = at + attribute.len();
            let Some(len) = rest[value_at..].find('"') else { break };
            let value = &rest[value_at..value_at + len];
            done.push_str(&rest[..value_at]);
            done.push_str(if value == "none" || value.starts_with("url(") { value } else { hex });
            rest = &rest[value_at + len..];
        }
        done.push_str(rest);
        out = done;
    }
    if let Some(start) = out.find("<svg") {
        let end = out[start..].find('>').map_or(out.len(), |e| start + e);
        if !out[start..end].contains("fill=") {
            out.insert_str(start + 4, &format!(" fill=\"{hex}\""));
        }
    }
    out
}

/// A colour as `#rrggbb` (sRGB).
pub fn hex(color: rune::Color) -> String {
    color.hex().chars().take(7).collect()
}

/// The rasterised icons the views have asked for, shared between frames.
pub struct Icons {
    cache: ImageCache,
    images: RefCell<HashMap<(String, String, u32), Image>>,
}

impl Icons {
    /// `wake` runs when an icon finishes decoding (the view draws it then).
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Icons {
        Icons { cache: ImageCache::new(Arc::new(wake)), images: RefCell::default() }
    }

    /// The icon `name` at `size` points on a display of `scale`, in `color` when `tint`.
    pub fn get(&self, name: &str, tint: bool, color: rune::Color, size: f32, scale: f32) -> Option<Image> {
        let source = source(name)?;
        let colour = if tint { hex(color) } else { String::new() };
        let px = (size * scale).ceil() as u32;
        let mut images = self.images.borrow_mut();
        let key = (name.to_owned(), colour.clone(), px);
        if let Some(image) = images.get(&key) {
            return Some(image.clone());
        }
        let svg = if tint { tinted(source, &colour) } else { source.to_owned() };
        let image = self.cache.svg(svg.into_bytes(), size, scale);
        images.insert(key, image.clone());
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_the_program_table_names_is_shipped() {
        for (key, icon) in crate::programs::icons() {
            assert!(source(&icon).is_some(), "{key}: icons/{icon}.svg is not embedded");
        }
        assert!(SOURCES.len() > 100);
    }

    #[test]
    fn a_tint_recolours_strokes_fills_and_currentcolor_and_leaves_none_alone() {
        let lucide = "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\"><path d=\"M1 1\"/></svg>";
        assert_eq!(tinted(lucide, "#abcdef"), "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#abcdef\"><path d=\"M1 1\"/></svg>");
        let simple = "<svg viewBox=\"0 0 24 24\"><path d=\"M1 1\"/></svg>";
        assert_eq!(tinted(simple, "#abcdef"), "<svg fill=\"#abcdef\" viewBox=\"0 0 24 24\"><path d=\"M1 1\"/></svg>");
        let white = "<svg viewBox=\"0 0 8 8\">\n  <path fill=\"#fff\" d=\"M1 1\"/><path fill=\"url(#g)\" d=\"M2 2\"/></svg>";
        assert_eq!(tinted(white, "#123456"), "<svg fill=\"#123456\" viewBox=\"0 0 8 8\">\n  <path fill=\"#123456\" d=\"M1 1\"/><path fill=\"url(#g)\" d=\"M2 2\"/></svg>");
    }

    #[test]
    fn colours_print_as_hex() {
        assert_eq!(hex(rune::Color::WHITE), "#ffffff");
        assert_eq!(hex(rune::Color::BLACK.alpha(0.5)), "#000000");
    }
}
