//! Running the real binary on a scene, headless, for the integration tests.

// Each test crate uses some of these.
#![allow(dead_code)]

pub mod fake_claude;
pub mod repo;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A run that takes longer than this is hung (a normal one takes a second or two).
const LIMIT: Duration = Duration::from_secs(30);

/// Runs `rundr --scene SCENE --theme THEME --size 1000x640 --scale 2 --at 2` (`--at` can be given in `extra`) plus `extra` against
/// a scratch home and no core, and panics with the run's stderr when it fails or hangs.
/// Returns that stderr: rune's frame statistics and the terminals' summary are in it.
pub fn run(scene: &str, theme: &str, extra: &[&dyn AsRef<std::ffi::OsStr>]) -> String {
    run_with(scene, theme, extra, &[])
}

/// [`run`] with environment variables set for the process (`RUNDR_REDUCE_MOTION`).
pub fn run_with(scene: &str, theme: &str, extra: &[&dyn AsRef<std::ffi::OsStr>], env: &[(&str, &str)]) -> String {
    static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tag = format!("{}-{scene}-{theme}-{}", std::process::id(), RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let home = std::env::temp_dir().join(format!("rundr-test-home-{tag}"));
    let log = std::env::temp_dir().join(format!("rundr-test-stderr-{tag}.txt"));
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rundr"));
    command.args(["--scene", scene, "--theme", theme, "--size", "1000x640", "--scale", "2"]);
    // The frame to stop at: 2 seconds unless the caller says.
    if !extra.iter().any(|a| a.as_ref() == "--at") {
        command.args(["--at", "2"]);
    }
    for arg in extra {
        command.arg(arg.as_ref());
    }
    // The caller may name the home (to look in it afterwards); else it is a scratch folder of its own.
    command.env("RUNDR_HOME", &home);
    command.envs(env.iter().copied());
    let mut child = command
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
        Some(status) if status.success() => stderr,
        Some(status) => panic!("{scene} {theme}: rundr failed ({status})\n{stderr}"),
        None => panic!("{scene} {theme}: rundr did not finish in {LIMIT:?}\n{stderr}"),
    }
}

/// A PNG as `(width, height, RGBA bytes)`.
pub fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    (info.width, info.height, pixels)
}
