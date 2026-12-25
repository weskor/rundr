//! The person's own instructions for a walkthrough: a text that shapes emphasis and ordering ("start with the behaviour changes", "put the tests in
//! the rest", "keep each narration short") and never the walkthrough's layout or which files it covers. They come from the person, never from the
//! reviewed repository, whose content is untrusted and stays in the prompt's DATA block.
//!
//! - **Where they live.** Global: `settings.json`'s `explain_instructions` ([`global_from_settings`]). Per repository: rundr's own state,
//!   `<explain home>/instructions/<repoKey>.md` ([`repo_file`]). Or a file the person names on the command line (`--instructions-file`), which must not
//!   be inside the repository being reviewed ([`read_file`]).
//! - **Which applies.** The file, else the repository's, else the global text, else none ([`choose`]); the first one that has any text.
//! - **What is kept.** [`sanitize`]: no control or invisible formatting characters, at most [`MAX_CHARS`] characters. The walkthrough records only
//!   where they came from and the SHA-256 of the text ([`crate::model::InstructionsMeta`]), never the text.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use rundr_git::git::{RunOptions, run_git};
use crate::model::{InstructionsMeta, InstructionsScope};
use rundr_git::paths::is_repo_key;
use crate::store::write_atomic;

/// The most characters of instructions a run is given.
pub const MAX_CHARS: usize = 2_000;

/// The most bytes read from a file before it is judged: a longer file is refused, not read whole.
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// Characters that are not control characters of the C0 and C1 sets but are as invisible: zero-width spaces and joiners, direction marks and
/// overrides, the byte order mark.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// `raw` with its line ends unified to `\n`, tabs made spaces, every other control character and invisible formatting character gone and the ends trimmed.
fn clean(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let kept: String = unified
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() || is_invisible(c) => None,
            c => Some(c),
        })
        .collect();
    kept.trim().to_owned()
}

/// `raw` as it is given to a run: cleaned (line ends `\n`, a tab a space, no other control or invisible formatting character, the ends trimmed) and cut at
/// [`MAX_CHARS`] characters.
pub fn sanitize(raw: &str) -> String {
    clean(raw).chars().take(MAX_CHARS).collect::<String>().trim_end().to_owned()
}

/// Lower-case hex of the SHA-256 of `text`.
pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Instructions that apply to a run: their sanitised text and where they came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instructions {
    pub text: String,
    pub scope: InstructionsScope,
}

impl Instructions {
    /// `raw`, sanitised; `None` when nothing is left of it.
    pub fn new(raw: &str, scope: InstructionsScope) -> Option<Instructions> {
        let text = sanitize(raw);
        (!text.is_empty()).then_some(Instructions { text, scope })
    }

    /// The SHA-256 of the text.
    pub fn sha256(&self) -> String {
        sha256_hex(&self.text)
    }

    /// What the walkthrough file records of them.
    pub fn meta(&self) -> InstructionsMeta {
        InstructionsMeta { scope: self.scope, sha256: self.sha256() }
    }
}

/// The instructions that apply: `file` (a file named on the command line), else `repo` (the repository's own), else `global`, the first that has any
/// text left after [`sanitize`]. `None` when none does.
pub fn choose(file: Option<&str>, repo: Option<&str>, global: Option<&str>) -> Option<Instructions> {
    file.and_then(|t| Instructions::new(t, InstructionsScope::File))
        .or_else(|| repo.and_then(|t| Instructions::new(t, InstructionsScope::Repo)))
        .or_else(|| global.and_then(|t| Instructions::new(t, InstructionsScope::Global)))
}

/// Where the repository's own instructions are kept: `<explain home>/instructions/<repoKey>.md`, in rundr's state and never in the repository. `None`
/// for a key that is not safe as a file name.
pub fn repo_file(explain_home: &Path, repo_key: &str) -> Option<PathBuf> {
    is_repo_key(repo_key).then(|| explain_home.join("instructions").join(format!("{repo_key}.md")))
}

/// The repository's own instructions, as the file has them (not sanitised: [`choose`] does that); `None` where there are none or the file cannot be read.
pub fn read_repo(explain_home: &Path, repo_key: &str) -> Option<String> {
    let mut text = String::new();
    fs::File::open(repo_file(explain_home, repo_key)?).ok()?.take(MAX_FILE_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Saves the repository's own instructions, sanitised; a text with nothing left removes the file, so the global text applies again.
pub fn write_repo(explain_home: &Path, repo_key: &str, raw: &str) -> io::Result<()> {
    let path = repo_file(explain_home, repo_key).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the repository key cannot be a file name"))?;
    let text = sanitize(raw);
    if text.is_empty() {
        return match fs::remove_file(&path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    write_atomic(&path, text.as_bytes())
}

/// `explain_instructions` of the `settings.json` in `rundr_home` (not sanitised); `None` where the file or the key is not there or is not text.
pub fn global_from_settings(rundr_home: &Path) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(&fs::read(rundr_home.join("settings.json")).ok()?).ok()?;
    value.get("explain_instructions")?.as_str().map(str::to_owned)
}

/// The instructions a run for the repository `repo_key` would apply with no file named: its own, else the global `global`. What the app compares a
/// walkthrough's recorded hash with.
pub fn applying(explain_home: &Path, repo_key: &str, global: Option<&str>) -> Option<Instructions> {
    choose(None, read_repo(explain_home, repo_key).as_deref(), global)
}

fn same_repository(file_dir: &Path, repo_root: &Path) -> bool {
    let common = |dir: &Path| run_git(&["rev-parse", "--path-format=absolute", "--git-common-dir"], RunOptions::new(dir)).ok().map(|out| out.text().trim().to_owned()).filter(|s| !s.is_empty());
    match (common(file_dir), common(repo_root)) {
        (Some(a), Some(b)) => fs::canonicalize(&a).ok().zip(fs::canonicalize(&b).ok()).is_some_and(|(a, b)| a == b),
        _ => false,
    }
}

/// Reads the instructions file the person named (`--instructions-file`). A file inside the repository being reviewed is refused, as is one in another
/// checkout of that repository: repository content is untrusted, and the person's instructions are not read from it. A file over [`MAX_CHARS`]
/// characters, one that is not text and one that cannot be read are refused with the reason; the text is returned as the file has it.
pub fn read_file(path: &Path, repo_root: &Path) -> Result<String, String> {
    let shown = path.display();
    let real = fs::canonicalize(path).map_err(|err| format!("Cannot read the instructions file {shown}: {err}."))?;
    let root = fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    if real.starts_with(&root) || real.parent().is_some_and(|dir| same_repository(dir, &root)) {
        return Err(format!("The instructions file {shown} is inside the repository being reviewed. Repository content is not trusted, so instructions are never read from it: keep the file outside the repository."));
    }
    let mut text = String::new();
    let file = fs::File::open(&real).map_err(|err| format!("Cannot read the instructions file {shown}: {err}."))?;
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text).map_err(|_| format!("The instructions file {shown} is not UTF-8 text."))?;
    if text.len() as u64 > MAX_FILE_BYTES || clean(&text).chars().count() > MAX_CHARS {
        return Err(format!("The instructions file {shown} is longer than {MAX_CHARS} characters."));
    }
    Ok(text)
}
