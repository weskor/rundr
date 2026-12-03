//! What the settings and the terminal make of the foundation's tokens (`rundr_ui::theme`): [`apply`] hands the colour theme, the accent and the file badges' colour to
//! the process-wide places that keep them, and the terminal's colours and configuration are read from the theme in force here, because they name `Settings` and
//! `rundr-term`, which the foundation does not know.

use rundr_settings::Settings;
use opencode_ui::palette::{self, Pal};
use rune::Color;
use rundr_term::config::{Config, Rgb, Theme};
use rundr_ui::theme::{self, ansi_set, pal};

/// What the settings say that the whole app reads from one place, not from its state: the colour theme and whether file-type badges are in colour.
pub fn apply(settings: &Settings) {
    theme::set_color_theme(&settings.color_theme);
    theme::set_accent(&settings.accent);
    rundr_ui::icons::set_coloured_files(settings.coloured_file_icons);
}

/// `#rrggbb` of an opaque colour.
fn rgb(c: Color) -> Rgb {
    let [r, g, b] = theme::bytes(c);
    Rgb(r, g, b)
}

/// A terminal colour as a drawn one.
pub fn color_of(c: Rgb) -> Color {
    rune::color::hex(&format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)).unwrap_or(Color::WHITE)
}

/// What the terminal draws in: the theme's ground, its terminal text colour, a cursor in it and a selection wash of its accent (OpenCode's
/// `theme_from_pal`: 25 % in dark, 20 % in light), the ANSI colours rundr's own.
pub fn terminal_theme(dark: bool, minimum_contrast: f32) -> Theme {
    terminal_theme_of(pal(dark), minimum_contrast)
}

/// [`terminal_theme`] for the tokens `p` (the appearance is `p.dark`). A find in the terminal washes every match with the accent at a low share
/// and the current one with it at a high one, over the ground, so the text keeps its contrast on both.
pub fn terminal_theme_of(p: &Pal, minimum_contrast: f32) -> Theme {
    let selection = palette::over(p.bg_base, p.accent, if p.dark { 0.25 } else { 0.20 });
    let found = palette::over(p.bg_base, p.accent, if p.dark { 0.18 } else { 0.16 });
    let current = palette::over(p.bg_base, p.accent, if p.dark { 0.55 } else { 0.45 });
    Theme {
        fg: rgb(p.term_fg),
        bg: rgb(p.bg_base),
        cursor: rgb(p.term_fg),
        selection_bg: rgb(selection),
        find_match: rgb(found),
        find_current: rgb(current),
        palette16: ansi_set(p.dark).map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        minimum_contrast,
    }
}

/// The terminal's text smoothing for the setting's choice.
fn smoothing(choice: rundr_settings::TextSmoothing) -> rundr_term::Smoothing {
    match choice {
        rundr_settings::TextSmoothing::Auto => rundr_term::Smoothing::Auto,
        rundr_settings::TextSmoothing::On => rundr_term::Smoothing::On,
        rundr_settings::TextSmoothing::Off => rundr_term::Smoothing::Off,
    }
}

/// The terminal's whole configuration from the settings, at the screen's look.
pub fn terminal_config(settings: &Settings, dark: bool) -> Config {
    let mut c = Config {
        font_size: settings.font_size,
        padding: settings.terminal_padding,
        line_height: settings.terminal_line_height.factor(),
        opacity: settings.terminal_opacity,
        theme: terminal_theme(dark, settings.minimum_contrast),
        option_as_alt: cfg!(target_os = "macos"),
        smoothing: smoothing(settings.terminal_smoothing),
        ..Config::default()
    };
    if !settings.font.trim().is_empty() {
        c.font_family = settings.font.clone();
    }
    // The font the app ships works by name wherever it is installed.
    if c.font_family.split(',').any(|f| f.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case(SHIPPED_MONO)) {
        c.extra_fonts.push(shipped_mono().clone());
    }
    crate::fonts::add_to_terminal(&mut c);
    c
}

/// The monospace family the app carries (IBM Plex Mono, from the theme crate), by name.
pub const SHIPPED_MONO: &str = "IBM Plex Mono";

/// Its regular face, one allocation for every terminal (a font set is shared by pointer).
fn shipped_mono() -> &'static std::sync::Arc<[u8]> {
    static FACE: std::sync::OnceLock<std::sync::Arc<[u8]>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| std::sync::Arc::from(rune_theme_opencode::FONTS[1]))
}
