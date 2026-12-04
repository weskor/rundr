//! What a terminal reads from the app: fonts, colors and a few switches. herdr-app took
//! these from its settings.json; here the caller passes them in.

use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<ghostty_sys::GhosttyColorRgb> for Rgb {
    fn from(c: ghostty_sys::GhosttyColorRgb) -> Self {
        Rgb(c.r, c.g, c.b)
    }
}

impl Rgb {
    /// `#rrggbb` (the `#` is optional); anything else is magenta, as herdr-app reads bad colors.
    pub fn hex(s: &str) -> Rgb {
        let h = s.trim().trim_start_matches('#');
        let v = u32::from_str_radix(&h[..h.len().min(6)], 16).unwrap_or(0xff00ff);
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// WCAG relative luminance.
    pub(crate) fn luminance(self) -> f32 {
        let ch = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(self.0) + 0.7152 * ch(self.1) + 0.0722 * ch(self.2)
    }
}

/// The terminal's colors. `minimum_contrast` is the WCAG ratio text is nudged to
/// (1.0 keeps a program's colors untouched).
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    pub selection_bg: Rgb,
    /// The wash behind every match of a find in the terminal, and behind the current one.
    pub find_match: Rgb,
    pub find_current: Rgb,
    pub palette16: [Rgb; 16],
    pub minimum_contrast: f32,
}

impl Default for Theme {
    /// herdr-app's `atom-one-dark`.
    fn default() -> Self {
        let hex = Rgb::hex;
        let ansi = [
            "#21252b", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf", "#767676", "#e06c75", "#98c379", "#e5c07b",
            "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
        ];
        Theme {
            fg: hex("#abb2bf"),
            bg: hex("#21252b"),
            cursor: hex("#abb2bf"),
            selection_bg: hex("#323844"),
            find_match: hex("#2f3b4d"),
            find_current: hex("#3e5a80"),
            palette16: ansi.map(hex),
            minimum_contrast: 1.0,
        }
    }
}

/// Whether the glyphs' stems are thickened the way macOS font smoothing does (see `smooth`): by an amount that
/// grows with the ink's brightness and the size, so light text on a dark ground is as firm as dark on light.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Smoothing {
    /// What rune does to its own text here, so the grid and the chrome beside it weigh the same: thickened where rune dilates
    /// (`rune::FontSmoothing::default()` is `On` on macOS, which does; everywhere else it is `WindfoilChromium`, Chromium's weight, which does not). An app that sets its
    /// windows' mode (`Tx::set_font_smoothing`) resolves this itself, from that mode, into `On` or `Off`.
    #[default]
    Auto,
    /// Thickened, whatever the platform does.
    On,
    /// Plain outlines.
    Off,
}

impl Smoothing {
    /// Whether mask glyphs are thickened.
    pub fn thickens(self) -> bool {
        match self {
            Smoothing::On => true,
            Smoothing::Off => false,
            Smoothing::Auto => rune::FontSmoothing::default().pipeline().dilate,
        }
    }
}

/// Everything a [`Terminal`](crate::Terminal) takes from its app.
#[derive(Clone, Debug)]
pub struct Config {
    /// Font families, most preferred first (`"JetBrains Mono, Menlo"`). A family this machine
    /// lacks is skipped; the platform's monospace fonts follow, so the grid never goes
    /// proportional.
    pub font_family: String,
    /// In points; the glyphs are rasterized at `font_size * scale` device pixels.
    pub font_size: f32,
    /// Row height as a multiple of the font's ascent + descent (herdr-app uses 1.15).
    pub line_height: f32,
    pub theme: Theme,
    /// macOS: Option sends Esc-prefixed keys (Alt) instead of typing its special characters.
    pub option_as_alt: bool,
    /// Space between the view's edge and the grid, in points: (left and right, top and bottom).
    pub padding: [f32; 2],
    /// Whether programs may write the clipboard (OSC 52).
    pub clipboard_write: bool,
    /// Blink the cursor (twice a second while focused; typing keeps it solid).
    pub cursor_blink: bool,
    /// The background's opacity, 0..1 (cells a program colors stay solid).
    pub opacity: f32,
    /// Font files added beside the system's, tried after `font_family` and before the
    /// platform fallbacks: a symbols font for icons, a bundled mono font.
    pub extra_fonts: Vec<Arc<[u8]>>,
    /// Stem thickening of the text (emoji, box drawing and the other sprites are never thickened).
    pub smoothing: Smoothing,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            font_family: if cfg!(target_os = "macos") { "Menlo".into() } else { "DejaVu Sans Mono".into() },
            font_size: 14.0,
            line_height: 1.15,
            theme: Theme::default(),
            option_as_alt: false,
            padding: [10.0, 6.0],
            clipboard_write: true,
            cursor_blink: false,
            opacity: 1.0,
            extra_fonts: Vec::new(),
            smoothing: Smoothing::Auto,
        }
    }
}

impl Config {
    /// What changing from `old` to `self` needs redone: the glyphs (a new face, size or thickness; the grid
    /// keeps its size when only the thickness changes), or just the colors.
    pub(crate) fn same_font(&self, old: &Config) -> bool {
        self.font_family == old.font_family
            && self.font_size == old.font_size
            && self.line_height == old.line_height
            && self.smoothing.thickens() == old.smoothing.thickens()
            && self.extra_fonts.len() == old.extra_fonts.len()
            && self.extra_fonts.iter().zip(&old.extra_fonts).all(|(a, b)| Arc::ptr_eq(a, b))
    }
}
