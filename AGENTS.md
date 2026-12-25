# rundr: start here

rundr is a desktop client, in Rust with the rune UI framework, for herdr-core (`hc`): it shows the spaces, tabs, split panes of live terminals and the agents running in them, and the terminals
keep running in the core when the window closes. Its Changes view is where a person reads and reviews what an agent changed (diff, notes, threads, a generated walkthrough, the request on the forge).
Automations run without the window: `rundr automation serve` is the same binary as a process of its own. `README.md` is the product, `docs/guide.md` what it does in detail, `docs/development.md` the build; this file is the shortest road into the code.

Read this file, then only the section of a long doc your task names: `docs/architecture.md` ("Explicit state machines", "Crate map", "Testing") and `docs/design-system.md`
("Tokens", "Rules", "Verification"). Do not read either end to end.

## Which crate do I touch

Layers, lowest first: vendor, domain, engine/service, kernel, ui, settings, model, features, app. A crate depends only downward; **features never depend on each other** (they ask the window through
their `<Feature>Host` trait). `scripts/guardrails.sh arch` holds this.

| To change | Touch (entry file) |
|---|---|
| a setting, `settings.json`, the keymap, a notification kind | `crates/rundr-settings/src/lib.rs` |
| a colour, token, card, button, dialog preset, icon, story frame | `crates/rundr-ui/src/lib.rs` (tokens: `crates/rundr-ui/src/tokens/`) |
| a `Command`, the registry, a host trait every feature shares; a command of the window's own: its line in the table (`window_commands.rs`) and its variant (`window_command.rs`) | `crates/rundr-kernel/src/lib.rs` |
| the herdr-core client, the layout and the model of spaces, tabs and panes | `crates/rundr-core/src/lib.rs` |
| what the window knows and decides without drawing: the link to the core (`link.rs`), the terminals that run (`known.rs`), its start, regions, overlays, drags, panes that are starting, the sidebar's lists | `crates/rundr-shell/src/lib.rs` |
| what is read of a git repository: changes, diffs, commits, blame, search | `crates/rundr-git/src/lib.rs` |
| the forge readers (`gh`, `glab`) | `crates/rundr-forge/src/lib.rs` |
| the terminal grid and its rendering | `crates/rundr-term/src/lib.rs` |
| what a change is (rows, sources, coverage, notes, threads, walkthrough state) | `crates/rundr-change/src/lib.rs` |
| what an agent shows in the Agent panel: the spec and its check, the catalog, the answer, the table the engine keeps (the engine's half: `crates/rundr-automations/src/engine/show.rs`; `rundr show`: `crates/rundr-service/src/show_cli.rs`) | `crates/rundr-show/src/lib.rs` (`docs/agent-panel.md`) |
| the Agent panel in the side region: the entry's plan, the form, the Pick's rows, the head, the scenes (the window's half: `app/src/hosts/agent_panel.rs`) | `crates/features/agent-panel/src/lib.rs` |
| the skills rundr carries (`skills/`), `rundr skill …`, which agents rundr can teach and how, installing a skill into an agent's folder | `crates/rundr-skills/src/lib.rs` (`docs/skills.md`) |
| the Changes view's parts | `crates/features/{overview,review,walkthrough}/src/lib.rs` |
| the Files pane, Search, Rewind, Tips, Dictation, Open in, New worktree | `crates/features/{files,find-files,rewind,tips,dictation,open-in,worktree}/src/lib.rs` |
| the Settings page, the shortcut editor | `crates/features/settings/src/lib.rs` (rows that need the window: `app/src/settings_page/`) |
| folders in the Spaces list, folding a repository's worktrees (the model: `crates/rundr-shell/src/space_folders.rs`) | `crates/features/spaces/src/lib.rs` |
| the Repositories page: open requests over every repository, Review (a worktree of a request's branch; the forge read: `crates/rundr-forge/src/open_requests.rs`) | `crates/features/repositories/src/lib.rs` |
| updates: the updater, the sidebar's row, the dialog, Settings › Updates; the cards of a start without herdr-core, and installing it (`crates/rundr-core/src/setup.rs`) | `crates/features/updates/src/lib.rs` (`engine.rs` does the work) |
| the side region beside the terminals, the floating pane | `crates/features/side/src/lib.rs` (driver: `app/src/side/`), `crates/features/float/src/lib.rs` (driver: `app/src/float/`) |
| the ports a terminal listens on (the finding: `crates/rundr-shell/src/ports.rs`) | `crates/features/ports/src/lib.rs` |
| paste and link questions, find in a terminal | `crates/features/terminal-safety/src/lib.rs` |
| the Automations page | `crates/features/automations-ui/src/lib.rs` |
| the automation engine and its process | `crates/rundr-automations/src/lib.rs`, `crates/rundr-service/src/lib.rs` |
| the walkthrough and its making, the model CLIs, what has been read of a change | `crates/rundr-explain/src/lib.rs` |
| the window: titlebar, tabs, sidebar, palette, state root, command table, the hosts | `app/src/main.rs` (`views/`, `state.rs` and its parts in `state/`, `commands.rs`, `dispatch.rs` and `dispatch/`, `hosts/`) |

A new command goes in the command table, the palette and the shortcut editor; a new setting needs a row on the Settings page (`scripts/guardrails.sh tables-check` fails without them).

## Commands

| Command | Proves | Time (warm) |
|---|---|---|
| `scripts/test.sh fast` | every unit and integration test that starts no window and waits no second; the one to run while working | ~20 s after the build |
| `scripts/test.sh changed` | the same tests, only of the crates your diff touches and the crates that depend on them; prints what it chose (`--plan`: only print) | seconds to ~20 s |
| `scripts/test.sh gate` | what must pass before a push: all tests with a fresh TMPDIR and a leak check, tripwire, guardrails and their self-test, clippy, macOS check, the census (touched areas in full, the scenes of the others; all of it when `Cargo.lock` changes); and the frame budgets (`perf`) when the branch changes `Cargo.lock` | ~3 to 5 min (the census is 1 to 3 of them); with `perf` and the whole census for a changed `Cargo.lock`, its release build (cold after a new dependency), a wait for a quiet machine (up to 5 min) and ~5 min more |
| `scripts/test.sh mac` | `cargo check` for macOS from Linux (a Mac-only build break); part of the gate | seconds; ~2 min cold |
| `scripts/test.sh perf` | frame, startup and engine budgets (release build); for a change to a view, a list or the start (the gate runs it for a changed `Cargo.lock`) | ~2 min |
| `scripts/census.sh <area>` | counts what an area's element trees say (text under 4.5:1, type styles, small hit boxes, unnamed controls; for the poses `pose-focus-unseen`) against ratchets that only fall; `scripts/test.sh census` for everything (about 4 min, strict) | seconds |
| `scripts/look.sh <area>` | renders an area's scenes and poses (hover, focus, open states, the pointer drawn) dark and light, headless, to a folder under /var/tmp: how a UI change is checked. `--changed`, `--all`, `--areas`; `--watch <area>` re-renders on each save | seconds |
| `scripts/guardrails.sh [check]` | the static rules: tokens, layers, sizes, tables, machines, docs paths | ~5 s |
| `scripts/install-app.sh` | nothing: builds a release and installs it as an app with its icon (`rundr.app` on a Mac, a launcher entry on Linux); the person's to run. `scripts/app-icon.sh` redraws the icon files from the SVG | a release build |
| `scripts/package.sh` | nothing: makes this system's download, in a folder dist; Linux's for others in a container by `scripts/package-linux.sh` (`docs/development.md`, "Making a release") | a release build |
| `scripts/sign-release.sh` | nothing: signs the downloads and writes the updater's `latest.json`; the owner's to run, with their key | seconds |
| `scripts/vendor-opencode.sh --check` | `vendor/opencode/` still equals its pinned revision plus its patches; run when it changed | seconds |
| `scripts/tidy.sh` | what the build folder holds that no build has used for 7 days, and older builds of each binary beyond the newest three (dry run; `--yes` removes it) | ~15 s |

First build is several minutes (`cargo build -p rundr --features dev`); a rebuild after one edit is 1.5 to 2.5 s. In an agent's shell `CI` is set, which makes cargo compile without incremental (5 to 7 s): the scripts undo it
(`scripts/cargo-env.sh`), a cargo run by hand needs `CARGO_INCREMENTAL=1` in front (never with `--release`). Pass `-j N` to the scripts on a shared machine.

## Rules that bite

- **Phases are state machines.** One `enum State`, one `enum Event`, a pure `step(&mut State, Event) -> Effects`, a table test `every_state_meets_every_event`, listed in `scripts/guardrails/machines.txt`.
  No mode in a bool, an `Option` or a counter. See `docs/architecture.md`, "Explicit state machines".
- **Tokens only.** No colour, border, radius, shadow or duration literal at a call site: use `rundr-ui`'s tokens (`docs/design-system.md`, "Tokens"). An idle window draws no frames; motion is listed.
- **No tests of how the UI looks or behaves** (geometry, pixels, colours, labels, key journeys, theme sweeps). Look at it with `scripts/look.sh`. Tests are for harm, loss, silent wrong answers, state-machine
  tables and guardrails (`docs/architecture.md`, "Testing"). A safety test is never deleted without moving it.
- **Never start a real agent or forge tool** (`claude`, `omp`, `codex`, `opencode`, `gemini`, `gh`, `glab`, `hc`) from a test, scene, example or script. The fake core runs only stubs a test owns; the
  tripwire (`scripts/tripwire.sh`) fails any run that starts one by name. Use a stub script in a folder you made.
- **Nothing blocking on the UI thread**: no socket, herdr-core call, process or disk read in a view, handler or poll; use a worker and an event (`no-blocking-ui`).
- **Guardrail exception lists only shrink** (`scripts/guardrails/*-exceptions.txt`, `arch-hosts.txt`): `--update` may lower a number, never raise one. Files stay under the size limits.
- **The app does not grow on your branch.** `app/src`'s lines (test files are not counted), root files and `struct Rundr`'s fields are compared with their value at the branch's base (`git merge-base HEAD origin/main`; `RUNDR_RATCHET_BASE` names
  another revision), not with a number in a file: a grown one fails `scripts/guardrails.sh arch` with how much; move what needs no window out (see "Which crate do I touch"). Never edit a number to make room.
- **Headless only.** Run the app with `--scene`/`--story` plus `--snap`/`--tree`, or `scripts/look.sh`; with `RUNDR_HOME` in a temp dir, `RUNDR_NO_SOUND=1`, `RUNDR_NO_NOTIFY=1`. The binary refuses a word or an
  option it does not know (exit 2; a new one goes in `crates/rundr-kernel/src/args.rs`), because without a scene it is the real app. Never open a window on someone's
  desktop, never post to a forge, never use a real model or editor. Scratch folders go under /var/tmp, never /tmp, and are removed (a test that leaves one fails the gate).
- **Never `git commit` or push** unless the owner asks: he decides what lands.

## Add a scene and look at it

A scene is a synthetic state drawn without a core. A feature's scene: write the builder in the feature's `scenes.rs` and list it in the feature's `register` with `r.scene("name", scenes::my_scene::<H>)`
(example: `crates/features/tips/src/lib.rs`). A **pose** (a scene plus input by element key: hover, focus, pressed, a menu open; `split@header-hover`) is declared beside the scenes: a feature's in its `poses.rs` (`crates/features/tips/src/poses.rs`), the window's in `crates/rundr-kernel/src/poses.rs`; a new hover-revealed or focusable piece gets one (`docs/architecture.md`, "Testing"). A scene that needs the window's state goes in `app/src/scenes.rs` (`SCENES`). Then name it in an area of `app/src/scenes/areas.rs` (a feature's own
`r.area(..)` or the window's; a test holds every scene to an area). Check it: `scripts/look.sh <area>`, open the PNGs in the folder it prints (`index.md` lists them), dark and light; or one by hand,
`target/debug/rundr --scene NAME --theme light --size 1280x800 --snap out.png` with the three environment variables above. Details: `docs/development.md`, "Checking a change", and `docs/design-system.md`, "Verification".

## Where things go

- Proofs, renders and transcripts of your task: the proof folder the task names (not in the repository; no file of the repository may name it). Put the renders you judged there with a short note.
- Docs only when user-visible behaviour or a rule changed, in the repository's own words; this file stays under 120 lines and links instead of copying.
- A path or command named in backticks here is checked by `scripts/guardrails.sh arch`: it fails when one does not exist.
