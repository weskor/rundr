// no-desk: nothing in the repository reaches into `.desk/`.
//
// `.desk/` is the working folder of whoever builds rundr (plans, proof pictures, notes). It is excluded from git, so a file that reads from it, or a script that
// writes to it, works on one machine and fails on a fresh clone. A test's input goes in a `fixtures/` folder next to the code that reads it. Any text file of the
// repository (tracked, or new and not ignored) that names `.desk` fails, unless scripts/guardrails/no-desk-allow.txt lists it (`path | mentions | why`): those are
// documents that only say where a round of work was proven. A listed file may not mention it more often; one that mentions it less, or not at all, is a number to lower.
// Not looked at: vendor/, target/, lockfiles, binary files, and scripts/guardrails/ and scripts/guardrails.sh themselves (their own documentation and tests name the folder).
// Usage: scripts/guardrails.sh no-desk [-v] [--update [--allow-raise]]
import { Report, files, isText, lineIndex, lineText, ratchet, text } from "./lib.mjs";

// `.desk` as a path part, not the start of a longer word (`anomaly.hex.desktop` is a desktop file).
const DESK = /\.desk(?![A-Za-z0-9_])/g;

const report = new Report("no-desk");
const found = new Map();
let scanned = 0;
for (const file of files()) {
  if (file.startsWith("vendor/") || file.startsWith("target/") || file.startsWith("scripts/guardrails/") || file === "scripts/guardrails.sh" || /(^|\/)(Cargo\.lock|package-lock\.json|node_modules\/.*)$/.test(file)) continue;
  if (!isText(file)) continue;
  scanned++;
  const src = text(file);
  const hits = [...src.matchAll(DESK)];
  if (!hits.length) continue;
  const lineOf = lineIndex(src);
  found.set(file, { count: hits.length, lines: hits.map((m) => `  ${file}:${lineOf(m.index)}  names .desk: ${lineText(src, lineOf(m.index))}`) });
}

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/no-desk-allow.txt",
  unit: "mentions of .desk",
  header: `# path | mentions | why: the files that name \`.desk\`, which is excluded from git. Documents only: no code reads or writes it. A listed file may not mention it more often.\n# Refresh with scripts/guardrails.sh no-desk --update.`,
  noteFor: () => "a document that says where a round of work was proven",
});
report.finish(`${scanned} text files, ${listed} files name .desk and are listed (documents only)`);
