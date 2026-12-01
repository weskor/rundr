//! What the Files pane may touch of the disk, and how. Everything here is a read: the module has no function that opens a file for writing, creates,
//! renames, removes or changes the mode of anything (`files::tests::the_pane_reaches_no_write_api` reads this module's and the pane's sources for it).
//!
//! - A path is a `/`-separated name relative to the space's folder: every part a plain name (no `..`, no root, no empty part).
//! - It is resolved to the real path (every link followed) and held against the real path of the folder: [`Place::Inside`] stays in it, [`Place::Outside`] is
//!   a link that leaves it, which the pane shows but opens only after the person said so.
//! - Nothing under `/proc`, `/sys` or `/dev` is ever read, and nothing that is not a regular file or a folder: a socket, a named pipe and a device are
//!   refused by what they are, before anything is opened (and the open itself is non-blocking, `O_NOFOLLOW`, and checked again on the open file).
//! - A read is capped ([`TEXT_CAP`], [`IMAGE_CAP`]): a file over its cap is a size and no text, and nothing past the cap is ever held.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

/// The most of a text file the pane reads: 2 MiB, the cap the Changes view's file reads have.
pub const TEXT_CAP: usize = 2 * 1024 * 1024;
/// The most of a picture it reads: 16 MiB.
pub const IMAGE_CAP: usize = 16 * 1024 * 1024;
/// How many bytes of a file are looked at for a NUL, to call it binary.
pub const SNIFF: usize = 8000;

/// Where a path really is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the space's folder: its real path.
    Inside(PathBuf),
    /// A link that leaves the folder: where it really goes.
    Outside(PathBuf),
}

impl Place {
    pub fn real(&self) -> &Path {
        match self {
            Place::Inside(p) | Place::Outside(p) => p,
        }
    }
}

/// Why a path is not opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a path inside the folder (`..`, a root, an empty part).
    Escapes,
    /// Under `/proc`, `/sys` or `/dev`.
    System(PathBuf),
    /// Not a file or a folder: a socket, a device, a named pipe.
    Special(&'static str),
    Missing,
    Failed(String),
}

impl Refusal {
    /// What the pane says of it.
    pub fn words(&self) -> String {
        match self {
            Refusal::Escapes => "This is not a path inside the folder".to_owned(),
            Refusal::System(p) => format!("{} is a system folder: it is never opened here", p.display()),
            Refusal::Special(what) => format!("This is {what}, not a file: it is never opened here"),
            Refusal::Missing => "This file is gone".to_owned(),
            Refusal::Failed(why) => why.clone(),
        }
    }
}

/// Whether `rel` is made of plain names only.
pub fn plain(rel: &str) -> bool {
    rel.is_empty() || (!rel.starts_with('/') && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_))) && !rel.split('/').any(|part| part.is_empty() || part == "."))
}

/// A folder of the system that is never read: what a link must not lead into.
pub fn is_system(real: &Path) -> bool {
    cfg!(unix) && ["/proc", "/sys", "/dev"].iter().any(|p| real.starts_with(p))
}

/// What kind of thing a file type is, in words, when it is neither a file nor a folder.
pub fn special(ty: fs::FileType) -> Option<&'static str> {
    if ty.is_file() || ty.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if ty.is_socket() {
            return Some("a socket");
        }
        if ty.is_fifo() {
            return Some("a named pipe");
        }
        if ty.is_char_device() || ty.is_block_device() {
            return Some("a device");
        }
    }
    Some("not a regular file")
}

fn failed(e: io::Error) -> Refusal {
    match e.kind() {
        io::ErrorKind::NotFound => Refusal::Missing,
        _ => Refusal::Failed(e.to_string()),
    }
}

/// A real path held against the rules that need no folder: not a system folder, and a file or a folder.
pub fn check_real(real: &Path) -> Result<(), Refusal> {
    if is_system(real) {
        return Err(Refusal::System(real.to_path_buf()));
    }
    let meta = fs::metadata(real).map_err(failed)?;
    match special(meta.file_type()) {
        Some(what) => Err(Refusal::Special(what)),
        None => Ok(()),
    }
}

/// Where `rel` under `root` really is, or why it is not opened. A path that is a link is resolved: it is [`Place::Inside`] while its end is in the folder.
pub fn resolve(root: &Path, rel: &str) -> Result<Place, Refusal> {
    if !plain(rel) {
        return Err(Refusal::Escapes);
    }
    let real_root = root.canonicalize().map_err(failed)?;
    let real = if rel.is_empty() { real_root.clone() } else { root.join(rel).canonicalize().map_err(failed)? };
    check_real(&real)?;
    Ok(if real.starts_with(&real_root) { Place::Inside(real) } else { Place::Outside(real) })
}

/// What a capped read brought.
#[derive(Debug, PartialEq, Eq)]
pub enum Got {
    Bytes(Vec<u8>),
    /// The file is bigger than the cap: its size, and nothing of it was read.
    TooLarge(u64),
}

/// Opens `real` to read: no link followed at the end, no waiting on a pipe, and the open file is looked at again (a path that was a file a moment ago and is
/// a device now is refused).
fn open(real: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(real)?;
    let ty = file.metadata()?.file_type();
    if let Some(what) = special(ty) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("This is {what}, not a file")));
    }
    if ty.is_dir() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "This is a folder"));
    }
    Ok(file)
}

/// The bytes of the file at `real` (already resolved by [`resolve`]), if it is no bigger than `cap`. At most `cap + 1` bytes are ever read, so a file that
/// grew since it was measured is still caught.
pub fn read(real: &Path, cap: usize) -> io::Result<Got> {
    let file = open(real)?;
    let size = file.metadata()?.len();
    if size > cap as u64 {
        return Ok(Got::TooLarge(size));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(cap as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Ok(Got::TooLarge(bytes.len() as u64));
    }
    Ok(Got::Bytes(bytes))
}

/// Whether `bytes` look like a binary file: a NUL in the first [`SNIFF`] bytes.
pub fn binary(bytes: &[u8]) -> bool {
    bytes.iter().take(SNIFF).any(|b| *b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmp::Tmp;

    fn tree() -> Tmp {
        let t = Tmp::new("files-safe");
        fs::create_dir_all(t.join("root/dir")).unwrap();
        fs::create_dir_all(t.join("elsewhere")).unwrap();
        fs::write(t.join("root/a.txt"), "a").unwrap();
        fs::write(t.join("root/dir/b.txt"), "b").unwrap();
        fs::write(t.join("elsewhere/secret.txt"), "secret").unwrap();
        t
    }

    #[test]
    fn a_path_is_plain_names_and_nothing_that_climbs_or_roots() {
        for ok in ["", "a", "a/b.txt", ".hidden/x", "a b/c"] {
            assert!(plain(ok), "{ok:?}");
        }
        for bad in ["/a", "..", "a/..", "../a", "a//b", "a/", "./a", "a/./b"] {
            assert!(!plain(bad), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_stays_in_the_folder_is_inside_and_one_that_leaves_it_is_outside() {
        let t = tree();
        let root = t.join("root");
        std::os::unix::fs::symlink(root.join("dir/b.txt"), root.join("within")).unwrap();
        std::os::unix::fs::symlink(t.join("elsewhere/secret.txt"), root.join("out")).unwrap();
        std::os::unix::fs::symlink(t.join("elsewhere"), root.join("outdir")).unwrap();
        assert!(matches!(resolve(&root, "a.txt"), Ok(Place::Inside(_))));
        assert!(matches!(resolve(&root, "within"), Ok(Place::Inside(_))));
        let out = resolve(&root, "out").unwrap();
        assert_eq!(out, Place::Outside(t.join("elsewhere/secret.txt").canonicalize().unwrap()));
        // A file reached through a link to a folder that leaves it is just as outside.
        assert!(matches!(resolve(&root, "outdir/secret.txt"), Ok(Place::Outside(_))));
        assert_eq!(resolve(&root, "dir/../a.txt"), Err(Refusal::Escapes));
        assert_eq!(resolve(&root, "nope.txt"), Err(Refusal::Missing));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_proc_or_dev_and_a_socket_or_a_pipe_are_refused_by_what_they_are() {
        let t = tree();
        let root = t.join("root");
        std::os::unix::fs::symlink("/proc/self/environ", root.join("env")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", root.join("zero")).unwrap();
        std::os::unix::fs::symlink("/sys/kernel", root.join("sys")).unwrap();
        for name in ["env", "zero", "sys"] {
            assert!(matches!(resolve(&root, name), Err(Refusal::System(_))), "{name}");
        }
        let socket_path = root.join("sock");
        let _listener = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
        assert_eq!(resolve(&root, "sock"), Err(Refusal::Special("a socket")));
        let fifo = std::ffi::CString::new(root.join("pipe").to_str().unwrap()).unwrap();
        // SAFETY: a NUL-terminated path of a file this test makes in its own folder.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert_eq!(resolve(&root, "pipe"), Err(Refusal::Special("a named pipe")));
        // Reading one is refused too, and never waits for a writer.
        let started = std::time::Instant::now();
        assert!(read(&root.join("pipe"), 10).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(read(Path::new("/dev/null"), 10).is_err());
    }

    #[test]
    fn a_read_stops_at_its_cap_and_says_the_size_of_what_it_did_not_read() {
        let t = tree();
        let big = t.join("root/big.txt");
        fs::write(&big, vec![b'x'; 1000]).unwrap();
        assert_eq!(read(&big, 1000).unwrap(), Got::Bytes(vec![b'x'; 1000]));
        assert_eq!(read(&big, 999).unwrap(), Got::TooLarge(1000));
        assert!(read(&t.join("root/dir"), 10).is_err(), "a folder is not read");
        assert!(binary(b"ab\0cd") && !binary(b"plain text\n"));
        assert!(!binary(&[vec![b'a'; SNIFF], vec![0]].concat()), "only the start is looked at");
    }
}
