#!/usr/bin/env node
// The table of a perf run and the verdict against scripts/perf/budgets.json. Reads <dir>/<scene>.<n>.json (`rundr --scene NAME --measure --per-frame`) and <dir>/startup.<n>.json (`rundr --measure-startup`).
//
// A scene is measured in several runs (processes) of the same script, so frame k is the same work in each. A FRAME costs the second lowest of its runs: a preemption, a cold cache or a clock that
// stepped only ever add time, so the low end is the work, and the second lowest keeps one run that skipped something (a first frame that came cheap) from deciding the scene's max. The scene's p50, p95 and max
// are those of the frames so made; the calibration is the lowest of the runs'. Reading a scene's runs whole (an old directory with no per-frame records) falls back to the lowest of each run's own
// figures. A figure is held as a RATIO to the calibration loop (ms of the figure / ms of the loop): a slower or busier machine
// moves both. The budget is the target in milliseconds (frame: p95 4 ms, max 8.3 ms; startup: 150 ms to the first frame, 400 ms to the first complete one) divided by the calibration of the
// machine the budget was set on (`calibration_ms`), unless the scene has a ceiling (its real number, with the reason it cannot meet the target): a ratchet that --update only lowers.
//
//   node scripts/perf/report.mjs DIR [--update [--reason WORDS]]     --reason: why a scene that is newly over its target cannot meet it (a ceiling without a reason is not written)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const budgetsPath = path.join(here, 'budgets.json');
const args = process.argv.slice(2);
const dir = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--reason');
const update = args.includes('--update');
const reasonAt = args.indexOf('--reason');
const reason = reasonAt >= 0 ? args[reasonAt + 1] : '';
const unexplained = [];
if (!dir) {
  console.error('usage: report.mjs DIR [--update]');
  process.exit(2);
}
const budgets = JSON.parse(fs.readFileSync(budgetsPath, 'utf8'));
const cal = budgets.calibration_ms;
const r3 = (x) => Math.round(x * 1000) / 1000;

const files = fs.readdirSync(dir).filter((f) => f.endsWith('.json'));
const byScene = new Map();
for (const f of files) {
  const m = f.match(/^(.*)\.(\d+)\.json$/);
  if (!m) continue;
  let d;
  try {
    d = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8'));
  } catch {
    continue;
  }
  if (!byScene.has(m[1])) byScene.set(m[1], []);
  byScene.get(m[1]).push(d);
}

const rows = [];
let failed = false;
const lowest = (runs, pick) => runs.map(pick).reduce((a, b) => (b < a ? b : a), Infinity);
/** Nearest-rank percentile of `sorted` (the run's own, `crates/rundr-perf/src/measure.rs` `pct`). */
const pct = (sorted, p) => sorted[Math.round((sorted.length - 1) * p)];
/** The second lowest of `xs` (the lowest where there is one): see [`framesOf`]. */
const second = (xs) => [...xs].sort((a, b) => a - b)[Math.min(1, xs.length - 1)];
/** The warm frames of a scene's runs, each frame at the second lowest of the runs; none when a run has no per-frame record or the runs do not have the same frames. */
function framesOf(runs) {
  const n = runs[0].frames?.length;
  if (!n || n < 2 || !runs.every((d) => d.frames?.length === n)) return null;
  const cpu = [];
  const allocs = [];
  for (let k = 1; k < n; k++) {
    cpu.push(second(runs.map((d) => d.frames[k].cpu_ms)));
    allocs.push(second(runs.map((d) => d.frames[k].allocations)));
  }
  cpu.sort((a, b) => a - b);
  allocs.sort((a, b) => a - b);
  return { unit: lowest(runs, (d) => d.calibration_ms), ms: { p50: pct(cpu, 0.5), p95: pct(cpu, 0.95), max: pct(cpu, 1) }, allocs: pct(allocs, 0.95) };
}
const next = JSON.parse(JSON.stringify(budgets));
next.ceilings ??= {};

for (const [scene, runs] of [...byScene].sort()) {
  if (scene === 'startup' || scene === 'engine') continue;
  const perFrame = framesOf(runs);
  const ratio = (k) => (perFrame ? perFrame.ms[k] / perFrame.unit : lowest(runs, (d) => d.ratio[k]));
  const ms = (k) => (perFrame ? perFrame.ms[k] : lowest(runs, (d) => d.warm.cpu_ms[k]));
  const ceil = budgets.ceilings?.[scene];
  const limit = { p95: ceil?.p95 ?? budgets.frame.p95_ms / cal, max: ceil?.max ?? budgets.frame.max_ms / cal };
  const got = { p95: ratio('p95'), max: ratio('max') };
  const over = got.p95 > limit.p95 || got.max > limit.max;
  failed ||= over;
  const meets = got.p95 <= budgets.frame.p95_ms / cal && got.max <= budgets.frame.max_ms / cal;
  rows.push({
    scene,
    cold: lowest(runs, (d) => d.cold.update_ms + d.cold.encode_ms),
    p50: ms('p50'), p95: ms('p95'), max: ms('max'),
    allocs: perFrame ? perFrame.allocs : lowest(runs, (d) => d.warm.allocations.p95),
    got, limit, over, ceil: !!ceil, meets,
    calibration: lowest(runs, (d) => d.calibration_ms),
  });
  // The ratchet: a ceiling is lowered to what the scene now does, and dropped when the target is met; a scene over its target with no ceiling is added at its number.
  if (update) {
    if (meets) delete next.ceilings[scene];
    else if (!ceil) {
      if (reason) next.ceilings[scene] = { p95: r3(got.p95 * 1.1), max: r3(got.max * 1.1), reason };
      else unexplained.push(scene);
    }
    else next.ceilings[scene] = { ...ceil, p95: Math.min(ceil.p95, r3(got.p95 * 1.1)), max: Math.min(ceil.max, r3(got.max * 1.1)) };
  }
}

const pad = (s, n) => String(s).padEnd(n);
const num = (x, n = 7) => String(typeof x === 'number' ? x.toFixed(3) : x).padStart(n);
console.log('| scene | cold ms | p50 | p95 | max (CPU ms) | allocs p95 | ratio p95 / budget | ratio max / budget | margin | verdict |');
console.log('|---|---:|---:|---:|---:|---:|---:|---:|---:|---|');
for (const r of rows) {
  const verdict = r.over ? 'OVER' : r.ceil ? 'ok (ceiling)' : 'ok';
  const margin = Math.min(1 - r.got.p95 / r.limit.p95, 1 - r.got.max / r.limit.max) * 100;
  console.log(`| ${r.scene} | ${r.cold.toFixed(1)} | ${r.p50.toFixed(3)} | ${r.p95.toFixed(3)} | ${r.max.toFixed(3)} | ${Math.round(r.allocs)} | ${r.got.p95.toFixed(2)} / ${r.limit.p95.toFixed(2)} | ${r.got.max.toFixed(2)} / ${r.limit.max.toFixed(2)} | ${margin.toFixed(1)} % | ${verdict} |`);
}
if (rows.length) console.log(`\ncalibration loop on this run: ${rows.map((r) => r.calibration).sort((a, b) => a - b)[0].toFixed(3)} ms (budgets were set at ${cal} ms); frame target p95 ${budgets.frame.p95_ms} ms, max ${budgets.frame.max_ms} ms`);

const startup = byScene.get('startup');
if (startup?.length) {
  const k = (f) => lowest(startup, f);
  const first = k((d) => d.first_frame_ms);
  const complete = k((d) => d.first_complete_frame_ms);
  const c = k((d) => d.calibration_ms);
  const rf = first / c;
  const rc = complete / c;
  const lf = budgets.startup.first_frame_ms / cal;
  const lc = budgets.startup.complete_ms / cal;
  const over = rf > lf || rc > lc;
  failed ||= over;
  console.log(`\nstartup (fake core, temporary home): first frame ${first.toFixed(1)} ms (ratio ${rf.toFixed(0)} / ${lf.toFixed(0)}), first complete frame ${complete.toFixed(1)} ms (ratio ${rc.toFixed(0)} / ${lc.toFixed(0)}) ${over ? 'OVER' : 'ok'}`);
  const d = startup[0];
  console.log('phases (ms):', JSON.stringify(d.phases_ms));
  console.log(`binary ${(d.binary_bytes / 1048576).toFixed(1)} MiB, idle RSS after the first complete frame ${(d.rss_kb / 1024).toFixed(1)} MiB`);
}

const engine = byScene.get('engine');
if (engine?.length) {
  const k = (f) => lowest(engine, f);
  const ready = k((d) => d.time_to_ready_ms);
  const c = k((d) => d.calibration_ms);
  const limit = budgets.engine.ready_ms / budgets.engine.calibration_ms;
  const cpu = k((d) => d.engine.cpu_percent);
  const wakes = k((d) => d.engine.wakeups_per_s);
  const over = ready / c > limit || cpu > budgets.engine.idle_cpu_percent || wakes > budgets.engine.idle_wakeups_per_s;
  failed ||= over;
  console.log(`\nautomation engine (the fake core in this process, production timings): up on the core with its workspaces in ${ready.toFixed(1)} ms (ratio ${(ready / c).toFixed(0)} / ${limit.toFixed(0)}); idle for ${engine[0].seconds} s: ${cpu.toFixed(2)} % of a core (budget ${budgets.engine.idle_cpu_percent}), ${wakes.toFixed(2)} wakeups/s (budget ${budgets.engine.idle_wakeups_per_s}) ${over ? 'OVER' : 'ok'}`);
  console.log('first live.json at', engine[0].live_json_ms.toFixed(0), 'ms (written at most every 250 ms by design); threads:', JSON.stringify(engine[0].threads));
}

if (update && unexplained.length) {
  console.error(`\nperf: ${unexplained.join(', ')} is over the target and has no ceiling: --update needs --reason "why it cannot meet it"; budgets.json was not written`);
  process.exit(2);
}
if (update) {
  fs.writeFileSync(budgetsPath, JSON.stringify(next, null, 2) + '\n');
  console.log('\nbudgets.json updated (a ceiling is only ever lowered; one that the scene now beats the target under is removed)');
}
if (failed) {
  console.error('\nperf: over budget (scripts/perf/budgets.json; numbers are the lowest of the runs)');
  process.exit(1);
}
