// tables-check: tables that must say the same thing, checked against each other.
//
//   commands   every command of app/src/commands.rs (COMMANDS) and every command a feature lists in its `register` function (crates/features/*/src: `r.command(cmd("name", …))`) is in the palette (`palette_entries`, and the feature's `r.palette("Title", "action", …)`) and in the shortcut editor (`keyedit::rows_of`: every
//              palette entry a key may run, and every command a shipped key is bound to), unless the table itself says otherwise: `internal(…)` is in neither
//              (it needs a target only the control that runs it knows, or is a key of the Changes view), `unkeyed(…)` is in the palette only (never on a key).
//              Nothing is listed in tables-exceptions.txt for these two tables: a command is flagged in its own line of the table, or it is listed.
//   destroys   a command whose name says close, delete, discard, remove, forget, reset, replace or kill declares whether it destroys what runs or what a person made:
//              `.destroying()` (yes) or `.keeping()` (no) after its `cmd(…)`, `unkeyed(…)` or `internal(…)`. Zero allowed: the declaration is the command's own, not a list that drifts.
//   keys       app/assets/keys.json and keys.macos.json name the same commands; every command either names is one rundr has. The differences and the
//              herdr-app leftovers `Keymap::defaults` drops are listed in tables-exceptions.txt (`keys:linux-only:<cmd>`, `keys:macos-only:<cmd>`, `keys:unknown:<cmd>`).
//   settings   every `Settings` field has a row on the Settings page: `settings_page::tests::every_field_of_the_settings_has_a_row_…`, run with cargo
//              (skipped, and said so, when GUARDRAILS_NO_CARGO=1; cargo arguments such as `-j 1` come from GUARDRAILS_CARGO_ARGS).
//   scenes     every scene of `scenes::SCENES` (what `rundr --list-scenes` prints) is drawn by a test (its name as a literal in test code, a test that sweeps a name
//              prefix of the scene list, or the smoke test: test code that reads `SCENES`, says `const SHARDS: usize = N;` and has the tests `smoke_scenes_0` to
//              `smoke_scenes_<N-1>`, which draw every scene and story) or by a script of the repository, or is listed in scenes-proof-only.txt.
//   revs       vendor/opencode/REV (or, where the file vendor/opencode/GIT_REV exists, that rev: the one the git dependencies are on, where it is not REV) is the rev of
//              `opencode-search` and `rune-parts` (every `anomalyco/opencode-rune` dependency) in every Cargo.toml and in Cargo.lock, and every
//              `anomalyco/rune` dependency and patch of every Cargo.toml and of Cargo.lock is on one rev. The vendored `opencode-i18n` has no rev in a manifest: the revision it
//              was taken at (vendor/opencode/I18N_REV, written by scripts/vendor-opencode.sh) is the git dependencies' rev too.
// Usage: scripts/guardrails.sh tables-check [-v] [--update [--allow-raise]]
import { spawnSync } from "node:child_process";
import { mkdtempSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Report, dropTests, exists, files, isTestPath, onlyTests, ratchet, root, scan, text } from "./lib.mjs";

const report = new Report("tables-check");
const summary = [];

/** The text of the function `name` in a scanned source: `{ code, bare }` slices, or null. */
function fnBody(src, name) {
  const { code, bare } = scan(src);
  const flat = bare.join("");
  const at = flat.search(new RegExp(`\\bfn\\s+${name}\\b`));
  if (at < 0) return null;
  const open = flat.indexOf("{", at);
  let depth = 0;
  for (let k = open; k < flat.length; k++) {
    if (flat[k] === "{") depth++;
    else if (flat[k] === "}" && --depth === 0) return { code: code.slice(at, k + 1).join(""), bare: flat.slice(at, k + 1) };
  }
  return null;
}

const cmdsRs = "app/src/commands.rs";
// The window's own table and its palette list are data in the kernel (the app's commands.rs adds the features' and the automations run by hand): both files are read, whichever has them.
const kernelCmdsRs = "crates/rundr-kernel/src/window_commands.rs";
const scenesRs = "app/src/scenes.rs";
const keyFiles = { linux: "app/assets/keys.json", macos: "app/assets/keys.macos.json" };

// ---- commands and keys -------------------------------------------------------------------------------------------------------------------

const commands = new Map(); // name -> { reach: "listed" (cmd), "unkeyed" or "internal", destroys: "yes" | "no" | null }

/** `.destroying()` or `.keeping()` right after the call that opens at `open` (the index of its `(` in `bare`, strings blanked): "yes", "no" or null. */
function declared(bare, open) {
  let depth = 0;
  for (let k = open; k < bare.length; k++) {
    if (bare[k] === "(") depth++;
    else if (bare[k] === ")" && --depth === 0) {
      const m = /^\s*\.(destroying|keeping)\(\)/.exec(bare.slice(k + 1, k + 40));
      return m ? (m[1] === "destroying" ? "yes" : "no") : null;
    }
  }
  return null;
}
const SAYS_DESTROY = /(close|delete|discard|remove|forget|reset|replace|kill)/;
let palette = new Set();
if (exists(cmdsRs)) {
  let bodies = 0;
  for (const file of [cmdsRs, kernelCmdsRs].filter(exists)) {
    const { code: src, bare: srcBare } = dropTests(text(file));
    for (const m of src.matchAll(/^\s*(cmd|unkeyed|internal)\(\s*"([^"]+)"\s*,/gm)) commands.set(m[2], { reach: m[1] === "cmd" ? "listed" : m[1], destroys: declared(srcBare, m.index + m[0].indexOf("(")) });
    const body = fnBody(text(file), "palette_entries");
    if (!body) continue;
    bodies++;
    for (const m of body.code.matchAll(/"([a-z][a-z_-]*\.[a-z_-]+)(?::[^"]*)?"/g)) palette.add(m[1]);
  }
  if (!commands.size) report.error(`${cmdsRs}: no \`cmd("name", &[args], "about")\` (or \`unkeyed\`, \`internal\`) entries found; tables-check.mjs reads that shape`);
  if (!bodies) report.error(`${cmdsRs}: no fn palette_entries; tables-check.mjs reads it`);
  else if (!palette.size) report.error(`${cmdsRs}: palette_entries names no command; tables-check.mjs reads its string literals`);
  // The features list theirs: the `register` function of every crate under crates/features (`r.command(cmd("name", &[…], "about"))`, `r.palette("Title", "action", Some("after"))`).
  for (const f of files()) {
    if (!/^crates\/features\/[^/]+\/src\/.*\.rs$/.test(f) || isTestPath(f)) continue;
    const reg = fnBody(text(f), "register");
    if (!reg) continue;
    const regBare = reg.bare;
    for (const m of reg.code.matchAll(/\b(cmd|unkeyed|internal)\(\s*"([^"]+)"/g)) commands.set(m[2], { reach: m[1] === "cmd" ? "listed" : m[1], destroys: declared(regBare, m.index + m[0].indexOf("(")) });
    for (const m of reg.code.matchAll(/\.palette\(\s*"[^"]*"\s*,\s*"([a-z][a-z_-]*\.[a-z_-]+)(?::[^"]*)?"/g)) palette.add(m[1]);
  }
}

/** The actions of a keys file: command names (before the `:`), as a Set; and the raw action strings. */
function readKeys(rel) {
  const names = new Set();
  let json;
  try {
    json = JSON.parse(text(rel));
  } catch (e) {
    report.error(`${rel}: does not parse: ${e.message}`);
    return names;
  }
  for (const section of Object.values(json)) {
    for (const action of Object.values(section)) {
      const a = String(action);
      if (a === "terminal" || a.startsWith("send:")) continue;
      names.add(a.split(":")[0]);
    }
  }
  return names;
}

const bound = {};
for (const [os, rel] of Object.entries(keyFiles)) if (exists(rel)) bound[os] = readKeys(rel);

const tableFound = new Map();
const flag = (key, line) => tableFound.set(key, { count: 1, lines: [`  ${line}`] });

for (const [name, { reach, destroys }] of commands) {
  if (SAYS_DESTROY.test(name) && !destroys) report.error(`DESTROYS  ${name}: its name says it may destroy; declare \`.destroying()\` (it does: it has a confirm or an undo) or \`.keeping()\` (it does not) after its entry`);
  if (reach === "internal") {
    if (palette.has(name)) report.error(`${name} is internal in COMMANDS and has an entry in palette_entries: take the flag off, or the entry`);
    continue;
  }
  if (!palette.has(name)) flag(`palette:${name}`, `${name} is in COMMANDS but not in palette_entries`);
  if (reach === "unkeyed") {
    for (const [os, set] of Object.entries(bound)) if (set.has(name)) report.error(`${name} is unkeyed in COMMANDS and ${keyFiles[os]} binds a key to it`);
    continue;
  }
  const visible = Object.keys(bound).filter((os) => palette.has(name) || bound[os].has(name));
  const all = Object.keys(bound);
  if (all.length && visible.length === 0) flag(`editor:${name}`, `${name} is in neither the shortcut editor's palette rows nor any shipped key`);
  else if (visible.length < all.length) for (const os of all.filter((o) => !visible.includes(o))) flag(`editor:${os}:${name}`, `${name} is not in the ${os} shortcut editor`);
}
if (bound.linux && bound.macos) {
  for (const n of bound.linux) if (!bound.macos.has(n)) flag(`keys:linux-only:${n}`, `${n} has a key in ${keyFiles.linux} and none in ${keyFiles.macos}`);
  for (const n of bound.macos) if (!bound.linux.has(n)) flag(`keys:macos-only:${n}`, `${n} has a key in ${keyFiles.macos} and none in ${keyFiles.linux}`);
}
for (const set of Object.values(bound)) {
  for (const n of set) if (commands.size && !commands.has(n)) flag(`keys:unknown:${n}`, `a shipped key runs ${n}, which is not in COMMANDS (Keymap::defaults drops it)`);
}

const tablesListed = ratchet(report, {
  found: tableFound,
  file: "scripts/guardrails/tables-exceptions.txt",
  unit: "table gaps",
  header: `# key | 1 | why: what the key tables leave out on purpose. Keys: keys:linux-only:<cmd> / keys:macos-only:<cmd> (one shipped key file has it), keys:unknown:<cmd> (a shipped key names a command rundr does not have).\n# A command the palette or the shortcut editor leaves out is flagged in its own line of COMMANDS (\`internal(…)\` or \`unkeyed(…)\`), never listed here: this file has no palette: or editor: line.\n# Refresh with scripts/guardrails.sh tables-check --update.`,
});
summary.push(`${commands.size} commands, ${palette.size} in the palette, ${[...commands.values()].filter((c) => c.destroys).length} declare what they destroy, ${tablesListed} listed gaps`);

// ---- scenes ------------------------------------------------------------------------------------------------------------------------------

const sceneNames = [];
if (exists(scenesRs)) {
  const src = dropTests(text(scenesRs)).code;
  const at = src.search(/\bconst\s+SCENES\b/);
  const end = at < 0 ? -1 : src.indexOf("\n];", at);
  if (at < 0 || end < 0) report.error(`${scenesRs}: no \`const SCENES: &[Scene] = &[ … ];\` found; tables-check.mjs reads it`);
  else for (const m of src.slice(at, end).matchAll(/^\s*\(\s*"([^"]+)"\s*,/gm)) sceneNames.push(m[1]);
  // The features list theirs: `r.scene("name", build)` in the `register` function of every crate under crates/features.
  for (const f of files()) {
    if (!/^crates\/features\/[^/]+\/src\/.*\.rs$/.test(f) || isTestPath(f)) continue;
    const reg = fnBody(text(f), "register");
    if (reg) for (const m of reg.code.matchAll(/\.scene\(\s*"([^"]+)"/g)) sceneNames.push(m[1]);
  }
}

if (sceneNames.length) {
  const literals = new Set(); // every string literal of test code
  const prefixes = new Set(); // name prefixes a test that walks the scene list asks for
  let smoke = null; // the file of the smoke test that draws every scene
  const scriptText = [];
  const stringRe = /"((?:[^"\\\n]|\\.)*)"/g;
  for (const f of files()) {
    if (f.startsWith("vendor/") || f.startsWith("scripts/guardrails/") || f.includes("node_modules/")) continue;
    if (f.endsWith(".rs") && (f.startsWith("app/") || f.startsWith("crates/"))) {
      if (f === scenesRs || /(^|\/)scenes\//.test(f) || /(^|\/)[\w]*_scenes?\.rs$/.test(f) || /^crates\/features\/[^/]+\/src\/scenes\.rs$/.test(f)) continue; // the scenes themselves
      const src = text(f);
      const tests = isTestPath(f) ? scan(src).code.join("") : onlyTests(src);
      if (!tests.trim()) continue;
      const mine = [...tests.matchAll(stringRe)].map((m) => m[1]);
      for (const l of mine) literals.add(l);
      if (/--list-scenes|\bSCENES\b|\bscenes::table\(\)/.test(tests)) for (const m of tests.matchAll(/starts_with\(\s*"([^"]+)"\s*\)/g)) prefixes.add(m[1]);
      // The smoke test: every shard is a test, so every scene is drawn by one of them.
      const shards = /\bconst\s+SHARDS\s*:\s*usize\s*=\s*(\d+)\s*;/.exec(tests);
      if (shards && /\bSCENES\b|\bscenes::table\(\)/.test(tests) && /\bsmoke_scenes_\d+\b/.test(tests)) {
        const missing = [];
        for (let k = 0; k < Number(shards[1]); k++) if (!new RegExp(`\\bfn\\s+smoke_scenes_${k}\\b`).test(tests)) missing.push(k);
        if (missing.length) report.error(`${f}: SHARDS is ${shards[1]} and the smoke test has no \`fn smoke_scenes_${missing[0]}\`${missing.length > 1 ? ` (nor ${missing.length - 1} more)` : ""}: its scenes are drawn by nothing`);
        else smoke = f;
      }
    } else if (/\.(sh|mjs|cjs|js|ts|mts|json)$/.test(f) && (f.startsWith("scripts/") || f.startsWith("tools/"))) {
      scriptText.push(text(f));
    }
  }
  const scripts = scriptText.join("\n");
  const drawn = (name) => {
    if (smoke) return true;
    if (literals.has(name)) return true;
    for (const l of literals) if (new RegExp(`--scene[ =]${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\w-])`).test(l)) return true;
    for (const p of prefixes) if (name.startsWith(p)) return true;
    return new RegExp(`(?:--scene[ =]+|["'])${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\w-])`).test(scripts);
  };
  const proof = new Map();
  for (const n of sceneNames) if (!drawn(n)) proof.set(n, { count: 1, lines: [`  scene ${n} is drawn by no test and no script of the repository`] });
  const listed = ratchet(report, {
    found: proof,
    file: "scripts/guardrails/scenes-proof-only.txt",
    unit: "scenes",
    header: `# scene | 1 | note: scenes of app/src/scenes.rs that no test and no script of the repository draws: they are for looking at (\`rundr --scene NAME --snap\`).\n# Draw one in a test and its line must go. Refresh with scripts/guardrails.sh tables-check --update.`,
  });
  summary.push(`${sceneNames.length} scenes, ${sceneNames.length - proof.size} drawn by a test or script${smoke ? ` (the smoke test, ${smoke})` : ""}, ${listed} proof-only`);
}

// ---- revs --------------------------------------------------------------------------------------------------------------------------------

{
  // The rev the git dependencies are on: REV, unless `GIT_REV` names another (the revision whose workspace pins the Rune rundr is on).
  const revFile = exists("vendor/opencode/GIT_REV") ? "vendor/opencode/GIT_REV" : "vendor/opencode/REV";
  const rev = exists(revFile) ? text(revFile).trim() : null;
  const cargoFiles = files().filter((f) => /(^|\/)Cargo\.toml$/.test(f) && !f.includes("node_modules/"));
  const lockFile = exists("Cargo.lock") ? "Cargo.lock" : null;
  const runeRevs = new Map(); // rev -> [where]
  const note = (rev1, where) => runeRevs.set(rev1, [...(runeRevs.get(rev1) ?? []), where]);
  let checked = 0;
  const same = (a, b) => a.startsWith(b) || b.startsWith(a);
  for (const f of cargoFiles) {
    for (const [i, line] of text(f).split("\n").entries()) {
      const code = line.replace(/\s#.*$/, "").replace(/^\s*#.*$/, "");
      if (/github\.com\/anomalyco\/rune(?![\w-])/.test(code)) {
        const m = /\brev\s*=\s*"([0-9a-f]+)"/.exec(code);
        if (!m) report.error(`${f}:${i + 1}: an anomalyco/rune dependency or patch without \`rev = "…"\`: ${code.trim()}`);
        else note(m[1], `${f}:${i + 1}`);
      }
      if (/github\.com\/anomalyco\/opencode-rune(?![\w-])/.test(code)) {
        const m = /\brev\s*=\s*"([0-9a-f]+)"/.exec(code);
        checked++;
        if (!m) report.error(`${f}:${i + 1}: an anomalyco/opencode-rune dependency without \`rev = "…"\`: ${code.trim()}`);
        else if (rev && !same(m[1], rev)) report.error(`${f}:${i + 1}: opencode-rune rev ${m[1]} is not ${revFile} (${rev}): ${code.trim()}`);
      }
    }
  }
  if (lockFile) {
    for (const [i, line] of text(lockFile).split("\n").entries()) {
      let m = /^source = "git\+https:\/\/github\.com\/anomalyco\/rune\?rev=([0-9a-f]+)#([0-9a-f]+)"/.exec(line);
      if (m) {
        note(m[1], `${lockFile}:${i + 1}`);
        if (!same(m[1], m[2])) report.error(`${lockFile}:${i + 1}: a rune source whose rev ${m[1]} resolved to ${m[2]}`);
      }
      m = /^source = "git\+https:\/\/github\.com\/anomalyco\/opencode-rune\?rev=([0-9a-f]+)#([0-9a-f]+)"/.exec(line);
      if (m) {
        checked++;
        if (rev && !(same(m[1], rev) && same(m[2], rev))) report.error(`${lockFile}:${i + 1}: opencode-rune source ${m[1]}#${m[2]} is not ${revFile} (${rev})`);
      }
    }
  }
  if (!rev && cargoFiles.some((f) => /opencode-rune/.test(text(f)))) report.error(`${revFile} is missing but a Cargo.toml depends on opencode-rune`);
  // The vendored `opencode-i18n` is a path dependency: nothing in a manifest says which revision it is. The script that takes it writes the revision down.
  if (exists("vendor/opencode/crates/opencode-i18n/Cargo.toml")) {
    const taken = exists("vendor/opencode/I18N_REV") ? text("vendor/opencode/I18N_REV").trim() : null;
    checked++;
    if (!taken) report.error("vendor/opencode/I18N_REV is missing: the revision the vendored opencode-i18n was taken at (scripts/vendor-opencode.sh writes it)");
    else if (rev && !same(taken, rev)) report.error(`vendor/opencode/I18N_REV (${taken}) is not ${revFile} (${rev}): the vendored opencode-i18n is from another revision than the git dependencies; run scripts/vendor-opencode.sh`);
  }
  if (runeRevs.size > 1) {
    report.error(`anomalyco/rune is on ${runeRevs.size} revs; keep every dependency, every [patch] and Cargo.lock on one:\n${[...runeRevs].map(([r, where]) => `  ${r}: ${where.length} places, e.g. ${where.slice(0, 3).join(", ")}`).join("\n")}`);
  }
  summary.push(`rune on ${runeRevs.size} rev, ${checked} opencode-rune pins ${rev ? "= REV" : "(no REV)"}`);
}

// ---- settings ----------------------------------------------------------------------------------------------------------------------------

const TEST = "every_field_of_the_settings_has_a_row";
if (process.env.GUARDRAILS_NO_CARGO === "1") {
  summary.push("settings rows: skipped (GUARDRAILS_NO_CARGO=1)");
} else if (!exists("app/Cargo.toml") || !exists("app/src/settings_page/tests.rs")) {
  summary.push("settings rows: no app to test");
} else {
  const base = existsSync("/var/tmp") ? "/var/tmp" : tmpdir();
  const scratch = mkdtempSync(join(base, "rundr-t."));
  try {
    const extra = (process.env.GUARDRAILS_CARGO_ARGS ?? "").split(/\s+/).filter(Boolean);
    const run = spawnSync("cargo", ["test", "-p", "rundr", "--bin", "rundr", ...extra, TEST], {
      cwd: root,
      env: { ...process.env, TMPDIR: scratch },
      encoding: "utf8",
      maxBuffer: 1 << 28,
      timeout: 30 * 60 * 1000,
    });
    const out = `${run.stdout ?? ""}${run.stderr ?? ""}`;
    if (run.error) report.error(`settings rows: cargo did not run: ${run.error.message}`);
    else if (run.status !== 0) report.error(`settings rows: \`cargo test -p rundr --bin rundr ${TEST}\` failed:\n${out.split("\n").slice(-40).join("\n")}`);
    else if (!/test result: ok\. 1 passed/.test(out)) report.error(`settings rows: \`cargo test … ${TEST}\` ran no such test (renamed?); tables-check.mjs calls it by name`);
    else summary.push("every Settings field has a row (cargo test)");
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

report.finish(summary.join("; "));
