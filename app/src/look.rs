//! What the settings and the terminal make of the foundation's tokens (`rundr_ui::theme`): [`apply`] hands the colour theme, the accent and the file badges' colour to
//! the process-wide places that keep them, and the terminal's colours and configuration are read from the theme in force here, because they name `Settings` and
//! `rundr-term`, which the foundation does not know.

use crate::settings::Settings;
use opencode_ui::palette::{self, Pal};
use rune::Color;
use rundr_term::config::{Config, Rgb, Theme};
use rundr_ui::theme::{self, ansi_set, pal};

/// What the settings say that the whole app reads from one place, not from its state: the colour theme and whether file-type badges are in colour.
pub fn apply(settings: &Settings) {
    theme::set_color_theme(&settings.color_theme);
    theme::set_accent(&settings.accent);
    crate::icons::set_coloured_files(settings.coloured_file_icons);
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

/// The terminal's whole configuration from the settings, at the screen's look.
pub fn terminal_config(settings: &Settings, dark: bool) -> Config {
    let mut c = Config {
        font_size: settings.font_size,
        padding: settings.terminal_padding,
        line_height: settings.terminal_line_height.factor(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use opencode_ui::themes;

    #[test]
    fn dark_and_light_take_the_themes_ground_and_the_settings_reach_the_terminal() {
        let s = Settings { font: "Menlo".into(), font_size: 15.0, terminal_opacity: 0.8, minimum_contrast: 4.5, terminal_padding: [3.0, 4.0], ..Default::default() };
        let dark = terminal_config(&s, true);
        assert_eq!(dark.theme.bg, rgb(pal(true).bg_base), "the terminal's ground is the theme's pane colour");
        assert_eq!(dark.theme.fg, rgb(pal(true).term_fg));
        assert_eq!((dark.font_family.as_str(), dark.font_size, dark.opacity, dark.padding), ("Menlo", 15.0, 0.8, [3.0, 4.0]));
        assert_eq!(dark.theme.minimum_contrast, 4.5);
        let light = terminal_config(&Settings::default(), false);
        assert_eq!(light.theme.bg, rgb(pal(false).bg_base));
        assert_eq!(light.theme.cursor, light.theme.fg, "the cursor is the ink");
        assert_ne!(light.theme.selection_bg, light.theme.bg, "a selection shows");
        assert_eq!(dark.theme.palette16.map(|c| (c.0, c.1, c.2)), ansi_set(true).map(|v| ((v >> 16) as u8, (v >> 8) as u8, v as u8)), "the ANSI colours are rundr's own");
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
    fn the_theme_names_the_space_hues_the_rule_hands_out_in_its_order() {
        let names: Vec<&str> = theme::SPACE_MARKS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, crate::space_colors::PALETTE, "the theme names what the rule hands out, in its order");
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (a, b) = (theme::luminance([a.0, a.1, a.2]), theme::luminance([b.0, b.1, b.2]));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The 16 ANSI colours against every theme's terminal ground, in both appearances: the colours that fall under 3:1 are listed, not changed (they are
    /// rundr's own, as OpenCode's are theirs). `RUNDR_WAVE1_ANSI_TABLE=<file>` writes the whole table as markdown.
    #[test]
    fn the_ansi_colours_against_every_themes_ground_are_tabulated_and_the_ones_under_three_to_one_listed() {
        let mut table = String::from("| theme | appearance | ground | foreground | ANSI under 3:1 (index: ratio) | worst |\n|---|---|---|---|---|---|\n");
        let mut with_low = 0;
        for t in themes::all().iter() {
            themes::set_active(&t.id);
            for dark in [true, false] {
                let theme = terminal_theme_of(palette::pal(dark), 1.0);
                let low: Vec<(usize, f64)> = theme.palette16.iter().enumerate().map(|(i, c)| (i, contrast(*c, theme.bg))).filter(|(_, r)| *r < 3.0).collect();
                let worst = theme.palette16.iter().map(|c| contrast(*c, theme.bg)).fold(f64::MAX, f64::min);
                let fg = contrast(theme.fg, theme.bg);
                assert!(fg.is_finite() && worst.is_finite() && (1.0..=21.0).contains(&fg), "{} {dark}: {fg}", t.id);
                with_low += usize::from(!low.is_empty());
                let list = low.iter().map(|(i, r)| format!("{i}: {r:.2}")).collect::<Vec<_>>().join(", ");
                table += &format!(
                    "| {} | {} | #{:02x}{:02x}{:02x} | {fg:.1}:1 | {} | {worst:.2}:1 |\n",
                    t.name,
                    if dark { "dark" } else { "light" },
                    theme.bg.0,
                    theme.bg.1,
                    theme.bg.2,
                    if list.is_empty() { "none".to_owned() } else { list }
                );
            }
        }
        eprintln!("{with_low} of {} theme halves have an ANSI colour under 3:1", themes::all().len() * 2);
        if let Ok(path) = std::env::var("RUNDR_WAVE1_ANSI_TABLE") {
            std::fs::write(path, table).unwrap();
        }
        // A table that says nothing is a bug in the table: the dark set on a light ground and the light set on a dark one cannot all pass.
        assert!(with_low > 0 && with_low < themes::all().len() * 2, "{with_low}");
    }
}
