//! `scripts/perf.sh`'s measurement of the automation engine (`rundr automation serve`): how long it takes from the start of its thread to being up on a core with its workspaces, and what it costs while it does nothing: CPU time and
//! wakeups over a window (10 s by default), by thread. The core is the fake core of the tests, in this process (the real command connects to a real herdr-core, which a measurement never touches); the engine's own
//! timings are its production ones (`Timing::default()`) and its clock the wall clock, so what it does when idle is what it does for a person. The fake core's threads are counted apart, as `other`.
//!
//!   RUNDR_HOME=DIR cargo run --release -p rundr-service --example measure -- [SECONDS] --measure-out FILE     writes one JSON object to FILE; the store goes in RUNDR_HOME (a folder the caller removes)

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rundr_automations::engine::{CoreFact, live};
use rundr_automations::lease::Version;
use rundr_core::fake::{self, Options};
use rundr_core::hc::Core;
use rundr_core::mirror::Document;
use rundr_core::model::{FolderInfo, Model, Tab};
use rundr_service::{Config, Connect, Kind, Log, Notifier, Probes, Programs, Timing};
use serde_json::{Value, json};

/// Says nothing to anyone; the engine's first lines are kept, with when they came, for the report.
struct Quiet(
    Instant,
    std::sync::Mutex<Vec<String>>,
    std::sync::Mutex<Vec<(&'static str, f64)>>,
);

impl Log for Quiet {
    fn line(&self, kind: &str, text: &str) {
        let ms = self.0.elapsed().as_secs_f64() * 1000.0;
        for (kind_of, word, name) in [
            ("core", "connected", "core_connected_ms"),
            ("layout", "workspace", "workspaces_known_ms"),
        ] {
            if kind == kind_of && text.contains(word) {
                self.2.lock().expect("the marks").push((name, ms));
            }
        }
        let mut lines = self.1.lock().expect("the lines");
        if lines.len() < 12 {
            lines.push(format!(
                "{:>7.1} ms  {kind} {}",
                self.0.elapsed().as_secs_f64() * 1000.0,
                rundr_service::log::plain(text, 100)
            ));
        }
    }
}

impl Notifier for Quiet {
    fn post(&self, _kind: Kind, _id: &str, _title: &str, _body: &str) {}
}

struct Stub(Arc<Core>);

impl Connect for Stub {
    fn listening(&self) -> Option<bool> {
        Some(true)
    }

    fn connect(&self) -> Result<Arc<Core>, String> {
        Ok(self.0.clone())
    }
}

fn shape(obj: &mut serde_json::Map<String, Value>) {
    let report = obj.remove("status").unwrap_or(Value::Null);
    obj.insert(
        "status".into(),
        report.get("state").cloned().unwrap_or(Value::Null),
    );
    obj.insert(
        "program".into(),
        json!({ "key": "claude", "name": "Claude Code", "agent": true, "shell": false }),
    );
    obj.insert("report".into(), report);
}

/// `(thread name, CPU ticks, voluntary context switches)` of every thread of this process: a wakeup is a switch the thread asked for by blocking.
fn threads() -> Vec<(String, u64, u64)> {
    let mut out = Vec::new();
    let Ok(dir) = std::fs::read_dir("/proc/self/task") else {
        return out;
    };
    for entry in dir.flatten() {
        let path = entry.path();
        let stat = std::fs::read_to_string(path.join("stat")).unwrap_or_default();
        let after = stat.rsplit_once(") ").map_or("", |(_, rest)| rest);
        let f: Vec<&str> = after.split_whitespace().collect();
        let ticks = f.get(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
            + f.get(12).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let name = std::fs::read_to_string(path.join("comm"))
            .unwrap_or_default()
            .trim()
            .to_owned();
        let switches = std::fs::read_to_string(path.join("status"))
            .unwrap_or_default()
            .lines()
            .find_map(|l| l.strip_prefix("voluntary_ctxt_switches:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        out.push((
            format!("{}:{}", name, entry.file_name().to_string_lossy()),
            ticks,
            switches,
        ));
    }
    out
}

fn main() {
    let calibration = rundr_perf::measure::calibrate();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let out_file = rundr_perf::out_file(&argv).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let secs: f64 = argv.first().and_then(|s| s.parse().ok()).unwrap_or(10.0);
    // The engine's store goes in the caller's own folder: nothing of this run is made in the system's temp folder.
    let home = std::env::var_os("RUNDR_HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            eprintln!("this measurement needs RUNDR_HOME at a temporary folder of the caller's: the engine's store goes there");
            std::process::exit(2);
        });
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    fake.add_terminal(
        "t1",
        &["claude"],
        "/work/rundr",
        json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }),
    );
    fake.report("t1", "claude-code", "idle");
    fake.add_terminal(
        "t2",
        &["claude"],
        "/work/herdr-core",
        json!({ "herdr.space": "sp2", "herdr.tab": "tab2" }),
    );
    fake.report("t2", "claude-code", "idle");
    let mut model = Model::default();
    model.add_space(
        "sp1",
        "rundr",
        "/work/rundr",
        Tab::new("tab1", "", "p1", "t1"),
    );
    model.add_space(
        "sp2",
        "herdr-core",
        "/work/herdr-core",
        Tab::new("tab2", "", "p2", "t2"),
    );
    fake.set_document(serde_json::to_value(Document::capture(&model, None)).expect("a document"));

    let base = home.to_string_lossy().into_owned();
    let probes = Probes {
        forge: Arc::new(|_, _| {
            Ok(rundr_service::forge::Reply {
                step: rundr_explain::forge::watch::Step::NoRequest,
                viewer: None,
            })
        }),
        git: Arc::new(|_| None),
        folder: Arc::new(move |cwd| {
            let top = format!("{base}{cwd}");
            let _ = std::fs::create_dir_all(&top);
            FolderInfo {
                repo: format!("{top}/.git"),
                top,
                branch: Some("main".into()),
                ..Default::default()
            }
        }),
    };
    let begun = Instant::now();
    let quiet = Arc::new(Quiet(begun, Default::default(), Default::default()));
    let config = Config {
        home: home.clone(),
        version: Version {
            semver: "0.0.0".into(),
            built: 1,
        },
        now: Arc::new(rundr_service::system_now),
        zone: "UTC".into(),
        connect: Arc::new(Stub(core)),
        log: quiet.clone(),
        notify: quiet.clone(),
        programs: Programs {
            shape,
            known: || vec![("claude".to_owned(), "Claude Code".to_owned())],
            // The engine starts nothing in this run; if it did, the fake core would run a harmless `sleep`, never an agent.
            run_argv: |_| Some(vec!["sleep".to_owned(), "30".to_owned()]),
            finish: |argv| argv,
        },
        probes,
        timing: Timing::default(),
        stop: Arc::new(AtomicBool::new(false)),
    };
    let dir = rundr_automations::lease::dir_of(
        rundr_automations::store::Store::at_home(&home).root(),
    );
    let handle = rundr_service::start(config);
    let ready = loop {
        let up = matches!(
            live::read(&dir).map(|s| s.engine.core),
            Some(CoreFact::Connected { .. })
        );
        let workspaces = std::fs::read_to_string(dir.join("workspaces.json"))
            .map(|t| t.matches("\"key\"").count())
            .unwrap_or(0);
        if up && workspaces >= 2 {
            break begun.elapsed();
        }
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "the engine did not come up: up={up}, workspaces={workspaces}"
        );
        std::thread::sleep(Duration::from_millis(2));
    };
    // Settled: what the engine does in its first moments (its first reads) is not idle.
    std::thread::sleep(Duration::from_secs(2));
    let before = threads();
    std::thread::sleep(Duration::from_secs_f64(secs));
    let after = threads();
    handle.stop();
    let hz = 100.0;
    let mut mine = (0.0, 0u64);
    let mut other = (0.0, 0u64);
    let mut by_thread = serde_json::Map::new();
    for (name, ticks, switches) in &after {
        let (t0, s0) = before
            .iter()
            .find(|(n, ..)| n == name)
            .map_or((0, 0), |(_, t, s)| (*t, *s));
        let (cpu, wakes) = ((*ticks - t0) as f64 * 1000.0 / hz, switches - s0);
        let own = name.starts_with("rundr-");
        let slot = if own { &mut mine } else { &mut other };
        slot.0 += cpu;
        slot.1 += wakes;
        if own || wakes > 0 {
            by_thread.insert(name.clone(), json!({ "cpu_ms": cpu, "wakeups": wakes }));
        }
    }
    let out = json!({
        "seconds": secs,
        "calibration_ms": calibration,
        "time_to_ready_ms": quiet.2.lock().expect("the marks").iter().find(|(n, _)| *n == "workspaces_known_ms").map_or(ready.as_secs_f64() * 1000.0, |(_, ms)| *ms),
        "marks": quiet.2.lock().expect("the marks").iter().map(|(n, ms)| (n.to_string(), json!(ms))).collect::<serde_json::Map<_, _>>(),
        "live_json_ms": ready.as_secs_f64() * 1000.0,
        "engine": { "cpu_ms": mine.0, "cpu_percent": mine.0 / (secs * 10.0), "wakeups": mine.1, "wakeups_per_s": mine.1 as f64 / secs },
        "fake_core": { "cpu_ms": other.0, "wakeups": other.1 },
        "threads": by_thread,
        "first_lines": quiet.1.lock().expect("the lines").clone(),
        "note": "the core is the fake core of the tests in this process; the engine's timings are its production ones",
    });
    if let Err(why) = rundr_perf::write_out(&out_file, &serde_json::to_string_pretty(&out).unwrap_or_default()) {
        eprintln!("{why}");
        std::process::exit(2);
    }
}
