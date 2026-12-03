// Measures how entangled `app/src` is, for docs/architecture.md ("Crate map") and the plan of the next extraction. Read-only; Node >= 18, no dependencies.
//
//   node scripts/arch-facts.mjs            the table of modules: lines, files, which other modules each reaches into with `crate::<module>`
//   node scripts/arch-facts.mjs --state    per feature: the fields of the `Rundr` state it reads (`s.<field>`, `self.<field>`) and the `Rundr` methods defined in
//                                          other modules it calls (`s.<method>(`): the surface its Host trait would need
//
// Test code (`*tests.rs`, `tests/`, `fixture*`) is left out of the state numbers: a feature's tests move with it and drive the app's own window.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../app/src");
const walk = (d, out = []) => {
  for (const e of readdirSync(d, { withFileTypes: true })) {
    const p = join(d, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith(".rs")) out.push(p);
  }
  return out;
};
const all = walk(root);
const top = (f) => relative(root, f).split("/")[0].replace(/\.rs$/, "");
const isTest = (f) => /tests?\.rs$|_tests\.rs$|\/tests\/|fixture/.test(relative(root, f));

if (!process.argv.includes("--state")) {
  const mods = new Map();
  for (const f of all) (mods.get(top(f)) ?? mods.set(top(f), []).get(top(f))).push(f);
  const rows = [];
  for (const [m, files] of mods) {
    const deps = new Map();
    let lines = 0;
    for (const f of files) {
      const t = readFileSync(f, "utf8");
      lines += t.split("\n").length;
      for (const x of t.matchAll(/\bcrate::([a-z_0-9]+)/g)) if (x[1] !== m && mods.has(x[1])) deps.set(x[1], (deps.get(x[1]) ?? 0) + 1);
    }
    rows.push({ m, lines, files: files.length, deps: [...deps].sort((a, b) => b[1] - a[1]) });
  }
  rows.sort((a, b) => b.lines - a.lines);
  let total = 0;
  for (const r of rows) {
    total += r.lines;
    console.log(`${r.m.padEnd(22)} ${String(r.lines).padStart(6)} ${String(r.files).padStart(4)}  -> ${r.deps.map(([d, n]) => `${d}:${n}`).join(" ")}`);
  }
  console.log(`${"total".padEnd(22)} ${String(total).padStart(6)} ${String(all.length).padStart(4)}`);
  process.exit(0);
}

const state = readFileSync(join(root, "state.rs"), "utf8");
const body = state.slice(state.indexOf("pub struct Rundr {"), state.indexOf("impl Rundr {"));
const fields = [...body.matchAll(/^\s+pub ([a-z_0-9]+):/gm)].map((m) => m[1]);
console.log(`Rundr: ${fields.length} fields`);

const defs = new Map(); // method name -> the modules that define it in an `impl Rundr`
for (const f of all) {
  const t = readFileSync(f, "utf8");
  for (const m of t.matchAll(/impl Rundr \{/g)) {
    let depth = 1;
    let j = m.index + m[0].length;
    const start = j;
    while (depth > 0 && j < t.length) {
      const c = t[j++];
      if (c === "{") depth++;
      else if (c === "}") depth--;
    }
    for (const x of t.slice(start, j).matchAll(/\bfn ([a-z_0-9]+)/g)) (defs.get(x[1]) ?? defs.set(x[1], new Set()).get(x[1])).add(top(f));
  }
}
console.log(`Rundr methods: ${defs.size}`);

const features = {
  open_in: ["open_in"],
  worktree: ["worktree", "worktree_dialog", "worktree_view", "worktree_scene"],
  files: ["files"],
  toolbox: ["toolbox"],
  automations_ui: ["autopage", "automations"],
  settings: ["settings_page"],
  review: ["change"],
};
for (const [name, mods] of Object.entries(features)) {
  const own = all.filter((f) => mods.includes(top(f)) && !isTest(f));
  const used = new Map();
  const called = new Map();
  for (const f of own) {
    const t = readFileSync(f, "utf8");
    for (const fld of fields) {
      const n = (t.match(new RegExp(`\\b(?:s|self|app|state)\\.${fld}\\b`, "g")) ?? []).length;
      if (n) used.set(fld, (used.get(fld) ?? 0) + n);
    }
    for (const m of t.matchAll(/\b(?:s|self|app|state)\.([a-z_0-9]+)\(/g)) {
      const homes = defs.get(m[1]);
      if (homes && ![...homes].every((h) => mods.includes(h))) called.set(m[1], (called.get(m[1]) ?? 0) + 1);
    }
  }
  const show = (m) => [...m].sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k}:${v}`).join(" ");
  console.log(`\n${name} (${own.length} files)\n  fields ${used.size}: ${show(used)}\n  methods from other modules ${called.size}: ${[...called].sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k}:${v}[${[...defs.get(k)].join("/")}]`).join(" ")}`);
}
