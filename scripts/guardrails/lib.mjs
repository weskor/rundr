// Shared parts of the guardrail checks (scripts/guardrails/*.mjs). Plain ESM, Node >= 18, no dependencies.
//
//   root         the repository (GUARD_ROOT overrides it: the self-tests point it at a scratch tree)
//   files()      the tracked files, plus the untracked ones git does not ignore (GUARD_WALK=1 walks the folder instead of asking git)
//   scan(src)    a Rust source with its comments blanked (`code`) and its string and character contents blanked too (`bare`); same length,
//                same line breaks, so an index in one is the same place in the other and in the source
//   dropTests    the same with every `#[cfg(test)]` item (and a file's `#![cfg(test)]`) blanked
//   ratchet      the one rule every check with known leftovers follows: see below
//   Report       one summary line per check, details only when it fails
//
// A ratchet is a file of `key | count | note` lines (scripts/guardrails/<check>-exceptions.txt): today's violations and how many of them there
// are. A check fails when a key not in the file has any (a new violation), when a listed key has more than its count (worse), and when a
// listed key has fewer (the message says "ratchet can be lowered"), so the files only ever shrink. `--update` rewrites a file with the lower
// numbers; adding a key or raising a number takes `--update --allow-raise` and is the thing a reviewer should look at.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
export const root = resolve(process.env.GUARD_ROOT || join(here, "../.."));

// ---- command line ------------------------------------------------------------------------------------------------------------------------

export const args = { verbose: false, update: false, allowRaise: false };
for (const a of process.argv.slice(2)) {
  if (a === "-v" || a === "--verbose") args.verbose = true;
  else if (a === "--update") args.update = true;
  else if (a === "--allow-raise") args.allowRaise = true;
  else {
    console.error(`unknown option: ${a} (known: -v, --update, --allow-raise)`);
    process.exit(2);
  }
}

// ---- files -------------------------------------------------------------------------------------------------------------------------------

function walk(dir, rel, out) {
  for (const name of readdirSync(dir)) {
    if (name === ".git" || name === "target" || name === "node_modules") continue;
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) walk(full, rel ? `${rel}/${name}` : name, out);
    else if (st.isFile()) out.push(rel ? `${rel}/${name}` : name);
  }
}

let listed = null;

/** Every file of the repository the checks look at, as root-relative paths with `/`, sorted. */
export function files() {
  if (listed) return listed;
  let list = null;
  if (!process.env.GUARD_WALK) {
    try {
      const top = execFileSync("git", ["-C", root, "rev-parse", "--show-toplevel"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
      if (realpathSync(top) === realpathSync(root)) {
        const out = execFileSync("git", ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"], { encoding: "utf8", maxBuffer: 1 << 28 });
        list = out.split("\0").filter(Boolean);
      }
    } catch {
      list = null;
    }
  }
  if (!list) {
    list = [];
    walk(root, "", list);
  }
  listed = [...new Set(list)].filter((f) => {
    try {
      return statSync(join(root, f)).isFile();
    } catch {
      return false;
    }
  });
  listed.sort();
  return listed;
}

const texts = new Map();

/** The text of a root-relative file (cached). */
export function text(rel) {
  let t = texts.get(rel);
  if (t === undefined) {
    t = readFileSync(join(root, rel), "utf8");
    texts.set(rel, t);
  }
  return t;
}

/** Whether a root-relative file looks like text (no NUL byte in its first 8 KB). */
export function isText(rel) {
  const b = readFileSync(join(root, rel));
  return !b.subarray(0, 8000).includes(0);
}

export function exists(rel) {
  return existsSync(join(root, rel));
}

/** Lines as `wc -l` plus one for a last line without a newline. */
export function countLines(src) {
  if (src.length === 0) return 0;
  let n = 0;
  for (let i = src.indexOf("\n"); i >= 0; i = src.indexOf("\n", i + 1)) n++;
  return src.endsWith("\n") ? n : n + 1;
}

/** A test file: under a `tests/` folder, or named `tests.rs`, `*_tests.rs`, `*tests.rs`, `*_test.rs`. */
export function isTestPath(rel) {
  return /(^|\/)tests\//.test(rel) || /(^|\/)[^/]*tests?\.rs$/.test(rel);
}

/** Code that is a command line program's: its output is its interface. */
export function isCliPath(rel) {
  return /(^|\/)(main|build|cli)\.rs$/.test(rel) || /(^|\/)src\/bin\//.test(rel) || /(^|\/)(examples|benches)\//.test(rel);
}

// ---- Rust scanning -----------------------------------------------------------------------------------------------------------------------

const isIdent = (c) => c !== undefined && /[A-Za-z0-9_]/.test(c);

function blank(arr, a, b) {
  for (let k = a; k < b; k++) {
    const c = arr[k];
    if (c !== "\n" && c !== "\r") arr[k] = " ";
  }
}

/** `code`: comments blanked. `bare`: comments, string contents and character contents blanked (quotes stay). Both as long as `src`. */
export function scan(src) {
  const n = src.length;
  const code = Array.from(src);
  const bare = Array.from(src);
  let i = 0;
  while (i < n) {
    const c = src[i];
    const d = src[i + 1];
    if (c === "/" && d === "/") {
      let j = src.indexOf("\n", i);
      if (j < 0) j = n;
      blank(code, i, j);
      blank(bare, i, j);
      i = j;
      continue;
    }
    if (c === "/" && d === "*") {
      let depth = 1;
      let j = i + 2;
      while (j < n && depth > 0) {
        if (src[j] === "/" && src[j + 1] === "*") {
          depth++;
          j += 2;
        } else if (src[j] === "*" && src[j + 1] === "/") {
          depth--;
          j += 2;
        } else j++;
      }
      blank(code, i, j);
      blank(bare, i, j);
      i = j;
      continue;
    }
    if ((c === "r" || (c === "b" && d === "r")) && !isIdent(src[i - 1])) {
      let j = i + (c === "b" ? 2 : 1);
      let hashes = 0;
      while (src[j] === "#") {
        hashes++;
        j++;
      }
      if (src[j] === '"') {
        const close = '"' + "#".repeat(hashes);
        const e = src.indexOf(close, j + 1);
        blank(bare, j + 1, e < 0 ? n : e);
        i = e < 0 ? n : e + close.length;
        continue;
      }
    }
    if (c === '"' || (c === "b" && d === '"' && !isIdent(src[i - 1]))) {
      const start = i + (c === '"' ? 1 : 2);
      let j = start;
      while (j < n && src[j] !== '"') j += src[j] === "\\" ? 2 : 1;
      blank(bare, start, Math.min(j, n));
      i = j + 1;
      continue;
    }
    if (c === "'") {
      if (d === "\\") {
        let j = i + 3;
        while (j < n && src[j] !== "'") j++;
        blank(bare, i + 1, j);
        i = j + 1;
        continue;
      }
      if (src[i + 2] === "'") {
        blank(bare, i + 1, i + 2);
        i += 3;
        continue;
      }
      i++; // a lifetime
      continue;
    }
    i++;
  }
  return { code, bare };
}

function matchClose(bare, p, open, close) {
  let depth = 0;
  for (let k = p; k < bare.length; k++) {
    if (bare[k] === open) depth++;
    else if (bare[k] === close && --depth === 0) return k;
  }
  return bare.length - 1;
}

/**
 * Whether a `cfg(…)` predicate can only be true when `test` is: the item is compiled for tests only. Every other atom may be either; `test`,
 * `all(test, …)` and `all(test, any(target_os = "linux", …))` are test-only; `not(test)`, `any(test, feature = "x")`, `not(windows)` and `unix` are not.
 */
function testOnly(expr) {
  let i = 0;
  const ANY = { t: true, f: true };
  const skip = () => {
    while (i < expr.length && /\s/.test(expr[i])) i++;
  };
  // What a predicate can be: { t: it can be true, f: it can be false } (atoms are taken as independent).
  function parse() {
    skip();
    const word = /^[A-Za-z_]\w*/.exec(expr.slice(i));
    if (!word) {
      i++;
      return ANY;
    }
    i += word[0].length;
    skip();
    if (expr[i] === "(") {
      i++;
      const values = [];
      for (;;) {
        skip();
        if (i >= expr.length) break;
        if (expr[i] === ")") {
          i++;
          break;
        }
        values.push(parse());
        skip();
        if (expr[i] === ",") i++;
      }
      if (word[0] === "all") return { t: values.every((v) => v.t), f: values.some((v) => v.f) };
      if (word[0] === "any") return { t: values.some((v) => v.t), f: values.every((v) => v.f) };
      if (word[0] === "not") return values[0] ? { t: values[0].f, f: values[0].t } : ANY;
      return ANY;
    }
    if (expr[i] === "=") {
      i++;
      skip();
      if (expr[i] === '"') {
        i++;
        while (i < expr.length && expr[i] !== '"') i++;
        i++;
      }
      return ANY;
    }
    return word[0] === "test" ? { t: false, f: true } : ANY;
  }
  return !parse().t;
}

/** Blank every item behind a `#[cfg(…)]` attribute that makes it test-only (see [`testOnly`]), in both arrays. */
function blankTests(code, bare) {
  const flat = bare.join("");
  const re = /#(!?)\[cfg\(((?:[^()]|\((?:[^()]|\([^()]*\))*\))*)\)\]/g;
  let m;
  while ((m = re.exec(flat)) !== null) {
    const inner = m[2];
    if (!testOnly(inner)) continue;
    if (m[1] === "!") {
      blank(code, 0, code.length);
      blank(bare, 0, bare.length);
      return;
    }
    let p = m.index + m[0].length;
    for (;;) {
      while (p < bare.length && /\s/.test(bare[p])) p++;
      if (bare[p] === "#" && bare[p + 1] === "[") p = matchClose(bare, p + 1, "[", "]") + 1;
      else break;
    }
    let end = bare.length;
    let depth = 0;
    for (; p < bare.length; p++) {
      const ch = bare[p];
      if (ch === "(" || ch === "[") depth++;
      else if (ch === ")" || ch === "]") depth--;
      else if (depth === 0 && ch === ";") {
        end = p + 1;
        break;
      } else if (depth === 0 && ch === "{") {
        end = matchClose(bare, p, "{", "}") + 1;
        break;
      }
    }
    blank(code, m.index, end);
    blank(bare, m.index, end);
  }
}

/** A source scanned and cleared of its test code: `{ code, bare }` as strings (see [`scan`]). */
export function dropTests(src) {
  const { code, bare } = scan(src);
  blankTests(code, bare);
  return { code: code.join(""), bare: bare.join("") };
}

/** A function from an index to its 1-based line in `src`. */
export function lineIndex(src) {
  const starts = [0];
  for (let i = src.indexOf("\n"); i >= 0; i = src.indexOf("\n", i + 1)) starts.push(i + 1);
  return (idx) => {
    let lo = 0;
    let hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (starts[mid] <= idx) lo = mid;
      else hi = mid - 1;
    }
    return lo + 1;
  };
}

/** The `n`th (1-based) line of `src`, trimmed and cut for a report. */
export function lineText(src, n) {
  const line = src.split("\n")[n - 1] ?? "";
  const t = line.trim().replace(/\s+/g, " ");
  return t.length > 130 ? `${t.slice(0, 127)}...` : t;
}

// ---- ratchet and report ------------------------------------------------------------------------------------------------------------------

/** The entries of an exceptions file: a Map from key to `{ count, note }`. */
export function readExceptions(rel) {
  const map = new Map();
  if (!exists(rel)) return map;
  for (const raw of text(rel).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const parts = line.split("|").map((p) => p.trim());
    const count = Number.parseInt(parts[1], 10);
    if (parts.length < 2 || !Number.isInteger(count) || String(count) !== parts[1]) {
      console.error(`${rel}: not a "key | count | note" line: ${raw}`);
      process.exit(2);
    }
    map.set(parts[0], { count, note: parts.slice(2).join(" | ") });
  }
  return map;
}

/**
 * Compares what a check found with its exceptions file.
 *   found     Map key -> { count, lines: [detail lines] }
 *   file      the exceptions file, root-relative
 *   unit      what a count counts, for messages
 *   header    comment lines for a file that does not exist yet
 *   noteFor   (key, entry) => the note a new line gets under `--update --allow-raise`
 * Returns how many keys are listed and still at their number.
 */
export function ratchet(report, { found, file, unit, header, noteFor }) {
  const exc = readExceptions(file);
  if (args.update) {
    const out = new Map();
    for (const [key, f] of found) {
      const old = exc.get(key);
      if (!old) {
        if (args.allowRaise) out.set(key, { count: f.count, note: noteFor ? noteFor(key, f) : "" });
        else report.error(`not listing new violation ${key} (${f.count} ${unit}); fix it, or --update --allow-raise`);
      } else if (f.count > old.count && !args.allowRaise) {
        out.set(key, old);
        report.error(`not raising ${key} from ${old.count} to ${f.count} ${unit}; fix it, or --update --allow-raise`);
      } else out.set(key, { count: f.count, note: old.note });
    }
    let head = header;
    if (exists(file)) {
      const lead = [];
      for (const raw of text(file).split(/\r?\n/)) {
        if (raw.trim() === "" || raw.startsWith("#")) lead.push(raw);
        else break;
      }
      while (lead.length && lead[lead.length - 1].trim() === "") lead.pop();
      head = lead.join("\n");
    }
    const body = [...out].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)).map(([k, e]) => `${k} | ${e.count}${e.note ? ` | ${e.note}` : ""}`);
    writeFileSync(join(root, file), `${head}\n${body.join("\n")}${body.length ? "\n" : ""}`);
    report.note(`wrote ${file}: ${out.size} entries`);
    return out.size;
  }
  let equal = 0;
  for (const [key, f] of found) {
    const e = exc.get(key);
    if (!e) report.error(`NEW      ${key}: ${f.count} ${unit}; not in ${file}\n${f.lines.join("\n")}`);
    else if (f.count > e.count) report.error(`WORSE    ${key}: ${f.count} ${unit}, the ratchet is ${e.count}\n${f.lines.join("\n")}`);
    else if (f.count < e.count) report.error(`ratchet can be lowered: ${key} is down to ${f.count} ${unit} (${file} says ${e.count}); run with --update`);
    else equal++;
  }
  for (const key of exc.keys()) {
    if (!found.has(key)) report.error(`ratchet can be lowered: ${key} has none left; remove its line from ${file} (or run with --update)`);
  }
  return equal;
}

const LIMIT = 40;

export class Report {
  constructor(name) {
    this.name = name;
    this.errors = [];
    this.warnings = [];
    this.notes = [];
  }

  error(message) {
    this.errors.push(message);
  }

  warn(message) {
    this.warnings.push(message);
  }

  note(message) {
    this.notes.push(message);
  }

  /** Prints the one summary line, then what failed (all of it with -v, at most 40 entries otherwise), then the warnings with -v. */
  finish(summary) {
    const ok = this.errors.length === 0;
    console.log(`${ok ? "ok  " : "FAIL"}  ${this.name.padEnd(16)} ${summary}`);
    const indent = (s) => s.split("\n").map((l) => `        ${l}`).join("\n");
    const shown = args.verbose ? this.errors : this.errors.slice(0, LIMIT);
    for (const e of shown) console.log(indent(e));
    if (shown.length < this.errors.length) console.log(`        ... ${this.errors.length - shown.length} more (-v lists all)`);
    for (const n of this.notes) console.log(indent(n));
    if (args.verbose) for (const w of this.warnings) console.log(indent(`warn  ${w}`));
    process.exitCode = ok ? 0 : 1;
  }
}

/** The reverse of [`dropTests`]: only the test items of a source (everything else blanked), `code` flavour (strings kept). */
export function onlyTests(src) {
  const { code, bare } = scan(src);
  const kept = code.slice();
  blankTests(kept, bare);
  return code.map((c, i) => (kept[i] !== c ? c : c === "\n" || c === "\r" ? c : " ")).join("");
}
