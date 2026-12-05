//! The agents rundr can teach, as data. An entry exists only with the source of each of its ways written beside it (the official documentation's URL, or `<cli> --help` and its version): an agent that
//! cannot be verified gets nothing, and `status` says "rundr does not know how to teach <agent>". Keys are the program keys of `crates/rundr-core/assets/programs.json`.

/// How to teach an agent when rundr starts it: arguments that append a short text to its system prompt.
#[derive(Clone, Copy, Debug)]
pub struct Launch {
    /// The flag that takes the text as the next argument.
    pub flag: &'static str,
    pub source: &'static str,
}

/// An agent's own per-user skills folder.
#[derive(Clone, Copy, Debug)]
pub struct Folder {
    /// Relative to the home folder: where `<skill>/SKILL.md` goes.
    pub skills: &'static str,
    /// Relative to the home folder: the agent is on this machine when this folder is. It is never created; `skills` is created inside the home when it is missing.
    pub present: &'static str,
    pub source: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Agent {
    pub key: &'static str,
    pub name: &'static str,
    pub launch: Option<Launch>,
    pub folder: Option<Folder>,
}

const fn folder(skills: &'static str, present: &'static str, source: &'static str) -> Option<Folder> {
    Some(Folder { skills, present, source })
}

const fn launch(flag: &'static str, source: &'static str) -> Option<Launch> {
    Some(Launch { flag, source })
}

/// Every verified agent. Folder sources were read on 2026-12-05; a skill folder's `name` is the folder's name (agentskills.io/specification: 1 to 64 lowercase letters, digits and single hyphens), which is
/// what `install` writes.
pub const AGENTS: &[Agent] = &[
    Agent {
        key: "claude",
        name: "Claude Code",
        launch: launch("--append-system-prompt", "`claude --help`, version 2.1.336"),
        folder: folder(".claude/skills", ".claude", "https://code.claude.com/docs/en/skills (Personal: ~/.claude/skills/<skill-name>/SKILL.md; `name` defaults to the folder's)"),
    },
    Agent {
        key: "pi",
        name: "Pi",
        launch: launch("--append-system-prompt", "`pi --help` (`--append-system-prompt <text>`, as given in the task's brief; `omp --help`, version 19.4.1, has the same flag)"),
        folder: folder(".pi/agent/skills", ".pi", "https://pi.dev/docs/latest/configuration (the agent directory, ~/.pi/agent) and https://pi.dev/docs/latest/skills (Agent Skills; global ~/.pi/agent/skills/)"),
    },
    Agent { key: "codex", name: "Codex", launch: None, folder: folder(".agents/skills", ".codex", "https://developers.openai.com/codex/skills (USER: $HOME/.agents/skills)") },
    Agent { key: "opencode", name: "OpenCode", launch: None, folder: folder(".config/opencode/skills", ".config/opencode", "https://opencode.ai/docs/skills/ (Global: ~/.config/opencode/skills)") },
    Agent { key: "gemini", name: "Gemini", launch: None, folder: folder(".gemini/skills", ".gemini", "https://geminicli.com/docs/cli/skills/ (User skills: ~/.gemini/skills/)") },
    Agent {
        key: "copilot",
        name: "Copilot",
        launch: None,
        folder: folder(".copilot/skills", ".copilot", "https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills (personal skills: ~/.copilot/skills)"),
    },
    Agent {
        key: "amp",
        name: "Amp",
        launch: None,
        folder: folder(".config/agents/skills", ".config/amp", "https://ampcode.com/docs/customize/skills (`amp skill add --global`: ~/.config/agents/skills/; that Amp is installed is judged by ~/.config/amp, not documented)"),
    },
    Agent { key: "grok", name: "Grok", launch: None, folder: folder(".grok/skills", ".grok", "https://cursor.com/docs/skills (Grok Build, user: ~/.grok/skills/)") },
    Agent {
        key: "antigravity",
        name: "Antigravity",
        launch: None,
        folder: folder(".gemini/config/skills", ".gemini/config", "https://antigravity.google/docs/customization-discovery (Personal: ~/.gemini/config/, skills/<name>/SKILL.md)"),
    },
    Agent { key: "kimi", name: "Kimi", launch: None, folder: folder(".kimi-code/skills", ".kimi-code", "https://www.kimi.com/code/docs/en/kimi-code-cli/customization/skills (User level: ~/.kimi-code/skills/, moved by KIMI_CODE_HOME)") },
    Agent { key: "kiro", name: "Kiro", launch: None, folder: folder(".kiro/skills", ".kiro", "https://kiro.dev/docs/skills (Global: ~/.kiro/skills/)") },
    Agent { key: "hermes", name: "Hermes", launch: None, folder: folder(".hermes/skills", ".hermes", "https://hermes-agent.nousresearch.com/docs/user-guide/features/skills (~/.hermes/skills/)") },
    Agent { key: "qoder", name: "Qoder", launch: None, folder: folder(".qoder/skills", ".qoder", "https://docs.qoder.com/en/cli/Skills (user level: ~/.qoder/skills/)") },
    Agent { key: "crush", name: "Crush", launch: None, folder: folder(".config/crush/skills", ".config/crush", "https://next-docs.charm.land/crush/integrations/skills (global: ~/.config/crush/skills/)") },
];

/// Agents of `programs.json` that run from a command line and that rundr cannot yet verify a way to teach (nothing is written for them; `status` says so).
/// Cursor: its documentation names `~/.cursor/skills/` for the editor's agent only, not for `cursor-agent`.
pub const UNVERIFIED: &[(&str, &str)] = &[("cursor", "Cursor")];

pub fn find(key: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.key == key)
}

/// The name of an agent rundr knows it cannot teach.
pub fn unverified(key: &str) -> Option<&'static str> {
    UNVERIFIED.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// The sentence for an agent with no verified way.
pub fn cannot_teach(key: &str) -> String {
    format!("rundr does not know how to teach {key}")
}

/// What `launch_args` hands an agent about rundr: one text of about fifty words. `{exe}` is how to call this binary.
const LAUNCH_TEXT: &str = "This terminal runs in rundr. `{exe} skill list` names what rundr can teach you and `{exe} skill show <name>` prints one skill. \
Read `{exe} skill show board` before you take tasks from rundr's board or hand work to another agent.";

/// The text rundr appends to an agent's system prompt when it starts it.
pub fn launch_text(exe: &str) -> String {
    LAUNCH_TEXT.replace("{exe}", exe)
}

/// The arguments that append `launch_text(exe)` to the system prompt of the agent `key`; empty for an agent with no verified way.
pub fn launch_args(key: &str, exe: &str) -> Vec<String> {
    match find(key).and_then(|a| a.launch) {
        Some(l) => vec![l.flag.to_owned(), launch_text(exe)],
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_args_for_each_verified_agent() {
        let text = launch_text("rundr");
        assert_eq!(launch_args("claude", "rundr"), ["--append-system-prompt", text.as_str()]);
        assert_eq!(launch_args("pi", "rundr"), ["--append-system-prompt", text.as_str()]);
        for key in ["codex", "opencode", "cursor", "gemini", "nonesuch"] {
            assert!(launch_args(key, "rundr").is_empty(), "{key} has no verified launch way");
        }
        assert!(text.contains("rundr skill list") && text.contains("rundr skill show board"));
        let words = text.split_whitespace().count();
        assert!((40..=60).contains(&words), "{words} words");
        assert!(launch_args("claude", "/opt/my tools/rundr")[1].contains("/opt/my tools/rundr skill show"));
    }

    /// Every entry names its source, and every command-line agent of programs.json is taught or listed as not knowable.
    #[test]
    fn the_table_is_sourced_and_covers_the_programs() {
        for a in AGENTS {
            assert!(a.launch.is_some() || a.folder.is_some(), "{}: an entry with no way", a.key);
            assert!(a.launch.is_none_or(|l| !l.source.is_empty()), "{}: launch without a source", a.key);
            assert!(a.folder.is_none_or(|f| f.source.starts_with("https://")), "{}: folder without a source", a.key);
        }
        let programs: serde_json::Value = serde_json::from_str(include_str!("../../rundr-core/assets/programs.json")).unwrap();
        for (key, p) in programs["programs"].as_object().unwrap() {
            if key == "cursor" || p.get("run").is_none() || !["claude", "codex", "pi", "opencode", "cursor", "copilot", "amp", "grok", "antigravity", "kimi", "kiro", "hermes", "qoder", "crush", "gemini"].contains(&key.as_str()) {
                continue;
            }
            assert!(find(key).is_some() || unverified(key).is_some(), "{key} is neither taught nor listed");
        }
        for a in AGENTS {
            assert!(programs["programs"].get(a.key).is_some(), "{} is not a program key", a.key);
        }
    }
}
