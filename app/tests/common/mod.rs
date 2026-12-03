//! Running the real binary on a scene, headless, for the integration tests.

// Each test crate uses some of these.
#![allow(dead_code)]

pub mod fake_claude;
pub mod repo;
pub mod shot;
pub use rundr_testkit::tmp;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A run that takes longer than this is hung (a normal one takes a second or two).
const LIMIT: Duration = Duration::from_secs(30);

/// Whether the element path `path` (from `--tree`) passes through the element keyed `key`, or through the elements keyed as the `/`-separated
/// `key` says, one inside the other (`send-item-0/words`). A key that has a `/` in it (a file's path: the Changes tree's rows are keyed by them)
/// is one segment of the path, written as rune writes it: `#!` and the key with `%` as `%25` and `/` as `%2F`; so are an empty key, one that looks
/// like an unkeyed child's `#<n>` and one that starts `#!`; any other key is itself.
pub fn within(path: &str, key: &str) -> bool {
    let numbered = key.strip_prefix('#').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let segment = if key.is_empty() || key.contains('/') || key.starts_with("#!") || numbered { format!("#!{}", key.replace('%', "%25").replace('/', "%2F")) } else { key.to_owned() };
    path.contains(&format!("/{segment}/")) || path.contains(&format!("/{key}/"))
}

/// Runs `rundr --scene SCENE --theme THEME --size 1000x640 --scale 2 --at 2` (`--at` can be given in `extra`) plus `extra` against
/// a scratch home and no core, and panics with the run's stderr when it fails or hangs.
/// Returns that stderr: rune's frame statistics and the terminals' summary are in it.
pub fn run(scene: &str, theme: &str, extra: &[&dyn AsRef<std::ffi::OsStr>]) -> String {
    run_with(scene, theme, extra, &[])
}

/// A started process that is killed and reaped when it goes out of scope, so a panic cannot leave it running in a folder being removed.
struct Reaped(std::process::Child);

impl std::ops::Deref for Reaped {
    type Target = std::process::Child;
    fn deref(&self) -> &std::process::Child {
        &self.0
    }
}

impl std::ops::DerefMut for Reaped {
    fn deref_mut(&mut self) -> &mut std::process::Child {
        &mut self.0
    }
}

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// [`run`] with environment variables set for the process (`RUNDR_REDUCE_MOTION`).
pub fn run_with(scene: &str, theme: &str, extra: &[&dyn AsRef<std::ffi::OsStr>], env: &[(&str, &str)]) -> String {
    // The folder holds the run's home and its stderr. It is declared before the child, so the child is ended before the folder goes.
    let tmp = tmp::Tmp::new(&format!("run-{scene}-{theme}"));
    let (home, log) = (tmp.join("home"), tmp.join("stderr.txt"));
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
    // A scratch home of its own.
    command.env("RUNDR_HOME", &home);
    command.envs(env.iter().copied());
    let mut child = Reaped(command
        .env("RUNDR_NO_SOUND", "1")
        .env("RUNDR_NO_NOTIFY", "1")
        .env("HC_SESSION", "rundr-test-unused")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap());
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
