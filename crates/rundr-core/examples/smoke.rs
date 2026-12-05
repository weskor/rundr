//! Drives a real core end to end: connect, hello check, run, subscribe,
//! attach, echo, detach, kill, and a layout document write/read round-trip.
//!
//! `HC_SESSION=rundr-coreport cargo run -p rundr-core --example smoke`, then
//! `HC_SESSION=rundr-coreport hc server stop`. Refuses to run without
//! `HC_SESSION`: it writes a layout document into the core it talks to.

use anyhow::{Result, bail};
use rundr_core::hc::{self, Core, EventLines, Stream};
use rundr_core::layout::Axis;
use rundr_core::mirror::Document;
use rundr_core::mirror_sync::{self, Outcome, Work};
use rundr_core::model::{Model, Tab};
use serde_json::json;
use std::time::{Duration, Instant};

/// The next stream item within `wait`, polling: async-channel has no blocking receive with a timeout.
fn next(rx: &async_channel::Receiver<Stream>, wait: Duration) -> Option<Stream> {
    let end = Instant::now() + wait;
    loop {
        if let Ok(item) = rx.try_recv() {
            return Some(item);
        }
        if rx.is_closed() || Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn main() -> Result<()> {
    let Some(session) = std::env::var_os("HC_SESSION") else {
        bail!("set HC_SESSION (an isolated core session) so the smoke run never touches your own core");
    };
    println!("core binary: {}", rundr_core::core_bin::path().display());
    println!("session: {}", session.to_string_lossy());

    let core = Core::connect()?;
    println!("hello: {}", core.hello);
    match hc::check(&core.hello) {
        Ok(()) => println!("check(hello): ok (generation {}, core >= {})", hc::GENERATION, hc::core_min()),
        Err(m) => bail!("check(hello): {m:?}"),
    }

    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let address = core.run(vec![shell], None, json!({"smoke": "rundr-core"}), None)?;
    println!("run: terminal {address}");

    let (_channel, events, snapshot) = core.subscribe()?;
    let mut lines = EventLines::new(&snapshot);
    // Events that arrived since the snapshot (the new terminal) are applied if any are queued.
    while let Ok(Stream::Data(bytes)) = events.try_recv() {
        lines.push(&bytes);
    }
    let live = lines.live();
    for t in live["terminals"].as_array().into_iter().flatten() {
        println!("terminal {} state={} title={:?}", t["address"], t["state"], t["title"].as_str().unwrap_or_default());
    }

    let attached = core.attach(&address, 80, 24, json!({"fg": "#d0d0d0", "bg": "#101010", "cursor": "#ffffff"}))?;
    println!("attach: channel {} terminal {}", attached.channel, attached.terminal["address"]);
    core.input(attached.channel, b"echo hi\r");
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    // The shell echoes the typed line too, so look for `hi` on a line of its own.
    let found = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break false;
        }
        match next(&attached.stream, left) {
            Some(Stream::Data(bytes)) => {
                seen.extend_from_slice(&bytes);
                if String::from_utf8_lossy(&seen).lines().any(|l| l.trim_end() == "hi") {
                    break true;
                }
            }
            Some(Stream::Closed(why)) => bail!("stream closed: {why}"),
            Some(Stream::Lost) => bail!("lost the core"),
            None => break false,
        }
    };
    if !found {
        bail!("never saw `hi`; got {:?}", String::from_utf8_lossy(&seen));
    }
    println!("data: saw `hi` ({} bytes of output)", seen.len());
    core.detach(attached.channel);

    // Document round-trip: read this machine's document, write one holding the new terminal, read it back.
    let read = |core: &Core, version, write| match mirror_sync::round(core, Work { machine: String::new(), version, write }).1 {
        Outcome::Read(d, v) | Outcome::Written(d, v) | Outcome::Conflict(d, v) => Ok((d, v)),
        Outcome::Undecodable(e) | Outcome::Blocked(e) | Outcome::Unavailable(e) => bail!("doc round: {e}"),
    };
    let (doc, version) = read(&core, 0, None)?;
    println!("doc.get: version {version}, {} space(s)", doc.spaces.len());
    let mut model = Model::default();
    doc.replace(&mut model, None);
    while model.space("smoke").is_some() {
        model.remove_space("smoke");
    }
    // What the document held before (minus an earlier smoke run's space), to put back at the end.
    let before = Document::capture(&model, None);
    model.add_space("smoke", "smoke", "/tmp", Tab::new("t1", "main", "p1", &address));
    model.split("p1", Axis::Row, "p2", &address);
    read(&core, version, Some(Document::capture(&model, None)))?;
    let (back, version) = read(&core, 0, None)?;
    let mut parsed = Model::default();
    back.replace(&mut parsed, None);
    println!("doc.set -> doc.get: version {version}");
    for s in &parsed.spaces {
        println!("space {} {:?} folder={} machine={:?}", s.id, s.name(), s.folder, s.machine);
        for t in &s.tabs {
            let panes: Vec<_> = t.root.terminals().iter().map(|n| format!("{}={}", n.id, n.terminal().unwrap_or("?"))).collect();
            println!("  tab {} {:?} panes: {}", t.id, t.name(), panes.join(", "));
        }
    }
    if parsed.space("smoke").is_none_or(|s| s.tab("t1").is_none_or(|t| t.root.terminals().len() != 2)) {
        bail!("document did not round-trip");
    }

    // Put the document back as it was found.
    read(&core, version, Some(before))?;

    core.call("terminal.kill", json!({"terminal": address}))?;
    println!("kill: {address}");
    Ok(())
}
