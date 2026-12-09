//! A picture pasted for a program: a program is typed at, and a picture is not text, so it is kept as a file and the file's path is what is pasted (as the path of a file dropped on the
//! terminal is). This is the file's part, for a worker: the folder is the person's alone, and a picture is removed a day after it was pasted, when the next one is.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a pasted picture's file is kept: long enough for the program it was pasted to, which reads it when the path arrives or when the prompt is sent.
pub const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

const PREFIX: &str = "rundr-paste-";
const SUFFIX: &str = ".png";

/// Writes `png` to a file of its own in `dir` (made for the person alone when it is not there) and removes the pictures there that were pasted more than [`KEPT`] before `now`; no other file of the
/// folder is touched. The file's path. It reads and writes the disk: a worker calls it, never the window's thread.
pub fn keep(dir: &Path, png: &[u8], now: SystemTime) -> std::io::Result<PathBuf> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(dir)?;
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(SUFFIX));
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT));
        if ours && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let stamp = now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("{PREFIX}{stamp}{SUFFIX}"));
    std::fs::write(&path, png)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pasted picture is the person's: its folder is theirs alone, the file holds exactly the picture, and only old pictures of ours are removed, never another file in the folder.
    #[test]
    fn a_picture_is_kept_whole_in_a_private_folder_and_only_old_pictures_of_ours_go() {
        let tmp = tempfile::Builder::new().prefix("rundr-pasted-").tempdir().unwrap();
        let dir = tmp.path().join("pasted");
        let start = SystemTime::now();
        let first = keep(&dir, b"\x89PNG one", start).expect("written");
        assert_eq!(std::fs::read(&first).expect("read"), b"\x89PNG one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).expect("the folder").permissions().mode() & 0o777, 0o700, "nobody else reads the person's pictures");
        }
        let other = dir.join("notes.txt");
        std::fs::write(&other, "mine").expect("written");
        // A paste within the day keeps the first; one after it removes both and nothing else.
        let second = keep(&dir, b"\x89PNG two", start + Duration::from_secs(60)).expect("written");
        assert!(first.exists() && second.exists() && first != second);
        let third = keep(&dir, b"\x89PNG three", SystemTime::now() + KEPT + Duration::from_secs(120)).expect("written");
        assert!(!first.exists() && !second.exists(), "the pictures of more than a day ago are gone");
        assert!(third.exists() && other.exists(), "the new one and the file that is not ours stay");
    }
}
