#!/usr/bin/env node
// Prints the licences of everything a build of rundr has in it, for the download: THIRD_PARTY_NOTICES.md (what is copied into the repository), then every crate linked in with the licence files it ships.
//
//   scripts/third-party.mjs [--target TRIPLE] >THIRD_PARTY_LICENSES.txt
//
// A crate that ships no licence text is listed with the licence it names, on stderr too. A crate that names no licence at all fails the run.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const at = process.argv.indexOf("--target");
const target = at > 0 ? process.argv[at + 1] : execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.*)$/m)[1];
const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));

// What is linked in: from the app along the normal dependencies (not those of tests or build scripts).
const seen = new Set();
const todo = [meta.packages.find((p) => p.name === "rundr").id];
while (todo.length) {
  const id = todo.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) todo.push(d.pkg);
}

const isLicence = (name) => /^(licen[cs]e|copying|notice|unlicense|third[-_]party[-_]notices)/i.test(name);
const filesIn = (dir) => readdirSync(dir).filter(isLicence).map((n) => join(dir, n)).filter((f) => statSync(f).isFile()).sort();
/** The licence files of a crate: beside its manifest and in the folders there (C sources it carries), and for one from a git repository also those at the repository's root. */
function licences(p) {
  let dir = dirname(p.manifest_path);
  const own = filesIn(dir);
  if (!p.source.startsWith("git+")) return [...own, ...readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).flatMap((e) => filesIn(join(dir, e.name)))];
  while (!existsSync(join(dir, ".git")) && !existsSync(join(dir, ".cargo-ok")) && dirname(dir) !== dir) dir = dirname(dir);
  const bundled = p.name === "ghostty-sys" && existsSync(join(dir, "licenses")) ? readdirSync(join(dir, "licenses")).filter((n) => n.endsWith(".txt")).sort().map((n) => join(dir, "licenses", n)) : [];
  return [...new Set([...own, ...filesIn(dir), ...bundled])];
}

const texts = new Map(); // text -> the crates it is of
const without = [];
const crates = [...seen].map((id) => packages.get(id)).filter((p) => p.source).sort((a, b) => a.name.localeCompare(b.name));
const nameless = crates.filter((p) => !p.license && !p.license_file);
if (nameless.length) {
  console.error(`third-party: no licence named by ${nameless.map((p) => p.name).join(", ")}`);
  process.exit(1);
}
for (const p of crates) {
  const files = licences(p);
  if (!files.length) without.push(p);
  for (const f of files) {
    const text = readFileSync(f, "utf8").replace(/\r\n/g, "\n").trim();
    if (!texts.has(text)) texts.set(text, []);
    texts.get(text).push(`${p.name} ${p.version}`);
  }
}
const rule = "=".repeat(100);
const out = [readFileSync(join(root, "THIRD_PARTY_NOTICES.md"), "utf8").trim(), "", rule, "The crates built into rundr", rule, ""];
for (const p of crates) out.push(`${p.name} ${p.version}: ${p.license ?? "see its licence file"}${p.repository ? ` (${p.repository})` : ""}`);
for (const [text, of] of texts) out.push("", rule, [...new Set(of)].join(", "), rule, "", text);
if (without.length) out.push("", rule, "These ship no licence file of their own; the licence each names, and its authors:", rule, "", ...without.map((p) => `${p.name} ${p.version}: ${p.license}${p.authors.length ? `, ${p.authors.join(", ").replace(/ <[^>]*>/g, "")}` : ""}`));
process.stdout.write(`${out.join("\n")}\n`);
console.error(`third-party: ${crates.length} crates, ${texts.size} licence texts, ${without.length} crates with none of their own: ${without.map((p) => p.name).join(", ")}`);
