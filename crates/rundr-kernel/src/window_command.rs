//! The window's own commands as a type. A command is asked for by its name and a JSON object of arguments (a key of `keys.json`, the palette, a menu, a button, the name prompt): that is read here,
//! once, into a [`WindowCommand`], and what carries it out matches on the type, so a command that nothing carries out, or an argument misspelt where it is used, does not compile.
//!
//! The table ([`crate::window_commands::COMMANDS`]) says what each command is called, takes and does; a test holds the two together. A feature's commands are the feature's (its `register`).
//! What only its owner can judge stays a word here (a mode of the Changes view, a theme, a panel of the side region).

use crate::command::{arg, argv, owned};
use rundr_core::layout::{Axis, Edge};
use serde_json::Value;

/// `space.new`: a space with its first tab and terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewSpace {
    pub name: Option<String>,
    pub folder: Option<String>,
    pub tab: Option<String>,
    pub argv: Option<Vec<String>>,
    pub task: Option<String>,
    /// Another machine (`hc machine ls`); none: this one.
    pub machine: Option<String>,
}

/// `tab.new`: a tab in a space (none: the shown one).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewTab {
    pub name: Option<String>,
    pub space: Option<String>,
    pub folder: Option<String>,
    pub argv: Option<Vec<String>>,
    pub task: Option<String>,
}

/// Where a terminal goes: a tab of its own, or beside the focused pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Tab,
    Beside(Axis),
}

/// The next one or the one before, around the ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Left,
    Right,
    First,
    Last,
}

/// Which message an automation holds: the workspace and the terminal it waits for (none: the terminal that has the keyboard), and the message as the person was shown it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub workspace: Option<String>,
    pub terminal: Option<String>,
    pub held: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldAct {
    Send,
    Edit,
    Discard { confirmed: bool },
}

impl HeldAct {
    /// The name of the command that does it.
    pub fn command(self) -> &'static str {
        match self {
            HeldAct::Send => "automations.held_send",
            HeldAct::Edit => "automations.held_edit",
            HeldAct::Discard { .. } => "automations.held_discard",
        }
    }
}

/// What moves a tab or a pane (what dragging one does).
#[derive(Clone, Debug, PartialEq)]
pub enum Arrange {
    TabShift { id: Option<String>, to: Shift },
    /// To a space by its id, or `next` or `previous`.
    TabToSpace { id: Option<String>, space: String },
    /// Into a tab by its id, or `next` or `previous`.
    TabMerge { id: Option<String>, into: String, pane: Option<String>, edge: Option<Edge> },
    PaneMove { pane: Option<String>, target: String, edge: Option<Edge> },
    /// `at`: the tab's place in the strip, from 0.
    PaneToTab { pane: Option<String>, at: Option<usize> },
    PaneDock { pane: Option<String>, edge: Edge },
}

/// An `id` or a `pane` that is none is the one that is shown or has the keyboard; an `index` counts from 1, as the keys do.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    // Spaces.
    SpaceNew(NewSpace),
    SpaceClose { id: Option<String>, confirmed: bool },
    SpaceRename { id: Option<String>, name: String },
    SpaceMove { id: String, target: String, before: bool },
    SpaceShift { id: Option<String>, up: bool },
    SpaceSelect { id: Option<String>, index: Option<usize> },
    SpaceStep(Step),
    // Tabs.
    TabNew(NewTab),
    TabClose { id: Option<String>, confirmed: bool },
    TabCloseOthers { id: Option<String>, confirmed: bool },
    TabRename { id: Option<String>, name: String },
    TabMove { id: String, index: usize },
    TabSettle { id: Option<String> },
    TabUnsettle { id: Option<String> },
    TabSelect { id: Option<String>, index: Option<usize> },
    TabStep(Step),
    // Panes.
    PaneSplit { pane: Option<String>, axis: Axis, argv: Option<Vec<String>> },
    PaneClose { pane: Option<String> },
    PaneZoom { pane: Option<String> },
    PaneFloat { pane: Option<String> },
    FloatMinimise,
    FloatDock,
    PaneFocus { pane: Option<String>, terminal: Option<String> },
    PaneGo(Edge),
    PaneSwap(Edge),
    Arrange(Arrange),
    ClosedReopen,
    Nav { forward: bool },
    // Terminals.
    TerminalOpen { argv: Option<Vec<String>>, folder: Option<String>, place: Place, name: Option<String> },
    TerminalKeep { terminal: String, place: Place },
    TerminalPark { terminal: String },
    TerminalRightClick { to_program: bool, terminal: Option<String> },
    TerminalKill { terminal: String },
    TerminalPeek { terminal: String },
    TerminalShow { terminal: Option<String>, pane: Option<String> },
    TerminalCopy,
    TerminalPaste,
    TerminalPasteImage,
    TerminalFind,
    TerminalPrompt(Step),
    AgentFocus { terminal: String },
    AgentStep(Step),
    // The regions of the window.
    SidebarToggle,
    FocusRegion(Step),
    SideToggle { panel: Option<String> },
    SideFocus,
    SideMaximize,
    SideClose,
    ChangeOpen { space: Option<String> },
    ChangeClose,
    ChangeMode { mode: String },
    RequestOpen { space: Option<String> },
    RequestsRefresh,
    // Automations.
    AutomationsOpen { space: Option<String>, activity: bool },
    AutomationsAll { run: bool },
    AutomationsStartEngine,
    AutomationsWhy,
    AutomationsHeld { act: HeldAct, held: Held },
    AutomationRun { id: String },
    AutomationAnswer,
    AutomationAskDone,
    // The app.
    Help,
    #[cfg(feature = "dev")]
    FrameTimes,
    Palette,
    Settings { section: Option<String> },
    Machines,
    MachineAdd,
    Reset { confirmed: bool },
    Theme { name: String },
    ColorTheme { name: Option<String> },
    TextRendering { name: Option<String> },
    /// In, out, or back (0).
    Zoom(i32),
    /// `noticed`: the person read that automations go on without the window.
    Quit { noticed: bool },
    WindowClose,
    WindowMinimize,
    WindowMaximize,
}

fn index(a: &Value) -> Option<usize> {
    a.get("index").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok())
}

fn direction(word: &str) -> Option<Edge> {
    match word {
        "left" => Some(Edge::Left),
        "right" => Some(Edge::Right),
        "up" | "top" => Some(Edge::Top),
        "down" | "bottom" => Some(Edge::Bottom),
        _ => None,
    }
}

fn beside(word: &str) -> Option<Axis> {
    match word {
        "right" => Some(Axis::Row),
        "down" => Some(Axis::Column),
        _ => None,
    }
}

impl WindowCommand {
    /// The command `name` with its arguments; none when it is not one of the window's own, an error when a needed argument is missing or a word is not one it takes.
    pub fn read(name: &str, a: &Value) -> Option<Result<WindowCommand, String>> {
        use WindowCommand as C;
        let need = |key: &str| owned(a, key).ok_or_else(|| format!("{name} needs {key}"));
        let flag = |key: &str| a.get(key).and_then(Value::as_bool);
        let confirmed = flag("confirmed") == Some(true);
        let place = || arg(a, "place").and_then(beside).map_or(Place::Tab, Place::Beside);
        let toward = |key: &str| {
            let word = arg(a, key).unwrap_or_default();
            direction(word).ok_or_else(|| format!("{name} {key} is left, right, up or down, not {word:?}"))
        };
        let edge = || arg(a, "edge").map(|_| toward("edge")).transpose();
        let held = |act| C::AutomationsHeld { act, held: Held { workspace: owned(a, "workspace"), terminal: owned(a, "terminal"), held: owned(a, "held") } };
        // The commands whose words may be wrong or missing, then those that cannot fail.
        let read = || -> Option<Result<C, String>> {
            Some(match name {
                "space.move" => need("id").and_then(|id| Ok(C::SpaceMove { id, target: need("target")?, before: flag("before").unwrap_or(true) })),
                "space.rename" => need("name").map(|name| C::SpaceRename { id: owned(a, "id"), name }).map_err(|e| format!("{e} (empty: automatic)")),
                "space.shift" => match arg(a, "to") {
                    Some(to @ ("up" | "down")) => Ok(C::SpaceShift { id: owned(a, "id"), up: to == "up" }),
                    _ => Err("space.shift needs to: \"up\" or \"down\"".to_owned()),
                },
                "tab.rename" => need("name").map(|name| C::TabRename { id: owned(a, "id"), name }).map_err(|e| format!("{e} (empty: its number)")),
                "tab.move" => match (owned(a, "id"), index(a)) {
                    (Some(id), Some(index)) => Ok(C::TabMove { id, index }),
                    _ => Err("tab.move needs id and index".to_owned()),
                },
                "tab.shift" => match arg(a, "to") {
                    Some("left") => Ok(Shift::Left),
                    Some("right") => Ok(Shift::Right),
                    Some("first") => Ok(Shift::First),
                    Some("last") => Ok(Shift::Last),
                    Some(other) => Err(format!("tab.shift to is \"left\", \"right\", \"first\" or \"last\", not {other:?}")),
                    None => Err("tab.shift needs to".to_owned()),
                }
                .map(|to| C::Arrange(Arrange::TabShift { id: owned(a, "id"), to })),
                "tab.to_space" => need("space").map(|space| C::Arrange(Arrange::TabToSpace { id: owned(a, "id"), space })),
                "tab.merge" => need("into").and_then(|into| Ok(C::Arrange(Arrange::TabMerge { id: owned(a, "id"), into, pane: owned(a, "pane"), edge: edge()? }))),
                "pane.move" => need("target").and_then(|target| Ok(C::Arrange(Arrange::PaneMove { pane: owned(a, "pane"), target, edge: edge()? }))),
                "pane.dock" => toward("direction").map(|edge| C::Arrange(Arrange::PaneDock { pane: owned(a, "pane"), edge })),
                "pane.split" => match arg(a, "direction").and_then(beside) {
                    Some(axis) => Ok(C::PaneSplit { pane: owned(a, "pane"), axis, argv: argv(a) }),
                    None => Err(format!("pane.split direction is \"right\" or \"down\", not {:?}", arg(a, "direction"))),
                },
                "pane.go" => toward("direction").map(C::PaneGo),
                "pane.swap" => toward("direction").map(C::PaneSwap),
                "terminal.keep" => need("terminal").map(|terminal| C::TerminalKeep { terminal, place: place() }),
                "terminal.park" => need("terminal").map(|terminal| C::TerminalPark { terminal }),
                "terminal.kill" => need("terminal").map(|terminal| C::TerminalKill { terminal }),
                "terminal.peek" => need("terminal").map(|terminal| C::TerminalPeek { terminal }),
                "terminal.right_click" => match arg(a, "to") {
                    Some(to @ ("program" | "menu")) => Ok(C::TerminalRightClick { to_program: to == "program", terminal: owned(a, "terminal") }),
                    other => Err(format!("terminal.right_click to is \"program\" or \"menu\", not {other:?}")),
                },
                "agent.focus" => need("terminal").map(|terminal| C::AgentFocus { terminal }),
                "change.mode" => need("mode").map(|mode| C::ChangeMode { mode }),
                "automation.run" => need("id").map(|id| C::AutomationRun { id }),
                "app.theme" => need("name").map(|name| C::Theme { name }),
                _ => return None,
            })
        };
        if let Some(read) = read() {
            return Some(read);
        }
        Some(Ok(match name {
            "space.new" => C::SpaceNew(NewSpace { name: owned(a, "name"), folder: owned(a, "folder"), tab: owned(a, "tab"), argv: argv(a), task: owned(a, "task"), machine: owned(a, "machine").filter(|m| !m.is_empty()) }),
            "space.close" => C::SpaceClose { id: owned(a, "id"), confirmed },
            "space.select" => C::SpaceSelect { id: owned(a, "id"), index: index(a) },
            "space.next" => C::SpaceStep(Step::Next),
            "space.prev" => C::SpaceStep(Step::Previous),
            "tab.new" => C::TabNew(NewTab { name: owned(a, "name"), space: owned(a, "space"), folder: owned(a, "folder"), argv: argv(a), task: owned(a, "task") }),
            "tab.close" => C::TabClose { id: owned(a, "id"), confirmed },
            "tab.close_others" => C::TabCloseOthers { id: owned(a, "id"), confirmed },
            "tab.settle" => C::TabSettle { id: owned(a, "id") },
            "tab.unsettle" => C::TabUnsettle { id: owned(a, "id") },
            "tab.select" => C::TabSelect { id: owned(a, "id"), index: index(a) },
            "tab.next" => C::TabStep(Step::Next),
            "tab.prev" => C::TabStep(Step::Previous),
            "pane.close" => C::PaneClose { pane: owned(a, "pane") },
            "pane.zoom" => C::PaneZoom { pane: owned(a, "pane") },
            "pane.float" => C::PaneFloat { pane: owned(a, "pane") },
            "float.minimise" => C::FloatMinimise,
            "float.dock" => C::FloatDock,
            "pane.focus" => C::PaneFocus { pane: owned(a, "pane"), terminal: owned(a, "terminal") },
            "pane.to_tab" => C::Arrange(Arrange::PaneToTab { pane: owned(a, "pane"), at: index(a).map(|i| i.saturating_sub(1)) }),
            "closed.reopen" => C::ClosedReopen,
            "nav.back" => C::Nav { forward: false },
            "nav.forward" => C::Nav { forward: true },
            "terminal.open" => C::TerminalOpen { argv: argv(a), folder: owned(a, "folder"), place: place(), name: owned(a, "name") },
            "terminal.show" => C::TerminalShow { terminal: owned(a, "terminal"), pane: owned(a, "pane") },
            "terminal.copy" => C::TerminalCopy,
            "terminal.paste" => C::TerminalPaste,
            "terminal.paste_image" => C::TerminalPasteImage,
            "terminal.find" => C::TerminalFind,
            "terminal.prompt-prev" => C::TerminalPrompt(Step::Previous),
            "terminal.prompt-next" => C::TerminalPrompt(Step::Next),
            "agent.next" => C::AgentStep(Step::Next),
            "agent.prev" => C::AgentStep(Step::Previous),
            "sidebar.toggle" => C::SidebarToggle,
            "focus.next_region" => C::FocusRegion(Step::Next),
            "focus.prev_region" => C::FocusRegion(Step::Previous),
            "side.toggle" => C::SideToggle { panel: a.get("panel").filter(|p| !p.is_null()).map(|p| p.as_str().unwrap_or_default().to_owned()) },
            "side.focus" => C::SideFocus,
            "side.maximize" => C::SideMaximize,
            "side.close" => C::SideClose,
            "change.open" => C::ChangeOpen { space: owned(a, "space") },
            "change.close" => C::ChangeClose,
            "request.open" => C::RequestOpen { space: owned(a, "space") },
            "requests.refresh" => C::RequestsRefresh,
            "automations.open" => C::AutomationsOpen { space: owned(a, "space"), activity: arg(a, "tab") == Some("activity") },
            "automations.pause_all" => C::AutomationsAll { run: false },
            "automations.resume_all" => C::AutomationsAll { run: true },
            "automations.start_engine" => C::AutomationsStartEngine,
            "automations.why" => C::AutomationsWhy,
            "automations.held_send" => held(HeldAct::Send),
            "automations.held_edit" => held(HeldAct::Edit),
            "automations.held_discard" => held(HeldAct::Discard { confirmed }),
            "automation.answer" => C::AutomationAnswer,
            "automation.ask_done" => C::AutomationAskDone,
            "app.help" => C::Help,
            #[cfg(feature = "dev")]
            "app.frame_times" => C::FrameTimes,
            "app.palette" => C::Palette,
            "app.settings" => C::Settings { section: owned(a, "section") },
            "app.machines" => C::Machines,
            "machine.add" => C::MachineAdd,
            "app.reset" => C::Reset { confirmed },
            "app.color_theme" => C::ColorTheme { name: owned(a, "name") },
            "app.text_rendering" => C::TextRendering { name: owned(a, "name") },
            "app.zoom_in" => C::Zoom(1),
            "app.zoom_out" => C::Zoom(-1),
            "app.zoom_reset" => C::Zoom(0),
            "app.quit" => C::Quit { noticed: arg(a, "notice").is_some() },
            "window.close" => C::WindowClose,
            "window.minimize" => C::WindowMinimize,
            "window.maximize" => C::WindowMaximize,
            _ => return None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_commands::COMMANDS;
    use serde_json::json;

    #[test]
    fn every_command_of_the_table_is_read_and_a_missing_argument_it_needs_is_said() {
        for c in COMMANDS {
            let needs = c.args.iter().any(|a| a.required);
            let bare = WindowCommand::read(c.name, &Value::Null).unwrap_or_else(|| panic!("{} is in the table and is not read", c.name));
            assert!(bare.is_err() || !needs, "{} runs without what the table says it needs", c.name);
            let named = matches!(c.name, "space.rename" | "tab.rename");
            assert!(bare.is_ok() || needs || named, "{}: {bare:?}", c.name);
        }
        assert!(WindowCommand::read("files.find", &Value::Null).is_none(), "a feature's command is the feature's");
    }

    #[test]
    fn what_ends_something_is_confirmed_only_by_a_true_and_a_wrong_word_is_refused() {
        for odd in [json!({}), json!({ "confirmed": "true" }), json!({ "confirmed": 1 }), json!({ "confirmed": null })] {
            assert_eq!(WindowCommand::read("space.close", &odd), Some(Ok(WindowCommand::SpaceClose { id: None, confirmed: false })), "{odd}");
            assert_eq!(WindowCommand::read("app.reset", &odd), Some(Ok(WindowCommand::Reset { confirmed: false })), "{odd}");
        }
        assert_eq!(WindowCommand::read("space.close", &json!({ "id": "sp1", "confirmed": true })), Some(Ok(WindowCommand::SpaceClose { id: Some("sp1".into()), confirmed: true })));
        for (name, args) in [("pane.split", json!({ "direction": "up" })), ("pane.go", json!({ "direction": "north" })), ("tab.merge", json!({ "into": "next", "edge": "middle" })), ("space.shift", json!({ "to": "top" }))] {
            assert!(WindowCommand::read(name, &args).expect("in the table").is_err(), "{name} {args}");
        }
    }
}
