use super::*;
use crate::exe::Build;
use crate::install::RealFs;

fn run_args(args: &[&str]) -> (i32, String, String) {
    run_at(args, Some(Where::new("/var/tmp/lane3-no-such-home")))
}

fn run_at(args: &[&str], at: Option<Where>) -> (i32, String, String) {
    run_as(args, at, None, None)
}

/// `rundr skill <args>` as the binary `this` (none: not known) with the setting `setting`.
fn run_as(args: &[&str], at: Option<Where>, this: Option<&This>, setting: Option<Mode>) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut Io { out: &mut out, err: &mut err, at, fs: &RealFs, this, lock: None, setting });
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

fn binary(on_path: bool) -> This {
    This::new("/opt/a/rundr".into(), |_| on_path.then(|| "/opt/a/rundr".into()), Build { version: "0.0.0".into(), time: 1 })
}

/// What `show` prints for an agent that was told to run `<exe>` wherever a skill says `rundr`: the same one line an installed copy has, and exactly the embedded text when `rundr` on PATH is this binary.
#[test]
fn show_names_the_path_only_when_rundr_on_path_is_another_binary() {
    let skill = find("board").unwrap();
    let (code, out, _) = run_as(&["show", "board"], None, Some(&binary(true)), None);
    assert_eq!((code, out.as_str()), (0, skill.text));
    let (code, out, _) = run_as(&["show", "board"], None, Some(&binary(false)), None);
    assert_eq!(code, 0);
    let line = "`rundr` here is `/opt/a/rundr`: run it wherever the commands below say `rundr`.\n";
    assert_eq!(out.replacen(line, "", 1), skill.text);
    assert!(out.contains(line));
    assert!(crate::install::installed_text(&skill, &binary(false).quoted).contains(line), "the line of an installed copy");
}

/// A person's `uninstall` while the setting is `installed` is undone at the window's next start: the command says so on stderr and how to stop that; with any other setting it says nothing.
#[test]
fn uninstall_says_when_the_window_will_write_the_skills_again() {
    let home = tempfile::tempdir().unwrap();
    let at = || Some(Where::new(home.path()));
    let (code, _, err) = run_as(&["uninstall"], at(), Some(&binary(false)), Some(Mode::Installed));
    assert_eq!(code, 0);
    assert!(err.contains("agent_skills") && err.contains("installed") && err.contains("next start") && err.contains("Settings"), "{err}");
    for quiet in [Some(Mode::Started), Some(Mode::Off), None] {
        assert_eq!(run_as(&["uninstall"], at(), Some(&binary(false)), quiet).2, "", "{quiet:?}");
    }
    assert_eq!(run_as(&["install"], at(), Some(&binary(false)), Some(Mode::Installed)).2, "");
}

/// Nothing is written when it is not known which binary this is: the copy would not say how to run it.
#[test]
fn install_without_a_known_binary_writes_nothing() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let (code, _, err) = run_as(&["install"], Some(Where::new(home.path())), None, None);
    assert_eq!(code, 1);
    assert!(err.contains("cannot tell where this binary is"), "{err}");
    assert!(!home.path().join(".claude/skills").exists());
}

/// An agent reads what `show` prints: it must be the embedded file, byte for byte.
#[test]
fn show_prints_the_embedded_text_byte_for_byte() {
    for skill in all() {
        let (code, out, _) = run_args(&["show", skill.name]);
        assert_eq!((code, out.as_bytes()), (0, skill.text.as_bytes()));
    }
    let (code, out, err) = run_args(&["show", "nonesuch"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("board"), "the names are listed: {err}");
}

#[test]
fn grammar_and_exit_codes() {
    for help in [&[][..], &["help"], &["--help"], &["-h"]] {
        let (code, out, _) = run_args(help);
        assert_eq!((code, out.as_str()), (0, HELP));
    }
    // `install` and `uninstall` have no agent to choose: one switch.
    for bad in [&["frobnicate"][..], &["show"], &["list", "--yaml"], &["install", "--agent", "claude"], &["uninstall", "claude"], &["status", "x"]] {
        let (code, out, err) = run_args(bad);
        assert_eq!((code, out.as_str()), (2, ""), "{bad:?}");
        assert!(err.contains("usage:"), "{bad:?}: {err}");
    }
    let (_, json, _) = run_args(&["list", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(rows[0]["name"], "board");
    assert_eq!(rows[1]["name"], "show");
    assert_eq!(rows.as_array().unwrap().len(), 2);
    // No home folder: no guess where to write.
    for verb in ["install", "uninstall", "status"] {
        assert_eq!(run_at(&[verb], None).0, 1, "{verb}");
    }
}

/// `status` speaks of folders and who reads them, and says when a marker is rundr's judgement and when a variable keeps an agent from reading a folder.
#[test]
fn status_lists_the_folders_with_their_readers() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".codex")).unwrap();
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let at = Where::new(home.path()).with("CLAUDE_CONFIG_DIR", "/x/claude");
    let (code, out, _) = run_at(&["status"], Some(at));
    assert_eq!(code, 0);
    for want in ["~/.agents/skills\n  read by  Codex", "read by  Pi", "written for  Codex (found on this machine)", "~/.claude/skills\n  read by  Claude Code", "read by  OpenCode (not written for it)", "not read while CLAUDE_CONFIG_DIR is set", "~/.hermes/skills\n", "none of its agents is on this machine", "rundr's judgement: the documentation names no marker", "cursor  Cursor"] {
        assert!(out.contains(want), "{want}: {out}");
    }
    assert!(!out.contains("~/.pi/agent/skills"), "an earlier rundr's folder is shown only when it holds something: {out}");
}
