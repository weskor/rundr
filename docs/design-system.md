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
| Titlebar tab strip | kit `WindowTitlebar`, `TabStrip` and an `IconButton` for new tab; while the selected space's Change view is open the strip has one more tab after the space's real ones, the **Changes tab** (below); at the trailing edge one labelled button, **Changes** (herdr-app's panel button: a 14 pt `icons::CHANGES` and the label in `text_xsmall_medium`, 26 pt high, 8 pt padding, 5 pt gap, radius `k.radius.md`, 10 pt from the window's edge as the tabs are from the sidebar's; built by hand because the kit's `Button` is 24 or 28 pt high with a 16 pt icon). Dim (`text_muted`, `icon_muted`) with the kit hover fill, and in the selected tab's look (`pressed` fill, `text_base`, `icon_base`) while the selected space's Change view is in front. It has no mark of an open view behind a tab: the Changes tab in the strip says that. It is the way in and the toggle: pressing it runs `change.open` (the tab appears, selected, or is selected where it was there) and, while the view is in front, shows the real tab that was shown before it (`tab.select` on that tab; the Changes tab stays in the strip). It is there for every space (not on the empty window, which has none): one the view cannot read (another machine, not a git checkout) shows the view's own plain state. Tooltip "Changes" with the keycaps of `change.open`. The palette, machines and settings have no button here: `app.palette` is `ctrl-shift-p` (`cmd-shift-p`), `app.settings` is `ctrl-,` (`cmd-,`) and the sidebar footer's Settings row, `app.machines` is the palette's "Machines" entry | `views/titlebar.rs` (`changes_button`), `icons.rs` |
| Changes tab | the Change view as a tab of the strip, a decision of Wes's: **the kit's own tab** (`TabItem` after the real ones, so the same pill, 16 pt icon slot, title, close button, hover, separators, width sharing, `matched("tab-rundr:changes")` and strip motion as a real tab; nothing about it is drawn by hand) with `icons::CHANGES` as its icon, always last. It exists while the space's Change view is open (`ChangeUi.open`), is the selected tab (the kit's `pressed` fill, `text_base`) while the view is in front (`ChangeUi.front`), and then no real tab looks selected (the shown real tab keeps its status dot meanwhile). Its label is "Changes", or the space's request reference (`!565`, `#12`; `forge::reference`) where it has one; its tooltip is "Changes" with the keycaps of `change.open`, and with a request "Changes · !565 · <title>". It is rundr's own, kept in `ui.json` and never in the layout the core syncs (`Document::capture` is byte for byte the same with it open, behind or closed: a test), so no other client sees it. It is **not draggable** (the strip's `on_drag` is replaced by one that does nothing; presses select it) and not a drop target: real tabs reorder among themselves, a drop on or after it lands last among them (`on_reorder`), and it stays put while one is dragged past. Pressing it shows the view (`open_change`); pressing a real tab shows that tab and leaves it (`leave_change`); its close button, a middle press, `tab.close` while it is in front (`ctrl-shift-w`, `cmd-w`) and its menu's Close tab close the view (`close_change`) and the real tab shown before it is back (the model's selected tab, which the view never changed). `tab.next` and `tab.prev` walk the real tabs and then it, in strip order, wrapping; `tab.select:N` counts it as position N = real tabs + 1; `tab.new` makes and shows a real tab, the Changes tab staying last. Commands that act on "the shown tab" or "the focused pane" (`tab.rename`, `tab.settle`, `pane.split`, `pane.close`, `pane.zoom`, `pane.go`, `pane.swap`, `terminal.show`, `terminal.right_click`, `terminal.open` and `terminal.keep` to `right` or `down`) are refused with an error while it is in front, naming a target (a script's `id`, `pane`, `terminal`) is not: nothing acts on a terminal that is hidden behind the view. A space with no real tab but an open view has a strip of this tab alone; closing it shows the pane area's empty state | `views/titlebar.rs` (`changes_item`), `change/mod.rs` (`CHANGES_TAB`, `Place`, `strip_places`, `show_place`), `dispatch.rs` (`needs_a_shown_tab`, `closes_changes_tab`), `change/request.rs` (`tab_words`) |
| Sidebar top strip | a `.window_drag()` row of the band's height with the sidebar toggle (`IconButton`, `sidebar-toggle`) at its trailing edge; on a rail under the traffic lights it is bare (they fill it) and the toggle is in the head row beside New space | `views/sidebar.rs` |
| Spaces list | kit `SidebarRow`s at `ROW_HEIGHT` (28), no gap: the avatar slot holds the space's avatar, or the branch icon on a worktree space nested one `INDENT` under its checkout; trailing, the dim `where` words (`text_faint`, cut with an ellipsis first) then the ahead (`ansi` green) and behind (`ansi` red) counts, never cut, then, for a space on this computer, the change chip (`Rundr::change_entry`), a 16 pt pressable in one of two states: for a session whose diff has lines to read, `seen/total` of changed lines (`small`, `text_muted`, `success.fg` once all are seen) with its tooltip "Open change · N of M lines seen"; for a linked worktree that has commits its target branch lacks (the change view's own rule, `rundr_explain::change::commits_ahead`: not the ahead count, which is the tracking branch's and is 0 for a pushed branch) and no session yet, a quiet "Review" (`small`, `text_faint`) with the tooltip "Open change" (not for a space with nothing to review, one on another machine, one whose session has not been looked at yet, or one whose view has been made). The chip is read off the UI thread, again each time `folders` looks at the space's folder (`Rundr.change_looks`), keeping what it showed until the new reading lands. Pressing either runs `change.open` for that row's space, whichever space is selected, and the row's own press stays `space.select`. Beside a chip the `where` words are drawn whole or left out (`keeps_place`), never cut to a bare "…", and they go before anything else is cut; under a worktree with an open request a plain 18 pt line with a 6 pt state dot (`st.blocked` failing, `st.done` approved, the yellow `ansi` otherwise) and the summary in `small`; a machine header per machine when more than one is known (fold chevron, state word when not connected, its own `+`); the selected row is the kit's. Rows of one group drag to reorder when none is nested; right-click is the space menu (New tab here, Open change, Rename, Close space; Open change opens the view of the row that was pressed); a double press renames | `views/sidebar.rs` (`spaces_list`, `space_row`, `tail_words`, `change_chip`, `request_line`), `spaces.rs` |
| Agents list | below the Spaces list, a divider and its own scroll: a header with the sort toggle (`IconButton`), group headers 30 pt high in the status colour (`small_medium`) with the count (Done in `st.done`, the accent), and rows at `ROW_HEIGHT`: the program's 16 pt icon, the space's name in `text_base` (`text_muted` while idle and not the one in front), ` · program > title` in `text_faint`, the age in `small`, and the mark: `Spinner` working, a ring idle, a dot done, a `Needs you` pill (`blocked` at 15 % alpha) blocked; the focused agent's row is on `layer_02`. Sub-agents hang under their row with tree lines | `views/sidebar.rs` (`agents_section`, `agent_row`), `agents.rs` |
| Sidebar footer | a `border_weak` divider and two `SidebarRow`s (`Settings`, `Add machine`), `IconButton`s on the rail | `views/sidebar.rs` (`footer`) |
| Space avatar | herdr-app's: an 18 pt square, `radius` 5, in the space's colour with the first letter of its name (10.5 pt, 700, `k.c.black`), in a 16 pt slot (so 1 pt overhangs each side): in front of every space that is its own entry in the Spaces list; not on a worktree space nested under its checkout (the branch icon), sub-agent rows or the rail. Every avatar slot is a filled, lettered tile. The colour and letter rules are `space_colors.rs`, the hues `theme::SPACE_MARKS` | `views/sidebar.rs` (`tile`, `avatar_of`, `project_avatar`, `project_colour`), `tree.rs` (`tone`), `space_colors.rs`, `theme.rs` |
| Worktree icon | herdr-app's `branch.svg` shape (three nodes, a line and a curve): rundr's own `icons::BRANCH`, 14 pt drawn on 14 units (circles of radius 1 on pixel centres, the line on a pixel column) so it is crisp at scale 1 (`icons::tests::the_worktree_icon_is_crisp_…`); in the kit's row icon colour (`icon_muted`, `icon_base` on the shown row) | `icons.rs`, `views/sidebar.rs` (`branch_mark`) |
| Terminal panes | rundr's frame and header (the kit has no pane header); `IconButton`s for zoom and close; the grid is `rundr-term` | `views/main_area.rs` |
| Change view | in place of the pane area while its tab (the Changes tab, above) is the selected one (`change/`, state in `Rundr.changes`, whether it is open and in front, its mode and cursor in `ui.json`, never in the synced layout): a 44 pt header, in two sizes (`ui_medium` for what names the change, `text_xsmall` for the figures), grouped as the request's number, the change's label and the title on the left and, on the right, `N commits · vs origin/main` (the branch the work was compared with, `ResolvedChange.against`; the bare count where there is none; cut with an ellipsis before anything else when the header is full), the coverage figure `N of M lines seen · H of K hunks`, kit `SegmentedControl` Walkthrough / Review, `IconButton` close (it closes the tab)), the diff, a kit `TextInput` for `/` search, a 28 pt footer (the keys typed so far, the next useful key, the cursor's file / hunk / line). `q` (`change.back`) takes off what is over the diff one at a time (the file picker, the composer, a panel, the file buffer, the selection, the search) and with none left closes the tab; `Escape` (`change.peel`) takes off the same things and then does nothing: it never closes the tab (too easy to lose it by reflex), and it still drops keys typed so far first. The rows are the app's own over the kit's `DiffState` (parsed files, collapsed files, the unchanged lines still hidden and `DiffState::expand`): the kit's `DiffView` names a hunk by its `@@` numbers, draws no header where nothing is folded above a hunk, cannot re-word its fold row, has no cursor and tints no search hits. A hunk's header is its signature (`path:line` when git found none); the cursor row is the kit's `info` wash with a `border_focus` bar. The unchanged lines between hunks are a bar that reads "N unmodified lines" and, in `text_muted`, their line numbers (`17–37`), with three pressable targets (each a 24 pt button with a tooltip): column A's expand icon opens all of them (so does pressing the row, `Enter` and `z o`), and a chevron up and one down after the text open a chunk of `EXPAND_STEP` (20) lines (`z k`, `z j`; after a file's last hunk only down, there being no hunk below to grow from). Coverage (what has been read): a changed line is seen once it has stayed in view for the dwell (600 ms, `RUNDR_EXPLAIN_DWELL_LINE_MS` overrides it) while the window is active, the view is in front in Review, nothing floats over it and a key has been handled by it since it opened (opening, or a restart, marks nothing); `m` marks the cursor's hunk and `M` every hunk of its file; lock files, deleted files and binary files never count. A seen line carries a 2 pt mark in column A, a hunk's header `seen/total` and a check once it is read, a file's row a 4 pt bar of the share seen (`success.icon` on `layer_03`) or "not counted"; the file being read has its row pinned at the top of the diff (`sticky-file`). With a walkthrough in the session, Review has a 280 pt rail on the left (`layer_01`, kit `SidebarSection` and `SidebarRow`s: number, title, file name, a 16 pt box that is a check once the step is read and a dash with the tooltip "context only" when its excerpt has no changed line) and a strip above the diff, "Step n of m" in `text_xsmall_medium` and the step title, for the step that owns the hunk under the cursor; `space s` moves the keys between rail and diff. Loading, empty ("Nothing ahead of origin/main", and a line that says the branch has no changes beyond it: nothing in it suggests something is wrong), failed, another machine and "No walkthrough yet" are plain centred states | `change/view.rs`, `change/layout.rs`, `change/mod.rs`, `change/rows.rs`, `change/keys.rs`, `change/cover.rs`, `change/dwell.rs`, `change/steps.rs` |
| Palette | a rundr list over the kit's `TextInput` and `Keybind`; scoring and entries are rundr's | `views/palette.rs` |
| Peek overlay | a rundr surface (a header and a live terminal); the kit has no such surface | `views/overlays.rs` |
| Dialogs: keys, machines, add machine, confirm, rename | kit `Dialog` | `views/overlays.rs` |
| Toasts (at most 3, the ones the stack draws) | kit `Toast`, `ToastRegion` and `ToastStack`; the stack's layout is rundr's (`views/toasts.rs`), its queue and timers are `toasts.rs` | `toasts.rs`, `views/toasts.rs` |
| Settings window | kit `SegmentedControl`, `Switch`, `TextInput`, `Combobox`, `Spinner`, `IconButton`, `Button`. Under "Walkthrough model" (a section heading keyed `walkthrough-model`, which "Choose model…" scrolls the window to) rows of the window's own row shape (words on the left, `min_w(0)` and shrinking, the control at the right edge, 240 pt): **Provider** (`explain-provider`), a `Combobox` listing Auto, every provider omp lists (`omp models --json`; each has a kind from `rundr_explain::generator::catalogue::ProviderKind`: `oauth` (`omp token <provider> --list` printed an account: an ordinary row), `custom` (a provider your own omp configuration defines with models of its own and that has no OAuth login: an enabled row with the detail "custom provider from your omp configuration") or `not logged in` (a built-in provider with no OAuth login: a disabled row with that detail, never chosen)) and Claude Code (its detail says why it cannot be used: "not on PATH", "not signed in with a subscription"); **Model** (`explain-model`), for an omp provider a searchable `Combobox` of its chat models (label the name, detail `provider/name`; "Provider default" first, its detail the model it is now: your own omp default when it is on that provider, else the first model omp lists for it, since omp 19.1.0 flags neither a default nor the newest; choosing it saves that model by name), for Claude Code a `TextInput` for an optional alias (placeholder "Claude's own default"); **Environment for custom providers** (`explain-env`, with its words `explain-env-words` and field `explain-env-input`), shown unless Claude Code is the pick: a `TextInput` (placeholder "NAME, NAME") whose names, separated by commas or spaces, are `settings.json`'s `explain_env` ("extra environment variables passed to omp for custom providers": exact variable names, default none; `Settings::clamped` keeps only exact names, once each, and never `HOME`, `PI_*` or `OMP_*`), written as they are typed. Auto has no model row; its words end with "Right now Auto would use …" from what was read. The keys written are `explain_cli` (`auto`, `omp`, `claude`, default `auto`), `explain_model` (`<provider>/<name>`, an alias, or empty; trimmed and cut at 100 characters) and `explain_env`. The window reads what omp and claude offer on a worker thread each time it opens (`settings_models::begin_offer`; nothing is cached on disk): a 28 pt row with a `Spinner` and "Reading omp's providers and logins…" meanwhile, and where omp cannot be used (not on PATH, no `agent.db`) an `explain-error` row with the reason, whole and selectable, and a small `Neutral` "Retry"; Auto and Claude Code stay choosable. A saved model that omp does not list (or whose provider is gone or is neither logged in nor custom) is shown as "<model> (unavailable)" and a `blocked`-coloured line under the rows says why and that it is kept until another is chosen: it is never replaced by what the window would prefer. Tests measure that every control ends inside its row and the words before it, at 520, 560 and 900 pt wide, for every pick and state (the environment row included); `--scene` cannot draw this window (it is a second window), so they run it in process | `settings_window.rs`, `settings_models.rs`, `settings.rs` (`ModelPick`, `clean_env_names`) |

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

The Change view's scenes (`change-review`, `change-steps` (the same with a walkthrough of three steps, one over unchanged lines), `change-steps-seen`
(that, part way read: 5 of 10 changed lines, the first hunk read, and the chip a second space shows), `change-empty`, `change-loading`) are drawn from
literal data, with no git and no network, so keys and presses run on them the same way; their sessions are read from and written to `$RUNDR_HOME/explain`
(coverage a scene already has there is left as it is, so a second run over the same home starts where the first stopped). `app/tests/change.rs` drives
them with key scripts and reads the cursor's row, the row count, the header texts, the seen marks, the rail's boxes and the sidebar's chip back from
`--tree` (a row's key is `f<file>.h<hunk>.l<line>`; the cursor row holds the element keyed `cursor`). The dwell is `RUNDR_EXPLAIN_DWELL_LINE_MS`
(a headless run steps the app's clock virtually, so waits in a script are exact). A headless run ends without the app's quit hook: coverage reaches the
disk by its 150 ms debounce, so a script leaves the debounce time before `--at`.
The titlebar's Changes button is the element `titlebar-changes` (`itemSelected` while the view is in front, its tooltip in `help`; it carries no mark of a view open behind a tab). The Changes tab is the element `t-rundr:changes` (role `tab`, `itemSelected` while the view is in front, its text in `label`, the tooltip in `help`), after the real tabs' `t-<id>` in x order; its close button is `t-rundr:changes/pill/status/close`. `.desk/proof/titlebar/commands.sh` and `.desk/proof/tab/commands.sh` rebuild their pictures. `change-tab-behind` is `change-review` with the first real tab in front and the view open behind it (a golden); every `change-*` scene that has the view in front draws its tab selected.

Milestone 4 adds `change-notes` (two saved notes, the rail's note count, a selection of two lines), `change-compose` (the composer open under
that selection, a note being typed), `change-summary` (the closing summary of a part-read change with its two notes) and one scene per change
style, `change-fill`, `change-bars` and `change-classic` (the `change-notes` state drawn in that style). The file list, a file's text and the
repository search a scene needs come from the fixture behind the same seam the loader uses (`change/blobs.rs`, `Blobs::Fixed`), so `space f`,
`space g` and the file buffer run in a scene too (a scene's search takes a fixed string: `re:` says so). Elements a script finds: `selected` (a
mark inside each selected row), `f<file>.h<hunk>.n<note>` (a saved note's row), `f<file>.h<hunk>.compose`, `change-note-input`, `compose-add`,
`compose-cancel`, the picker's `change-files-picker-option-<path>`, `buffer-head` and `code<line>` (the file buffer), `grep-row-<n>`, the summary's
`reviewed`/`scrolled`/`pending` figures and `export`. A script holds Shift for a press with `{"hold": "shift"}` and lets go with `{"hold": ""}`.
`.desk/proof/m4/commands.sh` rebuilds the pictures of this milestone.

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

### The Change view's column grid

Every row of the Review is drawn on one grid, `change/layout.rs` (the kit has colours, type, radii, elevation and motion but no spacing
scale, so its metrics are the ones the kit's diff view and sidebar use: the 3 pt bar, 12 and 24 pt code padding, the 8 pt inset, 16 pt
icons). Left to right: the bar (3 pt, a spacer on rows that are not added or removed lines; the cursor's bar overlays it), column A (a 24 pt
slot, the leading icon centred in it at 16 pt in `icon_base`: a file's fold chevron, the bar's expand-all button, a hunk's chevron, a seen
line's mark), column B (the gutter: the old and new line numbers, right-aligned, mono; the same width on every row of a buffer; on a file row the
file-type icon sits at the new numbers' right edge), column C (the text from 12 pt after B: path, "N unmodified lines" and its range and chunk buttons, signature, code) and
column D (`+N −M`, right-aligned 24 pt from the edge). A file row is the chevron, the file-type icon (`file_icons::file`), the path (directory in
`text_muted` regular, name in `text_base` medium), for a rename an arrow and the old path, then the figures and `+N −M`.
`app/tests/change.rs` (`every_kind_of_row_puts_its_icon_gutter_text_and_counts_on_the_same_grid_columns`) reads every x and size back from `--tree`. The split layout has its own columns on the same grid (below, "Split layout"; `layout.rs` has them).

The change style (`settings.json`'s `change_style`, set in the Settings window by a `SegmentedControl`) decides what is washed across a changed line and
what the first column holds: `fill` (default) tints the row and its gutter and has the 3 pt bar; `bars` has the bar and the coloured line number and no
background; `classic` has no background and a 12 pt column with a `+` or `-` in the bar's place (so column C moves 9 pt right, on every row alike). The
words that changed inside a line are marked in all three. A selection is washed in the kit's `icon_accent` over the plain background (one range, whichever
lines it holds), a line a note covers carries the comment icon in column A, and a saved note or the composer is a card in column C under its line.
Floating pieces: the notes list, the repository search and the closing summary are kit `Dialog`s (their list takes the keyboard when they open, so `j`, `k`
and `Enter` are the view's), the file jump is the kit's `Combobox` under the header's "Go to file" button. The summary's "Export notes" is the one
`ButtonVariant::Contrast` on that screen, and so is "Add note" while the composer is open (the two are never open together).

### Diff options, file ticks and the changed badge

**The Diff options button** (`change/options.rs`, `IconButton` `change-options`, `ic::SLIDERS`, `GhostMuted`, tooltip "Diff options") sits in Review's header between the file tree's button and the mode switch,
and opens the kit's `Menu` (rule 9: a menu inside the window; placement bottom-end, 264 pt wide, kept open by a pick so one visit sets several): two checked items, *Hide whitespace changes* and
*Wrap lines*, each with its key as the item's shortcut (`space w`, `space l`), a separator, the group label "Change style · space y" and three checked items (Fill, Bars, Classic: the setting the Settings
window has), a separator, the group label "Layout · space v" and two checked items (Unified, Split; see below). It adds no accent button. A pick, a key, the palette's command and `settings.json` are one path (`change.option`, `Rundr::change_set_option`): the settings are the window's, so every
Change view takes them (`Rundr::change_apply_options`), a hand edit of the file too (`reload_settings`). A scene never writes `settings.json` (`settings::write_atomic`), so the file is held by in-process tests.

**The keyboard around it.** The view has the keys while nothing is focused (its keys reach it through the window's `on_key`), and the kit hands focus back to a menu's or popover's trigger as it closes
(`focus_return`), where a focused button would take `Space`, the start of every `space …` sequence, and press itself again. So the header's buttons that open something floating (Diff options, Go to file,
Regenerate walkthrough) do not take the keyboard (`view::leaves_keys`: not focusable, a press leaves focus where it was, as the rail's rows; each has its key or palette command), and however the menu,
the file jump or the replace dialog closes the keys are the view's at once. While the menu is open it keeps the keys that move its highlight, `Enter` (which picks), `Escape` (which closes the menu and
nothing under it) and Tab; any other key closes it and goes to the view (`Rundr::change_options_key`), so `j` moves the cursor and `space w` hides whitespace changes as the item's shortcut says (`Space` does
not pick). `app/tests/change.rs` has it as the `menu_focus_…` tests, and the tests from `closing_the_file_jump_…` on check the other floating pieces, closed by Escape, by their own buttons and by a press outside them (a press on the
scrim of the popover or the dialog closes it and does nothing else: it does not reach the row under it). The walkthrough's own buttons are in the same class (see "Buttons", below).

**Hide whitespace changes** (rules: `rundr_explain::whitespace`; rows: `rows::Quiet`). Display only: the diff, its hunk ids, the notes and `coverage.json` are the same either way. A whitespace-only
pair is one row on the grid: the added line's text and numbers (the old number is the removed line's), column A holding a faint `·` in `text_faint` with the tooltip "whitespace only"
(instead of the seen mark; a note's mark wins), no bar, no tint, no marked words, `kind` unchanged context. The removed line of a pair has no row (a note under it follows its partner's place). A hunk whose every
change is whitespace only is one 28 pt bar on the bar's own grid (`Row::Ws`, key `f<f>.h<h>.ws`: A's button with `icons::EXPAND`, C the words "whitespace only · N lines", no range) that opens like the bar of
unmodified lines (a press, `Enter`, `z o`); a hunk with a note, the composer or the selection in it is never folded. The file row's `+N −M` stay the real figures and say "(whitespace hidden)" in their tooltip; a
file whose changes are all whitespace says "whitespace only" where "not counted" would be, with no box. The header reads `N of M lines seen · H of K hunks · K whitespace-only not counted`; the excluded lines
(`rundr_explain::coverage::Excluded`, an argument of `summarize`) are in no total, `Cover::mark_via` drops them, and the sidebar's chip is read with the same set.

**Jumps while whitespace changes are hidden** (`ChangeView::reveal`, `line_row`, `quiet_partner`, `row_lines`, `emphasised_row`; `app/src/change/ws_jump_tests.rs` and the `change-spaces-steps` tests in `app/tests/change.rs`). Every jump to a
line (a step in the rail, "Open in Review" and `Enter` on the rail, a note in the notes list, the summary and the keys that go to a place) goes to the row that stands for the line, and never to a row that is not there: a removed line
that is drawn with its added partner is the partner's row; a line in a hunk that is one bar (`Row::Ws`) **opens the bar first**, as a press on it does (the person asked to see that code), and lands on the line's row; a jump to
a hunk, not a line (the summary's, a hunk note), lands on its header or its bar and opens nothing; the tree's jump to a file lands on its header. The washed rows of "Open in Review" are the rows that stand for the excerpt's
lines, so a row drawn for a removed line the excerpt names is washed, and in the split layout each half by its own line. `w` finds the step of a bar by its hunk and of a pair's row by either line (the step the player is on
wins when both hold). Search looks at the words of the rows that are drawn: it never looks inside a bar, a folded hunk or a collapsed file, as it does not inside a bar of unmodified lines; it finds a bar by its own words
("whitespace only", "unmodified") and a hunk once it is open. `n` onto a bar lands on the bar. The scene is `change-spaces-steps` (the whitespace fixture with the changes hidden and `fixture_ws::walkthrough`: step 1 starts on a removed
half of a pair, step 2 on an added half, step 3 in a hunk that is one bar, step 4 in a file that is one).

**Wrap lines.** `Look.wrap` makes a code row's text `wrap_anywhere` in column C (words break at spaces, a word longer than the column breaks where it ends) and the list the viewport's width, scrolling
vertically only (`scroll_xy` is dropped, since a horizontal scroll area gives its content its own width). A wrapped line is one row: its numbers sit on the first visual line (the cells are `items_start`),
column A's mark sits in the first 20 pt (`mark_slot`, `items_start` with `pt`), the bar, the gutter and the cursor's wash take the whole height (`self_stretch`, `h_full`). The grid is unchanged.
Row heights are rune's (`virtual_rows` measures the mounted rows and estimates the rest), so a 16 000-line diff still builds a screen and its margin; `ChangeView::row_height` estimates a row from its
text (`rows::wrapped_lines`) only to shorten the cursor's scroll margin where four rows would not fit with the cursor in the viewport (`rows::margin_row_tall`).

**Split layout** (`change/split.rs`: the pairing, pure; `change/splitrow.rs`: a split row; `change/splitview.rs`: the layout the width allows, and `z l`/`z h`; `Look.split`). `settings.json`'s `change_layout`
(`unified`, the default, or `split`) is the person's choice, put in by the same path as the other options (`space v`, the Diff options menu's group "Layout · space v" with two checked items, *Unified* and *Split*,
`change.option` with `layout`, the palette's "Toggle split view"). What a view draws is `ChangeView.split`: the choice, when the diff column (the Change card less its 1 pt border, the steps rail and the tree, from the
card's own layout, so nothing waits for a built frame) is at least 2 × `layout::MIN_HALF` = 840 pt wide, or has not been laid out yet; `Rundr::change_fit_layouts` runs it before every frame and a change of the answer builds the
rows again with the cursor on its line. Where there is less the view is unified, the choice stays, and the *Split* item carries the kit `MenuItem::description` "Split needs a wider view".

The rows are the unified model's list, with the pairs sharing a row: `Row::Line { f, h, i }` is named by the added line of a pair (the one line of any other row), `split::Mates` says which line shares a row with which (the
kit's `Line::pair`, which also gives the word marks; with hide whitespace on, whitespace-only pairs by `rundr_explain::whitespace`, whose partners win), `ChangeView::line_row` finds the row of any line, and every
consumer (dwell, step lookup, anchors, jumps, notes, selection, search text) goes through those, so nothing else knows there are two layouts. A file with one side (`FileDiff::sole_side`: added or deleted) has no mates and is
drawn unified in one column: bar, A, one number cell (the side it has), text, so its text starts in column C.

The grid of a split row, left to right: bar (3 pt, or the 12 pt sign column of `classic`), A (24 pt: the seen mark, a note's mark, the faint `·` of a whitespace-only pair), the old number cell (key `no`; B is one cell wide on every row,
`layout::CELLS_SPLIT`), the old text cell (`code`: 12 pt padding, the text `text`, 24 pt trailing; its width is `look.half`, whole points, so the divider stands on a pixel), the 1 pt `divider` (`border_weak`), the new half's own
bar (`bar-new`, the same width), its number cell (`nn`) and its text cell (`code-new`, `text-new`; what is left, so it is a point wider than the old one at most, when the row's width is odd). The old gutter (bar, A, number) is
`sticky_left` as unified's is; the new half's is not. Rows that span both sides (file, hunk signature, bar of unmodified lines, note card, composer, the pinned header) keep bar, A and B, B one cell wide, and start their text at
the old text's x, so column C is one x on every kind of row; `+N −M` is column D as ever. Each half is washed in its own kind's tint (`view::wash`, `first_col`, `number_color` are the unified row's), the empty half of a pure
removal or addition in `layer_01` (in the cursor's colour on the cursor row, so the row reads as one), the selection and the step emphasis per half by the half's own line, the cursor's bar over the first two points.
Pressing a half's number selects that half's line; the unmarked half of a selected row stays unwashed. A pair's marks of the words that changed are the kit's (`marked_words`: not drawn when the pair here is another than the
kit's, as under whitespace pairing). Not wrapped, a half clips its text (`clip_rounded(0)`, the text given its own width because `rich` wraps whatever width it is given) and shifts it by `ChangeView.xscroll`, one offset for both
halves of every row (`z l` and `z h`, eight columns, up to `layout::split_reach`; no native scroll, so the wheel does not move it); wrapped, each half wraps in its own column and the row is as tall as the taller half
(`ChangeView::row_height`). Elements a script finds: the row `f<f>.h<h>.l<i>` (by the added line of a pair), `selected` (one per row with any selected line) with `selected-old` and `selected-new`, `gutter-new`, `bar-new`, `divider`, `code`, `code-new`.
`change-split` draws it (`fixture_split`), and `app/tests/change.rs` (the tests named for the split layout, at 1600x1000, and 1280x800 for the fall back) and `app/src/change/split_tests.rs` read it back.

**The file's box and its count.** On a file's header the kit's `Checkbox` (16 pt, key `tick`, no label; tooltip "Mark file as viewed" or "Viewed. Press to read it again" and the keycaps of `M`) stands before
the `+N −M`, which are in a block as wide as the widest file's figures (key `counts`, right-aligned to column D's edge as always), so the boxes of all files are one column. Ticking marks every hunk
that counts and folds the file (its header stays, its path and words at 55% opacity, the box not); unticking clears what was read in it and unfolds it; a file read through by dwell is ticked and not folded.
Files that are not counted have no box. The header shows `N of M files viewed`, and ` · K changed` when some were pushed to; both are single-line texts that shrink with an ellipsis before the figures
that were there do. A file's `files` entry in `coverage.json` (`FileView`: `viewed`, `digest`) is written when it is read through and taken away when a hunk of it is unread; a refresh carries it
(`Cover::carry_files`), and a file whose digest then differs from its hunks' is "Changed".

**The "Changed" badge.** The kit's `Badge` geometry (16 pt high, 4 pt padding, radius 2, `small_medium` at 11 pt line height, 0.5 pt outline) in the kit's warning tokens (`warning.bg`, `warning.border`,
`warning.fg`), built by hand because `Badge` has no warning variant; key `changed`, tooltip "Pushed to since you viewed it", after the file's path and status words. The tree's check column shows a 16 pt square of the same
colours with the letter `C` (tooltip "Changed: pushed to since you viewed it") in place of the bar or check. `change-options`, `change-spaces`, `change-spaces-hidden`, `change-wrap` and `change-ticks` draw
all of it; `app/tests/change.rs` (the tests from `space_w_hides_whitespace_changes…` on) and `app/src/change/options_tests.rs` read it back.

### The file tree

The tree on the right of Review's diff (`change/tree.rs`: the model, the rules and the keys; `change/treeview.rs`: the drawing) is the kit's `TreeModel` built
by `FileTree` from the change's `DiffIndex` (or, in the `All` scope, from the repository's files at the head: the list the file jump reads), drawn by the kit's `Tree`
inside a panel of the card: the scope switch (`SegmentedControl`, "Changed" and "All") on a row as tall as a file header (40 pt, its rule on the line the diff's first
file row's bottom edge is on), the filter (`TextInput::plain` on a faint fill, an outline only while it has the keys) and the rows. The panel is `layer_01` like the
steps rail, one 1 pt `border_weak` rule from the diff, no card or shadow; the rule's grab area (6 pt, `chg-tree-resize`) resizes it.

What was taken from Pierre's trees, and what was not. Taken: the tree beside the diff following it (`TreeModel::reveal` on the file being read, only when that
file changes, so a row the person moved to stays until the diff goes elsewhere; paused while a filter narrows the tree); empty folders flattened into one row (the
kit's `FileTree` does it); a git status per path as a trailing mark in the status colour (`success` A, `warning` M, `danger` D, `info` R and T; deleted names dimmed) with
folders carrying the count of what changed beneath them (Pierre lets folders reflect their descendants' status); a filter that hides what does not match
(`hide-non-matches`); decorations kept short and quiet, as Pierre's `renderRowDecoration` advises (here the note count and the read coverage); a row height that
is one setting for the whole tree (Pierre's `density`). Left: its search modes beyond hiding, renaming and drag and drop (a diff reader has no use for them), the
type-to-find the kit has (letters are the diff's keys here), fuzzy matching (the filter is a plain per-word substring, like the diff's search), and Pierre's own
icon set (the rows use `file_icons::file`, the one the diff's file rows draw, so one file has one icon in both panels).

Rows are 28 pt (the diff's hunk and bar rows; the diff's file rows are 40 pt headers with rules, which a tree of dozens of files cannot afford), the label 13/20 in the file
rows' medium weight (`text_base`, folders `text_muted`), icons 16 pt on a 14 pt indent grid with a chevron lane on every row so file and folder icons share a column, 8 pt
inset. After the label, right-aligned: the kit's `+N −M` (a file outside the totals draws its own at half strength), a note count (comment icon in `icon_accent`, as
the file row's), then two fixed columns, 24 pt for read coverage (the file row's 4 pt bar at 24 pt; a check in `success` once the file is viewed, that is every countable hunk of it read; the "Changed" badge's letter `C` for a file viewed that was pushed to since) and 12 pt
for the status letter, so both line up row under row at any depth. Selection is the kit's (`text_accent` at 24%); a focused tree draws a 1 pt `border_focus` ring inside the panel.

Behaviour that is rundr's. Width: `Ui.tree_width` (264 by default, 200 to 420), the view's width from the card's own `on_layout_tx` (`ChangeView.tree.card_w`); `tree::width` is the one
rule: hidden below 900 pt unless opened by hand (`ChangeUi.tree`: `shown` or `hidden`, absent when it was never said), never leaving the diff under 480 pt (it gives up
width down to 200 before it hides), none in Walkthrough mode. The rail, when there is one, takes its 280 pt before the tree is given any. Keys: `space t` and `space o` are
sequences in `change/keys.rs` (and the commands `change.tree` and `change.tree:focus`); the tree's own handler (`Rundr::change_tree_key`) replaces the kit's, feeds the
leader sequencer first (so the sequences work from inside the tree), moves only the row on the arrows (a move is not a jump; Enter and a press are), and returns false for
anything else, Tab included, so the diff's keys go on working. Coverage: a jump from the tree is `ChangeView::goto_file` (or the whole-file buffer), counted like any other
only once a key has been handled by the view and the lines have stayed in view for the dwell; a press alone marks nothing.

`app/tests/change.rs` (the tests named for the tree, at 1280x800: at the usual 1000x640 the view is 724 pt wide and the tree hides itself) reads the rows, marks, counts, the
selected row, the widths and the keys back from `--tree` (rows are `treeitem`s keyed by path inside the element `change-tree`; the panel is `chg-tree`, its grab `chg-tree-resize`,
the header button `change-tree-toggle`, the scope switch `change-tree-scope`, the filter `change-tree-filter`). `change-tree` is the scene (part read, two notes), a golden at 1280x800.
`.desk/proof/tree/commands.sh` rebuilds the pictures.

### The Walkthrough player

Walkthrough mode (`change/player.rs`, state `change/walk.rs`, window side `change/playback.rs`) is a lesson player in the same card as Review. Left, the step
rail Review has (`view::rail_with`: the same rows and checks, the player's step selected; the rows are `view::step_row`, hand-built because the kit's `SidebarRow` cuts a
title to one line: a title wraps to two lines at most, and a row is 40 pt at least; a step's open box has the tooltip "N lines not read yet", from `steps::unread`) and nothing else;
right, the strip ("Step n of m" and the title, Review's own), the diagram stage, the narration as a caption band under it, the transport bar (kit `IconButton`s previous, play or pause (`IconButtonVariant::Contrast`, the one accent
of the screen), next, each with its tooltip and key; one segment of scrubber per step, the current one filling with the position in the step and each with the step's title as its tooltip (`Step n: title`); the speed
button; the mute switch, a 16 pt `icons::SPEAKER` (`SPEAKER_MUTED` while off) in a small `GhostMuted` `IconButton`, key `walk-mute`, tooltip "Mute narration: M", macOS only; "Open in Review") and the step's code on Review's column grid (`view::code_row`: bar, A holding the seen mark, the two numbers, the text with its
syntax colours and the change style's tints; the header is a file row's: file icon in B, path in C, `+N −M` in D). **How the column is shared out** is one pure function, `sizing::sizes` (`change/sizing.rs`): the player builds from it, the code panel's scroll and the keys and drag that resize it read what it gave (`ChangeView.sized`, set by each build), and the stage's size, which the pan clamp reads, is the height it gave the stage. Top to bottom: the strip (28 pt), the diagram stage, the caption band, the transport bar (44 pt) and the code panel, whose top edge is the boundary the person drags. **Auto** (`Ui.walk_code` absent in `ui.json`): the caption band is exactly the lines the narration takes at the width it has, one to four whole lines (a 1 pt rule, 12 pt above and below, 26 pt a line; a longer narration scrolls inside it, see Narration); the stage is as tall as its drawing needs at scale 1 and its padding (`diagram::needs`: the arrangement `layout` picks in a stage of the cap's height, at the scale it gets there, cut to 1; it depends on the stage's width and the column's height and never on the stage's own height, so nothing chases itself), never under 120 pt and never over 40 % of the column, past which the drawing is scaled down to 0.8 at most and then scrolls; the code panel has everything that is left, so it is the largest part (at 1280x800 the fixture's panel has room for 16 rows). An excerpt shorter than that panel gives the spare back to the stage, up to what the drawing needs at 1.25 (and the same 40 %); what is still left stays under the last row as the panel's own background, rows top-aligned. Resizing the window, a step with another caption and the rail toggling run the same function again, so only what the caption's lines (and an excerpt's length, through the spare) require moves. **Manual** (`walk_code` is a share of the column): the boundary between the transport bar and the code is the person's. Its handle (`walk-code-resize`) is a 7 pt strip centred on it, over the transport bar's bottom rule and the panel's head, with the resize-row cursor and a 2 pt `border_focus` line that shows while the pointer is over it (rule 4: `group_opacity`, instant) and while it is dragged. A drag is measured from the press (`Drag.dy`, the pointer's travel since it): the panel is its height at the press less that travel, held between 96 pt and what leaves the strip, one caption line, the transport bar and 120 pt of stage, so the pointer stays on the boundary, a press does not jump, and coming back from past a limit tracks the pointer at once. The stage takes what is left and scrolls (the `walk-pan` viewport) over a drawing that no longer fits it, and the band gives up whole lines before the stage gives up points: a drag is never refused. A double press on the handle (`Drag.clicks`) gives the panel back to auto, and so does `\`; `=` and `-` make it three rows (60 pt) taller or shorter than it is shown now. `ui.json`'s `walk_code` is absent (auto) or a share, written when a drag ends or a key is pressed; a share stays a share across steps and window sizes, and the `0.35` the first versions wrote for everyone who never dragged is read as auto. The footer says where the player is and the keys, in `text_xsmall` (`text_xsmall_medium` for the position), the hint in `text_muted`.

- **Clock.** One `Walk` per `ChangeView` (step, playing, arrival, speed, position): Review's "Step n of m" strip and `w` read the same step. Playback adds the
  time between polls (`Tx::clock`, so `--at` is deterministic; at most 0.1 s a poll) times the speed (1, 1.25, 1.5, 2); 170 words a minute, or
  `RUNDR_EXPLAIN_WPM`. A word of five letters is one beat, a sentence end waits 0.8 of a beat and a clause end 0.4. At the end of a step it rests 600 ms, then the
  next step arrives by itself and play goes on; the last step stops. Leaving the mode or the view pauses. While a step plays the poll asks for the next frame
  and reports a change only when what is drawn differs (a new word, a pixel of the scrubber, an edge on its way).
- **Voice** (`speech/`, `change/walk.rs`'s `voiced`, `epoch`, `heard`, `heard_end`). On macOS `AVSpeechSynthesizer` speaks the step and its `willSpeakRange` events (UTF-16 ranges, mapped
  to the schedule's words by `speech::word_for_byte`) are the clock: the lit word is the one the voice reports, the schedule's clock only fills in the position between two words and never passes the next word's start, and
  `didFinish` begins the 600 ms rest. The schedule stays the one list of words; the voice only replaces the clock. `speech::plan` maps the transport to one command (speak, pause, resume, stop; pure, tested) from what the
  player wants (`Want`: step, `Walk::epoch` (bumped by every arrival at a step, replay and play at the very end), speed, voice, whether it plays) and what is being said. The rate is the system's default (0.5) at 1x and the
  measured points of `speech::RATES` for 1.25x, 1.5x and 2x. Callbacks reach the window through `Host::post`; an event for an utterance that is no longer the current one is dropped. A voice that says nothing in 5 s is
  given up on for the session (the clock has the step, a toast says so); one that has started but reports no word for 2 s (`walk::VOICE_SILENCE`; some voices never do) hands the clock back for the rest
  of that utterance. A new speed, voice or unmute while a step rests after its last word (`Want::at_end`) says nothing; the next step is spoken at the new rate. Muted, unavailable, `RUNDR_NO_SOUND`, a scene and the unit tests speak nothing (the scenes' golden pictures show the mute button).
- **Narration.** A caption band under the diagram, the column's full width, in whole lines: exactly the lines the text takes at the width it has, one to four (measured with `rune::text::measure` at the column the last layout reported, at most 640 pt), and a longer text scrolls inside the band, whose viewport is the lines and nothing else (the 12 pt padding is outside it) so no line is ever cut at its top or bottom, by whole lines that follow the word being spoken (`player::narration_top`: the scroll puts the word's line second, where the band has room for two; a wheel by hand is the viewport's own), with its top and bottom edges fading 12 pt where more is hidden, on
  `bg_base` under a `border_weak` rule. One `rich` text, `body` at 17 on a 26 line, centred, at most 640 pt wide (about 70 characters): spoken words in `text_base`, the one being spoken in `text_accent` on
  a soft accent fill (`k.alpha(text_accent, 0.24)` in dark, 0.16 in light, as a `TextHighlight`, which paints behind the glyphs and takes no room), the rest in `text_muted`. The lit word changes
  colour and fill only, never weight or size: a proportional face's advance changes with weight, and the lines would re-wrap as the words light up. The spans are built
  again when the lit word changes, not every frame, and the text scrolls by whole lines to keep the word in sight. At rest at the start of a step no word is lit.
- **Arrival and coverage.** A step is reached `Initial` (the one the mode opened on), `Manual` (next, previous, a press in the rail or the scrubber, replay, `w`
  from Review, play on an `Initial` step) or `Auto` (the player moved on). Only a manual arrival that has been shown for the dwell (1.5 s,
  `RUNDR_EXPLAIN_DWELL_STEP_MS`) with the window active and the mode in front counts its changed lines as seen (`via.walkthrough`); the rail's checks and the
  header's figure follow at once.
- **Diagram** (`change/diagram.rs`, `change/diagram/labels.rs`, `change/diagram/wrap.rs`, `change/reveal.rs`, `change/pan.rs`). A layered layout of the whole walkthrough, placed once per stage size (left to right, or top to
  bottom, whichever fits at full size first, the loose spacing before the tight; boxes 48 pt high on the 8 pt grid, 64 pt for a label of two lines; 24 pt of padding; orthogonal edges with a port per edge on a
  box's side and a lane per bending edge in a gap, the lanes in the order with the fewest crossings, runs that fall on one another moved 4 pt apart, arrowheads with room before the
  box). **Node labels** longer than 28 characters are on two lines: broken at the best place at or before the 28th, a separator kept at the end of the first line (`/`, then `::`, `.`, `_`, `-`, last a
  space, which is dropped; of one kind the last wins; a first line of 8 characters at least and a second line that fits whole are wished for before the kind, and given up where nothing grants them),
  or at the 28th where the label has no place (`diagram/wrap.rs`); the box grows a line on the grid and the layout places it at that size, so nothing overlaps (the kind word and the glyph stay on the box's first row). Only a label
  longer than two lines is cut, with one ellipsis ending the second, and then the whole label is the node's tooltip (before its detail where it has one). **Edge labels** are chips on their own edge: the gap in the middle of a labelled edge gets a rank of its own (a band) in which the chip is an item and every other edge that
  crosses the gap passes beside it, so a chip never touches a box, another chip, an arrowhead or another edge's line, and its own line passes behind it (the chip is filled with the
  stage's `bg_base` and outlined by 1 pt of `border_base` (`border_weak` once dim), and all chips are drawn over all lines). A chip's label is never cut: it wraps onto two or three lines at 16 characters (left to right, where a chip's width is room
  between ranks) or 26 (top to bottom). **Composition:** the drawing is centred in the stage both ways; the stage is made as tall as the drawing needs at its own size (1.25 when the code panel has rows to spare), so a graph is drawn at about 1 and no more (up to 1.5 where a dragged stage is larger than that), and one that does not fit is scaled down to 0.8 at most (its text still reads), after which it is larger than the stage (`Placed::extent`).
  **A drawing larger than its stage** is reachable all over: the stage is then a rune `scroll_xy` viewport (`walk-pan`) over it, so the wheel and a trackpad move it on both axes (rune clamps the scroll to the drawing, whose
  24 pt of padding is all round it, so at either end most of the stage still shows it: at least 48 pt of the drawing, and the tests hold that), a drag of the background moves it with the pointer (the cursor is the grab hand; a press on a node or chip would take
  the drag from the background only if it were pressable, which they are not; the diagram's text is not selectable, so a drag selects nothing), and `shift-h` `shift-j` `shift-k` `shift-l` move it 64 pt (`pan-left` `pan-down` `pan-up` `pan-right` of `change.walk`; the
  keys do not collide with the `change` section's, nor with `global`'s, where the only `shift` chords have another modifier or are `f2`, and the Review sequencer is not fed in the player), `0` (`recentre`) goes back to the step's focus. On arriving at a step
  (by hand or by the player, and when a taller or shorter code panel resizes the stage) the view glides to the step's focus and the ends of the edges it draws (`diagram::pan_of`: a window that holds them with a little room, whose edges cross no box or chip
  where that can be had) on the kit's `disclosure` spring, unless every node of the focus is already whole in the stage, when it stays; a pan by hand holds until the step changes. Sides that have more of the drawing behind them fade
  (`scroll_edge_fade`, 12 pt, rune's own: no colour, so no token), and while the view is away from the step's focus (not where the step put it, the focus not whole in the stage, no glide on its way) a 20 pt `Neutral` `IconButton` (`icons::RECENTRE`, a crosshair
  drawn on the pixel grid), key `walk-recentre`, sits at the stage's top right with the tooltip "Recentre" and its key. A drawing that fits has none of this: no viewport, no drag, no fades, no button, and the keys do nothing.
  A step decides what shows: nodes not introduced yet are absent, earlier ones dim (`text_faint`, `border_weak`; their edges `border_weak` hairlines, their chips' words `text_faint`),
  the step's focus lit (`text_base`, an `icon_accent` border and bar); a node comes in with a rise and a fade on the kit's overlay spring (and its colours change on the control
  spring); the step's edges draw in along their paths (`Shape::stroke_path` trimmed to the window the narration gives each, in `icon_accent`), earlier ones stay as
  `border_weak` hairlines, and at rest at the start of a step they are whole. Each node's corner glyph is one of nine drawn in `icons.rs` on the pixel grid
  (the `icons` tests measure them like the others); the diagram's text is the mono face, 13 pt for a label, 12 pt for the kind and an edge's label (advances 7.8 and 7.2 pt).
- **Keys** (the `change` section of keys.json, bound in the player only, except `w`; listed in the keys help): `space` play or pause, `l` `right` `n` next, `h` `left` `p`
  previous, `r` replay, `<` `>` speed, `m` mute or unmute the narration (the key that marks the hunk in Review; the keys help lists it as `change.mark hunk (mute, in the walkthrough)`, the footer says `m mute`), `Enter` and `o` open in Review, `j` `k` `ctrl-d` `ctrl-u` scroll the code, `=` `-` make the code panel three rows taller or shorter and `\` gives it back to auto (`code-grow`, `code-shrink` and `code-auto`; none of the three is bound anywhere else, the app's zoom being `ctrl-=` and `ctrl--`), `shift-h` `shift-j` `shift-k` `shift-l` pan the diagram and `0` recentre it (all of
  them `change.walk:…` commands, so the help lists them as `change.walk pan-left` and so on), `1` `2` modes, `w` (in Review) back to the step that owns the
  hunk under the cursor. `n` and `Enter` are the next match and the open in Review's own keys; in the player they are what the player says. Tab is never taken, and
  nothing here starts generation (no key does, anywhere: see below).
- **Open in Review** pauses, puts the cursor on the row of the step's first excerpt line (its file unfolded) and washes the rows that stand for the excerpt's lines for 1.2 s. With "Hide whitespace changes" on, that
  line may have no row of its own, and the jump is to the row that stands for it (see "Hide whitespace changes", above).
- **No walkthrough**, and **summary**: a centred card, as the other states of the view are. The first says what a walkthrough is and how it is made and has the one
  `ButtonVariant::Contrast` of the screen, "Generate walkthrough"; the second shows the summary and the reasons the steps were dropped and has the same button to try again.
  While a run is going on the card shows its phases and "Cancel" in place of the button (see below). Before a run the no-walkthrough card says what will be used, and after a failed run it is the failure card (both below).

Scenes: `change-walk` (the fixture change with a walkthrough of three steps, six nodes and five edges, three of them labelled; a script presses space and `--at`
stops inside a step), `change-walk-summary`, and `change-review` with `1` pressed for the state with no walkthrough. `change-walk-file` plays a `walkthrough.json` named by
`RUNDR_WALK_FILE` over the fixture change (the steps' hunks are not in its diff, so the code panel shows each excerpt's own text): only for looking at what a model really
wrote. The scripted tests read the lit word (`walk-word-mark`: `index/count`), the nodes (`node-<id>`, labelled `…, lit` or `…, dim`; an absent one is not in the tree),
the edges (`edge-<n>`, labelled `…, drawn 0.88`) and the rail's checks from `--tree`. `.desk/proof/m5/commands.sh` rebuilds the pictures of this milestone.
The column's layout is read the same way: the parts are `step-strip`, `walk-stage`, `walk-narration` (the band: its text is `narration`, its viewport `walk-words-<step>`), `walk-transport-bar` and `walk-code` (its viewport `walk-code-<step>`), one under the other inside `walk-main`, and the handle is `walk-code-resize` with `walk-code-line` (its opacity says whether it shows). A script drags it with `{"type": "down"|"move"|"up", "x": …, "y": …}` events (a drag's `up` needs the pointer's position too, or it is released where the press was) or `double-click` on its key, and the keys are `=`, `-` and `\`. A scene never writes `ui.json` (every file of a scene is a fixture), so the stored share is proven in the unit tests (`a_dragged_share_is_written_to_ui_json_and_read_back_…`); `app/tests/change.rs` (`walk_layout_…`) reads every size back from `--tree` at 1280x800 and other windows. `.desk/proof/walk-layout/commands.sh` rebuilds the pictures of the layout, and the `change-walk*` goldens, drawn on a Mac, are redrawn for it with `RUNDR_UPDATE_GOLDENS=1`.

### Making a walkthrough from the window, and the ways into the Change view

`change/generate.rs` (the work), `change/genview.rs` (what it looks like), `change/refresh.rs` ("Newer commits available").

- **Generating.** `change.generate` (the palette's "Generate walkthrough", and the buttons) runs `rundr_explain::generator::generate`, the library and not a subprocess, on a worker
  thread for the view's pinned change. Its rules are the library's (a subscription login, the stripped environment, the checks, one retry, an atomic write, nothing on failure; for omp also the verified tools-off, below); the
  app passes no key and skips no step. No key in the `change` section and no sequence starts it, and a `keys.json` that binds it there is reported as a problem and ignored
  (`app/src/change/entry_tests.rs` walks every binding and every sequence and then presses them all, in both modes, with a walkthrough present: no run, no dialog, the file unchanged).
  Which CLI runs, and with which provider and model, is the Settings window's "Walkthrough model" section (above): it writes `explain_cli` (Auto, omp or Claude), `explain_model` and `explain_env`, which `options` in `generate.rs` copies into `GenOpts.cli`, `.model` and `.explain_env`. Auto tries, in order, omp with your own default model when that model's provider is usable (it has an OAuth login, or it is a custom provider your own omp configuration defines: `omp::access_of`), omp with the first provider that has an OAuth login (its first model, with a note; a custom provider that is not the default is never picked by Auto, only by a choice), then claude; each goes through its whole preflight (flags, the tools-off probe), and what the skipped ones said is kept for the one error that is shown if nothing works. A model with a `/` is omp's and one without is claude's; with an empty model and an explicit omp, omp runs the user's own default (`omp config get modelRoles --json`, the `default` role, `provider/name[:level]`, the level passed as `--thinking`) and claude its own; an explicit CLI with a model of the other kind is an error, and in Auto the CLI that cannot use the setting runs with its own default and the run says so. Where `claude` and `omp` are looked up is the process's `PATH`; the one seam is `RUNDR_TEST_CLAUDE_DIR` (read when the window is made, into `Rundr.generate_env`): a folder that is the generator's whole
  `PATH` and `HOME` (omp's login is then that folder's `.omp/agent`) and, where it holds a `tmp` folder, `TMPDIR` (the generator's scratch folders `explain-mr-*`, mode 0700, are made there and every one is removed when its run ends in any way, the process leaving mid-run included: the tests look in it), for tests and scenes with a fake `claude` or `omp`. It, `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS` and `RUNDR_EXPLAIN_WPM` are honoured only for a scene (`--scene`) or in the crate's own tests
  (`scenes::seam`); a normal launch ignores them. Nothing in the app sets them. `keys.json` cannot bind `change.generate` (or any command whose shorthand argument is `confirmed`) in any section: such a key is a problem and ignored.
  The child's environment has no `MISE_` names: the generator's allowlist is `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `TERM`, `TMPDIR`, `CLAUDE_CONFIG_DIR`, the proxy and CA variables, `LC_*` and `XDG_*`, minus anything that looks like a credential. A run whose model is a **custom provider's** (below) differs from that in exactly these ways, for omp only: `HOME` is the user's own and `XDG_*` are still not passed; `AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG` and `SSH_AUTH_SOCK` are passed when the parent has them, and so is every name in `explain_env`, even one the denylist would drop (the user named it; `HOME`, `PI_*` and `OMP_*` cannot be named); `PI_CONFIG_DIR` and `PI_NATIVES_DIR` are set by the generator (`env::omp_custom_env`).
- **Buttons.** The Walkthrough mode's no-walkthrough and summary cards carry "Generate walkthrough" (`ButtonVariant::Contrast`, the screen's one accent); once a walkthrough exists the header
  has a `GhostMuted` `IconButton` (the refresh glyph) with the tooltip "Regenerate walkthrough" (and the key of the command where one is bound: none is). Both are keyed `change-generate`.
  None of the walkthrough's own buttons takes the keyboard (`view::leaves_keys`): "Generate walkthrough", "Try again", "Choose model…", the player's previous, play and pause, next, speed, mute, "Open in Review" and Recentre
  are not Tab stops and a press leaves focus where it was, so the next `Space` is the player's play and pause (a focused button would press itself again: `next` moved two steps) and `l`, `j` and the rest are the view's.
  They stay controls for assistive technology, as the step rail's rows do: each keeps its role (`button`), its label and its press action (`Click`: the element is in the tree, labelled, enabled and pressable), and
  only the focus action and the Tab stop are gone. A screen reader user reaches them with the reader's own cursor and presses them from there; from the keyboard every one of them has its key (`space`, `h`, `l`, `<` `>`, `m`,
  `Enter` or `o`, `0`) or a palette command ("Generate walkthrough" for the first two; Settings, "Walkthrough model", for "Choose model…"). The replace dialog's own buttons ("Cancel", "Replace walkthrough") and the
  note composer's are ordinary focusable buttons and Tab visits them (`the_replace_dialog_s_own_buttons_stay_focusable_and_tab_reaches_them`, must-pass 7).
- **A file is there.** The button first opens the kit's `Dialog` (`Overlay::Confirm`, the same as Close space): "Replace walkthrough?", a line saying the current one is replaced only if the new one
  passes its checks, "Cancel" and a `ButtonVariant::Danger` "Replace walkthrough". The dialog opens focused on Cancel (`El::autofocus`, for every confirmation: not on the close button,
  which is first in the dialog's order, and never on the Danger button). `Enter` does not press a focused button in rune (Space does; Return goes to a default button, which a dialog does not
  have), so it does nothing; `Escape` closes. Only the Danger button runs `change.generate` with `confirmed: true`, which is `force: true` in the library. With no file there is no dialog and `force` is false;
  a file that appeared since the view loaded is met by the library's own refusal (`GenError::Existing`), and the view then takes it up and asks.
- **Progress.** The phases the library reports (resolve, diff, select, call, validate, retry, write; `select` only when there is something to tell), one row each: a check once done, a `Spinner` for the one going on, a dim dot for the write still to come, with "Cancel" (a
  `Ghost` `Button`, which raises the library's `Cancel`: it kills the model's process group). In the no-walkthrough and summary cards it is the card's body; with a player or Review in front it is a 32 pt strip under the header
  (a `Spinner`, "Generating the walkthrough", the phase, Cancel; the header is full at 1000 pt). The poll drains the worker's channel (a headless run gives the worker 40 ms a poll, so a script and `--at` see where the run really is). Closing the view, closing the space and loading the view again drop the
  run, which cancels it (`Drop for Run`); quitting cancels every run, waits up to four seconds for the library to kill the groups and then kills what is left.
- **Outcomes.** A walkthrough written: the player opens on step 1 and a quiet toast (title "Walkthrough made with omp", one line and cut, so the model comes first in the body: "Model anthropic/claude-opus-5-5.") names the CLI and the model that made it, with the library's `notes` after it when there are any
  (omp could not be used and claude ran, with the reason; a model setting that did not reach the CLI that ran: "claude used its default model; the model setting applies to omp." or "omp used its default model (…); the model setting … applies to claude."). A summary written, or the existing file kept, after two answers that failed the checks: a toast ("Only a summary was made", "The walkthrough is
  unchanged"; the body names who answered and has the notes) and a notice under the header in Walkthrough mode with the reasons, muted, dismissable. Every failure of the model CLI is a toast, and the view keeps it (below): the title is the cause in a line ("claude is not on PATH", "claude is not signed in with a subscription", "omp is not logged in with a subscription", "omp still offers tools", "claude took too long", "The model setting cannot be used", "Neither omp nor claude is on PATH", "No model CLI can be used"…) and the body is the library's whole text for it (`ModelCliError::explain`: the CLI, provider and model that were tried, the precise reason, and one sentence of what to do; "Generation cancelled" for a cancel, which keeps nothing); the file is never touched and what the view shows stays.
  The progress row for the model call names who is asked (`Ask omp (anthropic/claude-opus-5-5, medium thinking)`, `Ask claude (default model)`, from the library's event), and so does the generating card's sentence (before the call, the plan's label); when Auto chose in a way worth telling (a fallback to claude, a provider other than the default's, a model setting that went to the other CLI) a row "Choose the model CLI" (the library's `select` phase, whose detail is the notes) comes before it.
- **Before a run: what will be used.** `change/plan.rs`: `Rundr.walk_plan` holds `rundr_explain::generator::plan` for the current `(explain_cli, explain_model)`, which is `generate`'s own choice of CLI and model (one function, `pick`, serves both) minus the help, version and probe runs and any model call: omp is on PATH, has a login, and `choose_model` settles the model; claude's whole preflight. A worker thread finds it when the Walkthrough mode is in front and it is not known (`poll_walk_plan`, never in a scene unless a test seam names the folder), the result is kept for the session, and a change of the two settings or a failed run forgets it. The no-walkthrough and summary cards show it in a `walk-plan` row: "Uses" in `text_muted` and the label in `ui_medium` and `text_base` (`omp · anthropic/claude-sonnet-5-5`, `Auto: omp · anthropic/claude-sonnet-5-5 (medium thinking)`, `claude · Anthropic · its default model`); while it is being found a 14 pt `Spinner` and "Checking which model will be used…" in `text_faint`; where nothing can be used the row says "No model can be used right now" with the reason, whole, and "Choose model…" sits by "Generate walkthrough". Nothing is shown before the first look (a scene).
- **A failure stays.** A failure of the model CLI (not a cancel) is kept in the view (`Last::Failed`, until the next run starts) because a toast's title is one line and goes in 12 s. In a card with nothing to play ("The walkthrough could not be made", or the summary card under "The walkthrough could not be made again") it is a `layer_01` panel (`k.radius.md`, 12 pt inside, no border: it quotes what the program said) holding the library's whole text as one selectable `text` (`generate-failure-reason`: who was tried (the CLI, its provider and the model), why, a line for each CLI where several were tried, then after a blank line the one sentence of what to do), and under it `Try again` (`ButtonVariant::Contrast`, the card's one accent; `change.generate`) and `Choose model…` (`Neutral`; `app.settings` with `section: "walkthrough-model"`). With a player in front the same text, in `small`, is the notice under the header ("The walkthrough could not be made again, so the current one was kept.", the two buttons `Neutral` and small, dismissable). The text never holds an account's name: omp's account list is only counted.
- **When the login is not where the isolated run looks.** The run links `agent.db` of the agent directory omp would use, and nothing else. If there is no login there the error names the folder (and the profile, or "the default profile") and says so; if an auth broker is configured (`OMP_AUTH_BROKER_URL`, or `auth.broker.url`, asked with `omp config get`) it says that omp keeps its logins at the broker, which the run cannot see, and that Claude Code or turning the broker off with `omp login <provider>` are the ways out; if `XDG_DATA_HOME` holds an `omp` folder with `agent.db` it names that folder. On macOS omp 19.1.0 keeps its logins in `~/.omp/agent/agent.db` as on Linux (the Keychain is used only to decrypt a browser's cookies).
- **A custom provider** (`gen/custom.rs`; omp 19.1.0's `docs/models.md`). A provider your own `models.yml` (`models.yaml` where there is none) defines under `providers:` with models of its own is custom; only the provider ids (and, for the tools-off check below, each model's `api` and `compat.supportsMidConversationToolChanges`) are read from the file (block YAML or JSON; anything else is reported by the catalogue as `custom providers: could not be told (…)`, never with a value). Its credential is the user's own arrangement (an `apiKey` that is an environment variable's name or `!<command>`, run by omp with its `HOME`), so the run is the OAuth one except that: its scratch agent directory also links `models.yml` (and nothing else of the configuration), its `HOME` is the user's, the variables above pass, and omp's config root is moved into the scratch directory (`PI_CONFIG_DIR`, a path from `HOME`) so omp's logs and state never reach the real `~/.omp`. The probe, the per-run tool check and the "answered through the expected provider" check are the same; the probe's cache is `omp-preflight-custom.json`, keyed by the model, the size, modification time and a hash of the bytes of `models.yml` and the `HOME` used (and, with the omp version, the flags and the overlay, by what is cached at all), and each entry says how tools-off was shown (`reported` or `loopback`). A failure shows omp's own words with tokens and keys redacted (`llm::redact_secrets`) and, in place of `omp login`, "Check the credential helper of provider <x> in your omp configuration; if it needs an environment variable, add its name to explain_env in Settings." `.desk/proof/custom-provider/commands.sh` runs the real omp against local fakes and shows all of this.
- **Tools off where omp does not report a request's tools** (`gen/loopback.rs`, `omp::loopback_probe`; `requestControls`, which omp 19.1.0 reports only for an `api: anthropic-messages` model whose `compat` sets `supportsMidConversationToolChanges: true`). The reported-tools probe finds the events silent, and the check is made on the wire: the same run (flags, overlay, environment, `HOME`, the user's `models.yml`) against a local `127.0.0.1` endpoint (one thread, std only, a hard deadline) that records the tools of every request, with the scratch agent directory holding, instead of the link to the user's file, a generated copy of it (mode 0600, byte for byte the user's text plus one provider, `rundr-loopback`, with the same `api` as the real model where the endpoint speaks it: `anthropic-messages`, `openai-completions` or `openai-responses`; else `anthropic-messages`, and the run's notes say so), removed with the scratch directory; the selector is `rundr-loopback/<the real model's name>` and `NO_PROXY` names `127.0.0.1`. It passes only if no request declared a tool of any kind and the events show no tool call or result; a tool is `tools-not-off` naming the tools (names only), a probe that cannot run (no port, a configuration omp rejects, a request that cannot be read, none seen, the deadline) is `probe-unavailable` with the reason, and nothing is sent. Nothing of this is drawn: the app shows it as the library's text (a toast's title "omp still offers tools" or "The tools check could not run", the first run's "Choose the model CLI" row and note: "omp's request to <model> was checked on a local endpoint before anything was sent: 1 request (<api>) declared no tool."), and the walkthrough's `meta.toolsOff` (`reported` or `loopback`; absent for Claude and older files) says which way it was shown. `rundr explain models` says per custom provider "omp reports its tools" or "checked through a local probe".
- **What it is compared with** (`rundr_explain::change::for_space`). The work is `merge-base(target, HEAD)..HEAD`, where the target is the branch it will merge into, never its own remote copy (a pushed branch's `@{upstream}` equals HEAD, which would make the change empty).
  The target, in order: the branch's `@{upstream}` when it names another branch than the current one (`--track origin/develop`, a branch stacked on another: the user said where it merges); else the repository's default branch, found as
  `refs/remotes/<remote>/HEAD` (resolved), `<remote>/main`, `<remote>/master`, then the local `main`, `master`, where `<remote>` is the upstream's remote (`branch.<name>.remote`) before `origin`. HEAD on the default branch itself
  compares with its `@{upstream}` (the unpushed commits) and is empty, not an error, where it has none; a detached HEAD uses the default branch. Nothing found is a `ChangeError` that names the refs looked for. `ResolvedChange.against`
  (`origin/main`; absent from older `session.json` files, which still load) says what it was compared with, and the header and the empty state show it. The sidebar's ahead number stays the tracking branch's and is a different number.
  A session is named by the range (base and head), so the range a user reviewed before pushing an unpushed branch (target already the default branch) is the same after the push; a branch that had an upstream under the old rule (compared with that upstream) has another base now, so another session folder, and nothing is migrated.
- **The ways in.** `change.open` from the palette ("Open change") and its key (`ctrl-shift-d`, `cmd-shift-d` on macOS) act on the selected space; "Open change" in the space's right-click menu and the sidebar chip act on the row's
  own space, which becomes the selected one; the titlebar's Changes button (see the titlebar row) acts on the selected space: it opens the view's tab, or selects it, and goes back to the real tab that was shown before while the view is in front (the tab stays in the strip). All of them end in the Changes tab selected for that space. A linked worktree with commits its target lacks and no session yet has the quiet "Review" chip (see the Spaces list) so the way in is there before any coverage exists.
- **Newer commits.** The view pins the range it loaded. When the `folders` watcher looks at the repository again (`folder_answered`), each ready view of a space in that folder resolves the worktree's range again on a worker
  (`refresh::newer_of`); if HEAD or the merge-base differs, a 32 pt strip under the header says "Newer commits available" (with how many commits the range is now) and has a `Neutral` "Refresh" button. (A strip of its own and not a
  part of the header: the 44 pt header already holds the label, the figures, the file jump and the mode switch at the narrowest window.) Refresh (`change.refresh`, never run by itself) loads the new range's session on a worker. The view is not
  blocked while it loads: what is read, marked or noted meanwhile goes to the old range's coverage and notes, and when the new range lands they are added to the new session's as they are then (coverage for every hunk whose id is
  still in the diff, lines seen and marks added to what is there, and every note, by id) and written at once. An open composer is put back under its hunk with the text typed so far; where the hunk is gone the text is saved as a note, listed
  as "unanchored" like any note whose hunk is gone, in the notes list (after the placed ones) and in the export's "Unanchored" section, and a toast says so. The old range's files are left where they are; the walkthrough is the old range's, so it is not carried.
- **Two views of one session, and saving.** Several spaces can stand on one worktree, so a session can have several views. They share one coverage and one set of notes per session folder (`change/shared.rs`: the first view makes them, the
  next gets the same ones), so a note or a hunk read in one is in the other at once and neither's write deletes the other's. A write that fails (a full disk, a read-only folder) leaves the change unsaved: the 150 ms debounce tries again,
  and so does the next forced write (the view closing, the space closing, quitting); one toast ("Could not save coverage" or "…notes") is made for a run of failures, not one per try.
- **A walkthrough file that cannot be used.** "Is there a file" means the same to the generator and to the store's read: anything at the path, a link to nothing, a folder or a file without permission included
  (`store::present`, and `read_json` errors on what it cannot read instead of calling it nothing). When the library refuses with `GenError::Existing` the view reads the file; only one that was read goes back to the
  dialog, and one that cannot be read gets one toast naming its path and nothing starts. A walkthrough read from disk (`store::read_walkthrough`, which `rundr explain import`'s files go through when the view opens) is held to the diff:
  a step whose hunk is not in it, whose file is not the hunk's or whose lines are not inside the hunk is dropped, and with no step left the file is read as a summary whose reasons say why; what expands a step's line range
  (`steps::span`) clamps it to the hunk anyway.

Scenes: `change-generating` (no walkthrough, a run that has read the diff and is asking claude, no worker behind it: Cancel ends it), `change-replace-confirm` (the player over a walkthrough with the dialog open), `change-stale` (the notice),
`change-chips` (the sidebar's two chip states, the view closed) and `change-git` (the Change view of the real worktree named by `RUNDR_CHANGE_REPO`, read by the real loader: the one scene that needs git, for generating over a real diff with a
fake `claude`). Elements a script finds: `change-generate` (both buttons), `change-generate-cancel`, `generate-phase-<n>` (labelled `…, done|now|next`), `generate-notice`, `change-newer-text`, `change-newer-count`, `change-refresh`,
`confirm-ok`, `confirm-cancel`, `change-chip-<space>`. `.desk/proof/m6/commands.sh` rebuilds the pictures of this milestone.

Scenes for the model that makes walkthroughs: `change-plan` (the no-walkthrough card with its plan line, "Uses Auto: omp · anthropic/claude-sonnet-5-5") and `change-auth-failed` (the same card after a run that could not use its model CLI: Auto
tried omp, whose default model is on a provider with no OAuth login, then claude, signed in with an API key; the failure is fixed data, since a scene calls no CLI). Elements a script finds: `walk-plan` and `walk-plan-label`, `generate-failure-reason`
(the whole text, selectable), `change-try-again`, `change-choose-model`. `app/tests/change.rs` reads them through `--tree` (and `a_run_with_no_cli_…` makes a real run fail with an empty PATH, no CLI of this machine involved); no golden yet.
`.desk/proof/modelpick/commands.sh` rebuilds the pictures.

### Merge requests, found by rundr

The line under a space (`!565 in review`, the dot: see the Spaces list row) comes from two sources, merged by `spaces::requests`: the native watcher's result for the space
(`requests::Watcher.found`, by space id) wins; for a space it has nothing for (another machine's, or the watcher off) the labels of a still-running `herdr-mr-watch` terminal are read as
before (`mr-watch.space`, `mr-watch.summary`, `mr-watch.status`), so nothing regresses for whoever still runs it. The row keeps its shape (a 40 pt row, the dot under the icon, the summary in `small`); its tooltip gains
`<summary> · <title>` for a native result. The dot's 16 pt slot (`request-<space>`, the dot itself `request-dot-<space>`) is a pressable `role("button")` with the tooltip "Open request in browser" when the result's address
may be opened, and the space's right-click menu has the same item; both run `request.open`. Only an address that is `https://` on the origin's own host (port and case aside, no user part) is opened,
with the opener a link in a terminal uses (`rundr_term::links::open`); anything else is a refusal ("is not an https address on <host>, so it is not opened"), and a label-sourced request has no address, so
no press target.

What looks and when (`requests.rs`, all of it a pure `Watcher` over a clock; `Rundr::poll_requests` runs it every 500 ms with the settings poll and starts each look on a thread, as `probe_chips` does): a space on this computer with a branch and a
repository (`FolderInfo.head`, the commit from `git status`'s `# branch.oid`, is part of the question so a commit, checkout or pull is asked about at once) is looked at when it first appears, when its branch or HEAD changes, every 90 s while its
request is open and every 5 minutes while it has none; at most two looks at once; a look is skipped while the space's previous one runs; a failure waits twice the space's interval, doubling, up to 15 minutes; a missing CLI or a login that is missing
stops that forge until the app restarts or `requests.refresh` (palette "Refresh merge requests"), with one quiet toast per forge per run; nothing runs once the window has been inactive for more than 10 minutes. The Settings window's
**Watch merge requests** (a kit `Switch` in a row of the window's own `toggle` shape, key `watch-requests`, `settings.json`'s `watch_requests`, default on) turns the whole watcher off: what was found goes, and a scene (`--scene`) never calls a forge whatever the setting says.

**Narration** (macOS only; `settings_voice.rs`): a `toggle` row, key `speak-narration` (`settings.json`'s `speak_narration`, default on), and a row `narration-voice` with a kit `Combobox` (key `narration-voice-chooser`, 240 pt, searchable) of "System default" and every voice the Mac has installed (the voice's name, its language as the detail; read again each time the window opens), narration's language first; a saved voice that is not installed is listed disabled as "(not installed)" and kept.
The calls are read-only `gh pr list` / `glab mr list` (and `glab mr view`, `glab api … --method GET` for the pipeline and the approvals) through `rundr_explain::forge`; `forge.rs` keeps the exact argument vectors in one place and says which were checked.

A watched request that turns `blocked` (checks fail, changes requested, conflicts) or `done` (approved) is a toast (`error` look for blocked) titled `<space>: <summary>` with the request's title as its body, and a system
notification when Notifications is on (`RUNDR_NO_NOTIFY` silences it, as for agents); never on a space's first look after the app starts, never twice for the same state, and only for the same request number.

The Change view shows the request too (`change/request.rs`): its number (`!565`, `#12`) as a quiet link, 20 pt high in `small_medium` and `text_muted` with the kit hover fill, keyed `change-request`, right of the change's label (a plain label
where the address may not be opened); and, when the request's target branch is not the branch the view compared with (`ResolvedChange.against`, `origin/main` and `main` being the same), a 32 pt strip under the header in the
look of "Newer commits available" (`layer_01`, `small`, `text_muted`, a `border_weak` rule) saying "This request targets <branch>" (`change-target`, `change-target-text`). The view still compares with what `for_space` says.

Scenes: `requests-native` (the sidebar of `sidebar-local` with two native results, `refunds-as-a-joined-table` on GitLab with failing checks and `Shop App` on GitHub approved, and `holiday-banner`'s line from the labels of a fake `herdr-mr-watch`
terminal) and `change-request` (`change-review` whose worktree has a request aimed at `develop`), both goldens at 1280x800. `.desk/proof/requests/commands.sh` rebuilds the pictures.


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

