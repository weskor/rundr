//! `$RUNDR_HOME/settings.json` (default `~/.config/rundr`): how rundr looks. Written by
//! the Settings window, edited by hand, reloaded live (see `App::reload_settings`).
//! Per-window view state (focus, zoom, sidebar) lives apart, in `view.json` and `ui.json`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MIN_FONT: f32 = 8.0;
pub const MAX_FONT: f32 = 36.0;
pub const DEFAULT_FONT: f32 = 13.0;
/// How big the whole window is drawn, 1 = as designed (herdr-app's range).
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;

/// The zoom `steps` tenths from `zoom` (0 resets to 1), within the range.
pub fn next_zoom(zoom: f32, steps: i32) -> f32 {
    if steps == 0 {
        return 1.0;
    }
    (((zoom * 10.0).round() + steps as f32) / 10.0).clamp(MIN_ZOOM, MAX_ZOOM)
}

// A test's own folder for the files rundr writes (per thread, so tests don't meet).
#[cfg(test)]
thread_local! {
    pub static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// rundr's own folder: `$RUNDR_HOME`, else `~/.config/rundr`.
pub fn home_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(home) = TEST_HOME.with(|h| h.borrow().clone()) {
        return home;
    }
    match std::env::var_os("RUNDR_HOME").filter(|h| !h.is_empty()) {
        Some(h) => PathBuf::from(h),
        None => rundr_core::core_bin::home().join(".config").join("rundr"),
    }
}

pub fn file(name: &str) -> PathBuf {
    home_dir().join(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

impl Theme {
    pub fn parse(s: &str) -> Option<Theme> {
        match s {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            "system" => Some(Theme::System),
            _ => None,
        }
    }

    /// Whether to draw dark, given what the system says.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => system_dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The terminals' font family; empty: the system monospace.
    pub font: String,
    /// Points at zoom 1.
    pub font_size: f32,
    /// How big the whole window is drawn, terminals included (1 = as designed). The zoom keys
    /// change it.
    pub zoom: f32,
    pub theme: Theme,
    /// Space between a terminal's edge and its text, points: `[x, y]`.
    pub terminal_padding: [f32; 2],
    /// 0..1: below 1, what's behind a terminal shows through its background.
    pub terminal_opacity: f32,
    /// The WCAG contrast ratio text keeps against its background (1: leave colours alone).
    pub minimum_contrast: f32,
    /// A sound when an agent needs you or finishes unseen.
    pub sounds: bool,
    /// A system notification for the same.
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font: String::new(),
            font_size: DEFAULT_FONT,
            zoom: 1.0,
            theme: Theme::System,
            terminal_padding: [8.0, 6.0],
            terminal_opacity: 1.0,
            minimum_contrast: 1.0,
            sounds: true,
            notifications: true,
        }
    }
}

impl Settings {
    /// Values a hand edit can get wrong, put back in range.
    pub fn clamped(mut self) -> Self {
        self.font_size = if self.font_size.is_finite() { self.font_size.clamp(MIN_FONT, MAX_FONT) } else { DEFAULT_FONT };
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(MIN_ZOOM, MAX_ZOOM) } else { 1.0 };
        self.terminal_padding = self.terminal_padding.map(|p| if p.is_finite() { p.clamp(0.0, 64.0) } else { 0.0 });
        self.terminal_opacity = if self.terminal_opacity.is_finite() { self.terminal_opacity.clamp(0.0, 1.0) } else { 1.0 };
        self.minimum_contrast = if self.minimum_contrast.is_finite() { self.minimum_contrast.clamp(1.0, 21.0) } else { 1.0 };
        self
    }

    pub fn parse(text: &str) -> Result<Settings, String> {
        serde_json::from_str::<Settings>(text).map(Settings::clamped).map_err(|e| e.to_string())
    }

    /// Reads the file; a missing one is the defaults, a broken one says what's wrong.
    pub fn load(path: &Path) -> Result<Settings, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Settings::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }
}

/// Writes through a temporary file and a rename, so a reader never sees half a file.
pub fn write_atomic(path: &Path, text: &str) -> bool {
    // A scene is a fixture: it never writes a person's files.
    if crate::scenes::requested() {
        return true;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

pub fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults_and_wild_values_are_clamped() {
        let s = Settings::parse(r#"{"font_size": 400, "terminal_opacity": 3, "terminal_padding": [-4, 900], "minimum_contrast": 0}"#).unwrap();
        assert_eq!(s.font_size, MAX_FONT);
        assert_eq!(Settings::parse(r#"{"zoom": 9}"#).unwrap().zoom, MAX_ZOOM);
        assert_eq!(Settings::parse(r#"{"zoom": 0}"#).unwrap().zoom, MIN_ZOOM);
        assert_eq!(s.terminal_opacity, 1.0);
        assert_eq!(s.terminal_padding, [0.0, 64.0]);
        assert_eq!(s.minimum_contrast, 1.0);
        assert_eq!(s.theme, Theme::System);
        assert!(s.sounds && s.notifications);
        assert_eq!(Settings::parse("{}").unwrap(), Settings::default());
    }

    #[test]
    fn a_broken_file_says_why_and_a_missing_one_is_the_defaults() {
        assert!(Settings::parse(r#"{"theme": "purple"}"#).is_err());
        assert!(Settings::parse("{").is_err());
        assert_eq!(Settings::load(Path::new("/nonexistent/rundr/settings.json")).unwrap(), Settings::default());
    }

    #[test]
    fn settings_round_trip_through_their_text_and_the_file() {
        let dir = std::env::temp_dir().join(format!("rundr-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let s = Settings { font: "Menlo".into(), font_size: 15.0, theme: Theme::Dark, terminal_opacity: 0.9, ..Default::default() };
        assert!(write_atomic(&path, &s.text()));
        assert_eq!(Settings::load(&path).unwrap(), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zoom_moves_in_tenths_within_its_range_and_resets() {
        assert_eq!(next_zoom(1.0, 1), 1.1);
        assert_eq!(next_zoom(1.1, 1), 1.2);
        assert_eq!(next_zoom(1.0, -1), 0.9);
        assert_eq!(next_zoom(0.5, -1), MIN_ZOOM);
        assert_eq!(next_zoom(3.0, 1), MAX_ZOOM);
        assert_eq!(next_zoom(2.3, 0), 1.0);
    }

    #[test]
    fn the_theme_follows_the_system_only_when_asked() {
        assert!(Theme::Dark.dark(false));
        assert!(!Theme::Light.dark(true));
        assert!(Theme::System.dark(true));
        assert_eq!(Theme::parse("light"), Some(Theme::Light));
        assert_eq!(Theme::parse("x"), None);
    }
}
