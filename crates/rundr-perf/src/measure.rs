//! `rundr --scene NAME --measure --measure-out FILE [--script FILE] [--frames N] [--per-frame]`: what a frame of a scene costs on the CPU, headless, as JSON in FILE (`--per-frame` adds one record per frame: which frames are the dear ones).
//!
//! It is rune's own headless run (the one `--scene … --snap` uses: the state is the scene's, no window, an offscreen GPU target) with a frame hook (`App::on_frame_encoded`) that reads, for each
//! frame, rune's phase clocks (`take_frame_phases`: view, commit, layout, text, paint, apply), the update and the encode times it reports, this thread's CPU clock and the thread's allocation
//! count (`procwatch`'s counting allocator, installed in `main.rs`). Frame 0 is reported apart (the cold frame: first layout, first shaping, every cache empty); frames 1.. are the warm
//! ones, as p50, p95 and max. A scene with a workload of its own (the app's `scenes::perf`) is driven by it when no `--script` is given, so every one of the `--frames` is a frame that did work.
//!
//! What it does **not** measure: the GPU. The frame ends at the submission of the renderer's commands to an offscreen target; presenting, scan-out and the GPU's own time are not in it. The budget
//! (`docs/architecture.md`, "Performance") is on this CPU-side work, and it is stated as a ratio to a calibration loop that runs in the same process, so a slower or busier machine does not fail it.

use rune::{FrameEncoded, PHASES, take_frame_phases, thread_cpu_ms};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// What a stress scene does while it is measured: how many frames, and the script that gives it its input (rune's `--script` JSON, `{ "t": seconds, "type": … }`).
pub struct Workload {
    pub frames: usize,
    pub script: fn(usize) -> String,
    /// The size of the window it wants, `WxH` in points (the grid scene needs room for 200 columns).
    pub size: Option<&'static str>,
}

/// What a run was asked for.
pub struct Plan {
    scene: String,
    frames: usize,
    size: String,
    scale: String,
    /// The script a scene's own workload wrote for this run, removed once the first frame has read it.
    script: Option<std::path::PathBuf>,
    /// The arguments rune reads: ours without `--measure`, with the defaults a measurement needs.
    rune_args: Vec<String>,
    /// Where the JSON goes (`--measure-out`); the scene's script is written beside it.
    out: std::path::PathBuf,
    calibration_before: f64,
    per_frame: bool,
}

/// The phases rune times, in the order of `take_frame_phases`.
const PHASE_NAMES: [&str; PHASES] = ["view", "commit", "layout", "text", "paint", "apply"];

/// Frames per virtual second: a 120 Hz display's. Only the virtual clock; the run is as fast as the CPU goes.
const FPS: f64 = 120.0;

fn value<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.iter()
        .position(|a| a == flag)
        .and_then(|i| argv.get(i + 1))
        .map(String::as_str)
}

/// The plan of a `--measure` run, from the arguments (without the program's name); `None` when the run is not one.
pub fn plan(
    argv: &[String],
    workload: fn(&str) -> Option<Workload>,
) -> Option<Result<Plan, String>> {
    if !argv.iter().any(|a| a == "--measure") {
        return None;
    }
    Some(plan_of(argv, workload))
}

fn plan_of(argv: &[String], workload: fn(&str) -> Option<Workload>) -> Result<Plan, String> {
    let scene = value(argv, "--scene")
        .ok_or("--measure needs --scene NAME (rundr --list-area --all lists them)")?
        .to_owned();
    let recipe = workload(&scene);
    let frames = match value(argv, "--frames") {
        Some(n) => n
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 2)
            .ok_or("--frames is a number of at least 2 (the first frame is the cold one)")?,
        None => recipe.as_ref().map_or(120, |r| r.frames),
    };
    let size = value(argv, "--size")
        .or(recipe.as_ref().and_then(|r| r.size))
        .unwrap_or("1280x800")
        .to_owned();
    let scale = value(argv, "--scale").unwrap_or("2").to_owned();
    let out = crate::out_file(argv)?;
    let mut rune_args: Vec<String> = Vec::new();
    let mut skip = false;
    for (i, a) in argv.iter().enumerate() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match a.as_str() {
            "--measure" | "--per-frame" => {}
            "--measure-out" => skip = true,
            // Replaced below, whatever the caller said, so the numbers do not depend on where they were typed.
            "--frames" | "--fps" | "--size" | "--scale" => skip = argv.get(i + 1).is_some(),
            _ => rune_args.push(a.clone()),
        }
    }
    let mut script = None;
    if value(argv, "--script").is_none()
        && let Some(r) = recipe
    {
        let path = crate::beside(&out, ".script");
        std::fs::write(&path, (r.script)(frames))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        rune_args.extend(["--script".to_owned(), path.display().to_string()]);
        script = Some(path);
    }
    rune_args.extend([
        "--frames".into(),
        frames.to_string(),
        "--fps".into(),
        FPS.to_string(),
        "--size".into(),
        size.clone(),
        "--scale".into(),
        scale.clone(),
    ]);
    Ok(Plan {
        scene,
        frames,
        size,
        scale,
        script,
        rune_args,
        out,
        calibration_before: calibrate(),
        per_frame: argv.iter().any(|a| a == "--per-frame"),
    })
}

impl Plan {
    /// The arguments rune reads.
    pub fn rune_args(&self) -> Vec<String> {
        self.rune_args.clone()
    }

    /// The hook that reads each frame, and the report it fills: [`Report::print`] after the run.
    pub fn hook(&mut self) -> (impl FnMut(&FrameEncoded) + 'static, Report) {
        let samples: Rc<RefCell<Vec<Sample>>> = Rc::default();
        let report = Report {
            out: self.out.clone(),
            plan_scene: self.scene.clone(),
            frames: self.frames,
            size: self.size.clone(),
            scale: self.scale.clone(),
            before: self.calibration_before,
            per_frame: self.per_frame,
            samples: samples.clone(),
        };
        let script = self.script.take();
        let mut last = (thread_cpu_ms(), procwatch::alloc::thread_allocations());
        let hook = move |f: &FrameEncoded| {
            if let Some(path) = &script {
                // Read by now: frame 0 is drawn.
                std::fs::remove_file(path).ok();
            }
            let cpu = thread_cpu_ms();
            let allocs = procwatch::alloc::thread_allocations();
            let phases = take_frame_phases();
            let mut s = Sample {
                cpu_ms: cpu - last.0,
                update_ms: f.update_ms().unwrap_or(0.0),
                encode_ms: f.encode_ms().unwrap_or(0.0),
                allocs: allocs.saturating_sub(last.1),
                phases_wall: [0.0; PHASES],
                phases_cpu: [0.0; PHASES],
            };
            s.phases_wall.copy_from_slice(&phases[..PHASES]);
            s.phases_cpu.copy_from_slice(&phases[PHASES..]);
            samples.borrow_mut().push(s);
            last = (thread_cpu_ms(), procwatch::alloc::thread_allocations());
        };
        (hook, report)
    }
}

struct Sample {
    /// This thread's CPU time from the previous frame's report to this one's: the script's events, the update and the encode. Not the wait for the GPU, not a preemption.
    cpu_ms: f64,
    update_ms: f64,
    encode_ms: f64,
    allocs: u64,
    phases_wall: [f64; PHASES],
    phases_cpu: [f64; PHASES],
}

/// What the hook gathered.
pub struct Report {
    plan_scene: String,
    frames: usize,
    size: String,
    scale: String,
    before: f64,
    per_frame: bool,
    samples: Rc<RefCell<Vec<Sample>>>,
    out: std::path::PathBuf,
}

/// Nearest-rank percentile of `sorted`.
pub fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn stat(values: impl Iterator<Item = f64>) -> Value {
    let mut v: Vec<f64> = values.collect();
    v.sort_by(f64::total_cmp);
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    json!({ "p50": r(pct(&v, 0.5)), "p95": r(pct(&v, 0.95)), "max": r(pct(&v, 1.0)) })
}

impl Report {
    /// Writes the JSON of the run to the `--measure-out` file.
    pub fn print(&self) -> Result<(), String> {
        let samples = self.samples.borrow();
        let calibration = calibrate();
        // The calibration before and after the frames, the lower: the machine at its quietest in the run.
        let unit = self.before.min(calibration);
        let warm = samples.get(1..).unwrap_or_default();
        let r = |x: f64| (x * 1000.0).round() / 1000.0;
        let phases = |wall: bool| -> Value {
            let mut m = serde_json::Map::new();
            for (i, name) in PHASE_NAMES.iter().enumerate() {
                m.insert(
                    (*name).to_owned(),
                    stat(warm.iter().map(|s| {
                        if wall {
                            s.phases_wall[i]
                        } else {
                            s.phases_cpu[i]
                        }
                    })),
                );
            }
            Value::Object(m)
        };
        let cpu = stat(warm.iter().map(|s| s.cpu_ms));
        let ratio = |k: &str| r(cpu[k].as_f64().unwrap_or(0.0) / unit);
        let cold = samples.first().map(|s| {
            json!({
                "update_ms": r(s.update_ms), "encode_ms": r(s.encode_ms), "allocations": s.allocs,
                "phases_ms": PHASE_NAMES.iter().enumerate().map(|(i, n)| ((*n).to_owned(), json!(r(s.phases_wall[i])))).collect::<serde_json::Map<_, _>>(),
            })
        });
        let mut out = json!({
            "scene": self.plan_scene,
            "frames": self.frames,
            "warm_frames": warm.len(),
            "size": self.size,
            "scale": self.scale,
            "build": if cfg!(debug_assertions) { "debug" } else { "release" },
            "measured": "CPU work of a frame: the script's input, update (poll, view, commit, layout, text, paint) and the encode of the renderer's commands into an offscreen target. The GPU, presenting and scan-out are not measured.",
            "cold": cold,
            "warm": {
                "cpu_ms": cpu,
                "update_ms": stat(warm.iter().map(|s| s.update_ms)),
                "encode_ms": stat(warm.iter().map(|s| s.encode_ms)),
                "allocations": stat(warm.iter().map(|s| s.allocs as f64)),
                "phases_ms": phases(true),
                "phases_cpu_ms": phases(false),
            },
            "calibration_ms": r(unit),
            "ratio": { "p50": ratio("p50"), "p95": ratio("p95"), "max": ratio("max") },
        });
        if self.per_frame {
            // One record per frame, frame 0 (the cold one) first: the cpu milliseconds, the allocations and the CPU milliseconds of each phase (commit and layout include their nested phases).
            let frames: Vec<Value> = samples
                .iter()
                .enumerate()
                .map(|(k, s)| {
                    let phases: serde_json::Map<String, Value> = PHASE_NAMES.iter().enumerate().map(|(i, n)| ((*n).to_owned(), json!(r(s.phases_cpu[i])))).collect();
                    json!({ "k": k, "cpu_ms": r(s.cpu_ms), "encode_ms": r(s.encode_ms), "allocations": s.allocs, "phases_cpu_ms": phases })
                })
                .collect();
            out["frames"] = Value::Array(frames);
        }
        crate::write_out(&self.out, &serde_json::to_string_pretty(&out).unwrap_or_default())
    }
}

/// One unit of work like a frame's: many small allocations, strings formatted and compared, a tree walked, a sort. About a millisecond in a release build.
fn unit() -> u64 {
    #[derive(Clone)]
    struct Node {
        name: String,
        kids: Vec<Node>,
        w: f32,
    }
    fn build(depth: u32, seed: u32) -> Node {
        Node {
            name: format!("node-{depth}-{seed}"),
            w: (seed % 97) as f32,
            kids: if depth == 0 {
                Vec::new()
            } else {
                (0..4)
                    .map(|k| build(depth - 1, seed.wrapping_mul(31).wrapping_add(k)))
                    .collect()
            },
        }
    }
    fn walk(n: &Node, h: &mut u64) -> f32 {
        for b in n.name.bytes() {
            *h = h.rotate_left(5) ^ u64::from(b);
        }
        n.w + n.kids.iter().map(|k| walk(k, h)).sum::<f32>() * 0.5
    }
    let tree = build(5, 7);
    let mut h = 0u64;
    let w = walk(&tree, &mut h);
    let mut names: Vec<String> = (0..1500u32)
        .map(|i| format!("row {} {}", i.wrapping_mul(2_654_435_761) % 9973, i))
        .collect();
    names.sort();
    names.dedup();
    h ^ names.len() as u64 ^ w.to_bits() as u64
}

/// This thread's CPU time for [`unit`], in milliseconds: the lowest of several runs, so a preemption in one of them does not count.
pub fn calibrate() -> f64 {
    let mut best = f64::MAX;
    for _ in 0..9 {
        let t0 = thread_cpu_ms();
        std::hint::black_box(unit());
        best = best.min(thread_cpu_ms() - t0);
    }
    best.max(1e-6)
}
