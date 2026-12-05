use super::*;
use crate::install::RealFs;

fn run_args(args: &[&str]) -> (i32, String, String) {
    run_at(args, Some(Where::new("/var/tmp/lane3-no-such-home")))
}

fn run_at(args: &[&str], at: Option<Where>) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut Io { out: &mut out, err: &mut err, at, fs: &RealFs, exe: None, build: 1, state: None });
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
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
