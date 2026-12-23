//! What the settings and the terminal make of the foundation's tokens (`rundr_ui::theme`): [`apply`] hands the colour theme, the accent, the code colours and the file badges'
//! colour to the process-wide places that keep them; the terminal's configuration is read from the settings here, as it names `Settings` and `rundr-term` (its colours are `rundr_feature_settings::colours`).

use rundr_settings::Settings;
use rundr_term::config::Config;
use rundr_ui::theme;

/// What the settings say that the whole app reads from one place, not from its state: the colour theme and whether file-type badges are in colour.
pub fn apply(settings: &Settings) {
    theme::set_color_theme(&settings.color_theme);
    theme::set_accent(&settings.accent);
    theme::set_code_colors(settings.code_colors == rundr_settings::CodeColors::Pierre);
    rundr_ui::icons::set_coloured_files(settings.coloured_file_icons);
}

/// The terminal's whole configuration from the settings, at the screen's look.
pub fn terminal_config(settings: &Settings, dark: bool) -> Config {
    let mut c = Config {
        font_size: settings.font_size,
        padding: settings.terminal_padding,
        line_height: settings.terminal_line_height.factor(),
        opacity: settings.terminal_opacity,
        theme: rundr_feature_settings::colours::terminal_theme(dark, settings.minimum_contrast),
        option_as_alt: cfg!(target_os = "macos"),
        smoothing: if settings.terminal_thickened() { rundr_term::Smoothing::On } else { rundr_term::Smoothing::Off },
        ..Config::default()
    };
    if !settings.font.trim().is_empty() {
        c.font_family = settings.font.clone();
    }
    // The font the app ships works by name wherever it is installed.
    if c.font_family.split(',').any(|f| f.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case(SHIPPED_MONO)) {
        c.extra_fonts.push(shipped_mono().clone());
    }
    rundr_settings::open_mono::add_to_terminal(&mut c);
    c
}

/// The monospace family the app carries (IBM Plex Mono, from the theme crate), by name.
pub const SHIPPED_MONO: &str = "IBM Plex Mono";

/// Its regular face, one allocation for every terminal (a font set is shared by pointer).
fn shipped_mono() -> &'static std::sync::Arc<[u8]> {
    static FACE: std::sync::OnceLock<std::sync::Arc<[u8]>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| std::sync::Arc::from(rune_theme_opencode::FONTS[1]))
}
