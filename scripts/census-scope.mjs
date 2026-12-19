// census-scope.mjs: which areas `scripts/census.sh --changed` and `--branch` measure, and how much of each, for the files a diff touches. Called by scripts/census.sh
// (self-tested by scripts/census-scope.selftest.mjs): a function of the table of `rundr --list-areas` and the list of touched files, so that the choice is tested without rendering.
//
//   - An area whose path prefixes (`rundr --list-areas`, third column) a touched file starts with is measured IN FULL: its scenes, its stories and its poses.
//   - `--branch` (the gate) also measures the SCENES AND STORIES, not the poses, of every other area, when the diff can change what the binary draws or how the census counts: a file under
//     `crates/`, `app/` or `vendor/`, the root `Cargo.toml` or `Cargo.lock`, `scripts/census*` or `scripts/guardrails/census.txt`. A change to one feature draws in the scenes of other areas
//     (the hunk rail made the code in the side panel narrower: seven scenes of `shell` lost text runs, and only `changes` was measured). A diff of docs or of other scripts measures nothing more.
//   - `--changed` (the working tree's diff, what a lane runs while working) stays quick: the touched areas only, in full.
//   - The perf area (stress fixtures, not designs) is never measured.
//
// Usage: node scripts/census-scope.mjs <areas.tsv> [--branch] < touched files, one a line
//   prints `full<TAB>area`, `scenes<TAB>area` and one `rule<TAB>words` line (why the scenes of the others were or were not measured).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

// What can change what the binary draws, or how the census counts it.
export const WIDE = ["crates/", "app/", "vendor/", "Cargo.toml", "Cargo.lock", "scripts/census", "scripts/guardrails/census.txt"];

// areas: [{ name, paths: [prefix] }]; touched: [file]. Returns { full: [area], scenes: [area], rule }.
export function choose(areas, touched, branch) {
  const measured = areas.filter((a) => a.name !== "perf");
  const starts = (prefixes) => touched.some((f) => prefixes.some((p) => f.startsWith(p)));
  const full = measured.filter((a) => starts(a.paths)).map((a) => a.name);
  const wide = touched.find((f) => WIDE.some((p) => f.startsWith(p)));
  if (!branch) return { full, scenes: [], rule: "the working tree's diff: the touched areas only" };
  if (wide === undefined) return { full, scenes: [], rule: "no file of the diff changes what the app draws (no crates/, app/, vendor/, Cargo, census script): the touched areas only" };
  const scenes = measured.map((a) => a.name).filter((n) => !full.includes(n));
  return { full, scenes, rule: `${wide} changed, so the other areas' scenes and stories are measured too` };
}

export function parseAreas(tsv) {
  return tsv.split("\n").filter(Boolean).map((l) => {
    const [name, , paths = ""] = l.split("\t");
    return { name, paths: paths.split(/\s+/).filter(Boolean) };
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const file = args.find((a) => !a.startsWith("-"));
  if (!file) { console.error("usage: census-scope.mjs <areas.tsv> [--branch] < touched files"); process.exit(2); }
  const touched = readFileSync(0, "utf8").split("\n").filter(Boolean);
  const r = choose(parseAreas(readFileSync(file, "utf8")), touched, args.includes("--branch"));
  for (const a of r.full) console.log(`full\t${a}`);
  for (const a of r.scenes) console.log(`scenes\t${a}`);
  console.log(`rule\t${r.rule}`);
}
