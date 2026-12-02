//! The client against a stand-in Hex: a server on loopback that speaks the protocol `hex-client` speaks (its paths, headers, bodies and codes).

use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// One request as the stand-in saw it: the request line, the headers (lower-cased names) and the body.
#[derive(Clone, Debug)]
struct Seen {
    line: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// A Hex that answers each request with the next of `replies` (status, body, chunked), and records what it was asked.
fn stand_in(replies: Vec<(u16, &'static str, bool)>) -> (u16, Arc<Mutex<Vec<Seen>>>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let t = std::thread::spawn(move || {
        for (status, body, chunked) in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                headers.push((k.to_ascii_lowercase(), v.trim().to_owned()));
            }
            let n: usize = headers.iter().find(|(k, _)| k == "content-length").map_or(0, |(_, v)| v.parse().unwrap());
            let mut b = vec![0u8; n];
            std::io::Read::read_exact(&mut reader, &mut b).unwrap();
            log.lock().unwrap().push(Seen { line: line.trim_end().to_owned(), headers, body: String::from_utf8(b).unwrap() });
            let reply = if chunked {
                let half = body.len() / 2;
                format!("HTTP/1.1 {status} X\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n", half, &body[..half], body.len() - half, &body[half..])
            } else {
                format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            };
            stream.write_all(reply.as_bytes()).unwrap();
        }
    });
    (port, seen, t)
}

fn endpoint_file(dir: &Path, port: u16) -> PathBuf {
    let file = dir.join("local-api.json");
    std::fs::write(&file, format!(r#"{{"port": {port}, "token": "tok-1"}}"#)).unwrap();
    file
}

#[test]
fn a_capture_is_started_kept_alive_finished_and_cancelled_as_hex_client_does_it() {
    let dir = crate::tmp::Tmp::new("hex-client");
    let (port, seen, thread) = stand_in(vec![
        (200, r#"{"id": 7, "ownerToken": "own-9"}"#, false),
        (200, "{}", false),
        (200, r#"{"transcript": "add a test for the reconnect"}"#, true),
        (200, "{}", false),
    ]);
    let hex = Hex::connect(&endpoint_file(&dir, port)).unwrap();
    let cap = hex.start().unwrap();
    assert_eq!(cap.id, 7);
    hex.heartbeat(&cap).unwrap();
    assert_eq!(hex.finish(&cap).unwrap(), "add a test for the reconnect", "a chunked reply is put together");
    hex.cancel(&cap);
    thread.join().unwrap();
    let seen = seen.lock().unwrap();
    let lines: Vec<&str> = seen.iter().map(|s| s.line.as_str()).collect();
    assert_eq!(lines, ["POST /dictations HTTP/1.1", "POST /dictations/7/heartbeat HTTP/1.1", "POST /dictations/7/finish HTTP/1.1", "POST /dictations/7/cancel HTTP/1.1"]);
    for s in seen.iter() {
        assert_eq!(s.header("authorization"), Some("Bearer tok-1"));
    }
    assert_eq!(seen[0].header("x-hex-dictation-token"), None, "the start has no owner yet");
    assert!(seen[1..].iter().all(|s| s.header("x-hex-dictation-token") == Some("own-9")));
    let body: Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(body["source"], SOURCE);
    assert_eq!(body["partials"], false);
}

#[test]
fn a_refusal_is_its_code_in_words() {
    let dir = crate::tmp::Tmp::new("hex-refuse");
    let (port, _seen, thread) = stand_in(vec![(409, r#"{"code": "dictation-busy"}"#, false), (400, r#"{"code": "microphone-lost"}"#, false), (400, r#"{"code": "dictation-not-active"}"#, false)]);
    let hex = Hex::connect(&endpoint_file(&dir, port)).unwrap();
    assert_eq!(hex.start().unwrap_err(), BUSY);
    let cap = Capture { id: 1, owner: "o".into() };
    assert_eq!(hex.finish(&cap).unwrap_err(), NO_MIC);
    assert!(hex.heartbeat(&cap).unwrap_err().starts_with("dictation-"), "the code a heartbeat of an ended capture gets: the dictation gives up on it");
    thread.join().unwrap();
}

#[test]
fn a_hex_that_is_not_listening_is_not_running() {
    let dir = crate::tmp::Tmp::new("hex-off");
    // A port nothing listens on: bind and drop.
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let hex = Hex::connect(&endpoint_file(&dir, port)).unwrap();
    assert_eq!(hex.start().unwrap_err(), NOT_RUNNING);
}

#[test]
fn the_endpoint_file_gives_only_a_port_and_a_token_that_cannot_carry_a_header() {
    let dir = crate::tmp::Tmp::new("hex-file");
    let file = dir.join("local-api.json");
    assert_eq!(Hex::connect(&file).unwrap_err(), NOT_RUNNING, "no file: Hex is not running");
    for bad in [r#"{"port": 0, "token": "t"}"#, r#"{"port": 99999, "token": "t"}"#, r#"{"port": 80}"#, r#"{"port": 80, "token": "a\r\nX-Evil: 1"}"#, "not json"] {
        std::fs::write(&file, bad).unwrap();
        assert_eq!(Hex::connect(&file).unwrap_err(), NOT_RUNNING, "{bad}");
    }
    std::fs::write(&file, r#"{"port": 4310, "host": "evil.example", "token": "t"}"#).unwrap();
    assert_eq!(Hex::connect(&file).unwrap().addr, SocketAddr::from((Ipv4Addr::LOCALHOST, 4310)), "the address is loopback whatever the file says");
}

#[test]
fn presence_is_running_with_its_file_else_installed_else_missing() {
    let dir = crate::tmp::Tmp::new("hex-presence");
    let file = dir.join("local-api.json");
    // `installed` looks at the machine's own places too: a folder with nothing in it is "not installed" only where Hex is not.
    let installed_here = installed(&dir);
    assert_eq!(presence(&file, &dir), if installed_here { Presence::Stopped } else { Presence::Missing });
    std::fs::write(&file, "{}").unwrap();
    assert_eq!(presence(&file, &dir), Presence::Running);
}

#[test]
fn ended_captures_have_words_for_why() {
    assert_eq!(ended("cancelled"), Some(CANCELLED));
    assert_eq!(ended("capture-discarded"), Some(LOST));
    assert_eq!(ended("something-else"), None);
}

#[test]
fn a_whole_dictation_on_the_real_transport_reports_ready_then_the_words_and_cancel_ends_it_with_nothing() {
    use super::super::{Cmd, Heard, Real, Transport};
    let dir = crate::tmp::Tmp::new("hex-whole");
    let (port, seen, thread) = stand_in(vec![(200, r#"{"id": 3, "ownerToken": "o"}"#, false), (200, r#"{"transcript": " keep the retry budget "}"#, false)]);
    let file = endpoint_file(&dir, port);
    let transport = Real { file: file.clone(), support: dir.to_path_buf() };
    assert_eq!(transport.presence(), Presence::Running);
    let (cmds, rx) = std::sync::mpsc::channel();
    cmds.send(Cmd::Stop).unwrap();
    let mut heard = Vec::new();
    transport.dictate(&rx, &mut |h| heard.push(h));
    thread.join().unwrap();
    assert_eq!(heard, [Heard::Ready, Heard::Words(" keep the retry budget ".into())]);
    assert_eq!(seen.lock().unwrap().len(), 2);
    // Cancelled before anything is said: Hex is told, and nothing is heard but that it listened.
    let (port, seen, thread) = stand_in(vec![(200, r#"{"id": 4, "ownerToken": "o"}"#, false), (200, "{}", false)]);
    let transport = Real { file: endpoint_file(&dir, port), support: dir.to_path_buf() };
    let (cmds, rx) = std::sync::mpsc::channel();
    cmds.send(Cmd::Cancel).unwrap();
    let mut heard = Vec::new();
    transport.dictate(&rx, &mut |h| heard.push(h));
    thread.join().unwrap();
    assert_eq!(heard, [Heard::Ready]);
    assert_eq!(seen.lock().unwrap()[1].line, "POST /dictations/4/cancel HTTP/1.1");
}

#[test]
fn with_no_hex_running_the_real_transport_fails_in_words_and_starts_nothing() {
    use super::super::{Fix, Heard, Real, Transport};
    let dir = crate::tmp::Tmp::new("hex-none");
    let transport = Real { file: dir.join("local-api.json"), support: dir.to_path_buf() };
    let (_cmds, rx) = std::sync::mpsc::channel();
    let mut heard = Vec::new();
    transport.dictate(&rx, &mut |h| heard.push(h));
    let [Heard::Failed(why)] = heard.as_slice() else { panic!("{heard:?}") };
    assert!(why.fix == Some(Fix::GetHex) || why.fix == Some(Fix::OpenHex), "{why:?}");
    assert!(why.hint().is_some());
}
