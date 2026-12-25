//! What every scene starts from.

use super::{seam, theme_arg};
use rundr_settings::Settings;
use crate::state::{Rundr, Ui};

/// What every scene starts from: running, with the shipped keys and settings and an empty
/// layout the core has delivered.
pub(crate) fn base(s: &mut Rundr) {
    s.boot.state = rundr_shell::boot::State::Live;
    crate::dev::frames_off();
    // A scene draws what the app draws with nothing in `settings.json`: every setting is `Settings::default()` (the code font OpenMono, the diff's lines wrapped, the
    // Walkthrough as Read, the text rendering the platform's default), except what a seam asks for. A scene that is about another value sets it itself, and a view is
    // made from these settings by the window's own constructor (`Rundr::change_view`).
    // `RUNDR_TERM_SMOOTHING=auto|on|off` renders the terminals' text with that smoothing: a scene ignores settings.json, so
    // this is the one way to draw it both ways headless.
    let smoothing = std::env::var("RUNDR_TERM_SMOOTHING").ok().and_then(|v| rundr_settings::TextSmoothing::parse(&v)).unwrap_or_default();
    // `RUNDR_CODE_COLORS=theme` draws the code in the theme's own colours (Pierre's is the default). `RUNDR_FONT` and `RUNDR_CODE_FONT` put another terminal font and code font in the scene (`IBM Plex Mono`, `System monospace`, a family), for the proofs of the fonts;
    // the terminal's own font is the shipped IBM Plex Mono, so a render never depends on the machine's fonts.
    let font = seam("RUNDR_FONT").unwrap_or_else(|| crate::look::SHIPPED_MONO.into());
    let code_font = seam("RUNDR_CODE_FONT").map_or_else(|| Settings::default().code_font, |name| rundr_settings::code_font::normalized(&name));
    s.settings = Settings { font, code_font, code_colors: if seam("RUNDR_CODE_COLORS").as_deref() == Some("theme") { rundr_settings::CodeColors::Theme } else { rundr_settings::CodeColors::Pierre }, terminal_smoothing: smoothing, ..Settings::default() };
    // `--theme dracula` draws OpenCode's theme of that id (dark, as a headless run is); `dracula:light` and `dracula:dark` force the appearance; `dark` and `light`
    // are rune's own (the default theme in that appearance).
    let (color, appearance) = theme_arg(std::env::args().skip_while(|a| a != "--theme").nth(1).as_deref());
    s.settings.color_theme = color;
    if let Some(dark) = appearance {
        s.settings.theme = if dark { rundr_settings::Theme::Dark } else { rundr_settings::Theme::Light };
    }
    // `RUNDR_TERMINAL_COLORS=<name>` draws the terminals in the imported scheme `terminal-colors/<name>.json` of `RUNDR_HOME`; every other scene has the app's theme.
    let colours = seam("RUNDR_TERMINAL_COLORS").unwrap_or_default();
    let applied = rundr_feature_settings::colours::Applied::of(&colours, rundr_settings::scheme::store::load(&colours));
    rundr_settings::scheme::set_active(applied.scheme.filter(|_| !colours.is_empty()));
    s.page.colours.notice = applied.notice.filter(|_| !colours.is_empty());
    s.settings.terminal_colors = colours;
    // `RUNDR_GREY_FILE_ICONS=1`: a render with "Coloured file icons" off (a scene ignores settings.json, so this is the one way to see it).
    s.settings.coloured_file_icons = std::env::var("RUNDR_GREY_FILE_ICONS").as_deref() != Ok("1");
    crate::look::apply(&s.settings);
    s.set_keymap(crate::keys::defaults());
    s.keys.problems.clear();
    s.ui = Ui::default();
    s.tracker = Default::default();
    if let Some(local) = s.link.documents.get_mut("") {
        local.available = true;
    }
}
