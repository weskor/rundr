//! Every command the app runs, defined once: keys, the palette and menus all run
//! these. Names, arguments and descriptions follow herdr-app's table (docs/commands.md)
//! minus what only concerns its mod system (layouts, mods, overlays, updates, the welcome).

use serde_json::{Value, json};

pub struct Arg {
    pub name: &'static str,
    pub required: bool,
}

pub struct Command {
    pub name: &'static str,
    pub args: &'static [Arg],
    pub about: &'static str,
}

const fn req(name: &'static str) -> Arg {
    Arg { name, required: true }
}

const fn opt(name: &'static str) -> Arg {
    Arg { name, required: false }
}

const fn cmd(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, about }
}

pub const COMMANDS: &[Command] = &[
    // What exists.
    cmd("space.new", &[opt("name"), opt("folder"), opt("tab"), opt("argv"), opt("task"), opt("machine")],
        "Make a space: its name (default: none, so it's called after where its first terminal is), the folder its terminals start in (default: the focused terminal's), its first tab's name, optionally an agent (argv) and its first message (task), and the machine it lives on (`hc machine ls`; default this one)."),
    cmd("space.close", &[opt("id"), opt("confirmed")], "Close a space and end its terminals (asks first unless confirmed)."),
    cmd("space.rename", &[opt("id"), opt("name")], "Rename a space (asks when no name; an empty name: called after where its first terminal is again)."),
    cmd("space.move", &[req("id"), req("index")], "Move a space to a position (1 = first)."),
    cmd("tab.new", &[opt("name"), opt("space"), opt("folder"), opt("argv"), opt("task")],
        "Make a tab in a space (default: the selected one) with a terminal in folder (default: the focused terminal's), optionally an agent (argv) and its first message (task)."),
    cmd("tab.close", &[opt("id"), opt("confirmed")], "Close a tab and end its terminals."),
    cmd("tab.rename", &[opt("id"), opt("name")], "Rename a tab (asks when no name; an empty name: called by its number again)."),
    cmd("tab.move", &[req("id"), req("index")], "Move a tab to a position in its space (1 = first)."),
    cmd("pane.split", &[req("direction"), opt("pane"), opt("argv")], "Split a pane (default: the focused one) \"right\" or \"down\" with a new terminal."),
    cmd("pane.close", &[opt("pane")], "Close a pane and end its terminal."),
    cmd("terminal.open", &[opt("argv"), opt("folder"), opt("place"), opt("name")], "Start a terminal: as a new tab (place \"tab\", default), or \"right\"/\"down\" of the focused pane."),
    cmd("terminal.keep", &[req("terminal"), opt("place")], "Give a running terminal without a pane (a sub-agent) a pane: a new tab, or \"right\"/\"down\"."),
    cmd("terminal.park", &[req("terminal")], "Take a terminal's pane away and disable core keep; it keeps running (a sub-agent shows under its parent again)."),
    cmd("terminal.right_click", &[req("to"), opt("terminal")], "Where right-clicks in a terminal (default: the focused one) go when its program takes the mouse: \"program\" or \"menu\"."),
    cmd("terminal.kill", &[req("terminal")], "End a terminal and its sub-agents."),
    // What you see.
    cmd("space.select", &[opt("index"), opt("id")], "Show a space (by position or id)."),
    cmd("space.next", &[], "Show the next space."),
    cmd("space.prev", &[], "Show the previous space."),
    cmd("tab.select", &[opt("index"), opt("id")], "Show a tab (by position in the space, or id)."),
    cmd("tab.settle", &[opt("id")], "Put a tab away on this screen (default: the shown one): out of the lists, still running. It comes back when shown or when an agent in it needs you."),
    cmd("tab.unsettle", &[opt("id")], "Bring a settled tab back to the lists."),
    cmd("tab.next", &[], "Show the next tab."),
    cmd("tab.prev", &[], "Show the previous tab."),
    cmd("pane.zoom", &[opt("pane")], "Show only this pane of its tab, or all again."),
    cmd("pane.focus", &[opt("pane"), opt("terminal")], "Focus a pane (or the pane showing a terminal)."),
    cmd("pane.go", &[req("direction")], "Focus the pane to the \"left\", \"right\", \"up\" or \"down\"."),
    cmd("pane.swap", &[req("direction")], "Swap the focused pane with its neighbor in a direction."),
    cmd("terminal.peek", &[req("terminal")], "Peek at a running terminal over the tab, with keep-as-tab and close controls."),
    cmd("terminal.show", &[opt("terminal"), opt("pane")], "Show a terminal in a pane for now, in place of its own (no terminal: back)."),
    cmd("terminal.copy", &[], "Copy the focused terminal's selection."),
    cmd("terminal.paste", &[], "Paste into the focused terminal."),
    cmd("terminal.paste_image", &[], "Ctrl+V: the clipboard's image as a file on the focused terminal's machine, when that's another one; otherwise Ctrl+V goes to the terminal."),
    cmd("agent.focus", &[req("terminal")], "Show an agent (sub-agents too)."),
    cmd("agent.next", &[], "Show the next agent, in the order the agents list shows them."),
    cmd("agent.prev", &[], "Show the previous agent."),
    cmd("sidebar.toggle", &[], "Collapse the sidebar to its rail, or open it again."),
    // The app.
    cmd("app.help", &[], "Show the keys."),
    cmd("app.palette", &[], "Open the command palette: every command by name, with its key."),
    cmd("app.settings", &[], "Open the settings window."),
    cmd("app.machines", &[], "Show the machines the core knows and whether they are connected."),
    cmd("app.reset", &[], "The escape hatch: set keys.json and the saved view aside, back to the default keys and screen."),
    cmd("app.theme", &[req("name")], "Use a theme: dark, light or system."),
    cmd("app.zoom_in", &[], "Draw the whole window bigger, terminals included."),
    cmd("app.zoom_out", &[], "Draw the whole window smaller."),
    cmd("app.zoom_reset", &[], "Back to the normal size."),
    cmd("app.quit", &[], "Quit (the terminals keep running in the core)."),
    cmd("window.close", &[], "Close the window (the app keeps running on macOS)."),
    cmd("window.minimize", &[], "Minimize the window."),
    cmd("window.maximize", &[], "Maximize the window, or back."),
    // The lead agent and the review of its work.
    cmd("lead.open", &[opt("project")], "Show the lead of a project (default: the project of the shown space; it must be in a git repository), or start it (resuming its last session) in a space of its own when none runs."),
    cmd("review.board", &[], "Open the review board: the lead's work items by state, and the lead's own status."),
    cmd("review.refresh", &[opt("id")], "Ask the forge about a work item's request now (default: all of them)."),
    cmd("review.go", &[req("id")], "Show a work item's worker: its space."),
    cmd("review.open", &[opt("id")], "Review a work item's change: its diff against the merge base with its target, the request's unresolved threads on their lines, and a note to its worker (default: the work item of the shown space)."),
    cmd("review.request", &[req("id")], "Open a work item's request in the browser."),
    cmd("project.settings", &[opt("project")], "A project's own lead settings: the agent, whether its lead may merge, and the base branch (default: the project of the shown space)."),
    cmd("memory.open", &[opt("project")], "Read a project's lead memory: MEMORY.md, the shared USER.md and the daily notes (default: the project of the shown space)."),
    cmd("review.merge", &[req("id"), opt("confirmed"), opt("number"), opt("head")], "Merge a work item's request (only when it is ready; asks first unless confirmed). The confirmation names the request number and head commit it was asked about; if either changed, nothing is merged."),
    cmd("scene.review", &[req("change")], "Scenes only (scripted renders): `<item>:<state>` sets a work item's request state (draft, in-review, comments, failing, ready, merged, closed, none) as a poll would."),
    cmd("scene.work", &[req("change")], "Scenes only (scripted renders): `<project>:<branch>`: the lead starts a new work item on a branch of a project (by its folder name)."),
    cmd("review.done", &[req("id"), opt("confirmed")], "Mark a work item done: its worker's terminal ends and it leaves the review list (asks first unless confirmed)."),
];

pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// A key's `name:value` shorthand: the value fills the first argument (a
/// number fills `index` when there is one).
pub fn shorthand(c: &Command, value: &str) -> Value {
    let index = value.parse::<u64>().ok().filter(|_| c.args.iter().any(|a| a.name == "index"));
    match (index, c.args.first()) {
        (Some(i), _) => json!({ "index": i }),
        (None, Some(a)) => json!({ a.name: value }),
        (None, None) => Value::Null,
    }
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

/// Reject misspelled arguments before a command can use its current-target default.
/// Null is the argument-free form used by keys.
pub fn validate_args(c: &Command, args: &Value) -> Result<(), String> {
    let valid = if c.args.is_empty() { "none".into() } else { c.args.iter().map(|a| a.name).collect::<Vec<_>>().join(", ") };
    match args {
        Value::Null => Ok(()),
        Value::Object(args) => {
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
pub fn missing(c: &Command, args: &Value) -> Option<&'static str> {
    c.args.iter().filter(|a| a.required).map(|a| a.name).find(|k| match args.get(k) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    })
}

/// What the palette lists: a title, and the action it runs. Commands that need
/// an argument appear once per useful value; the rest (a terminal address, an id)
/// are run from the UI that knows the target.
pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("New space", "space.new");
    add("Close space", "space.close");
    add("Rename space", "space.rename");
    add("Next space", "space.next");
    add("Previous space", "space.prev");
    add("New tab", "tab.new");
    add("Close tab", "tab.close");
    add("Rename tab", "tab.rename");
    add("Next tab", "tab.next");
    add("Previous tab", "tab.prev");
    add("Put tab away", "tab.settle");
    add("Bring tab back", "tab.unsettle");
    add("Split right", "pane.split:right");
    add("Split down", "pane.split:down");
    add("Close pane", "pane.close");
    add("Zoom pane", "pane.zoom");
    for d in ["left", "right", "up", "down"] {
        add(&format!("Focus pane {d}"), &format!("pane.go:{d}"));
        add(&format!("Swap pane {d}"), &format!("pane.swap:{d}"));
    }
    add("Open terminal in a tab", "terminal.open");
    add("Copy", "terminal.copy");
    add("Paste", "terminal.paste");
    add("Next agent", "agent.next");
    add("Previous agent", "agent.prev");
    add("Open the lead", "lead.open");
    add("Review board", "review.board");
    add("Review a work item's change", "review.open");
    add("Project settings", "project.settings");
    add("Lead memory", "memory.open");
    add("Refresh reviews", "review.refresh");
    add("Toggle sidebar", "sidebar.toggle");
    add("Show the keys", "app.help");
    add("Settings", "app.settings");
    add("Machines", "app.machines");
    add("Theme: dark", "app.theme:dark");
    add("Theme: light", "app.theme:light");
    add("Theme: system", "app.theme:system");
    add("Zoom in", "app.zoom_in");
    add("Zoom out", "app.zoom_out");
    add("Actual size", "app.zoom_reset");
    add("Reset keys and view", "app.reset");
    add("Quit", "app.quit");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing in the sidebar folds by command or by key any more (a remote machine's group folds by pressing its header only): no
    /// command, palette entry or default key names a fold, and the commands a project's header offered are not there.
    #[test]
    fn no_command_palette_entry_or_key_folds_a_project() {
        assert!(COMMANDS.iter().all(|c| !c.name.contains("fold") && !c.name.contains("collapse")), "a command folds");
        assert!(palette_entries().iter().all(|(title, action)| !title.to_lowercase().contains("fold") && !action.contains("fold")));
        let keys = crate::keys::Keymap::defaults();
        assert!(keys.bindings.iter().all(|b| !b.text.contains("fold")), "a default key folds");
        for gone in ["project.fold", "sidebar.fold", "sidebar.collapse", "project.toggle"] {
            assert!(find(gone).is_none(), "{gone}");
        }
    }

    #[test]
    fn unknown_arguments_are_rejected_for_every_command() {
        for c in COMMANDS {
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
        let mut names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), COMMANDS.len());
        assert_eq!(shorthand(find("tab.select").unwrap(), "3"), json!({ "index": 3 }));
        assert_eq!(shorthand(find("pane.split").unwrap(), "right"), json!({ "direction": "right" }));
        let move_ = find("space.move").unwrap();
        assert_eq!(missing(move_, &json!({ "id": " ", "index": 1 })), Some("id"));
        assert_eq!(missing(move_, &json!({ "id": "sp1", "index": 1 })), None);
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

    #[test]
    fn every_palette_entry_names_a_runnable_command() {
        for (title, action) in palette_entries() {
            let (c, args) = parse_action(&action).unwrap_or_else(|e| panic!("{title}: {e}"));
            assert_eq!(missing(c, &args), None, "{title} needs {:?}", missing(c, &args));
        }
    }

    #[test]
    fn mod_commands_are_not_in_the_table() {
        for gone in ["layout.switch", "layout.set", "mod.open", "mod.clone", "overlay.close", "app.update", "app.feedback"] {
            assert!(find(gone).is_none(), "{gone}");
        }
    }
}
