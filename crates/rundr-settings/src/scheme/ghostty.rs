//! Ghostty's theme files and its config: `key = value` lines, `#` comments on lines of their own. A theme has `palette = N=#rrggbb` (0 to 15 are read, the 256-colour extension
//! is allowed and left), `background`, `foreground` and optionally `cursor-color`, `cursor-text`, `selection-background`, `selection-foreground`. A config names its theme
//! (`theme = name`, or `theme = light:a,dark:b`), which is a file in Ghostty's theme folders.

use super::{Problem, Rgb, Variant, parse_hex};
use std::path::{Path, PathBuf};

/// The theme or themes a config names. One name is both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeNames {
    pub light: String,
    pub dark: String,
}

/// What a file given to "Import…" turned out to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Theme(Variant),
    Config(ThemeNames),
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v).trim()
}

/// The `(line number, key, value)` of every setting line.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str, &str)> {
    text.lines().enumerate().filter_map(|(i, line)| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        Some((i + 1, key.trim(), unquote(value)))
    })
}

/// A theme file. All of it or the line that is wrong.
pub fn parse_theme(text: &str) -> Result<Variant, Problem> {
    let mut palette: [Option<Rgb>; 16] = [None; 16];
    let (mut background, mut foreground) = (None, None);
    let (mut cursor, mut cursor_text, mut selection_background, mut selection_foreground) = (None, None, None, None);
    for (n, key, value) in lines(text) {
        let colour = |what: &str, v: &str| parse_hex(unquote(v)).ok_or_else(|| Problem(format!("line {n}: {what} is {v:?}, not a colour (#rrggbb)")));
        // `cell-foreground` and `cell-background` mean the cell's own: nothing of the scheme's.
        let optional = |v: &str| if v.is_empty() || v.starts_with("cell-") { Ok(None) } else { colour(key, v).map(Some) };
        match key {
            "palette" => {
                let (index, colour_text) = value.split_once('=').ok_or_else(|| Problem(format!("line {n}: palette is {value:?}, not N=#rrggbb")))?;
                let index: usize = index.trim().parse().map_err(|_| Problem(format!("line {n}: palette index {:?} is not a number from 0 to 255", index.trim())))?;
                if index > 255 {
                    return Err(Problem(format!("line {n}: palette index {index} is over 255")));
                }
                let c = colour(&format!("palette {index}"), colour_text)?;
                if index < 16 {
                    palette[index] = Some(c);
                }
            }
            "background" => background = Some(colour(key, value)?),
            "foreground" => foreground = Some(colour(key, value)?),
            "cursor-color" => cursor = optional(value)?,
            "cursor-text" => cursor_text = optional(value)?,
            "selection-background" => selection_background = optional(value)?,
            "selection-foreground" => selection_foreground = optional(value)?,
            _ => {}
        }
    }
    let mut all = [[0; 3]; 16];
    for (i, c) in palette.iter().enumerate() {
        all[i] = c.ok_or_else(|| Problem(format!("palette {i} is missing")))?;
    }
    Ok(Variant {
        palette: all,
        background: background.ok_or_else(|| Problem("background is missing".to_owned()))?,
        foreground: foreground.ok_or_else(|| Problem("foreground is missing".to_owned()))?,
        cursor,
        cursor_text,
        selection_background,
        selection_foreground,
    })
}

/// The theme a config names (the last `theme` line wins), if it names one. `light:a,dark:b` in either order; a half that is missing takes the other's name.
pub fn config_theme(text: &str) -> Result<Option<ThemeNames>, Problem> {
    let Some((n, value)) = lines(text).filter(|(_, k, _)| *k == "theme").map(|(n, _, v)| (n, v)).last() else { return Ok(None) };
    if value.is_empty() {
        return Ok(None);
    }
    if !value.contains(':') || value.starts_with('/') {
        return Ok(Some(ThemeNames { light: value.to_owned(), dark: value.to_owned() }));
    }
    let (mut light, mut dark) = (None, None);
    for part in value.split(',') {
        match part.trim().split_once(':') {
            Some(("light", name)) => light = Some(unquote(name).to_owned()),
            Some(("dark", name)) => dark = Some(unquote(name).to_owned()),
            _ => return Err(Problem(format!("line {n}: theme is {value:?}, not a name or light:a,dark:b"))),
        }
    }
    match (light, dark) {
        (Some(l), Some(d)) if !l.is_empty() && !d.is_empty() => Ok(Some(ThemeNames { light: l, dark: d })),
        (Some(one), None) | (None, Some(one)) if !one.is_empty() => Ok(Some(ThemeNames { light: one.clone(), dark: one })),
        _ => Err(Problem(format!("line {n}: theme is {value:?}, not a name or light:a,dark:b"))),
    }
}

/// A file given to "Import…": a theme, or a config that names one (it has a `theme` line and no palette or ground of its own).
pub fn parse_source(text: &str) -> Result<Source, Problem> {
    let own = lines(text).any(|(_, k, _)| matches!(k, "palette" | "background" | "foreground"));
    match config_theme(text)? {
        Some(names) if !own => Ok(Source::Config(names)),
        _ => parse_theme(text).map(Source::Theme),
    }
}

/// What decides where Ghostty keeps its files on this machine.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: PathBuf,
    /// `$XDG_CONFIG_HOME`.
    pub xdg_config: Option<PathBuf>,
    /// The theme folders Ghostty ships with, after the person's own ([`shipped`]).
    pub shipped: Vec<PathBuf>,
    pub mac: bool,
}

/// Where Ghostty's own themes are: `$GHOSTTY_RESOURCES_DIR` where a running Ghostty set it, the app's bundle on a Mac, the system's share folders elsewhere.
pub fn shipped(home: &Path, resources: Option<&Path>, mac: bool) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = resources.iter().map(|r| r.join("themes")).collect();
    if mac {
        dirs.push(PathBuf::from("/Applications/Ghostty.app/Contents/Resources/ghostty/themes"));
        dirs.push(home.join("Applications/Ghostty.app/Contents/Resources/ghostty/themes"));
    } else {
        dirs.extend(["/usr/share/ghostty/themes", "/usr/local/share/ghostty/themes", "/opt/ghostty/share/ghostty/themes"].map(PathBuf::from));
    }
    dirs
}

impl Env {
    pub fn current() -> Env {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = rundr_core::core_bin::home();
        let mac = cfg!(target_os = "macos");
        Env { xdg_config: var("XDG_CONFIG_HOME"), shipped: shipped(&home, var("GHOSTTY_RESOURCES_DIR").as_deref(), mac), home, mac }
    }

    fn config_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.xdg_config.clone().unwrap_or_else(|| self.home.join(".config")).join("ghostty")];
        if self.mac {
            dirs.push(self.home.join("Library/Application Support/com.mitchellh.ghostty"));
        }
        dirs
    }

    /// Where the config may be, first choice first.
    pub fn config_paths(&self) -> Vec<PathBuf> {
        self.config_dirs().into_iter().map(|d| d.join("config")).collect()
    }

    /// Where a theme named `name` may be: the person's own folders, then what Ghostty ships.
    pub fn theme_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = self.config_dirs().into_iter().map(|d| d.join("themes")).collect();
        dirs.extend(self.shipped.iter().cloned());
        dirs
    }
}

/// Where the theme `name` is: an absolute path as it is, a name in the first of `dirs` that has it. A name with a separator in it is not looked up.
pub fn find_theme(name: &str, dirs: &[PathBuf], is_file: impl Fn(&Path) -> bool) -> Result<PathBuf, Problem> {
    let path = Path::new(name);
    if path.is_absolute() {
        return if is_file(path) { Ok(path.to_owned()) } else { Err(Problem(format!("theme {name:?} is not a file"))) };
    }
    if name.is_empty() || name.contains(['/', '\\']) || name == ".." {
        return Err(Problem(format!("theme {name:?} is not a theme name")));
    }
    dirs.iter().map(|d| d.join(name)).find(|p| is_file(p)).ok_or_else(|| Problem(format!("no theme named {name:?} in Ghostty's theme folders")))
}
