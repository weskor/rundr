# Development

How rundr is built, checked and released. The shortest road into the code is [AGENTS.md](../AGENTS.md) (written for coding agents, as useful to a person); the crates and their rules are in [architecture.md](architecture.md), what the window is drawn with in [design-system.md](design-system.md).

## Build and run

```sh
cargo build -p rundr          # needs the Rust toolchain in rust-toolchain.toml; Zig 0.16 comes through scripts/zig (see below)
cargo build -p rundr --features dev   # a developer build: the stress scenes, `--measure`, `--measure-startup`, the frame-time overlay and the fake core they use (a release build has none of it)
cargo run -p rundr
scripts/test.sh fast          # the tests a change is checked with (no spawned window, no waits): well under a minute on a warm tree; `full` adds the slow ones, `gate` is what must pass before a push
scripts/look.sh --changed     # render what a change touched, dark and light, and look at it (below)
scripts/lint.sh               # clippy over every target of every crate, warnings are errors (extra arguments go to cargo: -j 6)
```

Dependencies are optimised in the dev and test profile (`[profile.dev.package."*"] opt-level = 2`, line-table debug info): a clean build takes minutes longer, every build after it is faster, and the in-process window tests run several times faster. Your own crates stay unoptimised.

### Installing it

```sh
scripts/install-app.sh        # builds a release and installs it with its name and icon: ~/Applications/rundr.app on a Mac, an entry in the launcher on Linux
```

On a Mac, open rundr that way: macOS lets only an app bundle post notifications of its own. Started as a bare binary (`cargo run`, `target/release/rundr`), its notifications are Script Editor's, and a press on one opens Script Editor.
The first notification asks whether rundr may send them. The bundle is signed for the computer it was made on only. The icon is `app/assets/app-icon/rundr.svg`; `scripts/app-icon.sh` draws the other sizes from it.

## Checking a change

rundr is checked the way OpenCode (Rune) is: by running the app headless and looking at it, and by guardrails; it has no tests of how the window looks. Change something, then:

```sh
scripts/look.sh --changed          # the areas of `git diff --name-only`, rendered dark and light at 1280x800
scripts/look.sh settings           # one area: shell, changes, walkthrough, diagrams, files, settings, automations, dialogs, tools, terminal (scripts/look.sh --areas)
scripts/look.sh --all --size 1000x640 --theme light
scripts/census.sh shell            # what the element trees of an area say: text under 4.5:1, type styles, small hit boxes, unnamed controls, controls covered by another, warnings; ratchets that only fall (seconds)
scripts/census.sh --changed        # the areas the working tree's diff touches (what `scripts/test.sh changed` runs); `--branch` (the gate) adds the scenes of every other area for a diff of code
scripts/test.sh census             # every scene, story and pose, a number that could be lowered failing too (about four minutes): the integrator's, before a merge
scripts/test.sh perf               # the frame, startup and engine budgets (release build, about two minutes): before a push that touches a view, a list or the start
```

Each prints the folder it made under `/var/tmp` (`index.md` lists the images); open the pictures, as the person who will use it would. An area is a table next to the scene registry (`app/src/scenes/areas.rs`):
its scenes, its stories and the paths that select it. `rundr --story NAME` draws one component alone; `--scene NAME --script events.json --tree out.json` drives keys and reads the element tree.
A scene or story that panics or draws an empty frame is caught by the one smoke test (`scripts/test.sh full`); how it looks, or that a key does what it did, is yours to look at.
`scripts/test.sh perf` (`scripts/perf.sh`) is the one more check, for the cost of a frame: it measures the stress scenes (`perf-…`) headless and holds each to a budget stated as a ratio to a calibration loop in the same process (`scripts/perf/budgets.json`, `docs/architecture.md`, "Performance"). It needs a release build and takes about two minutes, so `scripts/test.sh gate` runs it only when the branch changes `Cargo.lock` (a new Rune or dependency can slow a frame with no test noticing).

The census (`scripts/census.sh`, `docs/design-system.md` "Verification") is the number that looks can miss: for each area it counts, from the element trees of the scenes in both themes, the text under 4.5:1 and under 3:1 on what a person sees beneath it, the type styles and weights, the pressable kinds and boxes under 24 pt, the controls with no accessible name and the framework's warnings, against `scripts/guardrails/census.txt`, where each number only falls (`--update` writes a lower one and refuses a rise) and what was measured may not shrink. The gate runs it for the areas your diff touches and, for a diff of code, the scenes and stories of every other area (the whole census when `Cargo.lock` changes); `scripts/census.sh <area>` while you work.

To see a UI change without retyping the command, leave this running in a terminal while you edit:

```sh
scripts/look.sh --watch settings   # or --all, --changed: renders once, then again after each save
```

**Films.** A still is drawn after everything has settled, so it cannot show a fade, a delay or whether a tooltip leaves on the next key. `scripts/look.sh --film scene@label [...] [--times 0,50,100,...]` draws each pose at those milliseconds after its last input (default 0, 50, 100, 150, 250, 400, 800, 1200) as one strip per pose and theme (`film-<pose>-<theme>.png`): the frames side by side, each cropped to where they differ from the same scene with no input, plus 40 pt, the time under each. Time is the run's own clock (`rundr --pose NAME --pose-after MS`), so the same film twice is the same bytes. A pose's `Wait(ms)` puts time between two of its inputs (a key pressed once a tooltip is open).

It polls `git diff` and the untracked files each second and, after a save has settled, builds and renders the area again (one build and one render at a time). Each pass prints which renders changed since the last pass,
compared by their bytes (`changed`, `new`, or "no render changed"); the folder it prints at the start (`--out DIR` picks it) always holds the latest of every image, so an image viewer open on it shows the result. A build that fails
prints its errors and waits for the next save. Ctrl-C stops it.

Other helpers for the loop: `scripts/test.sh changed` runs the fast tests of only the crates your diff touches and the crates that depend on them (it prints which and why; `--plan` only prints), and `scripts/tidy.sh` shows
(dry run) what `/target` holds that no build has used for 7 days, and every build of a test binary or the program beyond its newest three (cargo keeps them all: a week of work was 280 GiB of them); `scripts/tidy.sh --yes` removes it (never while cargo is using the folder, never anything outside `/target`). `AGENTS.md` is the short map of the repository for
an agent or a person arriving cold. The workflows in `.github/workflows/` (`gate.yml`, `mac.yml`) do nothing until they are enabled: the comment at the top of each says how, and what it costs.

What is tested is harm, loss and silent wrong answers: what the model may see and do, what is sent, what is written and where, what a script may do, what is sent to a terminal, whether a
store survives a bad file; the state machines (every state against every event); the guardrails and their own tests; and pure logic with a rule. See `docs/architecture.md`, "Testing": a test of a position, a
size, a colour or a label is not added back; contrast is held by the `contrast` guardrail over the theme tokens.

No test, scene or script starts a real agent or forge tool: the fake core runs only a stub on its own `Options::path`, a file in a folder the test owns, or a short list of harmless system programs (`sh` and `sleep`, from `/usr/bin` and `/bin`, never the caller's `PATH`), and every
tier of `scripts/test.sh`, `scripts/look.sh` and `scripts/perf.sh` puts a tripwire first on `PATH` (`scripts/tripwire.sh`: a `claude`, `omp`, `codex`, `gh`, ... that logs and exits 97) and fails with its log when anything started one by name (`docs/architecture.md`, "Testing").

The terminal core, `ghostty-sys`, is a git dependency on [herdr-app](https://github.com/herdrdev/herdr-app), pinned by `rev` in `Cargo.toml`
(`Cargo.lock` records it; bump it with `cargo update -p ghostty-sys`). Cargo checks out herdr-app's `vendor/ghostty` submodule with it, so the first
build fetches a few hundred MB into `~/.cargo/git`. Plain `cargo build -p rundr` works with nothing set up by hand: `.cargo/config.toml` points `ZIG` at
`scripts/zig`, which runs Zig 0.16 through `mise` (version from `mise.toml`; `mise install` fetches it) if `mise` is on `PATH`, else the `zig` on `PATH`.
To use another binary, set `RUNDR_ZIG` (used by the wrapper) or `ZIG` (replaces the wrapper) in your shell, or `ZIG` in your own `~/.cargo/config.toml`.

The UI framework, [rune](https://github.com/anomalyco/rune), is pinned by `rev` in `Cargo.toml` as well (`rune`, `rune-kit`, and `rune-theme-opencode`, `rune-notify` and the rest: one revision for all).
rundr followed the revision OpenCode (Rune) was on until that app ended in December 2026; it now picks its own. `rune`'s features are listed in the workspace `Cargo.toml`, each with what goes without it: read
rune's new `default` list at every bump, because a feature that is missing fails no build. They include `tooling`, so a release build keeps `--list-scenes`, `--scene`, `--snap`, `--tree` and `--script` (debug
builds always have them).

OpenCode (Rune)'s `opencode-ui` (MIT) draws the Changes view's chrome and `opencode-code-view` the Files pane's file view and a few pieces the diff shares (the find bar, the plus button, the line colours); the diff itself is the kit's `rune_kit::diff::DiffView` (`rune-kit`), over rundr's adapters in `crates/features/review/src/kit/`, `crates/features/walkthrough/src/excerpt_kit.rs` and `crates/rundr-ui/src/kitdiff/`. The two OpenCode crates are vendored in `vendor/opencode/` at one revision (`vendor/opencode/REV`) with rundr's patches, with a
two-file cut of `opencode-kit`; `opencode-search` is a git dependency at the revision `vendor/opencode/GIT_REV` names, and `rune-parts` an unmodified copy from it in `vendor/rune-parts/` (as a git dependency it would bring that workspace's older rune). They are vendored, not pinned, because the crates' own workspace turns on `serde_json/preserve_order`,
which would reorder the keys of every JSON object rundr writes. `opencode-i18n`, the words of those crates' labels, is vendored at `GIT_REV` with its English catalogs only: built as it is upstream it puts 63 locales' messages
in the binary (about 12 MiB), and rundr has one language.

To build against a local herdr-app checkout, add this to your own untracked `~/.cargo/config.toml` (or pass it once with `cargo --config`), never to the repo:

```toml
[patch."https://github.com/herdrdev/herdr-app"]
ghostty-sys = { path = "/path/to/herdr-app/crates/ghostty-sys" }
```

Cargo rewrites the `ghostty-sys` source line in `Cargo.lock` while the patch is active; don't commit that.

## Testing

Never run against your own core. Use an isolated core session and a scratch home:

```sh
export HC_SESSION=rundr-mine RUNDR_HOME=$(mktemp -d)
cargo run -p rundr
hc server stop      # with the same HC_SESSION, when done
```

`RUNDR_NO_SOUND=1` and `RUNDR_NO_NOTIFY=1` silence alerts; `RUNDR_NO_SOUND=1` also keeps a walkthrough's narration from being spoken (a scene, `--scene`, and the tests never speak). rune's headless tooling drives the app
with scripted input and writes a PNG or element tree, against the same session core:

```sh
target/debug/rundr --script events.json --snap out.png --tree out.json --size 1280x800 --at 4
```

Scripts can tap by element key (`divider-<container>-0`, `header-<pane>`, `sidebar-resize`),
drag, answer menus (`menu-pick`) and type.

`RUNDR_TRAFFIC_LIGHTS=1` lays a run out as macOS's window does (room for the traffic lights; the rail 80 points wide) on a machine that has none, and
`--chrome` then paints them where macOS puts them and lists any element within 4 points of them:
`RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --size 1280x800 --scale 2 --at 2`.
It changes nothing in a window that really has the lights, and rune's headless window on macOS always has them.

`RUNDR_TERM_SMOOTHING=auto|on|off` sets the terminals' text smoothing in a scene (a scene ignores `settings.json`; see above):
`RUNDR_TERM_SMOOTHING=off target/debug/rundr --scene pane --snap plain.png --size 1280x800 --scale 1 --at 2`.

### Scenes

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`,
`rail` (the sidebar folded), `avatars` (nine spaces outside any repository: the six hues, the first again, a Japanese name, an accented one, `ß`, and the home folder's `~`), `names` (how a space is named, from a real sidebar with other names), `trees` (two repositories of one name, a worktree, agents of every state), `sidebar` (herdr-app's sidebar in full: worktrees nested under their main checkout, ahead and behind, a request line, a header per machine, an agent in each group) and `sidebar-local` (the same with every space on this computer, as in herdr-app's own screenshot).
The Changes view's scenes are `change-*`, drawn from fixed data (no git, no forge, no model CLI: the data is `crates/rundr-change/src/fixture*.rs`, and a scene's sessions live under `$RUNDR_HOME/explain`). `change-review` is a synthetic change of four files (two hunks with signatures and a collapsed run between them, a second file, a lock file and a deleted file), `change-steps` that with a walkthrough of three steps (one over unchanged lines), `change-steps-seen` that part way read (and a second space's chip), and `change-empty` and `change-loading` the states with nothing to read. `change-plan` is the card of a change with no walkthrough, saying before a run what will be used ("Uses Auto: omp · anthropic/claude-sonnet-5-5"), and `change-auth-failed` the card after a run that could not use its model CLI (the whole reason as selectable text, "Try again" and "Choose model…"; the failure is fixed data, since a scene calls no CLI).
`change-spaces` and `change-spaces-hidden` are a second synthetic change of three files, with whitespace-only changes and a 300-character line, with them shown and hidden, `change-wrap` the same with lines wrapped and `change-ticks` the same with two files ticked and collapsed and one that was pushed to since (the "Updated" badge); `change-spaces-steps` is the whitespace fixture with the changes hidden and a walkthrough of four steps whose first lines are whitespace-only (a removed half of a pair, an added half, a hunk that is one row and a file that is one). `change-split` is a third synthetic change, made for the split layout: a changed pair, a run of three removed lines against two added, a pure addition, a pure removal, a reindented block, two long lines and an added file; the layout is `split`, and the scene needs a window wide enough for two halves beside the file tree, so look at it at 1600x1000.
`change-walk-look` is the player over a walkthrough whose second and third steps ask for a close look, with a rest of two groups, on its second step, `change-rest` Review over the same walkthrough, part read, with the first group of "The rest" open on its files, and `change-summary-look` the Summary over it, listing the two look-closely steps, one read and one not; `change-walk-rich` is the player on the fourth step of `fixture::walkthrough_rich`, which has two excerpts from two files with a caption each, three notes, a look of kind "A contract to check", an `also` file and two questions, and `change-summary-rich` the Summary over it.
`change-commits` is a change of three commits, the newest a merge, with no git (`change::fixture_commits` makes the three diffs and says which commit wrote each line of the range): All changes with the picker over "All changes · 3 commits"; a script opens the picker with `space c`, presses a row, filters, or goes with `] g`. `change-overview` is the three-commit change in the Overview mode for a worktree with a GitLab merge request aimed at `develop` (its title, state and people, a description in Markdown, checks of four stages and every status, the commits; `change::fixture_overview` is its fixed data, since a scene calls no forge), `change-overview-none` the same page for a branch with no request, and `change-overview-passing` the same request with every check passed (the Checks heading and its one row, the list closed).
`change-read` is the Read layout on the fourth step of `fixture::walkthrough_rich`, for a window 1600 wide, `change-read-narrow` the same at 1000x700 (the step list folded into its dropdown), `change-read-rest` the page of the rest, `change-caveats`, `change-caveats-review` and `change-caveats-overview` every caveat mark, and `change-read-agent` the same space with an agent terminal, where a question is typed, not copied. `change-instructions` is the player over the fixture walkthrough written with the repository's own instructions; the dialog is closed and a script opens it from the space menu: `{"type":"secondary-click","key":"space-sp1"}` then `{"type":"menu-pick","id":"instructions"}`; `change-instructions-dialog` has it open.
`change-ask` is `change-review` with two lines of the first hunk selected and the Ask the agent dialog open with a question typed; the second tab runs Claude Code, so Enter types the question into it and the toast's "Show terminal" selects that tab. `change-send-review` is Review with the preview of a review open over it: "Send 5 notes as comments to !565?", the request, "As weskor on gitlab.com", the five comments as they will be posted, the two notes that are not sent and the one that is left out; its send is a fixed fake (`RUNDR_SEND_OUTCOME` = `sent`, `fail3`, `stuck`, `publish` or `forever` says how it ends; a scene calls no forge).
The Settings page has a scene for each section (`settings` and `settings-appearance`, `settings-terminal`, `settings-changes`, `settings-requests`, `settings-walkthrough`, `settings-notifications`, `settings-shortcuts`, `settings-machines`), and its rows are held by in-process tests in `app/src/settings_page/tests.rs` (every field of `Settings` has a row, every row is drawn and ends inside the window at 1000, 1280 and 1600 points, each control writes `settings.json`, the shortcut editor records, refuses, reassigns and resets). `palette-recent`, `help`, `machines` and `add-machine` draw the palette with recent commands and the dialogs in OpenCode presets.
They live in `app/src/scenes.rs` and depend on no core, hostname or shell prompt, so scripts can
run on top of them:

```sh
target/debug/rundr --scene split --theme light --snap out.png --size 1280x800 --at 2
```

A scene's terminals use IBM Plex Mono (shipped with the app, so a family named `IBM Plex Mono` in `settings.json` works too); everything else in a scene is `Settings::default()`: the code font is OpenMono, the diff's lines wrap, a Changes view is made by the window's own constructor (`Rundr::change_view`). There are no golden images: `scripts/look.sh` renders scenes to look at.

**Themes, icons and fonts.** The whole window, the terminal's ground, ink, cursor and selection, the space tiles and the agent status colours come from one of OpenCode's 47 colour themes, each with a
light and a dark half (`color_theme` in `settings.json`, default `oc-2`). Settings has a **Theme** row that opens a searchable picker with swatches and live preview (Escape puts the saved theme back), and the
command palette has **Theme…**. Scenes take `--theme <id>` (`--theme dracula`, `--theme nord:light`; `light` and `dark` alone are the appearance as before). The terminal's 16 ANSI colours are rundr's own
and do not change with the theme. Menus on right-click are drawn by the app on every OS. **Coloured file icons** (`coloured_file_icons`, default on; Settings has the switch) draws OpenCode's coloured file
badges in lists and headers; trees stay grey. The terminal font accepts `OpenMono` and `OpenMono Nerd Font` (Settings, Font); the windows' code font is **OpenMono** by default (`code_font`: `OpenMono`, `IBM Plex Mono`, `System monospace` or an installed family; Settings, Code font) and **Text rendering** (Settings, Appearance; the palette's "Cycle text rendering") draws a Mac's text without font smoothing by default, as OpenCode does.
Licences of the icons and fonts: `THIRD_PARTY_NOTICES.md`; the rules: `docs/design-system.md`.

`app/tests/all/slow/idle.rs` holds the one rule of motion that is a test: after a scripted split, zoom, keep-as-tab, sort, fold, drag or a pointer on a header, an idle window draws no frames (the run's own
statistics at two times), and a terminal's grid changes size once per layout change. Reduce motion is Settings › Appearance (System, On, Off; `RUNDR_REDUCE_MOTION=1` forces it on in a headless run). See
[docs/design-system.md](design-system.md) for what the surfaces are built from and the rules
a UI change follows.

### Temp folders

Every test makes its folders through one guard (`crates/rundr-testkit/src/tmp.rs`, `rundr_testkit::tmp`, for the app's tests and every crate's; `crates/rundr-testkit/src/repo.rs` for the tests that need a git repository) that removes
the folder when the test ends, passing or panicking, and fails the test with the folder's name when it cannot remove it. The folders are made
under `std::env::temp_dir()`, so `TMPDIR` says where, and a process ended by `SIGINT`, `SIGTERM` or `SIGHUP` (a run that is cancelled or timed out)
ends what its tests started and removes the folders of the tests that were running. `SIGKILL` cannot be caught: a run ended that way leaves the
folders of the tests that were running, named `rundr-<tag>-…` (the app), `rundr-repo-…` (the repositories of the git tests) or `explain-mr-…` (the generator).

```sh
scripts/test.sh gate [cargo args]   # `full` once with TMPDIR at a fresh folder under /var/tmp, then that folder must be empty (the names are printed), then the guardrails, their tests and clippy
```

The gate checks it on the run it already makes; run it after adding a test that makes folders (use the guard, not `std::env::temp_dir()` directly) or starts a process. A scene makes no folder of its own in the temp folder: what it needs
(the Automations scenes' scratch store) is inside its `RUNDR_HOME`, which the caller's scratch folder or a test's guard removes, so a headless `--scene` run leaves no `rundr-*` in `/tmp`.
A scene or proof script of your own should do the same: `mktemp -d` under `/var/tmp` and an `EXIT` trap that removes it (see `.desk/proof/*/commands.sh`).

## Layout

The workspace is layered (the rules, the Host traits and the numbers are in [`docs/architecture.md`](architecture.md), "Crate map"; `scripts/guardrails.sh arch` keeps them):

- `crates/rundr-core`: the protocol and the shared model, no UI (`hc` connection, layout tree,
  layout documents, sync with the core).
- `crates/rundr-term`: libghostty-vt screen state plus a rune element and a GPU pass (through `rune::wgpu`) that draws
  the grid.
- `crates/rundr-shell`: what the window decides without drawing. `crates/rundr-git`, `crates/rundr-forge`: what is read of a repository and of its requests.
- `crates/rundr-explain`, `crates/rundr-automations`: the walkthrough generator and the automation engine, no UI.
- `crates/rundr-kernel`: what a feature may count on from the window with no UI (command descriptors, the registry a feature lists its commands and palette entries in, the host traits).
- `crates/rundr-ui`: what every feature draws with (theme tokens, the scroller, the progress row, keycaps and the other small widgets).
- `crates/features/<id>` (`rundr-feature-<id>`): one crate for each feature, with no dependency on another feature or on `app`: today `open-in` and `worktree`. The window implements each feature's `…Host` trait.
- `crates/rundr-testkit`: test helpers (the scratch-folder guard), a dev-dependency only.
- `app`: the window (`rundr` binary): sidebar, titlebar tabs, panes, palette, the wiring of the features (`hosts`), and the features that are not crates yet (the Changes view, the Files
  pane, settings, automations, the toolbox).

## herdr-core and herdr-app

rundr is just another client of the core, like herdr-app (the GPUI client). It speaks the same
protocol and keeps the same layout document (`doc.get`/`doc.set`, name `herdr-app`), so both can
share one core and see the same spaces. Its logic (model, layout, mirror, programs, commands,
keys) is copied from herdr-app and trimmed, not depended on.

**No mods.** herdr-app runs JavaScript mods; rundr has none (by decision). Everything is Rust.
A pane or block whose content is a mod (`{"mod": ...}`) is kept in the document untouched when
rundr edits other panes, and shown as an inert labelled placeholder. Layout/mod/update commands
are not in rundr's command table.

## How the Changes view is drawn

The Changes view is drawn on [OpenCode (Rune)](https://github.com/anomalyco/opencode-rune)'s `opencode-ui` and the kit's own diff view (`rune_kit::diff::DiffView`). What is not drawing (rows, the cursor, notes, threads, ticks, dwell, the keys) is the model, `crates/rundr-change`; each mode is a feature crate: Review is `crates/features/review` (`codeview.rs` holds the state the code view needs and the glue between the two, `review.rs`, `treeview.rs` and `diff.rs` the toolbar, the tree and the diff, `sends.rs`, `filejump.rs` and `grep.rs` the dialogs and the file jump), the Walkthrough `crates/features/walkthrough` (`readview.rs`, `play.rs` and `stepsview.rs`), the Overview `crates/features/overview`. The window composes them in `app/src/change/` (`frame.rs` is the card and its states, `header.rs` and `menu.rs` the header and its `⋯` menu).

- The tabs `Review 4`, `Walkthrough 2/4 done` and `Overview` are in the side panel's strip; with the `⋯` menu at the strip's end; under it is one 36 pt row of the view's own controls, with what fails in the request (a press shows the checks) and at the right the notices that
  apply and the spinner while something runs (the Overview has that row only while there is a notice). There is no key-hint footer. `⋯` is a menu with the keys as keycaps: Compare against…, Regenerate walkthrough…, Walkthrough instructions…, Walkthrough model…, Refresh request, Diff options ▸ (hide whitespace changes, hide test files, wrap, show discussion, unified, split), Automations for this space… and Keyboard shortcuts.
- Review has OpenCode's 48 pt toolbar (the tree toggle, the source, the numbers, the previous and next file, the layout, the file's viewed toggle), the tree beside the diff (no counts: they are in the tooltip; a letter
  only for added, deleted and renamed; a viewed file is faint with a check; the funnel at the filter's end lists Changed files / All files and the kinds), and a unified or split diff with the old and the new number in the unified one and no hunk header rows: a hunk's
  signature is the faint text of the "N unmodified lines" row above it, and `]c` and `[c` stop at a hunk's first line. A file is ticked (viewed) from its sticky header, the toolbar or `M`, and only then; lines that were read keep a dimmer bar. Notes,
  drafts and threads are cards under their line, and a `+` in the gutter starts a note; a saved note has a `⋯` menu (Edit, Delete, Copy reference). `/` opens a floating find bar.
- Walkthrough is the lesson as OpenCode draws a session: the step list, Read (a page of at most 696) and Play (the stage, the narration and a transport capsule beside the step's code), with its states.
- Overview is the request as a settings page of at most 696: title with the request's number, what it is, reviewers and labels, then Checks, Discussion, Description, Commits and By kind as titled rows without boxes; a branch with no request gets the page with what applies.
- Dialogs are OpenCode's: Summary, Regenerate walkthrough?, Ask the agent and Which agent?, Walkthrough instructions, Search the repository and the keys help. Escape closes the top one and the keys are the
  view's again; no key starts a generation or a send. The file jump (`space f`, `ctrl-p`) is OpenCode's quick open, the whole-file buffer is its code view, and the commit/source picker, the notes, the steps and the notices are its popovers.
- Toasts are OpenCode's, at the window's lower right. States (loading, failed with `Try again`, empty, another machine) are a title, a sentence and at most one action.
- The app's sidebar folds to its rail while the Changes panel is maximised; opening it by hand is remembered. Beside the terminals the sidebar is as it was.

The scenes are the `change-*` ones (and `since-*` and `tell-notes-*`, the notes popover with the button of "Send to agent" in each case; `rundr --list-scenes` names every one); `scripts/look.sh changes` and `scripts/look.sh walkthrough` draw them in both themes. The OpenCode crates are vendored in `vendor/opencode/`
(`scripts/vendor-opencode.sh --check` proves the tree is upstream plus `vendor/opencode/patches`; `vendor/opencode/PATCHES.md` says what each patch is for), and `THIRD_PARTY_NOTICES.md` has their licence.

## Making a release

1. Set `version` in `app/Cargo.toml` and write its section in `CHANGELOG.md` (it is also the release's text). Commit both.
2. Make the downloads. Each lands in a folder dist, with the licences of everything built into it (`scripts/third-party.mjs`):
   - **Linux**: `scripts/package-linux.sh`, on any Linux computer with docker or podman. It builds in an Ubuntu 24.04 container, because a binary built on a newer system does not start on an older one.
   - **macOS**: `scripts/package.sh` on a Mac, with the signature and Apple's check:

     ```sh
     xcrun notarytool store-credentials rundr        # once: it asks for your Apple account, team and an app-specific password
     security find-identity -v -p codesigning        # shows the certificate's name
     RUNDR_SIGN_ID="Developer ID Application: NAME (TEAM)" RUNDR_NOTARY_PROFILE=rundr scripts/package.sh
     ```
3. Sign the updates: with every system's download in the folder dist, `scripts/sign-release.sh` writes `latest.json` there. It needs the signing key, `~/.config/rundr-release/update-signing.key` on the owner's computer.
4. Try the downloads, tag the commit `vX.Y.Z` and put everything in dist in a GitHub release. Publishing it is what offers it to installed copies: they read `latest.json` of the newest release that is not a draft or a pre-release.

**The signing key** is not in the repository and never goes to GitHub. Its public half is in `crates/features/updates/src/engine.rs`, and an installed copy takes nothing the key did not sign. If the key is lost, no installed copy can be updated any more; if it leaks, someone else can make updates. Keep a copy in a password manager. To change it, first release a version that trusts both keys.

A Mac's copy updates itself only when it was made with a certificate (`RUNDR_SIGN_ID`): the new version must carry the same Apple team's signature and Apple's check.

GitHub can do the same: `.github/workflows/release.yml`, started by hand from the Actions tab, runs the same scripts and makes a draft release when it is started on a tag. It needs the secrets named at the top of that file, and minutes: the Linux build took 37 of them, and a private repository pays ten times as much for a Mac's. A public one pays nothing.

`rundr --version` says which version runs.

### Trying an update

A developer build reads two variables a release does not have: `RUNDR_UPDATE_FEED` (the address of a `latest.json`; `http` only for this computer) and `RUNDR_UPDATE_KEY` (the public key to trust, 64 hexadecimal digits). So a whole update, from one version to the next, can be tried with a key and a server of your own: build two versions, lay both out with `scripts/package.sh --binary PATH --any-glibc`, install the older with `--install-linux` under a temporary `HOME`, sign the newer with Rune's tool and serve it. Run the window in a compositor without a screen, never on someone's desktop, and give it the fake core (`crates/rundr-core/examples/fake_hc.rs`, as `hc` in the folder `HERDR_CORE_DIRS` names).
