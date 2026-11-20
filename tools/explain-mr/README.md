# explain-mr

A desktop app for reading a merge request from a local git checkout. It has two linked modes:

- **Walkthrough**: a generated, step by step explanation with a diagram, a transcript and the code excerpt for each step.
- **Review**: a keyboard-only diff reader with vim-style movement, read coverage and local notes.

The generator is also a command line tool, `explain-mr`. Design and contracts are in
[ARCHITECTURE.md](ARCHITECTURE.md).

## Requirements

- Node 22.12 or newer, npm, git.
- For generation: the `claude` CLI, logged in with a subscription (`claude login`). No API key is used.
- For `--pr`: `gh` (GitHub) or `glab` (GitLab), logged in.

## Install and build

```sh
cd tools/explain-mr
npm install
npm run build
```

`npm run build` writes `dist/`: `main.js`, `preload.js` and `cli.js` (esbuild) and `renderer/` (Vite).

## Run

```sh
npm start -- --repo=<path> --ref=<a..b>     # a range; a...b diffs from the merge base
npm start -- --repo=<path> --ref=<commit>   # one commit
npm start -- --repo=<path> --pr=<n>         # a PR or MR number, digits only
npm start                                   # the start screen: recent sessions and an open form
```

`npm start` builds first when a source file is newer than the last build. `npm run dev` rebuilds on
change and runs the app; press Ctrl-R in the window to load a new renderer build.

Press `?` in the app for the keys, `:` for the command line.

## Test

```sh
npm run typecheck
npm test          # unit tests (vitest)
npm run e2e       # end to end tests (Playwright driving Electron, one worker)
```

On Linux `npm run e2e` runs on a virtual display (`xvfb-run -a`, when it is installed), so no window
appears on the desktop. To run anything else that opens the app that way, go through the same
wrapper: `node scripts/xvfb.mjs <command>`. A bare `xvfb-run` is not enough on a Wayland session,
where Electron ignores `DISPLAY` and opens on the real desktop.

This machine is also used for games. `node scripts/loadcheck.mjs` prints `jobs=1` while a game is
running or the load is high, and `jobs=<cores / 2>` otherwise; the unit tests take their worker
count from it. Add `--why` to see the reason.

## Layout

```
src/shared/     types and pure logic used by every side
src/core/       git, diff, sessions, stores, search (node)
src/core/gen/   the generator
src/cli/        the explain-mr command
src/main/       Electron main process
src/preload/    the window.emr bridge
src/renderer/   the window: shell, walkthrough, review
tests/          unit, e2e and fixtures
shots/          screenshots
```
