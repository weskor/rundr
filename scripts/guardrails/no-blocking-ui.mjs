// no-blocking-ui: what the window's thread runs never waits for a socket, a process or the disk, except where a seam says why that is bounded.
//
// In app/src and crates/features (the view builders, the key and pointer handlers, the poll and the host impls: everything the UI thread runs), outside test code, scenes, stories and fixtures, and outside
// the closures handed to a worker (`spawn(..)`, `spawn_check(..)`, `background(..)`, `files_job(..)`, `files_check(..)`, and the goodbye's `bye.add(..)`, which run on a thread of their own), a **site** is a call that blocks:
//   - the disk:    `std::fs`/`fs::` reads, writes, listings and stats, `File::open`, `OpenOptions`, `.exists()`, `.is_dir()`, `.is_file()`, `.metadata()`, `.canonicalize()`, `write_atomic`, `read_to_string`
//   - a socket:    `UnixStream`, `TcpStream`, the engine's blocking client (`client.run`, `.poll`, `.reload`, `.create`, `.pause`, `.held_action`, `.queue`, ... , `say_watch`, `ipc::Client`)
//   - herdr-core:  every blocking function of the core's client: `core.call(..)`, `.call_timeout`, `.run`, `.send`, `.label`, `.read`, `.wait`, `.templates`, `.start`, `.run_template`, `.attach`,
//                  `.attach_with_history`, `.subscribe`, `.get`, `Core::connect`, and the layout document's round (`mirror_sync::round`, `round_timeout`)
//   - a process:   `git::run`, `git::capture` (the runner waits for git)
// A file with sites is listed in no-blocking-ui-seams.txt (`path | sites | seam: what it does and why it is bounded`); a new site in a listed file (WORSE) or in a new file fails, and so does a number that could be
// lowered. The list only shrinks. The engine's commands are never a seam: they are sent through `autos_send` (`crates/features/automations-ui/src/calls.rs`) and answered as an event.
// Usage: scripts/guardrails.sh no-blocking-ui [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, readExceptions, text } from "./lib.mjs";

const SITES = new RegExp(
  [
    String.raw`\b(?:std::)?fs::(?:read|read_to_string|read_dir|read_link|write|rename|copy|remove_file|remove_dir|remove_dir_all|create_dir|create_dir_all|metadata|symlink_metadata|canonicalize|File|OpenOptions|hard_link|set_permissions)\b`,
    String.raw`\bFile::(?:open|create|options)\b`,
    String.raw`\bOpenOptions::new\b`,
    // A directory entry's or a file type's own `is_dir()` is data already read: `e`, `a`, `b`, `ty`, `t`, `m`, `meta` are what the file listings and metadata are called.
    String.raw`(?<!\b(?:e|a|b|ty|t|m|meta))\.(?:exists|is_dir|is_file|metadata|canonicalize|read_dir|try_exists|symlink_metadata)\s*\(\s*\)`,
    String.raw`\bwrite_atomic\s*\(`,
    String.raw`\bread_to_string\s*\(`,
    String.raw`\b(?:UnixStream|TcpStream|UnixListener)\b`,
    String.raw`\.client\.(?:run|run_once|poll|reload|create|update|duplicate|delete|pause|resume|approve_shell|set_override|apply_settings|restore_defaults|run_now|deliver_now|skip_waiting|forget_workspace|held_action|queue|present|migrate_tell|seed_defaults|watch)\s*\(`,
    String.raw`(?<!fn )(?<![.\w])say_watch\s*\(`,
    String.raw`\bipc::Client\b`,
    String.raw`\bcore\.(?:call|call_timeout|run|send|label|read|wait|templates|start|run_template|attach|attach_with_history|subscribe|get|connect)\s*\(`,
    String.raw`\bmirror_sync::round(?:_timeout)?\s*\(`,
    String.raw`\bCore::connect\s*\(`,
    String.raw`\bgit::(?:run|capture)\s*\(`,
  ].join("|"),
  "g",
);
const WORKERS = /\b(?:spawn|spawn_check|background|files_job|files_check)\s*\(|\bbye\.add\s*\(/g;
const FILE = "scripts/guardrails/no-blocking-ui-seams.txt";
const SCENEISH = /(^|\/)(scenes?|stories|fixtures?)(\.rs|\/)|(^|\/)(scenes|stories|fixture)[^/]*\.rs$|(^|\/)scene_[^/]*\.rs$/;

/** `src` with the argument lists of worker calls blanked: what a thread of its own runs is not the window's. */
function withoutWorkers(src) {
  const out = src.split("");
  for (const m of src.matchAll(WORKERS)) {
    let depth = 1;
    let i = m.index + m[0].length;
    const start = i;
    for (; i < src.length && depth > 0; i++) {
      if (src[i] === "(") depth++;
      else if (src[i] === ")") depth--;
    }
    // A definition (`fn spawn(&self, ..) {`) only blanks its parameters; a call blanks the closure it hands over.
    for (let k = start; k < i - 1; k++) if (out[k] !== "\n") out[k] = " ";
  }
  return out.join("");
}

const report = new Report("no-blocking-ui");
const found = new Map();
let scanned = 0;
let sites = 0;
for (const file of files()) {
  if (!file.endsWith(".rs") || !(file.startsWith("app/src/") || file.startsWith("crates/features/")) || isTestPath(file) || SCENEISH.test(file)) continue;
  scanned++;
  const src = text(file);
  const { bare } = dropTests(src);
  const lineOf = lineIndex(src);
  const hits = [...withoutWorkers(bare).matchAll(SITES)];
  if (!hits.length) continue;
  sites += hits.length;
  found.set(file, { count: hits.length, lines: hits.map((m) => `  ${file}:${lineOf(m.index)}  blocks the window's thread: ${lineText(src, lineOf(m.index))}`) });
}

for (const [file, e] of readExceptions(FILE)) {
  if (!/^seam:\s*\S/.test(e.note)) report.error(`${file}: its line in ${FILE} must say \`seam: <what it does, and why that is bounded>\``);
}
const listed = ratchet(report, {
  found,
  file: FILE,
  unit: "blocking sites",
  header: `# path | sites | seam: what the window's thread does there and why it is bounded. A new site fails; so does a file not listed here; the numbers only shrink.\n# The engine's commands are never here: they go through \`autos_send\` and come back as an event. Refresh with scripts/guardrails.sh no-blocking-ui --update.`,
  noteFor: () => "seam: (name it)",
});
report.finish(`${scanned} source files, ${sites} blocking sites in ${listed} listed seam files`);
