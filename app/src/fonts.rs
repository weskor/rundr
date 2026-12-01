//! OpenMono, the monospace font the app carries as an option beside IBM Plex Mono (the theme crate's), with Nerd Font icons: the terminal takes it
//! by name in the Font field (`OpenMono`, `OpenMono Nerd Font`, alone or in a list) and the code of the windows by `Settings::code_font`.
//! Four files, each one allocation shared by pointer (the terminal's font sets are keyed by it): the regular, bold and italic faces of
//! OpenMono (built on Iosevka, SIL OFL 1.1) and `OpenMono Icons`, the Nerd Fonts 3.5.1 icons one cell wide. Licences: `app/assets/fonts/`.

use crate::settings::Settings;
use rundr_term::config::Config;
use rune::Tx;
use std::cell::RefCell;
use std::sync::{Arc, LazyLock};

/// The family of the code font option, as it is written in `Settings::code_font`.
pub const OPEN_MONO: &str = "OpenMono";

/// The names the terminal's Font field and `code_font` take for it, lowercase.
const NAMES: [&str; 2] = ["openmono", "openmono nerd font"];

/// The mono slot while OpenMono is the code font: its icons for what it lacks, then the family the slot has otherwise.
const CODE_STACK: &str = "OpenMono, OpenMono Icons, IBM Plex Mono";

/// Regular, bold, italic, icons.
static FILES: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Bold.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Italic.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Icons.ttf"),
];

/// The four files as shared allocations, made once.
pub fn open_mono() -> &'static [Arc<[u8]>; 4] {
    static FACES: LazyLock<[Arc<[u8]>; 4]> = LazyLock::new(|| FILES.map(Arc::from));
    &FACES
}

fn is_open_mono(name: &str) -> bool {
    let name = name.trim().trim_matches(['"', '\'']);
    NAMES.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Whether a font family list (the terminal's Font field) names OpenMono.
pub fn wants_open_mono(family_list: &str) -> bool {
    family_list.split(',').any(is_open_mono)
}

/// Gives the terminal the OpenMono files when its font list names it, so it works by name wherever it is installed or not.
pub fn add_to_terminal(config: &mut Config) {
    if wants_open_mono(&config.font_family) {
        config.extra_fonts.extend(open_mono().iter().cloned());
    }
}

/// A `code_font` as the settings keep it: `OpenMono` for any spelling of it, else empty (IBM Plex Mono).
pub fn normalized(code_font: &str) -> String {
    if is_open_mono(code_font) { OPEN_MONO.to_owned() } else { String::new() }
}

thread_local! {
    /// The code font this thread last put behind the mono slot.
    static APPLIED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Puts the code font of the settings behind the mono slot of every window (`Tx::set_font_families`): all the monospace text of the app is code
/// (diffs, excerpts, paths, figures), and the kit takes its mono family from that slot. Costs nothing while it has not changed.
pub fn apply(settings: &Settings, tx: &mut Tx) {
    let want = normalized(&settings.code_font);
    if APPLIED.with(|a| *a.borrow() == want) {
        return;
    }
    let stack = if want.is_empty() {
        rune_theme_opencode::FAMILIES.1
    } else {
        for face in open_mono() {
            tx.add_font(face.clone());
        }
        CODE_STACK
    };
    tx.set_font_families(rune_theme_opencode::FAMILIES.0, stack);
    APPLIED.with(|a| *a.borrow_mut() = want);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_the_font_field_takes() {
        for list in ["OpenMono", "openmono", "OpenMono Nerd Font", "  openmono nerd font ", "IBM Plex Mono, OpenMono", "\"OpenMono\", Menlo"] {
            assert!(wants_open_mono(list), "{list}");
        }
        for list in ["", "IBM Plex Mono", "OpenMono Icons", "Open Mono", "OpenMonoX"] {
            assert!(!wants_open_mono(list), "{list}");
        }
    }

    #[test]
    fn a_terminal_naming_it_gets_the_four_files_shared_by_pointer() {
        let mut a = Config { font_family: "OpenMono Nerd Font".into(), ..Config::default() };
        let mut b = Config { font_family: "Menlo, openmono".into(), ..Config::default() };
        let mut none = Config { font_family: "Menlo".into(), ..Config::default() };
        add_to_terminal(&mut a);
        add_to_terminal(&mut b);
        add_to_terminal(&mut none);
        assert_eq!(a.extra_fonts.len(), 4);
        assert!(a.extra_fonts.iter().zip(&b.extra_fonts).all(|(x, y)| Arc::ptr_eq(x, y)), "one allocation each, for every terminal");
        assert!(none.extra_fonts.is_empty());
        assert!(a.extra_fonts.iter().zip(FILES).all(|(f, bytes)| f.len() == bytes.len()));
    }

    #[test]
    fn a_code_font_is_one_of_two_values() {
        assert_eq!(normalized(""), "");
        assert_eq!(normalized("IBM Plex Mono"), "");
        assert_eq!(normalized("nonsense"), "");
        assert_eq!(normalized("openmono"), "OpenMono");
        assert_eq!(normalized(" OpenMono Nerd Font "), "OpenMono");
    }

    #[test]
    fn the_settings_font_field_reaches_the_terminal_config() {
        let config = |font: &str| crate::theme::terminal_config(&Settings { font: font.into(), ..Settings::default() }, true);
        assert_eq!(config("opnemono").extra_fonts.len(), 0);
        let c = config("OpenMono Nerd Font");
        assert_eq!(c.extra_fonts.len(), 4);
        assert!(Arc::ptr_eq(&c.extra_fonts[3], &open_mono()[3]));
    }
}
