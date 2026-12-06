//! Every command the app runs, defined once: keys, the palette and menus all run
//! these. Names, arguments and descriptions follow herdr-app's table (docs/commands.md)
//! minus what only concerns its mod system (layouts, mods, overlays, updates, the welcome).

pub use rundr_kernel::command::{missing, shorthand, validate_args};
use rundr_kernel::command::{Command, cmd, internal, opt, req};
use serde_json::Value;

/// The window's own commands. The features list theirs (`rundr_kernel::registry`, `hosts::registry`): [`all`] is both, and the tables-check guardrail reads both.
const COMMANDS: &[Command] = &[
    // What exists.
    cmd("space.new", &[opt("name"), opt("folder"), opt("tab"), opt("argv"), opt("task"), opt("machine")],
        "Make a space: its name (default: none, so it's called after where its first terminal is), the folder its terminals start in (default: the focused terminal's), its first tab's name, optionally an agent (argv) and its first message (task), and the machine it lives on (`hc machine ls`; default this one)."),
    cmd("space.close", &[opt("id"), opt("confirmed")], "Close a space and end its terminals (asks first unless confirmed).").destroying(),
    cmd("space.rename", &[opt("id"), opt("name")], "Rename a space (asks when no name; an empty name: called after where its first terminal is again)."),
    internal("space.move", &[req("id"), req("target"), opt("before")], "Move a space (with the worktrees nested under it) before target's block, or after it with before: false. A checkout moves among the checkouts of its machine, a worktree among the worktrees of its checkout. What dropping a space's row between two rows does."),
    cmd("tab.new", &[opt("name"), opt("space"), opt("folder"), opt("argv"), opt("task")],
        "Make a tab in a space (default: the selected one) with a terminal in folder (default: the focused terminal's), optionally an agent (argv) and its first message (task)."),
    cmd("tab.close", &[opt("id"), opt("confirmed")], "Close a tab and end its terminals.").destroying(),
    cmd("tab.rename", &[opt("id"), opt("name")], "Rename a tab (asks when no name; an empty name: called by its number again)."),
    internal("tab.move", &[req("id"), req("index")], "Move a tab to a position in its space (1 = first)."),
    cmd("pane.split", &[req("direction"), opt("pane"), opt("argv")], "Split a pane (default: the focused one) \"right\" or \"down\" with a new terminal."),
    cmd("pane.close", &[opt("pane")], "Close a pane and end its terminal.").destroying(),
    cmd("closed.reopen", &[], "Bring back what was closed last (a pane, a tab or a space) while its terminals are still running: the same terminals, in the same place.").keeping(),
    cmd("terminal.open", &[opt("argv"), opt("folder"), opt("place"), opt("name")], "Start a terminal: as a new tab (place \"tab\", default), or \"right\"/\"down\" of the focused pane."),
    internal("terminal.keep", &[req("terminal"), opt("place")], "Give a running terminal without a pane (a sub-agent) a pane: a new tab, or \"right\"/\"down\"."),
    internal("terminal.park", &[req("terminal")], "Take a terminal's pane away and disable core keep; it keeps running (a sub-agent shows under its parent again)."),
    cmd("terminal.right_click", &[req("to"), opt("terminal")], "Where right-clicks in a terminal (default: the focused one) go when its program takes the mouse: \"program\" or \"menu\"."),
    internal("terminal.kill", &[req("terminal")], "End a terminal and its sub-agents.").destroying(),
    cmd("space.shift", &[req("to"), opt("id")], "Move a space (default: the selected one) one place \"up\" or \"down\" the list, with the worktrees nested under it; a worktree moves among its checkout's. What dragging its row does, one place at a time."),
    // Arranging, from the keyboard: what the drags of tabs and panes do (`drag::commands`).
    cmd("tab.shift", &[req("to"), opt("id")], "Move a tab one place \"left\" or \"right\" in its space, or to the \"first\" or \"last\" place (default: the shown tab). What dragging it along the strip does."),
    cmd("tab.to_space", &[req("space"), opt("id")], "Move a tab (default: the shown one) with its panes to another space on the same machine: a space's id, \"next\" or \"previous\". A space keeps at least one tab. What dropping it on a space's row does."),
    cmd("tab.merge", &[req("into"), opt("id"), opt("pane"), opt("edge")], "Merge a tab (default: the shown one) into another tab of its space: a tab's id, \"next\" or \"previous\". Its panes go beside pane (default: that tab's focused one) on edge (\"right\" by default, \"left\", \"up\" or \"down\"). What holding a tab over another tab, or dropping it on a pane's edge, does."),
    internal("pane.move", &[req("target"), opt("pane"), opt("edge")], "Move a pane (default: the focused one) beside another pane of its tab: on target's edge (\"left\", \"right\", \"up\" or \"down\"), or with no edge in its place (the two swap). What dropping a pane's header on a pane does."),
    cmd("pane.to_tab", &[opt("pane"), opt("index")], "Make a pane (default: the focused one) a tab of its own at a position of its space (1 = first; default: after its tab), keeping its terminal. What dropping a pane's header on the tab strip does. The only pane of a tab is one already."),
    cmd("pane.dock", &[req("direction"), opt("pane")], "Move a pane (default: the focused one) to the \"left\", \"right\", \"up\" or \"down\" edge of the other panes of its tab."),
    // Where you have been.
    cmd("nav.back", &[], "Go back to the place before this one: a space, a tab, where the keyboard is (a terminal, or the Changes or Files panel) and, in a panel, the file or step. The last 50 places are kept; a tab that was closed is skipped."),
    cmd("nav.forward", &[], "Go forward again, after going back."),
    // What you see.
    internal("space.select", &[opt("index"), opt("id")], "Show a space (by position or id)."),
    cmd("space.next", &[], "Show the next space."),
    cmd("space.prev", &[], "Show the previous space."),
    internal("tab.select", &[opt("index"), opt("id")], "Show a tab (by position in the space, or id). The terminals have the keyboard; a side panel stays open beside them."),
    cmd("tab.settle", &[opt("id")], "Put a tab away on this screen (default: the shown one): out of the lists, still running. It comes back when shown or when an agent in it needs you."),
    cmd("tab.unsettle", &[opt("id")], "Bring a settled tab back to the lists."),
    cmd("tab.next", &[], "Show the next tab."),
    cmd("tab.prev", &[], "Show the previous tab."),
    cmd("pane.zoom", &[opt("pane")], "Show only this pane of its tab, or all again."),
    cmd("pane.float", &[opt("pane")], "Float a pane (default: the one with the keyboard, else the focused one) as a card above the main area, in every tab of its space and over the side panel, or dock it back where it came from if it floats. One pane floats in a space: floating another docks the first."),
    cmd("float.minimise", &[], "Minimise the floating pane to a capsule at the bottom right, or bring its card back."),
    cmd("float.dock", &[], "Dock the floating pane back into its tab's panes."),
    internal("pane.focus", &[opt("pane"), opt("terminal")], "Focus a pane (or the pane showing a terminal)."),
    cmd("pane.go", &[req("direction")], "Focus the pane to the \"left\", \"right\", \"up\" or \"down\"."),
    cmd("pane.swap", &[req("direction")], "Swap the focused pane with its neighbor in a direction."),
    internal("terminal.peek", &[req("terminal")], "Peek at a running terminal over the tab, with keep-as-tab and close controls."),
    internal("terminal.show", &[opt("terminal"), opt("pane")], "Show a terminal in a pane for now, in place of its own (no terminal: back)."),
    cmd("terminal.copy", &[], "Copy the focused terminal's selection."),
    cmd("terminal.paste", &[], "Paste into the focused terminal."),
    internal("terminal.paste_image", &[], "Ctrl+V: the clipboard's image as a file on the focused terminal's machine, when that's another one; otherwise Ctrl+V goes to the terminal."),
    cmd("terminal.find", &[], "Search the focused terminal's screen and scrollback."),
    cmd("terminal.prompt-prev", &[], "Scroll to the previous prompt the shell marked."),
    cmd("terminal.prompt-next", &[], "Scroll to the next prompt the shell marked."),
    internal("agent.focus", &[req("terminal")], "Show an agent (sub-agents too)."),
    cmd("agent.next", &[], "Show the next agent, in the order the agents list shows them."),
    cmd("agent.prev", &[], "Show the previous agent."),
    cmd("sidebar.toggle", &[], "Collapse the sidebar to its rail, or open it again."),
    cmd("focus.next_region", &[], "Move the keyboard to the next region of the window (the sidebar, the titlebar, the pane headers, the side panel, a page), on the stop it had when it left; Escape gives it back to the terminal."),
    cmd("focus.prev_region", &[], "Move the keyboard to the previous region of the window."),
    // The Change view: what a space's branch has done, read in the window.
    cmd("change.open", &[opt("space")], "Open the Change view of a space (default: the selected one) in its side panel, beside the terminals: its commits not yet in the branch it merges into. The keyboard goes to it."),
    cmd("change.close", &[], "Close the Change view of the selected space: its tab leaves the side panel, which shows the Files pane or closes.").keeping(),
    cmd("change.mode", &[req("mode")], "In the Change view: show the \"overview\" (the request's description, reviewers and checks, and the commits), the \"walkthrough\" or the \"review\"."),
    // The side panel (`side`): the Changes view and the Files pane beside the terminals.
    cmd("side.toggle", &[req("panel")], "Toggle a panel of the side region, \"changes\" or \"files\": off, it opens beside the terminals with the keyboard; on and in front, the region closes; on behind the other, it comes forward."),
    cmd("side.focus", &[], "Move the keyboard between the terminals, the side panel and the floating pane: to the panel while a terminal has it, to the floating pane (when one is on screen) while the panel has it, back to the terminals from there (Escape at the top level of the panel does the same). The panel stays open."),
    cmd("side.maximize", &[], "Maximize the side panel over the terminals (they stay alive, hidden), or restore it beside them at the width the person gave them."),
    cmd("side.close", &[], "Close the side region: every panel in it.").keeping(),
    // The window's tools (`toolbox`): search in files, the frame rewind of the developer, dictation.
    // Merge requests.
    cmd("request.open", &[opt("space")], "Open the pull or merge request of a space (default: the selected one) in the browser."),
    cmd("requests.refresh", &[], "Look for the pull or merge request of every space now, and ask again a forge that was given up on (its CLI is missing or not logged in). With the Change view's Overview in front it also reads that request's description and checks again, which it does even while Watch merge requests is off."),
    // The app.
    cmd("app.help", &[], "Open the list of every key rundr answers to, with what each does."),
    #[cfg(feature = "dev")]
    cmd("app.frame_times", &[], "Developer: show or hide the frame-time overlay (what the last second of frames cost on the CPU, how many built the view, what animated). With RUNDR_DEVELOPER=1, in a build with the `dev` feature."),
    internal("app.palette", &[], "Open the command palette: every command by name, with its key."),
    cmd("app.settings", &[opt("section")], "Open the settings page, at a section (\"walkthrough-model\": which provider and model make walkthroughs)."),
    cmd("board.open", &[], "Open the Board page: every task of the board and who holds it (the agent, the space its terminal is in, the lease, the last post, what it changed and where it overlaps another task), grouped by what needs you; read-only. Pressed again it goes back."),
    cmd("automations.open", &[opt("space")], "Open the Automations page: the list of what reacts to events and timers, its editor, and the history. With a space it opens on that workspace's own layer; pressed again with no space it goes back."),
    cmd("automations.pause_all", &[], "Pause every automation at once with the master switch (Settings › Automations › Run automations): nothing fires, no timer is caught up, the ones sending are stopped. Resume all undoes it."),
    cmd("automations.resume_all", &[], "Turn the master switch back on: every automation that was active runs again."),
    cmd("automations.start_engine", &[], "Start the automation engine, the process that runs the automations whether or not this window is open (a terminal in herdr-core), or hand over to this build if an older one runs. It never starts herdr-core."),
    cmd("automation.run", &[req("id")], "Run an automation that is set to \"When I run it\" (by its id) in the workspace of the space in front (with no event), as Run now on its row does: nothing runs by itself. Its script may ask you something (`ui.pick`, `ui.input`): the question opens in the palette of this window at once and is a notice with an Answer button in the others. The palette lists one \"Run: <name>\" for each active one, and each can have a key of its own."),
    cmd("automation.answer", &[], "Answer the question a script of an automation asks and that waits (its notice has an Answer button too): it opens in the palette. A question never opens by itself over what has the keyboard, except in the window where you started its run a moment ago."),
    internal("automation.ask_done", &[], "A question a script asked was answered or cancelled: the palette that showed it closes."),
    cmd("automations.why", &[], "Show what rundr sees in the terminal that has the keyboard: whether it is an agent, its last status report, what its screen says and whether rundr would send to it now. The window's own `rundr automation why`."),
    cmd("automations.held_send", &[opt("workspace"), opt("terminal"), opt("held")], "Send the message an automation holds for the terminal that has the keyboard (Hold for me: nothing was sent). Everything held for it goes together as one message; a blocked agent refuses it. With workspace and terminal (what the row and the pane's strip pass) it is that terminal's, and only if something is held for exactly that terminal in that workspace: that is checked first, and it is refused in words otherwise. With held (what the row or the strip showed) it is sent only if that is still what is held; the reply says it was asked (pending), and the engine's refusal is shown on the strip."),
    cmd("automations.held_edit", &[opt("workspace"), opt("terminal"), opt("held")], "Edit the message an automation holds for the terminal that has the keyboard in a small dialog; nothing is sent until the dialog's Send, and a dialog emptied of its instruction sends nothing. With workspace and terminal it is that terminal's, and only if something is held for exactly that terminal in that workspace: checked first, refused in words otherwise. With held (what the row or the strip showed) it opens only if that is still what is held."),
    cmd("automations.held_discard", &[opt("workspace"), opt("terminal"), opt("confirmed"), opt("held")], "Discard the message an automation holds for the terminal that has the keyboard; the history says it was discarded. It asks first unless confirmed. With workspace and terminal (the row and the pane's strip) it is that terminal's, and only if something is held for exactly that terminal in that workspace: checked before it asks and before it acts, refused in words otherwise.").destroying(),
    cmd("app.machines", &[], "Show the machines the core knows and whether they are connected."),
    cmd("machine.add", &[], "Add a machine you reach over ssh (`hc machine add`): pick a host from ~/.ssh/config or type how ssh reaches it."),
    cmd("app.reset", &[opt("confirmed")], "The escape hatch: set keys.json and the saved view aside, back to the default keys and screen. The palette's entry asks first (Cancel changes nothing); the reserved key (Ctrl+Alt+Shift+Escape, the way out of a broken keys.json) resets at once with confirmed, with no dialog: a person whose keys are broken may not be able to answer one. A key in keys.json can never be bound to it.").destroying(),
    cmd("app.theme", &[req("name")], "Use a theme: dark, light or system."),
    cmd("app.color_theme", &[opt("name")], "Choose the colour theme (one of OpenCode's 47, by id: `oc-2`, `dracula`, `nord`, …) or, with no name, open the picker: a list to search, each theme shown on the window as it is lit, Escape puts the saved one back."),
    cmd("app.text_rendering", &[opt("name")], "Draw the window's own text with a renderer by name (default, windfoil, windfoil-chromium, slug, windfoil-rgb, chromium, cleartype, retina, hinted-gpu), or with no name the next one this machine can draw; each says which it is in a toast. The default draws without font smoothing's heavier stems on a Mac, as OpenCode does."),
    cmd("app.zoom_in", &[], "Draw the whole window bigger, terminals included."),
    cmd("app.zoom_out", &[], "Draw the whole window smaller."),
    cmd("app.zoom_reset", &[], "Back to the normal size.").keeping(),
    cmd("app.quit", &[opt("notice")], "Quit (the terminals keep running in the core, and so do the automations unless Settings › Automations › Keep automations running when rundr is closed is off). The first quit that leaves automations running says so and asks; the Quit of that notice passes `notice` to quit at once."),
    cmd("window.close", &[], "Close the window (the app keeps running on macOS).").keeping(),
    cmd("window.minimize", &[], "Minimize the window."),
    cmd("window.maximize", &[], "Maximize the window, or back."),
];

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
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("New space", "space.new");
    add("Close space", "space.close");
    add("Rename space", "space.rename");
    add("Next space", "space.next");
    add("Previous space", "space.prev");
    add("Move space up", "space.shift:up");
    add("Move space down", "space.shift:down");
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
    add("Float pane / dock the floating pane", "pane.float");
    add("Minimise the floating pane / restore it", "float.minimise");
    add("Dock the floating pane", "float.dock");
    add("Reopen closed", "closed.reopen");
    for d in ["left", "right", "up", "down"] {
        add(&format!("Focus pane {d}"), &format!("pane.go:{d}"));
        add(&format!("Swap pane {d}"), &format!("pane.swap:{d}"));
    }
    // What dragging tabs and panes does, and where you have been (`drag::commands`, `nav`).
    for to in ["left", "right", "first", "last"] {
        add(&format!("Move tab {to}"), &format!("tab.shift:{to}"));
    }
    add("Move tab to the next space", "tab.to_space:next");
    add("Move tab to the previous space", "tab.to_space:previous");
    add("Merge tab into the next tab", "tab.merge:next");
    add("Merge tab into the previous tab", "tab.merge:previous");
    add("Make pane a tab", "pane.to_tab");
    for (title, d) in [("left", "left"), ("right", "right"), ("top", "up"), ("bottom", "down")] {
        add(&format!("Dock pane {title}"), &format!("pane.dock:{d}"));
    }
    add("Go back", "nav.back");
    add("Go forward", "nav.forward");
    add("Open terminal in a tab", "terminal.open");
    add("Copy", "terminal.copy");
    add("Paste", "terminal.paste");
    add("Find in terminal", "terminal.find");
    add("Jump to previous prompt", "terminal.prompt-prev");
    add("Jump to next prompt", "terminal.prompt-next");
    add("Terminal right-click: open the menu", "terminal.right_click:menu");
    add("Terminal right-click: pass it to the program", "terminal.right_click:program");
    add("Next agent", "agent.next");
    add("Previous agent", "agent.prev");
    add("Open changes", "change.open");
    add("Close changes", "change.close");
    add("Focus terminal / side panel / floating pane", "side.focus");
    add("Maximize or restore the side panel", "side.maximize");
    add("Close the side panel", "side.close");
    add("Toggle the changes panel", "side.toggle:changes");
    add("Toggle the files panel", "side.toggle:files");
    add("Summary", "change.summary");
    add("Send review\u{2026}", "change.send");
    add("Show the request and commits", "change.mode:overview");
    add("Toggle file tree", "change.tree");
    add("Toggle hide whitespace changes", "change.option:whitespace");
    add("Toggle hide test files", "change.option:tests");
    add("Toggle wrap lines", "change.option:wrap");
    add("Toggle split view", "change.option:layout");
    add("Toggle the request's discussion", "change.option:discussion");
    add("Go to the first unresolved thread", "change.discussion");
    add("Focus file tree", "change.tree:focus");
    add("Notes of the change", "change.notes");
    add("Ask the agent about this selection", "change.ask");
    add("Go to file in the change", "change.files");
    add("Choose commit or all changes", "change.commits");
    add("Next commit", "change.commit:next");
    add("Previous commit", "change.commit:prev");
    add("Show all changes", "change.commit:all");
    add("Show uncommitted changes", "change.commit:worktree");
    add("Show changes since the agent stopped", "change.commit:since-stopped");
    add("Show changes since my last look", "change.commit:since-look");
    add("Send notes to the agent\u{2026}", "change.tell_notes");
    add("Show changes since my last note", "sends.show_changes");
    add("Show the agent my last note went to", "sends.show_terminal");
    add("Show the messages queued for the agent", "sends.queue");
    add("Refresh uncommitted changes", "change.reload");
    add("Take the newer commits", "change.refresh");
    add("Search the repository", "change.grep");
    add("Open request in browser", "request.open");
    add("Refresh requests", "requests.refresh");
    add("Toggle sidebar", "sidebar.toggle");
    add("Next region: sidebar, titlebar, pane headers, side panel", "focus.next_region");
    add("Previous region", "focus.prev_region");
    add("Keyboard shortcuts", "app.help");
    #[cfg(feature = "dev")]
    add("Developer: frame times", "app.frame_times");
    add("Settings", "app.settings");
    add("Board", "board.open");
    add("Automations", "automations.open");
    add("Pause all automations", "automations.pause_all");
    add("Resume all automations", "automations.resume_all");
    add("Start the automation engine", "automations.start_engine");
    add("Answer the waiting question", "automation.answer");
    add("Automations: what rundr sees in this terminal", "automations.why");
    add("Automations: send the held message", "automations.held_send");
    add("Automations: edit the held message", "automations.held_edit");
    add("Automations: discard the held message", "automations.held_discard");
    add("Machines", "app.machines");
    add("Add machine", "machine.add");
    add("Theme: dark", "app.theme:dark");
    add("Theme: light", "app.theme:light");
    add("Theme: system", "app.theme:system");
    add("Theme\u{2026}", "app.color_theme");
    add("Cycle text rendering", "app.text_rendering");
    add("Zoom in", "app.zoom_in");
    add("Zoom out", "app.zoom_out");
    add("Actual size", "app.zoom_reset");
    add("Reset keys and view", "app.reset");
    add("Close window", "window.close");
    add("Minimize window", "window.minimize");
    add("Maximize window", "window.maximize");
    add("Quit", "app.quit");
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
        }
    }

}
