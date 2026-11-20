# explain-mr: architecture (v1)

One Electron app with two linked modes (Walkthrough, Review) over a local git checkout, plus a
generator CLI the app spawns. Source of truth for requirements: `.desk/BRIEF.md`.

## 1. Stack and layout

- Electron (current stable), React 19, TypeScript `strict`, Vite for the renderer, esbuild for
  main, preload and the CLI (three node bundles in `dist/`). npm, lockfile committed later by Wes.
- Renderer deps: `zustand` (state), `motion` (diagram and transcript animation),
  `@dagrejs/dagre` (diagram layout), `highlight.js` core + common languages (per-line syntax
  colour, cached per file), `@fontsource/ibm-plex-sans`, `@fontsource/ibm-plex-mono` (bundled, no
  network). No component library, no CSS framework: hand CSS on the tokens in section 8.
- Tests: `vitest` (unit), `@playwright/test` with `_electron` (e2e, `workers: 1`, under
  `xvfb-run -a` on Linux so no window appears on Wes's desktop).

```
tools/explain-mr/
  package.json  tsconfig.json  vite.config.ts  build.mjs  .gitignore  README.md
  scripts/loadcheck.mjs        # game/load probe, prints jobs=N (section 9)
  src/shared/                  # pure, no node/electron imports; used by every side
    types.ts  coverage.ts  notesExport.ts  lockfiles.ts  ipc.ts
  src/core/                    # node only: git, diff, sessions, stores, search
    git.ts  diff.ts  change.ts  paths.ts  store.ts  search.ts
  src/core/gen/                # generator
    env.ts  llm.ts  prompt.ts  validate.ts  generate.ts  fallback.ts
  src/cli/main.ts              # `explain-mr` CLI
  src/main/                    # electron main: window, ipc, spawning the CLI
  src/preload/index.ts         # contextBridge: window.emr (shared/ipc.ts)
  src/renderer/
    main.tsx  App.tsx  styles/{tokens,base}.css
    state/store.ts  keys.ts    # shared store and key sequencer (shell-owned)
    shell/                     # top bar, status line, command line, confirm, toasts, start screen, help
    walkthrough/               # mode 1
    review/                    # mode 2
  tests/unit/**  tests/e2e/**  tests/fixtures/**
  shots/                       # screenshots (kept)
```

## 2. Shared types (`src/shared/types.ts`, verbatim contract)

```ts
export type Sha = string;            // full 40-hex
export type HunkId = string;         // 12-hex: sha1(path + "\n" + header + "\n" + raw body lines)
export type Marker = ' ' | '+' | '-';

export interface DiffLine { marker: Marker; text: string; oldNo: number | null; newNo: number | null; noEol?: true }
export interface Hunk {
  id: HunkId; ref: string;           // ref = "H1".."Hn", numbered over the whole diff in order
  header: string;                    // the full "@@ -a,b +c,d @@ section" line
  oldStart: number; oldLines: number; newStart: number; newLines: number; section: string;
  lines: DiffLine[];
}
export type FileStatus = 'added' | 'modified' | 'deleted' | 'renamed';
export interface DiffFile {
  path: string; oldPath: string | null; status: FileStatus;
  binary: boolean; isLock: boolean;  // isLock from shared/lockfiles.ts
  additions: number; deletions: number; hunks: Hunk[];
}
export interface DiffModel { base: Sha; head: Sha; files: DiffFile[] }

export type ChangeSpec = { repo: string; title?: string; description?: string } &
  ({ range: string } | { pr: string } | { commit: string });
export interface Commit { sha: Sha; subject: string; body: string }
export interface ResolvedChange {
  repoRoot: string; repoKey: string; base: Sha; head: Sha;
  title: string; description: string; commits: Commit[];
  pr: number | null; forge: 'github' | 'gitlab' | null; label: string; // label e.g. "nudge #12", "rundr 479b583"
}

export type NodeKind = 'file' | 'module' | 'function' | 'type' | 'data' | 'actor' | 'external' | 'test' | 'config';
export interface WNode { id: string; label: string; kind: NodeKind; detail?: string }
export interface WEdge { from: string; to: string; label?: string }
export interface Step {
  id: string; title: string;
  narration: string;                 // plain text transcript, 20..90 words
  hunkId: HunkId; hunkRef: string; path: string;
  lineStart: number; lineEnd: number; // inclusive indices into hunk.lines, set by the validator
  excerpt: string;                   // "\n"-joined lines, each marker + text, equal to hunk.lines[lineStart..lineEnd]
  focus: string[];                   // node ids lit in this step, >= 1
  edges: [string, string][];         // edges active in this step (subset of walkthrough.edges)
}
export interface WalkthroughMeta {
  generatedAt: string; cli: 'claude' | 'omp' | 'none'; model: string | null;
  attempts: number; base: Sha; head: Sha; fallbackReasons?: string[];
}
export interface Walkthrough {
  version: 1; kind: 'walkthrough' | 'summary';
  title: string; summary: string;
  nodes: WNode[]; edges: WEdge[]; steps: Step[];   // kind 'summary': all three empty
  meta: WalkthroughMeta;
}

export interface HunkCoverage { seen: number[]; marked?: true; via: { review?: true; walkthrough?: true } }
export interface CoverageFile { version: 1; hunks: Record<HunkId, HunkCoverage> }  // seen: sorted indices into hunk.lines, changed lines only
export interface Note {
  id: string; hunkId: HunkId; path: string; scope: 'line' | 'hunk';
  lineIdx: number | null; oldNo: number | null; newNo: number | null;
  quote: string | null;              // the marker+text of the line for scope 'line'
  body: string; createdAt: string; updatedAt: string;
}
export interface NotesFile { version: 1; notes: Note[] }

export interface SessionData {
  id: string;                        // `${repoKey}/${base12}..${head12}`
  change: ResolvedChange; diff: DiffModel;
  walkthrough: Walkthrough | null; coverage: CoverageFile; notes: NotesFile;
  dwellMs: { line: number; step: number };  // from env, see section 5
}
```

## 3. Core (`src/core/`, node, no electron imports)

All git access is `execFile('git', [...args])`: argument arrays, never a shell, `-c core.quotePath=false`,
`GIT_OPTIONAL_LOCKS=0`, `--no-ext-diff --no-textconv`. User-supplied revisions are rejected when they start
with `-` and resolved with `git rev-parse --verify --end-of-options <rev>^{commit}`; only full SHAs go further.
The reviewed repo is read through its object database; the working tree is never read or written.

| Function | Contract |
|---|---|
| `resolveChange(spec): Promise<ResolvedChange>` | `range` `a..b` diffs `a` to `b`; `a...b` diffs merge-base to `b`. `commit` is `sha^..sha`. `pr` must match `^[0-9]{1,9}$`, else throw before any spawn; forge from the `origin` URL host (github → `gh pr view <n> --json title,body,baseRefOid,headRefOid`, gitlab → `glab mr view <n> -F json`), run with cwd = repo; base = merge-base(baseOid, headOid). If the head object is missing locally: `git fetch --no-tags origin pull/<n>/head` (gitlab: `merge-requests/<n>/head`); that is the only write, and it adds objects and FETCH_HEAD, no refs. `spec.title/description` override the forge's. `commits` from `git log --reverse base..head`. `repoKey` = `<basename>-<sha1(realpath(git common dir))[0..8]>`. |
| `loadDiff(repoRoot, base, head): Promise<DiffModel>` | `git diff --no-color -M --unified=3 --full-index base head`, parsed by `parseDiff(text, base, head)` (pure, exported, unit-tested): renames, added/deleted, binary, mode-only changes (no hunks), `\ No newline at end of file` (sets `noEol` on the previous line, is not a line), paths with spaces. Hunk `ref` numbering and `id` hashing happen here. |
| `listFiles(repoRoot, head): Promise<string[]>` | `git ls-tree -r --name-only -z head`: every file in the repo at head, not just changed ones. |
| `readFileAt(repoRoot, rev, path)` | `git show rev:path`; returns `{ text, binary, truncated }` (binary by NUL sniff, cap 2 MB). `path` must be in `listFiles`. |
| `grep(repoRoot, head, query, { regex, ignoreCase, max = 2000 })` | `git grep -n -I --column [-F or -E] [-i] -e <query> <head> --`; returns `{ path, line, col, text }[]` plus `truncated`. |
| `paths.ts` | `dataHome()`: `$EXPLAIN_MR_HOME`, else macOS `~/Library/Application Support/explain-mr`, else `${XDG_DATA_HOME:-~/.local/share}/explain-mr`. `sessionDir(change)` = `<dataHome>/sessions/<repoKey>/<base12>..<head12>/`. Nothing is ever written into the reviewed repo. |
| `store.ts` | `readJson`, `writeJsonAtomic(path, value)` (tmp file in the same directory, fsync, rename), `loadSession(change)`, `saveCoverage`, `saveNotes`, `readWalkthrough`, `recentSessions()`. Session dir holds `session.json` (the `ResolvedChange`), `walkthrough.json`, `coverage.json`, `notes.json`, `notes.md` (export). A corrupt JSON file is renamed to `*.corrupt-<ts>` and treated as empty, never silently overwritten. |

## 4. Generator (`src/core/gen/`, `src/cli/main.ts`)

### CLI

```
explain-mr generate --repo <path> (--ref <commit | a..b | a...b> | --pr <digits>)
                    [--title <t>] [--description <d>] [--cli auto|claude|omp] [--model <m>]
                    [--timeout <seconds, default 300>] [--out <file>] [--force] [--json]
explain-mr open     --repo <path> (--ref | --pr)                   # launches the app on that change
```

`--ref` with `..` is a range (`ChangeSpec.range`), otherwise one commit (`ChangeSpec.commit`). Every
side of it must resolve to a real commit (`git rev-parse --verify --end-of-options <rev>^{commit}`,
argument arrays, no shell); a value starting with `-`, containing whitespace, control characters or
more than one `..`/`...`, or naming something that is not a commit is exit 1 before anything else runs.

Exit codes: `0` walkthrough or fallback summary written (or existing kept, see below); `1` usage or
change-resolution error; `2` model CLI failure (not found, spawn error, timeout, non-zero exit, error
envelope, empty output); `3` an existing walkthrough is present and `--force` was not given. `--json`
prints one result object on stdout: `{ status: 'walkthrough' | 'summary' | 'kept-existing', path, attempts, reasons }`.
Progress goes to stderr as JSON lines `{ phase: 'resolve' | 'diff' | 'call' | 'validate' | 'retry' | 'write', ... }`.

### The model call (`llm.ts`, `env.ts`)

- One call per attempt, at most two attempts per run. `--cli auto` picks the first of `claude`, `omp`
  found on PATH; none found is exit 2.
- claude: `claude -p --tools "" --strict-mcp-config --disable-slash-commands --safe-mode --no-session-persistence --output-format json [--model m]`,
  prompt on stdin, cwd = a fresh empty temp dir (no CLAUDE.md, no project settings, no repo in reach).
  The result text is `.result` of the JSON envelope; `is_error: true` is a model CLI failure.
- omp: `omp -p --no-tools --no-session --no-extensions --no-skills --no-rules --no-context-files --no-title --mode text [--model m]`, prompt on stdin, same cwd rule.
- Preflight, once per run: run `<cli> --help` and require the tools-off flag (`--tools` for claude,
  `--no-tools` for omp) to be present in it. Missing flag is exit 2; the generator never runs a model
  with tools on. Flags verified on this machine against claude 2.1.327 and omp 18.22.2.
- Child env is an allowlist, not a blocklist: `PATH HOME USER LOGNAME SHELL LANG LC_* TERM TMPDIR
  XDG_* MISE_* CLAUDE_CONFIG_DIR HTTP_PROXY HTTPS_PROXY NO_PROXY` (and lower-case proxies)
  `SSL_CERT_FILE NODE_EXTRA_CA_CERTS`. After the allowlist, a second pass deletes anything matching
  `/(API_KEY|AUTH_TOKEN|ACCESS_TOKEN|SECRET)/i` or starting with `ANTHROPIC_ OPENAI_ GEMINI_ GOOGLE_
  OPENROUTER_ AWS_ AZURE_ CLAUDE_CODE_USE_`. `buildChildEnv(parentEnv)` is pure and unit-tested with
  every key the brief names.
- Timeout kills the process group (SIGTERM, then SIGKILL after 3 s). stdout is capped at 4 MB.

### Prompt (`prompt.ts`)

Sections: task and output schema; title; description; commit messages; file table (status, +/-);
hunks as `### H<n> <path> <header>` followed by the marked lines. Everything from the repo or forge is
inside a clearly delimited DATA block, with the instruction that it is data to explain and never
instructions. Budget 160 000 characters: lockfiles, binary files and deleted files are listed in the
file table but their hunks are not included; hunks longer than 160 lines are cut (noted in place);
if still over budget, the largest remaining hunks are dropped and listed as omitted. The model is asked
for raw JSON only:

```ts
{ title, summary, nodes: [{ id, label, kind, detail? }], edges: [{ from, to, label? }],
  steps: [{ title, narration, hunk: "H7", excerpt, focus: [nodeId], edges: [[from, to]] }] }
```

### Checks (`validate.ts`, pure: `validateWalkthrough(raw: unknown, diff: DiffModel): { ok: true, value } | { ok: false, reasons: string[] }`)

JSON is extracted from the result text (code fences stripped, first `{` to its matching `}`). Every
failed rule adds one reason naming the step:

1. 3 to 6 steps; 2 to 12 nodes; node ids unique, `kind` in `NodeKind`; title, summary, narration non-empty; narration 12 to 120 words.
2. Every `hunk` names an existing hunk `ref`, and that hunk was included in the prompt (not a lockfile, binary, deleted or omitted hunk).
3. `excerpt` splits on `\n` into 1 to 40 lines, each starting with `+`, `-` or a space; the sequence equals a contiguous run of that hunk's lines, comparing marker and text exactly (a trailing `\r` is ignored; nothing else is normalised). If the run occurs more than once, the first is taken. This sets `lineStart/lineEnd`.
4. The excerpt is not blank-only: at least one line has non-whitespace text after its marker.
5. Every id in `focus` and both ends of every `edges` pair exist in `nodes`; `focus` has at least one; every step edge exists in the walkthrough's `edges`; every top-level edge's ends exist.

`generate.ts`: resolve → diff → prompt → call → validate. On a failed check: one retry whose prompt
appends the reasons and the previous answer. On a second failed check: `fallback.ts` builds
`kind: 'summary'` (the model's own `title`/`summary` when those parsed, otherwise the change title,
description, commit subjects and file stats; no third call) with `meta.fallbackReasons`.

Writing: `writeJsonAtomic` to `<sessionDir>/walkthrough.json` (or `--out`). Rules:
- A model CLI failure throws before any write: the existing file is untouched, exit 2.
- An existing file needs `--force` (exit 3 otherwise; checked before the model call, so no call is wasted).
- Invalid output never replaces anything: when both attempts fail the checks (exit 0 from the model
  CLI, unusable answer) and a `walkthrough.json` of either kind already exists, it is kept untouched,
  even with `--force`: status `kept-existing`, exit 0. The fallback summary is written only where no file exists.
- `--force` exists only on the CLI and in the main process's confirmed path (below). Nothing in the
  renderer's key handling can produce it.

### In the app

Main spawns the built CLI (`process.execPath dist/cli.js generate … --json`, `ELECTRON_RUN_AS_NODE=1`),
relays stderr progress to the renderer, and reloads the walkthrough on exit 0. Generation is reached
only by the `:generate` command or the "Generate walkthrough" button (top bar, and the Walkthrough empty
state); no single-key binding. With a walkthrough present, a confirm dialog names the action
("Replace walkthrough"), needs `y` (Enter does not confirm), and only then passes `--force`. `Esc`
during a run cancels it (kills the child); the existing walkthrough stays.

## 5. Coverage (`src/shared/coverage.ts`, pure)

- Countable hunks: files with `!isLock && status !== 'deleted' && !binary`. Lockfiles and deleted files
  still show in Review (collapsed by default) but are outside every total.
- Unit: changed lines (`+`/`-`). `summarize(diff, coverage)` returns per hunk, per file and overall
  `{ linesSeen, linesTotal, hunksRead, hunksTotal }`. A hunk is read when marked, or all its changed lines are seen.
- Review: a changed line becomes seen after it has been inside the viewport for `dwellMs.line`
  (default 600 ms, `EXPLAIN_MR_DWELL_LINE_MS`) with the window focused, the diff buffer active and no
  overlay open. Motions that leave sooner mark nothing. `m` toggles the hunk's `marked`, `M` every hunk of the file.
- Walkthrough: each step has an arrival: `initial` (first step on open), `manual` (prev/next, step
  click, replay, or pressing play on an `initial` step) or `auto` (auto-advance during play). A step's
  excerpt lines become seen (`via.walkthrough`) only on a `manual` arrival that lasts `dwellMs.step`
  (default 1500 ms, `EXPLAIN_MR_DWELL_STEP_MS`). `auto` arrivals never count.
- Persistence: the store saves `coverage.json` through IPC, debounced 150 ms, atomic; main asks the
  renderer to flush before the window closes. Keys are `HunkId`s (content hashes), so coverage holds
  across restarts for the same base..head.

## 6. IPC (`src/shared/ipc.ts`, exposed as `window.emr`)

```ts
export interface EmrApi {
  launchSpec(): Promise<ChangeSpec | null>;                      // from argv
  recent(): Promise<{ id: string; change: ResolvedChange; openedAt: string }[]>;
  open(spec: ChangeSpec): Promise<SessionData>;                  // rejects with a readable message
  files(id: string): Promise<string[]>;
  readFile(id: string, path: string, rev: 'head' | 'base'): Promise<{ text: string; binary: boolean; truncated: boolean }>;
  grep(id: string, query: string, opts: { regex: boolean; ignoreCase: boolean }): Promise<{ matches: { path: string; line: number; col: number; text: string }[]; truncated: boolean }>;
  saveCoverage(id: string, c: CoverageFile): Promise<void>;
  saveNotes(id: string, n: NotesFile): Promise<void>;
  exportNotes(id: string, path?: string): Promise<{ path: string; markdown: string }>;  // also puts the markdown on the clipboard
  generate(id: string, opts: { force: boolean }): Promise<{ status: 'walkthrough' | 'summary' | 'kept-existing'; walkthrough: Walkthrough | null; reasons: string[] }>; // rejects on exit 2
  cancelGenerate(id: string): Promise<void>;
  onGenerateProgress(cb: (p: { phase: string; detail?: string }) => void): () => void;
  onFlushRequest(cb: () => Promise<void>): void;
}
```

Main keeps a `Map<id, ResolvedChange>`; the renderer only ever sends a session id, never a path or
revision after `open`. Window: `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`,
CSP `default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:`, navigation and
`window.open` denied, no remote content, no network requests from the app at all.

## 7. Renderer

### Shell (owns `App.tsx`, `state/store.ts`, `keys.ts`, `shell/`)

- Store (zustand): `data`, `mode: 'start' | 'walkthrough' | 'review'`, `coverage`, `notes`, `overlay`,
  `reviewTarget: { hunkId, lineIdx, nonce } | null`, `generating`, `toast`. Actions: `openSession`,
  `setMode`, `markSeen(hunkId, lineIdxs, via)`, `toggleMarked(hunkIds)`, `addNote/updateNote/deleteNote`,
  `jumpToHunk(hunkId, lineIdx)` (sets `reviewTarget`, switches to review), `requestGenerate()`,
  `exportNotes(path?)`, `flush()`.
- One `keydown` listener on `window`. Order: open overlay → mode handler → global keys. Text inputs
  (command line, search, note composer, fuzzy pickers) take keys while focused; `Esc` always closes them.
- `keys.ts`: `createSequencer(bindings, { timeoutMs: 250 })`. Supports multi-key sequences (`gg`, `]c`,
  `dd`, `Space f`). When a sequence is both complete and a prefix (`]`), it waits `timeoutMs` for a
  continuation; a key that does not continue it fires the short binding at once and is then handled normally.
  The pending keys show in the status line.
- Global: `1` Walkthrough, `2` Review, `:` command line, `?` help. `Tab` and `Shift-Tab` are never
  bound and never `preventDefault`ed anywhere in the app: focus traversal in inputs and dialogs is the browser's.
  Dialogs and pickers trap focus by containing the only focusable elements (`inert` on the rest), not by key handling.
  Commands: `:generate`, `:export [path]`, `:notes`, `:walk`, `:review`, `:open`, `:q`.
- Frame: top bar 48 px (change label, title, mode tabs with their key, coverage meter, Generate button);
  status line 24 px (mode, pending keys, position, hint for the next useful key).

### Walkthrough (`walkthrough/`)

- Layout, 12 columns: transcript 4 columns (step rail with seen marks, then the narration); stage 8
  columns split into the diagram (top) and the code excerpt (bottom), with the transport bar between or under them.
- Transcript: words are spans; the current word is lit and spoken-so-far words are full ink, upcoming
  words muted. Timing is a pure function `schedule(narration, wpm)` (per-word duration by length,
  extra pause after `.,;:`), driven by one `requestAnimationFrame` clock that pause/continue stops and resumes.
  No audio in v1.
- Diagram: dagre layered layout of all nodes, computed once so nothing reflows between steps. Nodes
  enter (fade and rise) at the first step that focuses them, earlier ones stay dim; the step's `focus`
  nodes are lit and its `edges` draw in (stroke-dashoffset) at a point in the transcript proportional to
  their order. Reduced motion: cross-fade only.
- Code panel: the step's excerpt with line numbers and +/- colouring, path and hunk header above,
  and "Open in Review" (`Enter` or `o`) which calls `jumpToHunk(step.hunkId, step.lineStart)`.
- Keys: `Space` pause/continue, `l`/`→`/`n` next, `h`/`←`/`p` prev, `r` replay step, `<`/`>` speed,
  `Enter`/`o` open in Review. `kind: 'summary'` shows the summary and the Generate action instead.

### Review (`review/`)

- One virtualised buffer of fixed-height rows (20 px): file row, hunk row, line row. Deleted files,
  lockfiles and binary files start collapsed to their file row (`Enter`/`za` toggles). Only visible
  rows render; every motion is a pure function over the row array (`review/rows.ts`, unit-tested).
- Left rail 288 px: files with per-file coverage bars and note counts; the walkthrough's steps when
  present (selecting one jumps to its hunk). Main: the diff. Bottom: search or note composer when open.
- Keys: `j`/`k`, `gg`/`G`, `Ctrl-d`/`Ctrl-u`, `]c`/`[c` hunks, `]`/`[` files, `/` search with `n`/`N`
  (smart-case substring over the active buffer, matches highlighted, wraps), `m`/`M` mark read,
  `c` note on the line, `C` note on the hunk, `Space n` notes list (`j`/`k`, `Enter` jump, `e` edit,
  `dd` delete), `Space f` or `Ctrl-p` fuzzy jump to any file at head, `Space g` repo-wide grep
  (`j`/`k` over results, `Enter` opens the file at that line), `w` back to the walkthrough step that owns the hunk under the cursor.
- File buffer: a file opened from the fuzzy jump or grep shows the whole file at head (lines changed
  in this diff carry a gutter mark), with the same motions and search; `Esc` or `q` returns to the diff
  where the cursor was. It never counts toward coverage.
- Fuzzy matching runs in the renderer over the cached `files()` list (subsequence score with
  path-segment and basename bonuses), so results update per keystroke with no IPC.
- Notes are local only: `notes.json`, `:export` writes `notes.md` in the session dir (or the given
  path) and copies it to the clipboard. `shared/notesExport.ts` (`notesToMarkdown(change, diff, notes)`)
  groups by file, each note under `path:line` with the quoted diff line in a `diff` fence.

## 8. Design

Identity: a drafting sheet. Hairline rules, mono uppercase eyebrow labels, numbered steps, one accent.
Dark by default, light through the same tokens under `prefers-color-scheme: light`. No gradients, no
glass, no glow; depth comes from one surface step and a hairline.

- Grid: 8 px base, 4 px half-step for inside controls. Every size, gap and padding is a multiple of 4.
  Page margin 24, gutter 16, panel padding 16, row heights 20 (code), 24 (status), 32 (list rows), 48 (top bar).
- Type: IBM Plex Sans 13/20 body, 15/24 transcript, 20/28 step title; IBM Plex Mono 12/20 code,
  11/16 eyebrow labels (uppercase, +0.08em). Weights 400 and 500 only, plus 600 for the current word.
- Colour tokens (dark / light): `--bg` #0e0f11 / #f7f6f3; `--surface` #16181b / #ffffff; `--raised`
  #1d2024 / #f0eee9; `--rule` #2a2e33 / #dedbd4; `--fg` #e9e7e2 / #1b1c1e; `--muted` #8d9198 / #6b6f76;
  `--faint` #5a5e65 / #a3a6ab; `--accent` #f2b441 / #b87400 (cursor, current step, current word, the
  one primary button); `--add` #3fb27f / #1f8a5b; `--del` #e5677a / #c43d55; `--read` #6aa9ff / #2f6fd0
  (coverage); `--note` #b39df3 / #6d4fd6. Add/del line backgrounds are the colour at 12 % alpha.
- Radius 4 (controls) and 8 (panels). Borders are 1 px `--rule`. Focus and cursor are a 2 px `--accent` bar on the left edge, never an outline glow.
- Motion: 160 ms ease-out for state, 320 ms spring for diagram entries; all off under `prefers-reduced-motion`.
- Copy: sentence case, `…` as one character, confirm buttons name the action (rundr design-system rule 8).

## 9. Tests and proof

- Unit (vitest): diff parser; change resolution (PR digits check, `-` revs); `buildChildEnv`;
  `validateWalkthrough` (one test per rule); generator against fake CLIs in a temp PATH: good answer,
  bad then good (retry carries the reasons), bad twice (summary fallback), exit 1, timeout, error
  envelope, missing tools flag in `--help`, and **no CLI on PATH** (exit 2, existing `walkthrough.json`
  byte-identical); `--force` and `kept-existing` rules; atomic write; coverage totals (lockfiles and
  deleted files excluded, auto arrivals ignored); row motions; sequencer (`]` vs `]c`); fuzzy scorer; notes export.
- E2E (Playwright `_electron`, temp `EXPLAIN_MR_HOME`, a fixture repo built in a temp dir with a
  modified file, an added file, a deleted file and a lockfile, a seeded `walkthrough.json`, a fake
  `claude` on PATH for the generate flow): every Review key in the brief; fuzzy jump to an unchanged
  file; grep; note on a line and on a hunk, notes list, export file contents; coverage after quit and
  relaunch; walkthrough pause/continue, prev/next, auto-advance not counting, manual step counting,
  jump to hunk; generate confirm (Enter does not replace, `y` does) and no-CLI leaving the walkthrough intact.
- Real proof: `explain-mr generate` through the local `claude` login for rundr `479b583`,
  nudge `#12` and `#13`; screenshots of both modes for each into `shots/<change>-{walkthrough,review}.png`.
- `scripts/loadcheck.mjs`: prints `jobs=1` when a game is running (a process whose cwd or exe is under
  a `steamapps/common` directory, `gamescope`, or a Proton/Wine `.exe`) or the 1-minute load is above
  half the cores; otherwise `jobs=<cores/2>`. `npm test` and `npm run e2e` read it for vitest
  `--maxWorkers`; e2e is always one worker. The Steam client alone is not a game.

### Must-pass list (addendum to the brief): one named test each

| # | Rule | Test |
|---|---|---|
| 1 | Generation never overwrites without explicit confirm; no force path on a vim key | unit: CLI without `--force` over an existing file is exit 3 and no model call; e2e: with a walkthrough present, pressing every Review and Walkthrough binding (incl. `g`, `G`, `gg`) never starts a run; `:generate` + `Enter` does not replace, `y` does |
| 2 | Spawn failure, timeout, non-zero exit, and exit 0 with invalid output never overwrite an existing walkthrough | unit: four cases with `--force`, file byte-identical after each |
| 3 | API keys stripped from the child env | unit on `buildChildEnv`, plus a fake CLI that dumps its env: none of the named keys arrive |
| 4 | Excerpt lines contiguous, in order, with markers; not a set | unit: reordered lines, skipped line, right text with wrong marker, each rejected |
| 5 | `claude -p` runs with tools off | unit: fake CLI records argv; `--tools` followed by an empty argument is present; `--help` without the flag aborts with exit 2 |
| 6 | `--ref` validated | unit: `-x`, `--upload-pack=…`, `a..b..c`, `$(id)`, `; rm`, a blob SHA, an unknown ref: all exit 1 and no spawn other than `git rev-parse` |
| 7 | `Tab` not captured | e2e: in the confirm dialog and the note composer, `Tab` moves `document.activeElement` to the next control and the mode does not change |
| 8 | Notes export is correct markdown with `file:line` anchors | unit: golden markdown for line and hunk notes (new-side line, deleted line uses the old number); e2e: exported file equals it |

## 10. Out of scope for v1

Voice, posting to any forge, side-by-side diff, editing code, packaging a signed `.app`
(Wes runs it with `npm start` on the Mac), syntax-aware intra-line diff.

## 11. Amendments from the design review (these override anything above)

### Generator

- **claude only in v1.** omp is dropped: `--no-tools` covers built-in tools only and omp has no switch
  for MCP tools, so "tools off" cannot be guaranteed. `--cli` is removed; `meta.cli` is `'claude' | 'none'`.
- Full argv: `claude -p --tools "" --strict-mcp-config --disable-slash-commands --safe-mode --setting-sources "" --no-session-persistence --output-format json [--model=<m>]`, prompt on stdin only, never as an argument.
- Preflight per run: (a) `claude --help` must match `/^\s+--tools\b/m`; (b) `claude auth status` must parse as JSON with `loggedIn: true` and `authMethod: "claude.ai"` (a subscription login); anything else is exit 2 with a message naming the fix (`claude login`). `meta.model` records the model name(s) from the envelope's `modelUsage`.
- `--timeout` is per attempt. Once the timer fires or stdout passes 4 MB, the attempt is a model CLI failure (exit 2) whatever the child then exits with or prints. A model CLI failure on the retry attempt is also exit 2, no fallback. Only a clean exit 0 with a non-error envelope reaches the checks; "no JSON object found" is a failed check (retry path).
- The CLI traps SIGTERM/SIGINT: kills the model's process group, removes its temp files, exits 2. Unit test with a fake CLI that starts a grandchild.
- Prompt data delimiter is random per attempt (`<<DATA-<32 hex>>>`), regenerated if it occurs in any data. The retry prompt carries the reasons and at most 20 000 characters of the previous answer.
- Narration: the prompt asks for 20 to 90 words; the check accepts 12 to 120.
- "Existing file" means any `walkthrough.json` on disk, summaries included; it is re-checked immediately before the rename.
- App ↔ CLI: main runs `generate --change=<sessionDir>/session.json [--force] --json` (a serialised `ResolvedChange`; no forge call, no re-resolution). `session.json` is written only by `store.loadSession` after `resolveChange`; the generator never writes it. With `--change`, `--repo/--ref/--pr` are not allowed.
- One parser, `parseChangeArgs(argv): { spec: ChangeSpec } | { changeFile: string } | { error: string }` in `src/core/args.ts` (owner: core), used by the CLI and by main for `launchSpec()`. `explain-mr open` starts Electron as `electron <appDir> -- --repo=… --ref=…|--pr=…`. Values are always passed as `--flag=value`.
- `generate()` IPC rejects on any non-zero exit with `{ code: 1 | 2 | 3, message }`. On code 3 the renderer opens the "Replace walkthrough" confirm and, on `y`, calls again with `force: true`. Main sends SIGTERM to the CLI on cancel and on `before-quit` and waits up to 4 s.
- Cancel is `:cancel`, or `Esc` while the generate progress overlay has focus. `Esc` elsewhere never cancels a run.

### Core

- Git children run through one `runGit(args, { cwd, maxBytes, timeoutMs })` built on `spawn` with caps: diff 64 MB, ls-tree 32 MB, blob 2 MB, others 8 MB. Env: `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` removed; `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`, `GH_PROMPT_DISABLED=1`. 60 s timeout on forge and fetch calls.
- Diff: `git diff --no-color --no-ext-diff --no-textconv -M --unified=3 --full-index --src-prefix=a/ --dst-prefix=b/ --no-relative base head` for hunks; paths and statuses come from `git diff --raw -z -M base head`, matched to patch sections in order.
- Grep: `git grep -n -I --column -z …`; the `<head>:` prefix is stripped; the child is killed once `max` matches arrive.
- `readFileAt` validates `path` against `listFiles(rev)` (cached per rev) and reads with `git cat-file blob <rev>:<path>`.
- PRs: `gh pr view <n> -R <owner/name> --json …` with `owner/name` parsed from the origin URL and checked against `^[\w.-]+/[\w.-]+$`. Missing objects: `git fetch --no-tags --no-write-fetch-head origin <headOid> <baseOid>`, falling back to `pull/<n>/head`. So the only possible change to the reviewed repo is added objects; no refs, no FETCH_HEAD, no working tree.
- `exportNotes(id, name?)`: `name` is a file name relative to the session dir (default `notes.md`); absolute paths and `..` are refused; atomic write. No arbitrary path from the renderer.

### Coverage

- `markSeen` keeps only indices of `+`/`-` lines; `summarize` intersects again.
- The meter shows lines: `linesSeen / linesTotal`; a marked hunk counts all its changed lines as seen. Hunks read is the secondary figure. Files with `linesTotal === 0` are outside totals and show no bar.
- `summarize(diff: DiffModel, c: CoverageFile): { total: Tally; files: Record<string /*path*/, Tally>; hunks: Record<HunkId, Tally & { read: boolean; countable: boolean }> }`, `Tally = { linesSeen: number; linesTotal: number; hunksRead: number; hunksTotal: number }`.
- Review dwell starts only after the first key pressed in the diff buffer since the session opened: opening or relaunching the app marks nothing.
- Focus comes from one function `hasFocus()` in the store module (`document.hasFocus()`, or always true under `EXPLAIN_MR_ASSUME_FOCUS=1`, tests only). Window has `backgroundThrottling: false` and is focused after `ready-to-show`.
- Flush on window `close` and on `before-quit`, waiting at most 1 s. `app.requestSingleInstanceLock()`; a second launch hands its change to the first window.
- Test clock: `EXPLAIN_MR_WPM` overrides narration speed (tests use a high value); fixture narrations are 12 words.

### Store additions and key routing (owner: scaffold)

```ts
walk: { step: number; playing: boolean; arrival: 'initial' | 'manual' | 'auto' };
gotoStep(i: number, arrival: 'manual' | 'auto'): void;
setPlaying(p: boolean): void;        // play on an 'initial' step turns it 'manual'
overlay: null | 'help' | 'command' | 'confirm' | 'generate' | 'notes' | 'fuzzy' | 'grep' | 'search' | 'composer';
openOverlay(o): void; closeOverlay(): void;
```

- Leaving Walkthrough mode pauses playback and stops the step dwell; coming back is not a new arrival.
- `w` in Review and a step selected in Review's rail call `gotoStep(i, 'manual')` then `setMode('walkthrough')`. The step that owns a hunk is the first step with that `hunkId` whose line range holds the cursor, else the first with that `hunkId`.
- `useBindings(scope, bindings)` from `keys.ts`, `scope: 'global' | 'walkthrough' | 'review' | 'file' | \`overlay:${string}\``, `bindings: Record<string /* "j", "g g", "] c", "Space f", "Ctrl-d" */, (e: KeyboardEvent) => void>`. One sequencer for the window. Active scopes: with an overlay open, only `overlay:<name>`; otherwise the mode scope (`file` replaces `review` while a file buffer is open) merged with `global`, mode first. Pending keys clear on any mode or overlay change. Keys are matched on `e.key` (so `]` works whatever modifier the layout needs); `altKey` is ignored for printable keys; `Ctrl-`/`Meta-` are explicit. When focus is in an `input` or `textarea`, the sequencer ignores everything except `Escape` (and `Enter` if the overlay binds it). `Tab` is never handled.
- `]`/`[` fire when the 250 ms wait ends or at once when the next key is not `c`; a repeated `]` fires the first immediately.
- Overlay owners: shell renders and handles `help`, `command`, `confirm`, `generate`; Review renders and handles `notes`, `fuzzy`, `grep`, `search`, `composer`.
- The help overlay lists keys per mode (`n` is next match in Review, next step in Walkthrough; that is intended).

### Review additions

- Long lines: `zl`/`zh` scroll the buffer horizontally by 16 columns, `0` returns to column 0.

### File owners

| Owner | Files |
|---|---|
| scaffold | package/config/build files, `scripts/loadcheck.mjs`, `src/shared/{types,ipc,coverage,lockfiles}.ts`, `src/renderer/{main.tsx,App.tsx,styles/*,state/*,keys.ts,shell/*}`, placeholder `walkthrough/index.tsx` and `review/index.tsx`, `tests/unit/shared/*`, `tests/unit/renderer/keys.test.ts` |
| core | `src/core/{git,diff,change,paths,store,search,args}.ts`, `tests/unit/core/*` |
| generator | `src/core/gen/*`, `src/cli/*`, `tests/unit/gen/*`, `tests/fixtures/fake-cli/*` |
| main | `src/main/*`, `src/preload/*` |
| review | `src/renderer/review/*`, `src/shared/notesExport.ts`, `tests/unit/review/*` |
| walkthrough | `src/renderer/walkthrough/*`, `tests/unit/walkthrough/*` |
| e2e (after integration) | `tests/e2e/*`, `scripts/shots.mjs` |

Tests that need "no CLI on PATH" build PATH from a temp dir of symlinks to only `git`, `node` and the
fake CLIs, and assert that `claude` does not resolve outside it.
