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
/// How often the review of each work item is polled, in seconds: the default, and the range a value is put
/// back into (`gh` and `glab` are rate limited, and a poll runs a few processes).
pub const DEFAULT_POLL: u64 = 60;
pub const MIN_POLL: u64 = 15;
pub const MAX_POLL: u64 = 3600;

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

/// A file of rundr's own as `T`: `None` when it is missing, or when it does not read: that one is set aside as
/// `<name>.broken` first, so the defaults that replace it on the next save do not destroy what was in it.
pub fn load_json<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    let text = std::fs::read_to_string(file(name)).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(_) => {
            let _ = std::fs::rename(file(name), file(&format!("{name}.broken")));
            None
        }
    }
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

/// Whether the terminals' text gets macOS font smoothing's stem thickening (`rundr_term::Smoothing`): `auto` does what rune
/// does to its own text on this platform (thickens everywhere today), so the terminal weighs what the chrome beside it does;
/// `on` and `off` force it either way, to see the difference or to turn it off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSmoothing {
    #[default]
    Auto,
    On,
    Off,
}

impl TextSmoothing {
    pub const ALL: [TextSmoothing; 3] = [TextSmoothing::Auto, TextSmoothing::On, TextSmoothing::Off];

    pub fn parse(s: &str) -> Option<TextSmoothing> {
        match s {
            "auto" => Some(TextSmoothing::Auto),
            "on" => Some(TextSmoothing::On),
            "off" => Some(TextSmoothing::Off),
            _ => None,
        }
    }

    pub fn term(self) -> rundr_term::Smoothing {
        match self {
            TextSmoothing::Auto => rundr_term::Smoothing::Auto,
            TextSmoothing::On => rundr_term::Smoothing::On,
            TextSmoothing::Off => rundr_term::Smoothing::Off,
        }
    }
}

/// The `lead` group of `settings.json`: the orchestrating agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeadSettings {
    /// Which agent runs as the lead, and the default for `rundr work start --agent`.
    pub agent: rundr_lead::Agent,
    /// Let the lead agent merge a request itself when it turns ready (`rundr review merge` from inside an hc
    /// terminal refuses otherwise). The Merge button in the app always asks you first.
    pub merge_when_ready: bool,
    /// Seconds between polls of each work item's request (`MIN_POLL` to `MAX_POLL`).
    pub poll_seconds: u64,
}

impl Default for LeadSettings {
    fn default() -> Self {
        LeadSettings { agent: rundr_lead::Agent::default(), merge_when_ready: false, poll_seconds: DEFAULT_POLL }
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
    /// Stem thickening of the terminals' text: `auto`, `on` or `off`.
    pub terminal_smoothing: TextSmoothing,
    /// A sound when an agent needs you or finishes unseen.
    pub sounds: bool,
    /// A system notification for the same.
    pub notifications: bool,
    /// The lead agent and its review polling.
    pub lead: LeadSettings,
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
            terminal_smoothing: TextSmoothing::Auto,
            sounds: true,
            notifications: true,
            lead: LeadSettings::default(),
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
        self.lead.poll_seconds = self.lead.poll_seconds.clamp(MIN_POLL, MAX_POLL);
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
    #[test]
    fn a_file_that_does_not_read_is_set_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("rundr-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        super::TEST_HOME.with(|h| *h.borrow_mut() = Some(dir.clone()));
        std::fs::write(dir.join("agents.json"), "{ not json").unwrap();
        assert!(super::load_json::<crate::agents::Tracker>("agents.json").is_none());
        assert_eq!(std::fs::read_to_string(dir.join("agents.json.broken")).unwrap(), "{ not json", "kept for the person to look at");
        assert!(!dir.join("agents.json").exists());
        // An odd value in one field resets that field, not the file: pins and stamps survive.
        std::fs::write(dir.join("agents.json"), r#"{"pins": ["t4"], "sort": "sideways"}"#).unwrap();
        let t: crate::agents::Tracker = super::load_json("agents.json").unwrap();
        assert_eq!((t.pins, t.sort), (vec!["t4".to_owned()], crate::agents::Sort::Project));
    }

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
        // The lead's group is optional, and each of its keys too; merging is off until it is turned on.
        assert!(!s.lead.merge_when_ready && s.lead.agent == rundr_lead::Agent::Claude);
        let lead = Settings::parse(r#"{"lead": {"agent": "omp"}}"#).unwrap().lead;
        assert!(lead.agent == rundr_lead::Agent::Omp && !lead.merge_when_ready);
        assert!(Settings::parse(r#"{"lead": {"merge_when_ready": true}}"#).unwrap().lead.merge_when_ready);
        // How often to poll: a default, and a hand edit is put back into range.
        assert_eq!(lead.poll_seconds, DEFAULT_POLL);
        assert_eq!(Settings::parse(r#"{"lead": {"poll_seconds": 1}}"#).unwrap().lead.poll_seconds, MIN_POLL);
        assert_eq!(Settings::parse(r#"{"lead": {"poll_seconds": 120}}"#).unwrap().lead.poll_seconds, 120);
        assert_eq!(Settings::parse(r#"{"lead": {"poll_seconds": 99999999}}"#).unwrap().lead.poll_seconds, MAX_POLL);
        assert!(Settings::parse(r#"{"lead": {"agent": "gpt"}}"#).is_err());
        assert_eq!(Settings::parse("{}").unwrap(), Settings::default());
    }

    #[test]
    fn the_smoothing_setting_reads_auto_on_and_off_and_nothing_else() {
        assert_eq!(Settings::default().terminal_smoothing, TextSmoothing::Auto);
        for (text, want) in [("auto", TextSmoothing::Auto), ("on", TextSmoothing::On), ("off", TextSmoothing::Off)] {
            assert_eq!(Settings::parse(&format!(r#"{{"terminal_smoothing": "{text}"}}"#)).unwrap().terminal_smoothing, want);
            assert_eq!(TextSmoothing::parse(text), Some(want));
        }
        assert!(Settings::parse(r#"{"terminal_smoothing": "heavy"}"#).is_err());
        assert_eq!(TextSmoothing::parse("heavy"), None);
        let s = Settings { terminal_smoothing: TextSmoothing::Off, ..Default::default() };
        assert!(s.text().contains(r#""terminal_smoothing": "off""#), "written where a person looks for it");
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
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
