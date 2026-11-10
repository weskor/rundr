//! Colours: the terminal palettes herdr-app ships (graphite for dark, paper for light), the
//! status colours of agents, and the terminal `Config` the settings make.

use crate::settings::Settings;
use rundr_term::config::{Config, Rgb, Theme};
use rune::Color;

struct Palette {
    background: u32,
    foreground: u32,
    selection: u32,
    cursor: Option<u32>,
    ansi: [u32; 16],
    /// working, blocked, done.
    status: [u32; 3],
}

const GRAPHITE: Palette = Palette {
    background: 0x17191d,
    foreground: 0xd2d4d9,
    selection: 0x394454,
    cursor: None,
    status: [0xe5c07b, 0xf0705f, 0x76a8ff],
    ansi: [
        0x45484f, 0xdc8c95, 0xa6bd91, 0xd8be87, 0x96b2d7, 0xb5a2ce, 0x8cbdc3, 0xd2d4d9, 0x818793, 0xf0a5ad, 0xbad5a2, 0xead2a1, 0xb0cbef, 0xcbb7e6,
        0xa4d5db, 0xf0f0f2,
    ],
};

/// Light: white paper, dark ink. Every ANSI colour stays readable on white.
const PAPER: Palette = Palette {
    background: 0xffffff,
    foreground: 0x25272c,
    selection: 0xcfdcf5,
    cursor: Some(0x25272c),
    status: [0x9a6700, 0xc93c2c, 0x2f6fe4],
    ansi: [
        0x25272c, 0xc62a2a, 0x1a7f37, 0x8f5d00, 0x1f62d0, 0x7a45c8, 0x0f6f74, 0x5f6068, 0x7b7e87, 0xd1242f, 0x1f883d, 0x9a6700, 0x0969da, 0x8250df,
        0x1b7c83, 0x111214,
    ],
};

fn palette(dark: bool) -> &'static Palette {
    if dark { &GRAPHITE } else { &PAPER }
}

fn rgb(v: u32) -> Rgb {
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn color(v: u32) -> Color {
    rune::color::hex(&format!("#{v:06x}")).unwrap_or(Color::WHITE)
}

/// What the terminal draws in.
pub fn terminal_theme(dark: bool, minimum_contrast: f32) -> Theme {
    let p = palette(dark);
    Theme {
        fg: rgb(p.foreground),
        bg: rgb(p.background),
        cursor: rgb(p.cursor.unwrap_or(p.foreground)),
        selection_bg: rgb(p.selection),
        palette16: p.ansi.map(rgb),
        minimum_contrast,
    }
}

/// The terminal's whole configuration from the settings, at the screen's look.
pub fn terminal_config(settings: &Settings, dark: bool) -> Config {
    let mut c = Config {
        font_size: settings.font_size,
        padding: settings.terminal_padding,
        opacity: settings.terminal_opacity,
        theme: terminal_theme(dark, settings.minimum_contrast),
        option_as_alt: cfg!(target_os = "macos"),
        ..Config::default()
    };
    if !settings.font.trim().is_empty() {
        c.font_family = settings.font.clone();
    }
    // The font the app ships works by name wherever it is installed.
    if c.font_family.split(',').any(|f| f.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case(SHIPPED_MONO)) {
        c.extra_fonts.push(shipped_mono().clone());
    }
    c
}

/// The monospace family the app carries (IBM Plex Mono, from the theme crate), by name.
pub const SHIPPED_MONO: &str = "IBM Plex Mono";

/// Its regular face, one allocation for every terminal (a font set is shared by pointer).
fn shipped_mono() -> &'static std::sync::Arc<[u8]> {
    static FACE: std::sync::OnceLock<std::sync::Arc<[u8]>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| std::sync::Arc::from(rune_theme_opencode::FONTS[1]))
}

/// The colours the agents list and tabs mark states with.
#[derive(Clone, Copy)]
pub struct Status {
    pub working: Color,
    pub blocked: Color,
    pub done: Color,
    pub idle: Color,
}

pub fn status(dark: bool) -> Status {
    let p = palette(dark);
    Status {
        working: color(p.status[0]),
        blocked: color(p.status[1]),
        done: color(p.status[2]),
        idle: color(if dark { 0x818793 } else { 0x7b7e87 }),
    }
}

impl Status {
    pub fn of(&self, word: &str) -> Color {
        match word {
            "working" => self.working,
            "blocked" => self.blocked,
            "done" => self.done,
            _ => self.idle,
        }
    }
}

/// The letter on a space's avatar: the avatar colours are strong in both appearances.
pub const AVATAR_INK: Color = Color::WHITE;

/// A space's avatar colour: one strong hue per space, the same every time.
pub fn avatar(id: &str) -> Color {
    const MARK: [u32; 6] = [0x22a99a, 0xe3814f, 0x5b8def, 0x8b7cf6, 0x3fae6a, 0xd9649a];
    let h = id.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    color(MARK[(h as usize) % MARK.len()])
}

/// `#rrggbb` as a colour (a program's tile).
pub fn hex(s: &str) -> Option<Color> {
    rune::color::hex(s.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_pick_their_palettes_and_the_settings_reach_the_terminal() {
        let s = Settings { font: "Menlo".into(), font_size: 15.0, terminal_opacity: 0.8, minimum_contrast: 4.5, terminal_padding: [3.0, 4.0], ..Default::default() };
        let dark = terminal_config(&s, true);
        assert_eq!(dark.theme.bg, Rgb(0x17, 0x19, 0x1d));
        assert_eq!((dark.font_family.as_str(), dark.font_size, dark.opacity, dark.padding), ("Menlo", 15.0, 0.8, [3.0, 4.0]));
        assert_eq!(dark.theme.minimum_contrast, 4.5);
        let light = terminal_config(&Settings::default(), false);
        assert_eq!(light.theme.bg, Rgb(255, 255, 255));
        assert_eq!(light.theme.cursor, light.theme.fg, "paper's cursor is its ink");
        assert_ne!(light.font_family, "", "no font setting: the system's mono");
    }

    #[test]
    fn the_shipped_mono_works_by_name_and_other_fonts_stay_the_systems() {
        let named = |font: &str| terminal_config(&Settings { font: font.into(), ..Default::default() }, true);
        let shipped = named("Menlo, ibm plex mono");
        assert_eq!(shipped.extra_fonts.len(), 1);
        assert!(std::sync::Arc::ptr_eq(&shipped.extra_fonts[0], &named("IBM Plex Mono").extra_fonts[0]), "one face for every terminal");
        assert!(named("Menlo").extra_fonts.is_empty());
        assert!(named("").extra_fonts.is_empty());
    }

    #[test]
    fn avatars_are_stable_and_hex_reads() {
        assert_eq!(avatar("sp1"), avatar("sp1"));
        assert!(hex("#1c1d21").is_some());
        assert!(hex("nope").is_none());
    }
}
