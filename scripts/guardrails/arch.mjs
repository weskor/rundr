// arch: the crate graph keeps its layers (after OpenCode (Rune)'s scripts/arch-check.sh; docs/architecture.md, "Crate map").
//
//   layers     every workspace crate has a layer in scripts/guardrails/arch-layers.txt (`crate | layer | note`: vendor, base, domain, engine, service, kernel, ui, settings, model, feature, app, testkit) and
//              depends, in its normal and build dependencies (from `cargo metadata`), only on crates of a strictly lower layer; there is no cycle
//              a dependency between two `domain` crates is allowed only where the same file lists it (`a -> b | edge | why`), and a listed one that is gone is an error
//              a `base` crate (pure helpers) depends on no workspace crate at all, and a ui, feature or app crate never names `rundr-when` itself: it reaches the one way a time is written through `rundr_kernel::when`
//   features   zero feature -> feature dependencies, of any kind and resolved transitively (decouple through the Host traits of `rundr-kernel`, never by a dependency)
//   app        no crate other than `rundr` depends on `rundr`, and a feature never does, whatever the kind of dependency
//   unsafe     every crate of the kernel, ui, settings, model and feature layers has `#![forbid(unsafe_code)]` at the root of its `src/lib.rs`; the exceptions are listed with their reason
//              in arch-exceptions.txt (`unsafe:<crate> | 1 | reason`)
//   testkit    a crate of the testkit layer is reached only by dev-dependencies
//   dev-only   what exists for tests and measurement (arch-dev-only.txt: crates, cargo features and modules) is not in a release build: no normal or build dependency on a dev-only crate unless it is
//              `optional` (a feature turns it on), none turns on a dev-only feature of another crate outright, no feature but a dev-only one enables either, none is in `default`, and a dev-only
//              module is declared behind its `#[cfg(feature = ..)]` (or `test`)
//   lint       scripts/lint.sh lints every workspace crate: it runs clippy with `--workspace`, `--all-targets` and `-D warnings` (or names each crate with `-p`), and only a vendored OpenCode
//              crate (layer vendor) may be left out with `--exclude`: a crate that is not linted fails here, so a new crate is never outside the gate
//   hosts      the size of every host trait: a `pub trait` under crates/ with at least one required method (the traits a window implements for a feature, and the extension traits a feature
//              makes the window carry) is listed with its number of methods in arch-hosts.txt, which only shrinks; a trait that is not listed is new and may have at most HOST_CEILING (20)
//              methods, and is listed with --update --allow-raise
//   docs       every path a docs/*.md file or AGENTS.md names in backticks exists (in AGENTS.md a `{a,b}` group is each of its paths, and the script of a `scripts/x.sh args` command is a path too): with a slash and ending in a file extension (or a `/`), as a path of the repository or the tail of one; without a slash
//              and ending in `.rs`, as the name of a file; `repo:path` (a path of another repository), `file:line` (a place in a reviewed repository), `<placeholders>` and `.desk/` are not paths of this one
//   ratchets   three numbers of the app that may not grow on a branch: `app-root-files` (`.rs` files directly in app/src), `app-lines` (lines of every `.rs` file under app/src that is not a test file,
//              `lib.mjs` `isTestPath`: the limit is on the window's code, and one that counted its tests pushed against writing them) and `rundr-fields` (fields of
//              `struct Rundr`, the state root). Each is compared with its value at the branch's base (`git merge-base HEAD <main>`, <main> the first that exists of $RUNDR_RATCHET_BASE, origin/main, main), read from git objects;
//              the working tree counts, uncommitted changes included. No number is kept in a file, so branches never conflict on one. A value that shrank needs no action. When HEAD is the base (work on main itself) the comparison is the same: only what is not committed yet can differ;
//              no base (no such ref, a shallow clone, not a git checkout) passes with a line in the summary saying the ratchets were not checked and why
//
// GUARD_ARCH_METADATA=<file relative to the root> reads a saved `cargo metadata --no-deps` instead of running cargo (the self-tests).
// Usage: scripts/guardrails.sh arch [-v] [--update [--allow-raise]]
import { spawnSync, execFileSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { Report, countLines, dropTests, exists, files, isTestPath, ratchet, readExceptions, root, text } from "./lib.mjs";

const report = new Report("arch");
const LAYERS_FILE = "scripts/guardrails/arch-layers.txt";
const EXCEPTIONS = "scripts/guardrails/arch-exceptions.txt";
const ORDER = ["vendor", "base", "domain", "engine", "service", "kernel", "ui", "settings", "model", "feature", "app"];
const TIME = "rundr-when";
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
  for (const d of p.dependencies) if (packages.has(d.name)) packages.get(p.name).deps.push({ name: d.name, kind: d.kind ?? "normal", optional: !!d.optional, features: d.features ?? [] });
  packages.get(p.name).features = p.features ?? {};
}

// ---- layers ------------------------------------------------------------------------------------------------------------------------------

const layerOf = new Map();
const edges = new Map(); // "a -> b" inside the domain layer -> used
if (!exists(LAYERS_FILE)) report.error(`${LAYERS_FILE} is missing: it gives every workspace crate its layer`);
else {
  for (const raw of text(LAYERS_FILE).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const [crate, layer, why] = line.split("|").map((s) => s.trim());
    if (layer === "edge") {
      if (!/^\S+ -> \S+$/.test(crate) || !why) report.error(`${LAYERS_FILE}: not an "a -> b | edge | why" line: ${raw}`);
      else edges.set(crate, false);
      continue;
    }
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
    if (layerOf.get(name) === "base") report.error(`${name} (base) depends on ${d.name} (${to}): a base crate is pure and depends on no crate of the workspace`);
    if (d.name === TIME && ["ui", "feature", "app"].includes(layerOf.get(name))) report.error(`${name} (${layerOf.get(name)}) depends on ${TIME} directly: a time is written through \`rundr_kernel::when\` (or \`rundr_ui::when\`), so the layers above the kernel have one way in`);
    const edge = `${name} -> ${d.name}`;
    if (edges.has(edge) && to === "domain" && layerOf.get(name) === "domain") {
      edges.set(edge, true);
      continue;
    }
    if (!(rank(d.name) < rank(name))) report.error(`${name} (${layerOf.get(name)}) depends on ${d.name} (${to}): layers only depend downward (${ORDER.join(" > ")})`);
  }
}

for (const [edge, used] of edges) if (!used) report.error(`${LAYERS_FILE} lists ${edge}, which is not a dependency between two domain crates: remove the line`);

// ---- dev-only: what exists for tests and measurement is not in a release build ---------------------------------------------------------------

const DEV_ONLY = "scripts/guardrails/arch-dev-only.txt";
const devCrates = new Map(); // crate -> note
const devFeatures = new Set(); // "crate:feature"
const devModules = []; // { file, mod, gate }
if (!exists(DEV_ONLY)) report.error(`${DEV_ONLY} is missing: it lists the crates, features and modules that exist for tests and measurement, which a release build must not have`);
else {
  for (const raw of text(DEV_ONLY).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const [kind, what, a, b] = line.split("|").map((s) => s.trim());
    if (kind === "crate" && what) devCrates.set(what, a ?? "");
    else if (kind === "feature" && what?.includes(":")) devFeatures.add(what);
    else if (kind === "module" && what && a && b) devModules.push({ file: what, mod: a, gate: b });
    else report.error(`${DEV_ONLY}: not a \`crate | <name> | note\`, \`feature | <crate>:<feature> | note\` or \`module | <file> | <module> | <feature>\` line: ${raw}`);
  }
}
for (const name of devCrates.keys()) if (!packages.has(name)) report.error(`${DEV_ONLY} names crate ${name}, which is not a workspace crate`);
const isDevFeature = (crate, feature) => devFeatures.has(`${crate}:${feature}`);
for (const [name, p] of packages) {
  if (devCrates.has(name)) continue;
  for (const d of p.deps) {
    if (d.kind === "dev") continue;
    if (devCrates.has(d.name) && !d.optional) report.error(`${name} depends on ${d.name}, which exists for tests and measurement, without a feature gate: make it \`optional = true\` and turn it on from a dev-only feature (${DEV_ONLY})`);
    for (const f of d.features) {
      if (isDevFeature(d.name, f) && !d.optional) report.error(`${name} turns on ${d.name}'s dev-only feature \`${f}\` outright: a release build would have it; enable it from a dev-only feature of ${name} (${DEV_ONLY}) or as a dev-dependency`);
    }
  }
  for (const [feature, list] of Object.entries(p.features ?? {})) {
    const ownDev = isDevFeature(name, feature);
    for (const item of list) {
      const dep = item.startsWith("dep:") ? item.slice(4) : item.includes("/") ? item.split("/")[0].replace(/\?$/, "") : null;
      const sub = item.includes("/") ? item.split("/")[1] : null;
      const wakes = (dep && devCrates.has(dep)) || (dep && sub && isDevFeature(dep, sub)) || (!dep && isDevFeature(name, item));
      if (!wakes) continue;
      if (feature === "default") report.error(`${name}: the default feature enables ${item}, which exists for tests and measurement (${DEV_ONLY}): a release build has the defaults`);
      else if (!ownDev) report.error(`${name}: feature \`${feature}\` enables ${item}, which exists for tests and measurement, and is not itself listed as dev-only in ${DEV_ONLY}`);
    }
  }
}
for (const m of devModules) {
  if (!exists(m.file)) {
    report.error(`${DEV_ONLY}: ${m.file} does not exist`);
    continue;
  }
  const gate = m.gate === "test" ? "test" : `feature\\s*=\\s*"${m.gate}"`;
  const declared = new RegExp(`((?:#\\[[^\\]\\n]*\\]\\s*)*)(?:pub(?:\\([a-z]+\\))?\\s+)?mod\\s+${m.mod}\\b\\s*[;{]`);
  const at = declared.exec(text(m.file));
  if (!at) report.error(`${DEV_ONLY}: ${m.file} declares no \`mod ${m.mod}\``);
  else if (!new RegExp(`#\\[cfg\\([^\\]\\n]*\\b${gate}`).test(at[1])) report.error(`${m.file}: \`mod ${m.mod}\` exists for tests and measurement and must be declared behind \`#[cfg(... ${m.gate === "test" ? "test" : `feature = "${m.gate}"`} ...)]\` (${DEV_ONLY})`);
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
/** A test file of the app by its name: under a `tests/` folder, or named `tests.rs` or `*_tests.rs` (narrower than `isTestPath`, which also takes a `latest.rs`). */
const appTestName = (f) => isTestPath(f) && (/(^|\/)tests\//.test(f) || /(^|\/)(tests|[^/]*_tests)\.rs$/.test(f));

/** Whether the module of `f` (a `.rs` file under app/src), or a module above it, is declared under `#[cfg(test)]`: `a/b/c.rs` is `mod c` in `a/b.rs` or `a/b/mod.rs` (or named there by `#[path = "c.rs"]`), a file of app/src
 *  itself in `main.rs`. A file with a test's name that the app ships is code, and counts. */
function testOnly(f) {
  for (let file = f; file.startsWith("app/src/") && !/^app\/src\/(main|lib)\.rs$/.test(file); ) {
    const parts = file.slice("app/src/".length).split("/");
    const fileName = parts.pop();
    let name = fileName.slice(0, -3);
    if (name === "mod") {
      if (!parts.length) return false;
      name = parts.pop();
    }
    const dir = ["app/src", ...parts].join("/");
    const parent = (parts.length ? [`${dir}.rs`, `${dir}/mod.rs`] : ["app/src/main.rs", "app/src/lib.rs"]).find(exists);
    if (!parent) return false;
    const rows = text(parent).split("\n");
    const at = rows.findIndex((r) => new RegExp(`^\\s*(?:pub(?:\\([a-z:]+\\))?\\s+)?mod\\s+${name}\\s*;`).test(r) || r.includes(`#[path = "${fileName}"]`));
    if (at < 0) return false;
    // The attributes of the declaration: the `#[..]` lines right above it (and, for a `#[path]`, the line it is on).
    let from = at;
    while (from > 0 && /^\s*#\[/.test(rows[from - 1])) from--;
    if (rows.slice(from, at + 1).some((r) => /#\[cfg\((?:all\(|any\()?\s*test\b/.test(r))) return true;
    file = parent;
  }
  return false;
}
for (const f of files()) {
  if (!f.endsWith(".rs") || !f.startsWith("app/src/")) continue;
  if (appTestName(f) && !testOnly(f)) report.error(`${f} is named as a test and is compiled into the app (no \`#[cfg(test)]\` on its module or one above it): it counts as code; declare it under \`#[cfg(test)]\` or rename it`);
  if (!appTestName(f) || !testOnly(f)) lines += countLines(text(f));
  if (!f.slice("app/src/".length).includes("/")) rootFiles++;
}

/** The fields of `struct <struct>` in the Rust source `src`: the `name: Type` lines that start at the body's own nesting level (a type that runs over several lines counts once); null when there is no such struct. */
function fieldsIn(src, struct) {
  const { bare } = dropTests(src);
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
const STATE = "app/src/state.rs";
const fields = exists(STATE) ? fieldsIn(text(STATE), "Rundr") : null;

// ---- the app's ratchets: no larger than at the base of the branch ----------------------------------------------------------------------------

/** `git -C root <args>`: `{ status, out }`; status null when git did not run. */
function git(...gitArgs) {
  const r = spawnSync("git", ["-C", root, ...gitArgs], { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "ignore"] });
  return { status: r.status, out: r.stdout ?? "" };
}
const gitOut = (...gitArgs) => {
  const r = git(...gitArgs);
  return r.status === 0 ? r.out.trim() : null;
};

/** The branch's base, `git merge-base HEAD <main>` with <main> the first that exists of $RUNDR_RATCHET_BASE, origin/main, main: `{ base, short, head }`, or `{ why }` when none can be found. */
function findBase() {
  const top = gitOut("rev-parse", "--show-toplevel");
  if (top === null || realpathSync(top) !== realpathSync(root)) return { why: "this is not a git checkout" };
  const head = gitOut("rev-parse", "--verify", "--quiet", "HEAD^{commit}");
  if (head === null) return { why: "HEAD is no commit yet" };
  const candidates = [process.env.RUNDR_RATCHET_BASE, "origin/main", "main"].filter(Boolean);
  const ref = candidates.find((c) => gitOut("rev-parse", "--verify", "--quiet", `${c}^{commit}`) !== null);
  if (!ref) return { why: `none of ${candidates.join(", ")} exists` };
  const base = gitOut("merge-base", "HEAD", ref);
  if (base === null) return { why: gitOut("rev-parse", "--is-shallow-repository") === "true" ? `this is a shallow clone: HEAD and ${ref} have no common commit in it (fetch more history)` : `HEAD and ${ref} have no common commit` };
  return { base, short: gitOut("rev-parse", "--short", base) ?? base.slice(0, 7), head };
}

/** The app's values at `base`, read from git objects: `{ lines, rootFiles, fields }`, or null when git cannot say. */
function valuesAt(base) {
  const grep = git("grep", "-c", "", base, "--", "app/src");
  if (grep.status !== 0 && grep.status !== 1) return null; // 1: nothing matched, there is no app/src
  let baseLines = 0;
  let baseRoot = 0;
  for (const row of grep.out.split("\n")) {
    const at = row.lastIndexOf(":");
    const path = row.slice(base.length + 1, at);
    if (at < 0 || !path.endsWith(".rs") || !path.startsWith("app/src/")) continue;
    if (!appTestName(path)) baseLines += Number(row.slice(at + 1));
    if (!path.slice("app/src/".length).includes("/")) baseRoot++;
  }
  const state = git("show", `${base}:${STATE}`);
  return { lines: baseLines, rootFiles: baseRoot, fields: state.status === 0 ? fieldsIn(state.out, "Rundr") : null };
}

const MOVE = {
  "app-lines": (n) => `move ${n} lines that do not need the window out of app/src`,
  "app-root-files": (n) => `move ${n} .rs file${n === 1 ? "" : "s"} out of the root of app/src (into a folder of it, or out of the app)`,
  "rundr-fields": (n) => `move ${n} field${n === 1 ? "" : "s"} out of struct Rundr (into the state of the feature or part that owns ${n === 1 ? "it" : "them"})`,
};

/** Compares the working tree (uncommitted changes included) with the base; the text for the summary line. Fails for a value that grew; a value that shrank needs no action. */
function checkAppRatchets() {
  const now = lines ? { "app-lines": lines, "app-root-files": rootFiles, "rundr-fields": fields } : { "rundr-fields": fields };
  const keys = Object.keys(now).filter((k) => now[k] !== null).sort();
  if (!keys.length) return "no app ratchets (no app/src)";
  const plain = keys.map((k) => `${k} ${now[k]}`).join(", ");
  const b = findBase();
  if (b.why) return `${plain}; the app ratchets were NOT checked against a base: ${b.why}`;
  const then = valuesAt(b.base);
  if (!then) return `${plain}; the app ratchets were NOT checked: git could not read app/src at the base ${b.short}`;
  const shown = [];
  for (const k of keys) {
    const was = { "app-lines": then.lines, "app-root-files": then.rootFiles, "rundr-fields": then.fields }[k];
    shown.push(`${k} ${now[k]} (base ${b.short}: ${was ?? "none"})`);
    if (was !== null && now[k] > was) report.error(`${k} grew by ${now[k] - was} since the base ${b.short} (${was} -> ${now[k]}): ${MOVE[k](now[k] - was)}: see AGENTS.md, "Which crate do I touch"`);
  }
  return shown.join(", ");
}
const appRatchets = checkAppRatchets();

// ---- host traits: how many methods each has ----------------------------------------------------------------------------------------------

const HOSTS = "scripts/guardrails/arch-hosts.txt";
/** The most methods a trait that is not in HOSTS may have when it is listed. */
const HOST_CEILING = 20;

/** The `pub trait`s of a Rust source (tests blanked) that have at least one required method (`fn f(..);`): `[{ name, methods }]`, methods being every `fn` at the trait's own level. */
export function hostTraits(src) {
  const { bare } = dropTests(src);
  const out = [];
  const head = /\bpub\s+trait\s+([A-Za-z_]\w*)\b[^{;]*\{/g;
  for (let m = head.exec(bare); m; m = head.exec(bare)) {
    let depth = 1;
    let i = head.lastIndex;
    const start = i;
    while (i < bare.length && depth > 0) {
      if (bare[i] === "{") depth++;
      else if (bare[i] === "}") depth--;
      i++;
    }
    const body = bare.slice(start, i - 1);
    let methods = 0;
    let required = 0;
    let level = 0;
    for (let k = 0; k < body.length; k++) {
      const c = body[k];
      if (c === "{") level++;
      else if (c === "}") level--;
      else if (level === 0 && c === "f" && /^fn\s+\w/.test(body.slice(k, k + 8)) && !/\w/.test(body[k - 1] ?? " ")) {
        methods++;
        let paren = 0;
        let j = k;
        for (; j < body.length; j++) {
          const d = body[j];
          if (d === "(" || d === "[") paren++;
          else if (d === ")" || d === "]") paren--;
          else if (paren === 0 && (d === ";" || d === "{")) break;
        }
        if (body[j] === ";") required++;
        k = j - 1;
      }
    }
    if (required > 0) out.push({ name: m[1], methods });
  }
  return out;
}

const crateOf = (rel) => {
  let best = null;
  for (const [name, p] of packages) if (rel.startsWith(`${p.dir}/`) && (!best || p.dir.length > packages.get(best).dir.length)) best = name;
  return best;
};
const hostFound = new Map();
const hostKnown = readExceptions(HOSTS);
let tooBig = 0;
for (const f of files()) {
  if (!f.endsWith(".rs") || !f.startsWith("crates/") || isTestPath(f)) continue;
  const crate = crateOf(f);
  if (!crate) continue;
  for (const t of hostTraits(text(f))) {
    const key = `${crate}::${t.name}`;
    if (!hostKnown.has(key) && t.methods > HOST_CEILING) {
      report.error(`NEW      host trait ${key}: ${t.methods} methods in ${f}; a new trait has at most ${HOST_CEILING}: cut it by what each need is (request facts as data, effects, one trait for each capability)`);
      tooBig++;
      continue;
    }
    hostFound.set(key, { count: t.methods, lines: [`  ${f}: trait ${t.name}, ${t.methods} methods`] });
  }
}
const hostsAtNumber = ratchet(report, {
  found: hostFound,
  file: HOSTS,
  unit: "methods",
  header: `# trait | methods | note. The size of every host trait (a \`pub trait\` under crates/ with a required method) and extension trait: it only shrinks. A new trait may have at most ${HOST_CEILING} methods (--update --allow-raise lists it).\n# Cut a wide one by what each need is: a fact the feature could be handed is data (a struct from one method), a thing it asks the window to do is an effect (rundr_ui::window), the agents, dialogs and the other features are a trait each; scene plumbing is never in the runtime host.`,
  noteFor: () => "",
});

// ---- docs name only files that exist ------------------------------------------------------------------------------------------------------

const EXT = "rs|md|sh|mjs|txt|toml|json|ts|js|lock|png|swift|zig|yml|yaml|plist|css|html";
const everyFile = files();
const basenames = new Set(everyFile.map((f) => f.slice(f.lastIndexOf("/") + 1)));
const folders = new Set();
for (const f of everyFile) {
  const parts = f.split("/");
  for (let i = 1; i < parts.length; i++) folders.add(parts.slice(0, i).join("/"));
}
const named = (token) => {
  const t = token.replace(/\/$/, "");
  return folders.has(t) || everyFile.some((f) => f === t || f.endsWith(`/${t}`) || f.includes(`/${t}/`) || f.startsWith(`${t}/`));
};
let docPaths = 0;
/** `a/{b,c}/d` is two paths. */
const expand = (t) => {
  const m = t.match(/^(.*)\{([^{},]+(?:,[^{},]+)+)\}(.*)$/);
  return m ? m[2].split(",").flatMap((x) => expand(`${m[1]}${x}${m[3]}`)) : [t];
};
function checkDocPath(f, n, raw) {
  const token = raw.replace(/^\.\//, "").replace(/[,;.)]+$/, "");
  // A `file:line` names a place in a repository that is being reviewed (a fixture's, an example's), not a file of this one.
  if (/[*{}<>$~\u2026|=()\\"':]/.test(token) || !/^[A-Za-z0-9_.-]/.test(token) || token.startsWith(".desk/") || token.includes("..")) return;
  const slash = token.includes("/");
  if (slash ? !(new RegExp(`\\.(${EXT})$`).test(token) || token.endsWith("/")) : !token.endsWith(".rs") || token === ".rs") return;
  docPaths++;
  if (!(slash ? named(token) : basenames.has(token))) report.error(`${f}:${n + 1}: \`${token}\` is not a file or folder of the repository (the doc names a path that moved or never was; a path of another repository is written \`repo:path\`)`);
}
for (const f of everyFile) {
  const agents = f === "AGENTS.md"; // the entry file for agents also names commands (`scripts/test.sh fast`): the script must exist
  if (!agents && !/^docs\/[^/]+\.md$/.test(f)) continue;
  text(f).split(/\r?\n/).forEach((line, n) => {
    for (const m of line.matchAll(/`([^`\s]+)`/g)) for (const t of agents ? expand(m[1]) : [m[1]]) checkDocPath(f, n, t);
    if (agents) for (const m of line.matchAll(/`(scripts\/[^`\s]+)\s[^`]*`/g)) checkDocPath(f, n, m[1]);
  });
}

const listed = ratchet(report, {
  found,
  file: EXCEPTIONS,
  unit: "of the app",
  header: `# key | number | note. Only \`unsafe:<crate> | 1 | reason\` lines live here: a kernel, ui, settings, model or feature crate that cannot have \`#![forbid(unsafe_code)]\` at its root says why.\n# The app's three ratchets (lines, root files, fields of \`struct Rundr\`) are not numbers in a file: each branch is held to the value at its base (scripts/guardrails/arch.mjs, "ratchets").`,
  noteFor: () => "",
});
report.finish(`${packages.size} crates in ${new Set(layerOf.values()).size} layers, ${forbidden} forbid unsafe code, ${listed} unsafe exceptions at their number, ${hostsAtNumber} host traits at their size (none over ${HOST_CEILING} but the listed), ${docPaths} paths in docs/ exist, ${appRatchets}`);
