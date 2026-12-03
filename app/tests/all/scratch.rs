//! The scratch-folder guard every test uses (`common/tmp.rs`): the folder is gone when the guard is, on a normal end and on a panic,
//! even with a folder inside it that nobody can enter and a link that points nowhere. Only the guard's own folders are looked at: the
//! shared temp dir has other users.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::common::tmp::Tmp;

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

#[test]
fn a_folder_that_cannot_be_removed_fails_the_test_and_names_the_folder() {
    let tmp = Tmp::new("scratch-stuck");
    let path: PathBuf = tmp.to_path_buf();
    // A file where the folder was: removing it as a folder cannot work, and nothing the guard does can change that.
    std::fs::remove_dir_all(&path).unwrap();
    std::fs::write(&path, "x").unwrap();
    let result = std::panic::catch_unwind(move || drop(tmp));
    let payload = result.expect_err("the guard that cannot remove its folder fails the test that owns it");
    let message = payload.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains(&path.display().to_string()) && message.contains("could not be removed"), "{message}");
    std::fs::remove_file(&path).unwrap();
}

const SIGNAL_CHILD: &str = "RUNDR_SCRATCH_SIGNAL_CHILD";

/// Run in a process of its own by the test below: makes a folder, records where, and waits to be signalled. In an ordinary run (no
/// `SIGNAL_CHILD` in the environment) it has nothing to do.
#[test]
fn scratch_signal_child() {
    let Some(record) = std::env::var_os(SIGNAL_CHILD) else { return };
    let tmp = Tmp::new("scratch-signal");
    make_a_mess(&tmp);
    std::fs::write(record, tmp.to_string_lossy().as_bytes()).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(120));
    drop(tmp);
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn a_process_ended_by_a_signal_removes_the_folders_of_its_tests_and_still_dies_of_the_signal() {
        use std::os::unix::process::ExitStatusExt;
        if std::env::var_os(SIGNAL_CHILD).is_some() {
            return;
        }
        let record = Tmp::new("scratch-signal-record");
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let file = record.join("where.txt");
            let _ = std::fs::remove_file(&file);
            let mut child = std::process::Command::new(std::env::current_exe().expect("this test binary"))
                .args(["--exact", "scratch::scratch_signal_child", "--test-threads=1"])
                .env(SIGNAL_CHILD, &file)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("start the child");
            let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
            let folder = loop {
                let text = std::fs::read_to_string(&file).unwrap_or_default();
                if !text.is_empty() {
                    break PathBuf::from(text);
                }
                assert!(std::time::Instant::now() < end, "signal {signal}: the child never made its folder");
                std::thread::sleep(std::time::Duration::from_millis(20));
            };
            assert!(folder.is_dir());
            // SAFETY: a signal to the child this test started.
            unsafe { libc::kill(child.id() as i32, signal) };
            let status = child.wait().expect("wait for the child");
            assert_eq!(status.signal(), Some(signal), "the child ends by the signal it was sent");
            assert!(std::fs::symlink_metadata(&folder).is_err(), "signal {signal}: {} survived its process", folder.display());
        }
    }
}
