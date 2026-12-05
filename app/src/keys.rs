//! The window's key bindings: the shipped defaults (herdr-app's, `assets/keys.json`) and `$RUNDR_HOME/keys.json` over them, read by `rundr_settings::keyfile` against this window's command table.

#[cfg(target_os = "macos")]
const DEFAULTS: &str = include_str!("../assets/keys.macos.json");
#[cfg(not(target_os = "macos"))]
const DEFAULTS: &str = include_str!("../assets/keys.json");

use crate::commands;
use rundr_settings::keys::Keymap;

/// The window's command table, as the loaders and the shortcut editor ask of it (`rundr_settings::keyfile::Table`, `rundr_settings::keys::Catalog`).
struct Catalog;

impl rundr_settings::keyfile::Table for Catalog {
    fn parse(&self, action: &str) -> Result<(String, serde_json::Value), String> {
        commands::parse_action(action).map(|(c, args)| (c.name.to_owned(), args))
    }

    fn confirmed_first(&self, name: &str) -> bool {
        commands::find(name).is_some_and(|c| c.args.first().is_some_and(|a| a.name == "confirmed"))
    }
}

/// herdr-app's shipped keys, minus what rundr doesn't have.
pub fn defaults() -> Keymap {
    rundr_settings::keyfile::defaults(DEFAULTS, &Catalog)
}

/// The defaults with a person's keys.json on top; the problems with their file.
pub fn with_overrides(text: &str) -> (Keymap, Vec<String>) {
    rundr_settings::keyfile::with_overrides(DEFAULTS, text, &Catalog)
}

impl rundr_settings::keys::Catalog for Catalog {
    fn defaults(&self) -> Keymap {
        defaults()
    }

    fn with_overrides(&self, text: &str) -> (Keymap, Vec<String>) {
        with_overrides(text)
    }

    fn palette_entries(&self) -> Vec<(String, String)> {
        commands::palette_entries()
    }

    fn keyable(&self, action: &str) -> bool {
        commands::parse_action(action).is_ok_and(|(c, _)| c.keyable())
    }
}

/// Puts the window's catalog where the shortcut editor finds it; the window does it before it reads the keys, a test of the editor before it opens one.
pub fn install() {
    rundr_settings::keys::install(&Catalog);
}

/// Reads `$RUNDR_HOME/keys.json` over the defaults.
pub fn load() -> (Keymap, Vec<String>) {
    install();
    match std::fs::read_to_string(rundr_settings::file("keys.json")) {
        Ok(text) => with_overrides(&text),
        Err(_) => (defaults(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_settings::keys::{Action, Focus, Section, chord_of};
    use rune::{Key, KeyEvent, KeyPlatform, Mods, Tx};

    fn ev(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[cfg(target_os = "macos")]
    fn mac(cmd: bool, shift: bool) -> Mods {
        Mods { cmd, logo: cmd, shift, ..Default::default() }
    }

    #[test]
    fn the_shipped_defaults_parse_and_leave_out_mods() {
        let map = defaults();
        assert!(map.bindings.len() > 40);
        let texts: Vec<&str> = map.bindings.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"sidebar.toggle") && texts.contains(&"pane.split:right") && texts.contains(&"tab.select:3"));
        assert!(texts.iter().all(|t| !t.starts_with("layout.") && !t.starts_with("mod.")));
        // Every binding runs a known command, types text, or frees a key.
        for b in &map.bindings {
            assert!(matches!(&b.action, Action::Command(n, _) if commands::find(n).is_some()) || matches!(b.action, Action::Send(_)) || b.section == Section::Terminal);
        }
    }

    #[test]
    fn a_persons_file_merges_over_the_defaults_and_reports_what_cannot_bind() {
        let text = r#"{
            "global": {"ctrl-j": "tab.next", "cmd-t": "terminal.open", "ctrl-alt-shift-escape": "app.quit", "ctrl-k": "layout.switch"},
            "layout:x": {"ctrl-l": "tab.next"},
            "terminal": {"cmd-c": "terminal"}
        }"#;
        let (map, problems) = with_overrides(text);
        let find = |keys: &str, section| {
            let wanted = chord_of(keys).unwrap();
            map.bindings.iter().find(|b| b.section == section && (b.chord.same_keys(&wanted, KeyPlatform::Mac) || b.chord.same_keys(&wanted, KeyPlatform::Linux)))
        };
        assert_eq!(find("ctrl-j", Section::Global).unwrap().text, "tab.next");
        assert_eq!(find("cmd-t", Section::Global).map(|b| b.text.as_str()), Some("terminal.open"), "an entry replaces the default");
        assert_eq!(find("cmd-c", Section::Terminal).unwrap().action, Action::Terminal);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("reserved")));
        assert!(problems.iter().any(|p| p.contains("layout.switch")));
        assert!(problems.iter().any(|p| p.contains("layout:x")));
        assert!(with_overrides("{").1[0].contains("EOF") || !with_overrides("{").1.is_empty());
    }

    /// A Ctrl+`c` key press as this platform reports it: off macOS the platform shortcut modifier is Ctrl, so it is a
    /// `Command` key with `cmd` and `ctrl`; on macOS, a typed letter with `ctrl`.
    fn ctrl(c: char, shift: bool) -> KeyEvent {
        if cfg!(target_os = "macos") {
            ev(Key::Text(c.to_string()), Mods { ctrl: true, shift, ..Default::default() })
        } else {
            ev(Key::Command(c), Mods { cmd: true, ctrl: true, shift, ..Default::default() })
        }
    }

    #[test]
    fn the_change_section_wins_over_global_for_keys_without_a_modifier_only() {
        // A person's global keys on `j` (unmodified) and on ctrl-d (modified), both also bound in the change section.
        let (map, problems) = with_overrides(r#"{"global": {"j": "tab.next", "ctrl-d": "tab.prev"}}"#);
        assert!(problems.is_empty(), "{problems:?}");
        let tx = Tx::default();
        let found = |e: &KeyEvent, focus| map.find(e, &tx, focus).map(|b| b.text.as_str());
        let j = ev(Key::Text("j".into()), Mods::default());
        assert_eq!(found(&j, Focus::Change), Some("change.move:down"), "where the view has the keyboard its own key wins");
        assert_eq!(found(&j, Focus::Global), Some("tab.next"), "elsewhere global's does");
        assert_eq!(found(&j, Focus::Terminal), Some("tab.next"));
        assert_eq!(found(&ctrl('d', false), Focus::Change), Some("tab.prev"), "with a modifier held, global's wins even in the view");
        // Nothing global on ctrl-u or shift-g: the view's keys.
        assert_eq!(found(&ctrl('u', false), Focus::Change), Some("change.move:half-up"));
        assert_eq!(found(&ev(Key::Text("G".into()), Mods { shift: true, ..Default::default() }), Focus::Change), Some("change.move:bottom"), "Shift alone is not a modifier here");
        // The view's keys are not bound anywhere else.
        assert_eq!(found(&ctrl('u', false), Focus::Global), None);
        assert_eq!(found(&ev(Key::Text("n".into()), Mods::default()), Focus::Global), None);
        assert_eq!(found(&ev(Key::Text("n".into()), Mods::default()), Focus::Terminal), None);
    }

    #[test]
    fn review_11_change_generate_is_refused_on_a_key_in_every_section_so_a_plain_key_never_reaches_it() {
        for section in ["global", "terminal", "change"] {
            for action in ["change.generate", "change.generate:true"] {
                let (map, problems) = with_overrides(&format!(r#"{{"{section}": {{"x": "{action}"}}}}"#));
                assert_eq!(problems.len(), 1, "{section} {action}: {problems:?}");
                assert!(problems[0].starts_with(&format!("{section}.x: change.generate")), "{problems:?}");
                assert!(!map.listing().iter().any(|(_, _, a)| a.starts_with("change.generate")), "{section} {action}: nothing was bound");
            }
        }
        // In the Change view a key the change section does not bind falls through to global: nothing is there to fall to.
        let (map, _) = with_overrides(r#"{"global": {"x": "change.generate"}}"#);
        let tx = Tx::default();
        assert!(map.find(&ev(Key::Text("x".into()), Mods::default()), &tx, Focus::Change).is_none());
        // Every command whose shorthand argument is `confirmed` is held to the same rule; the others are as free as before.
        for c in commands::all().filter(|c| c.args.first().is_some_and(|a| a.name == "confirmed")) {
            let (_, problems) = with_overrides(&format!(r#"{{"global": {{"x": "{}"}}}}"#, c.name));
            assert_eq!(problems.len(), 1, "{}: {problems:?}", c.name);
        }
        let (_, problems) = with_overrides(r#"{"global": {"ctrl-shift-w": "tab.close"}}"#);
        assert!(problems.is_empty(), "closing a tab is still a key a person can move: {problems:?}");
    }

}