//! What a command is: the descriptor the command table (`app/src/commands.rs`) and every feature's `register` function build with.

pub struct Arg {
    pub name: &'static str,
    pub required: bool,
}

/// Where a command is listed besides its key: the palette and the shortcut editor list the ones that stand on their own (`cmd`), and the table says in its own
/// source which two kinds are left out of one or both, so `scripts/guardrails.sh tables-check` can read it from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// In the palette (an entry, or an entry per useful value) and in the shortcut editor: `cmd`.
    Listed,
    /// In the palette, never on a key: it writes or posts, and a stray key must not do either: `unkeyed`. The shortcut editor leaves it out.
    Unkeyed,
    /// In neither: it needs a target only the control that runs it knows (an id, a terminal address, a place a drag dropped something), or it is the key of one view (the Changes
    /// view's `j`, `q`, `Enter`) that the shortcut editor shows through the key itself: `internal`. A script can still run it by name.
    Internal,
}

pub struct Command {
    pub name: &'static str,
    pub args: &'static [Arg],
    pub reach: Reach,
    /// The command's reference help, for whoever runs it by name: its arguments, their defaults and the literal values they take. Never shown in the window: the palette
    /// says what a command does in its own words (`rundr_ui::palette_about`).
    pub about: &'static str,
    /// Whether the command destroys what runs or what a person made (ends a terminal, deletes, discards, replaces): `Some(true)`; `Some(false)` is declared harmless; `None` is not said, which
    /// `tables-check` refuses for a command whose name says close, delete, discard, remove, forget, reset, replace or kill. What destroys has the danger confirm (`rundr_ui::dialog::Spec::destroys`)
    /// or its undo; the doc's table of confirms ("Buttons, keycaps, tooltips") has a line for each.
    pub destroys: Option<bool>,
}

impl Command {
    /// This command destroys what runs or what a person made: its confirm is the destructive one, or it has an undo (a pane's `closed.reopen`).
    pub const fn destroying(mut self) -> Command {
        self.destroys = Some(true);
        self
    }

    /// This command is declared to destroy nothing, though its name says close or reset (the Changes view, a folder of the tree, the zoom).
    pub const fn keeping(mut self) -> Command {
        self.destroys = Some(false);
        self
    }

    /// Whether the shortcut editor lists the command from the palette's entries (a command that a shipped key is bound to is listed through its key either way).
    pub fn keyable(&self) -> bool {
        self.reach == Reach::Listed
    }
}

/// A required argument.
pub const fn req(name: &'static str) -> Arg {
    Arg { name, required: true }
}

/// An optional argument.
pub const fn opt(name: &'static str) -> Arg {
    Arg { name, required: false }
}

/// A command the palette and the shortcut editor list.
pub const fn cmd(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Listed, about, destroys: None }
}

/// A command in the palette that is never on a key.
pub const fn unkeyed(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Unkeyed, about, destroys: None }
}

/// A command in neither the palette nor the shortcut editor.
pub const fn internal(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Internal, about, destroys: None }
}

/// A string argument of a command's JSON, if it is one.
pub fn arg<'a>(args: &'a serde_json::Value, k: &str) -> Option<&'a str> {
    args.get(k).and_then(serde_json::Value::as_str)
}

/// A string argument, owned.
pub fn owned(args: &serde_json::Value, k: &str) -> Option<String> {
    arg(args, k).map(str::to_owned)
}

/// The `argv` argument: the program and its arguments.
pub fn argv(args: &serde_json::Value) -> Option<Vec<String>> {
    args.get("argv").and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// A key's `name:value` shorthand: the value fills the first argument (a
/// number fills `index` when there is one).
pub fn shorthand(c: &Command, value: &str) -> serde_json::Value {
    let index = value.parse::<u64>().ok().filter(|_| c.args.iter().any(|a| a.name == "index"));
    match (index, c.args.first()) {
        (Some(i), _) => serde_json::json!({ "index": i }),
        (None, Some(a)) => serde_json::json!({ a.name: value }),
        (None, None) => serde_json::Value::Null,
    }
}

/// Reject misspelled arguments before a command can use its current-target default.
/// Null is the argument-free form used by keys.
pub fn validate_args(c: &Command, args: &serde_json::Value) -> Result<(), String> {
    let valid = if c.args.is_empty() { "none".into() } else { c.args.iter().map(|a| a.name).collect::<Vec<_>>().join(", ") };
    match args {
        serde_json::Value::Null => Ok(()),
        serde_json::Value::Object(args) => {
            let unknown: Vec<_> = args.keys().filter(|key| !c.args.iter().any(|a| a.name == key.as_str())).map(String::as_str).collect();
            if unknown.is_empty() {
                Ok(())
            } else {
                Err(format!("{}: unknown argument(s): {}; valid arguments: {valid}", c.name, unknown.join(", ")))
            }
        }
        _ => Err(format!("{}: arguments must be an object; valid arguments: {valid}", c.name)),
    }
}

/// The first required argument that's missing (an empty string counts as missing).
pub fn missing(c: &Command, args: &serde_json::Value) -> Option<&'static str> {
    c.args.iter().filter(|a| a.required).map(|a| a.name).find(|k| match args.get(k) {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(s)) => s.trim().is_empty(),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn arguments_come_out_of_json_as_the_commands_ask() {
        let a = json!({"name": "api", "argv": ["claude", "--x"], "folder": 3});
        assert_eq!(arg(&a, "name"), Some("api"));
        assert_eq!(arg(&a, "folder"), None);
        assert_eq!(owned(&a, "name"), Some("api".into()));
        assert_eq!(argv(&a), Some(vec!["claude".to_owned(), "--x".to_owned()]));
        assert_eq!(argv(&json!({})), None);
    }
}
