//! What runs in a terminal, as people see it: a name and an icon. Ported from herdr-app's
//! `programs.rs` (same `programs.json` table, same resolution rules); `icons` draws the icon
//! each entry names.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const BUILT_IN: &str = include_str!("../assets/programs.json");

#[derive(Deserialize, Default)]
struct Table {
    #[serde(default)]
    shells: Vec<String>,
    #[serde(default)]
    interpreters: Vec<String>,
    #[serde(default)]
    programs: BTreeMap<String, Entry>,
}

#[derive(Deserialize, Default, Clone)]
struct Entry {
    name: Option<String>,
    /// `icons/claude.svg`: the picture shown for it.
    icon: Option<String>,
    /// A one-colour glyph that takes the colour it is drawn in, not a picture with its own.
    tint: Option<bool>,
    /// Other process names (or agents' 7501 app names) for this entry.
    #[serde(default, rename = "match")]
    also: Vec<String>,
    /// The command that starts it (`["claude"]`): what Automations run for a fresh agent.
    #[serde(default)]
    run: Vec<String>,
}

/// How a terminal shows: from the agent's own report (`app`), else the program it runs (`argv`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Program {
    pub key: String,
    pub name: String,
    /// The shipped icon's name (`claude` for `icons/claude.svg`) and whether it is tinted.
    pub icon: Option<String>,
    pub tint: bool,
    pub shell: bool,
    pub agent: bool,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| serde_json::from_str(BUILT_IN).expect("assets/programs.json"));

fn table() -> &'static Table {
    &TABLE
}

/// The name a person knows the program `key` (`claude`, or `claude-t3`: an agent's profile is its app and its terminal) by ("Claude Code"); none for a word the table does not know.
pub fn name_of(key: &str) -> Option<String> {
    let t = table();
    let bare = key.rsplit_once("-t").filter(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map_or(key, |(app, _)| app);
    find(t, bare).and_then(|(k, e)| e.name.clone().or_else(|| Some(k.to_owned())))
}

/// The command that starts the agent `key` (`claude`), from the table.
pub fn run_argv(key: &str) -> Option<Vec<String>> {
    table().programs.get(key).map(|e| e.run.clone()).filter(|r| !r.is_empty())
}

/// The agents rundr knows how to start (`run` in the table): `(key, name)`, the one a fresh-agent automation names first.
pub fn startable() -> Vec<(String, String)> {
    table().programs.iter().filter(|(_, e)| !e.run.is_empty()).map(|(k, e)| (k.clone(), e.name.clone().unwrap_or_else(|| k.clone()))).collect()
}

/// The program for an agent's 7501 `app` and the argv of what runs.
pub fn of(app: Option<&str>, argv: &[String]) -> Program {
    resolve(table(), app, argv)
}

fn base(s: &str) -> &str {
    let s = s.rsplit(['/', '\\']).next().unwrap_or(s);
    let s = s.trim_start_matches('-');
    // Windows: `pwsh.exe` is `pwsh`.
    match s.len().checked_sub(4) {
        Some(i) if s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(".exe") => &s[..i],
        _ => s,
    }
}

/// PowerShell's single quotes, which include the curly ones.
const PS_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// The words back from a `& 'prog' 'arg 1'` line.
fn powershell_words(line: &str) -> Option<Vec<String>> {
    let mut chars = line.strip_prefix("& ")?.chars().peekable();
    let mut words = Vec::new();
    while let Some(c) = chars.next() {
        if c == ' ' {
            continue;
        }
        if !PS_QUOTES.contains(&c) {
            return None;
        }
        let mut w = String::new();
        while let Some(ch) = chars.next() {
            if PS_QUOTES.contains(&ch) {
                if chars.peek().is_some_and(|n| PS_QUOTES.contains(n)) {
                    w.push(chars.next().unwrap_or(ch));
                    continue;
                }
                break;
            }
            w.push(ch);
        }
        words.push(w);
    }
    Some(words)
}

fn find<'a>(t: &'a Table, name: &str) -> Option<(&'a str, &'a Entry)> {
    let lower = name.to_lowercase();
    t.programs
        .iter()
        .find(|(k, _)| k.as_str() == name || k.to_lowercase() == lower)
        .or_else(|| t.programs.iter().find(|(_, e)| e.also.iter().any(|a| a == name || a.to_lowercase() == lower)))
        .map(|(k, e)| (k.as_str(), e))
}

fn resolve(t: &Table, app: Option<&str>, argv: &[String]) -> Program {
    if let Some(app) = app.filter(|a| !a.is_empty()) {
        return match find(t, app) {
            Some((key, e)) => shown(key, e, None, false, true),
            None => shown("agent", t.programs.get("agent").unwrap_or(&Entry::default()), Some(app), false, true),
        };
    }
    // herdr-app starts commands in the person's shell: `zsh -ic '"$@"; exec "$0" -i' zsh <cmd>...`.
    if argv.len() > 4
        && t.shells.iter().any(|s| s == base(&argv[0]))
        && argv[1].starts_with('-')
        && argv[1].ends_with('c')
        && (argv[2].contains("\"$@\"") || argv[2] == "command $argv[2..]; exec $argv[1] -i")
    {
        return resolve(t, None, &argv[4..]);
    }
    // On Windows: `pwsh -NoExit -Command "& 'codex' ..."`.
    if argv.len() == 4
        && t.shells.iter().any(|s| s == base(&argv[0]))
        && argv[1] == "-NoExit"
        && argv[2] == "-Command"
        && let Some(words) = powershell_words(&argv[3])
    {
        return resolve(t, None, &words);
    }
    let Some(first) = argv.first().map(|a| base(a)) else {
        return shown("shell", t.programs.get("shell").unwrap_or(&Entry::default()), None, true, false);
    };
    // `node .../vite.js dev`, `npx vite`, `uv run pytest`: the program they run, when it's known.
    if t.interpreters.iter().any(|i| i == first) {
        for arg in argv[1..].iter().filter(|a| !a.starts_with('-')) {
            // A script's name without its extension (`vite.js`), never a module path (`http.server`).
            let name = base(arg);
            let stem = [".js", ".mjs", ".cjs", ".ts", ".py", ".rb"].iter().find_map(|x| name.strip_suffix(x)).unwrap_or(name);
            if let Some((key, e)) = find(t, stem).filter(|(k, _)| !t.interpreters.iter().any(|i| i == k)) {
                return shown(key, e, None, false, false);
            }
        }
    }
    if let Some((key, e)) = find(t, first) {
        return shown(key, e, None, false, false);
    }
    if t.shells.iter().any(|s| s == first) {
        return shown("shell", t.programs.get("shell").unwrap_or(&Entry::default()), Some(first), true, false);
    }
    shown("program", t.programs.get("program").unwrap_or(&Entry::default()), Some(first), false, false)
}

fn shown(key: &str, e: &Entry, name: Option<&str>, shell: bool, agent: bool) -> Program {
    Program {
        key: key.to_owned(),
        name: name.map(str::to_owned).or_else(|| e.name.clone()).unwrap_or_else(|| key.to_owned()),
        icon: e.icon.as_deref().and_then(icon_name).map(str::to_owned),
        tint: e.tint.unwrap_or(true),
        shell,
        agent,
    }
}

/// `icons/claude.svg` as `claude`.
fn icon_name(path: &str) -> Option<&str> {
    path.strip_prefix("icons/")?.strip_suffix(".svg")
}

/// What a terminal runs now (core's `foreground`), else what it started with.
pub fn running_argv(rec: &serde_json::Value) -> Vec<String> {
    let argv = |v: &serde_json::Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect() };
    let fg = argv(&rec["foreground"]["argv"]);
    if fg.is_empty() { argv(&rec["argv"]) } else { fg }
}

/// An agent working, or a program other than the shell in front (an agent
/// between turns isn't, even started from a shell).
pub fn busy(status: Option<&str>, program: &Program) -> bool {
    status == Some("working") || !(program.shell || program.agent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(app: Option<&str>, argv: &[&str]) -> String {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        resolve(table(), app, &argv).key
    }

    #[test]
    fn powershell_words_survive_quotes() {
        let words = powershell_words("& 'pi' 'it''s \u{2019}\u{2019}fine\u{2019}\u{2019}' '' 'a  b'").unwrap();
        assert_eq!(words, ["pi", "it's \u{2019}fine\u{2019}", "", "a  b"]);
    }

    #[test]
    fn agents_shells_tools_and_what_interpreters_run() {
        assert_eq!(key(Some("claude-code"), &["/bin/zsh"]), "claude");
        assert_eq!(key(Some("newagent"), &[]), "agent");
        assert_eq!(key(None, &["/bin/zsh"]), "shell");
        assert_eq!(key(None, &["-zsh"]), "shell");
        assert_eq!(key(None, &["nvim", "x.rs"]), "nvim");
        assert_eq!(key(None, &["vi"]), "vim");
        assert_eq!(key(None, &["node", "/x/node_modules/.bin/vite", "dev"]), "vite");
        assert_eq!(key(None, &["npx", "vitest"]), "vitest");
        assert_eq!(key(None, &["node", "server.js"]), "node");
        assert_eq!(key(None, &["python3", "-m", "http.server", "8799"]), "python");
        assert_eq!(key(None, &["uv", "run", "pytest"]), "pytest");
        assert_eq!(key(None, &["mytool"]), "program");
        assert_eq!(key(None, &["/bin/zsh", "-ic", "\"$@\"; exec \"$0\" -i", "/bin/zsh", "vi", "x"]), "vim");
        assert_eq!(key(None, &["/usr/bin/fish", "-ic", "command $argv[2..]; exec $argv[1] -i", "/usr/bin/fish", "vi", "x"]), "vim");
        assert_eq!(key(None, &["pwsh.exe", "-NoExit", "-Command", "& 'codex' 'fix it'"]), "codex");
        assert_eq!(key(None, &[r"C:\Windows\powershell.exe"]), "shell");
    }

    #[test]
    fn agent_names_come_from_the_table() {
        let argv: Vec<String> = vec![];
        let p = resolve(table(), Some("claude-code"), &argv);
        assert_eq!((p.name.as_str(), p.agent, p.shell), ("Claude Code", true, false));
        assert_eq!(p.icon.as_deref(), Some("claude"));
        assert!(!p.tint, "a brand mark keeps its own colours");
        let other = resolve(table(), Some("mine"), &argv);
        assert_eq!(other.name, "mine");
    }

    #[test]
    fn busy_is_an_agent_working_or_a_program_in_front_of_the_shell() {
        let program = |shell, agent| Program { shell, agent, ..Default::default() };
        assert!(busy(Some("working"), &program(false, true)));
        assert!(!busy(Some("idle"), &program(false, true)), "an agent between turns isn't");
        assert!(!busy(None, &program(true, false)));
        assert!(busy(None, &program(false, false)), "vim in front of the shell");
    }

    #[test]
    fn running_argv_prefers_the_foreground_program() {
        let rec = serde_json::json!({"argv": ["zsh"], "foreground": {"argv": ["vim", "x"]}});
        assert_eq!(running_argv(&rec), ["vim", "x"]);
        assert_eq!(running_argv(&serde_json::json!({"argv": ["zsh"], "foreground": {"argv": []}})), ["zsh"]);
    }
}
