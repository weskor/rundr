//! Who may merge on their own. A lead's terminal is an agent's, and an agent can write any file the person can, so a
//! setting in a file is not a grant: `rundr review merge` honours `merge_when_ready` only for a project, or for all of
//! them, that rundr's own dialogs have confirmed. The confirmation is `merge-grants.json` in `$RUNDR_HOME`, sealed with a
//! key kept beside it (`merge-grants.key`, readable by the person alone); only the app's dialogs write it.
//!
//! What this stops: a lead that writes `{"merge_when_ready": true}` into a settings file (its own folder, `projects.json`,
//! `settings.json`) gets nothing, and the app tells the person that a file asked for it. What it does not stop is an
//! agent that reads the key and seals a file itself: it runs as the person and can read what the person can. The app
//! watches for that too (it knows the grants it wrote and says when the file is not them), but it can only say so
//! after the fact. See the README.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const FILE: &str = "merge-grants.json";
const KEY: &str = "merge-grants.key";

/// The merging that is confirmed: for every project (`global`, `lead.merge_when_ready`), and for each project named.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    pub global: bool,
    /// Project ids (their common git directories).
    pub projects: BTreeSet<String>,
}

/// What is in the grants file, for whoever asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No file: nothing has ever been confirmed.
    Missing,
    /// A file that verifies: these are the grants.
    Sealed(Grants),
    /// A file that does not verify (no key, edited, not JSON): it grants nothing.
    Unsealed(String),
}

impl Status {
    /// What is granted: nothing unless the file verifies.
    pub fn grants(&self) -> Grants {
        match self {
            Status::Sealed(g) => g.clone(),
            Status::Missing | Status::Unsealed(_) => Grants::default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    global: bool,
    projects: Vec<String>,
    seal: String,
}

fn file(home: &Path) -> PathBuf {
    home.join(FILE)
}

fn key_file(home: &Path) -> PathBuf {
    home.join(KEY)
}

/// The text a seal is made over: unambiguous for any ids (each on a line of its own, sorted).
fn body(global: bool, projects: &BTreeSet<String>) -> String {
    let mut s = format!("global={}\n", u8::from(global));
    for p in projects {
        s.push_str(&p.replace('\n', " "));
        s.push('\n');
    }
    s
}

fn seal(key: &[u8; 32], global: bool, projects: &BTreeSet<String>) -> String {
    blake3::keyed_hash(key, body(global, projects).as_bytes()).to_hex().to_string()
}

fn read_key(home: &Path) -> Option<[u8; 32]> {
    let hex = std::fs::read_to_string(key_file(home)).ok()?;
    let bytes: Vec<u8> = (0..32).map(|i| u8::from_str_radix(hex.trim().get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<_>>()?;
    bytes.try_into().ok()
}

/// The key, made on first use with the owner's permissions only.
fn key_or_new(home: &Path) -> Result<[u8; 32], String> {
    if let Some(k) = read_key(home) {
        return Ok(k);
    }
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| format!("cannot make a key for the merge permissions: {e}"))?;
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(home).map_err(|e| format!("cannot create {}: {e}", home.display()))?;
    write_private(&key_file(home), &format!("{hex}\n"))?;
    Ok(key)
}

/// Writes through a rename; the file is private to the owner before anything is in it.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new();
    file.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let wrote = file.open(&tmp).and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
    wrote.map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What the grants file holds.
pub fn status(home: &Path) -> Status {
    let text = match std::fs::read_to_string(file(home)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Status::Missing,
        Err(e) => return Status::Unsealed(format!("{}: {e}", file(home).display())),
    };
    let Ok(stored) = serde_json::from_str::<Stored>(&text) else { return Status::Unsealed("it is not what rundr writes".to_owned()) };
    let Some(key) = read_key(home) else { return Status::Unsealed("its key is missing".to_owned()) };
    let projects: BTreeSet<String> = stored.projects.into_iter().collect();
    // A comparison that does not stop at the first difference: no reason to teach a prober anything.
    if blake3::Hash::from_hex(&stored.seal).is_ok_and(|h| h == blake3::keyed_hash(&key, body(stored.global, &projects).as_bytes())) {
        Status::Sealed(Grants { global: stored.global, projects })
    } else {
        Status::Unsealed("it was not written by rundr's own dialogs".to_owned())
    }
}

/// What is granted now.
pub fn load(home: &Path) -> Grants {
    status(home).grants()
}

/// Confirms exactly `grants` (rundr's dialogs only).
pub fn save(home: &Path, grants: &Grants) -> Result<(), String> {
    let key = key_or_new(home)?;
    let stored = Stored { global: grants.global, projects: grants.projects.iter().cloned().collect(), seal: seal(&key, grants.global, &grants.projects) };
    write_private(&file(home), &(serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())? + "\n"))
}

/// Confirms (or withdraws) merging for every project. Everything else that is confirmed stays.
pub fn set_global(home: &Path, allowed: bool) -> Result<(), String> {
    let mut g = load(home);
    g.global = allowed;
    save(home, &g)
}

/// Confirms (or withdraws) merging for one project.
pub fn set_project(home: &Path, project: &str, allowed: bool) -> Result<(), String> {
    let mut g = load(home);
    if allowed { g.projects.insert(project.to_owned()) } else { g.projects.remove(project) };
    save(home, &g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-grants-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn what_the_dialogs_confirm_is_granted_and_nothing_else_is() {
        let home = temp("roundtrip");
        assert_eq!(status(&home), Status::Missing);
        set_project(&home, "/a/shop/.git", true).unwrap();
        set_global(&home, true).unwrap();
        set_project(&home, "/b/api/.git", true).unwrap();
        set_project(&home, "/a/shop/.git", false).unwrap();
        let g = load(&home);
        assert!(g.global && g.projects.iter().collect::<Vec<_>>() == ["/b/api/.git"], "{g:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(key_file(&home)).unwrap().permissions().mode() & 0o077, 0, "the key is the owner's alone");
        }
    }

    #[test]
    fn a_grants_file_written_by_anyone_else_grants_nothing() {
        let home = temp("forged");
        set_project(&home, "/a/shop/.git", true).unwrap();
        let real = std::fs::read_to_string(file(&home)).unwrap();
        // Edited: another project added, the seal kept.
        let edited = real.replace("\"projects\": [", "\"projects\": [\n    \"/b/api/.git\",");
        std::fs::write(file(&home), &edited).unwrap();
        assert!(matches!(status(&home), Status::Unsealed(_)) && load(&home) == Grants::default(), "an edit breaks the seal");
        // Written whole by an agent that knows the format but not the key.
        std::fs::write(file(&home), r#"{"global": true, "projects": [], "seal": "00"}"#).unwrap();
        assert_eq!(load(&home), Grants::default());
        std::fs::write(file(&home), "{ not json").unwrap();
        assert!(matches!(status(&home), Status::Unsealed(_)));
        // The key gone (or replaced): what was sealed with the old one is not valid.
        std::fs::write(file(&home), &real).unwrap();
        assert_eq!(load(&home).projects.len(), 1);
        std::fs::remove_file(key_file(&home)).unwrap();
        assert!(matches!(status(&home), Status::Unsealed(_)));
    }
}
