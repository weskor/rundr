//! How terminals and tabs are called: a terminal's title as shown (without an
//! agent's spinner frames), and when a tab shows its terminal's own title instead of
//! its name. Ported from herdr-app's `terminal.rs` (`shown_title`) and the agents and
//! tabs mods.

/// Its title as shown: an agent's spinner frame in front is dropped (braille dots,
/// Claude Code's stars and its half circles; a status icon like a check stays).
pub fn shown_title(title: &str) -> &str {
    let spinner = |c: char| {
        matches!(c, '\u{2800}'..='\u{28ff}' | '\u{00b7}' | '\u{2722}' | '\u{2733}' | '\u{2736}' | '\u{273b}' | '\u{273d}' | '\u{25d0}'..='\u{25d3}')
    };
    let rest = title.trim_start_matches(|c: char| spinner(c) || c.is_whitespace());
    let led = title.len() - rest.len();
    if rest.is_empty() || !title[..led].chars().any(spinner) || !title[..led].ends_with(char::is_whitespace) { title } else { rest }
}

/// A title without the symbols and spaces in front of it.
pub fn clean(s: &str) -> &str {
    s.trim_start_matches(|c: char| !c.is_alphanumeric()).trim()
}

fn is_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    s.starts_with('~') || s.starts_with('/') || (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\')
}

/// What a tab is called when it shows its terminal: the tab's name, unless that
/// is just the program's name and the terminal's own title says more (a task, not a
/// folder, a `user@host` or the program again).
pub fn tab_title(tab_name: &str, program_name: Option<&str>, program_key: Option<&str>, live_title: &str) -> String {
    let live = clean(live_title);
    // The path test reads the title as the terminal wrote it: cleaning would strip the `~`.
    let telling = !live.is_empty()
        && Some(live) != program_name
        && !is_path(live_title.trim())
        && !live.contains('@')
        && Some(live.to_lowercase().as_str()) != program_key;
    if Some(tab_name) == program_name && telling { live.to_owned() } else { tab_name.to_owned() }
}

/// What an agent is doing, as a row of the sidebar or the palette names it: the terminal's own title when it tells something (a task, not a folder, a `user@host` or the program again),
/// else the tab's name when a person gave the tab one (`tab_name` is the stored name: empty, a `tbN` id name or a bare number is the app's own), else the program, else the tab's
/// shown name.
pub fn agent_label(tab_name: &str, shown_tab_name: &str, program_name: Option<&str>, program_key: Option<&str>, live_title: &str) -> String {
    let live = clean(live_title);
    // A shell's own name says nothing of what the agent is doing.
    let telling = !live.is_empty()
        && Some(live) != program_name
        && !is_path(live_title.trim())
        && !live.contains('@')
        && Some(live.to_lowercase().as_str()) != program_key
        && !matches!(live, "zsh" | "bash" | "fish" | "sh" | "nu" | "pwsh");
    let own = tab_name.is_empty() || tab_name.bytes().all(|b| b.is_ascii_digit()) || tab_name.strip_prefix("tb").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if telling {
        live.to_owned()
    } else if !own && Some(tab_name) != program_name {
        tab_name.to_owned()
    } else {
        program_name.filter(|p| !p.is_empty()).map_or_else(|| shown_tab_name.to_owned(), str::to_owned)
    }
}

/// A tab's name where the tab strip draws it: an automatic `tbN` id name reads as
/// the program in it.
pub fn tab_label(name: &str, program_name: Option<&str>) -> String {
    let auto = name.strip_prefix("tb").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if auto { program_name.unwrap_or("Terminal").to_owned() } else { name.to_owned() }
}

/// How people call an agent, from its 7501 `app`.
pub fn agent_name(app: &str) -> String {
    match app {
        "claude" | "claude-code" => "Claude Code".into(),
        "codex" => "Codex".into(),
        "pi" => "Pi".into(),
        "opencode" => "OpenCode".into(),
        "cursor" | "cursor-agent" => "Cursor".into(),
        "amp" => "Amp".into(),
        "grok" => "Grok".into(),
        other => other.to_owned(),
    }
}


#[cfg(test)]
mod tests {
    use super::agent_label;

    const CLAUDE: (Option<&str>, Option<&str>) = (Some("Claude Code"), Some("claude"));

    #[test]
    fn an_agent_is_named_by_what_it_does_then_by_a_tab_a_person_named_then_by_its_program() {
        let label = |tab: &str, title: &str| agent_label(tab, if tab.is_empty() { "1" } else { tab }, CLAUDE.0, CLAUDE.1, title);
        // The terminal's own title wins over a name on the tab.
        assert_eq!(label("main", "Add the activity rows"), "Add the activity rows");
        // A title that says nothing (the program again, a folder, user@host) leaves the tab a person named.
        assert_eq!(label("billing", "claude"), "billing");
        assert_eq!(label("billing", "~/work/rundr"), "billing");
        assert_eq!(label("billing", "wes@box: ~"), "billing");
        assert_eq!(label("billing", "zsh"), "billing");
        // The app's own tab names (empty, a bare number, `tbN`) are not a name: the program.
        assert_eq!(label("", ""), "Claude Code");
        assert_eq!(label("2", "Claude Code"), "Claude Code");
        assert_eq!(label("tb7", ""), "Claude Code");
        // A tab named after the program is the program.
        assert_eq!(label("Claude Code", "claude"), "Claude Code");
    }
}
