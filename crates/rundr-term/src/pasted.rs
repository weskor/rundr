//! A picture pasted for a program: a program is typed at, and a picture is not text, so it is kept as a file and the file's path is what is pasted (as the path of a file dropped on the
//! terminal is). This is the file's part, for a worker: the folder and the files are the person's alone, the same picture pasted again is the file that is there, and the folder holds the
//! pictures of the last day, [`MOST`] at the most (the rest goes when the next one is pasted).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a pasted picture's file is kept: long enough for the program it was pasted to, which reads it when the path arrives or when the prompt is sent.
pub const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
/// How many pictures the folder holds: a picture may be 32 MiB (the clipboard's cap), and nothing but the next paste clears the folder.
pub const MOST: usize = 20;

const PREFIX: &str = "rundr-paste-";
const SUFFIX: &str = ".png";

/// Keeps `png` as a file of its own in `dir` and gives its path. The folder is made for the person alone (0700, and made so when it was there with other rights; a link to another folder is
/// refused), the file is theirs alone (0600). The same picture as the newest one there is that file, not a second one. Pictures pasted more than [`KEPT`] before `now` are removed, and the
/// oldest beyond [`MOST`]; no other file of the folder is touched. A write that fails leaves no part behind. It reads and writes the disk: a worker calls it, never the window's thread.
pub fn keep(dir: &Path, png: &[u8], now: SystemTime) -> std::io::Result<PathBuf> {
    private_folder(dir)?;
    // Ours, the oldest first. A directory entry's own facts do not follow a link: a link named like a picture is not a picture.
    let mut ours: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(SUFFIX)))
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).and_then(|m| Some((m.modified().ok()?, e.path()))))
        .collect();
    ours.sort();
    if let Some((_, newest)) = ours.last()
        && std::fs::metadata(newest).is_ok_and(|m| m.len() == png.len() as u64)
        && std::fs::read(newest).is_ok_and(|was| was == png)
    {
        return Ok(newest.clone());
    }
    let over = (ours.len() + 1).saturating_sub(MOST);
    for (n, (at, path)) in ours.iter().enumerate() {
        if n < over || now.duration_since(*at).is_ok_and(|age| age > KEPT) {
            let _ = std::fs::remove_file(path);
        }
    }
    let stamp = now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("{PREFIX}{stamp}{SUFFIX}"));
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(&path)?;
    if let Err(e) = file.write_all(png) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

/// The folder, there and the person's alone: made 0700, set to it when it was there with other rights, refused when it is not a folder of its own (a link would send the pictures elsewhere).
fn private_folder(dir: &Path) -> std::io::Result<()> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(dir)?;
    let facts = std::fs::symlink_metadata(dir)?;
    if !facts.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "the folder for pasted pictures is a link or a file, not a folder"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if facts.permissions().mode() & 0o777 != 0o700 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::symlink_metadata(path).expect("there").permissions().mode() & 0o777
    }

    fn pictures(dir: &Path) -> usize {
        std::fs::read_dir(dir).expect("the folder").flatten().filter(|e| e.file_name().to_string_lossy().starts_with(PREFIX)).count()
    }

    /// A pasted picture is the person's: the folder and the file are theirs alone, the file holds exactly the picture, and only old pictures of ours are removed, never another file in the folder.
    #[test]
    fn a_picture_is_kept_whole_and_private_and_only_old_pictures_of_ours_go() {
        let tmp = tempfile::Builder::new().prefix("rundr-pasted-").tempdir().unwrap();
        let dir = tmp.path().join("pasted");
        let start = SystemTime::now();
        let first = keep(&dir, b"\x89PNG one", start).expect("written");
        assert_eq!(std::fs::read(&first).expect("read"), b"\x89PNG one");
        #[cfg(unix)]
        assert_eq!((mode(&dir), mode(&first)), (0o700, 0o600), "nobody else reads the person's pictures");
        let other = dir.join("notes.txt");
        std::fs::write(&other, "mine").expect("written");
        // A paste within the day keeps the first; one after it removes both and nothing else.
        let second = keep(&dir, b"\x89PNG two", start + Duration::from_secs(60)).expect("written");
        assert!(first.exists() && second.exists() && first != second);
        let third = keep(&dir, b"\x89PNG three", SystemTime::now() + KEPT + Duration::from_secs(120)).expect("written");
        assert!(!first.exists() && !second.exists(), "the pictures of more than a day ago are gone");
        assert!(third.exists() && other.exists(), "the new one and the file that is not ours stay");
    }

    /// A folder that was there for everyone is made the person's alone before a picture goes in, and a link to another folder gets no picture.
    #[cfg(unix)]
    #[test]
    fn a_folder_open_to_others_is_closed_and_a_link_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::Builder::new().prefix("rundr-pasted-").tempdir().unwrap();
        let open = tmp.path().join("open");
        std::fs::create_dir(&open).expect("made");
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).expect("set");
        keep(&open, b"\x89PNG", SystemTime::now()).expect("written");
        assert_eq!(mode(&open), 0o700);
        let (elsewhere, link) = (tmp.path().join("elsewhere"), tmp.path().join("link"));
        std::fs::create_dir(&elsewhere).expect("made");
        std::os::unix::fs::symlink(&elsewhere, &link).expect("linked");
        assert!(keep(&link, b"\x89PNG", SystemTime::now()).is_err(), "a link is not rundr's folder");
        assert_eq!(std::fs::read_dir(&elsewhere).expect("the folder").count(), 0, "nothing was written where the link points");
    }

    /// The same picture pasted again (a held key, a second try) is one file; the folder never holds more than `MOST`.
    #[test]
    fn the_same_picture_is_one_file_and_the_folder_has_a_bound() {
        let tmp = tempfile::Builder::new().prefix("rundr-pasted-").tempdir().unwrap();
        let dir = tmp.path().join("pasted");
        let start = SystemTime::now();
        let first = keep(&dir, b"\x89PNG same", start).expect("written");
        assert_eq!(keep(&dir, b"\x89PNG same", start + Duration::from_secs(1)).expect("kept"), first);
        assert_eq!(pictures(&dir), 1);
        for n in 0..MOST + 5 {
            keep(&dir, format!("\u{89}PNG {n}").as_bytes(), start + Duration::from_secs(2 + n as u64)).expect("written");
        }
        assert_eq!(pictures(&dir), MOST);
    }
}
