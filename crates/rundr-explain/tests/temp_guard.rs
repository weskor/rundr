//! The temp-directory guard every test of this crate uses (`common::temp_dir`): the directory is gone when the guard is, on a normal end
//! and on a panic. Only the guard's own directories are looked at: the shared temp directory has other users.
mod common;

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
        .args(["--exact", "until_exit_child", "--test-threads=1"])
        .env(CHILD, &file)
        .output()
        .expect("run the child");
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let kept = std::path::PathBuf::from(std::fs::read_to_string(&file).expect("the child recorded its directory"));
    assert!(kept.starts_with(std::env::temp_dir()), "{}", kept.display());
    assert!(std::fs::symlink_metadata(&kept).is_err(), "{} survived its process", kept.display());
}
