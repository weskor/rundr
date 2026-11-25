//! The Settings window's "Walkthrough instructions" section: one multiline field for the person's own instructions for every walkthrough
//! (`settings.json`'s `explain_instructions`), with a counter of its 2000 characters. They change emphasis and ordering only, never the layout or
//! which files are covered; a repository can have its own, which replace these for it (the space menu, the Overview and the palette open that dialog,
//! `change::instructions`). The text is written at once, as every setting is, sanitised and cut at `rundr_explain::instructions::MAX_CHARS`.

use crate::change::instructions::counter;
use crate::settings_window::SettingsUi;
use rune::{El, Key, KeyEvent, Tx, col, row, text};
use rune_kit::{Kit, TextArea};
use rundr_explain::instructions::MAX_CHARS;

/// The key of the section's heading.
pub const SECTION: &str = "walkthrough-instructions";

/// The key of the field.
pub const INPUT: &str = "explain-instructions";

impl SettingsUi {
    /// Cuts the field's text at the cap, the caret at the end.
    fn cap_instructions(&mut self) {
        if let Some((at, _)) = self.instructions.text.char_indices().nth(MAX_CHARS) {
            let kept = self.instructions.text[..at].to_owned();
            self.instructions.replace_text(kept);
        }
    }

    /// The section's row: the words, the field and its counter.
    pub fn instruction_rows(&self, k: &Kit) -> Vec<El> {
        let c = &k.c;
        let words = col()
            .key("explain-instructions-words")
            .gap(2.0)
            .w_full()
            .min_w(0.0)
            .child(text("Instructions").font(k.ty.ui).color(c.text_base))
            .child(text("Emphasis and ordering only, not the layout or which files are covered. A repository can override them").font(k.ty.small).color(c.text_muted).wrap().key("explain-instructions-about"));
        let field = TextArea::new(&self.instructions)
            .placeholder("For example: start with the behaviour changes, and keep each narration short\u{2026}")
            .label("Walkthrough instructions")
            .width(None)
            .auto_grow(4, 10)
            .on_edit(|s: &mut SettingsUi| &mut s.instructions)
            // Return is a newline in this field; nothing in the window submits it.
            .on_key(|s: &mut SettingsUi, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
                Key::Enter if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.logo && !ev.mods.shift && !ev.mods.alt => {
                    if s.instructions.text.chars().count() < MAX_CHARS {
                        s.instructions.insert("\n");
                        s.settings.explain_instructions = s.instructions.text.clone();
                        s.apply();
                    }
                    true
                }
                _ => false,
            })
            .on_change(|s: &mut SettingsUi, _tx: &mut Tx| {
                s.cap_instructions();
                s.settings.explain_instructions = s.instructions.text.clone();
                s.apply();
            })
            .build(k)
            .key(INPUT);
        let chars = self.instructions.text.chars().count();
        let count = row().key("explain-instructions-foot").w_full().justify_end().child(text(counter(chars)).font(k.ty.small).color(c.text_faint).single_line().key("explain-instructions-count"));
        vec![col().key("explain-instructions-row").w_full().py(6.0).gap(8.0).child(words).child(field).child(count)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{self, Settings};
    use crate::settings_window::{init, view};
    use rune::{Env, Runtime};

    /// The window drawn in process at `size`, over a folder of its own for settings.json.
    fn window(name: &str, size: (f32, f32)) -> (Runtime<SettingsUi>, crate::tmp::Tmp) {
        let home = crate::tmp::Tmp::new(&format!("settings-instructions-{name}"));
        settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt = Runtime::with_text(init(), view, size, Env::new(true, 1.0), text);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        (rt, home)
    }

    fn frames(rt: &mut Runtime<SettingsUi>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    fn rect(rt: &Runtime<SettingsUi>, key: &str) -> [f32; 4] {
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key:?}")).rect
    }

    #[test]
    fn the_section_has_the_field_its_counter_and_one_line_of_help_and_every_part_fits_the_window_at_every_width() {
        for size in [(520.0, 2000.0), (560.0, 2000.0), (900.0, 2000.0)] {
            let (rt, _home) = window("fits", size);
            let row = rect(&rt, "explain-instructions-row");
            for key in ["explain-instructions-words", "explain-instructions-about", INPUT, "explain-instructions-count"] {
                let r = rect(&rt, key);
                assert!(r[0] >= row[0] - 0.5 && r[0] + r[2] <= row[0] + row[2] + 0.5, "{key} at {size:?} ends inside its row: {r:?} in {row:?}");
            }
            assert!(row[0] + row[2] <= size.0, "the row is inside the window at {size:?}");
            let about = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-about")).unwrap().text.clone().unwrap();
            assert!(about.contains("Emphasis and ordering only") && about.contains("not the layout or which files are covered") && about.contains("A repository can override them"), "{about}");
            let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
            assert_eq!(count, "0 of 2000");
        }
    }

    #[test]
    fn typing_writes_the_sanitised_text_to_settings_json_and_the_counter_says_how_much_is_used() {
        let (mut rt, home) = window("typing", (560.0, 2000.0));
        rt.update(|s, _| {
            s.instructions = rune::TextEdit::new("start with the behaviour changes");
            s.settings.explain_instructions = s.instructions.text.clone();
            s.apply();
        });
        frames(&mut rt, 3);
        let text = std::fs::read_to_string(home.join("settings.json")).unwrap();
        assert_eq!(Settings::parse(&text).unwrap().explain_instructions, "start with the behaviour changes");
        let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
        assert_eq!(count, "32 of 2000");
    }

    #[test]
    fn the_field_is_cut_at_the_cap_and_what_is_saved_is_cut_the_same() {
        let (mut rt, home) = window("cap", (560.0, 2000.0));
        rt.update(|s, _| {
            s.instructions = rune::TextEdit::new("x".repeat(MAX_CHARS + 37));
            s.cap_instructions();
            s.settings.explain_instructions = s.instructions.text.clone();
            s.apply();
        });
        frames(&mut rt, 3);
        assert_eq!(rt.state.instructions.text.chars().count(), MAX_CHARS);
        let saved = Settings::parse(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap().explain_instructions;
        assert_eq!(saved.chars().count(), MAX_CHARS);
        let count = rt.elements().iter().find(|e| e.key.as_deref() == Some("explain-instructions-count")).unwrap().text.clone().unwrap();
        assert_eq!(count, "2000 of 2000");
    }

    #[test]
    fn a_hand_edit_of_the_file_fills_the_field_when_the_window_loads_it() {
        let (mut rt, home) = window("load", (560.0, 2000.0));
        std::fs::write(home.join("settings.json"), r#"{ "explain_instructions": "  put the tests in the rest  " }"#).unwrap();
        rt.update(|s, _| s.load());
        frames(&mut rt, 3);
        assert_eq!(rt.state.instructions.text, "put the tests in the rest");
        assert_eq!(rt.state.settings.explain_instructions, "put the tests in the rest");
    }
}
