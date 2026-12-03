//! Does the fake core do what a real herdr-core does for `terminal.send`, `terminal.wait`, `terminal.read`, `terminal.label` and a template run? The same scenarios run against either, and each prints
//! one line of what a caller can see (the answer's fields, the kind of each refusal, the bytes the program was typed, the timing to the nearest half second). The two outputs are compared:
//!
//! ```text
//! a script that builds this, runs it against the fake and against an isolated real core (its own HOME, XDG_* and config) and diffs the two
//! ```
//!
//! `--real` talks to the core of the environment and refuses to unless that core is an isolated one (`XDG_RUNTIME_DIR` or `HC_SESSION` set): it starts programs and types into them. The real core's
//! programs are the lab's stand-in agent (`LAB_AGENT`, `LAB_LOG`: it reports itself over OSC 7501 like a real agent and logs the bytes it is typed, in hex).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use rundr_core::calls::{If, SendOptions, Start, WaitOptions};
use rundr_core::fake::{self, Fake, Options, TemplateFile, Timing};
use rundr_core::hc::Core;
use serde_json::json;

/// What the stand-in agent is like.
#[derive(Clone, Copy)]
enum Kind {
    /// Reports idle; a submitted line starts a turn of this many seconds.
    Idle(f64),
    /// Reports blocked on a permission.
    Blocked,
    /// Never reports.
    Silent,
}

struct World {
    count: std::cell::Cell<usize>,
    core: Arc<Core>,
    fake: Option<Fake>,
    log: Option<String>,
    agent: String,
}

fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace('\u{1b}', "\\e").replace('\r', "\\r").replace('\n', "\\n").replace('\u{3}', "^C")
}

impl World {
    /// A terminal with the stand-in agent behind it.
    fn agent(&self, kind: Kind) -> Result<String> {
        match &self.fake {
            Some(fake) => {
                self.count.set(self.count.get() + 1);
                let address = format!("t{}", self.count.get());
                fake.add_terminal(&address, &["labagent"], "/var/tmp", json!({}));
                fake.paint(&address, b"\x1b[?2004hlabagent ready\r\n> ".to_vec());
                let turn_secs = match kind {
                    Kind::Idle(secs) => Some(secs),
                    Kind::Blocked => Some(0.3),
                    Kind::Silent => None,
                };
                match kind {
                    Kind::Idle(_) => fake.report(&address, "labagent", "idle"),
                    Kind::Blocked => fake.block(&address, "labagent", "permission"),
                    Kind::Silent => {}
                }
                if let Some(secs) = turn_secs {
                    // The stand-in agent's behaviour: a line submitted outside a bracketed paste starts a turn of `secs` seconds (working, then idle).
                    let (handle, a) = (fake.clone(), address.clone());
                    fake.drive(&address, b"\x1b[?2004hlabagent ready\r\n> ".to_vec(), move |bytes| {
                        let text = String::from_utf8_lossy(bytes).into_owned();
                        let outside = text.split("\u{1b}[200~").enumerate().map(|(i, p)| if i == 0 { p.to_owned() } else { p.split("\u{1b}[201~").nth(1).unwrap_or("").to_owned() }).collect::<String>();
                        if outside.contains('\r') {
                            let (handle, a) = (handle.clone(), a.clone());
                            std::thread::spawn(move || {
                                handle.report(&a, "labagent", "working");
                                std::thread::sleep(Duration::from_secs_f64(secs));
                                handle.report(&a, "labagent", "idle");
                            });
                        }
                        Vec::new()
                    });
                }
                Ok(address)
            }
            None => {
                let mut argv = vec![self.agent.clone(), "paste".into()];
                match kind {
                    Kind::Idle(secs) => argv.extend(["report".to_owned(), format!("work={secs}")]),
                    Kind::Blocked => argv.extend(["block".to_owned(), "work=0.3".to_owned()]),
                    Kind::Silent => {}
                }
                let address = self.core.run(argv, Some("/var/tmp".into()), json!({}), None)?;
                std::thread::sleep(Duration::from_millis(1200));
                Ok(address)
            }
        }
    }

    /// Every byte the program of `address` was typed, in order.
    fn typed(&self, address: &str) -> Vec<u8> {
        match (&self.fake, &self.log) {
            (Some(fake), _) => fake.typed(address),
            (None, Some(log)) => {
                std::thread::sleep(Duration::from_millis(400));
                let text = std::fs::read_to_string(log).unwrap_or_default();
                let mut out = Vec::new();
                for line in text.lines() {
                    let mut parts = line.splitn(4, ' ');
                    let (_time, who, what, rest) = (parts.next(), parts.next(), parts.next(), parts.next());
                    if who == Some(address) && what == Some("HEX") {
                        let h = rest.unwrap_or_default();
                        out.extend((0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()));
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

/// How long a send waited, as a class (the real core is within a second of its quiet pause, never more; see `lab/exp6.out`): `took` is the whole call, `person` when the person's last key came.
fn waited(took: Duration, person: Duration) -> &'static str {
    if took >= Duration::from_secs(5) {
        "the draft wait"
    } else if took.saturating_sub(person) < Duration::from_millis(1500) {
        "under 1.5 s after the person's last key"
    } else {
        "longer than that"
    }
}

fn main() -> Result<()> {
    let real = std::env::args().any(|a| a == "--real");
    let (core, fake, log, agent) = if real {
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() && std::env::var_os("HC_SESSION").is_none() {
            bail!("--real types into programs of the core it connects to: run it with an isolated core (XDG_RUNTIME_DIR or HC_SESSION set), never your own");
        }
        (Core::connect()?, None, Some(std::env::var("LAB_LOG")?), std::env::var("LAB_AGENT")?)
    } else {
        // The real core's constants, as the lab's config sets them (`draft_wait = 6`).
        let timing = Timing { draft_wait: Duration::from_secs(6), ..Timing::REAL };
        let template = TemplateFile { name: "labrev".into(), description: "a lab reviewer".into(), command: "printf '\\033[?2004hREADY\\r\\n'; sleep 30".into(), body: "You are the lab reviewer. Be brief.".into() };
        let (core, fake) = fake::start(Options { timing, templates: vec![template], ready: "READY".into(), report: Some("labagent".into()), ..Options::default() })?;
        (core, Some(fake), None, String::new())
    };
    let w = World { count: std::cell::Cell::new(0), core, fake, log, agent };
    let put = |name: &str, line: String| println!("{name}: {line}");
    let kinds = |e: &rundr_core::calls::CoreError| e.kind().map_or_else(|| format!("{e}"), |k| format!("{k:?}"));
    let result = |r: Result<rundr_core::calls::SendResult, rundr_core::calls::CoreError>| match r {
        Ok(s) => format!("ok status={:?} started={:?} turn={}", s.status, s.started, s.turn),
        Err(e) => format!("refused {}", kinds(&e)),
    };

    // 1. an idle agent that asked for bracketed paste; control characters, a paste end, a newline in the text.
    let a = w.agent(Kind::Idle(1.0))?;
    put("idle, if idle, text with a newline and controls", result(w.core.send(&a, "line1\nline2\r\u{3}x\u{1b}[31mred\u{1b}[201~tail", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() })));
    put("  typed", show(&w.typed(&a)));
    std::thread::sleep(Duration::from_millis(1500));
    // 2. working
    w.core.send(&a, "go", &SendOptions::default())?;
    std::thread::sleep(Duration::from_millis(500));
    put("working, if idle", result(w.core.send(&a, "x", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() })));
    put("working, if working", result(w.core.send(&a, "x", &SendOptions { only_if: Some(If::Working), ..SendOptions::default() })));
    std::thread::sleep(Duration::from_millis(1500));
    // 3. silent
    let s = w.agent(Kind::Silent)?;
    put("silent, plain", result(w.core.send(&s, "hi", &SendOptions::default())));
    put("silent, if idle", result(w.core.send(&s, "hi", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() })));
    put("silent, if working", result(w.core.send(&s, "hi", &SendOptions { only_if: Some(If::Working), ..SendOptions::default() })));
    // 4. blocked
    let b = w.agent(Kind::Blocked)?;
    put("blocked, plain", result(w.core.send(&b, "x", &SendOptions::default())));
    put("blocked, if idle", result(w.core.send(&b, "x", &SendOptions { only_if: Some(If::Idle), ..SendOptions::default() })));
    put("blocked, if working", result(w.core.send(&b, "x", &SendOptions { only_if: Some(If::Working), ..SendOptions::default() })));
    put("blocked, force", result(w.core.send(&b, "forced", &SendOptions { force: true, ..SendOptions::default() })));
    // 5. errors
    put("no such terminal", result(w.core.send("t999", "x", &SendOptions::default())));
    put("no such machine", result(w.core.send("nomachine/t1", "x", &SendOptions::default())));
    w.core.call("terminal.kill", json!({ "terminal": s }))?;
    std::thread::sleep(Duration::from_millis(500));
    put("finished", result(w.core.send(&s, "x", &SendOptions::default())));
    // 6. the person's draft
    let person = |address: &str| -> Result<u32> {
        let viewer = w.core.attach(address, 100, 30, json!({ "fg": "#ffffff", "bg": "#000000", "cursor": "#ffffff" }))?;
        std::thread::sleep(Duration::from_millis(300));
        Ok(viewer.channel)
    };
    let timed = |address: &str, text: &str, keys_after: Option<(Duration, &'static [u8], u32)>| -> (String, Duration) {
        let begun = Instant::now();
        let core = w.core.clone();
        let (address, text) = (address.to_owned(), text.to_owned());
        let worker = std::thread::spawn(move || core.send(&address, &text, &SendOptions::default()));
        if let Some((after, keys, channel)) = keys_after {
            std::thread::sleep(after);
            w.core.input(channel, keys);
        }
        let r = worker.join().expect("the send ran");
        (result(r), begun.elapsed())
    };
    let d = w.agent(Kind::Idle(0.2))?;
    let ch = person(&d)?;
    w.core.input(ch, b"abc");
    let (r, took) = timed(&d, "AUTO-A", Some((Duration::from_secs(2), b"\r", ch)));
    put("draft, person presses Enter after 2 s", format!("{r}; waited {}", waited(took, Duration::from_secs(2))));
    put("  typed", show(&w.typed(&d)));
    let e = w.agent(Kind::Idle(0.2))?;
    let che = person(&e)?;
    w.core.input(che, b"abc");
    let (r, took) = timed(&e, "AUTO-B", None);
    put("draft left alone (draft_wait 6 s)", format!("{r}; waited {}", waited(took, Duration::ZERO)));
    let f = w.agent(Kind::Idle(0.2))?;
    let chf = person(&f)?;
    w.core.input(chf, b"abc");
    let (r, took) = timed(&f, "AUTO-C", Some((Duration::from_secs(2), b"\x03", chf)));
    put("draft, person clears it with Ctrl-C after 2 s", format!("{r}; waited {}", waited(took, Duration::from_secs(2))));
    let g = w.agent(Kind::Idle(0.2))?;
    let chg = person(&g)?;
    w.core.input(chg, b"q\r");
    let (r, took) = timed(&g, "AUTO-D", None);
    put("no draft, person's Enter just now (quiet pause)", format!("{r}; waited {}", waited(took, Duration::ZERO)));
    let h = w.agent(Kind::Idle(0.2))?;
    let chh = person(&h)?;
    let (r, took) = timed(&h, "AUTO-E", Some((Duration::from_millis(100), b"Z", chh)));
    put("person types Z during the delivery", format!("{r}; waited {}", waited(took, Duration::from_millis(100))));
    put("  typed", show(&w.typed(&h)));
    // 7. wait
    let i = w.agent(Kind::Idle(2.0))?;
    let r = w.core.send(&i, "go", &SendOptions { wait: true, timeout: Some(10.0), ..SendOptions::default() })?;
    let wait = r.wait.map(|x| format!("ended={} reason={} status={:?} turn={}", x.ended, x.reason, x.status, x.turn));
    put("send with wait", format!("status={:?} started={:?} {}", r.status, r.started, wait.unwrap_or_default()));
    let j = w.agent(Kind::Idle(5.0))?;
    let r = w.core.send(&j, "go", &SendOptions { wait: true, timeout: Some(1.5), ..SendOptions::default() })?;
    let wait = r.wait.map(|x| format!("ended={} reason={} status={:?}", x.ended, x.reason, x.status));
    put("send with wait, shorter than the turn", wait.unwrap_or_default());
    let silent = w.agent(Kind::Silent)?;
    let x = w.core.wait(&silent, &WaitOptions { timeout: Some(1.0), ..WaitOptions::default() })?;
    put("wait on a program that never reported", format!("ended={} reason={} status={:?}", x.ended, x.reason, x.status));
    let k = w.agent(Kind::Idle(1.0))?;
    let x = w.core.wait(&k, &WaitOptions { timeout: Some(1.0), ..WaitOptions::default() })?;
    put("wait on an idle agent", format!("ended={} reason={} status={:?}", x.ended, x.reason, x.status));
    // 8. label, read
    let rec = w.core.label(&k, &[("rundr.main", "1"), ("x", "y")])?;
    put("label", format!("{}", rec["labels"]));
    let rec = w.core.label(&k, &[("rundr.main", "")])?;
    put("label removed", format!("{}", rec["labels"]));
    put("label on a gone terminal", w.core.label("t999", &[("a", "b")]).map_or_else(|e| kinds(&e), |_| "ok".into()));
    put("get", format!("{}", w.core.get(&k)?["address"] == k.as_str()));
    // 9. a template run
    let templates = w.core.templates()?;
    put("templates", format!("{:?}", templates.iter().filter(|t| t.name == "labrev").map(|t| (t.name.clone(), t.description.clone())).collect::<Vec<_>>()));
    let started = w.core.run_template("labrev", "check the thing", Start { cwd: Some("/var/tmp".into()), labels: [("rundr.automation".to_owned(), "auto-1".to_owned())].into(), no_notify: true, ..Start::default() })?;
    let first = started.first_message.unwrap_or_default();
    put("template run", format!("template={:?} first sent={}", started.template, first.sent));
    put("  record", format!("labels={} notify={} parent={}", started.record["labels"], started.record["notify"], started.record["parent"]));
    put("  typed", show(&w.typed(&started.address)));
    if real {
        eprintln!("(real core {})", w.core.version());
    }
    Ok(())
}
