// census.mjs: what the app's own element trees say. Called by scripts/census.sh, which renders the trees (`rundr --scene NAME --theme T --tree out.json`); reads them and
//   - TEXT CONTRAST: every text run's ink over what is under the centre of its box, as painted (scripts/census-colour.mjs: boxes composited in paint order, a faded group as one
//     layer, a box over the text from 0.9 alpha or a modal's scrim hides it, a lighter one is composited), over the window's ground; counted under 4.5:1 and under 3:1 for each
//     theme. A text under a DISABLED control (the accessibility tree says `disabled`, WCAG exempts it) is found by the control's own path and counted in a line of its own;
//   - TYPE: the distinct type styles (family, size, weight, line height, tracking, italic) and the distinct weights of the scenes' text (stories and fallback families left out);
//   - HIT BOXES: the kinds of pressable thing (role and key, digits folded) with a box under 24 pt on a side, and how many distinct boxes (a kind and its size) there are (not a disabled or a read-only one, nor one scrolled out of its scroll area), in the scenes as in the poses;
//   - COVERED CONTROLS: a pressable or editable element whose box (as far as it shows, 4 pt or more each way) is covered (its centre, a quarter of its box, or a third of both its width and its height: scripts/census-cover.mjs), by a LATER element that is not its ancestor or its
//     descendant, is not text and is not `inert` (itself or an ancestor): it takes the press, or lets it fall to what it is in, and the control under it never has it (rune's a11y-hidden elements draw
//     and take input as well). A hover-revealed piece is in the tree at rest, at opacity 0: it is counted as it is. Not counted: a control under a modal, a menu or a toast (another layer of the root:
//     they cover on purpose, with a scrim), under the float (`float-host/float`), the cards of one toast stack (Sonner's stack: the front one takes the press) and the scrubber of Rune's rewind
//     (the framework's own layer). A box is cut by the window, and by the scroll areas, `-scroll`s, `-stage`s, the Files strip's tab row and keyless wrappers it is in. The same count is made at 860 pt wide (the trees
//     named `...@860`, read only for this count);
//   - COVERED BY A FLOATING LAYER: the same, across layers, for the layers that are not modal (the toast stack and the float: they cover on no one's say-so, and nothing under them is dimmed): a
//     control of the window, of a dialog or of a menu that a later element of a toast or of the float covers by the same rule. Counted apart (`covered-by-floating`): a press under a toast lands on it;
//   - NAMES: the kinds of pressable or editable thing the accessibility tree gives no name, and how many there are;
//   - WHAT WAS MEASURED: how many trees and how many text runs: these may not fall (a deleted scene would lower every other count) except with --update;
//   - the framework's warnings.
// The counts are ratchets (scripts/guardrails/census.txt, `scope/metric | n | note`), per area only: a number may only fall, and the measured counts may not. `all` is reported, not
// stored. A number that could be lowered is reported, and fails only with --strict. A tree that does not parse fails the run.
//
// POSES (kind `pose`, trees `pose@scene+label@theme.json`): measured apart, with `pose-` metrics of their own (the scenes' counts do not move when a pose is added): the same text, hit-box,
//   cover and name counts of their trees, and `focus-unseen` (scripts/census-focus.mjs: its `focus.json` in the trees dir). Only an area that has poses gets those lines.
//
// Usage: node scripts/census.mjs <trees dir> <areas.tsv> <scope>... [--update [--allow-raise]] [--strict] [-v] [--no-ratchet] [--runs=FILE] [--scenes-only=AREA,AREA]
//   --runs=FILE   writes every text run (theme, scene, path, text, ink, bg, ratio, disabled) as JSON, for comparing two censuses
//   --scenes-only=A,B  the named scopes (areas) are measured by their scenes and stories only (`scripts/census.sh --branch`: the areas the diff does not touch, scripts/census-scope.mjs): their `pose-` lines
//                 are not measured, so neither checked, nor called fallen, nor rewritten by --update; their other lines are as ever
//   <trees dir>   `kind@name@theme.json` for every item (name with / as _), as scripts/census.sh makes them
//   <areas.tsv>   `area<TAB>kind<TAB>name` for every item of every area
//   <scope>       `all` or an area name; one report each
import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { rgba, ratio, hex, composite, GROUND, COVERS } from "./census-colour.mjs";
import { fileURLToPath } from "node:url";
import { coverClause, pinnedOver, visibleBox } from "./census-cover.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const FILE = "scripts/guardrails/census.txt";
const argv = process.argv.slice(2);
const OPTIONS = ["--update", "--allow-raise", "--strict", "-v", "--no-ratchet"];
const flags = new Set(argv.filter((a) => a.startsWith("-") && !a.startsWith("--runs=") && !a.startsWith("--scenes-only=")));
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
const scenesOnly = new Set((argv.find((a) => a.startsWith("--scenes-only="))?.slice(14) ?? "").split(",").filter(Boolean));
if ([...scenesOnly].some((a) => !scopes.includes(a))) {
  console.error(`census: --scenes-only names ${[...scenesOnly].find((a) => !scopes.includes(a))}, which is not one of the scopes of this run`);
  process.exit(2);
}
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

// The controls whose box a later element that takes input covers (see the header): [{kind, by, share, path}].
const CONTROL = new Set([...PRESSABLE, "textbox"]);
const EXEMPT = new Set(["kit-root/toast-stack", "kit-root/rewind"]);
// The layers that cover what is under them without a scrim: a toast, the float. A control under one of them has the press go to it.
const FLOATING = (layer) => layer === "kit-root/toast-stack" || layer.startsWith("float-host/");
// How much of a control a cover must take to count: scripts/census-cover.mjs (its centre, a quarter of its box, or a third of both its width and its height).
const CLIP = /(^|-)(scroll-area|scroll|stage)$|^#\d+$|^files-tabs$/;
// The clipping elements whose content moves under what is pinned over them.
const SCROLLS = /(^|-)(scroll-area|scroll)$/;
function covered(els, [vw, vh]) {
  const byPath = new Map(els.map((e) => [e.path, e]));
  const inert = els.filter((e) => e.inert).map((e) => `${e.path}/`);
  // Where an element shows: its box cut by the window and by the clipping elements it is in.
  const shown = (e) => {
    const segs = e.path.split("/");
    let [x, y, w, h] = e.rect;
    let [x2, y2] = [Math.min(x + w, vw), Math.min(y + h, vh)];
    [x, y] = [Math.max(x, 0), Math.max(y, 0)];
    for (let n = 1; n < segs.length; n++) {
      const c = CLIP.test(segs[n - 1]) ? byPath.get(segs.slice(0, n).join("/")) : null;
      if (!c) continue;
      x = Math.max(x, c.rect[0]);
      y = Math.max(y, c.rect[1]);
      x2 = Math.min(x2, c.rect[0] + c.rect[2]);
      y2 = Math.min(y2, c.rect[1] + c.rect[3]);
    }
    return [x, y, Math.max(0, x2 - x), Math.max(0, y2 - y)];
  };
  // The layer an element is in: the root's child (the window, a modal, the menu, the toasts), and a float apart from the window it floats over.
  const layer = (e) => (/(^|\/)float-host\//.test(e.path) ? e.path.replace(/^.*?float-host\/([^/]+).*$/, "float-host/$1") : e.path.split("/").slice(0, 2).join("/"));
  const live = els.map((e, i) => ({ e, i, box: shown(e), layer: layer(e) })).filter(({ e, box }) => !e.inert && !inert.some((p) => e.path.startsWith(p)) && box[2] >= 4 && box[3] >= 4);
  const takes = live.filter(({ e }) => e.role !== "text");
  // What a later element of the same layer paints opaque (a fill with no alpha, at full opacity; its rounded corners left out) hides what scrolls under it: a pinned header over the rows of the scroller it lies
  // on. Only for a control in a scroller the painter is not in (`pinnedOver`): an opaque element of the control's own row (a revealed button over another control) is a cover, as before.
  const scrollers = (e) => {
    const segs = e.path.split("/");
    return segs.flatMap((s, n) => (SCROLLS.test(s) ? [`${segs.slice(0, n + 1).join("/")}/`] : []));
  };
  const painters = els
    .map((e, i) => ({ e, i, box: shown(e), layer: layer(e) }))
    .filter(({ e }) => e.opacity === 1 && (e.layerOpacity ?? 1) === 1 && /^#[0-9a-f]{6}(ff)?$/i.test(e.fill ?? ""))
    .map(({ e, i, box: [x, y, w, h], layer }) => ({ e, i, layer, box: [x + (e.radius ?? 0), y + (e.radius ?? 0), w - 2 * (e.radius ?? 0), h - 2 * (e.radius ?? 0)] }))
    .filter(({ box }) => box[2] > 0 && box[3] > 0);
  const found = [];
  const floating = [];
  for (const a of live.filter(({ e }) => CONTROL.has(e.role))) {
    const within = scrollers(a.e);
    const hides = painters.filter((p) => p.i > a.i && p.layer === a.layer && pinnedOver(p.e.path, within) && !a.e.path.startsWith(`${p.e.path}/`)).map((p) => p.box);
    const seen = hides.length ? visibleBox(a.box, hides) : a.box;
    if (!seen) continue;
    for (const b of takes) {
      if (b.i <= a.i || EXEMPT.has(a.layer)) continue;
      const across = a.layer !== b.layer;
      if (across && !FLOATING(b.layer)) continue;
      if (b.e.path.startsWith(`${a.e.path}/`) || a.e.path.startsWith(`${b.e.path}/`)) continue;
      // A tab's own close button lies in the tab's box, beside the tab (Rune's strip: `t-<id>/close` next to `t-<id>/tab-pill-<id>`): it is part of the tab, as a control nested in another is.
      if (a.e.role === "tab" && b.e.path.startsWith(`${a.e.path.slice(0, a.e.path.lastIndexOf("/"))}/close`)) continue;
      if (!coverClause(seen, b.box)) continue;
      (across ? floating : found).push({ kind: `${a.e.role}:${fold(a.e.key)} under ${b.e.role}:${fold(b.e.key)}`, path: stable(a.e.path), by: stable(b.e.path) });
    }
  }
  return { found, floating };
}

function analyse(file) {
  const [kind, name, themeJson, narrow] = file.slice(0, -5).split("@");
  const theme = themeJson;
  const t = JSON.parse(readFileSync(join(treesDir, file), "utf8"));
  const els = t.elements ?? [];
  const [vw, vh] = t.viewport ?? [1280, 800];
  const { found: covers, floating } = covered(els, [vw, vh]);
  // The 860 pt wide trees count only here: nothing else of them is measured.
  if (narrow) return { kind, name, theme, narrow: true, covers, floating };
  // The controls the accessibility tree calls disabled, each found among the elements by its own key and box: the element's path is what a text under it starts with.
  let unmatched = 0;
  const pathsIn = (state) => collect(t.accessibility, (n, acc) => {
    if (!(n.states ?? []).includes(state)) return;
    const [nx, ny, nw, nh] = n.bounds ?? [0, 0, 0, 0];
    const own = els.filter((e) => e.key === n.key && e.rect.every((v, k) => Math.abs(v - [nx, ny, nw, nh][k]) < 0.6));
    if (own.length === 0 && state === "disabled") unmatched++;
    for (const e of own) acc.push(e.path);
  });
  const disabledPaths = pathsIn("disabled");
  // What looks like a control and takes no press: a disabled one, and a read-only one (the task boxes of a request's description).
  const noPress = new Set([...disabledPaths, ...pathsIn("read-only")]);
  const clips = els.filter((e) => /scroll-area$/.test(e.key ?? ""));
  // Outside a scroll area that clips it, nothing is drawn, and nothing is there to press.
  const clippedAway = (e, cx, cy) => clips.some((c) => (e.path ?? "").startsWith(`${c.path}/`) && (cx < c.rect[0] || cx > c.rect[0] + c.rect[2] || cy < c.rect[1] || cy > c.rect[1] + c.rect[3]));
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
      if (clippedAway(e, cx, cy)) return;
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
    if (PRESSABLE.has(e.role) && !noPress.has(e.path) && !clippedAway(e, e.rect[0] + e.rect[2] / 2, e.rect[1] + e.rect[3] / 2)) {
      const [x, y, w, h] = e.rect;
      if (w > 0 && h > 0 && (w < 24 || h < 24) && x >= 0 && y >= 0 && x < vw && y < vh) small.push({ kind: `${e.role}:${fold(e.key)}`, size: `${Math.round(w)}x${Math.round(h)}`, path: stable(e.path), label: e.label ?? e.help ?? "" });
    }
  });
  const unnamed = collect(t.accessibility, (n, acc) => {
    if (NAMED.has(n.role) && !(n.name ?? "").trim() && !(n.states ?? []).includes("hidden")) acc.push({ kind: `${n.role}:${fold(n.key)}` });
  });
  // Rune reports a horizontal layout overflow in the tree's warnings since its revision of 13 Dec (`overflow: …`). They are counted apart (`layout-overflows`), so that `warnings` stays what it was:
  // the framework's other warnings (duplicate keys, a virtual list's fallback), which are 0 and must stay 0 whatever the overflows do.
  const said = t.warnings ?? [];
  const isOverflow = (w) => w.startsWith("overflow: ");
  return { kind, name, theme, covers, floating, runs, occluded, hiddenBy, unmatched, styles, small, unnamed, warnings: said.filter((w) => !isOverflow(w)).map((w) => w.split(" under ")[0].slice(0, 70)), overflows: said.filter(isOverflow).map((w) => w.slice(0, 110)) };
}

// ---- scopes -------------------------------------------------------------------------------------------------------------------------------

const safe = (s) => s.replace(/[\/ ]/g, "_").replace(/@/g, "+");
const files = readdirSync(treesDir).filter((f) => f.endsWith(".json") && !["focus.json", "clipped.json", "tabs.json"].includes(f)).sort();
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

// Poses (a scene and the input that brings it to a hover, focus or open state) are measured apart, under `pose-` metrics of their own, so the counts of the scenes and stories do not move
// when a pose is added: the same measures of the trees of the poses (text under a wash, a revealed control over another, a small target that only exists on hover), and `focus-unseen`.
const POSE_METRICS = ["text-under-4.5:dark", "text-under-4.5:light", "text-under-3:dark", "text-under-3:light", "small-hit-boxes", "small-hit-kinds", "covered-controls", "covered-by-floating", "unnamed-controls", "unnamed-kinds", "warnings"];
const focusFile = join(treesDir, "focus.json");
const unseenPoses = existsSync(focusFile) ? JSON.parse(readFileSync(focusFile, "utf8")) : null;
const readOr = (name, fallback) => (existsSync(join(treesDir, name)) ? JSON.parse(readFileSync(join(treesDir, name), "utf8")) : fallback);
const clippedPoses = readOr("clipped.json", []);
// The Tabs a pose's `Focus` step took (scripts/pose-tabs.sh), and the most that is not a finding: `rundr_kernel::poses::FAR`.
const tabsTaken = readOr("tabs.json", {});
const FAR = 6;

function measurePoses(scope, all) {
  const ts = all.filter((t) => !t.narrow);
  const dark = ts.filter((t) => t.theme === "dark");
  const m = {};
  for (const theme of ["dark", "light"]) {
    const rs = ts.flatMap((t) => t.runs).filter((r) => r.theme === theme && !r.disabled);
    m[`pose-text-under-4.5:${theme}`] = rs.filter((r) => r.r < 4.5).length;
    m[`pose-text-under-3:${theme}`] = rs.filter((r) => r.r < 3).length;
  }
  m["pose-small-hit-kinds"] = new Set(dark.flatMap((t) => t.small.map((x) => x.kind))).size;
  // Distinct boxes (a kind and its size), not occurrences: the same 20 pt box in another pose is not another finding, so the count can fall and a new small box shows.
  m["pose-small-hit-boxes"] = new Set(dark.flatMap((t) => t.small.map((x) => `${x.kind} ${x.size}`))).size;
  m["pose-unnamed-kinds"] = new Set(dark.flatMap((t) => t.unnamed.map((x) => x.kind))).size;
  m["pose-unnamed-controls"] = dark.reduce((n, t) => n + t.unnamed.length, 0);
  m["pose-covered-controls"] = all.reduce((n, t) => n + t.covers.length, 0);
  m["pose-covered-by-floating"] = all.reduce((n, t) => n + t.floating.length, 0);
  m["pose-warnings"] = dark.reduce((n, t) => n + t.warnings.length, 0);
  m["pose-layout-overflows"] = dark.reduce((n, t) => n + t.overflows.length, 0);
  if (!unseenPoses) { console.error("census: poses were measured but scripts/census.sh left no focus.json: focus-unseen would read 0 for a run that did not look"); process.exit(2); }
  const unseen = (unseenPoses ?? []).filter((u) => scope === "all" || areaOf.get(scope)?.has(`pose@${u.name}`));
  m["pose-focus-unseen"] = unseen.length;
  const clipped = clippedPoses.filter((u) => scope === "all" || areaOf.get(scope)?.has(`pose@${u.name}`));
  m["pose-focus-clipped"] = clipped.length;
  const far = Object.entries(tabsTaken).filter(([name, n]) => n > FAR && (scope === "all" || areaOf.get(scope)?.has(`pose@${name}`)));
  m["pose-far-stops"] = far.length;
  const floor = { "pose-trees": ts.length, "pose-text-runs:dark": ts.flatMap((t) => t.runs).filter((r) => r.theme === "dark").length, "pose-text-runs:light": ts.flatMap((t) => t.runs).filter((r) => r.theme === "light").length };
  return { all, ts, m, floor, unseen, clipped, far, names: new Set(ts.map((t) => t.name)).size };
}

function measure(scope) {
  // An area measured by its scenes only has no pose lines: its poses were not rendered (and any tree of one in the folder is not read).
  const posed = scenesOnly.has(scope) ? [] : trees.filter((t) => t.kind === "pose" && inScope(scope, t));
  const all = trees.filter((t) => t.kind !== "pose" && inScope(scope, t));
  const ts = all.filter((t) => !t.narrow);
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
  // Distinct boxes (a kind and its size), not occurrences, as the poses' are: a new scene of old controls raises nothing, a new small control of any kind shows.
  m["small-hit-boxes"] = new Set(dark.flatMap((t) => t.small.map((x) => `${x.kind} ${x.size}`))).size;
  m["unnamed-kinds"] = new Set(dark.flatMap((t) => t.unnamed.map((s) => s.kind))).size;
  m["unnamed-controls"] = dark.reduce((n, t) => n + t.unnamed.length, 0);
  m["covered-controls"] = all.reduce((n, t) => n + t.covers.length, 0);
  m["covered-by-floating"] = all.reduce((n, t) => n + t.floating.length, 0);
  m["warnings"] = dark.reduce((n, t) => n + t.warnings.length, 0);
  m["layout-overflows"] = dark.reduce((n, t) => n + t.overflows.length, 0);
  // What was measured: these may not fall.
  const floor = { trees: ts.length, "text-runs:dark": runs.filter((r) => r.theme === "dark").length, "text-runs:light": runs.filter((r) => r.theme === "light").length };
  return { pose: posed.length ? measurePoses(scope, posed) : null, ts, all, runs, live, dark, m, floor, disabled: runs.filter((r) => r.disabled), occluded: ts.reduce((n, t) => n + t.occluded, 0), unmatched: ts.reduce((n, t) => n + t.unmatched, 0) };
}

// ---- report -------------------------------------------------------------------------------------------------------------------------------

function report(scope, s) {
  const out = [];
  const p = (l = "") => out.push(l);
  const by = new Map();
  s.ts.forEach((t) => t.hiddenBy.forEach((n, k) => by.set(k, (by.get(k) ?? 0) + n)));
  p(`## ${scope}: ${s.ts.length} trees, ${s.runs.length} text runs measured, ${s.occluded} hidden under a box or a scrim (not read)${s.unmatched ? `, ${s.unmatched} disabled controls not found among the elements` : ""}${scope === "all" ? "; the total is reported, not ratcheted" : ""}${scenesOnly.has(scope) ? "; scenes and stories only: its poses were not measured in this run" : ""}`);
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
  const cv = new Map();
  s.all.forEach((t) => t.covers.forEach((x) => { const e = cv.get(x.kind) ?? { n: 0, ex: `${t.kind}-${t.name}@${t.theme}${t.narrow ? " 860" : ""}`, path: x.path, by: x.by }; e.n++; cv.set(x.kind, e); }));
  p(`\n### Controls covered by another that takes input: ${s.m["covered-controls"]} (a press there lands on the wrong control)`);
  [...cv].sort((a, b) => b[1].n - a[1].n).slice(0, verbose ? 1e9 : 10).forEach(([k, e]) => p(`- ${k}: ${e.n}\u00d7, e.g. ${e.ex} \`${e.path}\` under \`${e.by}\``));
  const fl = new Map();
  s.all.forEach((t) => t.floating.forEach((x) => { const e = fl.get(x.kind) ?? { n: 0, ex: `${t.kind}-${t.name}@${t.theme}${t.narrow ? " 860" : ""}`, path: x.path, by: x.by }; e.n++; fl.set(x.kind, e); }));
  p(`\n### Controls under a toast or the float: ${s.m["covered-by-floating"]} (a press there lands on the toast or the float)`);
  [...fl].sort((a, b) => b[1].n - a[1].n).slice(0, verbose ? 1e9 : 10).forEach(([k, e]) => p(`- ${k}: ${e.n}\u00d7, e.g. ${e.ex} \`${e.path}\` under \`${e.by}\``));
  if (s.pose) {
    p(`\n### Poses: ${s.pose.floor["pose-trees"]} trees of ${s.pose.names} poses; ${Object.entries(s.pose.m).map(([k, n]) => `${k.slice(5)} ${n}`).join(", ")}`);
    s.pose.clipped.forEach((u) => p(`- focus-clipped: ${u.name} (${u.theme}): the ring on \`${u.key}\` is missing on its ${u.sides.join(" and ")} side`));
    s.pose.far.forEach(([name, n]) => p(`- far-stops: ${name} takes ${n} Tabs (more than ${FAR}): a roving group or a region would bring it closer`));
    s.pose.unseen.forEach((u) => p(`- focus-unseen: ${u.name} (${u.theme}): the keyboard is on \`${u.key}\` and ${u.changed} pixels within 4 pt of it change when the window loses the keyboard`));
  }
  const w = new Map();
  dk.forEach((t) => t.warnings.forEach((x) => w.set(x, (w.get(x) ?? 0) + 1)));
  p(`\n### Framework warnings: ${s.m.warnings}`);
  [...w].sort((a, b) => b[1] - a[1]).slice(0, verbose ? 1e9 : 5).forEach(([k, n]) => p(`- ${n}\u00d7 ${k}`));
  const o = new Map();
  dk.forEach((t) => t.overflows.forEach((x) => o.set(x, (o.get(x) ?? 0) + 1)));
  p(`\n### Layout overflows: ${s.m["layout-overflows"]}`);
  [...o].sort((a, b) => b[1] - a[1]).slice(0, verbose ? 1e9 : 5).forEach(([k, n]) => p(`- ${n}\u00d7 ${k}`));
  return out.join("\n");
}

// ---- ratchets -----------------------------------------------------------------------------------------------------------------------------

const NOTES = {
  "text-under-4.5": "text runs under 4.5:1 on what is under them",
  "text-under-3": "text runs under 3:1",
  "disabled-text": "text runs under a disabled control (WCAG exempts them; counted so they cannot hide)",
  "small-hit-boxes": "distinct pressable boxes of the scenes under 24 pt on a side (a kind and its size)",
  "unnamed-controls": "pressable or editable controls with no accessible name",
  trees: "trees measured (scenes and stories, dark and light): a floor, it may not fall without --update",
  "text-runs": "text runs measured: a floor, it may not fall without --update",
  "type-styles": "distinct type styles of the scenes' text",
  "type-weights": "distinct weights of the scenes' text",
  "small-hit-kinds": "kinds of pressable thing under 24 pt on a side",
  "unnamed-kinds": "kinds of pressable or editable thing with no accessible name",
  warnings: "framework warnings (not layout overflows)",
  "layout-overflows": "places in the scenes' trees where Rune's layout says content is wider than its box (the tree's `overflow:` lines)",
  "covered-controls": "pressable or editable controls a later element of their own layer that takes input covers by the rule of scripts/census-cover.mjs (its centre, a quarter of its box, or a third of both its width and its height; dark and light at 1280 pt, and 860 pt wide)",
  "pose-text-under-4.5": "text runs of the POSES (a scene and the input that brings it to a hover, focus or open state) under 4.5:1 on what is under them",
  "pose-text-under-3": "text runs of the poses under 3:1",
  "pose-small-hit-boxes": "distinct pressable boxes of the poses under 24 pt on a side (a kind and its size; what only exists on hover counts)",
  "pose-small-hit-kinds": "kinds of pressable thing of the poses under 24 pt on a side",
  "pose-unnamed-controls": "pressable or editable controls of the poses with no accessible name",
  "pose-unnamed-kinds": "kinds of pressable or editable thing of the poses with no accessible name",
  "pose-warnings": "framework warnings of the poses (not layout overflows)",
  "pose-layout-overflows": "places in the poses' trees where Rune's layout says content is wider than its box",
  "pose-covered-controls": "pressable or editable controls of the poses that a later element of their own layer takes the press from (a revealed control over another)",
  "pose-covered-by-floating": "pressable or editable controls of the poses under a toast or the float",
  "pose-focus-clipped": "poses (dark and light) whose focus ring is missing on a side of the element: the pixels along one edge do not change when the window loses the keyboard, as a scroller cuts a ring (scripts/census-focus.mjs)",
  "pose-far-stops": "poses whose Focus step takes more than 6 Tabs from where it starts (its region's first stop for a Region step, else the window's): a control a keyboard reaches slowly (scripts/pose-tabs.sh)",
  "pose-focus-unseen": "poses (dark and light) in which the keyboard is on an element that shows no focus indicator: the pixels within 4 pt of it do not change when the window loses the keyboard (scripts/census-focus.mjs)",
  "pose-trees": "trees of the poses (dark and light): a floor, it may not fall without --update",
  "pose-text-runs": "text runs of the poses measured: a floor, it may not fall without --update",
  "covered-by-floating": "pressable or editable controls that an element of a toast or of the float (the layers with no scrim) covers by the rule of scripts/census-cover.mjs (its centre, a quarter of its box, or a third of both its width and its height; dark and light at 1280 pt, and 860 pt wide)",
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
const FLOORS = new Set(["trees", "text-runs", "pose-trees", "pose-text-runs"]);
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
  for (const [metric, n] of Object.entries({ ...s.m, ...s.floor, ...s.pose?.m, ...s.pose?.floor })) {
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
if (runsFile) writeFileSync(runsFile, JSON.stringify(trees.flatMap((t) => t.runs ?? [])));
console.log(`# census of ${trees.length} trees\n`);
const metrics = [...Object.keys(table[0][1].m), ...Object.keys(table[0][1].floor)];
console.log(`| scope | ${metrics.join(" | ")} |\n|---|${metrics.map(() => "---").join("|")}|`);
for (const [scope, s] of table) console.log(`| ${scope} | ${metrics.map((m) => ({ ...s.m, ...s.floor })[m]).join(" | ")} |`);
const posed = table.filter(([, s]) => s.pose);
if (posed.length) {
  const pm = [...Object.keys(posed[0][1].pose.m), ...Object.keys(posed[0][1].pose.floor)];
  console.log(`\n| scope (poses) | ${pm.join(" | ")} |\n|---|${pm.map(() => "---").join("|")}|`);
  for (const [scope, s] of posed) console.log(`| ${scope} | ${pm.map((m) => ({ ...s.pose.m, ...s.pose.floor })[m]).join(" | ")} |`);
}
console.log(`\n${reports.join("\n\n")}`);
if (flags.has("--update") && !failed) {
  const body = [...next].filter(([k]) => !k.startsWith("all/")).sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([k, n]) => `${k} | ${n} | ${noteOf(k.split("/")[1])}`);
  writeFileSync(join(root, FILE), `${HEADER}\n${body.join("\n")}\n`);
  console.error(`census: wrote ${FILE}: ${body.length} entries`);
}
if (failed) process.exit(1);
