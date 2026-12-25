//! What the repository's `.gitattributes` say of its files.

use std::collections::BTreeSet;
use std::path::Path;

use crate::git::{RunOptions, run_git};

/// The paths of `paths` that git marks `linguist-generated` (`git check-attr`, which reads the attribute files and writes nothing); none when git
/// cannot say. The working tree's `.gitattributes` files are the ones consulted, for a commit's files too.
pub fn generated(repo: &Path, paths: &[&str]) -> BTreeSet<String> {
    if paths.is_empty() {
        return BTreeSet::new();
    }
    let mut input = Vec::new();
    for p in paths.iter().filter(|p| !p.contains('\0')) {
        input.extend_from_slice(p.as_bytes());
        input.push(0);
    }
    let Ok(out) = run_git(&["check-attr", "-z", "--stdin", "linguist-generated"], RunOptions::new(repo).input(input)) else { return BTreeSet::new() };
    // `<path> NUL <attribute> NUL <value> NUL` per path; the value is `set` or `true` for a file that is generated.
    let fields: Vec<&[u8]> = out.stdout.split(|b| *b == 0).collect();
    fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|c| matches!(c[2], b"set" | b"true"))
        .map(|c| String::from_utf8_lossy(c[0]).into_owned())
        .collect()
}
