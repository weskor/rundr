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

/// How long a title is in a row, a toast, a header and a name: 80 characters, the last an ellipsis when it was cut.
pub const ROW: usize = 80;
/// How long it is in the body of an operating system notification.
pub const NOTIFICATION: usize = 120;

fn drops(c: char) -> bool {
    // The embeddings, overrides and isolates reorder what is around them; the zero-width space, the word joiner, the byte order mark and the soft hyphen are drawn as nothing.
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}' | '\u{2060}' | '\u{feff}' | '\u{00ad}')
}

/// Characters that join or point text and are drawn as nothing alone: the zero-width joiner and non-joiner (emoji sequences, Persian, Indic scripts) and the direction marks (right-to-left text). They are kept
/// next to a visible character, and a text of only these is empty.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200c}'..='\u{200f}' | '\u{061c}')
}

/// Text made safe to show (a terminal's title, a tab's or a space's name): a control character, C0 or C1 (a NUL, an escape, a newline, a tab, the next-line, the line and paragraph separators) becomes a
/// space, the bidi embeddings, overrides and isolates and the zero-width space, word joiner, byte order mark and soft hyphen are dropped, runs of spaces become one, the ends are trimmed. The joiners and the
/// direction marks stay (emoji, Persian, Indic scripts and right-to-left text need them); a text with no visible character is empty. Not cut: see [`safe`]. A name a person gave is never stored in this form:
/// it is made where it is drawn.
pub fn strip(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(4 * ROW));
    for c in raw.chars().filter(|c| !drops(*c)) {
        let c = if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c };
        if c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    if out.chars().all(|c| c == ' ' || invisible(c)) {
        out.clear();
    }
    out
}

/// [`strip`] and at most `cap` characters (`ROW`, `NOTIFICATION`), the last one an ellipsis when it was cut. Empty when nothing is left: the caller falls back to the next name in its order.
pub fn safe(raw: &str, cap: usize) -> String {
    let s = strip(raw);
    if s.chars().count() <= cap {
        return s;
    }
    let mut cut: String = s.chars().take(cap.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    cut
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
    let stripped = strip(live_title);
    let live = clean(&stripped);
    // The path test reads the title as the terminal wrote it: cleaning would strip the `~`.
    let telling = !live.is_empty()
        && Some(live) != program_name
        && !is_path(stripped.trim())
        && !live.contains('@')
        && Some(live.to_lowercase().as_str()) != program_key;
    if Some(tab_name) == program_name && telling { safe(live, ROW) } else { tab_name.to_owned() }
}

/// Whether a terminal's title (`stripped` of controls, `live` also cleaned of its mark) says what the agent is doing: a task, not nothing, a folder, a `user@host`, a shell's name or the program again.
fn tells_the_task(stripped: &str, live: &str, program_name: Option<&str>, program_key: Option<&str>) -> bool {
    !live.is_empty()
        && Some(live) != program_name
        && !is_path(stripped.trim())
        && !live.contains('@')
        && Some(live.to_lowercase().as_str()) != program_key
        && !matches!(live, "zsh" | "bash" | "fish" | "sh" | "nu" | "pwsh")
}

/// Whether the agent's row already says `live_title` (it is the task the row is named by: `agent_label`'s first choice), so an activity line that repeated it would say nothing new.
pub fn is_the_rows_task(live_title: &str, program_name: Option<&str>, program_key: Option<&str>) -> bool {
    let stripped = strip(live_title);
    let live = clean(&stripped);
    !safe(live, ROW).is_empty() && tells_the_task(&stripped, live, program_name, program_key)
}

/// What an agent is doing, as a row of the sidebar or the palette names it: the terminal's own title when it tells something (a task, not a folder, a `user@host` or the program again),
/// else the tab's name when a person gave the tab one (`tab_name` is the stored name: empty, a `tbN` id name or a bare number is the app's own), else the program, else the tab's
/// shown name.
pub fn agent_label(tab_name: &str, shown_tab_name: &str, program_name: Option<&str>, program_key: Option<&str>, live_title: &str, cap: usize) -> String {
    let stripped = strip(live_title);
    let live = clean(&stripped);
    let tab_name = strip(tab_name);
    let telling = tells_the_task(&stripped, live, program_name, program_key);
    let own = tab_name.is_empty() || tab_name.bytes().all(|b| b.is_ascii_digit()) || tab_name.strip_prefix("tb").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    // The first name of the order that says something once it is safe to show.
    let named = (!own && Some(tab_name.as_str()) != program_name).then_some(tab_name.as_str());
    let candidates = [telling.then_some(live), named, program_name.filter(|p| !p.is_empty()), Some(shown_tab_name)];
    candidates.into_iter().flatten().map(|c| safe(c, cap)).find(|c| !c.is_empty()).unwrap_or_default()
}

/// What the agent in the terminal at `address` is doing, as the sidebar's row names it ([`agent_label`]); none when the terminal is in no tab. `rec` is its live record (`program`, `title`).
pub fn terminal_label(model: &crate::model::Model, rec: Option<&serde_json::Value>, address: &str, cap: usize) -> Option<String> {
    let pane = model.pane_of(address)?;
    let (space, tab) = (model.space_of(&pane)?, model.tab_of(&pane)?);
    let program = rec.map(|r| &r["program"]);
    let title = rec.and_then(|r| r["title"].as_str()).map(shown_title).unwrap_or_default();
    Some(agent_label(&tab.name(), &crate::model::Model::tab_name(space, tab), program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title, cap))
}

/// A tab's name where the tab strip draws it: an automatic `tbN` id name reads as
/// the program in it.
pub fn tab_label(name: &str, program_name: Option<&str>) -> String {
    let auto = name.strip_prefix("tb").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if auto { program_name.unwrap_or("Terminal").to_owned() } else { safe(name, ROW) }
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
    use super::{NOTIFICATION, ROW, agent_label, safe, tab_label, tab_title};

    const CLAUDE: (Option<&str>, Option<&str>) = (Some("Claude Code"), Some("claude"));

    #[test]
    fn an_agent_is_named_by_what_it_does_then_by_a_tab_a_person_named_then_by_its_program() {
        let label = |tab: &str, title: &str| agent_label(tab, if tab.is_empty() { "1" } else { tab }, CLAUDE.0, CLAUDE.1, title, ROW);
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

    /// A title is text from a stranger: what is shown of it has no control, no bidi override, no zero-width character, one space at a time, and a length.
    #[test]
    fn a_hostile_title_is_made_safe_to_show() {
        let long = "x".repeat(10_000);
        let table: &[(&str, usize, &str)] = &[
            ("fix the build", ROW, "fix the build"),
            ("nul\0inside", ROW, "nul inside"),
            ("line one\nline two\r\nthree", ROW, "line one line two three"),
            ("tab\there\u{85}next\u{2028}after\u{9b}csi", ROW, "tab here next after csi"),
            ("\u{1b}[31mred\u{1b}[0m", ROW, "[31mred [0m"),
            // The right-to-left override that makes "gnp.exe" read "exe.png", and the isolates.
            ("invoice\u{202e}gnp.exe", ROW, "invoicegnp.exe"),
            ("a\u{2066}b\u{2067}c\u{2068}d\u{2069}e\u{202a}f\u{202b}g\u{202c}h\u{202d}i", ROW, "abcdefghi"),
            ("zero\u{200b}width\u{feff}\u{2060}soft\u{ad}chars", ROW, "zerowidthsoftchars"),
            // What right-to-left text and emoji need stays: the joiner in a woman technologist, the non-joiner in Persian, the marks.
            ("\u{1f469}\u{200d}\u{1f4bb}", ROW, "\u{1f469}\u{200d}\u{1f4bb}"),
            ("\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}", ROW, "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}"),
            ("\u{627}\u{200f}\u{644}\u{200e}x\u{61c}", ROW, "\u{627}\u{200f}\u{644}\u{200e}x\u{61c}"),
            ("\u{200d}\u{200c}\u{200f}", ROW, ""),
            (" \u{200d} \u{200e}", ROW, ""),
            ("  many   spaces \t\n here  ", ROW, "many spaces here"),
            ("\0\u{1}\u{2}\n\r\t\u{202e}", ROW, ""),
            ("\u{200b}\u{200b}", ROW, ""),
        ];
        for (raw, cap, want) in table {
            assert_eq!(safe(raw, *cap), *want, "{raw:?}");
        }
        // 10,000 characters: 80 for a row (79 and the ellipsis), 120 for a notification, counted in characters, not bytes.
        let row = safe(&long, ROW);
        assert_eq!((row.chars().count(), row.ends_with('\u{2026}')), (ROW, true));
        assert_eq!(safe(&long, NOTIFICATION).chars().count(), NOTIFICATION);
        assert_eq!(safe(&"\u{e9}".repeat(200), ROW).chars().count(), ROW);
        assert_eq!(safe(&"x".repeat(ROW), ROW), "x".repeat(ROW));
    }

    /// Every reader goes through it: a title or a name that is only controls says nothing and the next name in the order is shown.
    #[test]
    fn a_title_that_is_only_controls_falls_back_to_the_next_name() {
        let hostile = "\u{1b}\0\n\u{202e}\u{200b}";
        assert_eq!(agent_label("", "1", CLAUDE.0, CLAUDE.1, hostile, ROW), "Claude Code");
        assert_eq!(agent_label("billing", "billing", CLAUDE.0, CLAUDE.1, hostile, ROW), "billing");
        // A tab named by a stranger in controls only is the app's own name, then the program.
        assert_eq!(agent_label("\n\u{202e}", "\n", CLAUDE.0, CLAUDE.1, "zsh", ROW), "Claude Code");
        assert_eq!(agent_label("", "", None, None, hostile, ROW), "");
        // A telling title is shown cut: an agent's row and a notification have their own lengths.
        let long = format!("{}\u{202e}", "word ".repeat(100));
        assert_eq!(agent_label("", "1", CLAUDE.0, CLAUDE.1, &long, ROW).chars().count(), ROW);
        assert_eq!(agent_label("", "1", CLAUDE.0, CLAUDE.1, &long, NOTIFICATION).chars().count(), NOTIFICATION);
        // A tab shows its terminal's title the same way, and its own name.
        assert_eq!(tab_title("Claude Code", CLAUDE.0, CLAUDE.1, "Fix\nthe\u{202e} login"), "Fix the login");
        assert_eq!(tab_title("Claude Code", CLAUDE.0, CLAUDE.1, "\u{1b}\u{202e}"), "Claude Code");
        assert_eq!(tab_label("re\u{202e}view\n", Some("zsh")), "review");
        assert_eq!(tab_label("tb3", Some("zsh")), "zsh");
    }
}
