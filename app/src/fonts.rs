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

