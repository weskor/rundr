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
| Titlebar tab strip | kit `WindowTitlebar`, `TabStrip`; `IconButton`s for the sidebar toggle, new tab, palette, machines, settings | `views/titlebar.rs` |
| Sidebar spaces | kit `SidebarRow` (avatar, branch, status), `SidebarHeader` per machine | `views/sidebar.rs` |
| Sidebar agents | `SidebarHeader` per group (Needs you, Done, Working, Idle), `SidebarRow` per agent and sub-agent; the status mark is rundr's (`agent_status`) | `views/sidebar.rs` |
| Terminal panes | rundr's frame and header (the kit has no pane header); `IconButton`s for zoom and close; the grid is `rundr-term` | `views/main_area.rs` |
| Palette | a rundr list over the kit's `TextInput` and `Keybind`; scoring and entries are rundr's | `views/palette.rs` |
| Peek overlay | a rundr surface (a header and a live terminal); the kit has no such surface | `views/overlays.rs` |
| Dialogs: keys, machines, confirm, rename | kit `Dialog` | `views/overlays.rs` |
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
   | Sidebar rows, agent rows (new, gone, regrouped, re-sorted) | list on `.motion(disclosure)` (neighbours slide), rows fade on `control` (`sidebar::present`) |
   | Sidebar width (toggle, resize), panes beside it | the body's `.motion(disclosure)`; a drag's own moves are instant |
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
systems. Look at every changed image and commit it with the change that caused it.
