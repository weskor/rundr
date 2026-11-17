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
| Spaces list | kit `SidebarRow`s at `ROW_HEIGHT` (28), no gap: the avatar slot holds the space's avatar, or the branch icon on a worktree space nested one `INDENT` under its checkout; trailing, the dim `where` words (`text_faint`, cut with an ellipsis first) then the ahead (`ansi` green) and behind (`ansi` red) counts, never cut; under a worktree with an open request a plain 18 pt line with a 6 pt state dot (`st.blocked` failing, `st.done` approved, the yellow `ansi` otherwise) and the summary in `small`; a machine header per machine when more than one is known (fold chevron, state word when not connected, its own `+`); the selected row is the kit's. Rows of one group drag to reorder when none is nested; right-click is the space menu; a double press renames | `views/sidebar.rs` (`spaces_list`, `space_row`, `request_line`), `spaces.rs` |
| Agents list | below the Spaces list, a divider and its own scroll: a header with the sort toggle (`IconButton`), group headers 30 pt high in the status colour (`small_medium`) with the count (Done in `st.done`, the accent), and rows at `ROW_HEIGHT`: the program's 16 pt icon, the space's name in `text_base` (`text_muted` while idle and not the one in front), ` · program > title` in `text_faint`, the age in `small`, and the mark: `Spinner` working, a ring idle, a dot done, a `Needs you` pill (`blocked` at 15 % alpha) blocked; the focused agent's row is on `layer_02`. Sub-agents hang under their row with tree lines | `views/sidebar.rs` (`agents_section`, `agent_row`), `agents.rs` |
| Sidebar footer | a `border_weak` divider and two `SidebarRow`s (`Settings`, `Add machine`), `IconButton`s on the rail | `views/sidebar.rs` (`footer`) |
| Space avatar | herdr-app's: an 18 pt square, `radius` 5, in the space's colour with the first letter of its name (10.5 pt, 700, `k.c.black`), in a 16 pt slot (so 1 pt overhangs each side): in front of every space that is its own entry in the Spaces list; not on a worktree space nested under its checkout (the branch icon), sub-agent rows or the rail. Every avatar slot is a filled, lettered tile. The colour and letter rules are `space_colors.rs`, the hues `theme::SPACE_MARKS` | `views/sidebar.rs` (`tile`, `avatar_of`, `project_avatar`, `project_colour`), `tree.rs` (`tone`), `space_colors.rs`, `theme.rs` |
| Worktree icon | herdr-app's `branch.svg` shape (three nodes, a line and a curve): rundr's own `icons::BRANCH`, 14 pt drawn on 14 units (circles of radius 1 on pixel centres, the line on a pixel column) so it is crisp at scale 1 (`icons::tests::the_worktree_icon_is_crisp_…`); in the kit's row icon colour (`icon_muted`, `icon_base` on the shown row) | `icons.rs`, `views/sidebar.rs` (`branch_mark`) |
| Terminal panes | rundr's frame and header (the kit has no pane header); `IconButton`s for zoom and close; the grid is `rundr-term` | `views/main_area.rs` |
| Palette | a rundr list over the kit's `TextInput` and `Keybind`; scoring and entries are rundr's | `views/palette.rs` |
| Peek overlay | a rundr surface (a header and a live terminal); the kit has no such surface | `views/overlays.rs` |
| Dialogs: keys, machines, add machine, confirm, rename | kit `Dialog` | `views/overlays.rs` |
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
   | Space and agent rows (new, gone, a machine's group folded away, a group folded) | list on `.motion(disclosure)` (neighbours slide), rows fade on `control` (`sidebar::present`); a machine's fold is the same list motion (a leaving row fades where it was while the rows below slide up) |
   | Sidebar width (toggle, resize), the tab strip and panes beside it | the body's `.motion(disclosure)` (the sidebar, the work column with the tab strip and the panes, all in that one row); a drag's own moves are instant |
   | Titlebar tabs | the kit `TabStrip`'s own motion; its tabs carry `matched("tab-<id>")` for the peek to land in |
   | Pane frames: split, close, move, swap, zoom | `El::matched("term:<address>")` + `matched_crop()` on the frame, on `disclosure` (below) |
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
9. **Native menus stay native.** Right-click menus (space, tab, agent, terminal) are rune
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
systems. Look at every changed image and commit it with the change that caused it. The `sidebar` golden is drawn at
1000x900 (`check_sized` in `tests/golden.rs`); all are made on a Mac with `RUNDR_UPDATE_GOLDENS=1`.

### Crisp at scale 1

A Mac without a Retina display draws the window at scale 1, where a stroke that is not on whole pixels is a soft grey line. Three things keep
the app crisp there (each has tests, and `--scale 1` and `--scale 2` renders to look at):

- **Terminal text** is thickened like rune's own text (`rundr-term/src/smooth.rs`; `settings.json`'s `terminal_smoothing`, default `auto`).
  Sprites (box drawing, blocks, powerline) and emoji are not. Vertical hinting was measured and left out (the module's comment has the numbers).
- **Icons** have strokes on half units: a one-unit line centred on a whole unit covers half of two pixels at scale 1. rune's kit and the
  opencode theme draw eleven of the icons the app shows that way, so `app/src/icons.rs` carries the app's own drawing of each (same shape and stroke
  width; `icons::install` hands them to rune's icon swap, which draws them wherever the original is asked for). An icon belongs there when its ridge
  share at scale 1 (the share of ink in pixels at the stroke's full coverage) is under 0.40; the `icons` tests measure every icon the app shows, keep
  the others (0.46 to 0.98) as rune draws them, and fail when rune fixes one of the eleven (delete the copy then).
  A new icon is drawn on half units, 45 degree strokes through pixel centres, circles with whole extremes.
- **Surfaces the window centres** (the peek) have whole-point margins (`views::centred`): a
  percentage of the window starts on a fraction of a point and everything inside draws soft.

### The window around the sidebar, and traffic lights

The sidebar spans the window top to bottom and the tab strip starts at its right edge (`app/src/views/window_tests.rs`
draws a scene in process and checks that open, as a rail and with the lights, at three window sizes, and that the
top strips drag, double-press and let their buttons press). The traffic lights are macOS-only. A headless run can
lay out as macOS does and paint them: `RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --scale 2`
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

