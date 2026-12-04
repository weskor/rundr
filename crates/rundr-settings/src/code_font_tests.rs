//! What `settings.json` says of the code font, and what a person who had chosen is never moved off.

use super::*;
use crate::Settings;

fn read(json: &str) -> String {
    Settings::parse(json).unwrap().code_font
}

#[test]
fn a_file_that_never_chose_gets_openmono_and_a_file_that_chose_keeps_its_choice() {
    // From before the list: "" was IBM Plex Mono and also what a file that never chose said; both are the new default.
    assert_eq!(Settings::default().code_font, OPEN_MONO);
    assert_eq!(read("{}"), OPEN_MONO, "absent");
    assert_eq!(read(r#"{"code_font": ""}"#), OPEN_MONO, "empty");
    assert_eq!(read(r#"{"code_font": "  "}"#), OPEN_MONO, "blank");
    // A choice made since stays whatever the default is.
    assert_eq!(read(r#"{"code_font": "OpenMono"}"#), OPEN_MONO);
    assert_eq!(read(r#"{"code_font": "openmono"}"#), OPEN_MONO, "any spelling of OpenMono");
    assert_eq!(read(r#"{"code_font": "OpenMono Nerd Font"}"#), OPEN_MONO);
    assert_eq!(read(r#"{"code_font": "IBM Plex Mono"}"#), PLEX, "an explicit IBM Plex Mono is not migrated");
    assert_eq!(read(r#"{"code_font": "System monospace"}"#), SYSTEM);
    assert_eq!(read(r#"{"code_font": "ui-monospace"}"#), SYSTEM);
    assert_eq!(read(r#"{"code_font": "Fira Code"}"#), "Fira Code", "a family typed by name stays");
    assert_eq!(read(r#"{"code_font": "Comic Sans MS"}"#), "Comic Sans MS", "a hand edit naming a family is not reset");
}

#[test]
fn every_choice_survives_a_write_and_a_read_and_the_default_is_written_by_name() {
    for name in [OPEN_MONO, PLEX, SYSTEM, "Fira Code", "JetBrains Mono"] {
        let s = Settings { code_font: name.into(), ..Default::default() };
        assert_eq!(Settings::parse(&s.text()).unwrap(), s, "{name}");
    }
    assert!(Settings::default().text().contains(r#""code_font": "OpenMono""#), "written where a person looks for it");
}

#[test]
fn a_typed_family_cannot_break_the_family_list_behind_the_slot() {
    assert_eq!(normalized("Fira \"Code\", Evil"), "Fira Code Evil", "no quotes, no commas: one family");
    assert_eq!(normalized(&"x".repeat(500)).len(), 100);
    assert_eq!(normalized("Fira\u{0}Code\n"), "FiraCode");
    assert_eq!(stack("Fira Code"), "\"Fira Code\", OpenMono Icons, IBM Plex Mono", "a name with a space is quoted");
    assert_eq!(stack("Iosevka"), "Iosevka, OpenMono Icons, IBM Plex Mono");
    assert_eq!(stack(OPEN_MONO), "OpenMono, OpenMono Icons, IBM Plex Mono");
    assert!(stack(SYSTEM).starts_with("ui-monospace, "));
    assert!(stack(PLEX).starts_with("IBM Plex Mono, "));
}
