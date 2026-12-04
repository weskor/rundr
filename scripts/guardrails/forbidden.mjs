// forbidden: things that do not belong in the repository.
//
//   todo!, unimplemented!, dbg!      in any Rust code under app/ and crates/ (comments and strings are not code)
//   ignore                           `#[ignore]` without a reason string (`#[ignore = "why"]`), and a doc test fenced ```ignore (it cannot carry one)
//   println!, print!                 in non-test library and window code (stdout is a command line program's channel: main.rs, build.rs, src/bin/,
//                                    examples/, cli.rs and test code are; `eprintln!` is a diagnostic and is fine)
//   personal-path                    /home/<name>, /Users/<name> and C:\Users\<name> in any tracked text file, unless <name> is a placeholder
//                                    (forbidden-allow.txt, `name: dev`). `/home/<name>/.herdr` is allowed only where forbidden-allow.txt lists the file
//                                    (`herdr: <path> | why`): rundr's worktree convention is `~/.herdr/worktrees/<repo>/<branch>`
//   tailnet                          a `*.ts.net` hostname (except `*.example.ts.net`)
//   scene-view                       a scene makes a Changes view by any way but the window's own (`Rundr::change_fresh_view`, `change_view`): `ChangeView::new(` or
//                                    `ChangeView::ready(` in a scene file (app/src/scenes.rs, app/src/scenes/, crates/features/*/src/scenes*) draws a view with none of the
//                                    person's settings (wrapped lines, hidden whitespace, layout, discussion, kind rules), so a render shows what nobody has
// Not looked at: vendor/, target/, lockfiles, binary files, and scripts/guardrails/ itself. Violations are a ratchet per rule and file
// (forbidden-exceptions.txt, `<rule>:<path> | count | note`).
// Usage: scripts/guardrails.sh forbidden [-v] [--update [--allow-raise]]
import { Report, dropTests, exists, files, isCliPath, isTestPath, isText, lineIndex, lineText, ratchet, scan, text } from "./lib.mjs";

const ALLOW = "scripts/guardrails/forbidden-allow.txt";
const placeholders = new Set();
const herdrFiles = new Set();
if (exists(ALLOW)) {
  for (const raw of text(ALLOW).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const m = /^(name|herdr):\s*([^|]+?)\s*(?:\|.*)?$/.exec(line);
    if (!m) {
      console.error(`${ALLOW}: not a "name: <placeholder>" or "herdr: <path> | why" line: ${raw}`);
      process.exit(2);
    }
    (m[1] === "name" ? placeholders : herdrFiles).add(m[2]);
  }
}

const report = new Report("forbidden");
const found = new Map();
const add = (rule, file, line, message, src) => {
  const key = `${rule}:${file}`;
  const f = found.get(key) ?? { count: 0, lines: [] };
  f.count++;
  f.lines.push(`  ${file}:${line}  ${message}: ${lineText(src, line)}`);
  found.set(key, f);
};

const PATHS = /(?:(?<![\w.~/-])(\/home|\/Users)\/|\b[A-Za-z]:[\\/]Users[\\/])([A-Za-z_][\w.-]*)([\\/]\.herdr\b)?/g;
const TAILNET = /\b[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.ts\.net\b/g;

let scanned = 0;
for (const file of files()) {
  if (file.startsWith("vendor/") || file.startsWith("target/") || file.startsWith("scripts/guardrails/") || /(^|\/)(Cargo\.lock|package-lock\.json|node_modules\/.*)$/.test(file)) continue;
  if (!isText(file)) continue;
  scanned++;
  const src = text(file);
  const lineOf = lineIndex(src);

  if (file.endsWith(".rs") && (file.startsWith("app/") || file.startsWith("crates/"))) {
    const scanned1 = scan(src);
    const code = scanned1.code.join("");
    const bare = scanned1.bare.join("");
    for (const m of bare.matchAll(/\b(todo|unimplemented|dbg)!/g)) add(m[1], file, lineOf(m.index), `${m[1]}!`, src);
    for (const m of bare.matchAll(/#\[\s*ignore\s*(?:=\s*"([^"]*)")?\s*\]/g)) {
      // The reason is a string: read it where the strings are still there.
      const reason = /=/.test(m[0]) ? /"([^"]*)"/.exec(code.slice(m.index, m.index + m[0].length))?.[1] : undefined;
      if (reason === undefined || reason.trim() === "") add("ignore", file, lineOf(m.index), "#[ignore] without a reason", src);
    }
    for (const m of src.matchAll(/^\s*\/\/[/!]\s*`{3,}[a-z,]*\bignore\b/gm)) add("ignore", file, lineOf(m.index), "a doc test fenced ignore", src);
    if (/^(app\/src\/scenes\.rs|app\/src\/scenes\/|crates\/features\/[^/]+\/src\/scenes)/.test(file) && !isTestPath(file)) {
      for (const m of dropTests(src).bare.matchAll(/\b(?:Change|ChangeView)\s*(?:::\s*<[^>]*>\s*)?::\s*(?:new|ready)\s*\(/g)) add("scene-view", file, lineOf(m.index), "a scene makes a Changes view without the window's settings (use Rundr::change_view or change_fresh_view)", src);
    }
    if (!isTestPath(file) && !isCliPath(file)) {
      const live = dropTests(src).bare;
      for (const m of live.matchAll(/\b(?:println|print)!/g)) add("println", file, lineOf(m.index), "println! outside CLI code", src);
    }
  }

  for (const m of src.matchAll(PATHS)) {
    const name = m[2];
    const herdr = m[3] !== undefined;
    if (placeholders.has(name) || (herdr && herdrFiles.has(file))) continue;
    const line = lineOf(m.index);
    add("personal-path", file, line, herdr ? `a personal .herdr path (${name})` : `a personal path (${name})`, src);
  }
  for (const m of src.matchAll(TAILNET)) {
    if (/(^|\.)example\.ts\.net$/.test(m[0])) continue;
    add("tailnet", file, lineOf(m.index), `a tailnet hostname (${m[0]})`, src);
  }
}

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/forbidden-exceptions.txt",
  unit: "violations",
  header: `# <rule>:<path> | count | note: what forbidden.mjs finds today. A listed entry may not get worse.\n# Refresh with scripts/guardrails.sh forbidden --update.`,
});
report.finish(`${scanned} text files, ${listed} ratcheted leftovers (${placeholders.size} placeholder names, ${herdrFiles.size} files with a documented .herdr path)`);
