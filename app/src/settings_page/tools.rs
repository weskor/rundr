//! The rows of the window's tools (`toolbox`): Developer › Layout debugger (frame rewind), Notifications › Tips, Terminal › Dictation. Tips and dictation stay where a person looks for
//! them (the notifications and the terminal); only the debugger, which nobody needs unless they are chasing a glitch in the window, is in the last section.

use rundr_settings::rows::note;
use rundr_ui::tokens::ty;
use rundr_settings::{DICTATION_MAX_DEFAULT, DICTATION_MAX_MAX, DICTATION_MAX_MIN};
use rundr_feature_settings::rows::{shown, stepper, switch};
use rundr_feature_settings::{Entry, Section, always};
use crate::state::Rundr;
use rune::{El, text};
use rune_kit::Kit;

pub const ENTRIES: &[Entry<Rundr>] = &[
    Entry {
        key: "dev-rewind",
        section: Section::Developer,
        group: "Layout debugger",
        title: "Frame rewind",
        detail: "Records the window's last minute so a key can freeze it and step back",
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
        detail: "A card now and then about something rundr can do; at most one a day",
        fields: &["tips"],
        find: "tip hint onboarding card help",
        shown: always,
        build: tips,
    },
    Entry {
        key: "updates-version",
        section: Section::Updates,
        group: "This version",
        title: "Version",
        detail: "Which rundr this is, and whether there is a newer one",
        fields: &[],
        find: "update upgrade newer release about version check",
        shown: always,
        build: |s, k, _| rundr_feature_updates::view::version_row(s, k),
    },
    Entry {
        key: "updates-check",
        section: Section::Updates,
        group: "This version",
        title: "Check for updates automatically",
        detail: "Asks GitHub every few hours and downloads a newer version. It is installed only when you say so",
        fields: &["check_updates"],
        find: "automatic auto update download background github",
        shown: always,
        build: |s, k, _| vec![switch::<Rundr>(k, "updates-check", "Check for updates automatically", "Asks GitHub every few hours and downloads a newer version. It is installed only when you say so", s.settings.check_updates, |st| st.check_updates = !st.check_updates)],
    },
    Entry {
        key: "dictation",
        section: Section::Terminal,
        group: "Dictation",
        title: "Dictation",
        detail: "Hold a key to talk; the words go to the focused field. Needs the Hex app",
        fields: &["dictation", "dictation_max_secs"],
        find: "voice speech microphone mic hex talk dictate transcribe recording longest maximum limit stop",
        shown: always,
        build: dictation,
    },
];

fn rewind(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let key = s.keys.map.sentence_for("app.rewind").map_or_else(|| "The Rewind command in the palette".to_owned(), |l| l.to_owned());
    let detail = format!("A minute of element positions, never pixels or text; {key} freezes it");
    vec![switch::<Rundr>(k, "dev-rewind", "Frame rewind", &detail, s.settings.dev_rewind, |st| st.dev_rewind = !st.dev_rewind)]
}

fn tips(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<Rundr>(k, "tips", "Show tips", "A card now and then about something rundr can do; at most one a day", s.settings.tips, |st| st.tips = !st.tips)]
}

fn dictation(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let key = s.keys.map.sentence_for("app.dictate").map_or_else(|| "The Dictate command in the palette".to_owned(), |l| l.to_owned());
    let detail = format!("{key}: hold it to talk, or press once to start and once to stop; the words go to the focused field");
    let mut rows = vec![switch::<Rundr>(k, "dictation", "Dictation", &detail, s.settings.dictation, |st| st.dictation = !st.dictation)];
    // What it is and where to get it: text only. rundr does not download, install or start Hex.
    rows.push(note("dictation-hex", text(rundr_feature_dictation::hex_words(s.toolbox.dictation.presence)).font(ty::NOTE).color(k.c.text_muted).wrap().key("dictation-hex-words")));
    // The longest a recording may be on: minutes and seconds.
    let (secs, detail) = (s.settings.dictation_max_secs, "A longer recording stops by itself and says so in a toast");
    let clock = |secs: u32| format!("{}:{:02}", secs / 60, secs % 60);
    rows.push(stepper::<Rundr>(k, "dictation-max", "Longest recording", detail, shown(clock(secs), clock(DICTATION_MAX_DEFAULT)), |st, d, reset| {
        st.dictation_max_secs = if reset { DICTATION_MAX_DEFAULT } else { st.dictation_max_secs.saturating_add_signed(d as i32 * 30).clamp(DICTATION_MAX_MIN, DICTATION_MAX_MAX) };
    }));
    rows
}
