# rundr

A desktop client for [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`), written in Rust with the
[rune](https://github.com/anomalyco/rune) UI framework. It shows what the core keeps: spaces,
tabs, split panes of live terminals, and the agents running in them (Needs you / Done / Working /
Idle, sub-agents, peek, keep as tab). Terminals keep running in the core when rundr closes. The sidebar is
herdr-app's: spaces with their worktrees nested under them, and the agents below (see [The sidebar](#the-sidebar)).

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
`agents.json` and `space-colors.json`. An older `settings.json` may still have keys rundr no longer reads (such as `lead`): they are
ignored and not written back.

**Terminal text.** `font` (a family, or a comma-separated list; empty: the system's monospace, Menlo on a Mac) and `font_size` (points,
13 by default) choose the face. `terminal_smoothing` (`"auto"`, `"on"`, `"off"`; also a row in the Settings window) is macOS font smoothing's
stem thickening, which rune applies to its own text and herdr-app gets from CoreGraphics: each glyph's outline grows by a radius that rises with the
ink's brightness and the size, so light text on a dark ground is as firm as the chrome beside it (a 13 pt stem at scale 1 gains about 0.3 px for graphite's
text and 0.14 px for paper's). `auto` does what rune does to its own text on the platform (thicken, on macOS, Windows and Linux alike), `on` and `off`
force it, `off` being the plain outlines rundr drew before. Emoji and box-drawing characters are never thickened. To see herdr-app's text
beside rundr's, give both the same face and size: herdr-app's `settings.json` (`~/.config/herdr-app/`) has `"font": "JetBrains Mono", "font_size": 14` by default and
ships the font; for rundr, install JetBrains Mono and put the same two lines in rundr's `settings.json`.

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

## The sidebar

The sidebar is herdr-app's: the **Spaces** above, the **Agents** below a divider, a footer. Each list scrolls on its own.

```
Spaces                          +        header; + makes a space
[H] HQ                         ↓71       a space: its avatar, its name, the commits behind (↓, red) or ahead (↑, green)
[C] Payments API  engi...        a dim subtitle only where it says something: repository · branch
  ⑂ refunds-as-a-joined-table             a worktree space, nested under its main checkout's: the branch icon
  ⑂ holiday-banner            ↑3
    ● !565 in review                     the worktree's open request, under it
[R] rundr                                 the selected space: the highlighted rounded row
──────────────────────────────────
Agents                          ◷        header; the toggle: priority (clock) or grouped by space
Needs you 1                              group headers, each with its count; Done is in the accent colour
 ▣ Payments API · Claude... 18m [!]
Done 1
 ▣ Shop App · Claude Code > ...    16h   ●
Working 2
Idle 1
 ▣ rundr · Claude Code > ...       3d    ○
──────────────────────────────────
⚙ Settings
+ Add machine
```

**Spaces** (`views/sidebar.rs`; the rules are `spaces.rs`, ported from herdr-app's `defaults/mods/spaces`). A space's name is
the one it was given, else its terminal's checkout folder, as herdr names it. After the name, dim, only what is unusual: the
repository and the branch, where the branch is left out when the name already says it or it is `main` / `master`, and the
repository when the name says it or the row is nested. A detached head says `detached`. The commits ahead and behind
(`↑N`, `↓N`) are the theme's green and red. They and the branch come from `git status --porcelain=v2 --branch`, run off the
UI thread (`git.rs`: in this process for a folder here, through the core's `machine.exec` for another machine's), when a
terminal's folder changes, when a local repository's HEAD, reflog or fetch record changes, and on a timer (60 seconds, while the window is in front)
for what moves no file, such as a push. A worktree space (a linked checkout of a repository whose main checkout is a space) sits under that
space, in the main checkout's machine group, with the branch icon in place of an avatar. A space whose branch has an open
request (in practice a worktree) is a taller row with a second line: a state dot under its icon and the summary (`!565 in review`): the data of herdr-app's `spaces-mr` mod,
which reads the labels `mr-watch.space`, `mr-watch.summary` and `mr-watch.status` of the running `herdr-mr-watch` terminal
(herdr-app-utils); rundr reads the same labels from the core's terminal list, so the line appears when that watcher runs. With more than one machine
known, each machine has a header (a fold, its state when it is not connected, its own `+`). Rows drag to reorder in a group where none is nested and none has a request line (the rows must be one height). A new space waits up to 1.5 seconds for its git facts before it is listed, so a worktree appears under its repository instead of jumping there.
A right-click opens the space's menu; a double press renames it.

**Agents** (`agents.rs`, from herdr-app's `defaults/mods/agents`). Rows are the agents with a pane, grouped Needs you, Done,
Working, Idle, each with its count, or (the toggle) grouped by space. A row: the program's icon, the space's name, the dim
` · <program> > <title>`, how long ago it changed (`<1m`, `16h`, `3d`) and its mark: a dot for done, a ring for idle, the
working spinner, a `!` pill for a blocked agent. A done agent you are looking at stays under Done until you leave it, as in herdr-app.
A row focuses its terminal; right-click for peek, pin to the top, end the terminal; sub-agents hang under their parent (pressing one peeks;
**Keep as tab** is in its menu), and a parent takes its most urgent sub-agent's place. The choice of sort is saved in `agents.json`.
`agent.next` / `agent.prev` walk the agents in the order shown; a blocked agent is never hidden.

**Footer.** `Settings` opens the Settings window. `Add machine` is herdr-app's `machine-add` mod (`machine_add.rs`): the hosts of `~/.ssh/config`
to pick from, or how ssh reaches it typed in, each added with `hc machine add <target> --json`. When the machine needs something
first (herdr-core installed there, a password, a new host key) the same command runs in a terminal of the core, shown over the
window, where the person answers it. A Mac that was added gets herdr's one note: macOS asks on its own screen before anything reads Desktop,
Documents or Downloads.

**The rail** (the sidebar folded, or dragged narrower than 160 points) shows a number per space, in the order the Spaces list shows, with a mark where an agent in it
is working, needs you or is done; the numbers are those places: `space.select` by number (Alt+1…9), `space.next` and `space.prev` use that order. The footer's
two entries are icons there.

### The window around it

As in herdr-app, the sidebar runs the window's whole height down the left, and the titlebar (the space's tabs, new tab,
palette, machines, settings) is a strip over the panes, right of it:

```
┌───────────────┬────────────────────────────────────────────┐
│ ●●●        ▣  │ ▸ tab  tab  +                      ⌕ ▭ ⚙   │  one band, 44 points tall
│ Spaces      + ├────────────────────────────────────────────┤
│ rundr  …      │ panes                                      │
└───────────────┴────────────────────────────────────────────┘
```

The sidebar's top strip carries the macOS traffic lights (left, over bare strip) and the toggle that folds the sidebar
to its rail and opens it again (right, as in herdr-app). Both the strip and the tab strip's empty stretch move the
window and a double press zooms it (macOS follows System Settings); a button in either keeps its press, and nothing
that is pressed or read sits under the traffic lights. On macOS the rail is as wide as the lights need (80 points, in
herdr-app 76); there they fill its strip, so the toggle is in the head row below, beside New space. In full screen the
lights are gone, and the rail is 52 points again. On Windows the caption buttons are at the right end of the tab strip
(rune keeps clear of them); on Linux the native frame stays. The sidebar's right edge (the full height) drags to resize,
and folding, resizing and the panes beside it move on the kit's folding spring as before. rundr has no hidden sidebar:
it is open or the rail (herdr-app's Cmd+B hides it; here `sidebar.toggle` folds it to the rail).

### Space avatars

A space has herdr-app's avatar: an 18-point rounded square in the space's colour with the first letter of its
name (upper-cased; `?` for no name; the name is the space's own, else its folder's, as in herdr-app). Rules, from
herdr-app's `defaults/mods/spaces/main.js` (the picker draws the same):

- A colour is **kept per space id**, never derived from it: one of six hues (herdr-app's names `ansi6 ansi3 ansi4 ansi5
  ansi2 ansi1`, teal, orange, blue, purple, green, pink) or a picked `#rrggbb`. A space seen without one gets the hue the
  fewest spaces use, once (the first in that order on a tie), spaces taken in the order of the layout; the entry of a
  space that no longer exists is dropped. Closing, adding or renaming a space moves no other colour. A space named `~` (the
  home folder) gets none and shows the first hue.
- herdr-app keeps its colours in its own folder (`shared.json`, key `space.colors`; `$HERDR_APP_HOME`, else
  `~/.config/herdr-app`). rundr keeps its own in `$RUNDR_HOME/space-colors.json` (same shape) and takes herdr-app's colour for every
  space it names, reading its file (never writing it) when it changes; so on one machine the same space is the same
  colour in both. A space herdr-app has not coloured yet is coloured by rundr with the same rule over what rundr
  has, and follows herdr-app's colour once it has one: until then the two may differ, as two herdr-app installs would.
- rundr's letter is dark ink (the kit's black), not herdr-app's white: white on the hues is 2.8 to 3.4:1; the dark letter is
  6.2 to 7.5:1 (the table is in `docs/design-system.md`).

Where it is: in front of every space that is its own entry in the list (a worktree space nested under its checkout has the branch icon instead), and on the rail.
Sub-agent rows have none, and the rail has numbers, as herdr-app's does.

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

`RUNDR_TRAFFIC_LIGHTS=1` lays a run out as macOS's window does (room for the traffic lights; the rail 80 points wide) on a machine that has none, and
`--chrome` then paints them where macOS puts them and lists any element within 4 points of them:
`RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --size 1280x800 --scale 2 --at 2`.
It changes nothing in a window that really has the lights, and rune's headless window on macOS always has them.

`RUNDR_TERM_SMOOTHING=auto|on|off` sets the terminals' text smoothing in a scene (a scene ignores `settings.json`; see above):
`RUNDR_TERM_SMOOTHING=off target/debug/rundr --scene pane --snap plain.png --size 1280x800 --scale 1 --at 2`.

### Scenes and golden snapshots

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`,
`rail` (the sidebar folded), `avatars` (nine spaces outside any repository: the six hues, the first again, a Japanese name, an accented one, `ß`, and the home folder's `~`), `names` (how a space is named, from a real sidebar with other names), `trees` (two repositories of one name, a worktree, agents of every state), `sidebar` (herdr-app's sidebar in full: worktrees nested under their main checkout, ahead and behind, a request line, a header per machine, an agent in each group; golden at 1000x900) and `sidebar-local` (the same with every space on this computer, as in herdr-app's own screenshot).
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

`app/tests/motion.rs` checks motion the same way: frames at fixed times after a scripted split,
zoom, keep-as-tab or sort (a scene's split starts a terminal that is a name only), the number of
times a terminal's grid changes size, that the window goes back to drawing nothing, and Reduce
Motion (`RUNDR_REDUCE_MOTION=1`), and folding the sidebar to its rail with the window settling afterwards.

A failing scene writes its render to the temporary folder and names it in the failure. See
[docs/design-system.md](docs/design-system.md) for what the surfaces are built from and the rules
a UI change follows.
