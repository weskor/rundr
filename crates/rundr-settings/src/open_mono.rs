//! OpenMono, the default code font, with Nerd Font icons: the faces the app hands to every window (`SPEC_FONTS`, so the weights are declared for them,
//! `rundr_ui::fonts`), the terminal's by name in the Font field (`OpenMono`, `OpenMono Nerd Font`, alone or in a list), and the code font of the windows
//! (`Settings::code_font`). Four files, each one allocation shared by pointer (the terminal's font sets are keyed by it): the regular, bold and italic faces of
//! OpenMono (built on Iosevka, SIL OFL 1.1; advance 0.6 em, as the code view assumes) and `OpenMono Icons`, the Nerd Fonts 3.5.1 icons one cell wide. Licences: `crates/rundr-settings/assets/fonts/`.

use crate::{Settings, code_font};
use rundr_term::config::Config;
use rune::Tx;
use std::cell::RefCell;
use std::sync::{Arc, LazyLock};

/// Regular, bold, italic, icons.
const FILES: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Bold.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Italic.ttf"),
    include_bytes!("../assets/fonts/OpenMono-Icons.ttf"),
];

/// The fonts of every window: the theme's (Inter, IBM Plex Mono) and OpenMono's four, registered with the app so that OpenMono's weights are declared.
pub static SPEC_FONTS: [&[u8]; 7] = [rune_theme_opencode::FONTS[0], rune_theme_opencode::FONTS[1], rune_theme_opencode::FONTS[2], FILES[0], FILES[1], FILES[2], FILES[3]];

/// The four files as shared allocations, made once.
pub fn open_mono() -> &'static [Arc<[u8]>; 4] {
    static FACES: LazyLock<[Arc<[u8]>; 4]> = LazyLock::new(|| FILES.map(Arc::from));
    &FACES
}

/// Gives the terminal the OpenMono files when its font list names it, so it works by name wherever it is installed or not.
pub fn add_to_terminal(config: &mut Config) {
    if config.font_family.split(',').any(code_font::is_open_mono) {
        config.extra_fonts.extend(open_mono().iter().cloned());
    }
}

thread_local! {
    /// The code font this thread last put behind the mono slot.
    static APPLIED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Puts the code font of the settings behind the mono slot of every window (`Tx::set_font_families`): all the monospace text of the app is code
/// (diffs, excerpts, paths, figures), and the kit takes its mono family from that slot. Costs nothing while it has not changed.
pub fn apply(settings: &Settings, tx: &mut Tx) {
    let want = code_font::normalized(&settings.code_font);
    if APPLIED.with(|a| *a.borrow() == want) {
        return;
    }
    tx.set_font_families(rune_theme_opencode::FAMILIES.0, code_font::stack(&want));
    APPLIED.with(|a| *a.borrow_mut() = want);
}
