#!/usr/bin/env node
// Which workspace crates a diff touches, and which depend on them: what `scripts/test.sh changed` runs the tests of.
//
//   node scripts/changed-crates.mjs                 the files of the working tree's diff (`git diff --name-only HEAD` and the untracked files)
//   node scripts/changed-crates.mjs FILE...         these files instead (a diff to try the choice on; they need not exist)
//
// A file belongs to the crate whose folder is its longest prefix (`cargo metadata --no-deps`). A crate that depends on a chosen one, through any dependency (normal, build, dev: its tests
// use the changed code too), is chosen with it, transitively. The manifests that every crate reads (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/`) choose every crate.
// A file that belongs to no crate (docs, scripts, tools/) chooses nothing.
// Prints one line per chosen crate, `crate<TAB>test|vendor<TAB>why` (a vendored OpenCode crate is not a test target of the workspace: the gate leaves it out too, its dependents carry the test),
// in the order of the workspace; and, on stderr, the files that chose nothing.
import { execFileSync } from "node:child_process";

const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim();
const meta = JSON.parse(execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }));

const crates = meta.packages.map((p) => ({
  name: p.name,
  dir: p.manifest_path.slice(root.length + 1).replace(/\/?Cargo\.toml$/, ""),
  deps: p.dependencies.map((d) => d.name),
}));
const byName = new Map(crates.map((c) => [c.name, c]));
const dependents = new Map(crates.map((c) => [c.name, []]));
for (const c of crates) for (const d of c.deps) if (dependents.has(d)) dependents.get(d).push(c.name);

let files = process.argv.slice(2);
if (files.length === 0) {
  const git = (...a) => execFileSync("git", a, { cwd: root, encoding: "utf8" }).split("\n").filter(Boolean);
  files = [...new Set([...git("diff", "--name-only", "HEAD"), ...git("ls-files", "--others", "--exclude-standard")])];
}

const WORKSPACE = (f) => f === "Cargo.toml" || f === "Cargo.lock" || f === "rust-toolchain.toml" || f.startsWith(".cargo/");
const owner = (f) => {
  let best = null;
  for (const c of crates) if ((f === c.dir || f.startsWith(`${c.dir}/`)) && (!best || c.dir.length > best.dir.length)) best = c;
  return best;
};

const why = new Map(); // crate -> why it is chosen: the files, or the chain of dependencies from a changed crate
const chain = new Map(); // crate -> the names from the changed crate to it
const ownFiles = new Map();
const queue = [];
const choose = (name, reason, path) => {
  if (why.has(name)) return;
  why.set(name, reason);
  chain.set(name, path);
  queue.push(name);
};
const nothing = [];
let everything = false;
for (const f of files) {
  if (WORKSPACE(f)) {
    everything = true;
    continue;
  }
  const c = owner(f);
  if (!c) {
    nothing.push(f);
    continue;
  }
  if (!ownFiles.has(c.name)) ownFiles.set(c.name, []);
  ownFiles.get(c.name).push(f);
}
if (everything) {
  const f = files.find(WORKSPACE);
  for (const c of crates) choose(c.name, `${f} changed: every crate reads it`, [c.name]);
} else {
  for (const [name, fs] of ownFiles) choose(name, `${fs.length} file${fs.length === 1 ? "" : "s"} changed (${fs[0]}${fs.length > 1 ? ", …" : ""})`, [name]);
  // Breadth first, so a crate is reached by its shortest chain from a changed one.
  for (let i = 0; i < queue.length; i++) {
    const from = queue[i];
    for (const d of dependents.get(from)) {
      const path = [...chain.get(from), d];
      choose(d, `${path.map((n, k) => (k === 0 ? `${n} (changed)` : n)).join(" → ")}`, path);
    }
  }
}

for (const c of crates) {
  if (!why.has(c.name)) continue;
  const kind = c.dir.startsWith("vendor/") ? "vendor" : "test";
  console.log(`${c.name}\t${kind}\t${why.get(c.name)}`);
}
if (nothing.length) console.error(`no crate owns: ${nothing.slice(0, 8).join(", ")}${nothing.length > 8 ? `, … (${nothing.length})` : ""}`);
