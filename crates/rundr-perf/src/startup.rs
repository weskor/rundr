//! `rundr --measure-startup`: how long the window takes to be there, headless, against a core of our own. The real startup path runs (`init`, the settings and `ui.json` read, the first frame, the connection, the
//! terminals' listing and their attach, the layout the core holds) with the fake core of the tests (`rundr_core::fake`, in process: nothing of the person's core is reached and no program is started) and a
//! temporary `RUNDR_HOME` (required: nothing of a person's folder is read or written). It prints JSON: when each step happened (milliseconds from the start of `main`), the binary's size and the
//! memory in use at the end. What it does not measure: a real window's creation, the GPU's first present, a real core's connect time.
//!
//! The steps, in the order they come: `state_read` (the settings, the keys and `ui.json` are read and the state is made), `first_view_built`, `first_frame_drawn` (a frame, whatever it shows: the card that
//! says it is connecting when there is nothing saved), `first_content_frame` (the first frame that shows spaces: the window itself), `connected` (the core answered), `layout_applied` (the core's layout is in
//! the window), `terminals_listed`, and `first_complete_frame` (every terminal attached and showing what it printed).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Instant;

use rundr_core::fake::{self, Fake, Options};
use rundr_core::hc::Core;
use serde_json::{Value, json};

static T0: OnceLock<Instant> = OnceLock::new();
static MARKS: Mutex<Vec<(&'static str, f64)>> = Mutex::new(Vec::new());
static FAKE: OnceLock<Fake> = OnceLock::new();
/// Set by the window's poll when every terminal is attached and shows something: the next frame drawn is the first complete one.
static COMPLETE: AtomicBool = AtomicBool::new(false);
/// Set when a view with spaces in it was built: the next frame drawn is the first with content.
static CONTENT: AtomicBool = AtomicBool::new(false);

static SAVED: AtomicBool = AtomicBool::new(false);

/// The start of `main`; `saved`: the home it starts with holds a saved window.
pub fn begin(saved: bool) {
    let _ = T0.set(Instant::now());
    SAVED.store(saved, Ordering::Relaxed);
}

/// Whether this run is a `--measure-startup`.
pub fn measuring() -> bool {
    static ON: LazyLock<bool> =
        LazyLock::new(|| std::env::args().any(|a| a == "--measure-startup"));
    *ON
}

/// Notes that a step happened, the first time it does.
pub fn mark(name: &'static str) {
    if !measuring() {
        return;
    }
    let Some(t0) = T0.get() else { return };
    let mut marks = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    if !marks.iter().any(|(n, _)| *n == name) {
        marks.push((name, t0.elapsed().as_secs_f64() * 1000.0));
    }
}

/// What each terminal of the fake world has printed: a few coloured lines, as a shell or an agent leaves.
const SCREEN: &str = "\x1b[1m$ cargo test -p rundr\x1b[0m\r\n   Compiling rundr v0.0.0\r\n    Finished `test` profile in 4.2s\r\n\x1b[32mtest result: ok.\x1b[0m 38 passed\r\n$ ";

/// The core to connect to: the person's, or in a startup measurement the fake one with a small world in it (what the `waiting` scene has: two spaces, three tabs, four terminals, one agent that works and one that asks).
pub fn connect() -> anyhow::Result<Arc<Core>> {
    if !measuring() {
        return Core::connect();
    }
    // How long the core takes to answer. Ours answers at once; a real one does not, and the window is drawn before it does (`--connect-delay MS` says how long the first frame has to stand in).
    let args: Vec<String> = std::env::args().collect();
    if let Some(ms) = args
        .iter()
        .position(|a| a == "--connect-delay")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let (core, fake) = fake::start(Options::default())?;
    for (address, space, tab, cwd, title) in [
        (
            "t1",
            "sp1",
            "tab1",
            "/work/rundr",
            "Fix the failing palette test",
        ),
        (
            "t2",
            "sp2",
            "tab2",
            "/work/herdr-core",
            "Remove the old toast code",
        ),
        ("t3", "sp2", "tab3", "/work/herdr-core", "core"),
        ("t4", "sp2", "tab2", "/work/herdr-core", "cargo test"),
    ] {
        fake.add_terminal(
            address,
            &["/bin/zsh"],
            cwd,
            json!({ "herdr.space": space, "herdr.tab": tab, "herdr.title": title }),
        );
        fake.drive(address, SCREEN.as_bytes().to_vec(), |_| Vec::new());
    }
    fake.report("t1", "claude-code", "working");
    fake.report("t2", "claude-code", "blocked");
    fake.set_document(serde_json::to_value(world_document()).unwrap_or(Value::Null));
    let _ = FAKE.set(fake);
    Ok(core)
}

/// The layout the fake core holds: the spaces of the `waiting` scene.
fn world_document() -> rundr_core::mirror::Document {
    use rundr_core::model::{Model, Tab};
    let mut model = Model::default();
    model.add_space(
        "sp1",
        "rundr",
        "/work/rundr",
        Tab::new("tab1", "main", "p1", "t1"),
    );
    model.add_space(
        "sp2",
        "herdr-core",
        "/work/herdr-core",
        Tab::new("tab2", "main", "p2", "t2"),
    );
    model.add_tab("sp2", Tab::new("tab3", "build", "p3", "t3"));
    model.select_tab("tab2");
    rundr_core::mirror::Document::capture(&model, None)
}

/// The window's poll says whether it is complete now (the core's layout is in, every terminal is attached and has printed): the next frame drawn is the first complete one.
pub fn complete(ready: bool) {
    if !measuring() || !ready || COMPLETE.load(Ordering::Relaxed) {
        return;
    }
    mark("complete_ready");
    COMPLETE.store(true, Ordering::Relaxed);
}

/// A view with `spaces` spaces was built.
pub fn built(spaces: usize) {
    if !measuring() {
        return;
    }
    mark("first_view_built");
    if spaces > 0 {
        CONTENT.store(true, Ordering::Relaxed);
    }
}

/// A frame was drawn (`App::on_frame_encoded`).
pub fn drawn() {
    mark("first_frame_drawn");
    if CONTENT.load(Ordering::Relaxed) {
        mark("first_content_frame");
    }
    if COMPLETE.load(Ordering::Relaxed) {
        mark("first_complete_frame");
    }
}

fn rss_kb() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Milliseconds from the process's creation to the start of `main` (the kernel's start time, to a tick: 10 ms), where the system says it.
fn process_to_main() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after = stat.rsplit_once(')')?.1;
    let start_ticks: f64 = after.split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let since_start = uptime - start_ticks / CLK_TCK;
    let in_main = T0.get()?.elapsed().as_secs_f64();
    Some(((since_start - in_main) * 1000.0).max(0.0))
}

/// Clock ticks a second: 100 on Linux, where the system's own is read from `sysconf(_SC_CLK_TCK)` and has been 100 on every kernel built for desktops since 2.6.
const CLK_TCK: f64 = 100.0;

/// The JSON of a finished run, on stdout.
pub fn print(calibration_ms: f64, saved: bool) {
    let marks = MARKS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let get = |name: &str| {
        marks
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, t)| (t * 100.0).round() / 100.0)
    };
    let phases: serde_json::Map<String, Value> = marks
        .iter()
        .map(|(n, t)| ((*n).to_owned(), json!((t * 100.0).round() / 100.0)))
        .collect();
    let out = json!({
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "saved_window": saved,
        "measured": "from the start of main, headless, against the fake core and a temporary home; no window, no GPU present, no real core",
        "process_to_main_ms": process_to_main(),
        "phases_ms": phases,
        "first_frame_ms": get("first_frame_drawn"),
        "first_content_frame_ms": get("first_content_frame"),
        "first_complete_frame_ms": get("first_complete_frame"),
        "binary_bytes": std::env::current_exe().ok().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()),
        "rss_kb": rss_kb(),
        "calibration_ms": (calibration_ms * 1000.0).round() / 1000.0,
    });
    {
        use std::io::Write;
        let _ = writeln!(
            std::io::stdout(),
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_default()
        );
    }
}

/// The arguments rune reads for a startup run: headless, on the wall clock (`--realtime`: the app's own threads answer between frames, as in a window), a second and a quarter of 120 frames.
pub fn plan(argv: &[String]) -> Result<Vec<String>, String> {
    if std::env::var_os("RUNDR_HOME").is_none_or(|h| h.is_empty()) {
        return Err("--measure-startup needs RUNDR_HOME at a temporary folder: it writes the files a window writes".to_owned());
    }
    let mut args: Vec<String> = Vec::new();
    let mut skip = false;
    for a in argv {
        if std::mem::take(&mut skip) {
            continue;
        }
        match a.as_str() {
            "--measure-startup" => {}
            "--connect-delay" => skip = true,
            _ => args.push(a.clone()),
        }
    }
    args.extend(
        [
            "--realtime",
            "--frames",
            "150",
            "--fps",
            "120",
            "--size",
            "1280x800",
            "--scale",
            "2",
        ]
        .map(String::from),
    );
    Ok(args)
}

/// Whether the home this run started with had a saved window (`boot.json`, `app/src/boot`).
pub fn saved_window() -> bool {
    SAVED.load(Ordering::Relaxed)
}
