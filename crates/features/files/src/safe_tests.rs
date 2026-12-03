//! The Files pane never writes: its sources are read for anything that could (the rule is in `safe`).

/// What no source of the pane may contain: a call that opens a file for writing, makes, renames, removes or links one, changes its permissions, or runs git with a
/// command that could change a repository.
const WRITES: &[&str] = &[
    "File::create",
    "File::create_new",
    ".write(true)",
    ".append(true)",
    ".create(true)",
    ".create_new(true)",
    ".truncate(true)",
    "fs::write",
    "fs::copy",
    "fs::rename",
    "fs::remove_file",
    "fs::remove_dir",
    "fs::create_dir",
    "fs::hard_link",
    "fs::set_permissions",
    "fs::set_times",
    "fs::symlink",
    "write_all",
    "O_WRONLY",
    "O_RDWR",
    "O_CREAT",
    "O_TRUNC",
    "O_APPEND",
    "libc::unlink",
    "libc::rename",
    "libc::mkdir",
    "libc::write",
    "libc::chmod",
    "io::Write",
    "tempfile",
];

/// The only git commands the pane asks: the folder's ignored names, its status (through `rundr_explain::worktree`, which only reads) and the files git lists.
const GIT_READS: &[&str] = &["check-ignore", "ls-files"];

#[test]
fn the_pane_reaches_no_write_api() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "scenes.rs" || n.to_string_lossy().ends_with("_tests.rs")) {
            continue;
        }
        seen += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        // The code, not what a file's own unit tests make their folders with, and not its comments.
        let code = text.split("\n#[cfg(test)]").next().unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            for bad in WRITES {
                assert!(!line.contains(bad), "{}:{}: `{bad}` in `{line}`: the Files pane never writes", path.display(), n + 1);
            }
            // A git command is one of the reads, or comes from `worktree::status`.
            if line.contains("run_git(") || line.contains("Command::new(\"git\")") {
                assert!(GIT_READS.iter().any(|ok| code.contains(&format!("\"{ok}\""))), "{}:{}: git run without a read-only command: {line}", path.display(), n + 1);
            }
            assert!(!line.contains("Command::new(") || line.contains("\"git\""), "{}:{}: a program is started: {line}", path.display(), n + 1);
        }
    }
    assert!(seen >= 14, "the pane's sources were read: {seen}");
}
