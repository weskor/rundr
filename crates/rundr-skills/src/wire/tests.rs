use super::*;
use crate::launch::{self, Mode};

/// The binary of these tests: `/opt/a/rundr`, which is on `PATH`.
fn this() -> crate::exe::This {
    crate::exe::This::new("/opt/a/rundr".into(), |_| Some("/opt/a/rundr".into()), crate::exe::Build { version: "0.0.0".into(), time: 1 })
}

/// An installer is the real one over a folder of its own: what each ask does on disk, and that the file in rundr's own folder is what a later start goes by.
fn disk(home: &std::path::Path, ask: Ask, state: &std::path::Path) -> Outcome {
    let at = Where::new(home);
    let this = this();
    run(ask, &Job { fs: &RealFs, at: &at, skills: all(), this: Some(&this) }, &state.join(MARKER))
}

/// The settings that arrive one after the other, each with its job done before the next arrives: what the installer was asked for.
fn asked(settings: &[Mode]) -> Vec<&'static str> {
    let mut wire = Wire::default();
    let mut calls = Vec::new();
    for m in settings {
        let mut next = wire.setting(*m);
        while let Some(a) = next {
            calls.push(a.words());
            next = wire.done(Outcome::nothing(a));
        }
    }
    calls
}

#[test]
fn a_change_of_the_setting_asks_the_installer_for_what_the_table_says() {
    use Mode::*;
    assert_eq!(asked(&[Installed]), ["keep"], "the window starts with it on: look first");
    assert_eq!(asked(&[Off, Installed]), ["release", "install"]);
    assert_eq!(asked(&[Started, Installed]), ["release", "install"]);
    assert_eq!(asked(&[Installed, Started]), ["keep", "uninstall"]);
    assert_eq!(asked(&[Installed, Off]), ["keep", "uninstall"]);
    assert_eq!(asked(&[Installed, Installed]), ["keep"], "installed to installed asks for nothing");
    assert_eq!(asked(&[Installed, Off, Installed]), ["keep", "uninstall", "install"]);
    assert_eq!(asked(&[Started, Off, Started]), ["release"], "off and started write nothing and remove nothing");
    assert_eq!(asked(&[Off]), ["release"]);
}

/// Two changes while a job runs never run two jobs together: the newest one is looked at when the job is done.
#[test]
fn a_change_while_a_job_runs_waits_for_it_and_only_the_newest_counts() {
    let mut wire = Wire::default();
    assert_eq!(wire.setting(Mode::Installed), Some(Ask::Keep));
    assert_eq!(wire.busy(), Some("Looking at the skills folders…"));
    assert_eq!(wire.setting(Mode::Off), None);
    assert_eq!(wire.setting(Mode::Started), None);
    assert_eq!(wire.done(Outcome::nothing(Ask::Keep)), Some(Ask::Uninstall));
    assert_eq!(wire.busy(), Some("Removing…"));
    assert_eq!(wire.done(Outcome::nothing(Ask::Uninstall)), None);
    assert_eq!(wire.busy(), None);
    assert_eq!(wire.setting(Mode::Installed), Some(Ask::Install));
    assert_eq!(wire.busy(), Some("Writing…"));
    assert_eq!(wire.setting(Mode::Off), None);
    assert_eq!(wire.setting(Mode::Installed), None);
    assert_eq!(wire.done(Outcome::nothing(Ask::Install)), None);
}

#[test]
fn a_failure_is_kept_for_the_row_and_the_log_line_counts_what_was_done() {
    let mut wire = Wire::default();
    let out = Outcome { lines: vec![Line { verb: Verb::Failed, path: "~/.claude/skills/rundr-board".into(), why: "permission denied".into() }], ..Outcome::nothing(Ask::Install) };
    assert_eq!(out.log().as_deref(), Some("agent skills, install: wrote 0, removed 0, left alone 0, failed 1"));
    assert_eq!(out.failures(), ["~/.claude/skills/rundr-board: permission denied"]);
    assert_eq!(wire.setting(Mode::Installed), Some(Ask::Keep));
    wire.done(out);
    assert_eq!(wire.problems.len(), 1);
    // The next job that works clears it; a look that wrote nothing says nothing in the log.
    let next = wire.setting(Mode::Off);
    wire.done(Outcome::nothing(Ask::Uninstall));
    assert!(wire.problems.is_empty() && next == Some(Ask::Uninstall));
    assert_eq!(Outcome::nothing(Ask::Release).log(), None);
}

/// On a real folder: the start that reads first, and the file in rundr's own folder that makes a later start uninstall.
#[test]
fn a_start_reads_first_and_writes_only_when_a_found_folder_is_not_current() {
    let (home, state) = (rundr_testkit::tmp::Tmp::new("skills-wire-home"), rundr_testkit::tmp::Tmp::new("skills-wire-state"));
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    let skill = home.join(".agents/skills/rundr-board/SKILL.md");
    // Keep with nothing written: writes, and records that this machine was brought to `installed`.
    let out = disk(&home, Ask::Keep, &state);
    assert!(skill.is_file() && home.join(".claude/skills/rundr-board/SKILL.md").is_file() && state.join(MARKER).is_file());
    assert_eq!(out.lines.iter().filter(|l| l.verb == Verb::Wrote).count(), 4 * crate::all().len());
    // Keep with everything current: reads, writes nothing (the file is not even touched).
    let stamp = std::fs::metadata(&skill).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let out = disk(&home, Ask::Keep, &state);
    assert!(out.lines.is_empty(), "{:?}", out.lines);
    assert_eq!(std::fs::metadata(&skill).unwrap().modified().unwrap(), stamp);
    // A folder that a person changed is left, and is not a reason to write either.
    std::fs::write(&skill, "mine").unwrap();
    assert!(disk(&home, Ask::Keep, &state).lines.is_empty());
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), "mine");
    // The agent in a folder that is gone from the table's reach: current stays current; a missing one is written.
    std::fs::remove_dir_all(home.join(".claude/skills")).unwrap();
    let out = disk(&home, Ask::Keep, &state);
    assert_eq!(out.lines.iter().filter(|l| l.verb == Verb::Wrote).count(), 2 * crate::all().len());
    // The setting is not `installed` when the window starts and the file says it was: uninstall (what rundr wrote; the edited file stays), and the file goes.
    let out = disk(&home, Ask::Release, &state);
    assert!(!home.join(".claude/skills/rundr-board").exists() && skill.is_file());
    assert!(out.lines.iter().any(|l| l.verb == Verb::Left && l.why == "changed by hand"));
    assert!(!state.join(MARKER).exists());
    // And a start that is not `installed` with no file in rundr's folder only reads.
    std::fs::write(&skill, crate::install::installed_text(&crate::find("board").unwrap(), &this().quoted)).unwrap();
    let out = disk(&home, Ask::Release, &state);
    assert!(out.lines.is_empty() && skill.is_file());
    // Off from `installed` while the window runs is an uninstall too, and a failure keeps the file so the next start tries again.
    disk(&home, Ask::Install, &state);
    assert!(state.join(MARKER).is_file());
    disk(&home, Ask::Uninstall, &state);
    assert!(!state.join(MARKER).exists() && !skill.exists());
}

/// The launch text is told exactly as in `started` whatever the folders hold, and the row says what is still on disk when the setting is off.
#[test]
fn the_row_says_what_is_still_on_disk_and_launch_ignores_the_folders() {
    let (home, state) = (rundr_testkit::tmp::Tmp::new("skills-wire-row"), rundr_testkit::tmp::Tmp::new("skills-wire-row-state"));
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let mut wire = Wire { exe: Some("rundr".into()), ..Wire::default() };
    wire.done(disk(&home, Ask::Install, &state));
    let asked = vec!["claude".to_owned()];
    for mode in [Mode::Started, Mode::Installed] {
        assert_eq!(launch::argv(asked.clone(), &wire.facts(mode, true)).len(), 3, "{mode:?}: told at launch although its folder holds the skills");
    }
    let installed = words(wire.standing.as_deref(), Mode::Installed).join("\n");
    assert!(installed.contains("~/.claude/skills (Claude Code: current)") && installed.contains("Cursor"), "{installed}");
    let off = words(wire.standing.as_deref(), Mode::Off).join("\n");
    assert!(off.contains("Still on disk: ~/.claude/skills (Claude Code: current)"), "{off}");
    // A person's edit is listed too, and left alone.
    std::fs::write(home.join(".claude/skills/rundr-board/SKILL.md"), "mine").unwrap();
    wire.done(disk(&home, Ask::Uninstall, &state));
    assert!(words(wire.standing.as_deref(), Mode::Off).join("\n").contains("yours, left alone"));
    // Nothing on disk: nothing listed.
    std::fs::remove_dir_all(home.join(".claude/skills")).unwrap();
    wire.done(disk(&home, Ask::Uninstall, &state));
    assert!(!words(wire.standing.as_deref(), Mode::Off).join("\n").contains("Still on disk"));
}

/// Until a job has looked, the row says so: it never says that no agent was found for a look that did not happen (a start that decided nothing, a job that waited too long for the lock).
#[test]
fn the_row_says_not_looked_yet_until_a_job_has_looked() {
    let mut wire = Wire::default();
    for mode in [Mode::Off, Mode::Started, Mode::Installed] {
        let row = wire.lines(mode);
        assert!(row.contains("Not looked at the skills folders yet."), "{mode:?}: {row}");
        assert!(!row.contains("No agent that rundr writes") && !row.contains("Still on disk"), "{mode:?}: {row}");
    }
    // A job that did not look (the lock was not got in time) leaves it so; one that looked and found nothing says so.
    let ask = wire.setting(Mode::Installed).unwrap();
    wire.done(Outcome { problem: Some("another rundr is writing skills right now".into()), ..Outcome::nothing(ask) });
    assert!(wire.standing.is_none() && wire.lines(Mode::Installed).contains("Not looked"), "{}", wire.lines(Mode::Installed));
    let (home, state) = (rundr_testkit::tmp::Tmp::new("skills-wire-none"), rundr_testkit::tmp::Tmp::new("skills-wire-none-state"));
    wire.done(disk(&home, Ask::Keep, &state));
    let row = wire.lines(Mode::Installed);
    assert!(row.contains("No agent that rundr writes a skills folder for was found on this machine.") && !row.contains("Not looked"), "{row}");
}
