// arch: the crate graph keeps its layers (after OpenCode (Rune)'s scripts/arch-check.sh; docs/architecture.md, "Crate map").
//
//   layers     every workspace crate has a layer in scripts/guardrails/arch-layers.txt (`crate | layer | note`: vendor, domain, engine, kernel, ui, settings, model, feature, app, testkit) and
//              depends, in its normal and build dependencies (from `cargo metadata`), only on crates of a strictly lower layer; there is no cycle
//   features   zero feature -> feature dependencies, of any kind and resolved transitively (decouple through the Host traits of `rundr-kernel`, never by a dependency)
//   app        no crate other than `rundr` depends on `rundr`, and a feature never does, whatever the kind of dependency
//   unsafe     every crate of the kernel, ui, settings, model and feature layers has `#![forbid(unsafe_code)]` at the root of its `src/lib.rs`; the exceptions are listed with their reason
//              in arch-exceptions.txt (`unsafe:<crate> | 1 | reason`)
//   testkit    a crate of the testkit layer is reached only by dev-dependencies
//   lint       scripts/lint.sh lints every workspace crate: it runs clippy with `--workspace`, `--all-targets` and `-D warnings` (or names each crate with `-p`), and only a vendored OpenCode
//              crate (layer vendor) may be left out with `--exclude`: a crate that is not linted fails here, so a new crate is never outside the gate
//   ratchets   three numbers that only shrink (arch-exceptions.txt): `app-root-files` (`.rs` files directly in app/src), `app-lines` (lines of every `.rs` file under app/src)
//              and `rundr-fields` (fields of `struct Rundr`, the state root): a move out of the app lowers them, nothing may raise them
//
// GUARD_ARCH_METADATA=<file relative to the root> reads a saved `cargo metadata --no-deps` instead of running cargo (the self-tests).
// Usage: scripts/guardrails.sh arch [-v] [--update [--allow-raise]]
import { execFileSync } from "node:child_process";
import { Report, countLines, dropTests, exists, files, ratchet, readExceptions, root, text } from "./lib.mjs";

const report = new Report("arch");
const LAYERS_FILE = "scripts/guardrails/arch-layers.txt";
const EXCEPTIONS = "scripts/guardrails/arch-exceptions.txt";
const ORDER = ["vendor", "domain", "engine", "kernel", "ui", "settings", "model", "feature", "app"];
const FORBID = new Set(["kernel", "ui", "settings", "model", "feature"]);

// ---- the workspace -----------------------------------------------------------------------------------------------------------------------

function metadata() {
  const saved = process.env.GUARD_ARCH_METADATA;
  if (saved) return JSON.parse(text(saved));
  const out = execFileSync("cargo", ["metadata", "--no-deps", "--offline", "--format-version", "1"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  return JSON.parse(out);
}

let meta;
try {
  meta = metadata();
} catch (e) {
  report.error(`cargo metadata failed: ${String(e.stderr || e.message).trim().split("\n").slice(-3).join(" ")}`);
  report.finish("no workspace read");
  process.exit(1);
}

const packages = new Map(); // name -> { dir, deps: [{ name, kind }] }
for (const p of meta.packages) {
  const dir = p.manifest_path.replace(/\\/g, "/").replace(/\/Cargo\.toml$/, "");
  const rel = dir.startsWith(root.replace(/\\/g, "/") + "/") ? dir.slice(root.length + 1) : dir;
  packages.set(p.name, { dir: rel, deps: [] });
}
for (const p of meta.packages) {
  for (const d of p.dependencies) if (packages.has(d.name)) packages.get(p.name).deps.push({ name: d.name, kind: d.kind ?? "normal" });
}

// ---- layers ------------------------------------------------------------------------------------------------------------------------------

const layerOf = new Map();
if (!exists(LAYERS_FILE)) report.error(`${LAYERS_FILE} is missing: it gives every workspace crate its layer`);
else {
  for (const raw of text(LAYERS_FILE).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const [crate, layer] = line.split("|").map((s) => s.trim());
    if (!crate || ![...ORDER, "testkit"].includes(layer)) report.error(`${LAYERS_FILE}: not a "crate | layer | note" line with a known layer (${[...ORDER, "testkit"].join(", ")}): ${raw}`);
    else layerOf.set(crate, layer);
  }
}
for (const name of packages.keys()) if (!layerOf.has(name)) report.error(`crate ${name} (${packages.get(name).dir}) has no layer in ${LAYERS_FILE}`);
for (const name of layerOf.keys()) if (!packages.has(name)) report.error(`${LAYERS_FILE} names ${name}, which is not a workspace crate`);

const rank = (name) => ORDER.indexOf(layerOf.get(name));
const isFeature = (name) => layerOf.get(name) === "feature";

for (const [name, p] of packages) {
  if (!layerOf.has(name)) continue;
  if (isFeature(name) && !p.dir.startsWith("crates/features/")) report.error(`${name} is a feature but lives in ${p.dir}: features are crates/features/<id>`);
  if (p.dir.startsWith("crates/features/") && !isFeature(name)) report.error(`${name} lives in ${p.dir} and is not a feature in ${LAYERS_FILE}`);
  for (const d of p.deps) {
    const to = layerOf.get(d.name);
    if (!to) continue;
    if (to === "testkit") {
      if (d.kind !== "dev") report.error(`${name} depends on ${d.name} (testkit) as a ${d.kind} dependency: a testkit is a dev-dependency only`);
      continue;
    }
    if (d.kind === "dev") continue;
    if (layerOf.get(name) === "testkit" || layerOf.get(name) === "vendor") continue;
    if (!(rank(d.name) < rank(name))) report.error(`${name} (${layerOf.get(name)}) depends on ${d.name} (${to}): layers only depend downward (${ORDER.join(" > ")})`);
  }
}

// ---- lint coverage -----------------------------------------------------------------------------------------------------------------------

const LINT = "scripts/lint.sh";
if (!exists(LINT)) report.error(`${LINT} is missing: it is the clippy gate over every workspace crate`);
else {
  const src = text(LINT).split(/\r?\n/).filter((l) => !l.trim().startsWith("#")).join(" ");
  const whole = /--workspace(?![-\w])|--all(?![-\w])/.test(src);
  const listed = new Set([...src.matchAll(/(?:^|\s)(?:-p|--package)[ =]+([A-Za-z0-9_-]+)/g)].map((m) => m[1]));
  const excluded = new Set([...src.matchAll(/--exclude[ =]+([A-Za-z0-9_-]+)/g)].map((m) => m[1]));
  if (!/--all-targets\b/.test(src)) report.error(`${LINT} does not lint every target (--all-targets): tests, examples and benches are code too`);
  if (!/-D\s+warnings\b/.test(src)) report.error(`${LINT} does not make every warning an error (-D warnings)`);
  for (const name of packages.keys()) {
    if (layerOf.get(name) === "vendor") continue;
    if (excluded.has(name)) report.error(`crate ${name} is excluded from ${LINT}: only the vendored OpenCode crates (layer vendor) may be left out`);
    else if (!whole && !listed.has(name)) report.error(`crate ${name} is not covered by ${LINT}: lint the whole workspace (--workspace --exclude <vendored crates>) or name it with -p`);
  }
}

// ---- no cycles, no feature -> feature (resolved transitively), nothing but the binary on the app ------------------------------------------

function reach(from, kinds) {
  const seen = new Set();
  const stack = [from];
  while (stack.length) {
    const n = stack.pop();
    for (const d of packages.get(n)?.deps ?? []) {
      if (!kinds(d.kind) || seen.has(d.name)) continue;
      seen.add(d.name);
      stack.push(d.name);
    }
  }
  return seen;
}
const everything = () => true;
for (const name of packages.keys()) {
  if (reach(name, (k) => k !== "dev").has(name)) report.error(`${name} depends on itself through its normal and build dependencies (a cycle)`);
}
for (const name of packages.keys()) {
  if (!isFeature(name)) continue;
  for (const other of reach(name, everything)) {
    if (isFeature(other) && other !== name) report.error(`feature ${name} depends on feature ${other}: features share nothing but the foundation; ask the app through the Host trait`);
  }
}
for (const [name, p] of packages) {
  if (layerOf.get(name) !== "app" && p.deps.some((d) => layerOf.get(d.name) === "app")) report.error(`${name} depends on the app crate: nothing may`);
}

// ---- forbid(unsafe_code), and the ratchets (one map: a crate that may not forbid it is an `unsafe:<crate>` line of the ratchet file, with its reason) ----------------------

const found = new Map();
const found1 = (key, count, line) => found.set(key, { count, lines: [`  ${line}`] });
let forbidden = 0;
for (const [name, p] of packages) {
  if (!FORBID.has(layerOf.get(name))) continue;
  const lib = `${p.dir}/src/lib.rs`;
  if (!exists(lib)) {
    report.error(`${name}: ${lib} does not exist; arch reads the crate root for \`#![forbid(unsafe_code)]\``);
    continue;
  }
  if (/#!\[forbid\(unsafe_code\)\]/.test(dropTests(text(lib)).code)) forbidden++;
  else found1(`unsafe:${name}`, 1, `${lib}: no \`#![forbid(unsafe_code)]\` (the ${layerOf.get(name)} layer forbids it; list \`unsafe:${name} | 1 | reason\` in ${EXCEPTIONS} if it cannot)`);
}
for (const [key, e] of readExceptions(EXCEPTIONS)) {
  if (key.startsWith("unsafe:") && !e.note.trim()) report.error(`${EXCEPTIONS}: ${key} must say why unsafe code is allowed there`);
  if (key.startsWith("unsafe:") && !packages.has(key.slice("unsafe:".length))) report.error(`${EXCEPTIONS}: ${key} names no workspace crate`);
}
let rootFiles = 0;
let lines = 0;
for (const f of files()) {
  if (!f.endsWith(".rs") || !f.startsWith("app/src/")) continue;
  lines += countLines(text(f));
  if (!f.slice("app/src/".length).includes("/")) rootFiles++;
}
if (lines) {
  found1("app-root-files", rootFiles, `${rootFiles} .rs files directly in app/src`);
  found1("app-lines", lines, `${lines} lines of .rs in app/src`);
}

/** The fields of `struct <struct>` in `rel`: the `name: Type` lines that start at the body's own nesting level (a type that runs over several lines counts once). */
function fieldsOf(rel, struct) {
  if (!exists(rel)) return null;
  const { bare } = dropTests(text(rel));
  const at = bare.search(new RegExp(`\\bstruct\\s+${struct}\\b\\s*\\{`));
  if (at < 0) return null;
  const open = bare.indexOf("{", at);
  let level = 0;
  let count = 0;
  let lineStart = true;
  for (let i = open + 1; i < bare.length; i++) {
    const c = bare[i];
    if (lineStart && level === 0 && /^\s*(?:pub(?:\([a-z]+\))?\s+)?[a-z_][a-z0-9_]*\s*:(?!:)/.test(bare.slice(i, bare.indexOf("\n", i)))) count++;
    lineStart = c === "\n";
    const arrow = c === ">" && bare[i - 1] === "-";
    if (c === "{" || c === "(" || c === "[" || c === "<") level++;
    else if (c === "}" && level === 0) break;
    else if (c === "}" || c === ")" || c === "]" || (c === ">" && !arrow)) level--;
  }
  return count;
}
const fields = fieldsOf("app/src/state.rs", "Rundr");
if (fields !== null) found1("rundr-fields", fields, `${fields} fields in \`struct Rundr\` (app/src/state.rs)`);

const listed = ratchet(report, {
  found,
  file: EXCEPTIONS,
  unit: "of the app",
  header: `# key | number | note. The ratchets that only shrink: \`app-root-files\` (.rs files directly in app/src), \`app-lines\` (lines of .rs under app/src), \`rundr-fields\` (fields of \`struct Rundr\`).\n# \`unsafe:<crate> | 1 | reason\` lets a kernel, ui or feature crate leave \`#![forbid(unsafe_code)]\` out. Refresh the numbers with scripts/guardrails.sh arch --update.`,
  noteFor: () => "",
});
report.finish(`${packages.size} crates in ${new Set(layerOf.values()).size} layers, ${forbidden} forbid unsafe code, ${listed} ratchets at their number`);
