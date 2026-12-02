//! What every scene starts from.

use super::{seam, theme_arg};
use crate::keys::Keymap;
use crate::settings::Settings;
use crate::state::{Phase, Rundr, Ui};

/// What every scene starts from: running, with the shipped keys and settings and an empty
/// layout the core has delivered.
pub(crate) fn base(s: &mut Rundr) {
    s.phase = Phase::Running;
    // The mono font the app ships, so a render never depends on the machine's fonts.
    // `RUNDR_TERM_SMOOTHING=auto|on|off` renders the terminals' text with that smoothing: a scene ignores settings.json, so
    // this is the one way to draw it both ways headless.
    let smoothing = std::env::var("RUNDR_TERM_SMOOTHING").ok().and_then(|v| crate::settings::TextSmoothing::parse(&v)).unwrap_or_default();
    // `RUNDR_FONT` and `RUNDR_CODE_FONT` put another terminal font and code font in the scene (`OpenMono`), for the proofs of the bundled fonts.
    // Walkthrough mode is drawn as the player in every scene (what their pictures and tests were made of); the scenes of the Read layout choose it themselves.
    let font = seam("RUNDR_FONT").unwrap_or_else(|| crate::theme::SHIPPED_MONO.into());
    let code_font = crate::fonts::normalized(&seam("RUNDR_CODE_FONT").unwrap_or_default());
    s.settings = Settings { font, code_font, terminal_smoothing: smoothing, walk_layout: crate::settings::WalkLayout::Play, ..Settings::default() };
    // `--theme dracula` draws OpenCode's theme of that id (dark, as a headless run is); `dracula:light` and `dracula:dark` force the appearance; `dark` and `light`
    // are rune's own (the default theme in that appearance).
    let (color, appearance) = theme_arg(std::env::args().skip_while(|a| a != "--theme").nth(1).as_deref());
    s.settings.color_theme = color;
    if let Some(dark) = appearance {
        s.settings.theme = if dark { crate::settings::Theme::Dark } else { crate::settings::Theme::Light };
    }
    // `RUNDR_GREY_FILE_ICONS=1`: a render with "Coloured file icons" off (a scene ignores settings.json, so this is the one way to see it).
    s.settings.coloured_file_icons = std::env::var("RUNDR_GREY_FILE_ICONS").as_deref() != Ok("1");
    crate::theme::apply(&s.settings);
    s.set_keymap(Keymap::defaults());
    s.keys_problems.clear();
    s.ui = Ui::default();
    s.tracker = Default::default();
    if let Some(local) = s.documents.get_mut("") {
        local.available = true;
    }
}
