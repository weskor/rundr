//! What the palette says about a command on its lit row: one short sentence in plain words, written for the person using the window. A command that is as plain
//! as its name ("Next tab") has none. These are never the command table's help (`commands::Command::about`: arguments, defaults and literal values for the scripts
//! that run the commands), so a command that is added has no description until it gets one here, and the palette shows only its name. The test
//! `no_description_is_command_help` holds every row of every table to that.

/// The description of each palette entry that has one, by the action it runs (`pane.split:right`).
const ABOUT: &[(&str, &str)] = &[
    ("space.new", "A new space with its first terminal"),
    ("space.close", "End a space and its terminals"),
    ("space.rename", "Change the name of a space"),
    ("tab.new", "A new tab with a terminal"),
    ("tab.close", "End a tab and its terminals"),
    ("tab.rename", "Change the name of a tab"),
    ("tab.settle", "Take it out of the lists; it keeps running"),
    ("tab.unsettle", "Show a tab you put away again"),
    ("pane.split:right", "A new terminal to the right of this one"),
    ("pane.split:down", "A new terminal below this one"),
    ("pane.close", "End the terminal in this pane"),
    ("pane.zoom", "Focus on this pane, then back again"),
    ("pane.go:left", "Move to the pane on the left"),
    ("pane.go:right", "Move to the pane on the right"),
    ("pane.go:up", "Move to the pane above"),
    ("pane.go:down", "Move to the pane below"),
    ("pane.swap:left", "Trade places with the pane on the left"),
    ("pane.swap:right", "Trade places with the pane on the right"),
    ("pane.swap:up", "Trade places with the pane above"),
    ("pane.swap:down", "Trade places with the pane below"),
    ("tab.shift:left", "Move the tab a place toward the start"),
    ("tab.shift:right", "Move the tab a place toward the end"),
    ("tab.shift:first", "Put the tab at the start of the strip"),
    ("tab.shift:last", "Put the tab at the end of the strip"),
    ("tab.to_space:next", "Send the tab to the next space"),
    ("tab.to_space:previous", "Send the tab to the previous space"),
    ("tab.merge:next", "Put its panes in the next tab"),
    ("tab.merge:previous", "Put its panes in the previous tab"),
    ("pane.to_tab", "Give this pane a tab of its own"),
    ("pane.dock:left", "Move this pane against the left edge"),
    ("pane.dock:right", "Move this pane against the right edge"),
    ("pane.dock:up", "Move this pane against the top edge"),
    ("pane.dock:down", "Move this pane against the bottom edge"),
    ("nav.back", "Return to where you were before"),
    ("nav.forward", "Go on again after going back"),
    ("terminal.open", "A new terminal as a tab of its own"),
    ("agent.next", "Go to the next agent in the list"),
    ("agent.prev", "Go to the previous agent in the list"),
    ("change.open", "Read what this space\u{2019}s branch has changed"),
    ("change.close", "Close the Changes tab"),
    ("change.instructions", "What walkthroughs should stress here"),
    ("change.generate", "Have an agent write the walkthrough"),
    ("change.summary", "What you have read and what is left"),
    ("change.send", "Preview your notes as a review to send"),
    ("change.mode:overview", "The request, its checks and its commits"),
    ("change.tree", "Show or hide the files beside the diff"),
    ("change.option:whitespace", "Hide lines that only differ in spacing"),
    ("change.option:tests", "Hide the files that are tests"),
    ("change.option:wrap", "Break long lines instead of scrolling"),
    ("change.option:style", "Switch how a change is drawn"),
    ("change.option:layout", "Switch between side by side and one column"),
    ("change.option:discussion", "Show the conversation on its lines"),
    ("change.discussion", "Jump to a thread waiting for an answer"),
    ("change.walk:layout", "Switch between Read and Play"),
    ("change.walk:layout-read", "Read the walkthrough step by step"),
    ("change.walk:layout-play", "Play the walkthrough as it reads aloud"),
    ("change.walk:map", "Show or hide the map of the steps"),
    ("change.tree:focus", "Move the keys to the files"),
    ("change.notes", "Every note you wrote in this change"),
    ("change.ask", "Ask an agent about the lines you selected"),
    ("change.files", "Jump to any file of the repository"),
    ("change.commits", "Choose one commit or all changes"),
    ("change.commit:next", "Read the next commit"),
    ("change.commit:prev", "Read the previous commit"),
    ("change.commit:all", "Read every commit together"),
    ("change.commit:worktree", "Read what is not committed yet"),
    ("change.commit:since-stopped", "What is new in the tree this turn"),
    ("change.commit:since-look", "What changed while you were away"),
    ("change.tell_notes", "Type your notes into its terminal"),
    ("change.reload", "Read the uncommitted changes again"),
    ("change.refresh", "Bring in commits made since this opened"),
    ("terminal.right_click:menu", "A right click in a terminal opens a menu"),
    ("terminal.right_click:program", "A right click goes to the running program"),
    ("change.grep", "Find text anywhere in the repository"),
    ("files.open", "Browse the folder and read its files"),
    ("files.close", "Close the Files tab"),
    ("files.jump", "Jump to any file of the folder"),
    ("files.reload", "Read the open file again"),
    ("files.refresh", "Look at the disk again"),
    ("files.reopen", "Bring back the tab you closed last"),
    ("files.close_tab", "Close the tab of the open file"),
    ("files.close_others", "Keep only the open file"),
    ("files.preview:source", "Show the text of the file"),
    ("files.preview:preview", "Show the rendered look of the file"),
    ("files.wrap", "Break long lines instead of scrolling"),
    ("files.ignored", "Show what git leaves out of the tree"),
    ("files.hidden", "Show files whose names start with a dot"),
    ("files.open_all_folders", "Open every folder of the tree"),
    ("files.close_all_folders", "Close every folder of the tree"),
    ("files.copy_path", "Copy the path of the open file"),
    ("files.copy_path:true", "Copy the path and the line"),
    ("files.goto", "Scroll to a line number"),
    ("files.find", "Search the text of the open file"),
    ("files.focus", "Move the keys between tree and file"),
    ("request.open", "Open the pull request in your browser"),
    ("requests.refresh", "Look for pull requests again"),
    ("sidebar.toggle", "Show the sidebar or fold it to its rail"),
    ("app.help", "What each key does"),
    ("app.settings", "Change how rundr looks and works"),
    ("automations.open", "Events and timers that wake an agent"),
    ("automations.pause_all", "Nothing fires until you resume them"),
    ("automations.resume_all", "Let the automations run again"),
    ("automations.why", "Why it would not type"),
    ("app.machines", "The machines you can reach"),
    ("machine.add", "Connect another computer over ssh"),
    ("app.theme:dark", "Always use the dark theme"),
    ("app.theme:light", "Always use the light theme"),
    ("app.theme:system", "Follow your system\u{2019}s theme"),
    ("app.color_theme", "Pick one of the colour themes"),
    ("app.zoom_in", "Draw everything bigger"),
    ("app.zoom_out", "Draw everything smaller"),
    ("app.zoom_reset", "Draw everything at its normal size"),
    ("app.reset", "Put the keys and window back as they came"),
    ("app.quit", "Close rundr; your terminals keep running"),
    ("files.search", "Find words in every file of this space"),
    ("app.rewind", "Step back over the window\u{2019}s last minute"),
    ("app.dictate", "Talk, and the words go where you are"),
];

/// The description of the palette entry that runs `action`, or `""` (the palette then shows the name alone).
pub fn about(action: &str) -> &'static str {
    ABOUT.iter().find(|(a, _)| *a == action).map_or("", |(_, words)| words)
}

#[cfg(test)]
mod tests {
    use super::about;
    use crate::commands;

    /// What only a script could make sense of: a quote, a backtick, a `name:value` or `a.b` command name, a default, a list of literal values, a path.
    fn leak(words: &str) -> Option<&'static str> {
        let lower = words.to_lowercase();
        if words.contains(['"', '`', '\'', '<', '>', '{', '}', '[', ']', '=', '|', '~', '/', '\\']) {
            return Some("a quote, a bracket or a path");
        }
        if words.split_whitespace().any(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != ':' && c != '_').contains(['.', ':', '_']) && !w.ends_with('.')) {
            return Some("an id, an argument or a command name");
        }
        for marker in ["default", "argument", "(", ")", "shorthand", "argv", "id:", "value ", "true", "false", "null", "keys.json"] {
            if lower.contains(marker) {
                return Some(marker);
            }
        }
        // An "a, b or c" run: a list of literal values.
        if words.matches(',').count() >= 2 || (words.contains(',') && lower.contains(" or ")) {
            return Some("a list of values");
        }
        None
    }

    /// Every palette entry, with its description.
    fn described() -> Vec<(String, String, &'static str)> {
        commands::palette_entries().into_iter().map(|(title, action)| {
            let words = about(&action);
            (title, action, words)
        }).collect()
    }

    #[test]
    fn no_description_is_command_help() {
        for (title, action, words) in described() {
            if words.is_empty() {
                continue;
            }
            let (command, _) = commands::parse_action(&action).unwrap_or_else(|e| panic!("{title}: {e}"));
            assert_ne!(words, command.about, "{title}: the command's help is not a description");
            assert!(!command.about.contains(words) && !words.contains(command.about), "{title}: {words:?} is a piece of the command's help");
            if let Some(what) = leak(words) {
                panic!("{title} ({action}): {words:?} has {what}");
            }
            // One short sentence: it fits the lit row after the name (280 pt of 14 pt text is about 42 characters; past that the row cuts it), starts a sentence
            // and ends none, and says something the title does not.
            assert!(words.chars().count() <= 42, "{title}: {words:?} is too long for the lit row");
            assert!(words.chars().next().is_some_and(char::is_uppercase), "{title}: {words:?} starts with a capital");
            assert!(!words.ends_with(['.', '!', '?', ':', ',', ';']) && !words.contains(". "), "{title}: {words:?} is one sentence with no full stop");
            assert!(!words.contains("  ") && words == words.trim(), "{title}: {words:?} has loose spaces");
            assert!(words.chars().all(|c| !c.is_control()) && !words.contains("..."), "{title}: {words:?}");
            assert_ne!(words.to_lowercase(), title.to_lowercase(), "{title}: it says what the title says");
        }
    }

    #[test]
    fn the_leak_check_catches_what_command_help_looks_like() {
        // The check is only as good as what it refuses: the shapes command help is made of.
        for bad in ["Split a pane (default: the focused one) \"right\" or \"down\"", "pane.split:right", "Show a space (by position or id)", "Use `rundr` here", "Show the next space, tab, or pane", "Take true or false"] {
            assert!(leak(bad).is_some(), "{bad:?} is not caught");
        }
        for good in ["A new terminal to the right of this one", "Read what this space\u{2019}s branch has changed", "Put the keys and window back as they came"] {
            assert_eq!(leak(good), None, "{good:?} is plain words");
        }
    }

    #[test]
    fn every_description_belongs_to_a_palette_entry_and_the_ones_that_matter_have_one() {
        // A row in the table whose entry is gone is dead text.
        let actions: Vec<String> = commands::palette_entries().into_iter().map(|(_, a)| a).collect();
        for (action, _) in super::ABOUT {
            assert!(actions.iter().any(|a| a == action), "{action} describes an entry the palette no longer has");
        }
        let mut seen: Vec<&str> = super::ABOUT.iter().map(|(a, _)| *a).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), super::ABOUT.len(), "an entry is described twice");
        // The commands that were the leak: a split, a close, a new space.
        for action in ["pane.split:right", "pane.split:down", "pane.close", "space.new", "tab.new", "change.open", "change.ask"] {
            assert!(!about(action).is_empty(), "{action} has a description");
        }
        assert_eq!(about("tab.next"), "", "a command as plain as its name has none");
        assert_eq!(about("no.such:thing"), "");
    }
}
