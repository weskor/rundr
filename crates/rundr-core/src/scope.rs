//! Leaving a systemd service (Linux).
//!
//! When rundr was started as a service of the person's own systemd (an autostart unit, `systemd-run --user`, a launcher that makes services), systemd ends everything that service started as soon as its
//! first process leaves. An update is just that: the old window leaves, and the helper with the new window would be ended too, with the new version in place and no window (and no way back if it does not
//! start). So the helper first moves itself to a scope of its own, which lasts as long as something runs in it; what it starts is then there too.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// The most that a move may take. The old window waits 45 seconds for the helper's word before it leaves.
const PATIENCE: Duration = Duration::from_secs(5);

/// Whether `cgroup` (what `/proc/self/cgroup` says) is a process in a service of a person's own systemd. A service of the whole system is not one: only its administrator can move a process out of it.
fn in_own_service(cgroup: &str) -> bool {
    cgroup.lines().filter_map(|line| line.splitn(3, ':').nth(2)).any(|path| {
        let mut parts = path.split('/').skip_while(|p| !(p.starts_with("user@") && p.ends_with(".service")));
        parts.next().is_some() && parts.any(|p| p.ends_with(".service"))
    })
}

fn stays() -> bool {
    std::fs::read_to_string("/proc/self/cgroup").is_ok_and(|c| in_own_service(&c))
}

/// Moves this process out of the service it runs in, to a scope of its own; does nothing when it is in none. When that fails it goes on in the service, and `log` gets a line that says why. It waits for
/// systemd: never on a window's thread.
pub fn leave_service(log: &Path) {
    if let Err(why) = leave() {
        let line = format!("[pid {}] still in the service rundr was started as, so the new window may end with it: {why}\n", std::process::id());
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| f.write_all(line.as_bytes()));
    }
}

fn leave() -> Result<(), String> {
    if !stays() {
        return Ok(());
    }
    let pid = std::process::id().to_string();
    let mut ask = crate::spawn::command("busctl");
    ask.args(["--user", "--quiet", "--timeout=4", "call", "org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "StartTransientUnit", "ssa(sv)a(sa(sv))"]);
    ask.args([&format!("app-rundr-{pid}.scope"), "fail", "3", "PIDs", "au", "1", &pid, "Slice", "s", "app.slice", "CollectMode", "s", "inactive-or-failed", "0"]);
    let until = Instant::now() + PATIENCE;
    match crate::git::capture(ask, PATIENCE) {
        Ok((Some(0), ..)) => {}
        Ok((_, _, why)) => return Err(why.trim().to_owned()),
        Err(crate::git::Stopped::NotRun) => return Err("busctl could not be started".to_owned()),
        Err(crate::git::Stopped::TimedOut) => return Err("systemd did not answer".to_owned()),
    }
    // systemd answers when it has taken the job, which can be before the process is moved.
    while stays() {
        if Instant::now() >= until {
            return Err("systemd did not move it".to_owned());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_service_of_the_persons_own_systemd_is_left() {
        let own = "/user.slice/user-1000.slice/user@1000.service";
        for (path, want) in [
            (format!("{own}/app.slice/rundr.service"), true),
            (format!("{own}/app.slice/rundr.service/window"), true),
            (format!("{own}/app.slice/app-rundr-12.scope"), false),
            (format!("{own}/session.slice"), false),
            ("/user.slice/user-1000.slice/session-2.scope".to_owned(), false),
            ("/system.slice/rundr.service".to_owned(), false),
            ("/".to_owned(), false),
        ] {
            assert_eq!(in_own_service(&format!("0::{path}\n")), want, "{path}");
            assert_eq!(in_own_service(&format!("4:memory:/\n1:name=systemd:{path}\n")), want, "v1 {path}");
        }
        assert!(!in_own_service(""));
    }
}
