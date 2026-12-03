// dialog-size: a dialog takes one of OpenCode's presets, never a width or a height of its own.
//
// rundr builds a dialog through `change::next::dialog::Spec::new(key, title, size, close)`, which lays the card out with
// `opencode_ui::widgets::sized_modal` for an `opencode_ui::dialog::DialogSize` (Normal 480 x 368, Tall 480 x 600, Large 680 x 600,
// XLarge 880 x 680, Fullscreen). A surface that carries the accessibility role `dialog` or `alertdialog` and does not go through a preset is
// a violation, as is a width or height literal of 380 or more inside the function that draws one, and a `Spec::new` whose third argument is
// not a preset. A side sheet (a function named `sheet`) is the sheet, and a line that really needs a literal ends in `// dialog-size: ok`.
// Test code is not looked at. Violations are a ratchet per file (dialog-size-exceptions.txt, `path | count | note`).
// Usage: scripts/guardrails.sh dialog-size [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, text } from "./lib.mjs";

const ROLE = /\.role\(\s*"(?:alert)?dialog"\s*\)/g;
const PRESET = /\bDialogSize\b|\bsized_modal\b|\bwidgets::sized\b|\bSize::[A-Z]/;
const N = "(3[89][0-9]|[4-9][0-9]{2}|[0-9]{4,})(\\.[0-9]*)?";
const SIZE = new RegExp(`\\.(w|h|max_w|max_h|min_w|min_h)\\(\\s*${N}\\s*\\)|const ([A-Z_]+_)?(W|H|WIDTH|HEIGHT): f32 = ${N}\\s*;|\\((win_w|win_h)\\s*-\\s*[0-9]+(\\.[0-9]*)?\\)\\s*(\\.min\\(|/)`);
const OK = "dialog-size: ok";

/** The functions of a scanned source: `{ name, start, end }` with `end` the closing brace. */
function functions(bare) {
  const out = [];
  const re = /\bfn\s+([A-Za-z_]\w*)/g;
  let m;
  while ((m = re.exec(bare)) !== null) {
    let depth = 0;
    let p = m.index + m[0].length;
    let open = -1;
    for (; p < bare.length; p++) {
      const ch = bare[p];
      if (ch === "(" || ch === "[") depth++;
      else if (ch === ")" || ch === "]") depth--;
      else if (depth === 0 && ch === ";") break;
      else if (depth === 0 && ch === "{") {
        open = p;
        break;
      }
    }
    if (open < 0) continue;
    let d = 0;
    let end = bare.length - 1;
    for (let k = open; k < bare.length; k++) {
      if (bare[k] === "{") d++;
      else if (bare[k] === "}" && --d === 0) {
        end = k;
        break;
      }
    }
    out.push({ name: m[1], start: m.index, end });
  }
  return out;
}

/** The top-level arguments of the call whose `(` is at `open`: as slices of `code`. */
function callArgs(code, bare, open) {
  const args = [];
  let depth = 0;
  let from = open + 1;
  for (let k = open; k < bare.length; k++) {
    const ch = bare[k];
    if (ch === "(" || ch === "[" || ch === "{") depth++;
    else if (ch === ")" || ch === "]" || ch === "}") {
      depth--;
      if (depth === 0) {
        args.push(code.slice(from, k).trim());
        return args;
      }
    } else if (ch === "," && depth === 1) {
      args.push(code.slice(from, k).trim());
      from = k + 1;
    }
  }
  return args;
}

const report = new Report("dialog-size");
const found = new Map();
let sites = 0;
let specs = 0;
const add = (file, line, message, src) => {
  const f = found.get(file) ?? { count: 0, lines: [] };
  f.count++;
  f.lines.push(`  ${file}:${line}  ${message}: ${lineText(src, line)}`);
  found.set(file, f);
};

for (const file of files()) {
  if (!file.endsWith(".rs") || !(file.startsWith("app/src/") || file.startsWith("crates/features/") || file.startsWith("crates/rundr-ui/src/")) || isTestPath(file)) continue;
  const src = text(file);
  if (!/dialog|Spec::new/.test(src)) continue;
  const { code, bare } = dropTests(src);
  const lineOf = lineIndex(src);
  const lines = src.split("\n");
  const codeLines = code.split("\n");
  const fns = functions(bare);

  for (const m of bare.matchAll(/\bSpec::new\s*\(/g)) {
    const open = m.index + m[0].length - 1;
    const third = callArgs(code, bare, open)[2] ?? "";
    const line = lineOf(m.index);
    if (/^(?:\w+::)*(?:DialogSize|Size)::[A-Z]\w*$/.test(third) || /^size$/.test(third)) specs++;
    else if (!lines[line - 1].includes(OK)) add(file, line, `Spec::new without a DialogSize preset (third argument \`${third}\`)`, src);
  }

  const checked = new Set();
  for (const m of code.matchAll(ROLE)) {
    sites++;
    const line = lineOf(m.index);
    const fn = fns.filter((f) => f.start <= m.index && m.index <= f.end).sort((a, b) => b.start - a.start)[0];
    if (!fn) {
      add(file, line, "a dialog surface outside any function", src);
      continue;
    }
    const body = bare.slice(fn.start, fn.end + 1);
    const sheet = /sheet/i.test(fn.name);
    if (!(PRESET.test(body) || sheet || lines[line - 1].includes(OK))) add(file, line, `role dialog drawn in \`${fn.name}\` without a DialogSize preset`, src);
    if (checked.has(fn.start)) continue;
    checked.add(fn.start);
    for (let l = lineOf(fn.start); l <= lineOf(fn.end); l++) {
      if (SIZE.test(codeLines[l - 1] ?? "") && !lines[l - 1].includes(OK)) add(file, l, `a dialog's own size in \`${fn.name}\``, src);
    }
  }
}

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/dialog-size-exceptions.txt",
  unit: "violations",
  header: `# path | violations | note: dialog-like surfaces that size themselves or are not built through a DialogSize preset. A listed file may not get worse.\n# Refresh with scripts/guardrails.sh dialog-size --update.`,
});
report.finish(`${specs} dialogs built by Spec::new with a preset, ${sites} role=dialog surfaces, ${listed} files ratcheted`);
