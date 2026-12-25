//! Every command the app runs, defined once: keys, the palette and menus all run
//! these. Names, arguments and descriptions follow herdr-app's table (docs/commands.md)
//! minus what only concerns its mod system (layouts, mods, overlays, updates, the welcome).

pub use rundr_kernel::command::{missing, shorthand, validate_args};
use rundr_kernel::command::Command;
use rundr_kernel::window_commands::COMMANDS;
use serde_json::Value;

/// Every command: the window's own, then each feature's.
pub fn all() -> impl Iterator<Item = &'static Command> {
    COMMANDS.iter().chain(crate::hosts::registry().commands())
}

/// Whether a command destroys what runs or what a person made (a field of the command: `.destroying()`): its confirm is the destructive one (`views::dialogs::confirm`,
/// `rundr_ui::dialog::Spec::destroys`), or it has an undo.
pub fn destroys(name: &str) -> bool {
    find(name).is_some_and(|c| c.destroys == Some(true))
}

pub fn find(name: &str) -> Option<&'static Command> {
    all().find(|c| c.name == name)
}

/// An action string (`pane.split:right`) as a command and its arguments.
pub fn parse_action(action: &str) -> Result<(&'static Command, Value), String> {
    let (name, value) = match action.split_once(':') {
        Some((n, v)) => (n, Some(v)),
        None => (action, None),
    };
    let c = find(name).ok_or_else(|| format!("unknown command {name:?}"))?;
    match value {
        None => Ok((c, Value::Null)),
        Some(_) if c.args.is_empty() => Err(format!("{name}: unexpected shorthand argument; valid arguments: none")),
        Some(v) => Ok((c, shorthand(c, v))),
    }
}

/// What the palette lists: a title, and the action it runs. Commands that need
/// an argument appear once per useful value; the rest (a terminal address, an id)
/// are run from the UI that knows the target.
pub fn palette_entries() -> Vec<(String, String)> {
    let mut out = rundr_kernel::window_commands::palette_entries();
    crate::hosts::registry().place_palette(&mut out);
    // The automations that are run by hand, one command each (the window keeps the list: `set_by_hand`): after the built-in commands, in the palette and in the shortcut editor.
    for (id, name) in by_hand() {
        out.push((format!("Run: {name}"), format!("automation.run:{id}")));
    }
    out
}

thread_local! {
    static BY_HAND: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The automations whose trigger is "When I run it", as `(id, name)`: what the window last read of the engine's definitions. Each is a command (`automation.run:<id>`).
pub fn by_hand() -> Vec<(String, String)> {
    BY_HAND.with_borrow(Clone::clone)
}

/// Keeps the list of [`by_hand`]; true when it changed.
pub fn set_by_hand(list: Vec<(String, String)>) -> bool {
    BY_HAND.with_borrow_mut(|kept| {
        let changed = *kept != list;
        *kept = list;
        changed
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_arguments_are_rejected_for_every_command() {
        for c in all() {
            let error = validate_args(c, &json!({ "typo": "target" })).unwrap_err();
            assert!(error.contains(c.name), "{error}");
            assert!(error.contains("unknown argument(s): typo"), "{error}");
            assert!(validate_args(c, &Value::Null).is_ok());
            assert!(validate_args(c, &json!({})).is_ok());
            assert!(validate_args(c, &json!(["target"])).is_err());
            let args: serde_json::Map<String, Value> = c.args.iter().map(|a| (a.name.into(), json!("target"))).collect();
            assert!(validate_args(c, &Value::Object(args)).is_ok());
        }
        let close = find("space.close").unwrap();
        assert_eq!(
            validate_args(close, &json!({"space": "X", "confirmed": true})),
            Err("space.close: unknown argument(s): space; valid arguments: id, confirmed".into())
        );
    }

    #[test]
    fn names_are_unique_and_shorthand_fills_the_first_argument() {
        let mut names: Vec<&str> = all().map(|c| c.name).collect();
        let total = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), total);
        assert_eq!(shorthand(find("tab.select").unwrap(), "3"), json!({ "index": 3 }));
        assert_eq!(shorthand(find("pane.split").unwrap(), "right"), json!({ "direction": "right" }));
        let move_ = find("space.move").unwrap();
        assert_eq!(missing(move_, &json!({ "id": " ", "target": "sp2" })), Some("id"));
        assert_eq!(missing(move_, &json!({ "id": "sp1", "target": "sp2" })), None);
        assert_eq!(missing(find("space.new").unwrap(), &json!({})), None);
    }

    #[test]
    fn actions_parse_to_commands_with_arguments() {
        let (c, a) = parse_action("pane.go:left").unwrap();
        assert_eq!((c.name, a), ("pane.go", json!({"direction": "left"})));
        let (c, a) = parse_action("tab.new").unwrap();
        assert_eq!((c.name, a), ("tab.new", Value::Null));
        assert!(parse_action("tab.next:3").is_err());
        assert!(parse_action("mod.open:picker").is_err());
    }

    /// A button that passes its command an argument the command does not declare fails with a toast and does nothing (`validate_args`): the held message's Discard, the escape hatch and the Quit of the
    /// keep notice did exactly that. Every source of the app and its crates is read for the calls that name a command and pass it a literal object (`rundr_testkit::command_args`).
    #[test]
    fn every_argument_a_source_passes_to_a_command_by_name_is_declared_by_that_command() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the workspace");
        let (checked, wrong) = rundr_testkit::command_args::undeclared(root, &["app/src", "crates"], |name| find(name).map(|c| c.args.iter().map(|a| a.name).collect()));
        assert!(checked > 60, "the scan found only {checked} calls: it is not reading the sources");
        assert!(wrong.is_empty(), "{} undeclared argument(s):\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn every_palette_entry_names_a_runnable_command() {
        for (title, action) in palette_entries() {
            let (c, args) = parse_action(&action).unwrap_or_else(|e| panic!("{title}: {e}"));
            assert_eq!(missing(c, &args), None, "{title} needs {:?}", missing(c, &args));
            // A rename asks the person for the name first (`ask_name`); every other entry runs as it stands.
            let refused = matches!(rundr_kernel::window_command::WindowCommand::read(c.name, &args), Some(Err(_)));
            assert!(!refused || c.name.ends_with(".rename"), "{title}: {action} is refused");
        }
    }

}
