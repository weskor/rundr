//! The engine's side of its command socket: one thread accepts, one thread for each connection reads a line, hands it to the host loop and writes the answer. The host loop is the only thing that touches the
//! engine; a connection is a way to ask it ([`Msg::Request`]).

use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use rundr_automations::ipc::{self, Answer, Request};

use crate::run::Msg;

/// How long a connection waits for the host loop to answer before it says it did not (a command takes microseconds; a loop that is stuck is worth saying).
const ANSWER_WITHIN: Duration = Duration::from_secs(60);

/// Accepts connections until `closing` is set (the engine connects to its own socket once to wake this up).
pub(crate) fn serve(listener: UnixListener, tx: Sender<Msg>, closing: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new().name("rundr-socket".into()).spawn(move || {
        for stream in listener.incoming() {
            if closing.load(Ordering::SeqCst) {
                return;
            }
            let Ok(stream) = stream else { continue };
            let tx = tx.clone();
            let _ = std::thread::Builder::new().name("rundr-conn".into()).spawn(move || connection(stream, tx));
        }
    });
}

fn connection(stream: UnixStream, tx: Sender<Msg>) {
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut writer = stream;
    let _ = writer.set_write_timeout(Some(Duration::from_secs(10)));
    while let Ok(Some(line)) = ipc::read_line(&mut reader) {
        let answer = match serde_json::from_str::<Request>(&line) {
            Ok(request) => {
                let (reply, wait) = mpsc::channel();
                if tx.send(Msg::Request { ask: request.ask, reply }).is_err() {
                    return;
                }
                match wait.recv_timeout(ANSWER_WITHIN) {
                    Ok(a) => Answer { id: request.id, ..a },
                    Err(_) => Answer::failed(request.id, "the engine did not answer in time"),
                }
            }
            Err(e) => Answer::failed(0, format!("not a request: {e}")),
        };
        let Ok(mut text) = serde_json::to_string(&answer) else { return };
        text.push('\n');
        if writer.write_all(text.as_bytes()).is_err() {
            return;
        }
    }
}
