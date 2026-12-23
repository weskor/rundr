//! The window's command line: a word or an option nobody reads is refused, never ignored. `rundr --scenes`, a slip for `--scene`, once started the real app (a window on the
//! desktop, the core, an engine) where a scene was meant; an ignored option is how a headless run becomes a real one.

/// The options rundr reads itself, beside Rune's tooling flags (`rune::tooling::flags`): the lists (`main`), a story (`stories`), the poses ([`crate::poses`]) and a developer
/// build's measuring runs (`rundr-perf`). `--all` is `--list-area`'s value. An option added to any of those is added here, or the binary refuses it.
pub const OWN: &[&str] = &[
    "--list-stories", "--list-areas", "--list-area", "--all", "--story",
    "--pose", "--pose-after", "--pose-bare", "--pose-blur", "--pose-nofocus", "--pose-probe", "--pose-tabs",
    "--print-workload", "--measure", "--measure-out", "--measure-startup", "--per-frame", "--connect-delay",
];

/// Why the window does not start with `argv` (the arguments after the binary's name, once `--version` and the command lines `explain`, `automations`, `show`, `skill` have left): its first
/// word is not an option, so it was meant as a command and is none; or an option is neither rundr's ([`OWN`]) nor one of Rune's (`rune`, the names with their `--`).
/// `--name=value` is asked as `--name`; a single dash (`-h`, a negative number) and the values of options are not looked at.
pub fn refusal<'a>(argv: &[String], rune: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let first = argv.first()?;
    if !first.starts_with('-') {
        return Some(format!("rundr: no command is called {first:?} (explain, automations, automation, show, skill); nothing was started"));
    }
    let rune: Vec<&str> = rune.into_iter().collect();
    let known = |name: &str| OWN.contains(&name) || rune.contains(&name);
    let stray = argv.iter().filter(|a| a.starts_with("--")).map(|a| a.split('=').next().unwrap_or(a)).find(|name| !known(name))?;
    Some(format!("rundr: no option is called {stray}; nothing was started (a scene is `--scene NAME` with `--snap FILE` or `--tree FILE`; `--help` lists Rune's options)"))
}

/// The width of the window this run draws (`--size`), for a scene that places something by it.
pub fn window_width() -> f32 {
    std::env::args().skip_while(|a| a != "--size").nth(1).and_then(|v| v.split('x').next().and_then(|w| w.parse::<f32>().ok())).unwrap_or(1280.0)
}

/// The arguments of a headless picture of a scene (`--scene`, once a story or a pose is rewritten into one; with `--snap` or `--tree`, and no `--at`, `--script`, `--measure`, `--measure-startup`, `--print-workload` or `--frames`): the run's own plus `--settle`. A window lays its
/// cards out and then draws what the width they got asks for (the Changes bar's plan is made from its card's width, which a layout callback delivers). A frame drawn before that is the window's first, where
/// no card has a width yet, every control of the bar is in its richest form and the narrow bars overlap; `--settle` runs the zero-time passes that deliver the widths before the picture is taken, so a bare
/// `--scene NAME --tree out.json` shows what the window shows (a run with `--at` or `--script`, which is what the poses, `look.sh` and the census make, already did). `rewritten` is what `stories::rewrite` made of `argv`, if anything.
pub fn settled(argv: &[String], rewritten: Option<Vec<String>>) -> Option<Vec<String>> {
    let run = rewritten.as_deref().unwrap_or(argv);
    let has = |name: &str| run.iter().any(|a| a.split('=').next() == Some(name));
    // A measuring run (`--measure`, whose `--scene` and `--snap` are rune's own; `--measure-startup`; `--print-workload`) and a run of several frames (`--frames`, `--fps`) is not a picture: it is left as it is.
    let other = ["--settle", "--at", "--script", "--measure", "--measure-startup", "--print-workload", "--frames", "--fps"];
    if !has("--scene") || !(has("--snap") || has("--tree")) || other.iter().any(|name| has(name)) {
        return rewritten;
    }
    let mut run = run.to_vec();
    run.push("--settle".to_owned());
    Some(run)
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
        for line in ["--scenes", "--list", "--scene split --snapp out.png", "--scene split --version", "serve", "automatoin serve", "--scene split --tree=out.json --verbose"] {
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

#[cfg(test)]
mod settled_tests {
    use super::settled;

    fn argv(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// A picture is taken after the cards have their widths; nothing else is touched: no run that is not a picture of a scene gets an option, and a run that has it keeps one.
    #[test]
    fn only_a_picture_of_a_scene_is_settled_and_only_once() {
        let scene = argv("--scene change-side --size 1280x800 --tree out.json");
        assert_eq!(settled(&scene, None), Some(argv("--scene change-side --size 1280x800 --tree out.json --settle")));
        let story = argv("--story change-bar-review --snap out.png");
        let rewritten = argv("--scene story --snap out.png");
        assert_eq!(settled(&story, Some(rewritten)), Some(argv("--scene story --snap out.png --settle")));
        assert_eq!(settled(&argv("--scene change-side --tree=out.json"), None), Some(argv("--scene change-side --tree=out.json --settle")));
        for line in ["", "--scene change-side", "--list-areas", "--scene change-side --tree out.json --settle", "--scene change-side --at 2 --tree out.json", "--scene split --script e.json --snap out.png", "--scene perf-grid --measure --snap out.png", "--scene perf-grid --measure --per-frame --measure-out out.json --tree out.json", "--measure-startup --scene split --snap out.png", "--scene perf-grid --print-workload --tree out.json", "--scene split --frames 30 --fps 60 --snap out.png"] {
            assert_eq!(settled(&argv(line), None), None, "{line:?} is left as it is");
        }
    }
}
