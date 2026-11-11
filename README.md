# rundr

A desktop client for [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`), written in Rust with the
[rune](https://github.com/anomalyco/rune) UI framework. It shows what the core keeps: spaces,
tabs, split panes of live terminals, and the agents running in them (Needs you / Done / Working /
Idle, sub-agents, peek, keep as tab). Terminals keep running in the core when rundr closes.

## Build and run

```sh
cargo build -p rundr          # needs the Rust toolchain in rust-toolchain.toml and Zig (see .cargo/config.toml)
cargo run -p rundr
cargo test -p rundr
```

`hc` (herdr-core) must be installed; rundr starts it if needed and shows an error view when it
is missing or too old. Settings, keys and window state live in `$RUNDR_HOME` (default
`~/.config/rundr`): `settings.json` (also edited by the Settings window, ⌘,; reloaded live),
`keys.json` (herdr's `keys.json` format, merged over the defaults), `ui.json`, `view.json`,
`agents.json`.

## Layout

- `crates/rundr-core`: the protocol and the shared model, no UI (`hc` connection, layout tree,
  layout documents, sync with the core).
- `crates/rundr-term`: libghostty-vt screen state plus a rune element and a wgpu pass that draws
  the grid.
- `app`: the window (`rundr` binary): sidebar, titlebar tabs, panes, palette, settings.

## herdr-core and herdr-app

rundr is just another client of the core, like herdr-app (the GPUI client). It speaks the same
protocol and keeps the same layout document (`doc.get`/`doc.set`, name `herdr-app`), so both can
share one core and see the same spaces. Its logic (model, layout, mirror, programs, commands,
keys) is copied from herdr-app and trimmed, not depended on.

**No mods.** herdr-app runs JavaScript mods; rundr has none (by decision). Everything is Rust.
A pane or block whose content is a mod (`{"mod": ...}`) is kept in the document untouched when
rundr edits other panes, and shown as an inert labelled placeholder. Layout/mod/update commands
are not in rundr's command table.

## Testing

Never run against your own core. Use an isolated core session and a scratch home:

```sh
export HC_SESSION=rundr-mine RUNDR_HOME=$(mktemp -d)
cargo run -p rundr
hc server stop      # with the same HC_SESSION, when done
```

`RUNDR_NO_SOUND=1` and `RUNDR_NO_NOTIFY=1` silence alerts. rune's headless tooling drives the app
with scripted input and writes a PNG or element tree, against the same session core:

```sh
target/debug/rundr --script events.json --snap out.png --tree out.json --size 1280x800 --at 4
```

Scripts can tap by element key (`divider-<container>-0`, `header-<pane>`, `sidebar-resize`),
drag, answer menus (`menu-pick`) and type.

### Scenes and golden snapshots

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`.
They live in `app/src/scenes.rs` and depend on no core, hostname or shell prompt, so scripts can
run on top of them:

```sh
target/debug/rundr --scene split --theme light --snap out.png --size 1280x800 --at 2
```

The golden tests draw each scene headless in light and dark and compare it with the PNG in
`app/tests/golden/`, allowing 12 levels per channel on up to 200 pixels. A scene's terminals use IBM Plex Mono (shipped
with the app, so a family named `IBM Plex Mono` in `settings.json` works too). They run on macOS,
where the goldens are made, and skip elsewhere.

```sh
cargo test -p rundr --test golden                          # compare
RUNDR_UPDATE_GOLDENS=1 cargo test -p rundr --test golden   # rewrite after an intended change
```

`app/tests/scripted.rs` drives a scene with a `--script` and reads the `--tree` dump back (pressing a
toast dismisses it and focuses its agent).

`app/tests/motion.rs` checks motion the same way: frames at fixed times after a scripted split,
zoom, keep-as-tab or sort (a scene's split starts a terminal that is a name only), the number of
times a terminal's grid changes size, that the window goes back to drawing nothing, and Reduce
Motion (`RUNDR_REDUCE_MOTION=1`).

A failing scene writes its render to the temporary folder and names it in the failure. See
[docs/design-system.md](docs/design-system.md) for what the surfaces are built from and the rules
a UI change follows.
