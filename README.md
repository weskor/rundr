# rundr

A desktop client for [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`), written in Rust with the
[rune](https://github.com/anomalyco/rune) UI framework. It shows what the core keeps: spaces,
tabs, split panes of live terminals, and the agents running in them (Needs you / Done / Working /
Idle, sub-agents, peek, keep as tab). Terminals keep running in the core when rundr closes. The sidebar is
herdr-app's: spaces with their worktrees nested under them, and the agents below (see [The sidebar](#the-sidebar)).

## Build and run

```sh
cargo build -p rundr          # needs the Rust toolchain in rust-toolchain.toml; Zig 0.16 comes through scripts/zig (see below)
cargo run -p rundr
cargo test -p rundr
```

The terminal core, `ghostty-sys`, is a git dependency on [herdr-app](https://github.com/herdrdev/herdr-app), pinned by `rev` in `Cargo.toml`
(`Cargo.lock` records it; bump it with `cargo update -p ghostty-sys`). Cargo checks out herdr-app's `vendor/ghostty` submodule with it, so the first
build fetches a few hundred MB into `~/.cargo/git`. Plain `cargo build -p rundr` works with nothing set up by hand: `.cargo/config.toml` points `ZIG` at
`scripts/zig`, which runs Zig 0.16 through `mise` (version from `mise.toml`; `mise install` fetches it) if `mise` is on `PATH`, else the `zig` on `PATH`.
To use another binary, set `RUNDR_ZIG` (used by the wrapper) or `ZIG` (replaces the wrapper) in your shell, or `ZIG` in your own `~/.cargo/config.toml`.

To build against a local herdr-app checkout, add this to your own untracked `~/.cargo/config.toml` (or pass it once with `cargo --config`), never to the repo:

```toml
[patch."https://github.com/herdrdev/herdr-app"]
ghostty-sys = { path = "/path/to/herdr-app/crates/ghostty-sys" }
```

Cargo rewrites the `ghostty-sys` source line in `Cargo.lock` while the patch is active; don't commit that.

`hc` (herdr-core) must be installed; rundr starts it if needed and shows an error view when it
is missing or too old. Settings, keys and window state live in `$RUNDR_HOME` (default
`~/.config/rundr`): `settings.json` (also edited by the Settings window, ⌘,; reloaded live),
`keys.json` (herdr's `keys.json` format, merged over the defaults), `ui.json`, `view.json`,
`agents.json` and `space-colors.json`. An older `settings.json` may still have keys rundr no longer reads (such as `lead`): they are
ignored and not written back.

**Narration.** `speak_narration` (`true` by default; the Settings window's "Speak narration", the mute button in the walkthrough player, and `m` there) reads a
walkthrough's narration aloud with the system's speech engine (macOS: `AVSpeechSynthesizer`; elsewhere the setting does nothing). `narration_voice` is the
identifier of the voice that speaks it (`com.apple.voice.compact.en-US.Samantha`; the Settings window's "Narration voice" lists the voices installed on the Mac); empty, or
a voice that is not installed, is the system's default voice for the narration's language (walkthroughs are written in English: the system's own English, else `en-US`).

**Terminal text.** `font` (a family, or a comma-separated list; empty: the system's monospace, Menlo on a Mac) and `font_size` (points,
13 by default) choose the face. `terminal_smoothing` (`"auto"`, `"on"`, `"off"`; also a row in the Settings window) is macOS font smoothing's
stem thickening, which rune applies to its own text and herdr-app gets from CoreGraphics: each glyph's outline grows by a radius that rises with the
ink's brightness and the size, so light text on a dark ground is as firm as the chrome beside it (a 13 pt stem at scale 1 gains about 0.3 px for graphite's
text and 0.14 px for paper's). `auto` does what rune does to its own text on the platform (thicken, on macOS, Windows and Linux alike), `on` and `off`
force it, `off` being the plain outlines rundr drew before. Emoji and box-drawing characters are never thickened. To see herdr-app's text
beside rundr's, give both the same face and size: herdr-app's `settings.json` (`~/.config/herdr-app/`) has `"font": "JetBrains Mono", "font_size": 14` by default and
ships the font; for rundr, install JetBrains Mono and put the same two lines in rundr's `settings.json`.

## The Change view

What a worktree space has done, read in the window: `merge-base(target, HEAD)..HEAD` of its folder, committed work only, where the target is the branch it will merge
into: the repository's default branch (`origin/HEAD`, else `origin/main`, `origin/master`, `main`, `master`), or the branch's own upstream when that is another
branch (`--track origin/develop`). A pushed branch is not compared with its own remote copy, so it keeps its commits and diff. The header says which: "3 commits · vs
origin/main". The sidebar's ahead number is the tracking branch's and is a different number. Open it with the palette ("Open change"), the space's right-click menu,
or `change.open` (Ctrl+Shift+D; ⌘⇧R on a Mac, where ⌘⇧D splits down), or the **Changes** button at the right end of the tab strip (herdr-app's panel button). While a space's view is open it is a **tab** of that space's tab strip, "Changes" (or the request's number, `!565`, where the space has a merge request), always the last one, with the tab's own look and close button.
It is rundr's own: it is kept in `ui.json` (and so is there, in front or behind, after a restart) and is never part of the layout the core syncs, so no other client sees it. It cannot be dragged, and real tabs cannot be dropped after it. While its tab is the selected one it takes over the space's pane area and no real tab looks selected.
Pressing the tab, `tab.next` / `tab.prev` (which walk the real tabs and then it) or `tab.select:N` (it is the position after the last tab) shows the view; pressing a real tab shows that tab and leaves the Changes tab in the strip. The Changes button opens it, selects it, and, while it is in front, goes back to the tab that was shown before it.
The tab's close button, a middle press, `q` in the view (after it has taken off whatever is over the diff) and the key for `tab.close` (Ctrl+Shift+W; ⌘W on a Mac) close the view and bring back the real tab that was shown before it; Escape never closes it. While it is in front, commands that act on "the shown tab" or "the focused pane" (rename, put away, split, close or zoom a pane, `pane.go`, `pane.swap`, …) are refused rather than acting on a terminal hidden behind the view.
Whether it is open, its mode and its cursor are in `ui.json`, per space, and are never part of the layout the core syncs. It reads this computer's
repositories only; a space on another machine says so.

Review is a unified diff with syntax colours; a hunk's header is the signature git found above it (`path:line` when it found none), and unchanged
lines between hunks are a bar that reads "N unmodified lines" and their line numbers. Lock files, deleted files and binary files start folded. Keys
(single keys are in the `change` section of `keys.json`; sequences are fixed and listed in the keys help): `j` `k` rows, `gg` `G` ends, `Ctrl-d`
`Ctrl-u` half a page, `]c` `[c` hunks, `]` `[` files, `/` search then `n` `N` (smart case; Enter keeps it, Escape puts the cursor back), `Enter` or
`z o` on a bar or a hunk's header opens lines (the file's two texts are read from git then), `z k` and `z j` on a bar open a chunk of 20 lines up or
down (the bar's chevrons do the same), `z a` folds a file, `m` marks the hunk under the cursor as read and `M` every hunk of its file, `1`
Walkthrough (not built yet) `2` Review, `q` closes the tab (Escape takes off what is over the diff, a selection or an open input, and never closes it). Tab is never bound.

What has been read is kept: a changed line is seen once it has stayed in view for 600 ms (`RUNDR_EXPLAIN_DWELL_LINE_MS` sets another dwell, in
milliseconds, for a scene or a test only: a normal launch ignores it) while the window is active, the view is in front in Review with nothing over it, and a key has been handled by the view since it was
opened (opening it, or starting the app, marks nothing). Seen lines carry a thin mark in the gutter, hunks and files show `seen/total` and a bar, the
header says `N of M lines seen · H of K hunks`, and a space's sidebar row shows `seen/total` as a chip that opens its view. Lock files, deleted
files and binary files are not counted, nor is a file whose type changed (a file that became a symlink, or the reverse: git prints it as two sections, which can never be read as one). Coverage is saved in the change's session folder, `$RUNDR_HOME/explain/sessions/<repo>/<base>..<head>/`
(`coverage.json`, written atomically a moment after the last change, and when the view closes, the space is switched or the app quits). When the
session has a `walkthrough.json`, Review lists its steps in a rail on the left, each checked once its lines are read (a step over unchanged lines
is a dash, checked when its hunk is marked), and names the step that owns the hunk under the cursor above the diff; `space s` moves the keys between
the rail and the diff, `Enter` on a step puts the cursor on its first line.

Review has a **file tree** on the right of the diff, in the manner of Pierre's `@pierre/trees` beside `@pierre/diffs`: the files of the change as one outline (a
chain of folders that hold nothing else is one row, `crates/rundr-explain/src`; folders before files, names sorted without regard to case), each with its git
status as a quiet letter (`A` `M` `D` `R`, and `T` for a type change), its `+N −M`, a check once every countable hunk of it is read (else the thin bar the diff's
file rows have) and a note count; a folder shows how many changed files are beneath it, and lock, deleted, binary and type-changed files are dimmed, since they
are outside the totals. The highlighted row follows the diff: the file under the cursor, or the one pinned in the sticky header while the wheel scrolls,
with its folders open and in view. A press on a file, or `Enter` on it, puts the diff's cursor on that file's header (unfolding it) at the top of the view; it is
a jump like any other, so the tree never marks anything as read. The scope switch at the head of the panel lists **Changed** files (the default) or **All**
of them at the head of the change (the list `space f` reads, loaded once off the UI thread: a file the change does not touch opens as the whole-file buffer);
the field under it filters by path (every word in it, case aside; folders of the matches stay), Escape clears it. `space t` shows or hides the tree (the
button in the header does too, and it is in the palette as "Toggle file tree"; the choice is kept per space in `ui.json`), `space o` moves the keys into it and
back: there `j` `k` move, `h` `l` close and open a folder (or go to its parent), `Enter` selects, `/` focuses the filter and Escape gives the keys back (the
arrows, Home, End and the page keys are the kit's; typing to find a row and Space are not used, since letters are the diff's keys and Space is the leader).
Drag its hairline to resize it (200 to 420 points, 264 by default, saved in `ui.json` as `tree_width`). It hides itself where the Change view is narrower
than 900 points, comes back when there is room, is never drawn where it would leave the diff less than 480 points (it gives up width first), and Walkthrough mode
does not show it; `space t` opens it by hand in a narrow view as long as the diff keeps its 480.

**Diff options** are a button in Review's header (the sliders icon, tooltip "Diff options") that opens the kit's menu: *Hide whitespace changes*, *Wrap lines*, the change style
(Fill, Bars, Classic: the setting the Settings window has, mirrored) and the layout (Unified, Split; below). Each has a key (`space w`, `space l`, `space y`, which steps the style, and `space v`; listed in the keys help) and a
palette command (`change.option` with `whitespace`, `wrap`, `style` or `layout`; "Toggle hide whitespace changes", "Toggle wrap lines", "Next change style", "Toggle split view"), and is kept in `settings.json`
(`change_hide_whitespace` and `change_wrap`, both off by default, `change_style` and `change_layout`) for every Change view. **Hiding whitespace changes** is a display filter over the same diff, so hunk
ids, notes and what `coverage.json` holds do not change: in a run of removed lines followed by added ones, a removed and an added line that are equal once every
whitespace character is taken out (indentation, trailing spaces, tabs against spaces, a CRLF against an LF) are a pair, taken greedily in order, and a blank line
added or removed with no partner is whitespace only too; a moved line is not a pair. A pair is drawn as one row, the new text with no tint and no change bar and a faint
dot in the icon column ("whitespace only"); a hunk whose every change is whitespace only is folded to one bar, "whitespace only · N lines", that opens like the bar of unmodified lines. A file's
`+N −M` stay the real figures (its tooltip says "(whitespace hidden)"). While the option is on those lines are in no total (the header reads "… lines seen · K whitespace-only not
counted"), dwell never marks them seen and nothing is written for them, so turning it off puts them back unseen. **Wrapping lines** wraps a long line inside the text column, so
nothing scrolls sideways (with it off, the wheel and the trackpad scroll the unified diff left and right, and `z l` and `z h` move it eight columns); a wrapped line is still one row for the cursor, the selection,
a note, a search match and the coverage, with its number and marks on its first visual line, the tint and the bar all the way down, and the width follows the diff column
(the file tree open or closed, the window's size). The rows differ in height, which rune's virtual list measures; a 16 000-line diff still builds only what is on screen, and the
four-row scroll margin shortens before the cursor's own row would leave the view.

**Split layout.** Review draws a changed line either unified (the default: a removed line above the added one, one gutter of two numbers) or **split**, as t3code and Pierre's diffs offer: the old text on the left and the
new on the right, each half with its own bar, line-number gutter and text column, a 1 pt divider between them. A removed line shares a row with the added line it was replaced by (the pairing is the kit's, the one that marks
the words that changed inside both lines, which are marked on both halves in all three change styles), a pure removal has an empty right half and a pure addition an empty left one (the kit's `layer_01`, the surface colour of
a card), and an unchanged line is the same text on both halves. A file's header, a hunk's signature, the bar of unmodified lines (and its chunk buttons), a note's card, the composer and the pinned file header span both sides,
with their text where the old half's text starts, so every kind of row is on the one grid (`app/src/change/layout.rs`); a file with one side only (added, or deleted) is drawn unified, in one column across the width. It is a
presentation of the same rows and not a second model: hunk ids, line indices, coverage (a row that has been in view for the dwell marks both of its lines seen; the figures are the unified layout's), notes, the selection and
the search are the same. `j` and `k` move by row, so a pair is one stop; a press on a half's number selects that half's line (Shift extends, `V` then `j` and `k` stretch by a row, and a note is written on the old line when the
selection was made on the old half and on the new line otherwise); a note's row and the composer sit under the pair's row; a search match is on either half, and the footer says which ("match on the old side"); hiding
whitespace changes makes a whitespace-only pair one untinted row, old text left and new text right; wrapped lines wrap in each half's own column and the row is as tall as the taller half. With lines not wrapped each half clips
its text and `z l` and `z h` shift both halves by eight columns together (the gutters stay); the wheel does not move a split view sideways, and long lines are cut at the half's edge until then.

The choice is `change_layout` in `settings.json` (`"unified"`, the default, or `"split"`), set by the Diff options menu (a *Layout* group with Unified and Split), `space v` and the palette ("Toggle split view",
`change.option` with `layout`). Split needs a diff column of two halves of 420 points (the Change view's card less the steps rail and the file tree): where there is less, the view is drawn unified, the menu says
"Split needs a wider view" under Split, and the choice is kept, so split comes back when the tree is closed or the window widened (a column that has not been laid out yet counts as wide).

**File ticks.** A file's header has a checkbox (the kit's) before its `+N −M`, for files that count (not lock, deleted, binary or type-changed files). A file is *viewed* when every hunk of it
that counts is read; ticking it (the box, or `M`, or `m` on its header) marks every hunk and **folds** it to its header, dimmed, with the box checked; unticking it takes back what was read in it and
unfolds it. A file read through by dwell alone is shown ticked but is not folded (no jump while reading); `M` or the box folds it. `Enter` or `z a` on a folded file opens it without unticking, and `]` `[` stop on it
as on any file. The header says `3 of 12 files viewed`, and the tree's rows show the same check. **Changed since you viewed it:** `coverage.json` has an optional `files` map (`path → { viewed, digest }`, the
digest being 12 hex of the sha1 of the file's hunk ids in order; old files and old readers do without it). When a refresh loads the newer range, each file that was viewed keeps its tick, and
stays folded, if its hunks are the same, and otherwise comes up open with a "Changed" badge ("Pushed to since you viewed it"; the tree shows its letter `C`), its box empty, the hunks whose id is unchanged
keeping what was read and the new ones unseen; the header reads `2 of 3 files viewed · 1 changed`. Reading the rest of the file, or ticking it, clears the badge; a file that is new in the range has none. The
carry is a refresh's, as coverage and notes are: a view opened afresh on a newer range of the branch starts from its own, empty, session.

Walkthrough mode plays the walkthrough as a lesson (its keys are in the keys help). The column is laid out code first: the step strip, the diagram, the narration as a caption band (exactly the lines it takes, one to four, never a cut line; the word being spoken has a soft accent fill and no word changes width, so the lines never move), the transport bar and, under it, the step's code, which has all the height the diagram (only as tall as its drawing needs, at most two fifths of the column) and the caption leave. The boundary between the transport bar and the code is a handle you can drag (it always follows the pointer; the diagram then scrolls if it no longer fits); a double press on it, or `\`, gives the code back to auto, and `=` and `-` make it three rows taller or shorter. A dragged size is kept in `ui.json` as `walk_code` (a share of the column; absent means auto; the `0.35` the first versions wrote for everyone is read as auto). On macOS it is **spoken**: the narration is read aloud by the system voice (`speak_narration` and `narration_voice` in `settings.json`, see above) and the lit word follows the voice, not a timer, so the two cannot drift. Play and pause pause and resume the voice; next, previous, a press in the rail and replay stop it and speak the new step from its start; the speed button (1x, 1.25x, 1.5x, 2x) sets the voice's rate, and changing it mid-step goes on from the word being said; the speaker button next to the speed (and `m`, which is "mark hunk" in Review) mutes and unmutes. Muted, with no speech engine, with `RUNDR_NO_SOUND=1`, or if the voice does not start within 5 seconds (a toast says so; a voice that starts but names no word for 2 seconds hands the highlight back to the schedule for that step), the narration plays in silence at its schedule's pace, as it always did. Speech stops when the view closes or loses the player, the tab or space changes, and when rundr quits. With no walkthrough, or only a summary, it has a **Generate
walkthrough** button (also the palette's "Generate walkthrough", and an icon button in the header once one exists; no key does it): it runs the generator of
`rundr explain generate` in the window, with your subscription login (Claude's, or omp's) and no API key, shows its phases with a **Cancel** button, and replaces an existing
walkthrough only after the "Replace walkthrough?" dialog and only if the new one passes its checks; a failure of the model CLI is a toast and leaves the file
as it was. The view keeps the range it loaded; when the worktree has newer commits it says "Newer commits available" and **Refresh** takes them, carrying
coverage and notes over for the hunks that did not change (notes whose hunk is gone are kept and listed as unanchored). A linked worktree that has commits its target lacks
and no session yet shows a quiet "Review" chip in its sidebar row; pressing it, or "Open change" in the row's menu, opens that space's view.

The generator runs `omp` or `claude`. **Choosing** (Settings, **Walkthrough model**; on the command line `--cli=auto|omp|claude` and `--model=<provider/name>`): a provider chooser lists **Auto**, every provider omp lists
(one with no OAuth login that is not a custom provider is shown disabled, "not logged in", and cannot be chosen: the generator never uses an API key; a **custom provider**, one your own omp configuration defines, reads "custom provider from your omp configuration" and can be chosen: see below) and **Claude Code**; under it a searchable model chooser for the chosen omp provider (**Provider default**
first: your own omp default when it is on that provider, else the first model omp lists for it, since omp 19.1.0 prints no default or newest flag; choosing it writes that model by name) or, for Claude Code, a field for
an optional alias. The window writes the two keys that were already in `settings.json`: `explain_cli: "omp"` and `explain_model: "<provider>/<name>"`, or `"claude"` and the alias, or `"auto"` and nothing, so an old file
reads the same. A saved model omp does not list any more is shown as unavailable, with why, and is kept until you choose another. The list is read when the window opens (a spinner row meanwhile; where omp cannot be used an
error row has the reason and **Retry**); a Walkthrough card's **Choose model…** opens the window at this section.

**Auto** tries, in order: your omp default model if its provider is usable (it has an OAuth login, or it is a custom provider of your own omp configuration); else the first provider omp lists that has an OAuth login, with its first model (the run says so in a note); else `claude` (on PATH, `--tools`
listed, logged in with a subscription). A custom provider that is not your default is used only when you choose it (Settings, or `--model=<provider/name>`). Each candidate goes through its whole preflight (flags, the tools-off probe), and the reasons the skipped ones gave are shown only if nothing works, in one error that names each CLI,
its provider and model, the precise reason, and one sentence of what to do. Before a run the Walkthrough card and the generating view say what will be used ("Uses omp · anthropic/claude-sonnet-5-5", "Auto: omp · …"), from
the same choice the run makes (`rundr_explain::generator::plan`: no model call), found on a worker thread and kept for the session. When a run fails the card keeps the whole text, selectable, with **Try again** and **Choose model…**;
the toast is one line of it. When an omp that is installed could not be used, the run says why (a `select` progress line, the result's `notes`, and the outcome toast). With no model given and `--cli=omp`, omp runs the model of your own omp
settings: `omp config get modelRoles --json`, its `default` role, `provider/name` with an optional `:level` that is one of omp's thinking levels (`off`, `minimal`,
`low`, `medium`, `high`, `xhigh`, `max`, `auto`) and is passed on as `--thinking=<level>`; run in the cleaned environment, in an empty directory, against your real agent
directory, and nothing else of it is read. Anything that is not `provider/name` (or has another suffix) is no default model: with `--cli=omp` it is exit 1 with "omp has no default model" and what to do, and in Auto it passes to the
next candidate. A model you give always wins. A model with a
`/` is omp's (`anthropic/claude-sonnet-5-5`) and one without is claude's (`sonnet`): `--cli=omp` or `--cli=claude` with a model of the other kind is exit 1, and in Auto the
CLI that cannot use the setting runs with its own default and the result says so ("claude used its default model; the model setting applies to omp."). The window's progress and its
outcome toast name the CLI and the model that actually ran, and so does `--json` (`cli`, `model`, `notes`). Every guard is the same for both: no overwrite without
`--force` and a passing check, a failure never writes, the child's environment is an allowlist with no key, the prompt goes in on stdin only, the child leads its own process
group, and there are timeouts. The walkthrough's `meta.cli` and `meta.model` say which wrote it.

Every model call (and `omp config get`) runs in a scratch directory `explain-mr-<pid>-…` of mode 0700 in the temp directory (`TMPDIR` for the command line, a
`GenOpts.tmp` for the library) and it is removed on every way out: success, each failure, cancel, timeout, the owner's kill, SIGTERM or SIGINT, and the process
leaving while a run goes on (an `atexit` hook kills the model's process group and removes what is left). omp's holds only symlinks to your login, and removing it never touches what they point at.

omp is the harder one to run safely, because `omp --no-tools` leaves the MCP tools of your `mcp.json` on (they can write and delete notes) and has tools of its own
(`report_issue`, `goal`), so tools off is checked and not assumed. Each omp call gets a scratch agent directory (`PI_CODING_AGENT_DIR`, and `HOME`, inside its
own temp directory, removed afterwards) with only symlinks to the login and the model catalogue (`agent.db`, `models.db` and their `-wal` and `-shm` files, from the
agent directory omp itself would use, a profile's included) and a settings overlay passed with `--config` (`dev.autoqa`, `goal.enabled`, `mcp.enableProjectConfig`,
`memory.backend`, `telemetry.otlpExportEnabled` all off); no `mcp.json`, `config.yml` or extension is reachable. The flags are `-p --no-tools --no-session
--no-extensions --no-skills --no-rules --no-context-files --no-title --no-lsp --offline --no-judge --no-spotlight --mode json`, in an empty working directory. The preflight
requires `omp --help` to list `--no-tools`, `--mode` and `--config`, then runs a probe with the same flags and the fixed prompt "Reply with exactly: ok" (no repository
data): the assistant message's `requestControls.tools` must list no declared, deferred or active tool, else the run stops with `tools-not-off` (exit 2) naming them,
before the diff is sent. A passing probe is remembered in `omp-preflight.json` in the explain data folder, keyed by omp's version, the flags and the overlay (`meta.toolsOff` of the written walkthrough says `reported`). The real
run's events are held to the same: a declared tool, a tool call, or events that do not say what was declared discard the answer. The provider must be usable: it has an OAuth login, or it is a
custom provider of your own omp configuration (below); any other provider (a built-in one reached with a stored or environment API key) is refused, because the generator never uses a paid API key.
`omp token <provider> --list` lists the provider's OAuth accounts (an index and an identity, never a secret; only the count is read, and the identity is never stored, logged or shown), and none, for a provider that is not custom, is `not-subscription`
(exit 2, and the error says whose login is missing, where it looked, and `omp login <provider>`); no key is passed and none is in the environment. One case this cannot see: every OAuth account of the provider unusable at that
moment, when omp falls back to a stored API key for it.

**Custom providers (omp 19.1.0; its documentation is `docs/models.md` in github.com/can1357/oh-my-pi, and the program itself).** A provider you define yourself in omp's `models.yml` (or `models.yaml`, when there is no `models.yml`)
in the agent directory (`~/.omp/agent`, the profile's or `PI_CODING_AGENT_DIR`) under `providers:` with its own `models`, a `baseUrl`, an `api` and an `apiKey`: a corporate gateway that takes an Entra ID token, a local server. Its credential is
whatever you configured: `apiKey` is the name of an environment variable (the literal text when it is unset) or `!<command>`, which omp runs as `/bin/sh -c` (10 seconds; stdout, trimmed, is the key) when a request needs it, in omp's own
environment and with its `HOME`, so `apiKey: "!az account get-access-token --query accessToken -o tsv"` needs `~/.azure`, `PATH` and perhaps `AZURE_CONFIG_DIR`. omp orders credentials: `--api-key`, the `models.yml` key of the provider, a stored
OAuth login, a stored API key, a registered fallback, the provider's environment variable, any other stored key. rundr calls a provider **custom** when that file gives it models of its own (decided from the file's provider ids, never from a
name; only the ids are read, never a key or a header; an entry that only overrides a built-in provider with a base URL or a key is not custom; `models.yml` is read as block YAML or JSON, and the Settings window and `rundr explain models` say so when it
is written another way). It is **usable** with no OAuth login and with no check of its credential: that is your own arrangement. An OAuth login wins where a provider has both. In Auto it is used only when it is your omp default; otherwise choose it.
What differs in the run: the scratch agent directory also links the `models.yml` (never `mcp.json`, `config.yml`, extensions, skills or sessions); `HOME` is your own and `PATH` the parent's (an OAuth run keeps the scratch `HOME`); the environment
also passes, when set, `AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG` and
`SSH_AUTH_SOCK`, and the names in the setting **`explain_env`** (`settings.json`: an array of exact variable names, default empty: "extra environment variables passed to omp for custom providers"; the Settings window has a field for it;
`rundr explain generate --explain-env=NAME,NAME`), even a name that looks like a secret, because you named it; no other key variable passes, `--api-key` is never given, and `HOME`, `PI_*` and `OMP_*` cannot be named. omp's config root is moved into the
scratch directory (`PI_CONFIG_DIR` as a path from `HOME`; omp joins the two), so its logs and state are not written to your `~/.omp` (checked: `.desk/proof/custom-provider/`); omp still reads `~/.env`, which is yours, and a compiled add-on it
has to unpack goes to the scratch directory when there is no trusted one in `~/.omp/natives`. The probe (one tiny real call to your provider, remembered in `omp-preflight-custom.json`, keyed by the model, omp's version, the flags, the overlay, your `models.yml`'s
size, modification time and a hash of its bytes, and the `HOME` used), the per-run tool check and the "answered through the expected provider" check are the same as for an OAuth run. **omp 19.1.0 reports which tools a request declares
(`requestControls`) only for a model of an `api: anthropic-messages` provider whose `compat` sets `supportsMidConversationToolChanges: true`** (found by running it against local fakes, not against a real gateway): for those the probe above is the whole
check and `meta.toolsOff` says `reported`; for every other custom provider the check is made on the wire instead, as the next paragraph says. A failing call shows omp's own words,
cut, with anything that looks like a token or key (`Bearer …`, a JWT, `sk-…`, a long run of letters and digits, a value after `token=`) replaced by `[redacted]`, and: "Check the credential helper of provider <x> in your omp configuration; if it
needs an environment variable, add its name to explain_env in Settings." It never suggests `omp login` for a custom provider.

**Tools off where omp does not say: the loopback probe.** When the probe above finds omp's events silent about the tools (any custom provider that is not an `anthropic-messages` model with that `compat` flag: another `api` such as `openai-completions`, or none
of the flag), nothing is assumed: omp is run once more, in the same scratch layout, with the same flags, overlay, environment, `HOME` and your `models.yml`, against **a local endpoint that records what omp really sends** (`rundr_explain::generator::loopback`: `127.0.0.1`
on a port the system picks, one thread, standard library only, a hard deadline, closed when the check ends). The scratch agent directory then holds, in place of the link to your `models.yml`, a generated copy of it, mode 0600, that is **your file byte for byte**
with one provider, `rundr-loopback`, added at the end of its `providers` mapping (block YAML or JSON, the two ways rundr reads the file; a `providers` mapping in flow style is not read at all, and `rundr explain models` says `custom providers: could not be told`). The copy lives only in the scratch directory, is removed with it (every way out: success,
failure, cancel, timeout, the owner's kill, the process leaving), and your own file is never opened for writing (tests compare its bytes and modification time before and after). The run differs from the real one in the model selector
(`--model=rundr-loopback/<the real model's name>`), in that copy, and in `NO_PROXY` naming `127.0.0.1` so that a proxy of yours is not asked for a local address; the prompt is the fixed probe prompt, so no repository data is involved. The loopback provider is
declared with **the same `api` as your model** (the model's own `api`, else its provider's) when the endpoint can answer it: `anthropic-messages`, `openai-completions` and `openai-responses`, the shapes omp 19.1.0 was seen to send and accept an answer to
(`POST /v1/messages`, `/v1/chat/completions`, `/v1/responses`, answered as a stream of one text, `ok`). For any other `api` (or one that cannot be read from your file) it is declared `anthropic-messages` and the run says so in its notes; **what that
covers** is omp's own request building with tools off for that API shape, with the flags, overlay and configuration the real run uses; **what it does not cover** is anything a provider's own `compat` or a gateway does to the request after omp built it, and
the shapes of APIs the endpoint does not speak (Bedrock, Google, Azure variants), where only `anthropic-messages` is looked at. The probe **passes only if** no request omp sent carried a tool of any kind (a non-empty `tools`, `functions`, `mcp_servers`, `tool_choice`,
`function_call`, `web_search_options`, `toolConfig` or `tool_config`, or a tool call or result in the messages; `tools: []`, which omp sends with tools off, is none), the answer came through the local provider, and omp's events show no tool call or tool result.
A tool on the wire fails with `tools-not-off` naming the tools **by name only** (never a schema or description). A check that cannot be made (no local port, omp rejects the generated configuration, a request that cannot be read, no request seen, the endpoint's
deadline) fails with `probe-unavailable` and the precise reason; **nothing is sent and the run is refused, never let through unverified**. A passing probe is remembered with the others (`omp-preflight-custom.json`, the entry starting `loopback`); the first run says what it
saw ("omp's request to <model> was checked on a local endpoint before anything was sent: 1 request (<api>) declared no tool."). After the real run its events are still checked: a tool call, a tool result or a declared tool discards the answer; that omp does not report the
tools is, for a provider verified this way, what is expected. `meta.toolsOff` of the walkthrough (and `toolsOff` of the command's result) is `loopback`; for OAuth providers and custom providers that do report, `reported`. Proof with the real omp, local fakes only: `.desk/proof/custom-provider/`.

**Which login omp holds, and where (omp 19.1.0, read from its own program and `--help`; not run on a Mac).** The config root is `~/.omp` (`PI_CONFIG_DIR` renames it), the agent directory `~/.omp/agent` (a profile's
is `~/.omp/profiles/<name>/agent`), and the logins are in `agent.db` there, a SQLite file, on macOS as on Linux: omp reads the macOS Keychain only to decrypt a browser's cookies, never for its own logins. What the isolated run
(which links `agent.db` and nothing else) cannot see is a login omp keeps elsewhere, and the error then says exactly that instead of "not logged in": an **auth broker** (`OMP_AUTH_BROKER_URL`, or `auth.broker.url` in
omp's settings, which `omp config get auth.broker.url` shows) holds the logins at the broker, and **`XDG_DATA_HOME`** pointing at a folder that has an `omp` folder moves `agent.db` to `<XDG_DATA_HOME>/omp`. Neither is
the ordinary case on a Mac. If the login is somewhere else than this, run `rundr explain models` (below) and send its output.

`rundr explain models [--json]` is the support tool: it prints every provider omp lists (`omp models --json`, chat models only) with its **kind** (`oauth`: `omp token <provider> --list` lists an account, only whether one exists is read and its name is never kept or shown;
`custom`: "custom provider from your omp configuration; omp reports its tools" or "…; checked through a local probe" (what the last run with this `models.yml` found, else what its `api` and `compat` suggest; a run asks omp itself; `toolsOff` in the JSON); `not logged in`), its models as
`provider/name` with your own omp default marked, and whether `claude` is on PATH and logged in with a subscription (`claude auth status`; no model is called by any of it; where it prints no login report at exit 0 the text is "claude is not logged in (or is
configured for another provider through settings), so it is not used"). Nothing is kept on disk; the Settings window runs the same
call off the UI thread each time it opens.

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
request (in practice a worktree) is a taller row with a second line: a state dot under its icon and the summary (`!565 in review` on GitLab,
`#12 in review` on GitHub; the word is the first that applies of draft, conflicts, checks failing, changes requested, checks running, approved, in review),
the colour of the dot being `blocked` for failing checks, conflicts or changes requested, `done` for approved, and the plain waiting colour otherwise.
rundr finds the request itself (`requests.rs`, `rundr-explain`'s `forge.rs`): in the background, for each space on this computer whose folder is a
checkout on a branch with a GitHub or GitLab `origin`, `gh pr list --head <branch>` or `glab mr list --source-branch <branch>` (read-only: it never
creates, comments on, approves or merges anything; the branch is always an argument of its own, no prompts, 20 seconds at most). A space is looked at when
it first appears, when its branch or HEAD changes, every 90 seconds while it has an open request and every 5 minutes while it has none (the window active,
or inactive for less than 10 minutes), and at once on the palette's "Refresh merge requests" (`requests.refresh`); at most two looks run at once, a failure
waits twice as long each time (up to 15 minutes), and a missing or logged-out CLI stops that forge until the app restarts or a refresh, with one quiet toast
per forge ("glab is not installed: merge requests are not watched", "Run `gh auth login` to watch pull requests"). Settings has "Watch merge requests"
(`watch_requests`, on by default) to turn it off. Pressing the dot, or "Open request in browser" in the space's menu, opens the request with the opener a link in
a terminal uses, only when its address is `https://` on the origin's own host; the row's tooltip adds the request's title. When a watched request becomes
`blocked` or `done` a toast (and, with Notifications on, a system notification) names the space and the new state, once, never on the first look. The Change
view's header shows the number as a link, and a strip says "This request targets <branch>" when that is not the branch the view compares with. `herdr-mr-watch`
is no longer needed and its terminal tab can be closed; where it still runs, rundr reads the labels `mr-watch.space`, `mr-watch.summary` and `mr-watch.status`
of its terminal (herdr-app's `spaces-mr` mod reads the same) for the spaces its own watcher has nothing for (another machine's, or the watcher off). With more than one machine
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
and the Changes button) is a strip over the panes, right of it:

```
┌───────────────┬────────────────────────────────────────────┐
│ ●●●        ▣  │ ▸ tab  tab  +                   ⑂ Changes  │  one band, 44 points tall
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

### Scenes and golden snapshots

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`,
`rail` (the sidebar folded), `avatars` (nine spaces outside any repository: the six hues, the first again, a Japanese name, an accented one, `ß`, and the home folder's `~`), `names` (how a space is named, from a real sidebar with other names), `trees` (two repositories of one name, a worktree, agents of every state), `sidebar` (herdr-app's sidebar in full: worktrees nested under their main checkout, ahead and behind, a request line, a header per machine, an agent in each group; golden at 1000x900) and `sidebar-local` (the same with every space on this computer, as in herdr-app's own screenshot). `change-review` (a synthetic change of four files: two hunks with signatures and a collapsed run between them, a second file, a lock file and a deleted file), `change-steps` (that with a walkthrough of three steps, one over unchanged lines), `change-steps-seen` (that part way read, and a second space's chip), `change-empty` and `change-loading` show the Change view from literal data, with no git; their sessions live under `$RUNDR_HOME/explain`. They have no goldens yet (those are drawn on a Mac).
`change-plan` (the card of a change with no walkthrough, saying before a run what will be used: "Uses Auto: omp · anthropic/claude-sonnet-5-5") and `change-auth-failed` (the card after a run that could not use its model CLI: the whole
reason as selectable text, "Try again" and "Choose model…"; the failure is fixed data, since a scene calls no CLI). Both are checked through `--tree` in `app/tests/change.rs`; they have no golden yet (goldens are drawn on a Mac). The Settings window
is a window of its own that `--scene` cannot draw, so its "Walkthrough model" section is held by in-process layout tests in `app/src/settings_window.rs` (every row ends inside its window at 520, 560 and 900 points, for every pick and state).
`change-options` (`change-review` with the Diff options menu open), `change-spaces` and `change-spaces-hidden` (a second synthetic change of three files, with whitespace-only changes and a 300-character line, with them shown and hidden), `change-wrap` (the same with lines wrapped) and `change-ticks` (the same with two files ticked and folded and one that was pushed to since: the "Changed" badge) are drawn from fixed data as the others are; `change-options` and `change-ticks` have goldens (drawn on a Mac). `change-split` (a third synthetic change, made for the split layout: a changed pair, a run of three removed lines against two added, a pure addition, a pure removal, a reindented block, two long lines and an added file; the layout is `split`, and the scene needs a window wide enough for two halves beside the file tree, so its golden test is at 1600x1000) is checked through `--tree` in `app/tests/change.rs`; its goldens are drawn on a Mac, like the others'.
`change-spaces-steps` (the whitespace fixture with the changes hidden and a walkthrough of four steps whose first lines are whitespace-only: a removed half of a pair, an added half, a hunk that is one bar and a file that is one) shows where the rail, "Open in Review", a note, the tree and search land under "Hide whitespace changes"; it has no golden.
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
