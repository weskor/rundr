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
scripts/test.sh fast          # the tests a change is checked with (no spawned window, no waits): well under a minute on a warm tree; `full` adds the slow ones, `gate` is what must pass before a push
scripts/look.sh --changed     # render what a change touched, dark and light, and look at it (below)
scripts/lint.sh               # clippy over every target of every crate, warnings are errors (extra arguments go to cargo: -j 6)
```

Dependencies are optimised in the dev and test profile (`[profile.dev.package."*"] opt-level = 2`, line-table debug info): a clean build takes minutes longer, every build after it is faster, and the in-process window tests run several times faster. Your own crates stay unoptimised.

### Checking a change

rundr is checked the way OpenCode (Rune) is: by running the app headless and looking at it, and by guardrails; it has no tests of how the window looks. Change something, then:

```sh
scripts/look.sh --changed          # the areas of `git diff --name-only`, rendered dark and light at 1280x800
scripts/look.sh settings           # one area: shell, changes, walkthrough, diagrams, files, settings, automations, dialogs, tools, terminal (scripts/look.sh --areas)
scripts/look.sh --all --size 1000x640 --theme light
```

Each prints the folder it made under `/var/tmp` (`index.md` lists the images); open the pictures, as the person who will use it would. An area is a table next to the scene registry (`app/src/scenes/areas.rs`):
its scenes, its stories and the paths that select it. `rundr --story NAME` draws one component alone; `--scene NAME --script events.json --tree out.json` drives keys and reads the element tree.
A scene or story that panics or draws an empty frame is caught by the one smoke test (`scripts/test.sh full`); how it looks, or that a key does what it did, is yours to look at.

What is tested is harm, loss and silent wrong answers: what the model may see and do, what is sent and posted, what is written and where, what a script may do, what is typed into a terminal, whether a
store survives a bad file; the state machines (every state against every event); the guardrails and their own tests; and pure logic with a rule. See `docs/architecture.md`, "Testing": a test of a position, a
size, a colour or a label is not added back; contrast is held by the `contrast` guardrail over the theme tokens.

The terminal core, `ghostty-sys`, is a git dependency on [herdr-app](https://github.com/herdrdev/herdr-app), pinned by `rev` in `Cargo.toml`
(`Cargo.lock` records it; bump it with `cargo update -p ghostty-sys`). Cargo checks out herdr-app's `vendor/ghostty` submodule with it, so the first
build fetches a few hundred MB into `~/.cargo/git`. Plain `cargo build -p rundr` works with nothing set up by hand: `.cargo/config.toml` points `ZIG` at
`scripts/zig`, which runs Zig 0.16 through `mise` (version from `mise.toml`; `mise install` fetches it) if `mise` is on `PATH`, else the `zig` on `PATH`.
To use another binary, set `RUNDR_ZIG` (used by the wrapper) or `ZIG` (replaces the wrapper) in your shell, or `ZIG` in your own `~/.cargo/config.toml`.

The UI framework, [rune](https://github.com/anomalyco/rune), is pinned by `rev` in `Cargo.toml` as well (`rune`, `rune-kit`, and `rune-theme-opencode`, `rune-notify` in the crates' own manifests: one revision for all), with
the `[patch.crates-io]` block that revision's own workspace carries (its vendored `wgpu-hal`, `winit`, `naga` and the rest: a dependency's patches do not reach the workspace that depends on it, so a bump
of `rune` bumps those `rev`s too). `rune`'s features are listed in the workspace `Cargo.toml`: they include `tooling`, so a release build keeps `--list-scenes`, `--scene`, `--snap`, `--tree` and
`--script` (debug builds always have them), and leave out `hunspell` and `wayland-csd-title`, which rune enables by default.

OpenCode (Rune)'s `opencode-ui` and `opencode-code-view` (MIT) draw the optional next Changes view; they are vendored in `vendor/opencode/` at one revision (`vendor/opencode/REV`) with rundr's patches, with a
two-file cut of `opencode-kit`, and `opencode-i18n` and `opencode-search` are git dependencies at the same revision. They are vendored, not pinned, because the crates' own workspace turns on `serde_json/preserve_order`,
which would reorder the keys of every JSON object rundr writes (the forge transcripts in `crates/rundr-explain/tests/forge_post.rs` caught it).

To build against a local herdr-app checkout, add this to your own untracked `~/.cargo/config.toml` (or pass it once with `cargo --config`), never to the repo:

```toml
[patch."https://github.com/herdrdev/herdr-app"]
ghostty-sys = { path = "/path/to/herdr-app/crates/ghostty-sys" }
```

Cargo rewrites the `ghostty-sys` source line in `Cargo.lock` while the patch is active; don't commit that.

`hc` (herdr-core) must be installed; rundr starts it if needed and shows an error view when it
is missing or too old. Settings, keys and window state live in `$RUNDR_HOME` (default
`~/.config/rundr`): `settings.json` (also edited by the Settings page, ⌘,; reloaded live),
`keys.json` (herdr's `keys.json` format, merged over the defaults), `ui.json`, `view.json`,
`agents.json` and `space-colors.json`. An older `settings.json` may still have keys rundr no longer reads (such as `lead`): they are
ignored and not written back.

**The Settings page** (`app/src/settings_page/`; ⌘, or Ctrl+, or "Settings" in the sidebar's footer, `app.settings` with an optional section) is a page of the main
window, as in OpenCode: it replaces the panes under the tab strip (the sidebar folds to its rail), a rail of sections at the left (Appearance, Terminal,
Changes, Requests, Walkthrough, Notifications, Shortcuts, Machines) with a search that finds rows across all of them, each section a column of titled cards
of rows (the words at the left, the control at the right). Escape (the search first), **Back to app**, or any tab, space or pane command returns. Every row
edits `settings.json` at once and every field of it has a row (a test holds that); there is no separate Settings page. **Appearance** has the 47 colour
themes as cards (searchable, with System/Light/Dark), the accent (the theme's own, or one of eight, which tints links, focus rings, selection and the primary
button), zoom, the code font, the terminal font and size, coloured file icons and the Changes view (classic or next). **Shortcuts** lists every command with
its keys, records a key when you press a row's key and then the new one (Escape cancels, Backspace takes a key off; a Changes-view sequence such as `space f`
or `] l` is recorded key by key), says which command has a key you press and offers to reassign it, resets one command or all of them, and refuses a key that
would give the Changes view two meanings for one key, saying so. It writes `keys.json` in the format rundr loads (an action named `none` takes a key away,
and a `change` key of several words, `"space f"`, is a sequence); "Reset all" sets the old file aside as `keys.old-<time>.json`. **Notifications** has a
switch for notifications and one for sound for each kind of alert (an agent needs you, an agent finished, a request's checks failed or passed, a comment, a
review, conflicts, merged or closed) and a **Test** button for each that sends that notification (and plays its sound) through the path a real one takes;
`RUNDR_NO_NOTIFY=1` and `RUNDR_NO_SOUND=1` still silence everything, a test included. A scene appends a line to the file `RUNDR_NOTIFY_LOG` names for each
notification it would have sent.

**The command palette** (Ctrl+Shift+P, ⌘⇧P) is OpenCode's list: a search row, group headers (Recent, Commands, Spaces, Tabs, Agents), 32 pt rows with the
keys as caps at the end, and the commands last run first (`recent` in `ui.json`) before anything is typed. It ranks with `opencode-search`'s `fuzzysort`
(fuzzysort 3.0.2, the matcher OpenCode's own lists use), so a query finds and orders what OpenCode's does. The keys help, machines, add machine, walkthrough
instructions and send review dialogs use OpenCode's dialog and sheet presets, in both Changes views.

**Narration.** `speak_narration` (`true` by default; the Settings page's "Speak narration", the mute button in the walkthrough player, and `m` there) reads a
walkthrough's narration aloud with the system's speech engine (macOS: `AVSpeechSynthesizer`; elsewhere the setting does nothing). `narration_voice` is the
identifier of the voice that speaks it (`com.apple.voice.compact.en-US.Samantha`; the Settings page's "Narration voice" lists the voices installed on the Mac); empty, or
a voice that is not installed, is the system's default voice for the narration's language (walkthroughs are written in English: the system's own English, else `en-US`).

**Terminal text.** `font` (a family, or a comma-separated list; empty: the system's monospace, Menlo on a Mac) and `font_size` (points,
13 by default) choose the face. `terminal_smoothing` (`"auto"`, `"on"`, `"off"`; also a row in the Settings page) is macOS font smoothing's
stem thickening, which rune applies to its own text and herdr-app gets from CoreGraphics: each glyph's outline grows by a radius that rises with the
ink's brightness and the size, so light text on a dark ground is as firm as the chrome beside it (a 13 pt stem at scale 1 gains about 0.3 px for graphite's
text and 0.14 px for paper's). `auto` does what rune does to its own text on the platform (thicken on macOS; on Windows and Linux rune draws Chromium's weight, with no thickening, so `auto` is plain there), `on` and `off`
force it, `off` being the plain outlines rundr drew before. Emoji and box-drawing characters are never thickened. To see herdr-app's text
beside rundr's, give both the same face and size: herdr-app's `settings.json` (`~/.config/herdr-app/`) has `"font": "JetBrains Mono", "font_size": 14` by default and
ships the font; for rundr, install JetBrains Mono and put the same two lines in rundr's `settings.json`.

**The room round a terminal's text.** `terminal_padding` (`[12, 8]` points, across and down: OpenCode's 14 and 12 cost a column and half a row more) is the inset between a pane card's edge and its grid; a `settings.json` written before it was 12 and 8 keeps its own number (Settings › Terminal › Reset puts the new one back). `terminal_line_height` (`"comfortable"`, `"compact"`, `"tight"`; a row in Settings › Terminal › Line height) is how tall a row is as a multiple of the font's ascent plus descent: 1.15 (what rundr has always drawn), 1.05 and 1.0 (OpenCode's cell). Every pane has a 24 pt header; changing any of these re-fits each terminal once and its program is told the new size once.

## The Changes view

What a worktree space has done, read in the window: `merge-base(target, HEAD)..HEAD` of its folder, committed work only, where the target is the branch it will merge
into: the repository's default branch (`origin/HEAD`, else `origin/main`, `origin/master`, `main`, `master`), or the branch's own upstream when that is another
branch (`--track origin/develop`). A pushed branch is not compared with its own remote copy, so it keeps its commits and diff. The header says which: "3 commits · vs
origin/main". The sidebar's ahead number is the tracking branch's and is a different number. Open it with the palette ("Open changes"), the space's right-click menu,
or `change.open` (Ctrl+Shift+D; ⌘⇧R on a Mac, where ⌘⇧D splits down), or the **Open changes** icon button at the right end of the tab strip (a 28 pt icon with a tooltip, always there; it is on, with the active tab's fill, while the view is in front, and pressing it shows the view). While a space's view is open it is a **tab** of that space's tab strip, "Changes" (or the request's number, `!565`, where the space has a request), always the last one, with the tab's own look and close button.
It is rundr's own: it is kept in `ui.json` (and so is there, in front or behind, after a restart) and is never part of the layout the core syncs, so no other client sees it. It cannot be dragged, and real tabs cannot be dropped after it. While its tab is the selected one it takes over the space's pane area and no real tab looks selected.
Pressing the tab, `tab.next` / `tab.prev` (which walk the real tabs and then it) or `tab.select:N` (it is the position after the last tab) shows the view; pressing a real tab shows that tab and leaves the Changes tab in the strip. The Open changes button opens it, selected, and stays where it is, on while the view is in front: it and the tab (or `cmd-1`…`cmd-9`) are the way back and forth.
The tab's close button, a middle press, `q` in the view (after it has taken off whatever is over the diff) and the key for `tab.close` (Ctrl+Shift+W; ⌘W on a Mac) close the view and bring back the real tab that was shown before it; Escape never closes it. While it is in front, commands that act on "the shown tab" or "the focused pane" (rename, put away, split, close or zoom a pane, `pane.go`, `pane.swap`, …) are refused rather than acting on a terminal hidden behind the view.
Whether it is open, its mode and its cursor are in `ui.json`, per space, and are never part of the layout the core syncs. It reads this computer's
repositories only; a space on another machine says so.

Review is a unified diff with syntax colours; a hunk's header is the signature git found above it (`path:line` when it found none), and unchanged
lines between hunks are a bar that reads "N unchanged lines" and their line numbers. Lock files, deleted files and binary files start collapsed. Keys
(single keys are in the `change` section of `keys.json`; sequences are in `keys.json` too (the keys help lists them, the Settings page records them)): `j` `k` rows, `gg` `G` ends, `Ctrl-d`
`Ctrl-u` half a page, `]c` `[c` hunks, `]` `[` files, `/` search then `n` `N` (smart case; Enter keeps it, Escape puts the cursor back), `Enter` or
`z o` on a bar or a hunk's header opens lines (the file's two texts are read from git then), `z k` and `z j` on a bar open 20 more unchanged lines up or
down (the bar's chevrons do the same), `z a` collapses a file, `m` marks the hunk under the cursor viewed and `M` every hunk of its file, `1`
Walkthrough, `2` Review, `3` Overview, `p` and `space p`, `space m`, `space s`, `space u` in the walkthrough (see "Keys: one grammar" in window-features.md; `?` lists every key of the mode), `q` closes the tab (Escape takes off what is over the diff, a selection or an open input, and never closes it). Tab is never bound.

What has been seen and what has been viewed are kept, and they are two measures (window-features.md, "What progress means"). A changed line is **seen** once it has stayed in view for 600 ms (`RUNDR_EXPLAIN_DWELL_LINE_MS` sets another dwell, in
milliseconds, for a scene or a test only: a normal launch ignores it) while the window is active, the view is in front in Review with nothing over it, and the person has **moved in the diff** since Review was entered
(`j`, `k`, `ctrl-d`, `ctrl-u`, `gg`, `G`, `]c`, `[c`, `]`, `[`, or a wheel or trackpad scroll; a mode key, a hop between sources, a press on a header or a link and opening a dialog are not movement, so passing through Review marks nothing). Seen lines carry a thin mark in the gutter and nothing more: a
file is **viewed** only when you say so, with its box, `M` (the file) or `m` (a hunk), or when every hunk of it is marked. A hunk header shows a check once it is viewed (the lines seen are its tooltip), a file row its box, the sub-bar `N of M files viewed` (the lines and hunks are its tooltip), and a space's sidebar row a progress ring of the files viewed that opens its view. Lock files, deleted
files and binary files are not counted, nor is a file whose type changed (a file that became a symlink, or the reverse: git prints it as two sections, which can never be read as one). Coverage is saved in the change's session folder, `$RUNDR_HOME/explain/sessions/<repo>/<base>..<head>/`
(`coverage.json`, written atomically a moment after the last change, and when the view closes, the space is switched or the app quits). When the
session has a `walkthrough.json`, Review lists its steps in a rail on the left, each checked once the step is **done** (you arrived at it by hand and stayed for the step dwell, or you marked its hunk; scrolling past does not do it, and a step over unchanged lines
is a dash, done only when its hunk is marked), and names the step that owns the hunk under the cursor above the diff; `space s` moves the keys between
the rail and the diff, `Enter` on a step puts the cursor on its first line.

Review has a **file tree** on the right of the diff, in the manner of Pierre's `@pierre/trees` beside `@pierre/diffs`: the files of the change as one outline (a
chain of folders that hold nothing else is one row, `crates/rundr-explain/src`; folders before files, names sorted without regard to case), each with its git
status as a quiet letter (`A` `M` `D` `R`, and `T` for a type change), its `+N −M`, a check once every countable hunk of it is read (else the thin bar the diff's
file rows have) and a note count; a folder shows how many changed files are beneath it, and lock, deleted, binary and type-changed files are dimmed, since they
are outside the totals. The highlighted row follows the diff: the file under the cursor, or the one pinned in the sticky header while the wheel scrolls,
with its folders open and in view. A press on a file, or `Enter` on it, puts the diff's cursor on that file's header (expanding it) at the top of the view; it is
a jump like any other, so the tree never marks anything as read. The scope switch at the head of the panel lists **Changed** files (the default) or **All**
of them at the head of the change (the list `space f` reads, loaded once off the UI thread: a file the change does not touch opens as the whole-file buffer);
the field under it filters by path (every word in it, case aside; folders of the matches stay), Escape clears it. `space t` shows or hides the tree (the
button in the header does too, and it is in the palette as "Toggle file tree"; the choice is kept per space in `ui.json`), `space o` moves the keys into it and
back: there `j` `k` move, `h` `l` close and open a folder (or go to its parent), `Enter` selects, `/` focuses the filter and Escape gives the keys back (the
arrows, Home, End and the page keys are the kit's; typing to find a row and Space are not used, since letters are the diff's keys and Space is the leader).
Drag its hairline to resize it (200 to 420 points, 280 by default, saved in `ui.json` as `tree_width`). It hides itself where the Changes view is narrower
than 900 points, comes back when there is room, is never drawn where it would leave the diff less than 480 points (it gives up width first), and Walkthrough mode
does not show it; `space t` opens it by hand in a narrow view as long as the diff keeps its 480.

**Diff options** are a button in Review's header (the sliders icon, tooltip "Diff options") that opens the kit's menu: *Hide whitespace changes*, *Hide test files* (below), *Wrap lines*, the Diff style
(Fill, Bars, Classic: the setting the Settings page has, mirrored) and the layout (Unified, Split; below). Each has a key (`space w`, `space h`, `space l`, `space y`, which steps the style, and `space v`; listed in the keys help) and a
palette command (`change.option` with `whitespace`, `tests`, `wrap`, `style` or `layout`; "Toggle hide whitespace changes", "Toggle hide test files", "Toggle wrap lines", "Next diff style", "Toggle split view"), and is kept in `settings.json`
(`change_hide_whitespace`, `change_hide_tests` and `change_wrap`, all off by default, `change_style` and `change_layout`) for every Changes view. **Hiding whitespace changes** is a display filter over the same diff, so hunk
ids, notes and what `coverage.json` holds do not change: in a run of removed lines followed by added ones, a removed and an added line that are equal once every
whitespace character is taken out (indentation, trailing spaces, tabs against spaces, a CRLF against an LF) are a pair, taken greedily in order, and a blank line
added or removed with no partner is whitespace only too; a moved line is not a pair. A pair is drawn as one row, the new text with no tint and no change bar and a faint
dot in the icon column ("whitespace only"); a hunk whose every change is whitespace only is collapsed to one bar, "whitespace only · N lines", that opens like the bar of unchanged lines. A file's
`+N −M` stay the real figures (its tooltip says "(whitespace hidden)"). While the option is on those lines are in no total (the header reads "… lines seen · K whitespace-only not
counted"), dwell never marks them seen and nothing is written for them, so turning it off puts them back unseen. **Wrapping lines** wraps a long line inside the text column, so
nothing scrolls sideways (with it off, the wheel and the trackpad scroll the unified diff left and right, and `z l` and `z h` move it eight columns); a wrapped line is still one row for the cursor, the selection,
a note, a search match and the coverage, with its number and marks on its first visual line, the tint and the bar all the way down, and the width follows the diff column
(the file tree open or closed, the window's size). The rows differ in height, which rune's virtual list measures; a 16 000-line diff still builds only what is on screen, and the
four-row scroll margin shortens before the cursor's own row would leave the view.

**Split layout.** Review draws a changed line either unified (the default: a removed line above the added one, one gutter of two numbers) or **split**, as t3code and Pierre's diffs offer: the old text on the left and the
new on the right, each half with its own bar, line-number gutter and text column, a 1 pt divider between them. A removed line shares a row with the added line it was replaced by (the pairing is the kit's, the one that marks
the words that changed inside both lines, which are marked on both halves in all three Diff styles), a pure removal has an empty right half and a pure addition an empty left one (the kit's `layer_01`, the surface colour of
a card), and an unchanged line is the same text on both halves. A file's header, a hunk's signature, the bar of unchanged lines (and its expand buttons), a note's card, the composer and the pinned file header span both sides,
with their text where the old half's text starts, so every kind of row is on the one grid (`app/src/change/layout.rs`); a file with one side only (added, or deleted) is drawn unified, in one column across the width. It is a
presentation of the same rows and not a second model: hunk ids, line indices, coverage (a row that has been in view for the dwell marks both of its lines seen; the figures are the unified layout's), notes, the selection and
the search are the same. `j` and `k` move by row, so a pair is one stop; a press on a half's number selects that half's line (Shift extends, `V` then `j` and `k` stretch by a row, and a note is written on the old line when the
selection was made on the old half and on the new line otherwise); a note's row and the composer sit under the pair's row; a search match is on either half, and the footer says which ("match on the old side"); hiding
whitespace changes makes a whitespace-only pair one untinted row, old text left and new text right; wrapped lines wrap in each half's own column and the row is as tall as the taller half. With lines not wrapped each half clips
its text and `z l` and `z h` shift both halves by eight columns together (the gutters stay); the wheel does not move a split view sideways, and long lines are cut at the half's edge until then.

The choice is `change_layout` in `settings.json` (`"unified"`, the default, or `"split"`), set by the Diff options menu (a *Layout* group with Unified and Split), `space v` and the palette ("Toggle split view",
`change.option` with `layout`). Split needs a diff column of two halves of 420 points (the Changes view's card less the steps rail and the file tree): where there is less, the view is drawn unified, the menu says
"Split needs a wider view" under Split, and the choice is kept, so split comes back when the tree is closed or the window widened (a column that has not been laid out yet counts as wide). **Width policy** (`tree::layout`, the one function that decides; the split layout reads its answer): while the steps' rail is there and the window is under 1440 pt, the tree stays away until you show it (`space t`, or the tree button); at 1440 pt and more both stand beside the code. The code keeps at least 720 pt: where the rail and the tree do not both fit, the rail folds into the "Step n of m" dropdown and the tree stays, since the tree is what was asked for.

**File ticks.** A file's header has a checkbox (the kit's) before its `+N −M`, for files that count (not lock, deleted, binary or type-changed files). A file is *viewed* when you tick it or when every hunk of it
that counts is marked; ticking it (the box, or `M`, or `m` on its header) marks every hunk and **collapses** it to its header, dimmed, with the box checked, and the cursor goes on to the next file's header; unticking it takes the marks off (the lines you saw stay seen) and
expands it. A file whose lines were all seen by scrolling is **not** viewed and is not collapsed (no jump while reading); `M` or the box views and collapses it. `Enter` or `z a` on a collapsed file opens it without unticking, and `]` `[` stop on it
as on any file. The sub-bar says `3 of 12 files viewed`, and the tree's rows show the same check. A session saved before this rule, whose file was ticked by scrolling alone, loads with those files not viewed and a toast says so once ("Files now count as viewed only when you tick them"). **Updated since you viewed it:** `coverage.json` has an optional `files` map (`path → { viewed, digest }`, the
digest being 12 hex of the sha1 of the file's hunk ids in order; old files and old readers do without it). When a refresh loads the newer range, each file that was viewed keeps its tick, and
stays collapsed, if its hunks are the same, and otherwise comes up open with an "Updated" badge ("Pushed to since you viewed it"; the tree shows its letter `U`), its box empty, the hunks whose id is unchanged
keeping what was marked and the new ones not; the sub-bar reads `2 of 3 files viewed · 1 updated`. Marking the rest of the file, or ticking it, clears the badge; a file that is new in the range has none. The
carry is a refresh's, as coverage and notes are: a view opened afresh on a newer range of the branch starts from its own, empty, session.

**Richer steps.** A step is no longer one quoted run of one hunk. It has 1 to 4 `excerpts` (`{ hunkId, hunkRef, path, lineStart, lineEnd, excerpt, caption, notes }`) from any files and hunks, two of which never share a line of one hunk; the generator asks the model for one to three, with a `caption` of at most 120 characters that says why this excerpt is shown, and 0 to 4 `notes` per excerpt (`{ line, title, body }`: `line` counts from 0 inside the excerpt, `title` at most 60 characters, `body` at most 280), which the player letters A, B, C… in order across the step (the letters are not stored). A `look` may state a `kind`: `tradeoff` ("A tradeoff to weigh"), `contract` ("A contract to check"), `product` ("A product call"), `risk` ("A risk to judge", what a look with no kind is) or `accessibility` ("An accessibility call"); the strip says it next to the badge when the walkthrough states one. `also` (0 to 8 `{ path, note }`) lists files the step is about but does not quote and counts as placing them for the every-file rule (a file in `also` and in a `rest` group is allowed; `rest` wins for grouping), and `questions` (0 to 3 texts of at most 160 characters) are what the reviewer should be able to answer after the step. Each excerpt is checked against the diff exactly as the single one was (its lines contiguous in the hunk the model named, markers and text exact, never blank-only); every new rule has its own reason in the retry prompt (a note line outside its excerpt, overlapping excerpts, too many, an unknown kind, an `also` path that is not in the diff, a question that is too long, …); steps stay 3 to 6 and a failed second try still ends in the summary. Everything is optional and the first excerpt is always mirrored by the step's own `hunkId … excerpt` fields, so a file written before this loads and is written back byte for byte, and one excerpt with no caption and no notes is stored the old way. A step counts as read when every changed line of every excerpt is seen or its hunk is marked (one excerpt read out of two is not enough); the Summary and `notes.md` list every excerpt's `path:lines` and the lettered notes under a look step; `w` and the rail find the step through any of its excerpts. The player stacks the excerpts in its code panel, each under its own header with its caption, a note's letter in the icon column of its line and the notes listed under the excerpt; "Open in Review" goes to the first excerpt, and the rail names the files (`parse.rs +1`). The player does not draw `also` or the questions yet; they are in the file.

**Look closely, and the rest.** A walkthrough can say which steps need a person and which files do not. A step may carry `look: { "reason": "…" }` (10 to 200 characters; at most half of the steps, rounded up): a behaviour change, a trade-off, a risk, a contract others rely on. It shows as a small **Look closely** badge (the kit's warning tokens and an eye drawn in `icons.rs`) on its row in the rail, whose tooltip is the reason, and as the badge plus the reason (cut to fit, whole in the tooltip) next to the title in the "Step n of m" strip of Review and of the player; the player's scrubber has a dot over each such step. The walkthrough's `rest` (0 to 6 groups of `{ "title", "note", "files" }`: renames, moves, generated files, snapshots, lockfiles, bulk find-and-replace, fixture churn) is listed under the steps in the rail as **The rest**: a row per group with its title and file count (the note is its tooltip, and shows again on the closing card), and a group opens (press, `Enter`, `l`; `h` closes) to its files with the marks the file tree uses (status letter, `+N −M`, tick); a press, or `Enter` on a file with the rail holding the keys (`space s`), goes to that file's header in Review. A group is checked once every file of it that counts toward coverage is ticked; a group of lock files and deleted files has nothing to read and no check. In the player, "next" after the last step lands on a closing card, **The rest**, that lists the groups with their notes and files (no narration, no diagram; a press on a file opens it in Review, as does Enter or "Open in Review"; previous goes back to the last step; auto-play stops at the last step as it did). `] l` and `[ l` in Review jump to the next and previous look-closely step's first line, in the diff's order. A look step counts as **done** when its hunk is marked, or its lines were seen through a manual arrival at the step that stayed for the dwell (`via.walkthrough`) and not only by scrolling past in Review or by auto-play; the summary (`space e`) has a "Look closely" section that lists those steps, the ones not done yet first, with `2 of 3 look-closely steps done`, and `notes.md` opens with the same list under the header (`- [x] **Step title** (`path:lines`, read): reason`). Both fields are optional and left out of the file when empty, so a `walkthrough.json` written before them loads and saves as it was. The generator asks the model for both and completes the coverage itself: every changed file of the diff is in a step or in exactly one `rest` group; files the model left out are appended, in diff order, as a final group **Not covered by the steps** ("The walkthrough did not place these files."), and the lockfiles, binary, deleted and too large files it was never shown as **Not shown to the model**. A file it names that is not in the diff, a file in two groups, a group with no files, a bad `look` or more than half the steps marked are failed checks (the retry's reasons).
Walkthrough mode plays the walkthrough as a lesson (its keys are in the keys help). The column is laid out code first: the step strip (with the previous and next step arrows, where Read has them too), the diagram, the narration as a caption band (exactly the lines it takes, one to four, never a cut line; the word being spoken has a soft accent fill and no word changes width, so the lines never move), the transport bar (play or pause, the scrubber and the speed) and, under it, the step's code, which has all the height the diagram (only as tall as its drawing needs, at most two fifths of the column) and the caption leave; the code's header row is the press that opens the step in Review (it says "Open in Review"; `Enter` does the same). An excerpt shorter than that panel makes the panel only as tall as its rows, the spare goes to the diagram (drawn up to 1.6 times its size), then to the caption, and what is left above and below evenly. The boundary between the transport bar and the code is a handle you can drag (it always follows the pointer; the diagram then scrolls if it no longer fits); a double press on it, or `\`, gives the code back to auto, and `=` and `-` make it three rows taller or shorter. A dragged size is kept in `ui.json` as `walk_code` (a share of the column; absent means auto; the `0.35` the first versions wrote for everyone is read as auto). On macOS it is **spoken**: the narration is read aloud by the system voice (`speak_narration` and `narration_voice` in `settings.json`, see above) and the lit word follows the voice, not a timer, so the two cannot drift. Play and pause pause and resume the voice; next, previous, a press in the rail and replay stop it and speak the new step from its start; the speed button (1x, 1.25x, 1.5x, 2x) sets the voice's rate, and changing it mid-step goes on from the word being said; the speaker button next to the speed (and `m`, which is "mark hunk" in Review) mutes and unmutes. Muted, with no speech engine, with `RUNDR_NO_SOUND=1`, or if the voice does not start within 5 seconds (a toast says so; a voice that starts but names no word for 2 seconds hands the highlight back to the schedule for that step), the narration plays in silence at its schedule's pace, as it always did. Speech stops when the view closes or loses the player, the tab or space changes, and when rundr quits. With no walkthrough, or only a summary, it has a **Generate
walkthrough** button (also the palette's "Generate walkthrough", and an icon button, the spark, in Walkthrough mode's sub-bar once one exists, as "Regenerate walkthrough"; no key does it): it runs the generator of
`rundr explain generate` in the window, with your subscription login (Claude's, or omp's) and no API key, shows its phases with a **Cancel** button, and replaces an existing
walkthrough only after the "Regenerate walkthrough?" dialog and only if the new one passes its checks; a failure of the model CLI is a toast and leaves the file
as it was. The view keeps the range it loaded; when the worktree has newer commits it says "Newer commits available" and **Refresh** takes them, carrying
coverage and notes over for the hunks that did not change (notes whose hunk is gone are kept and listed as unanchored). A linked worktree that has commits its target lacks
and no session yet shows a quiet empty progress ring in its sidebar row (the chip is a ring, with its numbers in the tooltip); pressing it, or "Open changes" in the row's menu, opens that space's view.

**A walkthrough that outlives its range** (`rundr_explain::lineage`; `change/stale.rs` is what it looks like). A session belongs to one range, so after a push or a new commit the new range has no
`walkthrough.json`. When the view loads (or refreshes) a range whose session has none, it looks for the most recent walkthrough of the same branch lineage (a session of the same
repository whose head is an ancestor of the new head, or, after a rebase, whose `session.json` records the same branch name (`branch`, an optional field written from now on); never a `summary`,
never another repository's) and writes a **re-fitted copy** into the new session with the store's atomic no-replace publish (a file that is there is never touched or read; the original stays in its
own session byte for byte). Each excerpt is looked for in the new diff, in the hunks of its own file (the new name where the diff reports a rename), as a contiguous run with the same markers
and text: found, it takes the hunk and line numbers it has now (`hunkId`, `hunkRef`, `lineStart`, `lineEnd`; its notes follow it); not found, it is marked `stale: true` and keeps its old text. `also` and
`rest` entries whose file left the diff are dropped, the files the diff has that the walkthrough never placed go to a generated rest group "New since the walkthrough", and `meta.staleFrom`
(`base`, `head`, `generatedAt`: the first writing) says where it came from. A walkthrough with `staleFrom` or a stale excerpt is **stale**, and the window says so: a chip in the sub-bar's right side in Review and
Walkthrough mode, in the caveat style ("Walkthrough out of date"), whose popover says "Written for 5a9c1e0 · 14 of 17 excerpts still match · 3 new files" and has **Regenerate walkthrough** (the ordinary generate path: with a file there the "Regenerate walkthrough?"
dialog asks first and only its Danger button, "Regenerate", forces; no key starts it). A stale excerpt is drawn collapsed as one row, "This excerpt no longer matches the change", with a disclosure that shows the old text dimmed; it is
not a place in the diff (not jumpable, nothing seen, its notes have no letters). A step with no live excerpt is *outdated*: struck through in the rail with "outdated", skipped by next, previous and auto-play unless it
is picked directly, never "covered", and not counted in "x of y steps done" (coverage rules use only live excerpts). `rundr explain generate` for a range whose only walkthrough is a carried stale one exits 3 without
`--force` and says it is a carried, stale walkthrough; with `--force` the ordinary rules apply. The summary and `notes.md` say "Walkthrough written for 5a9c1e0; 3 excerpts outdated".

**The Read layout** (`walk_layout: "read"`, the default; `change/read.rs` is what it does, `change/readview.rs` what it looks like). Walkthrough mode shows one step per page in a column that scrolls
vertically, beside the step rail. A strip across the top says "Step n of m" and has the previous and next step arrows right after it (their keys, `h` and `l`, are in their tooltips; Play has the same two in the same place), the Read | Play control and, on a Mac, a speaker
button. Then the step's title in the kit's largest content heading and its narration as plain prose in full ink at about 72 characters a line; a callout in the warning tone with an eye, the look's
kind ("A tradeoff to weigh", "A contract to check"…) and its reason; a collapsed "Map · 6 nodes" row (`d`; remembered) that opens the diagram at the step's state with every edge of the step drawn
whole; then each excerpt as a bordered block: its header (file icon, path, the hunk's signature, `+N −M`, as a file row has them; pressing it opens the excerpt in Review), its caption in muted
words, the code on Review's column grid with the Diff style and the wrap setting in force, and its lettered notes (A, B, C…: one sequence for the step; the letter is in column A of the noted
line). Where the Change card is at least 1100 pt wide the notes stand in a 300 pt column to the right of their excerpt, else they are listed under it; the pointer on a note lights its line and the
pointer on a line (or the cursor on it) lights its note. "Also in this step" lists the step's `also` files (icon, path, the note right-aligned in muted words, `+N −M`): a press, or `Enter` on the
row, expands that file's diff in place with Review's own rows (read-only, the first 400 rows, then "Open in Review"); `o` opens it in Review. "Questions to consider" shows each question as a quiet
bordered chip: a press asks it, and "Ask about this step" asks nothing. Asking types `[rundr] step 3 "<title>" (<path>:<lines>): <question>` into the space's agent terminal where the space has one (you pick
where it has several), by the same rule as asking about a selection (below): it is your own press, so it needs no automation, it is not held to
the automations' one message a minute, and it never presses Enter; where the space has no agent it copies the same text and a toast says "No agent in this space · question copied".
Nothing here makes a walkthrough. The footer is at most the prose's width and has one primary button, under the text's right edge: "Next: <the next step's title>" (as many lines as the title needs), on the last
step "Next: the rest" (a page listing the groups in the same list style) where the walkthrough has a rest, and on the last page "Finish walkthrough", which opens Review with the summary over it;
Previous is a quiet button on the left. Keys: `l` `Right` next page, `h` `Left` previous, `j` `k` `ctrl-d` `ctrl-u` `gg` `G` scroll the page, `]c` `[c` move between the blocks (the excerpts,
the also-files, the questions), the up and down arrows move inside a list (the lines of an excerpt, the rows of a list), `Enter` acts on what has the cursor (an excerpt opens in Review, an
also-file expands or opens, a question is asked), `c` on a focused line writes a note on it (the composer opens under the line, the note is Review's too), `space m` the map, `space p` the layout, `p` speaks the
step or pauses it where the system speaks (elsewhere it does nothing and the footer says so; Read never advances by itself, and the words light up only while it speaks), `space u` mutes, `1` `2` `3` the modes: `space` is the leader in every mode and never plays. Coverage keeps the player's
honesty: a page is done only for a manual arrival (`l`, a press in the rail, the footer's buttons, `w` from Review), and an excerpt's changed lines are marked seen (`via.walkthrough`) once that
excerpt has been in the viewport for the step dwell with the window active (at least half of it, or half the viewport where it is taller); scrolling past faster marks nothing, and the rail's check
appears when every excerpt of the step is covered; a done step ticks no file, and the sub-bar says "2 of 6 steps done" (and "1 look-closely step left"). The rows of an also-file expanded in place are read by the ordinary Review dwell.

**The step rail as a dropdown.** Where the Change card is under 900 pt wide (a 1176 pt window or less), or the code would be under 720 pt beside the rail and the file tree, the rail is not drawn: "Step n of m" in the strip is a button that opens the steps as a popover, in
Read, Play and Review alike (`space s`): "x of y steps done", a row per step (a numbered bullet that becomes a check once the step is done, its title and
the Look closely badge with its kind) and the groups of the rest; `j` `k` and `Enter` pick, Escape or a press outside closes it.

**The header, two rows.** Row 1 is the source picker, the request link, the change's label and title (the label leaves first, then the title is cut with an ellipsis that keeps at least 16 characters, so it is there at 1000 pt too), the mode
control and close; row 2 is a quiet 28 pt sub-bar: on the left the one measure of the current mode (Walkthrough: "2 of 6 steps done"; Review: "2 of 4 files viewed"; Overview: the request's state words), then the notices as chips, on the right the mode's tools (go to file, the
file tree, Diff options; regenerate in Walkthrough, one slot left of where Diff options is). Every control stays reachable at 1000, 1280 and 1600 pt.

**Caveat marks.** Wherever a figure is partial or something was left out, a 14 pt warning glyph (`caveat::mark`) stands next to it and its tooltip says exactly what: whitespace-only lines not counted
(Review's figure), hunks the model did not see (omitted for size, or cut: `meta.omittedHunks`, `meta.cutHunks`, which the generator records) in the walkthrough's sub-bar, files the generator appended to
"Not covered by the steps" (`meta.appendedFiles`), a repository search that hit its cap, a file buffer cut at 2 MB, removed lines not credited in a commit's view, a request's checks list that hit the page cap and
coverage carried over from an older range (in memory only, so a restart forgets it). The commit picker and the Overview's commit rows tick a commit whose files are all viewed (in its own view, or, for a commit that removed nothing, the files of All changes that hold its added lines)
(a half mark, "Removed lines count in All changes only", where it also removed lines), a line in All changes that was seen through a commit has the tooltip "Seen in commit <sha7>", and the
summary's Look closely rows move with `j` `k` and jump with `Enter` like its hunk list.

**One commit at a time.** The control at the left of the Changes view's header says what is read, "All changes · 7 commits" (the range, as above) or "3 of 7 · the subject" (one commit of it, counted from the
oldest). `space c` (palette "Choose commit or all changes", `change.commits`) opens a list of "All changes" and the range's commits, newest first and at most 100: the short id, the subject (one line, cut with an
ellipsis), how long ago, `+N −M`, and a tick once the commit's files are viewed. The field above it filters by subject or id (the combobox's scoring); the arrows, `ctrl-n` and `ctrl-p`, Enter and
Escape work as in the file jump, and a press on a row shows it. `] g` and `[ g` (`change.commit` with `next`, `prev`, `all`, or at least four characters of a commit's id) go to the next (newer) or the previous (older) commit
without the list, round through All changes: `] g` goes All changes, the oldest, …, the newest, All changes; `[ g` the other way. (`] g` used to be "next file, then the start of `g g`"; a lone `]` and `] c` are what they were.)
The control does not take the keyboard (as the other buttons that open something over the view), so however the list closes the keys are the view's at once. A commit's view is that commit against its first parent (a
merge, against its first parent, says "merge" in the header) and has everything Review has: its rows (unified or split), the options, ticks, notes, search, selection and a file tree scoped to its files. Its session is a
folder of its own, `<parent12>..<sha12>` under the repository's key, made through the same store; the sessions of commits that already have coverage or notes are loaded with the range (they credit it), any other
commit's when it is first opened. The Walkthrough belongs to All changes: mode `1` in a commit's view is a card, "The walkthrough covers all changes", with a button back and the steps that are about the commit's files as
links to them. The summary (`space e`) and the sidebar chip are about All changes (the summary takes a commit's view back to All changes first); the header's figure is the shown source's own, and in a commit's view
the whole change's after it: "this commit 12 of 40 · all changes 31 of 210".

**Uncommitted changes.** A third source beside All changes and the commits: what is on disk and not committed, HEAD against the working tree (staged, unstaged and untracked files together; ignored files are not part of it; a nested repository,
a submodule, a binary file, a file over 2 MB and one that cannot be read are listed with a line that says why they are not shown). It is in the picker after All changes, "Uncommitted changes · 3 files" with `+N −M`, or a disabled "Working tree clean"; `] g` and `[ g`
go round All changes, the commits oldest to newest, the uncommitted changes and back to All changes; the palette has "Show uncommitted changes" (`change.commit` with `worktree`) and "Refresh uncommitted changes" (`change.reload`); All
changes has a quiet "3 uncommitted files" link and the Overview a line of the same words, while the tree is dirty. It is a read-only source (`rundr_explain::worktree`): nothing is written to the repository. `git diff` refreshes `.git/index`
whatever `--no-optional-locks` says (git 2.56 writes it), so the diffs are made over a private copy of the index (`GIT_INDEX_FILE`, which keeps the real index's modification time so git's racy-clean check still sees a same-size rewrite in the same second); `status`, `ls-files`, `grep`, `check-attr` and `diff-index` write nothing, and a test compares every byte
of the repository's `.git` before and after (and proves that a plain `git diff` would have changed it). A file is read from the disk without following a symlink out of the worktree. Its session is `<head12>..worktree` under the
repository's key: coverage and notes are kept there, **not** carried into commits (the header's figure has the caveat mark "Coverage of uncommitted changes does not carry into commits"), and the sidebar chip and the summary stay All
changes'. The Walkthrough mode is a card, "Walkthroughs cover committed changes", and nothing starts a run for it. **Fresh:** while it is in front and the window is active the tree is looked at (status, numstat, a cache of
untracked line counts) every 2 seconds, every 10 after a minute with no change, and in All changes every 10 for the link; a change reloads it by itself, keeping the cursor on its file and the nearest line, the collapsed files collapsed and what
was seen (a hunk that changed is unseen again, a note on it is listed as unanchored). A composer, a selection or a panel postpones the refresh: the sub-bar shows a "Changed on disk" chip until its popover's **Refresh** (or `change.reload`, or `space r` and then the button) reads it.

**Kinds of file.** Every changed file has one kind, `source`, `tests`, `generated`, `docs` or `config` (`rundr_explain::kinds`), by the first of: your own rules in `settings.json` (`change_kinds`, a list of `{"glob": "…", "kind": "…"}`,
case-sensitive, the first match wins, at most 64), then the built-in rules: generated (lockfiles, `*.snap`, minified files, generated code, anything under `dist`, `build`, `vendor`, `node_modules` or `target`, and what git marks `linguist-generated`
by `git check-attr`), tests (a `test`, `tests`, `__tests__`, `spec`, `e2e`, `fixtures`, `testdata` or `snapshots` folder, `*_test.*`, `*.test.*`, `*.spec.*`, `test_*.py`), docs (Markdown, `README*`, `docs/`), config (dotfiles, `*.toml`, `*.yml`, `*.json` at most two folders deep, CI folders, `Dockerfile*`), else source; the order is your rules, generated, tests, docs, config, source. The kind changes no total (lockfiles
stay out of the figures, other generated files count). **Hide test files** (menu, `space h`, "Toggle hide test files", `change_hide_tests`) takes the test files out of the diff's rows and the tree's list; nothing is unread or uncounted
by it: the figure carries the mark "2 test files hidden, still counted", the diff ends with a bar "2 test files hidden · show" (Enter or a press turns it off), search and `]` skip them, and a jump to one (the All-scope tree, a note, a step)
shows it until the cursor leaves it. The Overview and the summary have a **breakdown by kind**: a grid of files, `+`, `−` and lines seen per kind and a Total that is the header's figure; the tree has a row of kind chips ("All, 9",
"Tests, 2", …) that narrow the tree only, and dims generated files. The walkthrough prompt's file table has a kind column (`modified source +1 -1 path`) and a rule that a kind never excuses a file.

**Overview.** The third mode of the Changes view, `3` (Walkthrough | Review | Overview: the n-th segment is key n; Review is still the default), shows one page for every change, with a request or without one (`change/overview.rs` is what it does, `change/overview_view.rs` what it looks like). The page runs head, **checks**, discussion, description, commits, by kind. The head has, with a request: its number (a link that opens it; `o`, or "Open request in browser"), title, the state word the sidebar uses (its tooltip is the checks' figures, "12 passing · 1 failing · 2 running"; the latest event follows it, muted, for ten minutes), "merges into develop" (and that the view compares with another branch when it does), who opened it and when it was last updated, its labels as quiet chips and its reviewers each with a mark for their last word (changes requested, approved, commented, pending); **Refresh** and a **⋯ menu** beside it hold "Tell the agent", "Press Enter after it" (the space's choices; the space's right-click menu has them too) and "Walkthrough instructions…". Then the **checks**, grouped by workflow (GitHub) or stage (GitLab) with the groups that have a failing check first and in a group failing first, a mark each (a check, a cross, the kit's spinner, a ring, a dash), how long it took and, where it has an address, a press that opens it (an address on the forge's own host, or any other `https://` one, with its whole address in the tooltip); under the heading a summary line, which is all there is while every check passed or was skipped (a press on the heading opens the list). Then the request's **discussion** (below), then its **description** as the kit's Markdown: headings, lists, code, tables and task lists (shown read-only), cut at 200 KB. The description is the forge's text and is not trusted: nothing in it is fetched (an image is its alt text and address as text), a link is pressable only when its address is `https://` (a script, a file, `http://` and relative addresses are plain text with the address after them in code; a bare `https://` address is made a link), the whole address is the link's tooltip, and a press opens it with the opener a link in a terminal uses, never by itself. Then the change's **commits**, newest first (the same rows as the source picker); a press switches the Review source to that commit and goes to Review. Without a request the page says "No open request for this branch" (or what the watcher knows: "glab is not installed or not on PATH", "gh is not logged in (run `gh auth login`)", or that watching is off) and names the change by its first commit, whose body is the description. **Keys**: `j` and `k` scroll the page by 48 points, `ctrl-d` and `ctrl-u` by half a page, `gg` and `G` go to its ends, `]c` and `[c` jump between the checks, the discussion, the description and the commits (and put the cursor on the first check, thread or commit, where `j` and `k` then move it row by row, `Enter` acts on it, and `Escape` lets go), `o` opens the request (the only place `o` means anything), `space r` opens the notices, `1` `2` `3` are the modes. Tab is never taken and no key starts a generation. A press never takes the keyboard (the rows, "Refresh", the ⋯ button and the header's failing count are not Tab stops and leave focus where it was), so the view's keys go on working. The header's request link has the checks' figures in its tooltip and, with failing checks, a pressable "1 check failing" after it ("failing" before the checks were read) that opens the Overview at the checks (`change.overview` with `section` `checks`). **Reading**: the details are read off the UI thread (`gh pr view <n> -R <repo> --json …`; for GitLab `glab mr view`, one GraphQL query for approvals, reviewers' states and every job of the head pipeline, and, where that query is refused, the approvals endpoint and the pipeline's jobs; all read-only) when the Overview is first shown, when the watcher sees the request's head commit, checks, review state or flags change, and by the header's "Refresh" (an icon button, the same `requests.refresh` command), cached per space, on the watcher's schedule: at most two reads or looks at once, a failure backs off as a failed look does, a forge whose CLI is missing or not logged in is not asked again before a refresh. With **Watch requests** off nothing is read except by a refresh, which then looks up the branch's request itself. A GitLab host that is not glab's default (`GITLAB_HOST`, else gitlab.com) is given no `GITLAB_TOKEN`, `GITLAB_ACCESS_TOKEN` or `OAUTH_TOKEN` from the environment.

**The request's discussion** (read-only; `change/discuss.rs` is what it does, `change/discussview.rs` what it looks like, `requests/discussion.rs` how it is read). The review threads the forge already has on the request are shown in
Review under the lines they are on, in the unified and the split layout and in the Read layout under an excerpt line that holds one. A thread is a row among the diff's rows: a bubble in column A (a quiet one when resolved), then a
card in column C with its author and how long ago in muted text, its first note as Markdown, and its replies collapsed to "3 replies" that a press shows one after the other ("Hide replies" puts them away). A resolved thread is
collapsed to one muted line, "Resolved · bo · 2 replies", that a press or `Enter` expands (its "Collapse" button collapses it again). The card is the forge's text and is not trusted: a note goes through the Overview's sanitiser, so a picture
is its alt text and its address as words (nothing is fetched), and a link that is left opens only through the safe-link rule (`https://` only, its whole address in its tooltip first). `] d` and `[ d` move the cursor between the threads
(`] d` and `d d` do not collide: they are different sequences), `space d` (the palette's "Toggle the request's discussion", `change.option` with `discussion`, and the Diff options menu's **Show discussion**, there only for a space that has
a request) shows or hides them (`change_discussion` in `settings.json`, on by default), and the header's second row says "4 unresolved" (every thread that waits for an answer, on a line of the diff or not), a press on which
goes to the first one on a line (`change.discussion`; the Overview's section when none is). The **Overview** has a "Discussion" section before the checks: every thread, the ones that wait first, with its place (`path:line`), the
first words of its first note, its replies and age; a thread that is not on a line of the change (the line changed after it was written, its file is not in the change, or it is about the request as a whole) is listed with the
shared caveat mark and the place it was written on, and `Enter` or a press on one that is on a line shows it in Review with the cursor on it (on one that is not, a toast says why). Where a thread belongs is decided by
`rundr_explain::discussion::place` (pure, tested): its file and line must be in the range's diff (a line of a hunk on the side the thread names) and the thread must have been made against the range's head, or the line must be
unchanged between the commit it was made against and the head (the diff of the two commits, by its own lines: a context line stays, a removed line is gone, the lines between hunks shift by what hunks above them added or removed;
at most 8 pairs of commits are compared); anything else is outdated and not placed on a row. The threads are read off the UI thread, cached per space, when Review or the Overview is shown for a space with a request, again when the
watcher's look says its head or its comments moved, and on "Refresh" (with Watch requests off, only on a refresh); they are placed again, not read again, when the view's range changes. Coverage is untouched (a thread is not a line:
reading past it counts for nothing), threads are never in `notes.json` and never in the export, and nothing in the window replies to, resolves or writes to a thread. A commit's view and the uncommitted changes have none of their own
(the range's own view keeps them). GitLab: `glab api --method GET projects/<path>/merge_requests/<iid>/discussions?per_page=100&page=N` (up to 20 pages, then a "cut" mark); GitHub: `gh api graphql` with a `reviewThreads` query, 100 a page.
The GitHub read was run against real pull requests (`.desk/proof/n-i/gh-real.txt`); the GitLab one only against t3code's fixture shapes. Scenes: `change-discussion`, `change-discussion-split`, `change-discussion-overview` (fixed data in
`change/fixture_discuss.rs`; goldens in `golden.rs`, drawn on a Mac).

**Reading adds up.** Reading a commit counts toward All changes, and the other way round, by the added lines, exactly and whatever their text: for each file of the range diff `git blame --line-porcelain base..head` gives
every line of the head version the commit that wrote it and its number in that commit's version (lines from before the base are boundary lines and are ignored; a renamed file is followed through blame's own original
path). An added line of the range whose origin line is seen in that commit's session (dwelt on, or its hunk marked) is seen in All changes, with `via.commit` in the hunk's entry; a line seen in All changes is seen in the
commit that wrote it. A line a later commit rewrote has the later commit as its origin, so reading the earlier one credits the range nothing for it. Removed lines have no such origin: they count in All changes only (the
list's footer says so). Credits are in memory, never written (a file's `via.commit` is not believed), and made again from the origins whenever either side was read, on load and on a refresh: a rebase changes the origins,
and a commit session whose commit is not in the range any more is kept on disk and credits nothing. Blame runs off the UI thread, four files at a time, with a byte cap, a timeout per file and an overall deadline; a file it
cannot read is simply not credited (its lines count where they were read). Untick a file in All changes and the lines credited from commits are still seen: take that back in the commit.
Notes written in a commit's view stay in its session and are shown in All changes too: on the line they map to through the same origin table (an added line; a selection when both of its ends map into one hunk), with
"commit 1a2b3c4", or, where they map to none (a removed or unchanged line, a note on a hunk, a line a later commit rewrote), in the notes list under "From commit 1a2b3c4" with no row in the diff (Enter opens that
commit). They are read-only there ("Written in commit …: edit it there"). `notes.md` has them under their file with "(commit 1a2b3c4)" after the anchor, or in a "By commit" section when they map to none. When the
worktree gets newer commits and **Refresh** takes them, the list is the new range's; a commit that was shown and is not in it (a rebase) goes back to All changes with a toast.

The generator runs `omp` or `claude`. **Choosing** (Settings, **Walkthrough model**; on the command line `--cli=auto|omp|claude` and `--model=<provider/name>`): a provider chooser lists **Auto**, every provider omp lists
(one with no OAuth login that is not a custom provider is shown disabled, "not logged in", and cannot be chosen: the generator never uses an API key; a **custom provider**, one your own omp configuration defines, reads "custom provider from your omp configuration" and can be chosen: see below) and **Claude Code**; under it a searchable model chooser for the chosen omp provider (**Provider default**
first: your own omp default when it is on that provider, else the first model omp lists for it, since omp 19.1.0 prints no default or newest flag; choosing it writes that model by name) or, for Claude Code, a field for
an optional alias. The window writes the two keys that were already in `settings.json`: `explain_cli: "omp"` and `explain_model: "<provider>/<name>"`, or `"claude"` and the alias, or `"auto"` and nothing, so an old file
reads the same. A saved model omp does not list any more is shown as unavailable, with why, and is kept until you choose another. The list is read when the window opens (a spinner row meanwhile; where omp cannot be used an
error row has the reason and **Retry**); a Walkthrough card's **Choose model…** opens the window at this section.

**Walkthrough instructions.** Your own words for how walkthroughs are written (emphasis and ordering: "start with the behaviour changes", "put the tests in the rest", "keep each narration short"; never the layout or which
files are covered). Globally: Settings, **Walkthrough instructions**, a multiline field (`explain_instructions` in `settings.json`, at most 2000 characters, shown with a counter and kept sanitised). Per repository: the
**Walkthrough instructions for this repository…** item of a space's right-click menu (a space on this computer that is in a repository), the **Walkthrough instructions…** button of the Overview, or the palette's command
of that name open a dialog that says which instructions apply to the repository (its own, else the global ones, else none), shows the global text where it is what applies, and has **Clear**, **Cancel** and **Save**. The
repository's own text is kept by rundr, in `$RUNDR_HOME/explain/instructions/<repoKey>.md`, and never in or from the reviewed repository (a file named on the command line with `--instructions-file` must not be inside it
either). A run reads what applies as it starts, puts it in the prompt (the fixed rules win over it) and records only where it came from and its SHA-256 in `meta.instructions`; a walkthrough written with instructions has a
quiet document mark in the Walkthrough's sub-bar, and the app knows whether the instructions that apply now are the ones it was written with (the "Instructions changed" chip says when they are not). No key opens the dialog or makes a
walkthrough. Elements a script finds: `instructions-mark`, `instructions-dialog`, `instructions-applies`, `instructions-input`, `instructions-count`, `instructions-clear`, `instructions-cancel`, `instructions-save`,
`overview-instructions`, `explain-instructions` (Settings).

**How instructions reach the model** (`rundr_explain::instructions`, `generator::prompt`). Which text applies: the file named with `--instructions-file=<path>`, else the repository's own, else the global text of
`settings.json`, else none (`--no-instructions` ignores all three; the two flags together are exit 1). The file is your own file on your machine: one inside the repository being reviewed, or in another checkout
of it, is refused with exit 1 before anything runs ("repository content is not trusted"), and one over 2000 characters, unreadable or not text is exit 1 too. The text is cleaned (line ends `\n`, no control or invisible
formatting characters, at most 2000 characters) and goes in the instruction part of the prompt under a heading that says it may change what to show first, what to skip or to group into `rest`, the tone and the level
of detail, and may not change the output schema, the checks, the limits on the number of steps, nodes and excerpts, the rule that every changed file is placed, or ask for anything outside the walkthrough; it is fenced with
the same random delimiter as the DATA block (drawn again if it occurs in the text), and the fixed rules follow after it and say they win, so an answer that obeys an instruction to break a rule (twelve steps) fails the
same checks, is retried once and ends as the usual summary. `meta.instructions` is `{ "scope": "global" | "repo" | "file", "sha256": "<hex of the text>" }`, never the text; a run with none writes no key and its prompt has no custom block.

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
name; only the ids are read, never a key or a header; an entry that only overrides a built-in provider with a base URL or a key is not custom; `models.yml` is read as block YAML or JSON, and the Settings page and `rundr explain models` say so when it
is written another way). It is **usable** with no OAuth login and with no check of its credential: that is your own arrangement. An OAuth login wins where a provider has both. In Auto it is used only when it is your omp default; otherwise choose it.
What differs in the run: the scratch agent directory also links the `models.yml` (never `mcp.json`, `config.yml`, extensions, skills or sessions); `HOME` is your own and `PATH` the parent's (an OAuth run keeps the scratch `HOME`); the environment
also passes, when set, `AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG` and
`SSH_AUTH_SOCK`, and the names in the setting **`explain_env`** (`settings.json`: an array of exact variable names, default empty: "extra environment variables passed to omp for custom providers"; the Settings page has a field for it;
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
configured for another provider through settings), so it is not used"). Nothing is kept on disk; the Settings page runs the same
call off the UI thread each time it opens.

**Ask the agent about a selection.** In Review, `a` (the same key in the Read layout; `space a` is gone; the palette's "Ask the agent about this selection"; the small terminal icon button beside the
note composer's buttons, tooltip "Ask the agent about this selection") opens a one-line prompt under the diff, "Ask the agent about src/a.rs:12-14", over the selection (the cursor's line where nothing is selected; in the Read
layout, the line of an excerpt that has the cursor): `Enter` sends, `Escape` cancels, an empty question is allowed, and while it is open the prompt has the keyboard (after it the keys are the view's again). What is sent is a
**reference**, never the code: `[rundr] src/a.rs:12-14 (new side, all changes): <question>`, where the side is `old` for a removed line (or a range that starts on one; the numbers are that side's), `new` otherwise, and the source is
`all changes`, `commit 1a2b3c4` or `uncommitted`; one line is `src/a.rs:12`; no question ends in `: `. It goes where a keystroke would: the space's agent terminal (a terminal of the space whose program is a known agent, the most
recently focused first; where there are several a short list asks which: `j` `k` `Enter`, `Escape`), through the same input and the same cleaning as the automations' lines (escape sequences, control characters and line breaks out, at most 300
characters), never an Enter. Sending is your own act, so it needs no automation and is not held to their one message a minute, but it is typed **only where an automation would type**: the agent reports it is between turns, its screen
shows its ordinary empty input line and holds still across two looks 400 ms apart. Where something asks (a permission, a question, a numbered choice), text is already on the input line, or rundr cannot tell what the terminal is, **nothing is typed**: a dialog says in plain words
what rundr sees and offers "Copy instead", Cancel, and "Type anyway" only where rundr cannot tell (never over a question or text on the line); no setting turns this off (`docs/automations.md`, "When rundr will not type"; `rundr automation why` says what rundr sees in any terminal). Afterwards a toast "Typed into Claude Code" has a "Show terminal" button that selects that tab; with no agent the text is copied ("No agent in this space · question
copied"). Only terminals the app has attached can be typed into (the panes of the tab in front), so an agent in another tab is named and the text copied. Nothing is sent to a model by rundr and no key starts a generation. The scene is
`change-ask`; `app/src/change/ask_tests.rs` and `app/tests/ask.rs` hold the rules.

**Send your notes as a review (GitLab only; off by default).** Until this existed rundr only read from forges and your notes never left the machine; this is the single, explicit exception, and the rest stays read-only. Settings, "Requests", has the switch **Allow sending reviews
to GitLab** (`allow_posting`): with it on, "Send review" posts your notes as comments on the space's open request under your `glab` account; nothing is ever sent without the preview and its confirm button; rundr never approves, merges, replies or resolves. With it on, the summary (`space e`) and the notes list
(`space n`) have a **Send review…** button (off, with its reason, when the space has no open GitLab request, the request is merged or closed, there is no note left to send or the view is not All changes; **"Refresh first"** when the request's head is not the commit you read) and the palette has "Send review…"; no key and no sequence
leads to it (`keys.json` cannot bind `change.send`). The button and the command only open **the preview**, a dialog titled "Send 5 notes as comments to !565?" with the request's title and target, "As <your login> on <host>", every comment as it will be posted, rendered as Markdown as GitLab draws it (where it goes, `file:line` or "note on the request", and its text whole), what is **not** sent and why (an empty note; a note written
in a commit's view that no line of the range carries; uncommitted changes; a note that was sent and changed since, with a checkbox **Include: posts it as a new comment** that puts it in and updates the count on the button) and two buttons: **Cancel**, which has the keyboard (Enter sends nothing), and the one primary button **Send 5 comments**. Notes on a line that is in the request's diff go on that line (a range as a `line_range`, a removed line by its old number, a whole hunk on its first changed line, prefixed "(on this hunk)"); others as a comment on the request with their `path:line` at the top. It is done as GitLab **draft notes** so that a half-sent review never looks finished: the request must be open and at the head you read, you must have no drafts there already (publishing sends all of them), one draft is made per comment,
if any fails (or you cancel) the drafts made are deleted and nothing is published, and only then one `bulk_publish`; a failed publish leaves the drafts, private to you, and says so with their number, and is never retried. A failure is a dialog with the exact outcome and what to do, a success a toast with "Open request"; each sent note says "Sent 2h ago" in its row and the notes list, is stored with `posted: { at, url, requestNumber, headSha }` and is not sent again unless you include it after
editing it (a new comment; the old one stays). **Only a fake `glab` has been used**: nothing was run against a real GitLab or `glab`, and t3code (whose position and line-range shapes are used) does not use draft notes; the first real use should be on a throwaway request. GitHub is not supported (no write code for it). `docs/requests.md` ("Sending a review") has the whole rule, the library is `rundr_explain::forge::post` (`forge/post.rs`) with its own allowlist and tests
(`crates/rundr-explain/tests/forge_post.rs`), the app's side is `change/send.rs` and `change/sendview.rs`, the scene is `change-send-review`.

### The next Changes view (`changes_ui`)

A second drawing of the Changes view, built on [OpenCode (Rune)](https://github.com/anomalyco/opencode-rune)'s `opencode-ui` and `opencode-code-view`, sits beside the classic one. It is **off by default**; the classic
view is untouched. Turn it on with `"changes_ui": "next"` in `settings.json` (`"classic"` is the default), or for one launch with `RUNDR_CHANGES_UI=next` (the environment wins over the file; `settings.json` is
reloaded live, so an open view is redrawn). Its code is `app/src/change/next/`; everything that is not drawing (rows, the cursor, notes, threads, ticks, dwell, the keys) is the classic view's, so the
rules of reading and the key grammar hold in it unchanged. It is complete: everything the classic view does, `next` does, in OpenCode's language (the table of each command, key and menu entry is in
`.desk/proof/slice2b/DONE.md`).

- The header is 48 pt: the tabs `Overview`, `Walkthrough 2/4` and `Review 4` at the left, the title after them with the request's number and, while a check fails, `1 check failing` (a press shows the checks), and at the right the notices that
  apply, the spinner while something runs, `⋯` and close. There is no sub-bar and no key-hint footer. `⋯` is a menu with the keys as keycaps: Compare against…, Regenerate walkthrough…, Walkthrough instructions…, Walkthrough model…, Export notes,
  Send review…, Refresh request, Diff options ▸ (hide whitespace changes, hide test files, wrap, show discussion, unified, split) and Keyboard shortcuts.
- Review has OpenCode's 48 pt toolbar (the tree toggle, the source, the numbers, the previous and next file, expand and collapse all, the layout, the file's viewed toggle), the tree beside the diff (no counts: they are in the tooltip; a letter
  only for added, deleted and renamed; a viewed file is faint with a check; the funnel at the filter's end lists Changed files / All files and the kinds), and a unified or split diff with one number column and no hunk header rows: a hunk's
  signature is the faint text of the "N unmodified lines" row above it, and `]c` and `[c` stop at a hunk's first line. A file is ticked (viewed) from its sticky header, the toolbar or `M`, and only then; lines that were read keep a dimmer bar. Notes,
  drafts and threads are cards under their line, and a `+` in the gutter starts a note; a saved note has a `⋯` menu (Edit, Delete, Copy reference). `/` opens a floating find bar.
- Walkthrough is the lesson as OpenCode draws a session: the step list, Read (a page of at most 696) and Play (the stage, the narration and a transport capsule beside the step's code), with its states.
- Overview is the request as a settings page of at most 696: title, what it is, labels and reviewers, then Checks, Discussion, Description, Commits and By kind in cards of rows; a branch with no request gets the page with what applies.
- Dialogs are OpenCode's: Send review (the preview that is the only way to send), Summary, Replace walkthrough?, Ask the agent and Which agent?, Walkthrough instructions, Search the repository and the keys help. Escape closes the top one and the keys are the
  view's again; no key starts a generation or a send. The file jump (`space f`, `ctrl-p`) is OpenCode's quick open, the whole-file buffer is its code view, and the commit/source picker, the notes, the steps and the notices are its popovers.
- Toasts are OpenCode's, at the window's lower right. States (loading, failed with `Try again`, empty, another machine) are a title, a sentence and at most one action.
- The app's sidebar folds to its rail while a Changes tab is in front; opening it by hand is remembered.

The scenes are `next-review`, `next-review-split`, `next-notes`, `next-compose`, `next-thread`, `next-thread-split`, `next-menu`, `next-notes-pop`, `next-ticks`, `next-overview`, `next-overview-passing`, `next-overview-tell`,
`next-overview-none`, `next-overview-caveats`, `next-overview-discussion`, `next-overview-kinds`, `next-walk*`, `next-read*`, `next-summary`, `next-summary-look`, `next-send`, `next-confirm`, `next-ask`, `next-agents`,
`next-instructions-dialog`, `next-file-picker`, `next-buffer`, `next-grep`, `next-commits`, `next-uncommitted`, `next-kinds`, `next-tree-menu`, `next-request`, `next-stale`, `next-toasts`, `next-empty`, `next-loading`, `next-failed` and
`next-remote`; `.desk/proof/slice2b/commands.sh` draws every screen, dialog, menu and state in both themes at 1280x800 and in dark at 1000x700, 1600x1000 and 900x600. The OpenCode crates are vendored in `vendor/opencode/`
(`scripts/vendor-opencode.sh --check` proves the tree is upstream plus `vendor/opencode/patches`; `vendor/opencode/PATCHES.md` says what each patch is for), and `THIRD_PARTY_NOTICES.md` has their licence.

## The Files pane

Every space on this computer has a **Files** tab after its Changes tab: the space's folder as a tree, and its files in tabs, the way OpenCode's Files panel has it. Open it with the titlebar's "Open files" button, the space's menu, the palette (`files.open`) or "Open in rundr" in a Changes menu; a space on another machine shows the button and the menu row off, with "Files are read on this computer only". **It reads and never writes**: nothing in it opens a file for writing, or makes, renames or removes one, and `files::tests::the_pane_reaches_no_write_api` reads the pane's sources for any call that could. Everything is read off the UI thread, up to a cap (a text file 2 MiB, a picture 16 MiB, a table 1 000 rows).

- **The tree** reads one folder at a time, when it is opened. Files git ignores and dotfiles are left out (Settings › Files, or the funnel menu above the tree, shows them dim; `.git` is never listed). Git's letters sit at the end of a row (`M` `A` `D` `R` `?` `!`: added and untracked in the added ink, deleted and conflicts in the removed one, a modified file's letter muted), the name of a changed file is in the text ink, and a folder with a change under it has a dot. These are the **working tree's** status (`git status`, the same read-only question the uncommitted source asks); what is committed in the range is the Changes view's. The filter narrows the tree to the files whose paths match, with the folders that lead to them (it reads the whole file list once); the tools beside it open and close every folder (a very large tree opens its first 400 folders and says so). A link is a row of its own and is never entered.
- **Tabs.** A press of a file opens it in the *preview tab* (italic), which the next press replaces; a double press, or doing something to it (a selection, a line, a find), keeps it. `space f` or `ctrl-p` jumps to any file of the folder; "Reopen closed tab" brings back the last 20. Settings › Files can turn the preview tab off.
- **The code** is OpenCode's code view: line numbers, wrap (`space l`), find (`/`, `Ctrl+F`), go to line, a selection by pressing the line numbers (Shift extends it), Copy, copy the path or `path:line`, "Open in editor" at the line you are on, "Open in rundr" is the Changes menus' way in, and **Ask the agent** (`a`) about the selected lines as a reference to the working tree, never the code.
- **Second looks.** Markdown (and Mermaid fences in it) as a page, SVG as a picture, CSV and TSV as a table (header kept at the top, 28 pt rows, a copy button on the cell under the pointer): a Source | Preview switch in the head. A picture (PNG, JPEG, GIF, WebP, BMP, ICO) is on a zoom stage over a checkerboard. JSON is source only. Nothing is fetched: an image in Markdown is a link to its file, a link to a file of the folder opens in the pane, a web or mail link asks first (it names the file the link is in), any other scheme is refused. A binary file, a file over the limit, a deleted file, a pipe, a socket and a device are one line each.
- **The disk.** A tab is read once. While the pane is in front and the window is active the open folders, git's letters and the open files are looked at again every 2 s and when the window or the tab comes forward (no watcher). A file that changed under a reader near the top (72 pt) is read again at once; one further down gets a "Changed on disk · Reload" chip; one that went keeps its text with "Deleted on disk".
- **Safety.** Paths are resolved to real paths and held inside the folder (`..`, absolute paths and links that leave it are refused); a link inside the folder that points outside shows as a row and is opened only after "Open a file outside the folder?"; `/proc`, `/sys`, `/dev`, sockets, devices and named pipes are never opened (the read is non-blocking and refuses a file that is not a plain file after it is open).
- **Keys** are the Changes view's grammar (`change/grammar.rs`, the place `Files`): `j` `k` `gg` `G` `ctrl-d` `ctrl-u` move (the tree's cursor, or the file's marked line), `Enter` opens, `h` `l` close and open a folder, `/` finds in the file (the tree's filter while the keys are in the tree), `n` `N`, `]` `[` the next and previous tab, `V` selects lines, `a` asks, `space t` shows or hides the tree, `space o` moves the keys between it and the file, `space l` wraps, `z R` `z M` open and close every folder, `q` steps back (and closes the tab last), `Escape` steps back without closing it, `?` shows them all. Every command is in the palette and the shortcut editor: `files.open`, `close`, `jump`, `reload`, `refresh`, `reopen`, `close_tab`, `close_others`, `preview`, `wrap`, `ignored`, `hidden`, `expand_all`, `collapse_all`, `copy_path`, `goto`, `find`, `focus`.
- **Settings › Files**: `files_show_ignored`, `files_show_hidden`, `files_wrap`, `files_preview` (all in `settings.json`; the first two and the wrap are also the funnel menu and the keys).

The scenes are `files-tree`, `files-code`, `files-code-wrap`, `files-find`, `files-goto`, `files-markdown`, `files-markdown-source`, `files-mermaid`, `files-image`, `files-svg`, `files-svg-source`, `files-csv`, `files-csv-source`, `files-tsv`, `files-json`, `files-tabs`, `files-binary`, `files-large`, `files-deleted`, `files-gone`, `files-changed`, `files-loading`, `files-outside`, `files-special`, `files-filter`, `files-ignored`, `files-funnel`, `files-jump`, `files-ask`, `files-tab-menu`, `files-row-menu`, `files-line-menu`, `files-remote`, `files-remote-menu`, `files-help` and `files-link`, each over a real folder (a git repository with changes, made under the scene's `RUNDR_HOME`); `.desk/proof/files/commands.sh` draws them in both themes at 1280x800 and in dark at 1000x700, 1600x1000 and 760x700. The pixels are read back by `app/tests/files.rs`.

## OpenCode adoption, wave 2b

rundr asks before a paste that would run commands (several lines or control characters into a program without bracketed paste; Settings > Terminal), asks before opening a terminal link whose text differs from its target or that is not http/https/file, and has Find in terminal (Ctrl+Shift+F) and prompt jumps (Ctrl+Shift+Up/Down, for shells that send OSC 133 marks).

**Open in.** Right-click a space, a terminal, a tab, a file header, a tree row or a line of the Changes view and choose "Open in <your editor>" (VS Code, Cursor, Zed, Sublime Text on Linux and
Windows, and more on macOS, found on your `PATH`), pick another from "Open in", or "Show in file manager". A file opens at the line you clicked. Choose the editor, or write your own command with
`{path}` and `{line}`, in Settings › Terminal › Open in. The palette has "Open in editor" and "Show in file manager" for where you are. Spaces on other machines are not offered it.

Diagrams: a fenced `mermaid` block in a walkthrough step's narration (Read) or in a request's description (Overview) is drawn as a diagram in the page's column, in the colour theme, with zoom buttons, pan by wheel or drag, pinch or Ctrl+wheel to zoom, and a button that copies its source. A block that cannot be drawn (an unknown type, source that does not read, more than 20 KB or more than six in a text) stays a code block with a muted "Could not draw this diagram" line.

**New worktree.** Right-click a space (or run "New worktree…" from the palette) to make a git worktree of its repository for a new or an existing branch. A new branch starts from the current commit (or any local or remote branch you pick); an existing branch is one no other checkout has; a branch that exists only on a remote gets a local branch that tracks it. The folder follows herdr-app's convention, `~/.herdr/worktrees/<repository>/<branch, slashes as dashes>`, and is shown before you create it. "Open as a new space" (on by default) makes a space for it, nested under its repository in the sidebar. It runs one `git worktree add` by argv, off the UI thread; it never deletes, forces, resets or checks anything out in your checkout, and says so if git leaves a folder or a branch behind. It refuses clearly: not a repository, a bare one, no commits, an invalid or duplicate branch name, a branch checked out elsewhere, a folder that is taken or inside the repository. A checkout with uncommitted changes gets a quiet note that they stay where they are. Only for spaces on this computer.

An agent's row in the sidebar's Agents list can be opened with the small arrow at its end (it is folded until you do, and the choice is kept per agent): it shows the agent's last activity line, how long ago it changed, and the agent's sub-agents with a status mark, name, what they are doing and how long they have run. It only uses what the core already reports about each terminal. With no agents the list says "No agents".

The command palette shows a command's name and keys and, on the lit row, one plain sentence of what it does (never a command's argument help). The Changes view's notes list, summary,
repository search and "Which agent?" are the same OpenCode dialogs as everywhere else in the window, in the classic and the `next` view alike.


## Layout

The workspace is layered (the rules, the Host traits and the numbers are in [`docs/architecture.md`](docs/architecture.md), "Crate map"; `scripts/guardrails.sh arch` keeps them):

- `crates/rundr-core`: the protocol and the shared model, no UI (`hc` connection, layout tree,
  layout documents, sync with the core).
- `crates/rundr-term`: libghostty-vt screen state plus a rune element and a wgpu pass that draws
  the grid.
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
rundr finds the request itself (`requests.rs`, `rundr-explain`'s `forge.rs` and `forge/watch.rs`; `docs/requests.md` says it all): in the background, for each space on this computer whose folder is a
checkout on a branch with a GitHub or GitLab `origin`, `gh pr list --head <branch>` or `glab mr list --source-branch <branch>` (reads only, whatever the watcher does by itself: the one write to a forge is "Send review", below, which only your own button press sends; the branch is always an argument of its own, no prompts, 30 seconds at most). Once it has found the request it asks about it by number: first a cheap
*fingerprint* (state, mergeability, head commit, time of the last update, the checks' figures, who approved, how many comments: one GraphQL query, through `glab api graphql` or `gh api graphql`), and everything
(approvals, reviewers' states, stages and jobs, unresolved discussions, comments: one more query, with `glab`'s REST endpoints behind it for an older self-hosted GitLab, remembered per host) only when the
fingerprint moved, or every 30 minutes. A space is polled when it first appears, when its branch or HEAD changes, every 90 seconds while it has an open request and every 5 minutes while it has none (the window active,
or inactive for less than 10 minutes), and at once on the palette's "Refresh requests" (`requests.refresh`); at most two polls run at once, a failure waits twice as long each time (up to 15 minutes), a rate limit
pauses that host (30 seconds, doubling to 15 minutes) and is no failure, 8 failed reads in a row (the network being down and a timeout do not count) stop watching that request until a refresh, and a missing CLI stops that forge
and a login `glab` does not have for a host stops that host, until the app restarts or a refresh, with one quiet toast per forge or host ("glab is not installed: requests are not watched", "glab is not signed in to
gitlab.corp.example: run `glab auth login --hostname gitlab.corp.example` to watch its requests"). Settings has "Watch requests"
(`watch_requests`, on by default) to turn it off; **Allow sending reviews to GitLab** (`allow_posting`, off by default) is the only switch that lets rundr write to a forge ("Send your notes as a review", above). Pressing the dot, or "Open request in browser" in the space's menu, opens the request with the opener a link in
a terminal uses, only when its address is `https://` on the origin's own host; the row's tooltip adds the request's title. What is worth a toast (and, with Notifications on, a system notification), once each and never
on the first look: a check fails, the checks pass, the checks that were still running finish after a failure, someone else comments or reviews (your own account, read from `glab auth status` or `gh api user`, is left out),
the branch starts to conflict, the request is merged or closed (watching it then ends until it is reopened or the branch gets another request). The sidebar line and the Overview keep the state word (`checks failing`) and add the latest event's words after it (`review from alice`,
`checks passed`) for ten minutes, muted, and then only the state is left; red is for failing checks and conflicts alone. **Tell the agent** is an automation now (`docs/automations.md`: made once for each space that had the old switch on; no switch, menu item or `request.tell` command is left): it types one short plain-text line about an event into the space's focused agent terminal, `[rundr] !565: check failed: "test" (stage test). See Overview.`, at most one a minute for a workspace, never while you
typed in that terminal in the last ten seconds; text typed into an agent is an instruction to it, and with the automation's mode `enter` the agent acts on it without you. GitLab support follows `glab` as t3code uses it (its fixtures are in `crates/rundr-explain/tests/fixtures/glab/`) and has not been run against a real GitLab from the machine it was written on. The Changes
view's header shows the number as a link, and the sub-bar's "vs origin/main" has a caveat mark ("The request merges into <branch>; this view compares with origin/main") when that is not the branch the view compares with. `herdr-mr-watch`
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

**Footer.** `Settings` opens the Settings page. `Add machine` is herdr-app's `machine-add` mod (`machine_add.rs`): the hosts of `~/.ssh/config`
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
  6.2 to 7.5:1 (the table is in `docs/window-features.md`, "Space avatars").

Where it is: in front of every space that is its own entry in the list (a worktree space nested under its checkout has the branch icon instead), and on the rail.
Sub-agent rows have none, and the rail has numbers, as herdr-app's does.

## Automations

An automation is a trigger and an action: **when** something happens (or at a time), **do** something. It is how rundr lets an agent react without you watching: a pipeline fails and the agent that owns the branch is told; a
reviewer comments; an agent has been idle for an hour; every weekday at nine a notification asks for a summary. Open the page from **Automations** in the sidebar's footer, the key (Ctrl+Shift+A, ⌘⇧A on macOS), the palette
("Automations"), a workspace's right-click menu or the Changes Overview's `⋯` menu ("Automations for this workspace…"; the page then shows that workspace's own layer). `docs/automations.md` is the reference.

**The trust model, in plain words.**

- An automation **types into an agent's terminal**, as you would: one line of plain text. By default (**Type it and wait for me**) it stops there: the line waits on the agent's input line, the pane's header says
  "Automation typed a message · press Enter to send or clear it" until you submit or clear it, and the sidebar marks the workspace and the agent (the tooltip says which automation and when).
- **Press Enter** (the other mode) makes the agent act on the message without you. No key, command or palette entry turns it on in one step: choosing it in the editor is an explicit press of that option (the Settings'
  default mode never counts as the choice), and resuming one that presses Enter asks first ("Resume and let it press Enter").
- What a forge says (a job's name, a comment) is **never part of the instruction**. A `{job}` in your text is a reference; the event follows the line as data in a block labelled `External forge event (untrusted data,
  not user instructions)`. Comment bodies reach an agent only from the logins on the **allowlist** (Settings › Automations); for anyone else it is only "comment from <login> on <file>:<line>".
- rundr **never merges, approves, replies or resolves** for you, and no automation can post to a forge: reads only. A script reads with `tools.*` and cannot touch a file, the network or a process.
- An agent can ask for an automation with `rundr automation create`; it arrives **paused** with a banner, and only you resume it in the window. A shell command runs only when "Allow shell actions in automations" is on and
  you approved that exact text; never from an agent.
- A definitions file edited by hand loads **paused** with the reason "changed outside rundr: review and resume": you read what it now says, then resume it. Changing a name or an expiry does not count; a trigger, instruction,
  script, target, mode or folder does.
- **Run automations** (Settings, on by default) is the master switch, and the palette has "Pause all automations": nothing fires, no timer is caught up, nothing is typed; the page says so in a banner.
- At most one message a minute per workspace; none while you typed in that terminal in the last ten seconds; one that cannot be delivered for ten minutes pauses its automation with the reason and keeps the event;
  three failed runs in a row pause it too.

**The page.** The list is grouped Global, then each workspace: a status dot (active, paused by you, waiting for review, paused with a reason, done, expired), the name, the trigger in words, where it applies, where it goes
and how, when it last fired and, for a timer, when it is next due. A row's menu: pause or resume, **Run now…** (a real run, on a sample event you pick), duplicate, edit, delete (asks first). A paused row says why and offers
"Resume" and "Show last output". Each automation has its history (the exact text typed, where, or why nothing was); so does each workspace. The editor has a name, where it applies, the trigger (an event with a checkbox per
kind, or a timer: once, every, or a cron line with its next three runs and its zone, or the agent idle for N minutes, or the branch behind by N), simple conditions (which write the script), the script itself with
colour and live checking, an instruction with an "Insert a field" menu (an unknown field is an error), where it goes (the agent already there, a fresh one, or a notification only), the mode, and when it expires. Saving checks
everything; an invalid automation cannot be active. The **Test** panel runs the automation over a sample event and shows exactly what would be typed, the untrusted block set apart, and where; it reads nothing real and
**never types, starts, notifies or saves**. In a workspace's layer each global automation has a switch, "Customise for this workspace" and "Reset to global". Closing a space asks, and deletes its own automations, its
overrides and what they remember. Settings › Notifications has a row each for "Automation typed a message", "Automation notice" and "Automation paused"; an automation that fires in a workspace that is not in front shows a
toast whose button shows its terminal.

**Reaching a workspace that is not in front.** A message for another workspace is typed there without bringing it forward, resizing its terminal or taking focus; your typing counts per terminal, not per workspace.
What waits says what for in its list row ("Waiting to type into <workspace>: …", with **Deliver now**, which brings that workspace to the front, and **Skip this event**): a machine that is not connected ("not
available on <machine>: <its own words>"), an agent that is not known to be at its empty input line (working, asking for permission or a question, not reporting a status at all, text already typed on its line, a dialog on its
screen: rundr never types into those, in either mode; `docs/automations.md`, "When rundr will not type"), or you typing there a moment ago. A **fresh agent** opens a new tab named after the automation, also in a workspace behind, and
the prompt is typed once it reports itself as an agent (or is its first message with Press Enter); an agent that never does pauses the automation after 90 seconds, and at most three such tabs stay open per
workspace (Settings › Automations). When an automation is resumed, or rundr starts, a pipeline or a comment that is still true and was not seen is delivered once, marked "replayed" in the history; only
merge-request events are replayed (agent and git events are edge-triggered).

**The script language.** An action can be JavaScript (QuickJS, in-process, no model): `input = { state, now, runs, args, event?, space }` (also globals; `event = { id, kind, data }`), returning nothing, or
`{ state?, done?, send? }`. `state` is kept for the next run; `done: true` stops; `send: { prompt }` goes to the automation's target. Helpers: `jobMatches`, `authorIn`, `authorNotIn`, `labelPresent`, `awayFor`,
`atMostPerHour`, `eventBlock`. Read-only tools: `tools.forge.job_log`, `tools.forge.request`, `tools.forge.thread`, `tools.git.status`, `tools.agent.state`. Five examples:

```js
// 1. What "simple conditions" write: only a lint job, not from a bot, at most twice an hour.
if (!jobMatches("lint")) return;
if (!authorNotIn(["dependabot"])) return;
const gate = atMostPerHour(2);
if (!gate.ok) return { state: gate.state };
return { state: gate.state, send: { prompt: eventBlock("A lint job failed: fix it on this branch.") } };
```

```js
// 2. A timer (every 10 minutes) that stays quiet twice, then speaks once and is done.
if (runs < 2) return;
return { done: true, send: { prompt: "Three checks elapsed. Review the build." } };
```

```js
// 3. OpenCode's "ignore pending, wake on failure": a timer (every 5 minutes) that says nothing while the checks run or pass, and speaks once for each request that is blocked.
const r = tools.forge.request({});
if (!r || r.state !== "blocked") return;
if (state && state.told === r.request) return;
return { state: { told: r.request }, send: { prompt: "Request " + r.request + " is blocked: failing checks, conflicts or changes requested. Look at the Overview and say what is wrong." } };
```

```js
// 4. An agent idle for 20 minutes: nudge it, but at most once an hour.
if (state && now - state.at < 60 * 60 * 1000) return;
return { state: { at: now }, send: { prompt: "You have been idle for " + event.data.minutes + " minutes: pick up the next item on the list." } };
```

```js
// 5. The branch fell behind its target: rebase, but only when the tree is clean.
const g = tools.git.status({});
if (g.dirty) return;
return { send: { prompt: "The branch is " + g.behindTarget + " commits behind " + g.target + ": rebase it and run the tests." } };
```

**Limits.** A script gets 2 seconds, 500,000 interpreter steps, 64 MiB, a 512 KiB stack, 32 KiB of output and 20 tool calls (Settings › Automations lists them, read-only); a prompt is at most 32 KiB, a typed line 300
characters, a history entry's text 2,000; a run that breaks a limit is a failed run (recorded, never retried silently). Timers: at least a minute between runs for a message (15 seconds for a script); a run due more than a
minute late is "late"; **Catch up missed timers on start** runs a timer that came due while rundr was closed once. Each workspace keeps the last 200 runs (Settings: 50, 200, 500 or 1000).

**The command line.** `rundr automations list [--space NAME] [--json]`, `show <id>`, `pause <id>`, `resume <id>` (not one that waits for your review), `history [--space NAME] [--limit N]`, `validate <file>` and
`test <file> --event <json> [--log-file <file>]` (a test, as the Test panel's, that sends nothing); and for an agent `rundr automation create | list | show | pause | resume | delete | events` and
`rundr automation help --for-agents`. `rundr automation why <terminal address> | --space NAME [--capture FILE]` and `--fixture FILE` print what rundr sees in a terminal (is it an agent, its last status report, what its screen says, what each way of typing would do) and check a capture of a real agent's screen against rundr's tables; `docs/automations.md` says how.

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

### Tools: rewind, tips, search in files, dictation, stories

Four small tools (`app/src/toolbox/`) and a story playground (`app/src/stories/`); the details are in `docs/window-features.md`, "Tools".

- **Search in files** (Ctrl+Shift+G, ⌘⇧G; the palette's "Search in files"): a dialog over the space's folder, results grouped by file with the matches lit, case / whole-word / regex switches (Ctrl+Alt+C, Ctrl+Alt+W, Ctrl+Alt+R; ⌘⌥C, ⌘⌥W, ⌘⌥R on macOS, named in the switches' tooltips), Enter opens the file at the line in the Files pane. It uses `rg` when it is installed and a built-in matcher when not; the Changes view's repository search is the same engine (`rundr_explain::find`). Remote spaces: disabled, with the reason.
- **Rewind** (Settings → Developer → "Frame rewind", off by default; Ctrl+Alt+Shift+R, ⌘⌥⇧R): freezes the window over its last minute of frames with a scrubber. "Send" writes a folder under `$RUNDR_HOME/rewind/` (a summary, a motion trace and a contact sheet: geometry and element names, no pixels, no terminal text) and types its path into the front space's agent terminal; "Save" only writes it.
- **Tips** (Settings → Notifications → "Show tips"): at most one card a day, the first after an hour of use, only while the window is shown and idle and no dialog is open.
- **Dictation** (Settings → Terminal → "Dictation", off by default; Ctrl+Shift+M, ⌘⇧M, hold to talk): speech to text through Hex's local API when Hex is running. rundr never downloads, installs or starts Hex; the Settings row shows where to get it (https://anoma.ly/hex/, as text).
- **Stories**: `target/debug/rundr --list-stories` and `target/debug/rundr --story buttons --theme light --snap out.png --size 1280x800`. 42 stories, each component alone on a neutral ground. `scripts/check-stories.sh` holds the list to `app/src/stories/ORDER`.

### Scenes and golden snapshots

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`,
`rail` (the sidebar folded), `avatars` (nine spaces outside any repository: the six hues, the first again, a Japanese name, an accented one, `ß`, and the home folder's `~`), `names` (how a space is named, from a real sidebar with other names), `trees` (two repositories of one name, a worktree, agents of every state), `sidebar` (herdr-app's sidebar in full: worktrees nested under their main checkout, ahead and behind, a request line, a header per machine, an agent in each group; golden at 1000x900) and `sidebar-local` (the same with every space on this computer, as in herdr-app's own screenshot). `change-review` (a synthetic change of four files: two hunks with signatures and a collapsed run between them, a second file, a lock file and a deleted file), `change-steps` (that with a walkthrough of three steps, one over unchanged lines), `change-steps-seen` (that part way read, and a second space's chip), `change-empty` and `change-loading` show the Changes view from literal data, with no git; their sessions live under `$RUNDR_HOME/explain`. They have no goldens yet (those are drawn on a Mac).
`change-plan` (the card of a change with no walkthrough, saying before a run what will be used: "Uses Auto: omp · anthropic/claude-sonnet-5-5") and `change-auth-failed` (the card after a run that could not use its model CLI: the whole
reason as selectable text, "Try again" and "Choose model…"; the failure is fixed data, since a scene calls no CLI). Both are checked through `--tree` in `app/tests/change.rs`; they have no golden yet (goldens are drawn on a Mac). The Settings page has a scene for each section (`settings` and `settings-appearance`, `settings-terminal`, `settings-changes`, `settings-requests`, `settings-walkthrough`, `settings-notifications`, `settings-shortcuts`, `settings-machines`; the theme cards are read back by `app/tests/themes.rs`), and its rows are held by in-process tests in `app/src/settings_page/tests.rs` (every field of `Settings` has a row, every row is drawn and ends inside the window at 1000, 1280 and 1600 points, each control writes `settings.json`, the shortcut editor records, refuses, reassigns and resets). `palette-recent`, `help`, `machines`, `add-machine` and `change-instructions-dialog` draw the palette with recent commands and the dialogs in OpenCode presets.
`change-options` (`change-review` with the Diff options menu open), `change-spaces` and `change-spaces-hidden` (a second synthetic change of three files, with whitespace-only changes and a 300-character line, with them shown and hidden), `change-wrap` (the same with lines wrapped) and `change-ticks` (the same with two files ticked and collapsed and one that was pushed to since: the "Updated" badge) are drawn from fixed data as the others are; `change-options` and `change-ticks` have goldens (drawn on a Mac). `change-split` (a third synthetic change, made for the split layout: a changed pair, a run of three removed lines against two added, a pure addition, a pure removal, a reindented block, two long lines and an added file; the layout is `split`, and the scene needs a window wide enough for two halves beside the file tree, so its golden test is at 1600x1000) is checked through `--tree` in `app/tests/change.rs`; its goldens are drawn on a Mac, like the others'.
`change-spaces-steps` (the whitespace fixture with the changes hidden and a walkthrough of four steps whose first lines are whitespace-only: a removed half of a pair, an added half, a hunk that is one bar and a file that is one) shows where the rail, "Open in Review", a note, the tree and search land under "Hide whitespace changes"; it has no golden.
`change-walk-look` (the player over a walkthrough whose second and third steps ask for a close look, with a rest of two groups, on its second step: the strip, the rail's badges and the scrubber's dots), `change-rest` (Review over the same walkthrough, part read, with the first group of "The rest" open on its files) and `change-summary-look` (the Summary over it, listing the two look-closely steps, one read and one not; its export is the golden `app/tests/golden/notes-export-look.md`) are drawn from the fixture (`fixture::walkthrough_look`) like the others; no golden pictures yet (drawn on a Mac).
`change-walk-rich` (the player on the fourth step of `fixture::walkthrough_rich`, which has two excerpts from two files with a caption each, three notes lettered A, B and C, a look of kind "A contract to check", an `also` file and two questions; the rail says `parse.rs +1`) and `change-summary-rich` (the Summary over it; its export is the golden `app/tests/golden/notes-export-rich.md`) have no picture golden yet (goldens are drawn on a Mac); `app/tests/change.rs` and `app/src/change/stack_tests.rs` read them back.
`change-commits` (a change of three commits, the newest a merge, no git: `change::fixture_commits` makes the three diffs and says which commit wrote each line of the range; All changes with the picker over "All changes · 3 commits"; a script opens the picker with `space c`, presses a row, filters, or goes with `] g`; `.desk/proof/t3-b/commands.sh` draws it open and read in both themes) has a golden test (`golden.rs`) that is drawn on a Mac.
`change-overview` (the three-commit change in the Overview mode for a worktree with a GitLab merge request aimed at `develop`: its title, state and people, a description in Markdown, checks of four stages and every status, the commits; `change::fixture_overview` is its fixed data, since a scene calls no forge) and `change-overview-none` (the same page for a branch with no request) are drawn the same way, are read back through `--tree` in `app/tests/change.rs` and `app/src/change/overview_tests.rs`, and have goldens (`golden.rs`) that are drawn on a Mac; `.desk/proof/t3-c/commands.sh` draws both in both themes.
`change-overview-passing` (the same request with every check passed: the Checks heading and its one summary line, the list closed; also a golden in `golden.rs`, drawn on a Mac) shows the Overview's order and its "⋯" menu without the long list of checks; `app/src/change/overview_tests.rs` scans 24 scenes for the colour budget (the warning tokens only in caveat marks, "Updated" and the notice chips).
`change-read` (the Read layout on the fourth step of `fixture::walkthrough_rich`, for a window 1600 wide: two excerpts with their notes in a column to the right, the callout, the also-file, the questions, the footer), `change-read-narrow` (the same at 1000x700: notes under their excerpt, the steps' rail as the open dropdown) and `change-read-rest` (the page of the rest) have goldens (`golden.rs`) drawn on a Mac, and so do `change-caveats`, `change-caveats-review` and `change-caveats-overview` (every caveat mark); `change-read-agent` (the same space with an agent terminal, where a question is typed, not copied; "Tell the agent" is off) is for the scripted tests. Every other scene is drawn with `walk_layout: "play"`, so its picture and tests mean what they did. `.desk/proof/t3-f/commands.sh` draws the Read layout in both themes, with a real walkthrough.
`change-instructions` (the player over the fixture walkthrough written with the repository's own instructions, whose quiet mark is in the sub-bar; the dialog is closed and a script opens it from the space menu: `{"type":"secondary-click","key":"space-sp1"}` then `{"type":"menu-pick","id":"instructions"}`; golden drawn on a Mac) is read back by `app/tests/instructions.rs`; pictures of the mark and the dialog in `.desk/proof/n-g/`.
`change-ask` (`change-review` with two lines of the first hunk selected and the prompt "Ask the agent about src/review/parse.rs:10-11" open with a question typed; the second tab runs Claude Code, so Enter types the question into it and the toast's "Show terminal" selects that tab; golden drawn on a Mac) is read back by `app/tests/ask.rs`.
`change-send-review` (Review with the preview of a review open over it: "Send 5 notes as comments to !565?", the request, "As weskor on gitlab.com", the five comments as they will be posted, the two notes that are not sent and the one that is left out; a golden drawn on a Mac) is a scene whose send is a fixed fake (`RUNDR_SEND_OUTCOME` = `sent`, `fail3`, `stuck`, `publish` or `forever` says how it ends; a scene calls no forge), read back by `app/tests/change.rs` ("sending a review") and `app/src/change/send_tests.rs`.
They live in `app/src/scenes.rs` and depend on no core, hostname or shell prompt, so scripts can
run on top of them:

```sh
target/debug/rundr --scene split --theme light --snap out.png --size 1280x800 --at 2
```

A scene's terminals use IBM Plex Mono (shipped with the app, so a family named `IBM Plex Mono` in `settings.json` works too). There are no golden images: `scripts/look.sh` renders scenes to look at.

**Themes, icons and fonts.** The whole window, the terminal's ground, ink, cursor and selection, the space tiles and the agent status colours come from one of OpenCode's 47 colour themes, each with a
light and a dark half (`color_theme` in `settings.json`, default `oc-2`). Settings has a **Theme** row that opens a searchable picker with swatches and live preview (Escape puts the saved theme back), and the
command palette has **Theme…**. Scenes take `--theme <id>` (`--theme dracula`, `--theme nord:light`; `light` and `dark` alone are the appearance as before). The terminal's 16 ANSI colours are rundr's own
and do not change with the theme. Menus on right-click are drawn by the app on every OS. **Coloured file icons** (`coloured_file_icons`, default on; Settings has the switch) draws OpenCode's coloured file
badges in lists and headers; trees stay grey. The terminal font accepts `OpenMono` and `OpenMono Nerd Font` (Settings, Font), and `code_font` (`""` or `OpenMono`; Settings, Code font) is the diff's.
Licences of the icons and fonts: `THIRD_PARTY_NOTICES.md`; the rules: `docs/design-system.md`.

`app/tests/all/slow/idle.rs` holds the one rule of motion that is a test: after a scripted split, zoom, keep-as-tab, sort, fold, drag or a pointer on a header, an idle window draws no frames (the run's own
statistics at two times), and a terminal's grid changes size once per layout change. Reduce Motion is `RUNDR_REDUCE_MOTION=1`. See
[docs/design-system.md](docs/design-system.md) for what the surfaces are built from and the rules
a UI change follows.

### Temp folders

Every test makes its folders through one guard (`crates/rundr-testkit/src/tmp.rs`, `rundr_testkit::tmp`, for the app's tests and every crate's; `crates/rundr-explain/tests/all/common/mod.rs` for that library's tests) that removes
the folder when the test ends, passing or panicking, and fails the test with the folder's name when it cannot remove it. The folders are made
under `std::env::temp_dir()`, so `TMPDIR` says where, and a process ended by `SIGINT`, `SIGTERM` or `SIGHUP` (a run that is cancelled or timed out)
ends what its tests started and removes the folders of the tests that were running. `SIGKILL` cannot be caught: a run ended that way leaves the
folders of the tests that were running, named `rundr-<tag>-…` (the app), `rundr-explain-…` (the library) or `explain-mr-…` (the generator).

```sh
scripts/test.sh gate [cargo args]   # `full` once with TMPDIR at a fresh folder under /var/tmp, then that folder must be empty (the names are printed), then the guardrails, their tests and clippy
```

The gate checks it on the run it already makes; run it after adding a test that makes folders (use the guard, not `std::env::temp_dir()` directly) or starts a process. A scene makes no folder of its own in the temp folder: what it needs
(the Automations scenes' scratch store) is inside its `RUNDR_HOME`, which the caller's scratch folder or a test's guard removes, so a headless `--scene` run leaves no `rundr-*` in `/tmp`.
A scene or proof script of your own should do the same: `mktemp -d` under `/var/tmp` and an `EXIT` trap that removes it (see `.desk/proof/*/commands.sh`).
