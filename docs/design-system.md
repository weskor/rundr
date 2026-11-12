# rundr design system

rundr is drawn with [rune](https://github.com/anomalyco/rune) in OpenCode's design language:

- **`rune-kit`** has the components: `Button`, `IconButton`, `Dialog`, `Toast`, `TabStrip`,
  `SidebarRow`, `SidebarHeader`, `TextInput`, `Switch`, `SegmentedControl`, `Keybind`, `Tooltip`
  and the rest.
- **`rune-theme-opencode`** has every token: `rune_theme_opencode::kit(dark)` gives colours
  (`k.c.*`), type (`k.ty.*`), radii (`k.radius.*`), elevation (`k.elevation.*`) and motion
  (`k.motion.*`). rundr follows the system appearance unless the settings force one, so every
  surface has a light and a dark look.

The look comes from the kit. What rundr adds is its information (spaces, agents, panes) and the
terminal itself, whose colours are the terminal palettes in `app/src/theme.rs`.

## Surfaces

| Surface | Built from | Where |
|---|---|---|
| Window frame | herdr-app's arrangement: the sidebar is the whole left side, full window height; right of it a column of the tab strip over the panes. The band (44 pt at zoom 1, `titlebar::band`) is shared by the sidebar's top strip and the tab strip, and both are `.window_drag()` regions (buttons in them keep their presses). The macOS traffic lights sit over the sidebar's top strip; `titlebar::lights` is what rune reports (`ChromeInsets::leading`, 0 in full screen and off macOS), divided by the zoom, and `Rundr::sidebar_width` makes a rail at least as wide as they are (`state::rail_width`: lights + 4, so 80). The tab strip clears whatever the sidebar's width leaves of them (`titlebar::tabs_room`: nothing now; all of them for a sidebar that is not there). Windows' caption buttons are the tab strip's trailing inset (`WindowTitlebar::from_insets`) | `views/mod.rs`, `views/titlebar.rs`, `views/sidebar.rs` |
| Titlebar tab strip | kit `WindowTitlebar`, `TabStrip`; `IconButton`s for new tab, palette, machines, settings | `views/titlebar.rs` |
| Sidebar top strip | a `.window_drag()` row of the band's height with the sidebar toggle (`IconButton`, `sidebar-toggle`) at its trailing edge; on a rail under the traffic lights it is bare (they fill it) and the toggle is in the head row beside New space | `views/sidebar.rs` |
| Sidebar tree | one list of projects (`views/sidebar.rs`, structure and naming in `tree.rs`), nothing in it folds except a remote machine's group: a rundr header per project (its avatar, its name, the lead's status word, a bordered `may merge` mark while the project's lead may merge, `Button` Start, the status mark; the whole row presses to open the lead; a tooltip carries the full name), kit `SidebarRow`s for checkouts, one line each at `ROW_HEIGHT` (the branch icon in the row's `avatar` slot; the branch; trailing, a faint name where no header gives it, the review state's word, or `error` in the danger colour when the fetch failed; the agent's mark in the status slot, always reserved so words and marks line up in two columns; the request's facts, the full error and the agent's age are the row's tooltip), sub-agent rows with tree lines, a space's further agents as `ROW_HEIGHT` rows (two levels in from the row, where its name starts), `SidebarHeader` for a machine; the review state's word is `review::word_ink` (the state's colour while it reads at 4.5:1 on `bg_deep`, else `text_base`: the warning colour does not on paper). Spaces outside any repository are rows of their own with their avatar, level with the headers (no Other header). Depth is the row's `depth` (header 0, rows 1, a space's further agents and sub-agents 3, an outside or flat-list space 0). A header's avatar sits where its name starts at 38 pt (avatar slot at 16, 22 pt to the name) and a row's name at 54 pt: one column. The sort and review tools are `IconButton`s in the head and appear only when there is something to sort or review | `views/sidebar.rs`, `tree.rs` |
| Project name | the name of the space the project is named after (the main checkout's if it has a given name, else the first named space of the project in the model's order; never a work item's or a lead's space), else the repository folder's; two projects called the same say their repository folder, or the folder it is in, in parentheses (`tree::build`, `Group::name` / `label`). Everything shown to the person uses it (header, board lanes and tokens, memory and project-settings titles, the lead's space `Lead · <name>`); folder slugs, labels and `work.json` use the repository's own name | `tree.rs`, `lead.rs` (`project_label`) |
| Space avatar | herdr-app's: an 18 pt square, `radius` 5, in the space's colour with the first letter of its name (10.5 pt, 700, `k.c.black`), in a 16 pt slot (so 1 pt overhangs each side): in front of every project header (the colour of the space it is named after, the letter of the name the header shows) and of every space that is an entry of its own (outside a repository, a machine's, the flat view's); not on rows under a header (they carry the branch icon), sub-agent rows or the rail. With no space to take it from (a project with only a lead folder or work items) it has a hue of its own from the same six, `tree::tone(id)`: `PALETTE[low32(FNV-1a-64(id)) mod 6]` over the repository's id (its canonical common git directory, the identity the keys use, never the display name), the same on every build, restart and machine for one repository path and kept nowhere (not in `space-colors.json`); in the urgency view a row with no space takes its project's colour and the first letter of its own label. Every avatar slot is a filled, lettered tile. The colour and letter rules are `space_colors.rs`, the hues `theme::SPACE_MARKS` | `views/sidebar.rs` (`tile`, `avatar_of`, `project_avatar`, `project_colour`), `tree.rs` (`tone`), `space_colors.rs`, `theme.rs` |
| Worktree icon | herdr-app's `branch.svg` shape (three nodes, a line and a curve): rundr's own `icons::BRANCH`, 14 pt drawn on 14 units (circles of radius 1 on pixel centres, the line on a pixel column) so it is crisp at scale 1 (`icons::tests::the_worktree_icon_is_crisp_…`); in the kit's row icon colour (`icon_muted`, `icon_base` on the shown row) | `icons.rs`, `views/sidebar.rs` (`branch_mark`) |
| Terminal panes | rundr's frame and header (the kit has no pane header); `IconButton`s for zoom and close; the grid is `rundr-term` | `views/main_area.rs` |
| Palette | a rundr list over the kit's `TextInput` and `Keybind`; scoring and entries are rundr's | `views/palette.rs` |
| Peek overlay | a rundr surface (a header and a live terminal); the kit has no such surface | `views/overlays.rs` |
| Review board | a flow diagram, a rundr surface like the peek (the kit has no board): a lane per project (`layer_02`, `border_weak`, `radius.lg`) drawn with rune's `canvas` (strokes and arrowheads in `border_strong`, the exit dashed) under absolutely placed kit-styled parts: the lead's node (`layer_03`, `radius.md`), station labels (`layer_03` pills with the state's mark, name and count), and a token per work item (`layer_01`, `border_weak`, `radius.sm`, a 3 pt edge in the state's `tone`, the worker's mark, a `COMMENT` or `CIRCLE_XMARK` glyph in `warning`/`danger`, a `danger` mark for a failed fetch). The detail is a strip under the lanes (`surface_base`) with `Button`s (`Neutral`; Merge… `Contrast`: it is the one thing the strip asks). Geometry and trips are `flow.rs` (pure, tested); the view is `views/board.rs`. All sizes are multiples of the kit's `ROW_HEIGHT` (28: a token), `INDENT` (16: lane padding) and the 4 pt gap | `views/board.rs`, `flow.rs` |
| Review surface of a work item | a large surface in the board's style (card on `layer_01`, `radius.lg`, `elevation.overlay`, anchored from the top): a head on `surface_base` (branch, the state's `tone` chip, request, what is compared with what, checks and approvals, `Button`s Go to worker / Open request / Merge… `Contrast` only when ready, `IconButton` Refresh and Close, the threads line with `IconButton`s next/previous), the changed files as the kit's `Tree` over a `FileTree` model (`TreeItem::file(..).changes(..)`, `badge` A/D/R and, for a file with no patch, the reason in a word (`too big`, `not read`, `nested repo`, `unreadable`, `binary`, `no patch`), `dot` in `warning` for unresolved threads) and the kit's `diff::DiffView` (unified or split in a `SegmentedControl`, syntax colours, folds that open, annotations built as `layer_01` cards with `Markdown`, line selection); a composer strip (kit `TextInput`, `Button`s Send to worker `Contrast` and Cancel) under the diff while lines are selected. Every word that takes a state's colour (the chip on its tint, the threads count, errors, the sent note, the thread cards' "unresolved") goes through `review::ink_on`: the state's colour while it reads at 4.5:1 on what it sits on, else `text_base` (the warning colour is 2.3:1 on paper; the test `every_state_coloured_word_of_the_review_surface_reads_on_its_own_background` measures both themes). Nothing is drawn by hand | `views/item.rs`, `item_review.rs` |
| Lead memory | the board's card with a list (`SidebarRow`s, groups in `text_faint`) and the kit's `Markdown`, read-only; "Open in editor" only where the core says an editor is set | `views/memory.rs`, `memory.rs` |
| Dialogs: keys, machines, confirm, rename, project settings | kit `Dialog`; the project settings dialog is built like the Settings window's rows: label left, `SegmentedControl` (Global / explicit) or `TextInput` right, a `small` `text_muted` caption saying which setting is in force; the base branch is committed on Enter, blur or close, not per key | `views/overlays.rs`, `views/project.rs` |
| Toasts (at most 3, the ones the stack draws) | kit `Toast`, `ToastRegion` and `ToastStack`; the stack's layout is rundr's (`views/toasts.rs`), its queue and timers are `toasts.rs` | `toasts.rs`, `views/toasts.rs` |
| Settings window | kit `SegmentedControl`, `Switch`, `TextInput`, `IconButton`, `Button` | `settings_window.rs` |

## Rules

1. **Kit tokens only.** Colours, type, radii, spacing, elevation and motion come from the kit:
   `k.c.*`, `k.ty.*`, `k.radius.*`, `k.elevation.*`, `k.motion.*`. No colour literal outside
   `app/src/theme.rs`, which holds the terminal palettes, the agent status colours and the space
   avatar hues. The raw numbers left in views are layout metrics: row heights, widths, gaps.
2. **Kit components first.** Build by hand only what the kit lacks: the pane frame and header,
   the palette's list, the peek surface, the agent status mark, the toast stack's layout. When a
   kit component fits and rundr has its own, delete rundr's.
3. **One accent per screen.** `ButtonVariant::Contrast` marks the one thing a screen asks of
   the person (New space on the empty window). `ButtonVariant::Danger` is for destructive
   confirmations (Close space) and carries the action's name, not "OK". Status colours
   (`needs you`, `working`) are states, not actions.
4. **Hover is instant, and set once.** The window's root carries
   `.hover_motion_within(Anim::INSTANT, Anim::INSTANT)`, as does the settings window's, so
   every hover below it, kit controls and popups included, switches with no fade either way.
   Never give an element its own `hover_motion`.
5. **Motion uses one set of springs.** The kit's `k.motion.control` (state changes),
   `k.motion.overlay` (things opening and closing) and `k.motion.disclosure` (folds, and layout
   that moves: the sidebar and its lists, the pane frames). A modal enters and leaves with
   `views::modal_transition` (scaled from 0.96 with a fade) on `k.motion.overlay`, its scrim fades
   on the same spring, and the kit's `Toast` and `Dialog` bring their own. A whole screen
   replacing another (connecting, the window, why it failed) uses `views::presence`: a 1.5 pt blur
   and a fade on the overlay spring. **Reduce Motion** is rune's: transitions turn into fades and
   layout springs land at once, so nothing here checks for it; do not add a motion that bypasses
   rune's (no hand-run timers for movement). Define a motion or shadow constant only once
   something uses it. What moves, and how:

   | What | How |
   |---|---|
   | Tree rows (new, gone, a machine's group folded away, re-sorted by the urgency view) | list on `.motion(disclosure)` (neighbours slide), rows fade on `control` (`sidebar::present`); a row's status mark and review word change colour on the control spring (`colours_on_control`); a machine's fold is the same list motion (a leaving row fades where it was while the rows below slide up). Projects and Other do not fold |
   | Sidebar width (toggle, resize), the tab strip and panes beside it | the body's `.motion(disclosure)` (the sidebar, the work column with the tab strip and the panes, all in that one row); a drag's own moves are instant |
   | Titlebar tabs | the kit `TabStrip`'s own motion; its tabs carry `matched("tab-<id>")` for the peek to land in |
   | Pane frames: split, close, move, swap, zoom | `El::matched("term:<address>")` + `matched_crop()` on the frame, on `disclosure` (below) |
   | Work item changing station on the board (a state change) | **A trip.** The renderer traces what the app draws: `canvas` strokes on the lane's route polyline, trimmed by `live_trim` bound to a linear `Tween` (render-time, no frame is stepped by the app): a *spark* (a capsule, 26 pt, round caps, 8 wide) runs from `[0, ε]` to `[1, 1]` so it shrinks into where it arrives; a *lit line* (2.5 wide, and a wide faint glow) grows `[0,0]→[0,1]` behind it and fades on a `live_opacity` Tween (twice the trip's time). The trip is 0.32 s per line (0.45 to 1.3 s). The route is over the lines the diagram draws (the fix loop's out and back are two lines; ready → in review backs along the line; a new item starts at its lead's node), under the stations' labels (it passes behind a label). The token is keyed `token-<id>@<station>`: the old one fades out (`Transition::opacity` on the control spring) where it was, the new one mounts at the new station with `enter_delay` = 0.88 × the trip and fades and scales in (0.9 → 1). Tokens below slide up on `.motion(disclosure)`. News to the lead is a second trip along the same lines to the lead's node in `text_accent`, started when the move has arrived (the poll hook's `Tx::wake_at` on the window's clock). Trips end by themselves (the spark has shrunk to nothing, the glow is at 0) and are dropped from the view once over, so the window draws nothing at rest. Reduce Motion (`cx.is_reduced_motion()`): no trip is drawn and no token waits |
   | Review surface opening and closing; a file picked in its tree | the surface is a modal card on `overlay` like the board; the diff scrolls to the file with the kit's own `scroll_to_file` motion; the composer strip fades and grows on `control`/`disclosure`; threads open under their lines with the kit's annotation rows; nothing animates at rest; Reduce Motion lands the scroll at once |
   | Peek ↔ its pane, peek → a kept tab | the same `term:<address>` id on the peek card (`overlay`); the pane leaves a hole while it is peeked; the card is `matched("tab-<id>")` while kept |
   | Palette list while typing | the palette card's `.motion(control)`, and `tx.animated()` on a change of the text |
   | Drop preview while dragging a pane | `.motion(control)`; the drag's moves are instant, a change of target is `tx.animated()` |
   | Pane grip (2×3 dots) | `group_opacity`: instant on hover, as rule 4 says |

   **A terminal's grid changes once.** `terminal_view`'s `on_layout` reports where layout puts
   the view, never a frame of its spring, so the grid is fitted once to the landed size and
   the program gets one SIGWINCH. While the frame flies, `matched_crop` draws it at its landed
   size, cropped to the moving rect (scale 1); the compositor never refits to a drawn scale
   (`Terminal::drawn_scaled` draws the background alone if something scales the view). A new
   motion over a terminal keeps this: use `matched_crop`, not the default cover scale.
6. **Floating surfaces are raised, not outlined.** The palette, dialogs, the peek, toasts and the
   pane drop preview take a shadow from `k.elevation.*` (`overlay` for what covers the window,
   `floating` for what sits on it) through `views::elevate`; surfaces fill with `k.c.layer_01`
   (the kit's `Dialog` and `Toast` do both themselves). A 1px border is not elevation.
7. **Every icon button has a tooltip**: its label, and, where the live keymap binds the command,
   the key as keycaps. `views::tip(button, label)` is the label alone (the Settings window, which
   has no keymap); `views::tip_keys(&s.keymap, button, label, action)` adds the keycaps. A
   button whose key acts on something else than the button's own target shows the label only:
   the pane header's zoom and close show their keys on the focused pane's header, since the
   bindings act on the focused pane. The window sets the tooltip look once (`views::tooltips`).
8. **Copy.** Sentence case for every label, button, title and tooltip ("New space", "Close
   pane"). Proper nouns keep their capitals (rundr, herdr-core, Claude Code). One character for
   an ellipsis, `…`, for progress ("Attaching…") and for choices that open a further step. Name
   the action on a confirm button ("Close space"), never "OK" or "Yes".
9. **Native menus stay native.** Right-click menus (space, tab, agent, terminal, review item) are rune
   pop-up menus (`tx.popup_menu`), so they look like the platform's and `menu-pick` scripts
   drive them. Use the kit's `Menu` only for a menu drawn inside the window.
10. **Verify by looking.** Every UI change is checked with snapshots in light and dark: render
    the affected scenes (below), read the PNGs, and rewrite the goldens only for a change you
    meant.

## Verification

Scenes are synthetic states in `app/src/scenes.rs`: they build the model, the core's records
and the terminal contents from fixed values, so they need no core and show no hostname or
prompt. `--scene` starts the window from one instead of connecting.

```sh
export RUNDR_HOME=$(mktemp -d) RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1   # a scene reads and writes nothing in your own home
cargo build -p rundr
target/debug/rundr --list-scenes
for theme in dark light; do
  target/debug/rundr --scene split --theme $theme --snap /tmp/rundr-split-$theme.png --size 1280x800 --at 2
done
# Scripted input on top of a scene: hover a button, open a dialog, press a key.
target/debug/rundr --scene split --script ev.json --snap out.png --tree out.json --size 1280x800 --at 2
```

The golden tests render every scene in both appearances and compare them with
`app/tests/golden/` (12 levels per channel, at most 200 pixels beyond that). A scene's terminals
use IBM Plex Mono, which the app ships, so the machine's fonts don't matter:

```sh
cargo test -p rundr --test golden
RUNDR_UPDATE_GOLDENS=1 cargo test -p rundr --test golden   # after an intended visual change
```

### Motion

`app/tests/motion.rs` runs scenes with a script and stops at fixed times (`--at`), reading
presented rects and opacities from `--tree` and the statistics rune and the terminals print:
the grid-size changes during a split and a zoom, animation reaching rest (`at-rest frames`, "the
window draws none"), and Reduce Motion (`RUNDR_REDUCE_MOTION=1` forces rune's flag, which the
window otherwise takes from the system). A scene has no core, so a split in one starts a
terminal that is only a name. To look at a flight, write PNGs at times inside it, in both themes:

```sh
target/debug/rundr --scene split --script zoom.json --theme light --snap out.png --size 1000x640 --at 0.6
```

Goldens are drawn on macOS (text and blending differ elsewhere), so the tests skip on other
systems. Look at every changed image and commit it with the change that caused it. The `review`
and `board` goldens are listed in `tests/golden.rs` and are made on a Mac with
`RUNDR_UPDATE_GOLDENS=1`.

### Crisp at scale 1

A Mac without a Retina display draws the window at scale 1, where a stroke that is not on whole pixels is a soft grey line. Three things keep
the app crisp there (each has tests, and `--scale 1` and `--scale 2` renders to look at):

- **Terminal text** is thickened like rune's own text (`rundr-term/src/smooth.rs`; `settings.json`'s `terminal_smoothing`, default `auto`).
  Sprites (box drawing, blocks, powerline) and emoji are not. Vertical hinting was measured and left out (the module's comment has the numbers).
- **Icons** have strokes on half units: a one-unit line centred on a whole unit covers half of two pixels at scale 1. rune's kit and the
  opencode theme draw sixteen of the icons the app shows that way, so `app/src/icons.rs` carries the app's own drawing of each (same shape and stroke
  width; `icons::install` hands them to rune's icon swap, which draws them wherever the original is asked for). An icon belongs there when its ridge
  share at scale 1 (the share of ink in pixels at the stroke's full coverage) is under 0.40; the `icons` tests measure every icon the app shows, keep
  the others (0.46 to 0.98) as rune draws them, and fail when rune fixes one of the sixteen (delete the copy then).
  A new icon is drawn on half units, 45 degree strokes through pixel centres, circles with whole extremes.
- **Surfaces the window centres** (the board, a work item's review, the memory view, the peek) have whole-point margins (`views::centred`): a
  percentage of the window starts on a fraction of a point and everything inside draws soft.

### The window around the sidebar, and traffic lights

The sidebar spans the window top to bottom and the tab strip starts at its right edge (`app/src/views/window_tests.rs`
draws a scene in process and checks that open, as a rail and with the lights, at three window sizes, and that the
top strips drag, double-press and let their buttons press). The traffic lights are macOS-only. A headless run can
lay out as macOS does and paint them: `RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene projects --chrome --snap out.png --scale 2`
(room kept at the leading edge, the rail 80 points wide; rune's `--chrome` paints the three lights and lists any element within
4 points of them: "0 overlapping elements" is the pass). It cannot show the system's own drag, the lights' hover or full screen.

### Space avatars

The colour and letter are herdr-app's rules (`space_colors.rs`; the cases in its tests are outputs of herdr-app's own
code). The ink is `k.c.black`, not herdr-app's white, because white does not read on the hues (the hues are one set in both
appearances; the letter's ratio does not depend on the theme, the chip's against the sidebar does):

| Hue | `#rrggbb` | black letter | white letter | chip on dark `bg_deep` | chip on light `bg_deep` |
|---|---|---|---|---|---|
| ansi6 teal | `#22a99a` | 7.21 | 2.91 | 6.88 | 2.79 |
| ansi3 orange | `#e3814f` | 7.52 | 2.79 | 7.17 | 2.68 |
| ansi4 blue | `#5b8def` | 6.50 | 3.23 | 6.20 | 3.09 |
| ansi5 purple | `#8b7cf6` | 6.31 | 3.33 | 6.02 | 3.19 |
| ansi2 green | `#3fae6a` | 7.47 | 2.81 | 7.13 | 2.69 |
| ansi1 pink | `#d9649a` | 6.24 | 3.37 | 5.95 | 3.22 |

`theme::tests::the_avatar_letter_reads_on_every_hue_in_both_appearances` fails below 4.5:1 for the letter. On paper the
chip itself is 2.7 to 3.2:1 against the sidebar (under 3:1 for teal, orange and green); the avatar is never the only
thing that names a space (the row's text does), and the hues are herdr-app's.

### The review surfaces

A request's state is a colour from the kit's state tokens (`views::review::tone`): comments `warning`,
checks failing `danger`, ready `success`, in review `info`, merged `text_accent`, the rest muted. The word is
always written beside the colour (label, chip), so colour is never the only signal. Merge… is the `Contrast`
button of the detail strip (one item's detail is open at a time, so the screen asks one thing of the person); its
confirmation is the shared confirm dialog and carries the action's name. The Settings window has a Lead
section (kit `SegmentedControl`, `Switch`, stepper like the others) and scrolls when it is taller than the
window; draw it headless with `rundr --window settings --snap out.png --size 560x760`.

`--scene review` and `--scene board` are the surfaces' scenes: two projects (rundr, herdr-core) each with a lead
(in `board` herdr-core's agent has ended: "not running", Start lead), work in every state, one item with a fetch error. A merge in a scene has no forge: it succeeds, and the token moves. `--scene board` binds Ctrl+1…6 to scripted changes (`scene.review`, `scene.work`: they work in scenes only) so a script can start a trip at a known time:
`target/debug/rundr --scene board --script k.json --snap s.png --size 1280x600 --at 0.62` with `[{"t":0.3,"type":"key","name":"1","ctrl":true}]`.

The compact sidebar: every row is `rune_kit::shell::ROW_HEIGHT` (28) high, with no gap between rows (the kit's `Sidebar` default), the header too; a worktree row is the branch and, trailing, the review word (`failing` for failing checks), a faint name where no header gives it (the project in the urgency view, the branch of a space in the plain list), and the agent's mark; the request's facts, the whole fetch error and the agent's age are the row's tooltip (`.help`, rule 7), and a failed fetch is the danger word `error` on the row itself.
