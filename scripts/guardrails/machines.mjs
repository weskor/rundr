// machines: behaviour with modes or phases is an explicit state machine (docs/architecture.md, "Explicit state machines"; OpenCode (Rune)'s AGENTS.md rule).
//
//   machines       every module listed in machines.txt (`path | table test | note`) exports a `State` (or `Phase`, or `Nav`), a `pub enum Event` and a `pub fn step`, and has
//                  a transition-table test: a file that calls `machine_table::check(` in a test named `every_state_meets_every_event`
//   undeclared     a module that looks like a machine (an `enum Event` and a `fn step(` in the same non-test file) that machines.txt does not list
//   flags          a field that is a bool in a phase's name (`pending`, `loading`, `running`, `checking`, ...) in non-test code of app/src, crates/features and crates/rundr-change (the model that came out of app/src/change): today's are the known flag-encoded
//                  behaviours of the inventory, a ratchet per file (machines-flags.txt, `path | count | note`). A new one fails: make the behaviour a machine; the count can only
//                  go down (a conversion lowers it: run with --update).
// Usage: scripts/guardrails.sh machines [-v] [--update [--allow-raise]]
import { Report, dropTests, exists, files, isTestPath, lineIndex, lineText, ratchet, text } from "./lib.mjs";

const LIST = "scripts/guardrails/machines.txt";
const FLAGS = "scripts/guardrails/machines-flags.txt";

const report = new Report("machines");

// ---- the list ------------------------------------------------------------------------------------------------------------------------------

const listed = new Map();
for (const raw of exists(LIST) ? text(LIST).split(/\r?\n/) : []) {
  const line = raw.trim();
  if (!line || line.startsWith("#")) continue;
  const parts = line.split("|").map((p) => p.trim());
  if (parts.length < 3 || !parts[0] || !parts[1]) {
    console.error(`${LIST}: not a "module | table test | note" line: ${raw}`);
    process.exit(2);
  }
  listed.set(parts[0], { table: parts[1], note: parts.slice(2).join(" | ") });
}

for (const [path, { table }] of listed) {
  if (!exists(path)) {
    report.error(`${path}: listed in ${LIST} and not there`);
    continue;
  }
  const { bare } = dropTests(text(path));
  if (!/\bpub\s+enum\s+(State|Phase|Nav)\b/.test(bare)) report.error(`${path}: a machine exports its state: \`pub enum State\` (or \`Phase\`, \`Nav\`)`);
  if (!/\bpub\s+enum\s+Event\b/.test(bare)) report.error(`${path}: a machine exports its events: \`pub enum Event\``);
  if (!/\bpub\s+fn\s+step\b/.test(bare)) report.error(`${path}: a machine has one transition function: \`pub fn step\``);
  if (!exists(table)) {
    report.error(`${path}: its transition-table test ${table} is not there`);
    continue;
  }
  const t = text(table);
  if (!/machine_table::check\s*\(/.test(t) || !/fn\s+every_state_meets_every_event\b/.test(t)) {
    report.error(`${path}: ${table} must hold \`fn every_state_meets_every_event\`, which calls \`machine_table::check(\` (every state against every event)`);
  }
}

// ---- machine-shaped modules that are not listed, and the phase flags ------------------------------------------------------------------------

let scanned = 0;
const flagged = new Map();
const FLAG = /^[ \t]*(?:pub(?:\([a-z:]+\))?[ \t]+)?(pending|loading|running|busy|checking|probing|refreshing|reloading|behind|failing|stale|started|moved|waiting|armed|due|dismissed|playing|closing|searching|creating|opened|open|dirty|failed|done|paused|forced|given_up)[ \t]*:[ \t]*(?:std::cell::)?(?:Cell<)?bool>?[ \t]*,/gm;
for (const file of files()) {
  if (!file.endsWith(".rs") || !(file.startsWith("app/src/") || file.startsWith("crates/")) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { bare } = dropTests(src);
  if (/\benum\s+Event\b/.test(bare) && /\bfn\s+step\s*\(/.test(bare) && !listed.has(file)) {
    report.error(`${file}: looks like a state machine (an \`enum Event\` and a \`fn step\`) and is not in ${LIST}: list it with its transition-table test`);
  }
  if (file.startsWith("app/src/") || file.startsWith("crates/features/") || file.startsWith("crates/rundr-change/") || file.startsWith("crates/rundr-core/") || file.startsWith("crates/rundr-shell/")) {
    const lineOf = lineIndex(src);
    const hits = [...bare.matchAll(FLAG)];
    if (hits.length) {
      flagged.set(file, {
        count: hits.length,
        lines: hits.map((m) => {
          const at = lineOf(m.index + m[0].indexOf(m[1]));
          return `  ${file}:${at}  a phase kept as a bool: ${lineText(src, at)}`;
        }),
      });
    }
  }
}

// ---- the flags that are left ----------------------------------------------------------------------------------------------------------------
// What each file's flags are, for a new line of the ratchet file (an existing line keeps its own note): the inventory's verdicts.
const NOTES = {
  "crates/rundr-change/src/commitpick.rs": "a picker row's done: every line of the commit that counts is seen, derived from the coverage (leave)",
  "crates/rundr-change/src/discuss.rs": "request discussions: forced and running, as the watcher's slots (convert with the watcher)",
  "crates/rundr-change/src/lib.rs": "ChangeUi.open and the search's open: whether the view exists for the space, persisted, and whether `/` is typing (leave)",
  "app/src/change/commitpick.rs": "the source picker's listing: open and done (convert with the review source)",
  "crates/rundr-change/src/cover.rs": "coverage save: the failing latch, shared by every view of a session (convert)",
  "app/src/change/diagram.rs": "the diagram's own draw loop: playing is a clock, no modes (leave)",
  "crates/rundr-change/src/files.rs": "Review's file list: stale and busy beside its loading state (convert with the review source)",
  "crates/rundr-change/src/fixture.rs": "a scene's stale-walkthrough data (leave: fixture)",
  "crates/rundr-change/src/parts.rs": "the view's started and moved: the dwell gate (convert: the dwell gate)",
  "app/src/change/excerpt.rs": "a stale excerpt: derived from the diff, no mode (leave)",
  "crates/rundr-change/src/notes.rs": "notes save: the failing latch (convert with cover)",
  "app/src/change/notices.rs": "a notice's busy mark: derived each frame from the view (leave)",
  "app/src/change/plan.rs": "the walkthrough plan's refetch: stale beside PlanState (convert)",
  "app/src/change/refresh.rs": "the range's freshness: checking and refreshing, a check superseded by a refresh stays checking (convert)",
  "app/src/change/uncommitted.rs": "the working tree's freshness: probing, behind and reloading (convert)",
  "crates/rundr-change/src/walk.rs": "walkthrough playback: playing and closing beside the voice fields (convert)",
  "app/src/core_sync.rs": "a fact about a terminal's folder, not a phase (leave)",
  "crates/features/files/src/lib.rs": "FilesUi.open: whether the pane's tab exists, persisted (leave)",
  "app/src/requests.rs": "the request watcher's slots: running, open and given_up (convert)",
  "app/src/requests/details.rs": "request details: forced and running, as the watcher's slots (convert with the watcher)",
  "app/src/requests/discussion.rs": "request discussions: forced and running, as the watcher's slots (convert with the watcher)",
  "crates/features/settings/src/lib.rs": "Page.open: whether the page is shown; its machines hear Leave (leave)",
  "crates/rundr-shell/src/spaces.rs": "the sidebar's held new spaces: started and a wake armed (leave: a debounce)",
  "app/src/speech/mod.rs": "speech: the utterance's playing and the sticky failed latch (convert with playback)",
  "app/src/toolbox/dictation/mod.rs": "dictation: the OS check beside its machine (convert)",
  "crates/features/worktree/src/model.rs": "a fact about a checkout (uncommitted changes), not a phase (leave)",
};

const left = ratchet(report, {
  found: flagged,
  file: FLAGS,
  unit: "phase flags",
  header: `# path | phase flags | the behaviour: the bool fields in a phase's name (pending, loading, running, checking, ...) left in non-test code of app/src, crates/features, crates/rundr-change and crates/rundr-core. They are the inventory's\n# flag-encoded behaviours that are not machines yet. A new one fails; a conversion lowers its file's number: scripts/guardrails.sh machines --update.`,
  noteFor: (key) => NOTES[key] ?? "(name the behaviour)",
});
const total = [...flagged.values()].reduce((n, f) => n + f.count, 0);
report.finish(`${listed.size} machines, each with its transition table; ${scanned} source files, ${total} phase flags in ${left} files at their ratchet`);
