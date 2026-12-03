// no-direct-spawn: the window starts a program through one of its seams, not wherever it likes.
//
// In app/src and crates/features (a feature crate starts a process only through a seam too), outside test code, every place that starts a process is a "site": `Command::new(`, `spawn::command(` (rundr_core's
// `spawn::command`, which is `Command::new` with the Windows console window turned off), `openpty`, `forkpty`, `posix_spawn`. A site is allowed
// only in a file listed in spawn-seams.txt (`path | sites | seam: what it starts and how it is faked`): the file is that seam, or the one place
// that feeds it. A new site in a listed file, or in a new file, fails: go through the seam instead (`open_in::launch` for editors and file managers,
// `git::run` / `git::capture` for git and the core's `hc`, `rundr_explain`'s forge runner for `gh` / `glab`, the agent and terminal spawner in
// `rundr_core` for terminals). Each listed file must name its seam. Process launching in crates/ is not looked at: those are the seams.
// Usage: scripts/guardrails.sh no-direct-spawn [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, readExceptions, text } from "./lib.mjs";

const SITES = /\bCommand::new\s*\(|\bspawn::command\s*\(|\b(?:openpty|forkpty|posix_spawn\w*)\b/g;
const FILE = "scripts/guardrails/spawn-seams.txt";

const report = new Report("no-direct-spawn");
const found = new Map();
let scanned = 0;
let sites = 0;
for (const file of files()) {
  if (!file.endsWith(".rs") || !(file.startsWith("app/src/") || file.startsWith("crates/features/")) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { bare } = dropTests(src);
  const lineOf = lineIndex(src);
  const hits = [...bare.matchAll(SITES)];
  if (!hits.length) continue;
  sites += hits.length;
  found.set(file, { count: hits.length, lines: hits.map((m) => `  ${file}:${lineOf(m.index)}  starts a process: ${lineText(src, lineOf(m.index))}`) });
}

for (const [file, e] of readExceptions(FILE)) {
  if (!/^seam:\s*\S/.test(e.note)) report.error(`${file}: its line in ${FILE} must say \`seam: <the seam it is, or feeds>\``);
}
const listed = ratchet(report, {
  found,
  file: FILE,
  unit: "process launches",
  header: `# path | sites | seam: the files of app/src that start a process, and the seam each one is or feeds. A new site fails; so does a file not listed here.\n# Refresh with scripts/guardrails.sh no-direct-spawn --update.`,
  noteFor: () => "seam: (name it)",
});
report.finish(`${scanned} source files, ${sites} launch sites in ${listed} listed seam files`);
