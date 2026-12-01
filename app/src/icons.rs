//! The icons rundr carries: herdr's program icons (the SVGs of `herdr-app/defaults/icons`), embedded, and
//! what draws them: a one-colour glyph takes the colour it sits in (`tint`), a brand mark keeps its own,
//! rasterised through rune's `ImageCache`, once per icon, colour and size; and rundr's own drawings of the
//! interface icons rune's kit and opencode theme draw soft at scale 1 (`OWN`, installed with [`install`]).

use rune::{Icon, Image, ImageCache};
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

// ---- interface icons drawn on the pixel grid -----------------------------------------------------------------------
//
// rune draws an icon's strokes where its drawing puts them, so a one-unit stroke centred on a whole unit (`M8 3V13`)
// covers half of two pixels at scale 1 and reads as a soft grey line (at scale 2 the same stroke is two whole pixels and
// is crisp). These are the icons rundr shows whose drawing does that, redrawn with every stroke on half units (a
// one-pixel line on one pixel row at scale 1, two whole pixels at scale 2), diagonals through pixel centres and circles
// with whole-unit extremes. Same shapes and stroke widths as the originals, so the weight at scale 2 is theirs; where
// the original is drawn on a grid its element does not use (a 20 unit icon at 16 pt, a 16 unit one at 13 pt) the
// drawing is made on the grid it is shown at, with the stroke width it has there. `swap` hands them to rune
// (`rune::text::set_icon_swap`), which draws them wherever the original was asked for, the kit's own glyphs included.
//
// Which icons is decided by measuring every icon rundr draws (`tests`): the share of ink in pixels at the stroke's
// full coverage ("ridge share") at scale 1. Those under 0.40 are here; the others (`monitor`, `edit`, `close`,
// `xmark-small`, `review`, the file and folder glyphs, ...) are 0.46 to 0.98 and stay rune's. The hand-over to
// rune: a rune release that draws these on half units makes the `rune_still_draws_them_soft` test fail, which is
// the cue to delete this section.

/// The sidebar toggle (`kit-sidebar`): a window with its leading pane drawn in.
pub static SIDEBAR: Icon = Icon {
    name: "rundr-sidebar",
    view: 16.0,
    body: r#"<rect x="2.5" y="3.5" width="12" height="10" rx="2" stroke="currentColor" stroke-width="1" fill="none"/><path d="M6.5 4V13" stroke="currentColor" stroke-width="1"/>"#,
};
pub static PLUS: Icon = Icon { name: "rundr-plus", view: 16.0, body: r#"<path d="M8.5 3V14M3 8.5H14" stroke="currentColor"/>"# };
pub static MINUS: Icon = Icon { name: "rundr-minus", view: 16.0, body: r#"<path d="M3 8.5H14" stroke="currentColor"/>"# };
/// Rune's current drawing of the expand and collapse icons (chevrons at both ends of a bar, no arrow shafts: the stems and the dashed bar of the
/// earlier artwork are gone), drawn on half units: the chevrons are 45 degree strokes through pixel centres, three units across a side, and the
/// bar and the chevrons are mirrored about the 8.5 line.
pub static EXPAND: Icon = Icon {
    name: "rundr-expand",
    view: 16.0,
    body: r#"<path d="M5.5 5.5L8.5 2.5L11.5 5.5M5.5 11.5L8.5 14.5L11.5 11.5M2.5 8.5H13.5" stroke="currentColor"/>"#,
};
pub static COLLAPSE: Icon = Icon {
    name: "rundr-collapse",
    view: 16.0,
    body: r#"<path d="M5.5 2.5L8.5 5.5L11.5 2.5M5.5 14.5L8.5 11.5L11.5 14.5M2.5 8.5H13.5" stroke="currentColor"/>"#,
};
/// Drawn on 16 units, as it is shown, in rune's current drawing (a shaft and a head, the head four units a side on a diagonal through pixel
/// centres, where rune's is three and a half, which no diagonal through pixel centres has).
pub static ARROW_UP: Icon = Icon {
    name: "rundr-arrow-up",
    view: 16.0,
    body: r#"<path d="M8.5 12.5V3.5M4.5 7.5L8.5 3.5L12.5 7.5" stroke="currentColor"/>"#,
};
pub static CHEVRON_DOWN: Icon = Icon { name: "rundr-chevron-down", view: 16.0, body: r#"<path d="M5.5 6.5L8.5 9.5L11.5 6.5" stroke="currentColor"/>"# };
/// The fold chevron of a closed row: `CHEVRON_DOWN`'s path with its axes swapped, so it is on the same half units. Drawn directly
/// (the Change view's file rows turn between the two); no rune icon is swapped for it.
pub static CHEVRON_RIGHT: Icon = Icon { name: "rundr-chevron-right", view: 16.0, body: r#"<path d="M6.5 5.5L9.5 8.5L6.5 11.5" stroke="currentColor"/>"# };
/// The chevron of an up button: `CHEVRON_DOWN` turned over, on the same half units. Drawn directly, as `CHEVRON_RIGHT` is.
pub static CHEVRON_UP: Icon = Icon { name: "rundr-chevron-up", view: 16.0, body: r#"<path d="M5.5 9.5L8.5 6.5L11.5 9.5" stroke="currentColor"/>"# };
/// The tree's chevron (`kit-chevron-down`, turned a quarter for a closed row).
pub static TREE_CHEVRON: Icon = Icon {
    name: "rundr-tree-chevron",
    view: 16.0,
    body: r#"<path d="M5.5 6.5L8.5 9.5L11.5 6.5" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// The worktree icon in front of a worktree's row (herdr-app's `branch.svg`: two nodes on a line and a third joined to it by a
/// curve), drawn on the 14 units it is shown at: whole points fill the row's 16 point slot evenly, circles of radius 1 on
/// pixel centres, the line on a pixel column. Not in `own`: no rune icon is swapped for it, the sidebar draws it directly.
pub static BRANCH: Icon = Icon {
    name: "rundr-branch",
    view: 14.0,
    body: r#"<circle cx="3.5" cy="3.5" r="1" stroke="currentColor" fill="none"/><circle cx="3.5" cy="10.5" r="1" stroke="currentColor" fill="none"/><circle cx="10.5" cy="4.5" r="1" stroke="currentColor" fill="none"/><path d="M3.5 4.5V9.5M10.5 5.5C10.5 8.2 7.5 8.6 4.2 9.8" stroke="currentColor" fill="none" stroke-linecap="round"/>"#,
};
/// The titlebar's Changes button (herdr-app's `changes.svg`: a node at the top left and one at the bottom right, a line from the first
/// turning a corner towards the second, ending in an arrowhead that touches its ring), drawn on the 14 units it is shown at: circles of radius 1 on
/// pixel centres, the vertical on a pixel column, the horizontal on a pixel row and the head's two runs at 45 degrees through pixel
/// centres. Not in `own`: no rune icon is swapped for it, the titlebar draws it directly.
pub static CHANGES: Icon = Icon {
    name: "rundr-changes",
    view: 14.0,
    body: r#"<circle cx="3.5" cy="3.5" r="1" stroke="currentColor" fill="none"/><circle cx="10.5" cy="10.5" r="1" stroke="currentColor" fill="none"/><path d="M3.5 4.5V8C3.5 9.4 4.6 10.5 6 10.5H8.5M6.5 8.5L8.5 10.5L6.5 12.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The agents list's priority sort (Lucide's `clock`, drawn on the 16 unit grid with its strokes on pixel columns).
pub static CLOCK: Icon = Icon {
    name: "rundr-clock",
    view: 16.0,
    body: r#"<circle cx="8.5" cy="8.5" r="6" stroke="currentColor" fill="none"/><path d="M8.5 5V8.5L11 10" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// The agents list's grouped-by-space sort (Lucide's `layers`, drawn on the 16 unit grid).
pub static LAYERS: Icon = Icon {
    name: "rundr-layers",
    view: 16.0,
    body: r#"<path d="M8.5 2.5L14.5 5.5L8.5 8.5L2.5 5.5Z" stroke="currentColor" fill="none" stroke-linejoin="round"/><path d="M2.5 8.5L8.5 11.5L14.5 8.5M2.5 11.5L8.5 14.5L14.5 11.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// The Change view's "Regenerate walkthrough" (a circular arrow): an arc of three quarters on pixel centres with a 45 degree head at its
/// end. Drawn directly (rune's `refresh` is soft at scale 1: ridge 0.07), measured with the diagram glyphs.
pub static REGENERATE: Icon = Icon {
    name: "rundr-regenerate",
    view: 16.0,
    // The arc is three cubic curves, not an `A` command: rune draws a one-pixel stroke as a hairline now, and there an `A` arc's left and right
    // extremes came out at 0.75 coverage where the same circle as cubics (or a `<circle>`) is whole at them (measured, `tests`).
    body: r#"<path d="M14.5 8.5C14.5 11.8137 11.8137 14.5 8.5 14.5C5.1863 14.5 2.5 11.8137 2.5 8.5C2.5 5.1863 5.1863 2.5 8.5 2.5" stroke="currentColor" fill="none" stroke-linecap="round"/><path d="M6 0.5L8.5 2.5L6 4.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// The Change view's "Regenerate walkthrough" (a four-pointed spark): the model is asked, which is not what the circular arrow above means
/// ("read it again"). A filled star on whole and half units, so it is as crisp at scale 1 as the glyphs around it.
pub static GENERATE: Icon = Icon {
    name: "rundr-generate",
    view: 16.0,
    body: r#"<path d="M8.5 1.5L10 7L15.5 8.5L10 10L8.5 15.5L7 10L1.5 8.5L7 7Z" fill="currentColor"/>"#,
};
/// The progress list's done mark (a tick): two 45 degree runs through pixel centres. Drawn directly (rune's `check-small` is soft at
/// scale 1: ridge 0.12), measured with the diagram glyphs.
pub static CHECK: Icon = Icon {
    name: "rundr-check",
    view: 16.0,
    body: r#"<path d="M3.5 8.5L6.5 11.5L12.5 5.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// The diagram stage's "Recentre" (a crosshair): a ring and four ticks, on pixel centres, so it is as crisp at scale 1 as the other glyphs here.
pub static RECENTRE: Icon = Icon {
    name: "rundr-recentre",
    view: 16.0,
    body: r#"<circle cx="8.5" cy="8.5" r="3" stroke="currentColor" fill="none"/><path d="M8.5 1.5V4.5M8.5 12.5V15.5M1.5 8.5H4.5M12.5 8.5H15.5" stroke="currentColor" fill="none" stroke-linecap="round"/>"#,
};
/// The "Look closely" mark (an eye): a hexagonal outline with 45 degree flanks and a pupil on whole pixels, 12 pt, on the grid it is shown at, so it is
/// as crisp at scale 1 as the glyphs above.
pub static EYE: Icon = Icon {
    name: "rundr-eye",
    view: 12.0,
    body: r#"<path d="M1.5 6.5L4.5 3.5H7.5L10.5 6.5L7.5 9.5H4.5Z" stroke="currentColor" fill="none" stroke-linejoin="round"/><path d="M5 5H7V8H5Z" fill="currentColor"/>"#,
};

// ---- the walkthrough's diagram and transport -----------------------------------------------------------------------------
//
// One glyph per kind of node, in the corner of its box, and the transport's four. Drawn on the pixel grid they are shown at,
// as the icons above are (strokes on half units, whole-unit circle extremes and 45 degree runs through pixel centres), and
// measured by `tests::the_diagram_glyphs_and_the_transport_icons_are_crisp_at_scale_1`. Drawn directly, no rune icon is
// swapped for them.

/// A page with its corner turned down.
pub static KIND_FILE: Icon = Icon {
    name: "rundr-kind-file",
    view: 14.0,
    body: r#"<path d="M3.5 1.5H8.5L11.5 4.5V12.5H3.5Z M8.5 1.5V4.5H11.5" stroke="currentColor" fill="none" stroke-linejoin="round"/>"#,
};
/// Four squares.
pub static KIND_MODULE: Icon = Icon {
    name: "rundr-kind-module",
    view: 14.0,
    body: r#"<path d="M2.5 2.5H6.5V6.5H2.5Z M8.5 2.5H12.5V6.5H8.5Z M2.5 8.5H6.5V12.5H2.5Z M8.5 8.5H12.5V12.5H8.5Z" stroke="currentColor" fill="none" stroke-linejoin="round"/>"#,
};
/// A hooked f, as a function is written.
pub static KIND_FUNCTION: Icon = Icon {
    name: "rundr-kind-function",
    view: 14.0,
    body: r#"<path d="M10.5 2.5H8.5C7.5 2.5 7.5 3.5 7.5 4.5V11.5C7.5 12.5 6.5 12.5 4.5 12.5M4.5 6.5H10.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// Angle brackets.
pub static KIND_TYPE: Icon = Icon {
    name: "rundr-kind-type",
    view: 14.0,
    body: r#"<path d="M5.5 4.5L2.5 7.5L5.5 10.5M8.5 4.5L11.5 7.5L8.5 10.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// A cylinder.
pub static KIND_DATA: Icon = Icon {
    name: "rundr-kind-data",
    view: 14.0,
    body: r#"<path d="M2.5 3.5C2.5 2.4 4.5 1.5 7 1.5C9.5 1.5 11.5 2.4 11.5 3.5C11.5 4.6 9.5 5.5 7 5.5C4.5 5.5 2.5 4.6 2.5 3.5ZM2.5 3.5V10.5C2.5 11.6 4.5 12.5 7 12.5C9.5 12.5 11.5 11.6 11.5 10.5V3.5" stroke="currentColor" fill="none"/>"#,
};
/// A head and shoulders.
pub static KIND_ACTOR: Icon = Icon {
    name: "rundr-kind-actor",
    view: 14.0,
    body: r#"<path d="M5.5 2.5H9.5V6.5H5.5Z M3.5 12.5V10.5L5.5 8.5H9.5L11.5 10.5V12.5" stroke="currentColor" fill="none" stroke-linejoin="round"/>"#,
};
/// A box with an arrow leaving it.
pub static KIND_EXTERNAL: Icon = Icon {
    name: "rundr-kind-external",
    view: 14.0,
    body: r#"<path d="M6.5 2.5H2.5V11.5H11.5V7.5M8.5 1.5H12.5V5.5M12.5 1.5L6.5 7.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// A check.
pub static KIND_TEST: Icon = Icon {
    name: "rundr-kind-test",
    view: 14.0,
    body: r#"<path d="M1.5 7.5L5.5 11.5L12.5 4.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// Two sliders.
pub static KIND_CONFIG: Icon = Icon {
    name: "rundr-kind-config",
    view: 14.0,
    body: r#"<path d="M1.5 4.5H3.5M7.5 4.5H12.5M1.5 9.5H7.5M11.5 9.5H12.5" stroke="currentColor" fill="none" stroke-linecap="round"/><circle cx="5.5" cy="4.5" r="2" stroke="currentColor" fill="none"/><circle cx="9.5" cy="9.5" r="2" stroke="currentColor" fill="none"/>"#,
};

/// The transport's play, pause, previous step and next step: solid shapes with their straight edges on whole units.
pub static PLAY: Icon = Icon { name: "rundr-play", view: 16.0, body: r#"<path d="M5 3L13 8L5 13Z" fill="currentColor"/>"# };
pub static PAUSE: Icon = Icon { name: "rundr-pause", view: 16.0, body: r#"<path d="M4 3H7V13H4Z M9 3H12V13H9Z" fill="currentColor"/>"# };
pub static STEP_BACK: Icon = Icon { name: "rundr-step-back", view: 16.0, body: r#"<path d="M3 3H5V13H3Z M13 3V13L6 8Z" fill="currentColor"/>"# };
pub static STEP_FORWARD: Icon = Icon { name: "rundr-step-forward", view: 16.0, body: r#"<path d="M11 3H13V13H11Z M3 3V13L10 8Z" fill="currentColor"/>"# };

/// The transport's narration switch: a speaker with sound coming out of it, and the same crossed out.
pub static SPEAKER: Icon = Icon {
    name: "rundr-speaker",
    view: 16.0,
    body: r#"<path d="M2 6H5L9 3V13L5 10H2Z" fill="currentColor"/><path d="M11 6H12V10H11Z M13 4H14V12H13Z" fill="currentColor"/>"#,
};
pub static SPEAKER_MUTED: Icon = Icon {
    name: "rundr-speaker-muted",
    view: 16.0,
    body: r#"<path d="M2 6H5L9 3V13L5 10H2Z" fill="currentColor"/><path d="M11.5 6.5L14.5 9.5M14.5 6.5L11.5 9.5" stroke="currentColor" fill="none" stroke-linecap="round"/>"#,
};

/// The glyph in the corner of a node of `kind`.
pub fn kind(kind: rundr_explain::model::NodeKind) -> &'static Icon {
    use rundr_explain::model::NodeKind;
    match kind {
        NodeKind::File => &KIND_FILE,
        NodeKind::Module => &KIND_MODULE,
        NodeKind::Function => &KIND_FUNCTION,
        NodeKind::Type => &KIND_TYPE,
        NodeKind::Data => &KIND_DATA,
        NodeKind::Actor => &KIND_ACTOR,
        NodeKind::External => &KIND_EXTERNAL,
        NodeKind::Test => &KIND_TEST,
        NodeKind::Config => &KIND_CONFIG,
    }
}

/// What draws in place of the icon rune names `name`: rundr's drawing of it, or `None` to keep rune's.
pub fn own(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "kit-sidebar" => &SIDEBAR,
        "plus" => &PLUS,
        "minus" => &MINUS,
        "expand" => &EXPAND,
        "collapse" => &COLLAPSE,
        "arrow-up" => &ARROW_UP,
        "chevron-down" => &CHEVRON_DOWN,
        "kit-chevron-down" => &TREE_CHEVRON,
        _ => return None,
    })
}

/// Every icon rune draws as one of rundr's from now on, in every window (`own`).
pub fn install() {
    rune::text::set_icon_swap(Some(|icon| own(icon.name)));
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

    // ---- the icons drawn on the pixel grid ---------------------------------------------------------------------------

    use rune_theme_opencode::icons as ic;

    /// Where rune's drawing of an icon and rundr's differ in `OWN`'s table: (rune's, rundr's, points it is drawn at,
    /// its stroke width in pixels at scale 1 where that is under one).
    fn replaced() -> Vec<(&'static Icon, &'static Icon, u32, f32)> {
        vec![
            (&rune_kit::shell::SIDEBAR, &SIDEBAR, 16, 1.0),
            (&ic::PLUS, &PLUS, 16, 1.0),
            (&ic::MINUS, &MINUS, 16, 1.0),
            (&ic::EXPAND, &EXPAND, 16, 1.0),
            (&ic::COLLAPSE, &COLLAPSE, 16, 1.0),
            (&ic::ARROW_UP, &ARROW_UP, 16, 1.0),
            (&ic::CHEVRON_DOWN, &CHEVRON_DOWN, 16, 1.0),
            (&rune_kit::glyphs::CHEVRON_DOWN, &TREE_CHEVRON, 16, 1.0),
        ]
    }

    /// The ridge share of `icon` at `px` pixels: the share of its ink (coverage summed) in pixels that hold at least
    /// 85% of a stroke `weight` pixels wide. A stroke on pixel rows or centred on a pixel diagonal puts its ink there;
    /// one straddling two rows puts half in each, and none counts. Curves and 45 degree lines are antialiased by
    /// nature, so the best they reach is about a half; a grid of straight lines reaches 1.
    fn ridge(icon: &Icon, px: u32, weight: f32) -> f32 {
        let cov = rune::text::icon_coverage(icon, px);
        let (mut ink, mut ridge) = (0.0, 0.0);
        for c in cov.into_iter().map(|c| c as f32 / 255.0).filter(|c| *c > 0.1) {
            ink += c;
            if c >= 0.85 * weight.min(1.0) {
                ridge += c;
            }
        }
        ridge / ink
    }

    fn ink(icon: &Icon, px: u32) -> f32 {
        rune::text::icon_coverage(icon, px).into_iter().map(|c| c as f32 / 255.0).sum()
    }

    /// The share of ridge below which an icon is soft at scale 1: rune's icons rundr draws run from 0.00 to 0.37 (the
    /// ones replaced) and 0.46 to 0.98 (the ones kept).
    const SOFT: f32 = 0.40;

    #[test]
    fn rundrs_icons_have_their_strokes_on_device_pixels_at_scale_1() {
        for (rune, own, pt, weight) in replaced() {
            let r = ridge(own, pt, weight);
            println!("ridge {:28} {pt:>2} pt  rune {:.2}  rundr {r:.2}  | ink at scale 2: rune {:.1} rundr {:.1}", own.name, ridge(rune, pt, weight), ink(rune, pt * 2), ink(own, pt * 2));
            assert!(r >= SOFT, "{}: ridge {r:.2} at scale 1 (needs {SOFT})", own.name);
            assert!(r >= ridge(rune, pt, weight) + 0.1, "{}: no sharper than rune's {}", own.name, rune.name);
        }
    }

    #[test]
    fn at_scale_2_they_weigh_what_rune_draws() {
        for (rune, own, pt, weight) in replaced() {
            let (a, b) = (ink(rune, pt * 2), ink(own, pt * 2));
            assert!((0.88..=1.10).contains(&(b / a)), "{}: {b:.0} of ink against rune's {a:.0}", own.name);
            // And as crisp as rune's, or more: whole-unit strokes are two whole pixels. (The 13 point comment keeps the
            // 0.8125 stroke it has there, which no grid makes whole at both scales.)
            if weight == 1.0 {
                let (x, y) = (ridge(own, pt * 2, 2.0), ridge(rune, pt * 2, 2.0));
                assert!(x + 0.05 >= y, "{} at scale 2: ridge {x:.2} against rune's {y:.2}", own.name);
            }
        }
    }

    #[test]
    fn rune_still_draws_them_soft() {
        // When this fails, rune has fixed an icon: drop rundr's copy (and its `own` arm).
        for (rune, own, pt, weight) in replaced() {
            let r = ridge(rune, pt, weight);
            assert!(r < SOFT, "rune's {} is {r:.2} now: delete rundr's {}", rune.name, own.name);
        }
    }

    #[test]
    fn the_icons_that_stay_rune_s_are_not_soft() {
        let kept: [(&Icon, u32, f32); 12] = [
            (&ic::XMARK_SMALL, 16, 1.0),
            (&ic::CLOSE, 16, 0.8),
            (&ic::REVIEW, 16, 0.8),
            (&ic::MONITOR, 16, 1.0),
            (&ic::EDIT, 16, 1.0),
            (&ic::CIRCLE_XMARK, 16, 1.0),
            (&ic::OUTLINE_LIST_CHANGELOG, 16, 1.0),
            (&ic::WINDOW_ANALYTICS, 16, 1.0),
            (&ic::FILL_TRIANGLE_DOWN, 12, 1.0),
            (&rune_kit::glyphs::FOLDER_OPEN, 16, 1.0),
            // Under `SOFT` at the old pin (so rundr drew its own); 0.53 and 0.40 at this one, and rundr's copies are gone.
            (&ic::SETTINGS_GEAR, 16, 1.0),
            (&ic::CIRCLE_EXCLAMATION, 16, 1.0),
        ];
        for (icon, pt, weight) in kept {
            assert!(own(icon.name).is_none(), "{} is swapped", icon.name);
            let r = ridge(icon, pt, weight);
            assert!(r >= SOFT, "{}: ridge {r:.2} at scale 1: redraw it", icon.name);
        }
    }

    /// The worktree icon is drawn directly (no rune icon is swapped for it): rune's `branch` is a different drawing (a U, where
    /// herdr-app's has its third node joined by a diagonal), so rundr draws herdr-app's shape on the 14 units it is shown at: the
    /// line on a pixel column, circles on pixel centres. It measures as crisp as the icons rundr keeps (ridge share over `SOFT`),
    /// and at scale 2 it weighs what rune's does.
    #[test]
    fn the_worktree_icon_is_crisp_at_scale_1_and_weighs_what_runes_branch_does() {
        assert_eq!(BRANCH.view, 14.0);
        let (mine, rune) = (ridge(&BRANCH, 14, 1.0), ridge(&ic::BRANCH, 14, 0.875));
        let (ink_mine, ink_rune) = (ink(&BRANCH, 28), ink(&ic::BRANCH, 28));
        println!("ridge {:20} 14 pt  rune {rune:.2}  rundr {mine:.2}  | ink at scale 2: rune {ink_rune:.1} rundr {ink_mine:.1}", BRANCH.name);
        assert!(mine >= SOFT, "ridge {mine:.2} at scale 1 (needs {SOFT})");
        assert!((0.88..=1.25).contains(&(ink_mine / ink_rune)), "{ink_mine:.0} of ink against rune's {ink_rune:.0}");
    }

    /// The Changes icon is herdr-app's `changes.svg` redrawn on the 14 units it is shown at: the line on pixel columns and rows,
    /// the circles on pixel centres, so it is as crisp at scale 1 as the icons rundr keeps (ridge share over `SOFT`); and at
    /// scale 2 it carries about the ink of the original (24 units, stroke 1.5) at 14 points.
    #[test]
    fn the_changes_icon_is_crisp_at_scale_1_and_weighs_what_herdr_apps_does() {
        let original = Icon {
            name: "herdr-changes",
            view: 24.0,
            body: r#"<g stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="6" cy="6" r="2.2"/><circle cx="18" cy="18" r="2.2"/><path d="M6 8.2V14a4 4 0 0 0 4 4h5.8M13 15l2.8 3-2.8 3"/></g>"#,
        };
        assert_eq!(CHANGES.view, 14.0);
        assert!(own(CHANGES.name).is_none(), "drawn directly, not swapped for a rune icon");
        let (mine, theirs) = (ridge(&CHANGES, 14, 1.0), ridge(&original, 14, 0.875));
        let (ink_mine, ink_theirs) = (ink(&CHANGES, 28), ink(&original, 28));
        println!("ridge {:20} 14 pt  herdr-app {theirs:.2}  rundr {mine:.2}  | ink at scale 2: herdr-app {ink_theirs:.1} rundr {ink_mine:.1}", CHANGES.name);
        assert!(mine >= SOFT, "ridge {mine:.2} at scale 1 (needs {SOFT})");
        assert!((0.88..=1.25).contains(&(ink_mine / ink_theirs)), "{ink_mine:.0} of ink against herdr-app's {ink_theirs:.0}");
    }

    /// The diagram's glyphs (14 points, in the corner of a node's box) and the transport's icons (16 points): every stroke on a half unit,
    /// so they are as crisp at scale 1 as the icons rundr keeps of rune's (ridge share over `SOFT`).
    #[test]
    fn the_diagram_glyphs_and_the_transport_icons_are_crisp_at_scale_1() {
        let glyphs: [(&Icon, u32); 18] = [
            (&KIND_FILE, 14),
            (&KIND_MODULE, 14),
            (&KIND_FUNCTION, 14),
            (&KIND_TYPE, 14),
            (&KIND_DATA, 14),
            (&KIND_ACTOR, 14),
            (&KIND_EXTERNAL, 14),
            (&KIND_TEST, 14),
            (&KIND_CONFIG, 14),
            (&PLAY, 16),
            (&PAUSE, 16),
            (&STEP_BACK, 16),
            (&STEP_FORWARD, 16),
            (&SPEAKER, 16),
            (&SPEAKER_MUTED, 16),
            (&GENERATE, 16),
            (&CHECK, 16),
            (&EYE, 12),
        ];
        for (icon, pt) in glyphs {
            let r = ridge(icon, pt, 1.0);
            println!("ridge {:24} {pt:>2} pt  {r:.2}", icon.name);
            assert!(icon.view == pt as f32, "{}: drawn on the grid it is shown at", icon.name);
            assert!(r >= SOFT, "{}: ridge {r:.2} at scale 1 (needs {SOFT})", icon.name);
            assert!(own(icon.name).is_none(), "{} is drawn directly, not swapped for a rune icon", icon.name);
        }
    }

    #[test]
    fn every_kind_of_node_has_its_own_glyph() {
        use rundr_explain::model::NodeKind::*;
        let kinds = [File, Module, Function, Type, Data, Actor, External, Test, Config];
        let names: std::collections::HashSet<&str> = kinds.iter().map(|k| kind(*k).name).collect();
        assert_eq!(names.len(), kinds.len());
    }

    /// The closed chevron is the open one turned a quarter: as crisp at scale 1 and as heavy at scale 2.
    #[test]
    fn the_closed_chevron_is_as_crisp_and_as_heavy_as_the_open_one() {
        let (open, closed) = (ridge(&CHEVRON_DOWN, 16, 1.0), ridge(&CHEVRON_RIGHT, 16, 1.0));
        println!("ridge chevron 16 pt  open {open:.2}  closed {closed:.2}");
        assert!(closed >= SOFT && (closed - open).abs() < 0.05, "closed {closed:.2}, open {open:.2}");
        let (a, b) = (ink(&CHEVRON_DOWN, 32), ink(&CHEVRON_RIGHT, 32));
        assert!((0.98..=1.02).contains(&(b / a)), "{b:.1} of ink against the open chevron's {a:.1}");
    }

    /// The regenerate arrow (a three-quarter circle with a 45 degree head) and the recentre mark (a ring with four ticks) are round, so they cannot
    /// reach `SOFT`: with rune's hairline strokes even a whole circle on pixel centres (the crispest one there is) measures 0.3 at these sizes,
    /// because a curve's diagonal parts cover 0.7 to 0.9 of a pixel at best. What can be asked is that their rings sit on the pixel centres as the
    /// circle's does: the same ridge share, to within 0.05. (The regenerate arrow's arc as an `A` command in the path measured 0.05: rune drew its
    /// extremes at 0.75 coverage, not whole.)
    #[test]
    fn the_round_icons_are_as_crisp_as_a_circle_on_pixel_centres_can_be() {
        let big = Icon { name: "circle-6", view: 16.0, body: r#"<circle cx="8.5" cy="8.5" r="6" stroke="currentColor" fill="none"/>"# };
        let small = Icon { name: "circle-3", view: 16.0, body: r#"<circle cx="8.5" cy="8.5" r="3" stroke="currentColor" fill="none"/>"# };
        for (icon, circle) in [(&REGENERATE, &big), (&RECENTRE, &small)] {
            let (mine, best) = (ridge(icon, 16, 1.0), ridge(circle, 16, 1.0));
            println!("ridge {:24} 16 pt  {mine:.2}  ({}: {best:.2})", icon.name, circle.name);
            assert!(best < SOFT, "a circle is under {SOFT} now: ask {} for {SOFT} again", icon.name);
            assert!(mine >= best - 0.05, "{}: ridge {mine:.2} at scale 1, a circle on pixel centres has {best:.2}", icon.name);
            assert_eq!(icon.view, 16.0, "{} is drawn on the grid it is shown at", icon.name);
            assert!(own(icon.name).is_none(), "{} is drawn directly, not swapped for a rune icon", icon.name);
        }
    }

    #[test]
    fn the_swap_names_what_rune_names_and_nothing_else() {
        for (rune, own_icon, _, _) in replaced() {
            assert!(std::ptr::eq(own(rune.name).expect(rune.name), own_icon), "{}", rune.name);
        }
        assert_eq!(replaced().len(), 8);
        assert!(own("monitor").is_none() && own("").is_none() && own("rundr-plus").is_none());
    }

    #[test]
    fn a_drawing_is_on_the_grid_it_is_shown_at() {
        // An icon is drawn on as many units as the points it is shown at, so a unit is a pixel at scale 1.
        for (_, own, pt, _) in replaced() {
            assert_eq!(own.view, pt as f32, "{}", own.name);
        }
    }
}
