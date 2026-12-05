use super::*;
use crate::install::RealFs;

fn run_args(args: &[&str]) -> (i32, String, String) {
    run_at(args, Some(PathBuf::from("/var/tmp/lane2-no-such-home")))
}

fn run_at(args: &[&str], home: Option<PathBuf>) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut Io { out: &mut out, err: &mut err, home, fs: &RealFs });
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
    for bad in [&["frobnicate"][..], &["show"], &["list", "--yaml"], &["install", "--agent"], &["install", "claude"], &["install", "--agent", "--json"]] {
        let (code, out, err) = run_args(bad);
        assert_eq!((code, out.as_str()), (2, ""), "{bad:?}");
        assert!(err.contains("usage:"), "{bad:?}: {err}");
    }
    let (code, _, err) = run_args(&["install", "--agent", "nonesuch"]);
    assert_eq!(code, 2, "{err}");
    let (_, json, _) = run_args(&["list", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(rows[0]["name"], "board");
    // No home folder: no guess where to write.
    assert_eq!(run_at(&["install"], None).0, 1);
    assert_eq!(parse(&["install".into(), "--agent".into(), "claude".into(), "--agent".into(), "pi".into()]), Ok(Verb::Install { agents: vec!["claude".into(), "pi".into()] }));
}
