//! The interface icons rundr draws itself (the few OpenCode's set has no equivalent of: the statics below, on the pixel grid they are shown at), what swaps the kit's own for OpenCode's,
//! and a file's badge (the coloured file-type logo, or the grey glyph the trees draw).

use rune::{Color, Icon};
use rune_theme_opencode::icons as ic;

/// A pane or the side panel over the whole main area (Lucide's `maximize-2`, drawn on the 16 unit grid): two arrows out of the middle. OpenCode's up and down pair is "expand all" here.
pub static MAXIMISE: Icon = Icon {
    name: "rundr-maximise",
    view: 16.0,
    body: r#"<path d="M9.5 2.5H13.5V6.5M6.5 13.5H2.5V9.5M13.5 2.5L9.5 6.5M2.5 13.5L6.5 9.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// Back from [`MAXIMISE`] (Lucide's `minimize-2`): the two arrows into the middle.
pub static RESTORE: Icon = Icon {
    name: "rundr-restore",
    view: 16.0,
    body: r#"<path d="M13.5 6.5H9.5V2.5M2.5 9.5H6.5V13.5M9.5 6.5L13.5 2.5M6.5 9.5L2.5 13.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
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

/// The empty box of a toggle that is off (a menu that leads its rows with icons): a 14 pt outline centred in the 16 pt slot the others' icons are in (`Item::slot_icon`), so the labels line up.
pub static BOX_OUTLINE: Icon = Icon { name: "rundr-box-outline", view: 16.0, body: r#"<path d="M1.5 1.5H14.5V14.5H1.5Z" stroke="currentColor" fill="none" stroke-linejoin="round"/>"# };

/// The transport's play and pause: solid shapes with their straight edges on whole units.
pub static PLAY: Icon = Icon { name: "rundr-play", view: 16.0, body: r#"<path d="M5 3L13 8L5 13Z" fill="currentColor"/>"# };
pub static PAUSE: Icon = Icon { name: "rundr-pause", view: 16.0, body: r#"<path d="M4 3H7V13H4Z M9 3H12V13H9Z" fill="currentColor"/>"# };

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

/// The side panel's close button: OpenCode's `layout-right` glyph, filled on its right, as the region's strip draws it (`features/panels/src/view/mod.rs`, `LAYOUT_RIGHT_FULL`, mirrored so the pane sits on the right).
pub static PANEL_RIGHT: Icon = Icon {
    name: "rundr-panel-right",
    view: 20.0,
    body: r#"<g transform="matrix(-1 0 0 1 20 0)"><path d="M2.917 2.916H7.917V17.083H2.917Z" fill="currentColor"/><path d="M2.917 2.916H17.084V17.083H2.917ZM7.917 2.916V17.083" stroke="currentColor" stroke-linecap="square"/></g>"#,
};

/// A newer rundr: an arrow down into a tray.
pub static UPDATE: Icon = Icon { name: "rundr-update", view: 16.0, body: r#"<path d="M8 2.5V9.5M5 6.75L8 9.75L11 6.75M2.5 10.5V12.5C2.5 13.05 2.95 13.5 3.5 13.5H12.5C13.05 13.5 13.5 13.05 13.5 12.5V10.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"# };
/// OpenCode's `ARROW_UP`, the other way.
pub static ARROW_DOWN: Icon = Icon { name: "rundr-arrow-down", view: 16.0, body: r#"<path d="M8 3.5V12.5M4.5 9L8 12.5L11.5 9" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"# };
/// A menu's "Close other tabs": a cross on the tab behind another.
pub static CLOSE_OTHERS: Icon = Icon { name: "rundr-close-others", view: 16.0, body: r#"<path d="M4.5 11.5H1.5V1.5H11.5V4.5M4.5 4.5H14.5V14.5H4.5ZM7.5 7.5L11.5 11.5M11.5 7.5L7.5 11.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"# };
/// A menu's "Paste": a clipboard.
pub static PASTE: Icon = Icon { name: "rundr-paste", view: 16.0, body: r#"<path d="M5.5 3.5H3.5V13.5H12.5V3.5H10.5M5.5 2.5H10.5V5.5H5.5Z" stroke="currentColor" fill="none"/>"# };
/// A menu's "Pin" and "Keep open": a drawing pin.
pub static PIN: Icon = Icon { name: "rundr-pin", view: 16.0, body: r#"<path d="M5.5 2.5H10.5M6.5 2.5V7L4.5 9.5H11.5L9.5 7V2.5M8 9.5V13.5" stroke="currentColor" fill="none"/>"# };

/// The floating pane's "float this pane" (a pane with an arrow leaving its top right corner).
pub static FLOAT: Icon = Icon {
    name: "rundr-float",
    view: 16.0,
    body: r#"<path d="M6.5 3.5H3.5V12.5H12.5V9.5M8 8L12.5 3.5M9 3.5H12.5V7" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// Its "dock back": the same pane with the arrow coming in.
pub static DOCK: Icon = Icon {
    name: "rundr-dock",
    view: 16.0,
    body: r#"<path d="M6.5 3.5H3.5V12.5H12.5V9.5M12.5 3.5L8 8M8 4.5V8H11.5" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// Its "minimise to a capsule" (a rule along the bottom).
pub static MINIMISE: Icon = Icon {
    name: "rundr-minimise",
    view: 16.0,
    body: r#"<path d="M4 11.5H12" stroke="currentColor" fill="none" stroke-linecap="round"/>"#,
};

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
pub fn hex(color: Color) -> String {
    color.hex().chars().take(7).collect()
}
