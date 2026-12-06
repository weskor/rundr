//! Playing a sound file with whichever MP3-capable player the machine has (the window's alert sounds): no window and no state, a process started and waited for, so it lives with the domain's other process
//! starters (`spawn`, `git`). It is a seam: `RUNDR_NO_SOUND` (tests, scenes, the census) makes [`play_file`] play nothing and start nothing, whoever calls it.

use std::time::{Duration, Instant};

/// Players that decode MP3, tried in order (never bare `aplay`: it plays MP3 bytes as noise).
const PLAYERS: &[(&str, &[&str])] = &[
    #[cfg(target_os = "macos")]
    ("afplay", &[]),
    ("paplay", &[]),
    ("pw-play", &[]),
    ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
    ("mpg123", &["-q"]),
    ("mpv", &["--no-video", "--really-quiet"]),
];
const PLAYER_LIMIT: Duration = Duration::from_secs(15); const PLAYER_POLL: Duration = Duration::from_millis(25);

/// Plays the file with the first player that works, to its end; why none did where none did. With `RUNDR_NO_SOUND` set it starts nothing and says it played.
#[cfg(not(windows))]
pub fn play_file(path: &std::path::Path) -> Result<(), String> {
    if std::env::var_os("RUNDR_NO_SOUND").is_some() {
        return Ok(());
    }
    let mut errors = Vec::new();
    for (program, args) in PLAYERS {
        match run(program, args, path) {
            Ok(()) => return Ok(()),
            Err(e) => errors.push(format!("{program}: {e}")),
        }
    }
    Err(format!("no MP3 player worked ({})", errors.join("; ")))
}

#[cfg(windows)]
pub fn play_file(_path: &std::path::Path) -> Result<(), String> {
    Err("sounds aren't played on Windows yet".into())
}

#[cfg(not(windows))]
fn run(program: &str, args: &[&str], path: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program)
        .args(args)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("exited with {status}")),
            Ok(None) if start.elapsed() > PLAYER_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("took too long".into());
            }
            Ok(None) => std::thread::sleep(PLAYER_POLL),
            Err(e) => return Err(e.to_string()),
        }
    }
}
