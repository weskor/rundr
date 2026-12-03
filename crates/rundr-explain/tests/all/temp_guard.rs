//! The temp-directory guard every test of this crate uses (`common::temp_dir`): the directory is gone when the guard is, on a normal end
//! and on a panic. Only the guard's own directories are looked at: the shared temp directory has other users.
use crate::common;

use common::{temp_dir, write};

#[test]
fn the_directory_is_named_for_the_crate_and_is_removed_when_the_guard_is_dropped() {
    let temp = temp_dir();
    let path = temp.path.clone();
    let name = path.file_name().expect("a name").to_string_lossy().into_owned();
    assert!(name.starts_with("rundr-explain-"), "{name}");
    write(&path, "deep/er/file.txt", "x");
    drop(temp);
    assert!(std::fs::symlink_metadata(&path).is_err(), "{} is still there", path.display());
}

#[test]
fn the_directory_is_removed_when_the_test_panics() {
    let (sent, received) = std::sync::mpsc::channel();
    let result = std::panic::catch_unwind(move || {
        let temp = temp_dir();
        write(&temp.path, "file.txt", "x");
        sent.send(temp.path.clone()).expect("send");
        panic!("a test that fails with its directory in use");
    });
    assert!(result.is_err());
    let path = received.recv().expect("the path");
    assert!(std::fs::symlink_metadata(&path).is_err(), "{} is still there", path.display());
}

const CHILD: &str = "RUNDR_TEMP_GUARD_CHILD";

/// Run in a process of its own by the test below: makes a directory that lasts until exit, records where, and ends the way the harness does.
#[test]
fn until_exit_child() {
    let Some(record) = std::env::var_os(CHILD) else { return };
    let temp = common::temp_dir_until_exit();
    write(&temp.path, "file.txt", "x");
    std::fs::write(record, temp.path.to_string_lossy().as_bytes()).expect("record");
    // The static that holds it is never dropped; the exit hook has to remove it.
    std::process::exit(0);
}

#[test]
fn a_directory_kept_until_exit_is_removed_when_the_process_exits() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    let record = temp_dir();
    let file = record.path.join("where.txt");
    let status = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "temp_guard::until_exit_child", "--test-threads=1"])
        .env(CHILD, &file)
        .output()
        .expect("run the child");
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let kept = std::path::PathBuf::from(std::fs::read_to_string(&file).expect("the child recorded its directory"));
    assert!(kept.starts_with(std::env::temp_dir()), "{}", kept.display());
    assert!(std::fs::symlink_metadata(&kept).is_err(), "{} survived its process", kept.display());
}

const SIGNAL_CHILD: &str = "RUNDR_TEMP_GUARD_SIGNAL_CHILD";

/// Run in a process of its own by the test below: makes a directory (and one that lasts until exit), records where, and waits to be signalled.
#[test]
fn signal_child() {
    let Some(record) = std::env::var_os(SIGNAL_CHILD) else { return };
    let temp = temp_dir();
    let kept = common::temp_dir_until_exit();
    write(&temp.path, "file.txt", "x");
    write(&kept.path, "file.txt", "x");
    let both = format!("{}\n{}", temp.path.display(), kept.path.display());
    std::fs::write(record, both.as_bytes()).expect("record");
    std::thread::sleep(std::time::Duration::from_secs(120));
    drop(temp);
}

#[test]
fn a_process_ended_by_a_signal_removes_its_directories_and_still_dies_of_the_signal() {
    use std::os::unix::process::ExitStatusExt;
    if std::env::var_os(SIGNAL_CHILD).is_some() {
        return;
    }
    let record = temp_dir();
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        let file = record.path.join("where.txt");
        let _ = std::fs::remove_file(&file);
        let mut child = std::process::Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", "temp_guard::signal_child", "--test-threads=1"])
            .env(SIGNAL_CHILD, &file)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start the child");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let dirs: Vec<std::path::PathBuf> = loop {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            if text.lines().count() == 2 {
                break text.lines().map(std::path::PathBuf::from).collect();
            }
            assert!(std::time::Instant::now() < end, "signal {signal}: the child never made its directories");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(dirs.iter().all(|d| d.is_dir()));
        // SAFETY: a signal to the child this test started.
        unsafe { libc::kill(child.id() as i32, signal) };
        let status = child.wait().expect("wait for the child");
        assert_eq!(status.signal(), Some(signal), "the child ends by the signal it was sent");
        for dir in dirs {
            assert!(std::fs::symlink_metadata(&dir).is_err(), "signal {signal}: {} survived its process", dir.display());
        }
    }
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn a_directory_that_cannot_be_removed_fails_the_test_and_names_the_directory() {
        let temp = temp_dir();
        let path = temp.path.clone();
        // A file where the directory was: removing it as a directory cannot work, and nothing the guard does can change that.
        std::fs::remove_dir_all(&path).expect("remove");
        std::fs::write(&path, "x").expect("a file in its place");
        let result = std::panic::catch_unwind(move || drop(temp));
        let payload = result.expect_err("the guard that cannot remove its directory fails the test that owns it");
        let message = payload.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(message.contains(&path.display().to_string()) && message.contains("could not be removed"), "{message}");
        std::fs::remove_file(&path).expect("remove the file");
    }
}
