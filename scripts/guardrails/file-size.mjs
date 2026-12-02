// file-size: a Rust file that grows past a limit is split before it grows more.
//
//   source files (every tracked .rs under app/ and crates/; not vendor/, not target/): warn over 800 lines, error over 1500
//   test files (tests/ folders, tests.rs, *tests.rs, *_test.rs):                       warn over 1500 lines, error over 3000
//
// An error is a ratchet (file-size-exceptions.txt, `path | lines | note`): a listed file may not grow, and may not stay listed when it shrank.
// Usage: scripts/guardrails.sh file-size [-v] [--update [--allow-raise]]
import { Report, countLines, files, isTestPath, ratchet, text } from "./lib.mjs";

const SRC = { warn: 800, error: 1500 };
const TEST = { warn: 1500, error: 3000 };

const report = new Report("file-size");
const found = new Map();
const warned = [];
let total = 0;
for (const f of files()) {
  if (!f.endsWith(".rs") || !(f.startsWith("app/") || f.startsWith("crates/"))) continue;
  total++;
  const lines = countLines(text(f));
  const test = isTestPath(f);
  const limit = test ? TEST : SRC;
  if (lines > limit.error) found.set(f, { count: lines, lines: [`  ${f}: ${lines} lines, the limit for ${test ? "a test file" : "a source file"} is ${limit.error}; split a module out`] });
  else if (lines > limit.warn) warned.push({ f, lines, test });
}
warned.sort((a, b) => b.lines - a.lines || (a.f < b.f ? -1 : 1));
for (const w of warned) report.warn(`${String(w.lines).padStart(5)}  ${w.f}${w.test ? " (test file)" : ""}`);

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/file-size-exceptions.txt",
  unit: "lines",
  header: `# path | lines | note: files over their error limit (source 1500, test 3000 lines). A listed file may not grow; when it shrinks, lower its number.\n# Refresh with scripts/guardrails.sh file-size --update.`,
});
report.finish(`${total} .rs files, ${listed} ratcheted over the limit, ${warned.length} over the warn limit (source 800, test 1500; -v lists them)`);
