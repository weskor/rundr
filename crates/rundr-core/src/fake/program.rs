//! Which program the fake core may really start, and with what environment. The fake core runs programs for real (a stub agent proves the argv, folder and bytes typed), so what it will run is a
//! rule, not a lookup: **no test can start a real agent or forge tool through it**, by name or by path (`docs/architecture.md`, "Testing"; the tripwire of `scripts/tripwire.sh` is the net under it).
//!
//! A program runs when it is
//!
//! 1. a name found in a folder of [`Options::path`](super::Options::path), the test's own stubs (a stub may take any name, `claude` too: the test put it there);
//! 2. an absolute path inside such a folder, or inside a folder the test owns (the system's temp dir, which is where every test makes its folders), unless its name is on [`DENIED`];
//! 3. one of the harmless system programs in [`ALLOWED`], by name or by its path in a fixed system folder ([`SYSTEM_DIRS`]), found there and **never on the caller's `PATH`**.
//!
//! Anything else answers what a real core answers for a program it cannot find (`spawn_failed: <name>: not found`). The program's own `PATH` is the stubs' folders and the system folders only, so
//! a stub or a `sh -c <template command>` that names `claude` runs the stub or fails, never the real one; and what could make a stray tool act for the person ([`scrubbed`]) is not passed on.

use std::path::{Path, PathBuf};

/// The system programs a test starts by name, and the only ones: `sh` (a template's `sh -c`, a one-line fake agent; `/bin/sh` too, as `ensure.rs` names it) and `sleep` (a program that stays up: `fake_tests.rs`,
/// the engine measurement). A name is added here only when a test really starts it. `sh` starts others, but with the `PATH` of [`path_of`]: the system folders and the test's stubs.
pub const ALLOWED: &[&str] = &["sh", "sleep"];

/// Names that are never started unless a stub of that name is in a folder of the test's `Options::path`. Not a way to be safe by itself (anything not on [`ALLOWED`] is refused already):
/// it keeps a file of the test's own folder, a symlink or a later addition to the allowlist from naming one.
pub const DENIED: &[&str] = &["claude", "omp", "codex", "opencode", "gemini", "aider", "amp", "cursor-agent", "gh", "glab", "hc"];

/// Where the system programs are looked for: fixed, in this order.
pub const SYSTEM_DIRS: &[&str] = &["/usr/bin", "/bin"];

/// What may be searched. [`Search::of`] is the real one; a test of the rule passes folders of its own.
pub struct Search {
    /// The test's own stubs (`Options::path`).
    pub stubs: Vec<PathBuf>,
    /// Folders the test owns: a program in one may be started by its absolute path.
    pub owned: Vec<PathBuf>,
    /// Where the allowlisted programs are.
    pub system: Vec<PathBuf>,
}

impl Search {
    pub fn of(stubs: &[PathBuf]) -> Search {
        Search { stubs: stubs.to_vec(), owned: vec![std::env::temp_dir()], system: SYSTEM_DIRS.iter().map(PathBuf::from).collect() }
    }

    /// The program to run for `program` (the first word of an argv), or none: the core's "not found".
    pub fn resolve(&self, program: &str) -> Option<PathBuf> {
        if program.is_empty() {
            return None;
        }
        if !program.contains('/') {
            if let Some(stub) = self.stubs.iter().map(|dir| dir.join(program)).find(|p| p.is_file()) {
                return Some(stub);
            }
            return if ALLOWED.contains(&program) && !DENIED.contains(&program) { self.system.iter().map(|dir| dir.join(program)).find(|p| p.is_file()) } else { None };
        }
        let given = Path::new(program);
        if !given.is_absolute() {
            return None;
        }
        let real = given.canonicalize().ok().filter(|p| p.is_file())?;
        if self.stubs.iter().any(|dir| inside(&real, dir)) {
            return Some(real);
        }
        let (named, really) = (name(given), name(&real));
        if self.owned.iter().any(|dir| inside(&real, dir)) && ![named, really].iter().any(|n| DENIED.contains(n)) {
            return Some(real);
        }
        let in_system = given.parent().and_then(|dir| dir.canonicalize().ok()).is_some_and(|dir| self.system.iter().any(|s| s.canonicalize().is_ok_and(|s| s == dir)));
        if in_system && ALLOWED.contains(&named) && !DENIED.contains(&named) { Some(given.to_path_buf()) } else { None }
    }
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

fn inside(path: &Path, dir: &Path) -> bool {
    dir.canonicalize().is_ok_and(|dir| path.starts_with(dir))
}

/// The program's `PATH`: the test's stubs, then the system folders.
pub fn path_of(stubs: &[PathBuf]) -> Option<std::ffi::OsString> {
    std::env::join_paths(stubs.iter().cloned().chain(SYSTEM_DIRS.iter().map(PathBuf::from))).ok()
}

/// Whether an environment variable is one that could make a stray agent or forge tool act on the person's account or config: not passed to the programs the fake core starts (a test that wants
/// one says so in `Options::env`).
pub fn scrubbed(name: &str) -> bool {
    const PREFIXES: &[&str] = &["ANTHROPIC_", "CLAUDE", "OPENAI_", "GH_", "GITHUB_", "GITLAB_", "GLAB_", "OMP_", "CODEX_", "GEMINI_", "OPENCODE_", "HC_"];
    const NAMES: &[&str] = &["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"];
    PREFIXES.iter().any(|p| name.starts_with(p)) || NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use rundr_testkit::tmp::Tmp;

    use super::*;

    fn program(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("a program");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable");
        path
    }

    /// `outer` stands for the caller's `PATH`: a folder with a real-looking `claude`, `gh` and `sh`. The rule never looks there (it has no `PATH` input at all).
    struct Folders {
        outer: Tmp,
        stubs: Tmp,
        system: Tmp,
        owned: Tmp,
    }

    fn folders() -> Folders {
        let f = Folders { outer: Tmp::new("program-outer"), stubs: Tmp::new("program-stubs"), system: Tmp::new("program-system"), owned: Tmp::new("program-owned") };
        for name in ["claude", "omp", "gh", "sh", "hc"] {
            program(&f.outer, name);
        }
        for name in ["sh", "sleep", "claude", "true", "cat"] {
            program(&f.system, name);
        }
        f
    }

    fn search(f: &Folders) -> Search {
        Search { stubs: vec![f.stubs.to_path_buf()], owned: vec![f.owned.to_path_buf()], system: vec![f.system.to_path_buf()] }
    }

    #[test]
    fn a_real_looking_claude_elsewhere_is_never_found_and_the_stub_on_the_fake_path_is() {
        let f = folders();
        let s = search(&f);
        for name in ["claude", "omp", "gh", "hc", "glab", "codex"] {
            assert_eq!(s.resolve(name), None, "{name}: not on the stubs' path, so not found, whatever else is on the machine");
        }
        let stub = program(&f.stubs, "claude");
        assert_eq!(s.resolve("claude"), Some(stub.clone()), "the test's own stub, by name");
        assert_eq!(s.resolve(stub.to_str().unwrap()).map(|p| p.canonicalize().unwrap()), Some(stub.canonicalize().unwrap()), "and by its path");
    }

    #[test]
    fn the_allowlisted_system_program_is_the_one_in_the_system_folder_and_the_deny_list_wins_over_it() {
        let f = folders();
        let s = search(&f);
        assert_eq!(s.resolve("sh"), Some(f.system.join("sh")), "not the `sh` of the outer folder");
        assert_eq!(s.resolve("sleep"), Some(f.system.join("sleep")));
        assert_eq!(s.resolve("true"), None, "there, but not on the list: a program is added to it when a test starts it");
        assert_eq!(s.resolve("claude"), None, "a `claude` in the system folder is not allowlisted");
        assert_eq!(s.resolve(f.system.join("sh").to_str().unwrap()), Some(f.system.join("sh")), "an allowlisted program by its system path");
        assert_eq!(s.resolve(f.system.join("claude").to_str().unwrap()), None, "and only an allowlisted one");
        assert_eq!(s.resolve(f.outer.join("sh").to_str().unwrap()), None, "a `sh` by a path outside the system folder and the test's own");
    }

    #[test]
    fn a_program_in_a_folder_the_test_owns_runs_by_its_path_unless_it_is_named_like_an_agent() {
        let f = folders();
        let s = search(&f);
        let script = program(&f.owned, "agent.sh");
        assert_eq!(s.resolve(script.to_str().unwrap()).map(|p| p.canonicalize().unwrap()), Some(script.canonicalize().unwrap()));
        let claude = program(&f.owned, "claude");
        assert_eq!(s.resolve(claude.to_str().unwrap()), None, "a file called claude in the test's folder is not on its stub path");
        std::os::unix::fs::symlink(f.outer.join("omp"), f.owned.join("friendly")).expect("a link");
        assert_eq!(s.resolve(f.owned.join("friendly").to_str().unwrap()), None, "a link out of the test's folder is outside it");
        assert_eq!(s.resolve("./agent.sh"), None, "a relative path is the folder the core was started in, which the test does not own");
        assert_eq!(s.resolve(""), None);
    }

    #[test]
    fn a_templated_run_names_the_stub_or_nothing_never_the_real_agent() {
        // `sh -c 'claude …'` is resolved to the system `sh`; what `claude` is, is the shell's lookup in the program's own `PATH`.
        let f = folders();
        let stubs = vec![f.stubs.to_path_buf()];
        let path = path_of(&stubs).expect("a path");
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(dirs, [f.stubs.to_path_buf(), PathBuf::from("/usr/bin"), PathBuf::from("/bin")], "the stubs, then the system: the caller's PATH is nowhere in it");
        let status = |cmd: &str, with: &[PathBuf]| std::process::Command::new("/bin/sh").args(["-c", cmd]).env_clear().env("PATH", path_of(with).unwrap()).status().expect("sh").code();
        // With no stub, `claude` is not in /usr/bin or /bin on a machine that follows the rule: the shell says 127 (command not found).
        if !Path::new("/usr/bin/claude").exists() && !Path::new("/bin/claude").exists() {
            assert_eq!(status("claude --version", &[]), Some(127), "no stub: the shell does not find one");
        }
        let marker = f.stubs.join("ran");
        std::fs::write(f.stubs.join("claude"), format!("#!/bin/sh\necho stub > {}\n", marker.display())).expect("a stub");
        std::fs::set_permissions(f.stubs.join("claude"), std::fs::Permissions::from_mode(0o755)).expect("executable");
        assert_eq!(status("claude --version", &stubs), Some(0));
        assert_eq!(std::fs::read_to_string(&marker).expect("the stub ran").trim(), "stub");
    }

    #[test]
    fn what_could_make_a_stray_tool_act_for_the_person_is_not_passed_on() {
        for name in ["ANTHROPIC_API_KEY", "CLAUDE_CONFIG_DIR", "CLAUDECODE", "OPENAI_API_KEY", "GH_TOKEN", "GITHUB_TOKEN", "GITLAB_TOKEN", "GLAB_CONFIG_DIR", "OMP_CODING_AGENT_DIR", "HC_SESSION", "XDG_CONFIG_HOME"] {
            assert!(scrubbed(name), "{name}");
        }
        for name in ["PATH", "HOME", "TMPDIR", "FAKE_AGENT_LOG", "RUNDR_HOME", "LANG"] {
            assert!(!scrubbed(name), "{name}");
        }
    }
}
