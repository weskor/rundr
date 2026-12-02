//! Settings › Walkthrough: which provider and model write walkthroughs (`models`), the person's own instructions for every walkthrough (`explain_instructions`,
//! with a counter of its 2000 characters: emphasis and ordering only, never the layout or which files are covered; a repository can have its own, which
//! replace these for it) and, where the system speaks, the narration's switch and voice.

use super::rows::{CONTROL_W, line, stacked, switch};
use super::{Entry, Section, always};
use crate::change::instructions::counter;
use crate::speech::{self, Voice};
use crate::state::Rundr;
use rune::{El, Key, KeyEvent, Tx, row, text};
use rune_kit::{Combobox, ComboboxOption, Kit, TextArea};
use rundr_explain::instructions::MAX_CHARS;

/// The key of the instructions field.
pub const INPUT: &str = "explain-instructions";

/// The id of the voice option that is no voice in particular.
const DEFAULT: &str = "default";
/// What an id the chooser is given is, so a voice's own id can never be mistaken for the default's.
const PREFIX: &str = "v:";

fn speaks() -> bool {
    speech::supported()
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "explain-provider",
        section: Section::Walkthrough,
        group: "Model",
        title: "Provider and model",
        detail: "Which model CLI writes walkthroughs: Auto, omp with one of its providers, or Claude Code; every run has no tools and never an API key",
        fields: &["explain_cli", "explain_model", "explain_env"],
        find: "provider model omp claude anthropic openai login environment custom walkthrough generate",
        shown: always,
        build: super::models::rows,
    },
    Entry {
        key: "explain-instructions-row",
        section: Section::Walkthrough,
        group: "Instructions",
        title: "Instructions",
        detail: "Emphasis and ordering only, not the layout or which files are covered. A repository can override them",
        fields: &["explain_instructions"],
        find: "walkthrough prompt text",
        shown: always,
        build: instructions,
    },
    Entry {
        key: "speak-narration",
        section: Section::Walkthrough,
        group: "Narration",
        title: "Speak narration",
        detail: "Read a walkthrough's narration aloud with the system voice, the lit word following it; the mute button in the player does the same",
        fields: &["speak_narration"],
        find: "voice speech aloud mute",
        shown: speaks,
        build: speak,
    },
    Entry {
        key: "walk-rich-blocks",
        section: Section::Walkthrough,
        group: "Instructions",
        title: "Rich blocks in walkthroughs",
        detail: "Let the model end a step's narration with one card, list or set of facts (a risk list, what a step checks), drawn in the Read page; a block that does not pass the checker is dropped before the walkthrough is saved",
        fields: &["walk_rich_blocks"],
        find: "ui card list facts generated block summary risk",
        shown: always,
        build: rich_blocks,
    },
    Entry {
        key: "narration-voice",
        section: Section::Walkthrough,
        group: "Narration",
        title: "Narration voice",
        detail: "Any voice installed on this Mac; System default is the one it would use for the narration's language",
        fields: &["narration_voice"],
        find: "voice speech",
        shown: speaks,
        build: voice,
    },
];

fn rich_blocks(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "walk-rich-blocks",
        "Rich blocks in walkthroughs",
        "Let the model end a step's narration with one card, list or set of facts (a risk list, what a step checks), drawn in the Read page; a block that does not pass the checker is dropped before the walkthrough is saved",
        s.settings.walk_rich_blocks,
        |st| st.walk_rich_blocks = !st.walk_rich_blocks,
    )]
}

/// Cuts the field's text at the cap, the caret at the end.
pub(super) fn cap_instructions(s: &mut Rundr) {
    if let Some((at, _)) = s.page.instructions.text.char_indices().nth(MAX_CHARS) {
        let kept = s.page.instructions.text[..at].to_owned();
        s.page.instructions.replace_text(kept);
    }
}

fn instructions(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    let field = TextArea::new(&s.page.instructions)
        .placeholder("For example: start with the behaviour changes, and keep each narration short\u{2026}")
        .label("Walkthrough instructions")
        .width(None)
        .auto_grow(4, 10)
        .on_edit(|s: &mut Rundr| &mut s.page.instructions)
        // Return is a newline in this field; nothing in the page submits it.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Enter if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.logo && !ev.mods.shift && !ev.mods.alt => {
                if s.page.instructions.text.chars().count() < MAX_CHARS {
                    s.page.instructions.insert("\n");
                    s.settings.explain_instructions = s.page.instructions.text.clone();
                    s.settings_changed();
                }
                true
            }
            _ => false,
        })
        .on_change(|s: &mut Rundr, _tx: &mut Tx| {
            cap_instructions(s);
            s.settings.explain_instructions = s.page.instructions.text.clone();
            s.settings_changed();
        })
        .build(k)
        .key(INPUT);
    let chars = s.page.instructions.text.chars().count();
    let count = row().key("explain-instructions-foot").w_full().justify_end().child(text(counter(chars)).font(k.ty.small).color(c.text_faint).single_line().key("explain-instructions-count"));
    let body = rune::col().w_full().gap(8.0).child(field).child(count);
    vec![stacked(k, "explain-instructions-row", "Instructions", "Emphasis and ordering only, not the layout or which files are covered. A repository can override them", body)]
}

fn speak(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "speak-narration",
        "Speak narration",
        "Read a walkthrough's narration aloud with the system voice, the lit word following it; the mute button in the player does the same",
        s.settings.speak_narration,
        |st| st.speak_narration = !st.speak_narration,
    )]
}

/// The options of the voice chooser: the system default first, then every installed voice; and the id of the current choice. A saved voice that is
/// not installed (any more) is listed as such, and kept.
pub fn voice_options(voices: &[Voice], language: &str, saved: &str) -> (Vec<ComboboxOption>, String) {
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

impl Rundr {
    /// A choice in the voice chooser.
    pub fn choose_voice(&mut self, id: &str) {
        self.settings.narration_voice = if id == DEFAULT { String::new() } else { id.strip_prefix(PREFIX).unwrap_or_default().to_owned() };
        self.settings_changed();
    }
}

fn voice(s: &Rundr, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let (options, current) = voice_options(&s.page.voices, &s.page.voice_language, &s.settings.narration_voice);
    let chooser = Combobox::new("narration-voice-box", &s.page.voice_box, &options, |s: &mut Rundr| &mut s.page.voice_box)
        .label("Narration voice")
        .current(Some(&current))
        .search_placeholder("Search voices")
        .empty_message("No voice matches")
        .width(CONTROL_W)
        .on_choose(|s: &mut Rundr, id: &str, _tx: &mut Tx| s.choose_voice(id))
        .build(k, layer);
    // The chooser's own element is the popover's anchor (`narration-voice-box-trigger`): it keeps its key, and the row's key is on a wrapper.
    vec![line(k, "narration-voice", "Narration voice", "Any voice installed on this Mac; System default is the one it would use for the narration's language", row().key("narration-voice-chooser").child(chooser))]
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
        let (options_, current) = voice_options(&installed, "en-US", "");
        assert_eq!(options_.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["System default", "Samantha", "Xander"]);
        assert_eq!(current, DEFAULT);
        assert_eq!(options_[0].detail, "the system's voice for en-US");
        let (_, current) = voice_options(&installed, "en-US", "com.apple.voice.compact.nl-NL.Xander");
        assert_eq!(current, "v:com.apple.voice.compact.nl-NL.Xander");
        let (options_, current) = voice_options(&installed, "en-US", "com.example.gone");
        let gone = options_.last().unwrap();
        assert_eq!((gone.label.as_str(), gone.disabled, current.as_str()), ("com.example.gone (not installed)", true, "v:com.example.gone"));
    }
}
