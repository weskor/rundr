//! Hex, found and spoken to: the minimal client of its local capture API, written from OpenCode's `crates/hex-client` (`lib.rs`, `installed.rs`, `session/captured.rs`;
//! anomalyco/opencode-rune@be828df, MIT, `THIRD_PARTY_NOTICES.md`) without its kit, its HTTP stack or its install code.
//!
//! **Discovery only.** rundr never downloads, installs or starts Hex. A running Hex writes where it listens to `local-api.json` (`{"port": …, "token": …}`) in its data folder
//! and removes the file when it quits; that file is how Hex is found ([`endpoint`]), and [`presence`] adds whether it is installed at all (its program or desktop file, the
//! places `hex-client` looks), so a person is told "not installed" or "not running" and is shown where to get it, as text.
//!
//! **The protocol** (all of it a POST or GET with `Authorization: Bearer <token>` to `127.0.0.1:<port>`, JSON both ways; the endpoint file is the only thing that says the address,
//! so rundr talks to loopback and to nothing else):
//! `POST /dictations {"source", "partials"}` starts a capture on the microphone the person chose in Hex → `{"id", "ownerToken"}`;
//! `POST /dictations/<id>/heartbeat` (header `x-hex-dictation-token: <ownerToken>`) every few seconds keeps it alive (Hex drops one that misses 10 s);
//! `POST /dictations/<id>/finish` stops the microphone and answers `{"transcript"}`; `POST /dictations/<id>/cancel` throws it away. A refusal is HTTP 400 or more with `{"code"}`.
//! The words so far (`GET /dictations/<id>/partials`, a stream) are not read: the words arrive whole at the end.
//!
//! What is verified against the source: the paths, headers, bodies and codes above are `hex-client`'s, and the tests run this client against a stand-in server that speaks exactly that.
//! What is not: a real Hex (none was run: there is no copy here), its reply shapes beyond what `hex-client` reads, and macOS and Windows.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

/// Hex's download page, shown as text (rundr opens nothing and downloads nothing).
pub const DOWNLOAD: &str = "https://anoma.ly/hex/";
/// Who Hex says is recording.
pub const SOURCE: &str = "rundr";

pub const NOT_INSTALLED: &str = "Hex isn't installed";
pub const NOT_RUNNING: &str = "Hex isn't running";
pub const BUSY: &str = "Hex is already recording";
pub const NO_ENGINE: &str = "Hex's transcription engine isn't running";
pub const OUTDATED: &str = "This Hex can't record and needs an update";
const STOPPED: &str = "Hex stopped the recording";
const CANCELLED: &str = "Hex cancelled the recording";
const LOST: &str = "Hex lost the recording";
const NO_MIC: &str = "The microphone gave no audio";
const CONNECT: Duration = Duration::from_secs(3); const SHORT: Duration = Duration::from_secs(5); const START: Duration = Duration::from_secs(10); const FINISH: Duration = Duration::from_secs(130);

/// Where Hex is, as far as a look at the disk says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// No Hex on this computer.
    Missing,
    /// Installed, not running: rundr does not start it.
    Stopped,
    /// Running: its endpoint file is there.
    Running,
}

/// Hex's data folder: `HEX_APPLICATION_SUPPORT_DIR`, else the platform's place for an app called `hex` (`$XDG_DATA_HOME/hex` or `~/.local/share/hex`; `~/Library/Application Support/hex`).
pub fn support_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("HEX_APPLICATION_SUPPORT_DIR").filter(|v| !v.is_empty()) {
        return Some(dir.into());
    }
    let home = std::env::home_dir()?;
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Application Support/hex"));
    }
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map_or_else(|| home.join(".local/share"), PathBuf::from);
    Some(data.join("hex"))
}

/// The file a running Hex writes where it listens: `SEER_HEX` (tests, or a Hex elsewhere), else `local-api.json` in `support`.
pub fn endpoint(support: &Path) -> PathBuf {
    match std::env::var_os("SEER_HEX").filter(|v| !v.is_empty()) {
        Some(file) => file.into(),
        None => support.join("local-api.json"),
    }
}

/// Where Hex is: running (its endpoint file is there), else installed, else missing.
pub fn presence(file: &Path, support: &Path) -> Presence {
    if file.exists() {
        Presence::Running
    } else if installed(support) {
        Presence::Stopped
    } else {
        Presence::Missing
    }
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(unix)]
fn on_path() -> bool {
    std::env::var_os("PATH").is_some_and(|dirs| std::env::split_paths(&dirs).any(|p| p.is_absolute() && executable(&p.join("hex"))))
}

/// Whether Hex is on this computer, by the places `hex-client` looks: Linux, its program or desktop file or the program under its data folder; macOS, `Hex.app`; either, `hex` on `PATH`.
#[cfg(target_os = "linux")]
pub fn installed(support: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let home = std::env::home_dir().unwrap_or_default();
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map_or_else(|| home.join(".local/share"), PathBuf::from);
    let bin = std::env::var_os("HEX_INSTALL_DIR").filter(|v| !v.is_empty()).map_or_else(|| home.join(".local/bin"), PathBuf::from);
    executable(Path::new("/usr/bin/hex"))
        || Path::new("/usr/share/applications/anomaly.hex.desktop").is_file()
        || data.join("applications/anomaly.hex.desktop").is_file()
        || executable(&bin.join("hex"))
        || executable(&support.join("current/hex"))
        || support.join("service.sock").metadata().is_ok_and(|m| m.file_type().is_socket())
        || on_path()
}

#[cfg(target_os = "macos")]
pub fn installed(_support: &Path) -> bool {
    const BINARY: &str = "Applications/Hex.app/Contents/MacOS/hex";
    executable(&Path::new("/").join(BINARY)) || std::env::home_dir().is_some_and(|home| executable(&home.join(BINARY))) || on_path()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn installed(_support: &Path) -> bool {
    false
}

/// A capture Hex has begun: its id and the token that owns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub id: u64,
    owner: String,
}

/// A running Hex.
#[derive(Clone, Debug)]
pub struct Hex {
    addr: SocketAddr,
    token: String,
}

/// A header value that cannot carry a second header.
fn plain(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| (0x20..0x7f).contains(&b))
}

impl Hex {
    /// Hex behind the endpoint file `file`. Only the port is taken from it: the address is loopback.
    pub fn connect(file: &Path) -> Result<Hex, String> {
        let off = || NOT_RUNNING.to_owned();
        let v: Value = serde_json::from_slice(&std::fs::read(file).map_err(|_| off())?).map_err(|_| off())?;
        let port = v["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).ok_or_else(off)?;
        let token = v["token"].as_str().filter(|t| plain(t)).ok_or_else(off)?;
        Ok(Hex { addr: SocketAddr::from((Ipv4Addr::LOCALHOST, port)), token: token.to_owned() })
    }

    /// One request; a reply Hex refused comes back as its code.
    fn call(&self, method: &str, path: &str, owner: Option<&str>, body: Option<Value>, wait: Duration) -> Result<Value, String> {
        let mut stream = TcpStream::connect_timeout(&self.addr, CONNECT).map_err(|_| NOT_RUNNING.to_owned())?;
        let _ = stream.set_read_timeout(Some(wait));
        let _ = stream.set_write_timeout(Some(SHORT));
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nAccept: application/json\r\nConnection: close\r\n", self.addr, self.token);
        if let Some(owner) = owner {
            if !plain(owner) {
                return Err("Hex sent an odd reply".to_owned());
            }
            head.push_str(&format!("x-hex-dictation-token: {owner}\r\n"));
        }
        let body = body.map(|b| b.to_string());
        if method == "POST" {
            head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.as_ref().map_or(0, String::len)));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).map_err(|_| NOT_RUNNING.to_owned())?;
        if let Some(body) = body {
            stream.write_all(body.as_bytes()).map_err(|_| NOT_RUNNING.to_owned())?;
        }
        let mut raw = Vec::new();
        // A reply is a line of JSON: a megabyte is far more than Hex sends.
        stream.take(1 << 20).read_to_end(&mut raw).map_err(|_| NOT_RUNNING.to_owned())?;
        let (status, value) = parse_response(&raw).ok_or_else(|| "Hex sent an odd reply".to_owned())?;
        if status >= 400 {
            return Err(value["code"].as_str().unwrap_or("refused").to_owned());
        }
        Ok(value)
    }

    /// Starts a capture on Hex's microphone (the one chosen in Hex). `partials` is off: the words come whole at the end.
    pub fn start(&self) -> Result<Capture, String> {
        let body = json!({ "source": SOURCE, "partials": false });
        let v = self.call("POST", "/dictations", None, Some(body), START).map_err(|code| match code.as_str() {
            "dictation-busy" => BUSY.to_owned(),
            "service-capture-unavailable" | "service-capture-busy" => NO_ENGINE.to_owned(),
            "not_found" => OUTDATED.to_owned(),
            _ if code.contains("running") => code,
            _ => format!("Hex couldn't start: {code}"),
        })?;
        match (v["id"].as_u64(), v["ownerToken"].as_str()) {
            (Some(id), Some(owner)) if plain(owner) => Ok(Capture { id, owner: owner.to_owned() }),
            _ => Err("Hex sent an odd reply".into()),
        }
    }

    /// Keeps the capture alive (Hex drops one that misses 10 s of heartbeats). Fails once Hex has ended it.
    pub fn heartbeat(&self, c: &Capture) -> Result<(), String> {
        self.call("POST", &format!("/dictations/{}/heartbeat", c.id), Some(&c.owner), None, SHORT).map(|_| ())
    }

    /// Stops the microphone and waits for the whole transcript.
    pub fn finish(&self, c: &Capture) -> Result<String, String> {
        let v = self.call("POST", &format!("/dictations/{}/finish", c.id), Some(&c.owner), None, FINISH).map_err(|code| ended(&code).map_or_else(|| format!("Hex couldn't finish: {code}"), str::to_owned))?;
        Ok(v["transcript"].as_str().unwrap_or("").to_owned())
    }

    pub fn cancel(&self, c: &Capture) {
        let _ = self.call("POST", &format!("/dictations/{}/cancel", c.id), Some(&c.owner), None, SHORT);
    }
}

/// Why a capture Hex has already ended can't be finished, from the code Hex answers a heartbeat or finish with.
pub fn ended(code: &str) -> Option<&'static str> {
    match code {
        "dictation-not-active" | "dictation-not-found" => Some(STOPPED),
        "cancelled" => Some(CANCELLED),
        "capture-discarded" => Some(LOST),
        "microphone-lost" => Some(NO_MIC),
        _ => None,
    }
}

/// The status and the JSON body of an HTTP/1.1 reply read to its end (`Connection: close`): a body sent in chunks is put together.
fn parse_response(raw: &[u8]) -> Option<(u16, Value)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..split]).ok()?;
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let chunked = lines.any(|l| l.split_once(':').is_some_and(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")));
    let body = &raw[split + 4..];
    let body = if chunked { dechunk(body)? } else { body.to_vec() };
    Some((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

fn dechunk(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let eol = rest.windows(2).position(|w| w == b"\r\n")?;
        let size = usize::from_str_radix(std::str::from_utf8(&rest[..eol]).ok()?.split(';').next()?.trim(), 16).ok()?;
        rest = &rest[eol + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(rest.get(..size)?);
        rest = rest.get(size + 2..)?;
    }
}

#[cfg(test)]
mod tests;
