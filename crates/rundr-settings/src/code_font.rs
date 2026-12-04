//! The code font of the windows (`Settings::code_font`): the one font of every monospace text of the app that is not the terminal (diffs, excerpts, Read pages, paths,
//! figures, the Files viewer, inline code). OpenCode's choice (`features/settings/src/types.rs`, `CODE_FONTS`, `opencode#64797`): OpenMono by default, a system monospace,
//! or an installed family typed by name; rundr also keeps IBM Plex Mono, its font before OpenMono. The choice is **saved by name** (`"OpenMono"`, `"IBM Plex Mono"`,
//! `"System monospace"`, or the family typed), so no setting is read for what a person did not choose.
//!
//! A file from before this list has `""` (the old switch's IBM Plex Mono, which it also wrote for "never chose"): that is the new default, as OpenCode's own migration
//! moved the names its older versions wrote for an untouched setting. A name that is a choice stays; a family typed by hand stays (its name cleaned of what a family
//! list cannot hold). Nobody is moved off a choice they made after this change.

/// OpenMono, the default: the font the app carries, with the Nerd Fonts icons it adds.
pub const OPEN_MONO: &str = "OpenMono";
/// IBM Plex Mono, the font the theme carries.
pub const PLEX: &str = "IBM Plex Mono";
/// The system's monospace (`ui-monospace`: SF Mono on a Mac).
pub const SYSTEM: &str = "System monospace";

/// The families behind the monospace slot for each choice, as OpenCode's `CODE_FONTS` write them: what the choice has not got is OpenMono's icons, then the family that
/// is always there, so a glyph a font lacks is drawn and never a box.
pub const OPEN_MONO_STACK: &str = "OpenMono, OpenMono Icons, IBM Plex Mono";
const PLEX_STACK: &str = "IBM Plex Mono, OpenMono Icons";
const SYSTEM_STACK: &str = "ui-monospace, OpenMono Icons, IBM Plex Mono";

/// The most characters of a typed family name.
const MAX_NAME: usize = 100;

/// The names the terminal's Font field and `code_font` take for OpenMono, lowercase.
const OPEN_MONO_NAMES: [&str; 2] = ["openmono", "openmono nerd font"];

/// What `code_font` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice<'a> {
    OpenMono,
    Plex,
    System,
    /// An installed family, as typed.
    Family(&'a str),
}

/// Whether `name` is one of the spellings of OpenMono.
pub fn is_open_mono(name: &str) -> bool {
    let name = name.trim().trim_matches(['"', '\'']);
    OPEN_MONO_NAMES.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// A family name as a family list can hold it: trimmed, without quotes, commas or control characters, at most [`MAX_NAME`] characters.
pub fn clean_family(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !matches!(c, ',' | '"' | '\'' | '\\')).collect::<String>().trim().chars().take(MAX_NAME).collect::<String>().trim_end().to_owned()
}

/// A `code_font` as the settings keep it: a choice by its own name (any spelling of it), a family typed by hand as cleaned, and OpenMono for none (the default, and what
/// the old switch wrote for IBM Plex Mono and for never having chosen).
pub fn normalized(code_font: &str) -> String {
    let name = clean_family(code_font);
    if name.is_empty() || is_open_mono(&name) {
        OPEN_MONO.to_owned()
    } else if name.eq_ignore_ascii_case(PLEX) {
        PLEX.to_owned()
    } else if name.eq_ignore_ascii_case(SYSTEM) || name.eq_ignore_ascii_case("ui-monospace") {
        SYSTEM.to_owned()
    } else {
        name
    }
}

/// Which choice a kept `code_font` is.
pub fn choice(code_font: &str) -> Choice<'_> {
    if code_font == OPEN_MONO {
        Choice::OpenMono
    } else if code_font == PLEX {
        Choice::Plex
    } else if code_font == SYSTEM {
        Choice::System
    } else {
        Choice::Family(code_font)
    }
}

/// `name` in a CSS family list: bare when it is one word, quoted otherwise (OpenCode's `css_family`).
fn css_family(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') { name.to_owned() } else { format!("\"{name}\"") }
}

/// The family list behind the monospace slot for a kept `code_font`.
pub fn stack(code_font: &str) -> String {
    match choice(code_font) {
        Choice::OpenMono => OPEN_MONO_STACK.to_owned(),
        Choice::Plex => PLEX_STACK.to_owned(),
        Choice::System => SYSTEM_STACK.to_owned(),
        Choice::Family(name) => format!("{}, OpenMono Icons, IBM Plex Mono", css_family(name)),
    }
}

/// The lines of code the Settings row shows in the font chosen: every kind of glyph a diff holds (letters, digits, brackets, operators, a run that ligatures like to join, a zero and
/// an `O`, an `l` and a `1`), so a font that confuses them shows it.
pub const SAMPLE: &str = "fn main() { let n = 10 - 1; // Ol1 0O\n    if n != 0 && n >= 9 { println!(\"=> ->\"); }\n}";

#[cfg(test)]
#[path = "code_font_tests.rs"]
mod tests;
