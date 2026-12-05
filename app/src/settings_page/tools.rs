//! The rows of the window's tools (`toolbox`): Developer › Layout debugger (frame rewind), Notifications › Tips, Terminal › Dictation. Tips and dictation stay where a person looks for
//! them (the notifications and the terminal); only the debugger, which nobody needs unless they are chasing a glitch in the window, is in the last section.

use rundr_settings::rows::note;
use rundr_settings::{DICTATION_MAX_DEFAULT, DICTATION_MAX_MAX, DICTATION_MAX_MIN};
use rundr_feature_settings::rows::{stepper, switch};
use rundr_feature_settings::{Entry, Section, always};
use crate::state::Rundr;
use opencode_ui::style::UI_SMALL;
use rune::{El, text};
use rune_kit::Kit;

pub const ENTRIES: &[Entry<Rundr>] = &[
    Entry {
        key: "dev-rewind",
        section: Section::Developer,
        group: "Layout debugger",
        title: "Frame rewind",
        detail: "Record the last minute of the window's frames, so a key can freeze it and step back over what moved",
        fields: &["dev_rewind"],
        find: "debug layout jump glitch frames motion scrubber record developer rewind",
        shown: always,
        build: rewind,
    },
    Entry {
        key: "tips",
        section: Section::Notifications,
        group: "Tips",
        title: "Show tips",
        detail: "A card now and then about something rundr can do: at most one a day, the first after an hour of use",
        fields: &["tips"],
        find: "tip hint onboarding card help",
        shown: always,
        build: tips,
    },
    Entry {
        key: "dictation",
        section: Section::Terminal,
        group: "Dictation",
        title: "Dictation",
        detail: "Hold a key to talk; the words go to the focused terminal or text field. Needs the Hex app, installed and running",
        fields: &["dictation", "dictation_max_secs"],
        find: "voice speech microphone mic hex talk dictate transcribe recording longest maximum limit stop",
        shown: always,
        build: dictation,
    },
];

fn rewind(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let key = s.keymap.sentence_for("app.rewind").map_or_else(|| "The Rewind command in the palette".to_owned(), |l| l.to_owned());
    let detail = format!("Records the last minute of the window's frames (each element's rect and opacity, never pixels or text). {key} freezes it and steps back over what moved; Send writes the stretch as a folder and sends its path to the agent. Off: nothing is recorded.");
    vec![switch::<Rundr>(k, "dev-rewind", "Frame rewind", &detail, s.settings.dev_rewind, |st| st.dev_rewind = !st.dev_rewind)]
}

fn tips(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<Rundr>(k, "tips", "Show tips", "A card now and then about something rundr can do: at most one a day, the first after an hour of use, never over a dialog", s.settings.tips, |st| st.tips = !st.tips)]
}

fn dictation(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let key = s.keymap.sentence_for("app.dictate").map_or_else(|| "The Dictate command in the palette".to_owned(), |l| l.to_owned());
    let detail = format!("{key}: hold it to talk and let go to stop, or press once to start and once to stop. The words go to the focused terminal, through the paste guard, or the text field that has the keyboard. Needs the Hex app, installed and running.");
    let mut rows = vec![switch::<Rundr>(k, "dictation", "Dictation", &detail, s.settings.dictation, |st| st.dictation = !st.dictation)];
    // What it is and where to get it: text only. rundr does not download, install or start Hex.
    rows.push(note("dictation-hex", text(rundr_feature_dictation::hex_words(s.toolbox.dictation.presence)).font(UI_SMALL.lh(18.0)).color(k.c.text_muted).wrap().key("dictation-hex-words")));
    // The longest a recording may be on: minutes and seconds.
    let (secs, detail) = (s.settings.dictation_max_secs, "A recording this long stops by itself and says so in a toast; what it heard is put in, as when the key comes up.");
    rows.push(stepper::<Rundr>(k, "dictation-max", "Longest recording", detail, format!("{}:{:02}", secs / 60, secs % 60), |st, d, reset| {
        st.dictation_max_secs = if reset { DICTATION_MAX_DEFAULT } else { st.dictation_max_secs.saturating_add_signed(d as i32 * 30).clamp(DICTATION_MAX_MIN, DICTATION_MAX_MAX) };
    }));
    rows
}
