//! The panel never writes a file and never starts a program: what it draws is an agent's text, and the only thing it sends out is the person's answer, as an engine command through the window.

/// What no source of the panel may contain: a call that opens a file for writing, makes, renames, removes or links one, changes its permissions, or starts a process.
const REACHES: &[&str] = &[
    "File::create",
    "File::create_new",
    ".write(true)",
    ".append(true)",
    ".create(true)",
    "fs::write",
    "fs::copy",
    "fs::rename",
    "fs::remove_file",
    "fs::remove_dir",
    "fs::create_dir",
    "fs::hard_link",
    "fs::set_permissions",
    "fs::symlink",
    "fs::read",
    "File::open",
    "write_all",
    "io::Write",
    "tempfile",
    "Command::new(",
    "process::Command",
    ".spawn(",
    "std::net",
    "UnixStream",
];

#[test]
fn the_panel_reaches_no_write_api_and_starts_no_process() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "safe_tests.rs" || n.to_string_lossy().ends_with("_tests.rs")) {
            continue;
        }
        seen += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        // The code, not what a file's own unit tests do, and not its comments.
        let code = text.split("\n#[cfg(test)]").next().unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            for bad in REACHES {
                assert!(!line.contains(bad), "{}:{}: `{bad}` in `{line}`: the panel reaches no file and no process", path.display(), n + 1);
            }
        }
    }
    assert!(seen >= 8, "the panel's sources were read: {seen}");
}
