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
        smoothing: settings.terminal_smoothing.term(),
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

/// A terminal colour of this appearance's palette by number (`ansi2` is green, `ansi1` red, `ansi3` yellow): what the
/// sidebar draws commits ahead and behind and a request's dot in, as herdr-app does.
pub fn ansi(dark: bool, n: usize) -> Color {
    color(palette(dark).ansi[n])
}

/// `#rrggbb` as a colour (a program's tile).
pub fn hex(s: &str) -> Option<Color> {
    rune::color::hex(s.trim())
}

/// herdr-app's avatar hues (`MARK` in its spaces and picker mods), by the name a space's colour is kept
/// under (`space_colors::PALETTE`): one strong colour per hue, the same in both appearances, so a space is the
/// same colour in both apps and in light and dark.
pub const SPACE_MARKS: [(&str, u32); 6] = [("ansi6", 0x22a99a), ("ansi3", 0xe3814f), ("ansi4", 0x5b8def), ("ansi5", 0x8b7cf6), ("ansi2", 0x3fae6a), ("ansi1", 0xd9649a)];

/// What a kept space colour is drawn as: a palette name, a picked `#rrggbb`, or (as in herdr-app, which looks the
/// name up in its theme) another terminal colour by name (`ansi0` … `ansi15`) in this appearance's palette;
/// anything else is the first hue.
pub fn space_mark(spec: &str, dark: bool) -> Color {
    if let Some((_, v)) = SPACE_MARKS.iter().find(|(name, _)| *name == spec) {
        return color(*v);
    }
    if spec.starts_with('#') && let Some(c) = hex(spec) {
        return c;
    }
    let terminal = spec.strip_prefix("ansi").and_then(|n| n.parse::<usize>().ok()).and_then(|n| palette(dark).ansi.get(n).copied());
    color(terminal.unwrap_or(SPACE_MARKS[0].1))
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
        assert_eq!(dark.smoothing, rundr_term::Smoothing::Auto, "the platform's choice unless the settings say");
        use crate::settings::TextSmoothing;
        for (setting, want) in [(TextSmoothing::On, rundr_term::Smoothing::On), (TextSmoothing::Off, rundr_term::Smoothing::Off)] {
            assert_eq!(terminal_config(&Settings { terminal_smoothing: setting, ..Default::default() }, true).smoothing, want);
        }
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
    fn hex_reads() {
        assert!(hex("#1c1d21").is_some());
        assert!(hex("nope").is_none());
    }

    /// WCAG relative luminance of `#rrggbb[aa]`.
    fn luminance(hex: &str) -> f64 {
        let channel = |i: usize| {
            let c = f64::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(0) + 0.7152 * channel(1) + 0.0722 * channel(2)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_space_hues_are_herdr_apps_and_a_name_finds_its_own() {
        let names: Vec<&str> = SPACE_MARKS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, crate::space_colors::PALETTE, "the theme names what the rule hands out, in its order");
        for dark in [true, false] {
            assert_eq!(space_mark("ansi6", dark).hex(), "#22a99aff");
            assert_eq!(space_mark("#ff00aa", dark).hex(), "#ff00aaff", "a picked colour is itself");
            assert_eq!(space_mark("ansi4", dark), space_mark("ansi4", !dark), "a hue is the same in both appearances");
            assert_eq!(space_mark("nonsense", dark), space_mark("ansi6", dark), "anything else is the first hue");
            assert_eq!(space_mark("#nothex", dark), space_mark("ansi6", dark));
        }
        // A terminal colour herdr-app's theme would have named is the palette's, per appearance.
        assert_eq!(space_mark("ansi7", true).hex(), format!("#{:06x}ff", GRAPHITE.ansi[7]));
        assert_eq!(space_mark("ansi7", false).hex(), format!("#{:06x}ff", PAPER.ansi[7]));
    }

    /// The avatar's letter is the kit's black over each hue (herdr-app draws white: 2.8 to 3.4, which is short of the 4.5 text needs).
    /// The table is what the design system doc quotes.
    #[test]
    fn the_avatar_letter_reads_on_every_hue_in_both_appearances() {
        for dark in [true, false] {
            let kit = rune_theme_opencode::kit(dark);
            let (ink, ground) = (kit.c.black.hex(), kit.c.bg_deep.hex());
            for (name, _) in SPACE_MARKS {
                let chip = space_mark(name, dark).hex();
                let (letter, edge, white) = (contrast(&ink, &chip), contrast(&chip, &ground), contrast("#ffffff", &chip));
                eprintln!("{} {name} {chip}: letter {letter:.2}:1 (white would be {white:.2}:1), chip on the sidebar {edge:.2}:1", if dark { "dark " } else { "light" });
                assert!(letter >= 4.5, "{name}, dark={dark}: the letter is {letter:.2}:1");
                assert!(white < letter, "{name}: white would be worse");
            }
        }
    }
}
