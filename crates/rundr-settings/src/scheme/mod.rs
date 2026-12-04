//! Terminal colour schemes: what rundr keeps of a Ghostty theme or an iTerm2 `.itermcolors` file, in its own small JSON
//! (`terminal-colors/<name>.json` in rundr's folder), so the scheme keeps working when its source moves.
//!
//! A [`Scheme`] has a light and a dark [`Variant`], or one that stands for both. The parsers ([`ghostty`], [`iterm`]) are pure and give a whole variant or an error naming
//! the key that is wrong; nothing is half applied. [`store`] reads and writes the files (blocking: a worker calls it).

pub mod ghostty;
pub mod iterm;
pub mod store;

use serde::{Deserialize, Serialize};

/// An sRGB colour.
pub type Rgb = [u8; 3];

/// Text on its background under this ratio gets a quiet warning in the Settings row.
pub const LEGIBLE: f32 = 3.0;

/// Why a file is not a scheme. Names the key at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem(pub String);

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One appearance of a scheme: the 16 ANSI colours, the ground, the text and the optional cursor and selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub palette: [Rgb; 16],
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Option<Rgb>,
    pub cursor_text: Option<Rgb>,
    pub selection_background: Option<Rgb>,
    pub selection_foreground: Option<Rgb>,
}

/// An imported scheme. At least one of `light` and `dark` is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    /// What the setting stores and the file is named after ([`clean_name`]).
    pub name: String,
    pub light: Option<Variant>,
    pub dark: Option<Variant>,
}

impl Scheme {
    /// The variant for an appearance; a scheme with one serves both.
    pub fn variant(&self, dark: bool) -> &Variant {
        let (own, other) = if dark { (&self.dark, &self.light) } else { (&self.light, &self.dark) };
        own.as_ref().or(other.as_ref()).expect("a scheme has a variant")
    }

    /// Whether one variant stands for both appearances (the row says so).
    pub fn is_single(&self) -> bool {
        self.light.is_none() || self.dark.is_none()
    }
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn luminance([r, g, b]: Rgb) -> f32 {
    let ch = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

impl Variant {
    /// Whether the text on the ground is under [`LEGIBLE`]: the scheme is kept as it is, the row says so.
    pub fn is_dim(&self) -> bool {
        contrast(self.foreground, self.background) < LEGIBLE
    }
}

/// A file name made of a name: letters, digits, spaces and `-_.+()` stay, everything else (a path separator among it) becomes `_`; no leading dot; at most 64 characters; never empty.
pub fn clean_name(name: &str) -> String {
    let kept: String = name.trim().chars().map(|c| if c.is_alphanumeric() || " -_.+()".contains(c) { c } else { '_' }).take(64).collect();
    let kept = kept.trim_start_matches('.').trim().to_owned();
    if kept.is_empty() { "scheme".to_owned() } else { kept }
}

pub(crate) fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// `#rrggbb`, `rrggbb` or `#rgb`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let h = text.trim().trim_start_matches('#');
    if !h.is_ascii() {
        return None;
    }
    let digit = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        6 => Some([digit(&h[0..2])?, digit(&h[2..4])?, digit(&h[4..6])?]),
        3 => Some([digit(&h[0..1])? * 17, digit(&h[1..2])? * 17, digit(&h[2..3])? * 17]),
        _ => None,
    }
}

// ---- rundr's own file ----------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct FileVariant {
    palette: Vec<String>,
    background: String,
    foreground: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection_foreground: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    light: Option<FileVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dark: Option<FileVariant>,
}

const VERSION: u32 = 1;

impl FileVariant {
    fn of(v: &Variant) -> FileVariant {
        let some = |c: Option<Rgb>| c.map(hex);
        FileVariant {
            palette: v.palette.iter().copied().map(hex).collect(),
            background: hex(v.background),
            foreground: hex(v.foreground),
            cursor: some(v.cursor),
            cursor_text: some(v.cursor_text),
            selection_background: some(v.selection_background),
            selection_foreground: some(v.selection_foreground),
        }
    }

    fn read(&self, which: &str) -> Result<Variant, Problem> {
        let color = |key: &str, v: &str| parse_hex(v).ok_or_else(|| Problem(format!("{which}.{key} is {v:?}, not a colour")));
        let option = |key: &str, v: &Option<String>| v.as_deref().map(|v| color(key, v)).transpose();
        if self.palette.len() != 16 {
            return Err(Problem(format!("{which}.palette has {} colours, not 16", self.palette.len())));
        }
        let mut palette = [[0; 3]; 16];
        for (i, v) in self.palette.iter().enumerate() {
            palette[i] = color(&format!("palette[{i}]"), v)?;
        }
        Ok(Variant {
            palette,
            background: color("background", &self.background)?,
            foreground: color("foreground", &self.foreground)?,
            cursor: option("cursor", &self.cursor)?,
            cursor_text: option("cursor_text", &self.cursor_text)?,
            selection_background: option("selection_background", &self.selection_background)?,
            selection_foreground: option("selection_foreground", &self.selection_foreground)?,
        })
    }
}

impl Scheme {
    /// The text of `terminal-colors/<name>.json`.
    pub fn to_json(&self) -> String {
        let file = File { version: VERSION, name: self.name.clone(), light: self.light.as_ref().map(FileVariant::of), dark: self.dark.as_ref().map(FileVariant::of) };
        serde_json::to_string_pretty(&file).unwrap_or_default() + "\n"
    }

    /// A scheme from the text of its file: whole, or the key that is wrong.
    pub fn from_json(text: &str) -> Result<Scheme, Problem> {
        let file: File = serde_json::from_str(text).map_err(|e| Problem(format!("not a colour scheme file: {e}")))?;
        if file.version != VERSION {
            return Err(Problem(format!("version {} is not one this rundr reads", file.version)));
        }
        let (light, dark) = (file.light.map(|v| v.read("light")).transpose()?, file.dark.map(|v| v.read("dark")).transpose()?);
        if light.is_none() && dark.is_none() {
            return Err(Problem("it has neither a light nor a dark variant".to_owned()));
        }
        Ok(Scheme { name: file.name, light, dark })
    }
}

/// The scheme the terminals draw in, shared by every window of the process: set once it is read (off the UI thread), read by every terminal's configuration.
static ACTIVE: std::sync::RwLock<Option<std::sync::Arc<Scheme>>> = std::sync::RwLock::new(None);

/// The scheme in force (none: the app's theme colours the terminals).
pub fn active() -> Option<std::sync::Arc<Scheme>> {
    ACTIVE.read().ok().and_then(|a| a.clone())
}

/// Puts a scheme in force, or none.
pub fn set_active(scheme: Option<Scheme>) {
    if let Ok(mut a) = ACTIVE.write() {
        *a = scheme.map(std::sync::Arc::new);
    }
}

#[cfg(test)]
mod tests;
