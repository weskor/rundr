//! The icons rundr carries: herdr's program icons (the SVGs of `herdr-app/defaults/icons`), embedded, and
//! what draws them: a one-colour glyph takes the colour it sits in (`tint`), a brand mark keeps its own,
//! rasterised through rune's `ImageCache`, once per icon, colour and size; and the few interface icons OpenCode's
//! set (`rune_theme_opencode::icons`) has no equivalent of, which rundr draws itself (the statics below).

use rune::{Icon, Image, ImageCache};
use rune_theme_opencode::icons as ic;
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

/// The chevron of an up button. OpenCode's set has the chevron down, left and right and no chevron up: this is its chevron
/// down, turned over (`ic::CHEVRON_DOWN` is this path turned half a turn).
pub static CHEVRON_UP: Icon = Icon {
    name: "rundr-chevron-up",
    view: 16.0,
    body: r#"<path d="M4.5 9.5L8 6.5L11.5 9.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};
/// The titlebar's Changes button (herdr-app's `changes.svg`: a node at the top left and one at the bottom right, a line from the first
/// turning a corner towards the second, ending in an arrowhead that touches its ring), drawn on the 14 units it is shown at: circles of radius 1 on
/// pixel centres, the vertical on a pixel column, the horizontal on a pixel row and the head's two runs at 45 degrees through pixel
/// centres.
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
/// The Change view's "Generate walkthrough" (a four-pointed spark): the model is asked, which is not what OpenCode's circular arrow
/// (`ic::REFRESH`, the overview's reload) means ("read it again"). A filled star on whole and half units.
pub static GENERATE: Icon = Icon {
    name: "rundr-generate",
    view: 16.0,
    body: r#"<path d="M8.5 1.5L10 7L15.5 8.5L10 10L8.5 15.5L7 10L1.5 8.5L7 7Z" fill="currentColor"/>"#,
};
/// The diagram stage's "Recentre" (a crosshair): a ring and four ticks, on pixel centres.
pub static RECENTRE: Icon = Icon {
    name: "rundr-recentre",
    view: 16.0,
    body: r#"<circle cx="8.5" cy="8.5" r="3" stroke="currentColor" fill="none"/><path d="M8.5 1.5V4.5M8.5 12.5V15.5M1.5 8.5H4.5M12.5 8.5H15.5" stroke="currentColor" fill="none" stroke-linecap="round"/>"#,
};

// ---- the walkthrough's diagram and transport -----------------------------------------------------------------------
//
// One glyph per kind of node, in the corner of its box, and the transport's four. The kinds OpenCode has an icon of
// (a file, angle brackets, a box with an arrow leaving it, a check, two sliders) draw it (`kind`); the four here have none.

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

/// What draws in place of an icon rune's kit asks for by `name`: OpenCode's equivalent (the kit's sidebar toggle and chevron
/// have one), or `None` to keep the kit's own.
pub fn swap(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "kit-sidebar" => &ic::SIDEBAR,
        "kit-chevron-down" => &ic::CHEVRON_DOWN,
        _ => return None,
    })
}

/// Every kit icon OpenCode has an equivalent of draws as OpenCode's, in every window (`swap`).
pub fn install() {
    rune::text::set_icon_swap(Some(|icon| swap(icon.name)));
}

/// Whether file-type badges are drawn in colour (`Settings::coloured_file_icons`): the whole app reads this one switch.
static COLOURED_FILES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sets whether file-type badges are coloured (from the settings, at start and whenever the file changes).
pub fn set_coloured_files(on: bool) {
    COLOURED_FILES.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A file's badge at `size`: the coloured file-type logo (Material Icon Theme's artwork, MIT, `THIRD_PARTY_NOTICES.md`) in lists, headers and the file palette,
/// or, with "Coloured file icons" off, the grey glyph the trees draw in `grey`. A tree always takes [`grey_badge`]: OpenCode's trees are grey, its lists coloured.
pub fn badge(path: &str, size: f32, grey: rune::Color) -> rune::El {
    if COLOURED_FILES.load(std::sync::atomic::Ordering::Relaxed) {
        rune::icon(rune_theme_opencode::file_icons::file(path), size)
    } else {
        grey_badge(path, size, grey)
    }
}

/// A file's grey badge (OpenCode's tree glyph, `@pierre/trees`' set, MIT) at `size` in `ink`.
pub fn grey_badge(path: &str, size: f32, ink: rune::Color) -> rune::El {
    rune::icon(rune_theme_opencode::tree_icons::file(path).icon(), size).color(ink)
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

    // ---- the icons rundr draws itself ---------------------------------------------------------------------------------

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

    /// The share of ridge below which an icon rundr draws itself is soft at scale 1.
    const SOFT: f32 = 0.40;

    /// Every icon this module draws, with the points it is shown at.
    fn own_icons() -> [(&'static Icon, u32); 16] {
        [
            (&CHEVRON_UP, 16),
            (&CHANGES, 14),
            (&CLOCK, 16),
            (&LAYERS, 16),
            (&GENERATE, 16),
            (&RECENTRE, 16),
            (&KIND_MODULE, 14),
            (&KIND_FUNCTION, 14),
            (&KIND_DATA, 14),
            (&KIND_ACTOR, 14),
            (&PLAY, 16),
            (&PAUSE, 16),
            (&STEP_BACK, 16),
            (&STEP_FORWARD, 16),
            (&SPEAKER, 16),
            (&SPEAKER_MUTED, 16),
        ]
    }

    /// The names of OpenCode's icons, read from the source of the `rune-theme-opencode` crate this build uses (it has no table of them).
    fn opencode_names() -> std::collections::HashSet<String> {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
        let out = std::process::Command::new(cargo)
            .args(["metadata", "--format-version", "1", "--offline", "--manifest-path", concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")])
            .output()
            .expect("cargo metadata");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let meta: serde_json::Value = serde_json::from_slice(&out.stdout).expect("metadata json");
        let manifest = meta["packages"]
            .as_array()
            .and_then(|p| p.iter().find(|p| p["name"] == "rune-theme-opencode"))
            .and_then(|p| p["manifest_path"].as_str())
            .expect("rune-theme-opencode in the dependency graph");
        let source = std::fs::read_to_string(std::path::Path::new(manifest).with_file_name("src").join("icons.rs")).expect("the theme's icons.rs");
        let names: std::collections::HashSet<String> = source
            .lines()
            .filter(|l| l.starts_with("pub static "))
            .filter_map(|l| l.split("name: \"").nth(1)?.split('"').next().map(str::to_owned))
            .collect();
        assert!(names.len() > 100 && names.contains("plus") && names.contains("chevron-down"), "read {} names", names.len());
        names
    }

    /// What this module draws is what OpenCode's set has no icon of: no static here has the name of one of OpenCode's (`rundr-plus`
    /// against `plus`, `rundr-kind-file` against `file`), and none is left out of the list the other tests measure (a new
    /// static must be listed, so it is looked up here).
    #[test]
    fn no_icon_here_is_one_opencode_draws() {
        let theirs = opencode_names();
        let statics: Vec<&str> = include_str!("icons.rs").lines().filter_map(|l| l.strip_prefix("pub static ")).filter(|l| l.contains(": Icon")).collect();
        let mut listed: Vec<&str> = own_icons().iter().map(|(i, _)| i.name).collect();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), statics.len(), "a static here is missing from `own_icons`, or the reverse: {statics:?}");
        for (icon, _) in own_icons() {
            let stem = icon.name.strip_prefix("rundr-").expect("rundr's names start with `rundr-`");
            let bare = stem.strip_prefix("kind-").unwrap_or(stem);
            for name in [stem, bare] {
                assert!(!theirs.contains(name), "{}: OpenCode has an icon named `{name}`: use it", icon.name);
            }
        }
    }

    /// Every icon rundr draws itself keeps its strokes on device pixels at scale 1 (ridge share over `SOFT`), is drawn on the grid
    /// it is shown at, and is never swapped in for a kit icon. The round ones (and the diagonal ones of a rounded shape) cannot reach it:
    /// they are held to a circle on pixel centres by `the_round_icons_are_as_crisp_as_a_circle_on_pixel_centres_can_be`.
    #[test]
    fn rundrs_own_icons_have_their_strokes_on_device_pixels_at_scale_1() {
        for (icon, pt) in own_icons() {
            if ["rundr-recentre", "rundr-clock"].contains(&icon.name) {
                continue;
            }
            let r = ridge(icon, pt, 1.0);
            println!("ridge {:24} {pt:>2} pt  {r:.2}", icon.name);
            if icon.name == "rundr-chevron-up" {
                continue; // OpenCode's own geometry: `the_chevron_up_is_the_chevron_down_turned_over`
            }
            assert_eq!(icon.view, pt as f32, "{}: drawn on the grid it is shown at", icon.name);
            // The layers' rhombus runs at 2:1, which no pixel diagonal follows: 0.30 is what its edges reach.
            let floor = if icon.name == "rundr-layers" { 0.25 } else { SOFT };
            assert!(r >= floor, "{}: ridge {r:.2} at scale 1 (needs {floor})", icon.name);
            assert!(swap(icon.name).is_none(), "{} is drawn directly, not swapped for a kit icon", icon.name);
        }
    }

    /// The Changes icon is herdr-app's `changes.svg` redrawn on the 14 units it is shown at, so at scale 2 it carries about the ink of
    /// the original (24 units, stroke 1.5) at 14 points.
    #[test]
    fn the_changes_icon_weighs_what_herdr_apps_does() {
        let original = Icon {
            name: "herdr-changes",
            view: 24.0,
            body: r#"<g stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="6" cy="6" r="2.2"/><circle cx="18" cy="18" r="2.2"/><path d="M6 8.2V14a4 4 0 0 0 4 4h5.8M13 15l2.8 3-2.8 3"/></g>"#,
        };
        let (ink_mine, ink_theirs) = (ink(&CHANGES, 28), ink(&original, 28));
        assert!((0.88..=1.25).contains(&(ink_mine / ink_theirs)), "{ink_mine:.0} of ink against herdr-app's {ink_theirs:.0}");
    }

    #[test]
    fn every_kind_of_node_has_its_own_glyph() {
        use rundr_explain::model::NodeKind::*;
        let kinds = [File, Module, Function, Type, Data, Actor, External, Test, Config];
        let names: std::collections::HashSet<&str> = kinds.iter().map(|k| kind(*k).name).collect();
        assert_eq!(names.len(), kinds.len());
    }

    /// The up chevron is OpenCode's chevron down turned over, to the pixel: the Change view's fold buttons turn between the two.
    #[test]
    fn the_chevron_up_is_the_chevron_down_turned_over() {
        let up = rune::text::icon_coverage(&CHEVRON_UP, 32);
        let mut down = rune::text::icon_coverage(&ic::CHEVRON_DOWN, 32);
        down.reverse();
        let worst = up.iter().zip(&down).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 20, "differs by {worst}/255 at scale 2");
    }

    /// The crosshair and the clock are round, so they cannot reach `SOFT`: with rune's hairline strokes even a whole circle on pixel
    /// centres (the crispest one there is) measures 0.3 at these sizes, because a curve's diagonal parts cover 0.7 to 0.9 of a pixel at
    /// best. What can be asked is that their rings sit on the pixel centres as the circle's does: the same ridge share, to within 0.05.
    #[test]
    fn the_round_icons_are_as_crisp_as_a_circle_on_pixel_centres_can_be() {
        let ring = |r: u32| Icon { name: "circle", view: 16.0, body: Box::leak(format!(r#"<circle cx="8.5" cy="8.5" r="{r}" stroke="currentColor" fill="none"/>"#).into_boxed_str()) };
        for (icon, circle) in [(&RECENTRE, ring(3)), (&CLOCK, ring(6))] {
            let (mine, best) = (ridge(icon, 16, 1.0), ridge(&circle, 16, 1.0));
            assert!(best < SOFT, "a circle is under {SOFT} now: ask {} for {SOFT} again", icon.name);
            assert!(mine >= best - 0.05, "{}: ridge {mine:.2} at scale 1, a circle on pixel centres has {best:.2}", icon.name);
            assert_eq!(icon.view, 16.0, "{} is drawn on the grid it is shown at", icon.name);
        }
    }

    #[test]
    fn the_swap_gives_the_kit_s_sidebar_and_chevron_opencode_s_and_nothing_else() {
        assert!(std::ptr::eq(swap("kit-sidebar").unwrap(), &ic::SIDEBAR));
        assert!(std::ptr::eq(swap("kit-chevron-down").unwrap(), &ic::CHEVRON_DOWN));
        assert!(swap("monitor").is_none() && swap("").is_none() && swap("plus").is_none() && swap("rundr-plus").is_none());
    }
}
