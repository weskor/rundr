//! Running the real binary on a scene, headless, for the integration tests.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A run that takes longer than this is hung (a normal one takes a second or two).
const LIMIT: Duration = Duration::from_secs(30);

/// Runs `rundr --scene SCENE --theme THEME --size 1000x640 --scale 2 --at 2` plus `extra` against
/// a scratch home and no core, and panics with the run's stderr when it fails or hangs.
pub fn run(scene: &str, theme: &str, extra: &[&dyn AsRef<std::ffi::OsStr>]) {
    let tag = format!("{}-{scene}-{theme}", std::process::id());
    let home = std::env::temp_dir().join(format!("rundr-test-home-{tag}"));
    let log = std::env::temp_dir().join(format!("rundr-test-stderr-{tag}.txt"));
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rundr"));
    command.args(["--scene", scene, "--theme", theme, "--size", "1000x640", "--scale", "2", "--at", "2"]);
    for arg in extra {
        command.arg(arg.as_ref());
    }
    let mut child = command
        .env("RUNDR_HOME", &home)
        .env("RUNDR_NO_SOUND", "1")
        .env("RUNDR_NO_NOTIFY", "1")
        .env("HC_SESSION", "rundr-test-unused")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stderr = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_file(&log);
    match status {
        Some(status) if status.success() => {}
        Some(status) => panic!("{scene} {theme}: rundr failed ({status})\n{stderr}"),
        None => panic!("{scene} {theme}: rundr did not finish in {LIMIT:?}\n{stderr}"),
    }
}
