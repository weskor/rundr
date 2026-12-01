//! The Settings window's "Narration" section: whether a walkthrough's narration is spoken (`speak_narration`) and by which of the voices
//! installed on this computer (`narration_voice`; the system's default voice for the narration's language when none is chosen). Only where
//! there is a speech engine (`speech::supported`).

use crate::settings_window::SettingsUi;
use crate::speech::{self, Voice};
use rune::{El, Tx, col, row, text};
use rune_kit::{Combobox, ComboboxOption, Kit};

const CONTROL_W: f32 = 240.0;
/// The id of the option that is no voice in particular.
const DEFAULT: &str = "default";
/// What an id the chooser is given is, so a voice's own id can never be mistaken for the default's.
const PREFIX: &str = "v:";

/// The options of the voice chooser: the system default first, then every installed voice; and the id of the current choice. A saved voice that is
/// not installed (any more) is listed as such, and kept.
pub fn options(voices: &[Voice], language: &str, saved: &str) -> (Vec<ComboboxOption>, String) {
    let mut options = vec![{
        let mut o = ComboboxOption::new(DEFAULT, "System default");
        o.detail = format!("the system's voice for {language}");
        o
    }];
    for v in voices {
        let mut o = ComboboxOption::new(format!("{PREFIX}{}", v.id), v.name.clone());
        o.detail = v.language.clone();
        options.push(o);
    }
    let current = if saved.is_empty() {
        DEFAULT.to_owned()
    } else {
        if !voices.iter().any(|v| v.id == saved) {
            let mut gone = ComboboxOption::new(format!("{PREFIX}{saved}"), format!("{saved} (not installed)"));
            gone.disabled = true;
            options.push(gone);
        }
        format!("{PREFIX}{saved}")
    };
    (options, current)
}

impl SettingsUi {
    /// A choice in the voice chooser.
    pub fn choose_voice(&mut self, id: &str) {
        self.settings.narration_voice = if id == DEFAULT { String::new() } else { id.strip_prefix(PREFIX).unwrap_or_default().to_owned() };
        self.apply();
    }

    /// The section's rows, none where there is no engine.
    pub fn voice_rows(&self, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
        if !speech::supported() {
            return Vec::new();
        }
        let c = &k.c;
        let (options, current) = options(&self.voices, &self.voice_language, &self.settings.narration_voice);
        let words = col()
            .key("narration-voice-words")
            .gap(2.0)
            .min_w(0.0)
            .shrink()
            .child(text("Narration voice").font(k.ty.ui).color(c.text_base))
            .child(text("Any voice installed on this Mac; System default is the one it would use for the narration's language").font(k.ty.small).color(c.text_muted).wrap());
        let chooser = Combobox::new("narration-voice-box", &self.voice_box, &options, |s: &mut SettingsUi| &mut s.voice_box)
            .label("Narration voice")
            .current(Some(&current))
            .search_placeholder("Search voices")
            .empty_message("No voice matches")
            .width(CONTROL_W)
            .on_choose(|s: &mut SettingsUi, id: &str, _tx: &mut Tx| s.choose_voice(id))
            .build(k, layer);
        // The chooser's own element is the popover's anchor (`narration-voice-box-trigger`): it keeps its key, and the row's key is on a wrapper.
        let chooser = row().key("narration-voice-chooser").child(chooser);
        vec![row().key("narration-voice").w_full().py(6.0).gap(16.0).center_y().justify_between().child(words).child(chooser)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, name: &str, language: &str) -> Voice {
        Voice { id: id.to_owned(), name: name.to_owned(), language: language.to_owned() }
    }

    #[test]
    fn the_chooser_lists_the_default_then_every_voice_and_a_saved_voice_that_is_gone_is_kept_and_named() {
        let installed = [voice("com.apple.voice.compact.en-US.Samantha", "Samantha", "en-US"), voice("com.apple.voice.compact.nl-NL.Xander", "Xander", "nl-NL")];
        let (options_, current) = options(&installed, "en-US", "");
        assert_eq!(options_.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["System default", "Samantha", "Xander"]);
        assert_eq!(current, DEFAULT);
        assert_eq!(options_[0].detail, "the system's voice for en-US");
        let (_, current) = options(&installed, "en-US", "com.apple.voice.compact.nl-NL.Xander");
        assert_eq!(current, "v:com.apple.voice.compact.nl-NL.Xander");
        let (options_, current) = options(&installed, "en-US", "com.example.gone");
        let gone = options_.last().unwrap();
        assert_eq!((gone.label.as_str(), gone.disabled, current.as_str()), ("com.example.gone (not installed)", true, "v:com.example.gone"));
    }
}
