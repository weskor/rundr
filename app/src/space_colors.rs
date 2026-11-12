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

use crate::settings;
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
}

impl SpaceColors {
    /// What was kept (`$RUNDR_HOME/space-colors.json`); nothing in a scene.
    pub fn load() -> Self {
        let kept: Colors = if crate::scenes::requested() { Colors::new() } else { settings::load_json("space-colors.json").unwrap_or_default() };
        SpaceColors { written: String::new(), kept, theirs: Colors::new(), theirs_at: None }
    }

    /// Reads herdr-app's colours again when its file changed (a scene reads none: it never meets a person's files).
    fn read_theirs(&mut self) {
        if crate::scenes::requested() {
            return;
        }
        let path = herdr_app_dir().join("shared.json");
        let stamp = settings::mtime(&path).map(|at| (path.clone(), at));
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
        if text != self.written && settings::write_atomic(&settings::file("space-colors.json"), &text) {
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
    use super::*;

    /// The cases below are the outputs of herdr-app's own code (the `render()` pass of `defaults/mods/spaces/main.js` and the
    /// avatar's `[...name][0]?.toUpperCase() ?? "?"`), run with bun on the inputs shown.
    fn colors(pairs: &[(&str, &str)]) -> Colors {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    fn ids(ids: &[&'static str]) -> Vec<(&'static str, &'static str)> {
        ids.iter().map(|id| (*id, *id)).collect()
    }

    #[test]
    fn a_fresh_window_takes_the_palette_in_order_and_goes_round() {
        let got = assign(&Colors::new(), &ids(&["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"]));
        let want = colors(&[("s1", "ansi6"), ("s2", "ansi3"), ("s3", "ansi4"), ("s4", "ansi5"), ("s5", "ansi2"), ("s6", "ansi1"), ("s7", "ansi6"), ("s8", "ansi3")]);
        assert_eq!(got, want);
    }

    #[test]
    fn a_new_space_takes_the_colour_the_fewest_spaces_use_and_nothing_moves() {
        let kept = colors(&[("a", "ansi6"), ("b", "ansi6"), ("c", "ansi3"), ("d", "ansi4"), ("e", "ansi4"), ("f", "ansi4")]);
        let got = assign(&kept, &ids(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"]));
        let want = colors(&[("a", "ansi6"), ("b", "ansi6"), ("c", "ansi3"), ("d", "ansi4"), ("e", "ansi4"), ("f", "ansi4"), ("g", "ansi5"), ("h", "ansi2"), ("i", "ansi1"), ("j", "ansi3"), ("k", "ansi5")]);
        assert_eq!(got, want);
    }

    #[test]
    fn a_closed_space_is_forgotten_and_its_colour_is_free_again() {
        let kept = colors(&[("a", "ansi6"), ("b", "ansi3"), ("c", "ansi4"), ("gone", "ansi5")]);
        let got = assign(&kept, &ids(&["b", "c", "d", "e"]));
        assert_eq!(got, colors(&[("b", "ansi3"), ("c", "ansi4"), ("d", "ansi6"), ("e", "ansi5")]));
    }

    #[test]
    fn a_picked_colour_stays_and_counts_for_no_hue() {
        let got = assign(&colors(&[("a", "#ff00aa"), ("b", "ansi6")]), &ids(&["a", "b", "c", "d"]));
        assert_eq!(got, colors(&[("a", "#ff00aa"), ("b", "ansi6"), ("c", "ansi3"), ("d", "ansi4")]));
        // An empty entry is no colour at all.
        assert_eq!(assign(&colors(&[("a", ""), ("b", "ansi6")]), &ids(&["a", "b"])), colors(&[("a", "ansi3"), ("b", "ansi6")]));
    }

    #[test]
    fn the_home_folders_space_is_given_no_colour() {
        let spaces = [("p1", "~"), ("p2", "rundr"), ("p3", "~"), ("p4", "x")];
        assert_eq!(assign(&Colors::new(), &spaces), colors(&[("p2", "ansi6"), ("p4", "ansi3")]));
    }

    #[test]
    fn the_letter_is_the_first_character_of_the_name_upper_cased() {
        for (name, want) in [
            ("rundr", "R"),
            ("~", "~"),
            ("", "?"),
            ("ßeta", "SS"),
            ("émile", "É"),
            ("😀smile", "😀"),
            ("日本", "日"),
            ("e\u{301}x", "E"),
            ("ǆ", "Ǆ"),
            ("ﬁle", "FI"),
            ("Herdr App", "H"),
            ("-dash", "-"),
            ("42", "4"),
        ] {
            assert_eq!(letter(name), want, "{name:?}");
        }
    }

    #[test]
    fn herdr_apps_file_is_read_for_its_colours_only() {
        let text = r##"{"sidebar.width": 300, "space.colors": {"a": "ansi4", "b": "#ff00aa", "c": 7, "d": null}, "project.colors": {"z": "ansi1"}}"##;
        assert_eq!(read_herdr_app(text), colors(&[("a", "ansi4"), ("b", "#ff00aa")]));
        // 0.1.0 kept them under another word; a file that does not read has none.
        assert_eq!(read_herdr_app(r#"{"project.colors": {"z": "ansi1"}}"#), colors(&[("z", "ansi1")]));
        assert!(read_herdr_app("not json").is_empty() && read_herdr_app("[]").is_empty());
    }

    #[test]
    fn herdr_apps_colour_wins_and_the_rest_follow_the_rule_around_it() {
        let kept = colors(&[("a", "ansi6")]);
        let theirs = colors(&[("a", "ansi4"), ("b", "ansi4"), ("elsewhere", "ansi2")]);
        let got = after_herdr_app(&kept, &theirs, &[("a", "a"), ("b", "b"), ("c", "c")]);
        // `a` takes herdr-app's, `b` too, `c` the first colour nobody there uses, and a space not here is not kept.
        assert_eq!(got, colors(&[("a", "ansi4"), ("b", "ansi4"), ("c", "ansi6")]));
    }
}
