//! Every command the app runs, defined once: keys, the palette and menus all run
//! these. Names, arguments and descriptions follow herdr-app's table (docs/commands.md)
//! minus what only concerns its mod system (layouts, mods, overlays, updates, the welcome).

use serde_json::{Value, json};

pub struct Arg {
    pub name: &'static str,
    pub required: bool,
}

/// Where a command is listed besides its key: the palette and the shortcut editor list the ones that stand on their own (`cmd`), and the table says in its own
/// source which two kinds are left out of one or both, so `scripts/guardrails.sh tables-check` can read it from here.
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
    /// says what a command does in its own words (`views::palette_about`).
    #[cfg_attr(not(test), expect(dead_code, reason = "the reference text of the table: nothing in the window reads it, the palette's tests hold it apart from what the palette says"))]
    pub about: &'static str,
}

impl Command {
    /// Whether the shortcut editor lists the command from the palette's entries (a command that a shipped key is bound to is listed through its key either way).
    pub fn keyable(&self) -> bool {
        self.reach == Reach::Listed
    }
}

const fn req(name: &'static str) -> Arg {
    Arg { name, required: true }
}

const fn opt(name: &'static str) -> Arg {
    Arg { name, required: false }
}

const fn cmd(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Listed, about }
}

const fn unkeyed(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Unkeyed, about }
}

const fn internal(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, reach: Reach::Internal, about }
}

pub const COMMANDS: &[Command] = &[
    // What exists.
    cmd("space.new", &[opt("name"), opt("folder"), opt("tab"), opt("argv"), opt("task"), opt("machine")],
        "Make a space: its name (default: none, so it's called after where its first terminal is), the folder its terminals start in (default: the focused terminal's), its first tab's name, optionally an agent (argv) and its first message (task), and the machine it lives on (`hc machine ls`; default this one)."),
    cmd("space.close", &[opt("id"), opt("confirmed")], "Close a space and end its terminals (asks first unless confirmed)."),
    cmd("space.rename", &[opt("id"), opt("name")], "Rename a space (asks when no name; an empty name: called after where its first terminal is again)."),
    internal("space.move", &[req("id"), req("index")], "Move a space to a position (1 = first)."),
    cmd("worktree.new", &[opt("space")], "Make a git worktree for a new or an existing branch of a space's repository (default: the selected space), and open it as a space. Never deletes or changes your checkout."),
    cmd("tab.new", &[opt("name"), opt("space"), opt("folder"), opt("argv"), opt("task")],
        "Make a tab in a space (default: the selected one) with a terminal in folder (default: the focused terminal's), optionally an agent (argv) and its first message (task)."),
    cmd("tab.close", &[opt("id"), opt("confirmed")], "Close a tab and end its terminals."),
    cmd("tab.rename", &[opt("id"), opt("name")], "Rename a tab (asks when no name; an empty name: called by its number again)."),
    internal("tab.move", &[req("id"), req("index")], "Move a tab to a position in its space (1 = first)."),
    cmd("pane.split", &[req("direction"), opt("pane"), opt("argv")], "Split a pane (default: the focused one) \"right\" or \"down\" with a new terminal."),
    cmd("pane.close", &[opt("pane")], "Close a pane and end its terminal."),
    cmd("terminal.open", &[opt("argv"), opt("folder"), opt("place"), opt("name")], "Start a terminal: as a new tab (place \"tab\", default), or \"right\"/\"down\" of the focused pane."),
    internal("terminal.keep", &[req("terminal"), opt("place")], "Give a running terminal without a pane (a sub-agent) a pane: a new tab, or \"right\"/\"down\"."),
    internal("terminal.park", &[req("terminal")], "Take a terminal's pane away and disable core keep; it keeps running (a sub-agent shows under its parent again)."),
    cmd("terminal.right_click", &[req("to"), opt("terminal")], "Where right-clicks in a terminal (default: the focused one) go when its program takes the mouse: \"program\" or \"menu\"."),
    internal("terminal.kill", &[req("terminal")], "End a terminal and its sub-agents."),
    // Arranging, from the keyboard: what the drags of tabs and panes do (`drag::commands`).
    cmd("tab.shift", &[req("to"), opt("id")], "Move a tab one place \"left\" or \"right\" in its space, or to the \"first\" or \"last\" place (default: the shown tab). What dragging it along the strip does."),
    cmd("tab.to_space", &[req("space"), opt("id")], "Move a tab (default: the shown one) with its panes to another space on the same machine: a space's id, \"next\" or \"previous\". A space keeps at least one tab. What dropping it on a space's row does."),
    cmd("tab.merge", &[req("into"), opt("id"), opt("pane"), opt("edge")], "Merge a tab (default: the shown one) into another tab of its space: a tab's id, \"next\" or \"previous\". Its panes go beside pane (default: that tab's focused one) on edge (\"right\" by default, \"left\", \"up\" or \"down\"). What holding a tab over another tab, or dropping it on a pane's edge, does."),
    internal("pane.move", &[req("target"), opt("pane"), opt("edge")], "Move a pane (default: the focused one) beside another pane of its tab: on target's edge (\"left\", \"right\", \"up\" or \"down\"), or with no edge in its place (the two swap). What dropping a pane's header on a pane does."),
    cmd("pane.to_tab", &[opt("pane"), opt("index")], "Make a pane (default: the focused one) a tab of its own at a position of its space (1 = first; default: after its tab), keeping its terminal. What dropping a pane's header on the tab strip does. The only pane of a tab is one already."),
    cmd("pane.dock", &[req("direction"), opt("pane")], "Move a pane (default: the focused one) to the \"left\", \"right\", \"up\" or \"down\" edge of the other panes of its tab."),
    // Where you have been.
    cmd("nav.back", &[], "Go back to the place before this one: a space, a tab and, in the Changes and Files tabs, the file or step. The last 50 places are kept; a tab that was closed is skipped."),
    cmd("nav.forward", &[], "Go forward again, after going back."),
    // What you see.
    internal("space.select", &[opt("index"), opt("id")], "Show a space (by position or id)."),
    cmd("space.next", &[], "Show the next space."),
    cmd("space.prev", &[], "Show the previous space."),
    internal("tab.select", &[opt("index"), opt("id")], "Show a tab (by position in the space, or id). The Changes tab, while the Change view is open, is the position after the last tab (id `rundr:changes`)."),
    cmd("tab.settle", &[opt("id")], "Put a tab away on this screen (default: the shown one): out of the lists, still running. It comes back when shown or when an agent in it needs you."),
    cmd("tab.unsettle", &[opt("id")], "Bring a settled tab back to the lists."),
    cmd("tab.next", &[], "Show the next tab."),
    cmd("tab.prev", &[], "Show the previous tab."),
    cmd("pane.zoom", &[opt("pane")], "Show only this pane of its tab, or all again."),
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
    // The Change view: what a space's branch has done, read in the window.
    cmd("change.open", &[opt("space")], "Open the Change view of a space (default: the selected one): its commits not yet in the branch it merges into, read in place of its panes."),
    cmd("change.close", &[], "Close the Change view of the selected space: its Changes tab leaves the strip and the tab that was shown before it is back."),
    cmd("change.instructions", &[opt("space")], "Open the dialog for the walkthrough instructions of a space's repository (default: the selected space), your own text for how its walkthroughs are written: emphasis and ordering only, never the layout or which files are covered. It is kept in rundr's own folder, never in the repository, and replaces the global instructions of the Settings page for this repository. No key is bound to it; nothing here makes a walkthrough."),
    unkeyed("change.generate", &[opt("confirmed")], "In the Change view: make the walkthrough of the change with claude (a subscription login). With one already there it asks first; it is replaced only if the new one passes its checks. No key is bound to it."),
    cmd("change.refresh", &[], "In the Change view: take the newer commits the worktree has got since the view was opened. Coverage and notes carry over for the hunks that are unchanged; it never happens on its own."),
    internal("change.move", &[req("to")], "In the Change view: move the cursor (down, up, top, bottom, half-down, half-up, next-hunk, prev-hunk, next-file, prev-file)."),
    internal("change.search", &[req("to")], "In the Change view: search the diff (begin), or go to the next or previous match (next, prev)."),
    internal("change.expand", &[], "In the Change view: open what is under the cursor: the collapsed lines of a bar, the code around a hunk, a folded file; on a file's header fold or unfold it."),
    internal("change.toggle_file", &[], "In the Change view: fold the file under the cursor, or open it again."),
    internal("change.mark", &[req("scope")], "In the Change view: mark the hunk under the cursor (\"hunk\") or every hunk of its file (\"file\") as read, or take the mark off when every one is already marked."),
    cmd("change.mode", &[req("mode")], "In the Change view: show the \"overview\" (the request's description, reviewers and checks, and the commits), the \"walkthrough\" or the \"review\"."),
    internal("change.overview", &[req("section")], "In the Change view: show the overview scrolled to its \"description\", \"discussion\", \"checks\" or \"commits\", with the cursor on the first thread, check or commit. In the overview j and k scroll the page (or move the cursor once ]c has put it on a row), gg and G go to its ends, ]c and [c jump between the sections that are on the page, ] d and [ d move the cursor over the threads of the discussion, Enter acts on the row with the cursor (a thread on a line of the change shows it in Review, a check opens its page, a commit shows it in Review) and o opens the request in the browser."),
    cmd("change.discussion", &[opt("to")], "In the Change view: go to the first thread of the request's discussion that waits for an answer (\"unresolved\", the default; the header's \"N unresolved\" does it): in Review the cursor goes to it under its line, and where none is on a line of the change the overview's Discussion section opens. The discussion is the forge's, shown read-only; nothing here replies, resolves or writes."),
    cmd("change.walk", &[req("to")], "In the Walkthrough: \"layout\" (the layout of Walkthrough mode, Read or Play; `v`; \"layout-read\" and \"layout-play\" choose one; remembered), \"map\" (the Read layout's Map opens or folds; `d`, remembered), \"steps\" (the steps' dropdown where the card is too narrow for the rail; `s`), \"up\" and \"down\" (the arrows: a step inside the list the Read page's cursor is in; in the player they scroll the code), \"play\" (play or pause; in Read, speak the step or pause it, where the system speaks), \"next\" and \"previous\" step (in Read, page), \"replay\" the step, \"faster\" and \"slower\" (\"speed\": the next speed), \"mute\" (speak the narration or not; `m` does it in the player), \"open\" the step in Review (in Read, what has the cursor: an excerpt, an also-file), \"pan-left\", \"pan-right\", \"pan-up\" and \"pan-down\" (move the diagram 64 points when it is larger than its stage), \"recentre\" (back to the step's focus), \"code-grow\" and \"code-shrink\" (the code panel three rows taller or shorter; `=` and `-`) and \"code-auto\" (the code panel as the layout gives it, `\\`); in Review \"here\": back to the step that owns the hunk under the cursor."),
    internal("change.back", &[], "In the Change view (the q key): step back: the file picker, the note composer, a panel, an open file, the selection or the search goes first; with none of them, the view's tab closes."),
    internal("change.peel", &[], "In the Change view (the Escape key): the same steps as change.back, but with none of them left nothing happens: Escape never closes the Changes tab."),
    internal("change.select", &[req("to")], "In the Change view: start a selection of lines at the cursor (\"start\"; again to let it go), or clear it (\"clear\"). j and k stretch it; the next note is written on it."),
    internal("change.note", &[req("scope")], "In the Change view: write a note on the cursor's line or the selection (\"line\"; a line that has a note edits it), on the cursor's hunk (\"hunk\"), edit the note under the cursor (\"edit\") or delete it (\"delete\")."),
    cmd("change.notes", &[], "In the Change view: list every note; Enter jumps to one, e edits it, d d deletes it."),
    cmd("change.ask", &[], "In the Change view: ask the agent about the selected lines (the cursor's line where none are selected; in the Read layout, the line of an excerpt that has the cursor): a one-line prompt, and Enter types `[rundr] <path>:<lines> (<new|old> side, <source>): <question>` into the space's agent terminal (the agent opens the lines itself; no code is pasted), or copies it where the space has none. Several agents: you pick one. Never presses Enter unless \"Press Enter after it\" is on, and never starts a generation."),
    cmd("change.files", &[], "In the Change view: jump to any file of the repository at the head of the change, by fuzzy name."),
    cmd("change.commits", &[], "In the Change view: choose what to read, All changes, the uncommitted changes or one commit of the change, from a list (the uncommitted changes with +N \u{2212}M and their file count while the working tree is dirty, \"Working tree clean\" while it is not; each commit with its short id, subject, age, +N \u{2212}M, a tick once every line of a commit that counts is seen), filtered by subject or id. A commit's view is against its first parent, with its own coverage and notes; reading adds up between a commit and All changes by the added lines (removed lines count in All changes only). The uncommitted changes have a session of their own and count toward nothing else."),
    cmd("change.commit", &[req("to")], "In the Change view: show \"next\" (newer) or \"prev\" (older) source, going round through All changes, the commits (from the oldest to the newest) and the uncommitted changes while the working tree is dirty, \"all\", \"worktree\" (what is on disk and not committed: HEAD against the working tree), \"since-stopped\" (the working tree against a snapshot taken when an agent of the space last stopped working) or \"since-look\" (against the snapshot taken when you last closed or left the Changes tab), or one commit by at least 4 characters of its id. The snapshots are copies under rundr's own folder, never anything inside the repository."),
    cmd("change.tell_notes", &[], "In the Change view: open the preview of one message made of the notes not yet sent to an agent (each as `<path>:<lines>`, the hunk's signature and the note's words) and, from its button, type it into the space's agent terminal, or copy it where the space has none. Several agents: you pick one. It types nothing itself: only the preview's button does, never presses Enter unless \"Press Enter after it\" is on, needs no \"Tell the agent\" switch and calls no forge. Stamps the notes it typed as sent to an agent."),
    cmd("change.reload", &[], "In the Change view: read the uncommitted changes again now (they are read again by themselves while they are shown, unless a note composer, a selection or a panel is open: the sub-bar's \"Changed on disk\" chip, whose popover has Refresh, is this)."),
    cmd("change.grep", &[], "In the Change view: search the whole repository at the head of the change (prefix re: for a regular expression)."),
    // The Files pane (`files`): the space's folder as a tree, and its files in tabs. Nothing here writes.
    cmd("files.open", &[opt("path"), opt("line"), opt("space"), opt("confirmed")],
        "Open the Files pane of a space (default: the selected one) and bring it in front; with a path (relative to the space's folder, or an absolute one inside it) and optionally a line, open that file in the pane. A link that leaves the folder is asked about first unless confirmed."),
    cmd("files.close", &[], "Close the Files pane of the selected space: its tab leaves the strip and the tab that was shown before it is back."),
    cmd("files.jump", &[], "In the Files pane: jump to any file of the folder by fuzzy name (also the files the tree leaves out: ignored ones and dotfiles, when they are shown)."),
    cmd("files.reload", &[], "In the Files pane: read the shown file again now (a file that changed on disk is read again by itself while the reader is near the top, else the \"Changed on disk\" chip offers it)."),
    cmd("files.refresh", &[], "In the Files pane: look at the disk again now: the open folders of the tree, git's letters and every open file."),
    cmd("files.reopen", &[], "In the Files pane: open the tab that was closed last (the last 20 are kept)."),
    cmd("files.close_tab", &[opt("path")], "In the Files pane: close a file's tab (default: the shown one)."),
    cmd("files.close_others", &[opt("path")], "In the Files pane: close every tab but one (default: the shown one)."),
    cmd("files.preview", &[opt("mode")], "In the Files pane: show the shown file as \"source\" or as its \"preview\" (Markdown, SVG, a table, a picture); default: the other one."),
    cmd("files.wrap", &[], "In the Files pane: wrap long lines of the code, or scroll them sideways again."),
    cmd("files.ignored", &[], "In the Files pane: show the files git ignores in the tree, or leave them out again."),
    cmd("files.hidden", &[], "In the Files pane: show the dotfiles in the tree, or leave them out again."),
    cmd("files.open_all_folders", &[], "In the Files pane: open every folder of the tree that is read (a very big tree opens its first folders only)."),
    cmd("files.close_all_folders", &[], "In the Files pane: close every folder of the tree."),
    cmd("files.copy_path", &[opt("line")], "In the Files pane: copy the shown file's path relative to the folder; with line (true), as path:line of the line the reader is on."),
    cmd("files.goto", &[opt("line")], "In the Files pane: go to a line of the shown file (default: ask for the number)."),
    cmd("files.find", &[], "In the Files pane: find in the shown file (a preview is shown as source first)."),
    cmd("files.focus", &[], "In the Files pane: move the keys into the tree and back to the file."),
    // The window's tools (`toolbox`): search in files, the frame rewind of the developer, dictation.
    cmd("files.search", &[], "Search every file of the selected space's folder (a space on this computer): results by file with the line and the words lit, three switches (case, whole words, regular expression); Return opens a file at its line in the Files pane."),
    cmd("app.rewind", &[], "Developer: freeze the window over the last minute of its frames and step back over what moved (Frame rewind in Settings, under Developer, must be on); Send or Save the stretch as a folder. The same command puts it away."),
    cmd("app.dictate", &[], "Dictate: hold the key to talk and let go to stop (or press once to start and once to stop); the words from the Hex app (installed and running; Dictation on in Settings) go to the focused terminal, through the paste guard, or the text field that has the keyboard. Escape throws the recording away."),
    cmd("change.summary", &[], "In the Change view: the closing summary: hunks reviewed, only scrolled past and pending, lines seen, notes, and exporting the notes."),
    unkeyed("change.send", &[], "In the Change view: open the preview of a review made of your notes, to be sent to the space's GitLab merge request under your account. It sends nothing itself: only the preview's confirm button sends, and only with Allow sending reviews to GitLab on in Settings. Never approves, merges, replies or resolves. No key is bound to it."),
    cmd("change.tree", &[opt("to")], "In the Change view: show the file tree beside the diff or hide it (\"toggle\", the default), or move the keys into it and back (\"focus\"). It follows the file being read; Enter or a press on a file jumps the diff to it."),
    cmd("change.option", &[req("name"), opt("value")], "In the Change view: a Diff option, as the Diff options menu has them. \"whitespace\" hides the changes that are only whitespace or shows them again (value \"on\", \"off\" or \"toggle\", the default): a display filter, so hunk ids, notes and stored coverage do not change, and those lines are outside the totals while it is on. \"tests\" hides the files of kind tests (in the diff and the file tree; a bar at the end says how many, and a jump to one shows it for that visit) or lists them again (the same values): they stay in every total. \"wrap\" wraps long lines inside the text column (the same values). \"style\" is the change style: \"fill\", \"bars\", \"classic\" or \"next\" (the default). \"layout\" is \"unified\" or \"split\" (old text left, new right; \"toggle\", the default): split needs a diff column of two halves and is drawn unified where there is less, keeping the choice. \"discussion\" shows the request's existing review threads under the lines they are on, read-only, or hides them (the same values as \"whitespace\"; on by default). Each is remembered in settings.json for every Change view."),
    // Merge requests.
    cmd("request.open", &[opt("space")], "Open the pull or merge request of a space (default: the selected one) in the browser."),
    cmd("requests.refresh", &[], "Look for the pull or merge request of every space now, and ask again a forge that was given up on (its CLI is missing or not logged in). With the Change view's Overview in front it also reads that request's description and checks again, which it does even while Watch merge requests is off."),
    // The app.
    cmd("app.help", &[], "Show the keys."),
    internal("app.palette", &[], "Open the command palette: every command by name, with its key."),
    cmd("app.settings", &[opt("section")], "Open the settings page, at a section (\"walkthrough-model\": which provider and model make walkthroughs)."),
    cmd("automations.open", &[opt("space")], "Open the Automations page: the list of what reacts to events and timers, its editor, and the history. With a space it opens on that workspace's own layer; pressed again with no space it goes back."),
    cmd("automations.pause_all", &[], "Pause every automation at once with the master switch (Settings › Automations › Run automations): nothing fires, no timer is caught up, the ones typing are stopped. Resume all undoes it."),
    cmd("automations.resume_all", &[], "Turn the master switch back on: every automation that was active runs again."),
    cmd("automations.why", &[], "Show what rundr sees in the terminal that has the keyboard: whether it is an agent, its last status report, what its screen says and whether rundr would type into it now. The window's own `rundr automation why`."),
    cmd("app.machines", &[], "Show the machines the core knows and whether they are connected."),
    cmd("app.open_in", &[opt("with")], "Open the folder you are in, or the file and line the Changes view is on, in your editor."),
    cmd("machine.add", &[], "Add a machine you reach over ssh (`hc machine add`): pick a host from ~/.ssh/config or type how ssh reaches it."),
    cmd("app.reset", &[], "The escape hatch: set keys.json and the saved view aside, back to the default keys and screen."),
    cmd("app.theme", &[req("name")], "Use a theme: dark, light or system."),
    cmd("app.color_theme", &[opt("name")], "Choose the colour theme (one of OpenCode's 47, by id: `oc-2`, `dracula`, `nord`, …) or, with no name, open the picker: a list to search, each theme shown on the window as it is lit, Escape puts the saved one back."),
    cmd("app.zoom_in", &[], "Draw the whole window bigger, terminals included."),
    cmd("app.zoom_out", &[], "Draw the whole window smaller."),
    cmd("app.zoom_reset", &[], "Back to the normal size."),
    cmd("app.quit", &[], "Quit (the terminals keep running in the core)."),
    cmd("window.close", &[], "Close the window (the app keeps running on macOS)."),
    cmd("window.minimize", &[], "Minimize the window."),
    cmd("window.maximize", &[], "Maximize the window, or back."),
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
    add("New worktree\u{2026}", "worktree.new");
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
    add("Walkthrough instructions for this repository\u{2026}", "change.instructions");
    add("Generate walkthrough", "change.generate");
    add("Summary", "change.summary");
    add("Send review\u{2026}", "change.send");
    add("Show the request and commits", "change.mode:overview");
    add("Toggle file tree", "change.tree");
    add("Toggle hide whitespace changes", "change.option:whitespace");
    add("Toggle hide test files", "change.option:tests");
    add("Toggle wrap lines", "change.option:wrap");
    add("Next diff style", "change.option:style");
    add("Toggle split view", "change.option:layout");
    add("Toggle the request's discussion", "change.option:discussion");
    add("Go to the first unresolved thread", "change.discussion");
    add("Toggle Read and Play layout", "change.walk:layout");
    add("Read layout", "change.walk:layout-read");
    add("Play layout", "change.walk:layout-play");
    add("Toggle the map in the Read layout", "change.walk:map");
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
    add("Refresh uncommitted changes", "change.reload");
    add("Take the newer commits", "change.refresh");
    add("Search the repository", "change.grep");
    add("Open files", "files.open");
    add("Close files", "files.close");
    add("Go to file", "files.jump");
    add("Reload file", "files.reload");
    add("Refresh files", "files.refresh");
    add("Reopen closed file tab", "files.reopen");
    add("Close file tab", "files.close_tab");
    add("Close other file tabs", "files.close_others");
    add("Show file as source", "files.preview:source");
    add("Show file as preview", "files.preview:preview");
    add("Wrap lines in file", "files.wrap");
    add("Show ignored files", "files.ignored");
    add("Show dotfiles", "files.hidden");
    add("Open all folders", "files.open_all_folders");
    add("Close all folders", "files.close_all_folders");
    add("Copy file path", "files.copy_path");
    add("Copy file path and line", "files.copy_path:true");
    add("Go to line", "files.goto");
    add("Find in file", "files.find");
    add("Focus files tree", "files.focus");
    add("Search in files", "files.search");
    add("Rewind the window\u{2019}s frames", "app.rewind");
    add("Dictate", "app.dictate");
    add("Open request in browser", "request.open");
    add("Refresh requests", "requests.refresh");
    add("Toggle sidebar", "sidebar.toggle");
    add("Show the keys", "app.help");
    add("Settings", "app.settings");
    add("Automations", "automations.open");
    add("Pause all automations", "automations.pause_all");
    add("Resume all automations", "automations.resume_all");
    add("Automations: what rundr sees in this terminal", "automations.why");
    add("Machines", "app.machines");
    add("Open in editor", "app.open_in");
    add("Show in file manager", "app.open_in:files");
    add("Add machine", "machine.add");
    add("Theme: dark", "app.theme:dark");
    add("Theme: light", "app.theme:light");
    add("Theme: system", "app.theme:system");
    add("Theme\u{2026}", "app.color_theme");
    add("Zoom in", "app.zoom_in");
    add("Zoom out", "app.zoom_out");
    add("Actual size", "app.zoom_reset");
    add("Reset keys and view", "app.reset");
    add("Close window", "window.close");
    add("Minimize window", "window.minimize");
    add("Maximize window", "window.maximize");
    add("Quit", "app.quit");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `text` is about folding something: the words fold, folds, folded, folding, collapse (a folder is another word, and the Files pane has them).
    fn names_a_fold(text: &str) -> bool {
        text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "fold" | "folds" | "folded" | "folding" | "collapse" | "collapsed" | "collapses"))
    }

    /// Nothing in the sidebar folds by command or by key any more (a remote machine's group folds by pressing its header only): no
    /// command, palette entry or default key names a fold, and the commands a project's header offered are not there.
    #[test]
    fn no_command_palette_entry_or_key_folds_a_project() {
        assert!(COMMANDS.iter().all(|c| !names_a_fold(c.name)), "a command folds");
        assert!(palette_entries().iter().all(|(title, action)| !names_a_fold(title) && !names_a_fold(action)));
        let keys = crate::keys::Keymap::defaults();
        assert!(keys.bindings.iter().all(|b| !names_a_fold(&b.text)), "a default key folds");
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

    /// What `scripts/guardrails.sh tables-check` holds the tables to, as a test: every command that is not `internal` has a palette entry, an internal one has none, and the
    /// shortcut editor has a row for every command that is neither internal nor unkeyed.
    #[test]
    fn the_palette_and_the_shortcut_editor_list_every_command_the_table_does_not_flag() {
        let listed: Vec<&str> = palette_entries().iter().filter_map(|(_, action)| parse_action(action).ok().map(|(c, _)| c.name)).collect();
        let keys = crate::keys::Keymap::defaults();
        let rows = crate::keyedit::rows_of(&keys, &keys);
        for c in COMMANDS {
            let in_palette = listed.contains(&c.name);
            let in_editor = rows.iter().any(|r| r.id == c.name || r.id.strip_prefix(c.name).is_some_and(|rest| rest.starts_with(':')));
            match c.reach {
                Reach::Internal => assert!(!in_palette, "{} is flagged internal and has a palette entry", c.name),
                Reach::Unkeyed => assert!(in_palette && !in_editor, "{} is unkeyed: a palette entry, no editor row, no shipped key ({in_palette} {in_editor})", c.name),
                Reach::Listed => assert!(in_palette && in_editor, "{} is in the palette: {in_palette}, in the shortcut editor: {in_editor}", c.name),
            }
        }
    }

    #[test]
    fn mod_commands_are_not_in_the_table() {
        for gone in ["layout.switch", "layout.set", "mod.open", "mod.clone", "overlay.close", "app.update", "app.feedback"] {
            assert!(find(gone).is_none(), "{gone}");
        }
    }
}
