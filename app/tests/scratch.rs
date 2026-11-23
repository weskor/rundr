//! The scratch-folder guard every test uses (`common/tmp.rs`): the folder is gone when the guard is, on a normal end and on a panic,
//! even with a folder inside it that nobody can enter and a link that points nowhere. Only the guard's own folders are looked at: the
//! shared temp dir has other users.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

mod common;
use common::tmp::Tmp;

/// Fills `root` with what a test may leave behind: a file, a folder nobody can enter with a file in it, and a dangling link.
fn make_a_mess(root: &Path) {
    std::fs::write(root.join("file.txt"), "x").unwrap();
    let locked = root.join("locked");
    std::fs::create_dir_all(locked.join("inner")).unwrap();
    std::fs::write(locked.join("inner").join("file.txt"), "x").unwrap();
    std::fs::set_permissions(locked.join("inner"), std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling")).unwrap();
}

#[test]
fn the_folder_is_named_for_its_test_and_is_removed_when_the_guard_is_dropped() {
    let tmp = Tmp::new("scratch-check");
    let path: PathBuf = tmp.to_path_buf();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("rundr-scratch-check-"), "{name}");
    assert!(path.starts_with(std::env::temp_dir()) && path.is_dir());
    make_a_mess(&path);
    drop(tmp);
    assert!(std::fs::symlink_metadata(&path).is_err(), "{} is still there", path.display());
}

#[test]
fn the_folder_is_removed_when_the_test_panics() {
    let (sent, received) = std::sync::mpsc::channel();
    let result = std::panic::catch_unwind(move || {
        let tmp = Tmp::new("scratch-panic");
        make_a_mess(&tmp);
        sent.send(tmp.to_path_buf()).unwrap();
        panic!("a test that fails with its scratch folder in use");
    });
    assert!(result.is_err());
    let path = received.recv().unwrap();
    assert!(std::fs::symlink_metadata(&path).is_err(), "{} is still there", path.display());
}
