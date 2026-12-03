//! The program icons rundr carries: herdr's (the SVGs of `herdr-app/defaults/icons`), embedded, and what draws them: a one-colour glyph takes the colour it sits in (`tint`), a brand
//! mark keeps its own, rasterised through rune's `ImageCache`, once per icon, colour and size; and the glyph of a walkthrough's node ([`kind`]). The interface icons rundr draws itself and
//! the file badges are the foundation's (`rundr_ui::icons`).

use rune::{Icon, Image, ImageCache};
use rune_theme_opencode::icons as ic;
use rundr_ui::icons::{KIND_ACTOR, KIND_DATA, KIND_FUNCTION, KIND_MODULE};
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


// ---- the interface icons OpenCode's set has no equivalent of --------------------------------------------------------
//
// Every interface icon with an equivalent in OpenCode's set (`rune_theme_opencode::icons`) is drawn from it, at the call
// site (`ic::PLUS`, `ic::CHEVRON_DOWN`, ...): rundr keeps no copy of those. What is here has no OpenCode icon of that meaning
// (`tests::no_icon_here_is_one_opencode_draws`), and is drawn on the pixel grid it is shown at, so its strokes land on
// device pixels at scale 1: every stroke on half units (a one-pixel line on one pixel row at scale 1, two whole pixels
// at scale 2), 45 degree runs through pixel centres and circles with whole-unit extremes.

/// The glyph in the corner of a node of `kind`: OpenCode's icon where it has one of that meaning, rundr's own where not.
pub fn kind(kind: rundr_explain::model::NodeKind) -> &'static Icon {
    use rundr_explain::model::NodeKind;
    match kind {
        NodeKind::File => &ic::FILE_DOCUMENT,
        NodeKind::Module => &KIND_MODULE,
        NodeKind::Function => &KIND_FUNCTION,
        NodeKind::Type => &ic::CODE,
        NodeKind::Data => &KIND_DATA,
        NodeKind::Actor => &KIND_ACTOR,
        NodeKind::External => &ic::OUTLINE_SQUARE_ARROW,
        NodeKind::Test => &ic::CHECK,
        NodeKind::Config => &ic::SLIDERS,
    }
}
