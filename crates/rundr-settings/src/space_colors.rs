//! A space's avatar colour and letter, by herdr-app's rules (`defaults/mods/spaces/main.js`, which
//! `picker/main.js` repeats), so one space looks the same in both apps.
//!
//! - **The letter** is the first character of the space's name (`Model::space_name`: its own name, else
//!   its folder's), upper-cased, `?` when the name is empty. "Character" is a Unicode scalar, as the mod's
//!   `[...name][0]` takes it, and upper-casing may make two (`ß` is `SS`).
//! - **The colour** is kept per space id (herdr-app: `space.colors` in its `shared.json`) as a name
//!   from a palette of six or a picked `#rrggbb`. A space seen without one is given, once, the palette
//!   colour the fewest spaces use (the first of them, in palette order), spaces taken in the model's
//!   order; entries of spaces that no longer exist are dropped. Nothing is derived from the id, so adding,
//!   closing or renaming a space moves no other colour. A space named `~` (the home folder) is given none.
//!   (A project with no space open has no space to take one from: its header uses `tree::tone`, a hue chosen from the
//!   repository's id; that is a fallback in the sidebar's drawing, never stored here.)
//! - **What a name means** is `theme::space_mark`.
//!
//! herdr-app keeps its map in its own folder, so rundr keeps its own (`$RUNDR_HOME/space-colors.json`, same
//! shape) and, where herdr-app's file is there, takes herdr-app's colour for every space it names: that is
//! what makes the same space the same colour in both. Nothing is ever written to herdr-app's file.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

/// herdr-app's palette, in its order (the theme names of the six hues).
pub const PALETTE: [&str; 6] = ["ansi6", "ansi3", "ansi4", "ansi5", "ansi2", "ansi1"];

/// What the sidebar draws for a space with no colour yet (the mod's own `?? "ansi6"`).
pub const FALLBACK: &str = PALETTE[0];

/// The name of the home folder's space, which is given no colour.
const HOME: &str = "~";

/// Space id → a palette name or `#rrggbb`.
pub type Colors = BTreeMap<String, String>;

/// The letter on a space's avatar.
pub fn letter(name: &str) -> String {
    name.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

/// `kept` after herdr-app's pass over `spaces` (id and name, in the model's order).
pub fn assign(kept: &Colors, spaces: &[(&str, &str)]) -> Colors {
    let mut next: Colors = kept.iter().filter(|(id, _)| spaces.iter().any(|(s, _)| s == id)).map(|(id, c)| (id.clone(), c.clone())).collect();
    for (id, name) in spaces {
        if next.get(*id).is_some_and(|c| !c.is_empty()) || *name == HOME {
            continue;
        }
        let uses = |colour: &str| next.values().filter(|v| *v == colour).count();
        let mut best = PALETTE[0];
        for colour in PALETTE {
            if uses(colour) < uses(best) {
                best = colour;
            }
        }
        next.insert((*id).to_owned(), best.to_owned());
    }
    next
}

/// herdr-app's folder: `$HERDR_APP_HOME`, else `$XDG_CONFIG_HOME/herdr-app`, else `~/.config/herdr-app`.
fn herdr_app_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("HERDR_APP_HOME").unwrap_or_else(|| var("XDG_CONFIG_HOME").unwrap_or_else(|| rundr_core::core_bin::home().join(".config")).join("herdr-app"))
}

/// The colours herdr-app's `shared.json` holds (`space.colors`, else 0.1.0's `project.colors`). Anything that is
/// not text is left out, as a hand edit may have made it.
fn read_herdr_app(text: &str) -> Colors {
    let Ok(serde_json::Value::Object(shared)) = serde_json::from_str::<serde_json::Value>(text) else { return Colors::new() };
    let Some(serde_json::Value::Object(map)) = shared.get("space.colors").or_else(|| shared.get("project.colors")) else { return Colors::new() };
    map.iter().filter_map(|(id, v)| v.as_str().map(|c| (id.clone(), c.to_owned()))).collect()
}

/// The colours rundr keeps, and herdr-app's, as last read.
pub struct SpaceColors {
    pub kept: Colors,
    written: String,
    theirs: Colors,
    theirs_at: Option<(PathBuf, SystemTime)>,
    scene: bool,
}

impl SpaceColors {
    /// What was kept (`$RUNDR_HOME/space-colors.json`); nothing in a `scene` (a run asked for one meets no person's files).
    pub fn load(scene: bool) -> Self {
        let kept: Colors = if scene { Colors::new() } else { crate::load_json("space-colors.json").unwrap_or_default() };
        SpaceColors { written: String::new(), kept, theirs: Colors::new(), theirs_at: None, scene }
    }

    /// Reads herdr-app's colours again when its file changed (a scene reads none: it never meets a person's files).
    fn read_theirs(&mut self) {
        if self.scene {
            return;
        }
        let path = herdr_app_dir().join("shared.json");
        let stamp = crate::mtime(&path).map(|at| (path.clone(), at));
        if stamp != self.theirs_at {
            self.theirs = std::fs::read_to_string(&path).map(|t| read_herdr_app(&t)).unwrap_or_default();
            self.theirs_at = stamp;
        }
    }

    /// The pass over `spaces` as the model has them now, with herdr-app's colour for every space it has one for.
    /// Returns whether the colours changed (and were saved).
    pub fn sync(&mut self, spaces: &[(&str, &str)]) -> bool {
        self.read_theirs();
        let next = after_herdr_app(&self.kept, &self.theirs, spaces);
        if next == self.kept {
            return false;
        }
        self.kept = next;
        let text = serde_json::to_string_pretty(&self.kept).unwrap_or_default() + "\n";
        if text != self.written && crate::write_atomic(&crate::file("space-colors.json"), &text) {
            self.written = text;
        }
        true
    }
}

/// `kept` with herdr-app's colour for each of `spaces` it has one for, then the pass.
fn after_herdr_app(kept: &Colors, theirs: &Colors, spaces: &[(&str, &str)]) -> Colors {
    let mut taken = kept.clone();
    for (id, colour) in theirs {
        if spaces.iter().any(|(s, _)| s == id) && !colour.is_empty() {
            taken.insert(id.clone(), colour.clone());
        }
    }
    assign(&taken, spaces)
}

#[cfg(test)]
mod tests {
    

}
