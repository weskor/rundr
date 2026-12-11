use super::*;

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

fn facts(mode: Mode, local: bool, exe: Option<&str>) -> Facts<'_> {
    Facts { mode, local, exe }
}

fn text() -> String {
    agents::launch_text("rundr")
}

/// Every reason the decision adds nothing, and each agent it does teach at launch.
#[test]
fn it_adds_the_launch_arguments_after_the_program_or_nothing() {
    let t = text();
    let told = |rest: &[&str]| -> Vec<String> {
        let mut out = words(&["--append-system-prompt", &t]);
        out.extend(words(rest));
        out
    };
    let started = facts(Mode::Started, true, Some("rundr"));
    // Each verified agent, with and without arguments of its own.
    for key in ["claude", "pi"] {
        assert_eq!(argv(words(&[key]), &started), [words(&[key]), told(&[])].concat(), "{key}");
        assert_eq!(argv(words(&[key, "--model", "x"]), &started), [words(&[key]), told(&["--model", "x"])].concat(), "{key}");
    }
    assert_eq!(argv(words(&["/usr/local/bin/claude", "-p"]), &started), [words(&["/usr/local/bin/claude"]), told(&["-p"])].concat(), "a path to it is it");
    // `installed` tells at launch exactly as `started` does: told twice costs fifty words, told nothing is the harm.
    assert_eq!(argv(words(&["claude"]), &facts(Mode::Installed, true, Some("rundr"))), argv(words(&["claude"]), &started));
    // Nothing: the setting is off, the terminal is on another machine, or how to call this binary is not known (yet).
    assert_eq!(argv(words(&["claude", "-x"]), &facts(Mode::Off, true, Some("rundr"))), words(&["claude", "-x"]));
    assert_eq!(argv(words(&["claude"]), &facts(Mode::Started, false, Some("rundr"))), words(&["claude"]));
    assert_eq!(argv(words(&["claude"]), &facts(Mode::Started, true, None)), words(&["claude"]), "an agent started before the first look is done is told nothing");
    // Nothing: not an agent, or no verified launch way.
    for not in [&["vim"][..], &["codex"], &["opencode"], &["gemini"], &["cursor"], &["nonesuch"], &[]] {
        assert_eq!(argv(words(not), &started), words(not), "{not:?}");
    }
}

/// The program is the table's key exactly; anything else that merely resembles it, or runs it, gets nothing.
#[test]
fn only_a_program_that_is_exactly_an_agent_is_told() {
    let started = facts(Mode::Started, true, Some("rundr"));
    for not in [&["CLAUDE"][..], &["Claude.exe"], &["claude-code"], &["pi.sh"], &["node", "claude.js"], &["env", "claude"], &["bash", "-lc", "claude"], &["/opt/pi-tools/pi2"]] {
        assert_eq!(argv(words(not), &started), words(not), "{not:?}");
    }
}

/// A subcommand or a first message in the second place is not an option: nothing is put in front of it.
#[test]
fn a_subcommand_or_a_message_is_never_put_after_the_flag() {
    let started = facts(Mode::Started, true, Some("rundr"));
    for asked in [&["claude", "mcp", "list"][..], &["claude", "update"], &["claude", "doctor"], &["pi", "install", "npm:x"], &["pi", "update"], &["claude", "fix the build"]] {
        assert_eq!(argv(words(asked), &started), words(asked), "{asked:?}");
    }
    assert_eq!(argv(words(&["claude", "--model", "x", "mcp"]), &started).len(), 6, "an option first: the flag goes in");
}

/// The person's own system-prompt options win, each spelled either way: rundr adds nothing, never two.
#[test]
fn the_persons_own_system_prompt_wins() {
    let started = facts(Mode::Started, true, Some("rundr"));
    for own in ["--append-system-prompt", "--append-system-prompt-file", "--system-prompt", "--system-prompt-file"] {
        for asked in [words(&["claude", own, "mine"]), words(&["claude", &format!("{own}=mine"), "-p"]), words(&["claude", "-p", own, "mine"])] {
            assert_eq!(argv(asked.clone(), &started), asked, "{asked:?}");
        }
    }
    for own in ["--append-system-prompt", "--system-prompt"] {
        let asked = words(&["pi", own, "mine"]);
        assert_eq!(argv(asked.clone(), &started), asked);
    }
    // An option that only starts with the same letters is not one of them.
    assert_eq!(argv(words(&["claude", "--system-prompt-sections", "x"]), &started).len(), 5);
}

/// The path of this binary with a space is quoted in the text the agent reads, and the argument stays one word.
#[test]
fn the_text_names_how_this_binary_is_called() {
    let out = argv(words(&["pi"]), &facts(Mode::Started, true, Some("'/opt/my tools/rundr'")));
    assert_eq!(out.len(), 3);
    assert!(out[2].contains("'/opt/my tools/rundr' skill show board"));
    assert!(out[2].contains("'/opt/my tools/rundr' skill show show"));
    let words_in_text = text().split_whitespace().count();
    assert!((40..=60).contains(&words_in_text), "{words_in_text} words");
}

/// An agent told to run a path can run what a skill says: the note says to run it wherever a skill says `rundr`, only when `rundr` on PATH is not this binary, and a path with a backtick keeps its code span.
#[test]
fn the_note_says_to_run_the_path_wherever_a_skill_says_rundr_and_keeps_its_code_spans() {
    let plain = agents::launch_text("rundr");
    assert!(!plain.contains("Wherever a skill says"), "{plain}");
    let told = agents::launch_text("/opt/a/rundr");
    assert!(told.ends_with(" Wherever a skill says `rundr`, run `/opt/a/rundr` instead."), "{told}");
    assert!(told.contains("`/opt/a/rundr skill show board`"), "{told}");
    let odd = agents::launch_text("'/a`b/rundr'");
    assert!(odd.contains("`` '/a`b/rundr' skill show board ``") && odd.ends_with("run `` '/a`b/rundr' `` instead."), "{odd}");
}
