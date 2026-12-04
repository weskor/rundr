//! The imported schemes on disk: `terminal-colors/<name>.json` in rundr's folder. Everything here blocks; a worker calls it, never the window's thread.

use super::{Problem, Scheme, clean_name, ghostty, iterm};
use std::path::{Path, PathBuf};

/// The folder of the imported schemes.
pub fn dir() -> PathBuf {
    crate::file("terminal-colors")
}

fn path_of(name: &str) -> PathBuf {
    dir().join(format!("{}.json", clean_name(name)))
}

/// The names of the imported schemes, sorted. A file that is not a scheme's is not listed, nor is one whose name `load` would clean into another file's (it could not be loaded).
pub fn list() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.path().file_stem().and_then(|s| s.to_str()).map(str::to_owned).filter(|_| e.path().extension().is_some_and(|x| x == "json")))
        .filter(|n| clean_name(n) == *n)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Reads an imported scheme by the name the setting stores. A missing or broken file says so.
pub fn load(name: &str) -> Result<Scheme, Problem> {
    let path = path_of(name);
    let text = std::fs::read_to_string(&path).map_err(|e| Problem(format!("{} cannot be read: {e}", crate::shown(&path))))?;
    Scheme::from_json(&text).map_err(|p| Problem(format!("{}: {p}", crate::shown(&path))))
}

/// A scheme kept: the name it is under, and whether it replaced one that was there (an import again of the same source, or of one whose name cleans to the same: `a:b` and `a_b`).
pub struct Saved {
    pub name: String,
    pub replaced: bool,
}

/// Keeps a copy of `scheme` (written whole, through a temporary file). An import of a name that is already there replaces it: the person asked for it, and is told.
pub fn save(scheme: &Scheme) -> Result<Saved, Problem> {
    let name = clean_name(&scheme.name);
    let scheme = Scheme { name: name.clone(), ..scheme.clone() };
    let path = path_of(&name);
    let replaced = path.exists();
    if crate::write_atomic(&path, &scheme.to_json()) { Ok(Saved { name, replaced }) } else { Err(Problem(format!("{} cannot be written", crate::shown(&path)))) }
}

/// The text of a file with a size cap: a colour scheme is a few kilobytes. The path is looked at first (opening a pipe would wait), then the open file is: what the path names
/// can change between the two, and what is read is never more than the cap, whatever it has become.
fn read_small(path: &Path) -> Result<String, Problem> {
    use std::io::Read as _;
    const CAP: u64 = 1 << 20;
    let unread = |e: std::io::Error| Problem(format!("{} cannot be read: {e}", path.display()));
    let not_scheme = || Problem(format!("{} is not a colour scheme file", path.display()));
    if !std::fs::metadata(path).map_err(unread)?.is_file() {
        return Err(not_scheme());
    }
    let file = std::fs::File::open(path).map_err(unread)?;
    let meta = file.metadata().map_err(unread)?;
    if !meta.is_file() || meta.len() > CAP {
        return Err(not_scheme());
    }
    let mut text = String::new();
    file.take(CAP + 1).read_to_string(&mut text).map_err(unread)?;
    if text.len() as u64 > CAP { Err(not_scheme()) } else { Ok(text) }
}

fn theme_variant(name: &str, env: &ghostty::Env) -> Result<super::Variant, Problem> {
    let path = ghostty::find_theme(name, &env.theme_dirs(), |p| p.is_file())?;
    ghostty::parse_theme(&read_small(&path)?).map_err(|p| Problem(format!("theme {name:?}: {p}")))
}

/// What a Ghostty config names, read from its theme files: two variants when it names two themes.
fn from_names(names: &ghostty::ThemeNames, env: &ghostty::Env) -> Result<Scheme, Problem> {
    if names.light == names.dark {
        let v = theme_variant(&names.dark, env)?;
        return Ok(Scheme { name: clean_name(&names.dark), light: None, dark: Some(v) });
    }
    let (light, dark) = (theme_variant(&names.light, env)?, theme_variant(&names.dark, env)?);
    Ok(Scheme { name: clean_name(&format!("{} + {}", names.light, names.dark)), light: Some(light), dark: Some(dark) })
}

/// The scheme a file holds: an iTerm2 file, a Ghostty theme, or a Ghostty config that names a theme. Named after the file (a config: after its theme).
pub fn read_source(path: &Path, env: &ghostty::Env) -> Result<Scheme, Problem> {
    let text = read_small(path)?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("scheme");
    let plist = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("itermcolors")) || text.trim_start().starts_with("<?xml") || text.contains("<plist");
    if plist {
        let v = iterm::parse(&text).map_err(|p| Problem(format!("{}: {p}", path.display())))?;
        return Ok(Scheme { name: clean_name(stem), light: None, dark: Some(v) });
    }
    match ghostty::parse_source(&text).map_err(|p| Problem(format!("{}: {p}", path.display())))? {
        ghostty::Source::Theme(v) => Ok(Scheme { name: clean_name(stem), light: None, dark: Some(v) }),
        ghostty::Source::Config(names) => from_names(&names, env),
    }
}

/// Whether the person has a Ghostty config, and where.
pub fn ghostty_config(env: &ghostty::Env) -> Option<PathBuf> {
    env.config_paths().into_iter().find(|p| p.is_file())
}

/// The scheme of the person's own Ghostty config.
pub fn read_ghostty(env: &ghostty::Env) -> Result<Scheme, Problem> {
    let path = ghostty_config(env).ok_or_else(|| Problem("there is no Ghostty config".to_owned()))?;
    let names = ghostty::config_theme(&read_small(&path)?).map_err(|p| Problem(format!("{}: {p}", path.display())))?.ok_or_else(|| Problem(format!("{} names no theme", path.display())))?;
    from_names(&names, env)
}
