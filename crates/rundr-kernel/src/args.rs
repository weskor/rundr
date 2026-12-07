//! The window's command line: a word or an option nobody reads is refused, never ignored. `rundr --scenes`, a slip for `--scene`, once started the real app (a window on the
//! desktop, the core, an engine) where a scene was meant; an ignored option is how a headless run becomes a real one.

/// The options rundr reads itself, beside Rune's tooling flags (`rune::tooling::flags`): the lists (`main`), a story (`stories`), the poses ([`crate::poses`]) and a developer
/// build's measuring runs (`rundr-perf`). `--all` is `--list-area`'s value. An option added to any of those is added here, or the binary refuses it.
pub const OWN: &[&str] = &[
    "--list-stories", "--list-areas", "--list-area", "--all", "--story",
    "--pose", "--pose-after", "--pose-bare", "--pose-blur", "--pose-nofocus", "--pose-probe", "--pose-tabs",
    "--print-workload", "--measure", "--measure-out", "--measure-startup", "--per-frame", "--connect-delay",
];

/// Why the window does not start with `argv` (the arguments after the binary's name, once the command lines `explain`, `automations`, `board`, `skill` have left): its first
/// word is not an option, so it was meant as a command and is none; or an option is neither rundr's ([`OWN`]) nor one of Rune's (`rune`, the names with their `--`).
/// `--name=value` is asked as `--name`; a single dash (`-h`, a negative number) and the values of options are not looked at.
pub fn refusal<'a>(argv: &[String], rune: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let first = argv.first()?;
    if !first.starts_with('-') {
        return Some(format!("rundr: no command is called {first:?} (explain, automations, automation, board, skill); nothing was started"));
    }
    let rune: Vec<&str> = rune.into_iter().collect();
    let known = |name: &str| OWN.contains(&name) || rune.contains(&name);
    let stray = argv.iter().filter(|a| a.starts_with("--")).map(|a| a.split('=').next().unwrap_or(a)).find(|name| !known(name))?;
    Some(format!("rundr: no option is called {stray}; nothing was started (a scene is `--scene NAME` with `--snap FILE` or `--tree FILE`; `--help` lists Rune's options)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNE: &[&str] = &["--scene", "--snap", "--tree", "--size", "--theme", "--script", "--at", "--help"];

    fn asked(line: &str) -> Option<String> {
        let argv: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        refusal(&argv, RUNE.iter().copied())
    }

    /// The start that must never happen by a slip: every line that names something nobody reads is refused, and every line a script of the repository uses starts.
    #[test]
    fn a_word_or_an_option_nobody_reads_starts_nothing() {
        for line in ["--scenes", "--list", "--scene split --snapp out.png", "--version", "serve", "automatoin serve", "--scene split --tree=out.json --verbose"] {
            assert!(asked(line).is_some(), "{line:?} must be refused");
        }
        for line in [
            "",
            "--scene split --theme light --size 1280x800 --snap out.png",
            "--pose split@header-hover --pose-probe --theme dark --size 1280x800 --tree out.json",
            "--story odometer --snap out.png",
            "--list-area --all",
            "--scene split --size=1280x800 --tree=out.json",
            "--scene perf-grid --script e.json --at -1 --tree out.json",
            "--measure-startup --connect-delay 30 --measure-out out.json",
            "-h",
        ] {
            assert_eq!(asked(line), None, "{line:?} must start");
        }
    }

    /// The refusal names what was wrong, so the slip is seen at once.
    #[test]
    fn the_refusal_names_the_word() {
        assert!(asked("--scenes").is_some_and(|why| why.contains("--scenes") && why.contains("nothing was started")));
        assert!(asked("serve").is_some_and(|why| why.contains("\"serve\"")));
    }
}
