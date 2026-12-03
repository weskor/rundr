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

