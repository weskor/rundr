// census.mjs: what the app's own element trees say. Called by scripts/census.sh, which renders the trees (`rundr --scene NAME --theme T --tree out.json`); reads them and
//   - TEXT CONTRAST: every text run's ink over what is under the centre of its box, as painted (scripts/census-colour.mjs: boxes composited in paint order, a faded group as one
//     layer, a box over the text from 0.9 alpha or a modal's scrim hides it, a lighter one is composited), over the window's ground; counted under 4.5:1 and under 3:1 for each
//     theme. A text under a DISABLED control (the accessibility tree says `disabled`, WCAG exempts it) is found by the control's own path and counted in a line of its own;
//   - TYPE: the distinct type styles (family, size, weight, line height, tracking, italic) and the distinct weights of the scenes' text (stories and fallback families left out);
//   - HIT BOXES: the kinds of pressable thing (role and key, digits folded) with a box under 24 pt on a side, and how many boxes there are;
//   - NAMES: the kinds of pressable or editable thing the accessibility tree gives no name, and how many there are;
//   - WHAT WAS MEASURED: how many trees and how many text runs: these may not fall (a deleted scene would lower every other count) except with --update;
//   - the framework's warnings.
// The counts are ratchets (scripts/guardrails/census.txt, `scope/metric | n | note`), per area only: a number may only fall, and the measured counts may not. `all` is reported, not
// stored. A number that could be lowered is reported, and fails only with --strict. A tree that does not parse fails the run.
//
// Usage: node scripts/census.mjs <trees dir> <areas.tsv> <scope>... [--update [--allow-raise]] [--strict] [-v] [--no-ratchet] [--runs=FILE]
//   --runs=FILE   writes every text run (theme, scene, path, text, ink, bg, ratio, disabled) as JSON, for comparing two censuses
//   <trees dir>   `kind@name@theme.json` for every item (name with / as _), as scripts/census.sh makes them
//   <areas.tsv>   `area<TAB>kind<TAB>name` for every item of every area
//   <scope>       `all` or an area name; one report each
import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { rgba, ratio, hex, composite, GROUND, COVERS } from "./census-colour.mjs";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const FILE = "scripts/guardrails/census.txt";
const argv = process.argv.slice(2);
const OPTIONS = ["--update", "--allow-raise", "--strict", "-v", "--no-ratchet"];
const flags = new Set(argv.filter((a) => a.startsWith("-") && !a.startsWith("--runs=")));
const [treesDir, areasFile, ...scopes] = argv.filter((a) => !a.startsWith("-"));
if (flags.size > 0 && ![...flags].every((f) => OPTIONS.includes(f))) {
  console.error(`census: unknown option ${[...flags].find((f) => !OPTIONS.includes(f))}`);
  process.exit(2);
}
if (!treesDir || !areasFile || scopes.length === 0) {
  console.error("usage: census.mjs <trees dir> <areas.tsv> <scope>... [--update [--allow-raise]] [--strict] [-v] [--no-ratchet]");
  process.exit(2);
}
const verbose = flags.has("-v");
const runsFile = process.argv.find((a) => a.startsWith("--runs="))?.slice(7);
const PRESSABLE = new Set(["button", "tab", "checkbox", "switch", "link", "menuitem", "radio", "option", "combobox", "treeitem"]);
const NAMED = new Set(["button", "tab", "check-box", "switch", "link", "menu-item", "radio-button", "text-input", "multiline-text-input", "combo-box", "list-box-option", "tree-item"]);
const FAMILIES = new Set(["Inter", "OpenMono"]);

// A path with the ids a run makes up (an automation's id is random) folded, so two runs of the census print the same.
const stable = (s) => (s ?? "").replace(/[a-z]+_[0-9a-f]{10,}/g, "id_#").replace(/[0-9a-f]{12,}/g, "#");
const fold = (k) => (k ?? "?").replace(/[0-9a-f]{7,}/g, "#").replace(/\d+/g, "#");

// ---- one tree -----------------------------------------------------------------------------------------------------------------------------

function collect(node, f, acc = []) {
  if (!node || typeof node !== "object") return acc;
  f(node, acc);
  for (const c of node.children ?? []) collect(c, f, acc);
  return acc;
}

function analyse(file) {
  const [kind, name, themeJson] = file.slice(0, -5).split("@");
  const theme = themeJson;
  const t = JSON.parse(readFileSync(join(treesDir, file), "utf8"));
  const els = t.elements ?? [];
  const [vw, vh] = t.viewport ?? [1280, 800];
  // The controls the accessibility tree calls disabled, each found among the elements by its own key and box: the element's path is what a text under it starts with.
  let unmatched = 0;
  const disabledPaths = collect(t.accessibility, (n, acc) => {
    if (!(n.states ?? []).includes("disabled")) return;
    const [nx, ny, nw, nh] = n.bounds ?? [0, 0, 0, 0];
    const own = els.filter((e) => e.key === n.key && e.rect.every((v, k) => Math.abs(v - [nx, ny, nw, nh][k]) < 0.6));
    if (own.length === 0) unmatched++;
    for (const e of own) acc.push(e.path);
  });
  const clips = els.filter((e) => /scroll-area$/.test(e.key ?? ""));
  const runs = [];
  let occluded = 0;
  const hiddenBy = new Map();
  const styles = [];
  const small = [];
  els.forEach((e, i) => {
    if (e.role === "text" && (e.text ?? "").trim() && e.color) {
      const [x, y, w, h] = e.rect;
      const [cx, cy] = [x + w / 2, y + h / 2];
      if (w <= 0 || h <= 0 || cx < 0 || cy < 0 || cx > vw || cy > vh) return;
      const op = (e.opacity ?? 1) * (e.layerOpacity ?? 1);
      if (op < 0.05) return;
      // Outside a scroll area that clips it, the text is not drawn.
      if (clips.some((c) => (e.path ?? "").startsWith(`${c.path}/`) && (cx < c.rect[0] || cx > c.rect[0] + c.rect[2] || cy < c.rect[1] || cy > c.rect[1] + c.rect[3]))) return;
      const c = rgba(e.color);
      const painted = composite(els, i, cx, cy, GROUND[theme], [c[0], c[1], c[2], c[3] * op]);
      if (painted.occluded) {
        occluded++;
        hiddenBy.set(fold(painted.by), (hiddenBy.get(fold(painted.by)) ?? 0) + 1);
        return;
      }
      const { ink, bg } = painted;
      const ts = e.textStyle ?? {};
      runs.push({
        theme, kind, name, ink: hex(ink), bg: hex(bg), r: ratio(ink, bg), text: e.text.slice(0, 40), size: ts.size, weight: ts.weight, path: stable(e.path),
        disabled: disabledPaths.some((d) => (e.path ?? "") === d || (e.path ?? "").startsWith(`${d}/`)),
      });
      if (kind === "scene" && FAMILIES.has(ts.family)) styles.push([ts.family, ts.size, ts.weight, ts.lineHeight, Math.round((ts.tracking ?? 0) * 1000) / 1000, !!ts.italic].join(" "));
    }
    if (PRESSABLE.has(e.role)) {
      const [x, y, w, h] = e.rect;
      if (w > 0 && h > 0 && (w < 24 || h < 24) && x >= 0 && y >= 0 && x < vw && y < vh) small.push({ kind: `${e.role}:${fold(e.key)}`, size: `${Math.round(w)}x${Math.round(h)}`, path: stable(e.path), label: e.label ?? e.help ?? "" });
    }
  });
  const unnamed = collect(t.accessibility, (n, acc) => {
    if (NAMED.has(n.role) && !(n.name ?? "").trim() && !(n.states ?? []).includes("hidden")) acc.push({ kind: `${n.role}:${fold(n.key)}` });
  });
  return { kind, name, theme, runs, occluded, hiddenBy, unmatched, styles, small, unnamed, warnings: (t.warnings ?? []).map((w) => w.split(" under ")[0].slice(0, 70)) };
}

// ---- scopes -------------------------------------------------------------------------------------------------------------------------------

const safe = (s) => s.replace(/[\/ ]/g, "_");
const files = readdirSync(treesDir).filter((f) => f.endsWith(".json")).sort();
let failed = false;
const trees = files.map((f) => {
  try {
    return analyse(f);
  } catch (e) {
    console.error(`census: ${f}: the tree does not parse or is not a tree (${e.message}): the run fails, a number must not fall by losing a tree`);
    failed = true;
    return null;
  }
}).filter(Boolean);
if (trees.length === 0) {
  console.error("census: no tree to read");
  process.exit(2);
}
const areaOf = new Map();
for (const line of readFileSync(areasFile, "utf8").split("\n")) {
  const [area, kind, name] = line.split("\t");
  if (!name) continue;
  if (!areaOf.has(area)) areaOf.set(area, new Set());
  areaOf.get(area).add(`${kind}@${safe(name)}`);
}
const inScope = (scope, t) => scope === "all" || areaOf.get(scope)?.has(`${t.kind}@${safe(t.name)}`);

function measure(scope) {
  const ts = trees.filter((t) => inScope(scope, t));
  const runs = ts.flatMap((t) => t.runs);
  const live = runs.filter((r) => !r.disabled);
  const dark = ts.filter((t) => t.theme === "dark");
  const m = {};
  for (const theme of ["dark", "light"]) {
    const rs = live.filter((r) => r.theme === theme);
    m[`text-under-4.5:${theme}`] = rs.filter((r) => r.r < 4.5).length;
    m[`text-under-3:${theme}`] = rs.filter((r) => r.r < 3).length;
    m[`disabled-text:${theme}`] = runs.filter((r) => r.disabled && r.theme === theme).length;
  }
  // Type: scenes only, the dark trees (the style does not depend on the theme).
  m["type-styles"] = new Set(dark.flatMap((t) => t.styles)).size;
  m["type-weights"] = new Set(dark.flatMap((t) => t.styles.map((s) => s.split(" ")[2]))).size;
  m["small-hit-kinds"] = new Set(dark.flatMap((t) => t.small.map((s) => s.kind))).size;
  m["small-hit-boxes"] = dark.reduce((n, t) => n + t.small.length, 0);
  m["unnamed-kinds"] = new Set(dark.flatMap((t) => t.unnamed.map((s) => s.kind))).size;
  m["unnamed-controls"] = dark.reduce((n, t) => n + t.unnamed.length, 0);
  m["warnings"] = dark.reduce((n, t) => n + t.warnings.length, 0);
  // What was measured: these may not fall.
  const floor = { trees: ts.length, "text-runs:dark": runs.filter((r) => r.theme === "dark").length, "text-runs:light": runs.filter((r) => r.theme === "light").length };
  return { ts, runs, live, dark, m, floor, disabled: runs.filter((r) => r.disabled), occluded: ts.reduce((n, t) => n + t.occluded, 0), unmatched: ts.reduce((n, t) => n + t.unmatched, 0) };
}

// ---- report -------------------------------------------------------------------------------------------------------------------------------

function report(scope, s) {
  const out = [];
  const p = (l = "") => out.push(l);
  const by = new Map();
  s.ts.forEach((t) => t.hiddenBy.forEach((n, k) => by.set(k, (by.get(k) ?? 0) + n)));
  p(`## ${scope}: ${s.ts.length} trees, ${s.runs.length} text runs measured, ${s.occluded} hidden under a box or a scrim (not read)${s.unmatched ? `, ${s.unmatched} disabled controls not found among the elements` : ""}${scope === "all" ? "; the total is reported, not ratcheted" : ""}`);
  p(`\nHidden by (what covers a text from ${COVERS} alpha, or a keyed scrim; top 8): ${[...by].sort((a, b) => b[1] - a[1]).slice(0, 8).map(([k, n]) => `${k} ${n}`).join(", ")}`);
  for (const theme of ["dark", "light"]) {
    const rs = s.live.filter((r) => r.theme === theme);
    const low = rs.filter((r) => r.r < 4.5);
    p(`\n### ${theme}: ${low.length} of ${rs.length} text runs under 4.5:1 (${((100 * low.length) / Math.max(rs.length, 1)).toFixed(1)} %), ${rs.filter((r) => r.r < 3).length} under 3:1; ${s.disabled.filter((r) => r.theme === theme).length} under a disabled control, not counted`);
    const pairs = new Map();
    for (const r of low) {
      const k = `${r.ink} ${r.bg}`;
      const e = pairs.get(k) ?? { n: 0, scenes: new Set(), r: r.r, ex: r };
      e.n++;
      e.scenes.add(`${r.kind}-${r.name}`);
      if (r.r < e.ex.r) e.ex = r;
      pairs.set(k, e);
    }
    const rows = [...pairs].map(([k, e]) => ({ k, ...e }));
    const line = (e) => `| ${e.k.split(" ")[0]} | ${e.k.split(" ")[1]} | ${e.r.toFixed(2)} | ${e.n} | ${e.scenes.size} | ${e.ex.kind}-${e.ex.name}: \u201c${e.ex.text}\u201d ${e.ex.size}/${e.ex.weight} \`${e.ex.path}\` |`;
    const head = "| ink | on | ratio | runs | scenes | worst example: scene, text, size/weight, path |\n|---|---|---|---|---|---|";
    p(`\nMost runs (${verbose ? "all" : "top 12"}):\n${head}`);
    rows.sort((a, b) => b.n - a.n).slice(0, verbose ? 1e9 : 12).forEach((e) => p(line(e)));
    p(`\nLowest ratios (${verbose ? "all" : "top 8"}):\n${head}`);
    rows.sort((a, b) => a.r - b.r).slice(0, verbose ? 1e9 : 8).forEach((e) => p(line(e)));
  }
  const dk = s.dark;
  const styles = new Map();
  dk.forEach((t) => t.styles.forEach((x) => styles.set(x, (styles.get(x) ?? 0) + 1)));
  p(`\n### Type: ${s.m["type-styles"]} distinct styles, ${s.m["type-weights"]} weights (scenes, Inter and OpenMono; family size weight line tracking italic)`);
  p("| style | runs |\n|---|---|");
  [...styles].sort((a, b) => b[1] - a[1]).slice(0, verbose ? 1e9 : 10).forEach(([k, n]) => p(`| ${k} | ${n} |`));
  const smalls = new Map();
  dk.forEach((t) => t.small.forEach((x) => { const e = smalls.get(x.kind) ?? { n: 0, ex: `${t.kind}-${t.name}`, size: x.size, path: x.path, label: x.label }; e.n++; smalls.set(x.kind, e); }));
  p(`\n### Pressable kinds under 24 pt on a side: ${smalls.size}\n| kind | box | times | example |\n|---|---|---|---|`);
  [...smalls].sort((a, b) => b[1].n - a[1].n).slice(0, verbose ? 1e9 : 10).forEach(([k, e]) => p(`| ${k} | ${e.size} | ${e.n} | ${e.ex} \`${e.path}\` |`));
  const un = new Map();
  dk.forEach((t) => t.unnamed.forEach((x) => { const e = un.get(x.kind) ?? { n: 0, ex: `${t.kind}-${t.name}` }; e.n++; un.set(x.kind, e); }));
  p(`\n### Pressable or editable kinds with no accessible name: ${un.size}`);
  [...un].sort((a, b) => b[1].n - a[1].n).slice(0, verbose ? 1e9 : 10).forEach(([k, e]) => p(`- ${k}: ${e.n}\u00d7, e.g. ${e.ex}`));
  const w = new Map();
  dk.forEach((t) => t.warnings.forEach((x) => w.set(x, (w.get(x) ?? 0) + 1)));
  p(`\n### Framework warnings: ${s.m.warnings}`);
  [...w].sort((a, b) => b[1] - a[1]).slice(0, verbose ? 1e9 : 5).forEach(([k, n]) => p(`- ${n}\u00d7 ${k}`));
  return out.join("\n");
}

// ---- ratchets -----------------------------------------------------------------------------------------------------------------------------

const NOTES = {
  "text-under-4.5": "text runs under 4.5:1 on what is under them",
  "text-under-3": "text runs under 3:1",
  "disabled-text": "text runs under a disabled control (WCAG exempts them; counted so they cannot hide)",
  "small-hit-boxes": "pressable boxes under 24 pt on a side",
  "unnamed-controls": "pressable or editable controls with no accessible name",
  trees: "trees measured (scenes and stories, dark and light): a floor, it may not fall without --update",
  "text-runs": "text runs measured: a floor, it may not fall without --update",
  "type-styles": "distinct type styles of the scenes' text",
  "type-weights": "distinct weights of the scenes' text",
  "small-hit-kinds": "kinds of pressable thing under 24 pt on a side",
  "unnamed-kinds": "kinds of pressable or editable thing with no accessible name",
  warnings: "framework warnings",
};
const noteOf = (metric) => NOTES[metric.split(":")[0]];
const HEADER = `# scope/metric | n | note: what scripts/census.sh counts over the app's element trees (scripts/census.mjs says how). A number may only fall: a worse one fails, and one that could
# be lowered fails with --strict. trees and text-runs are floors: what was measured may not fall (--update, with the reason in the commit). Only areas are stored: \`all\` is the
# total over areas that overlap, reported and not kept. Refresh with scripts/census.sh <area> --update; it writes lower numbers and refuses a rise.`;

function readFile() {
  const m = new Map();
  const path = join(root, FILE);
  if (!existsSync(path)) return m;
  for (const l of readFileSync(path, "utf8").split("\n")) {
    if (!l.trim() || l.startsWith("#")) continue;
    const [k, n] = l.split("|").map((s) => s.trim());
    m.set(k, Number(n));
  }
  return m;
}

const known = readFile();
const next = new Map(known);
const reports = [];
const table = [];
const strict = flags.has("--strict");
const FLOORS = new Set(["trees", "text-runs"]);
const isFloor = (metric) => FLOORS.has(metric.split(":")[0]);
for (const scope of scopes) {
  if (scope !== "all" && !areaOf.has(scope)) {
    console.error(`census: no area ${scope} (rundr --list-areas)`);
    process.exit(2);
  }
  const s = measure(scope);
  reports.push(report(scope, s));
  table.push([scope, s]);
  // `all` is the total over areas that overlap: reported, never stored.
  if (scope === "all") continue;
  for (const [metric, n] of Object.entries({ ...s.m, ...s.floor })) {
    const key = `${scope}/${metric}`;
    const was = known.get(key);
    const floor = isFloor(metric);
    if (flags.has("--update")) {
      if (was === undefined || floor || n <= was || flags.has("--allow-raise")) next.set(key, n);
      else {
        console.error(`census: not raising ${key} from ${was} to ${n}; fix it (--allow-raise only when what is measured changed: say so in the commit)`);
        failed = true;
      }
    } else if (!flags.has("--no-ratchet")) {
      if (was === undefined) {
        console.error(`NEW      ${key}: ${n}; not in ${FILE} (scripts/census.sh ${scope} --update)`);
        failed = true;
      } else if (floor ? n < was : n > was) {
        console.error(floor ? `FELL     ${key}: ${n}, it was ${was}: something that was measured is gone (a scene or a story deleted or broken); --update says so, with the reason in the commit` : `WORSE    ${key}: ${n}, the ratchet is ${was}`);
        failed = true;
      } else if (floor ? n > was : n < was) {
        console.error(`${floor ? "ratchet can be raised" : "ratchet can be lowered"}: ${key} is ${n} (${FILE} says ${was}); run with --update${strict ? "" : " (fails with --strict)"}`);
        if (strict) failed = true;
      }
    }
  }
}
if (runsFile) writeFileSync(runsFile, JSON.stringify(trees.flatMap((t) => t.runs)));
console.log(`# census of ${trees.length} trees\n`);
const metrics = [...Object.keys(table[0][1].m), ...Object.keys(table[0][1].floor)];
console.log(`| scope | ${metrics.join(" | ")} |\n|---|${metrics.map(() => "---").join("|")}|`);
for (const [scope, s] of table) console.log(`| ${scope} | ${metrics.map((m) => ({ ...s.m, ...s.floor })[m]).join(" | ")} |`);
console.log(`\n${reports.join("\n\n")}`);
if (flags.has("--update") && !failed) {
  const body = [...next].filter(([k]) => !k.startsWith("all/")).sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([k, n]) => `${k} | ${n} | ${noteOf(k.split("/")[1])}`);
  writeFileSync(join(root, FILE), `${HEADER}\n${body.join("\n")}\n`);
  console.error(`census: wrote ${FILE}: ${body.length} entries`);
}
if (failed) process.exit(1);
