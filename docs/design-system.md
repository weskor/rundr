# rundr design system

rundr is drawn with [rune](https://github.com/anomalyco/rune) in OpenCode's design language:

- **`rune-kit`** has the components: `Button`, `IconButton`, `Dialog`, `TabStrip`, `SidebarRow`,
  `SidebarHeader`, `TextInput`, `Switch`, `SegmentedControl`, `Keybind`, `Tooltip` and the rest.
- **`opencode-ui`** (vendored, `vendor/opencode/`) has OpenCode's own components, used by the whole window: its **drawn menus**
  (`popup`), **toast stack** (`toast`), **ring spinner** (`style::busy_glyph`), **odometer**, **status dot**, **focus ring**
  (`FocusExt`), **dialog presets** (`DialogSize`) and the **47 colour themes** (`themes`, `palette`).
- **`rune-theme-opencode`** has the icons (`icons`, the file badges `file_icons`, the tree glyphs `tree_icons`) and the default
  tokens. rundr does not call `rune_theme_opencode::kit` any more: the colour of the whole window comes from **`theme::kit(dark)`**
  and **`theme::pal(dark)`** (`crates/rundr-ui/src/theme.rs`), OpenCode's `Pal` and the kit built from it for the theme in force
  (`settings.json`'s `color_theme`, any of OpenCode's 47 by id, each with a light and a dark half). `k.c.*` (colours), `k.ty.*`
  (type), `k.radius.*`, `k.elevation.*` and `k.motion.*` are that kit's. rundr follows the system appearance unless the settings
  force one, so every surface has a light and a dark look in every theme.

The look comes from the kit and the chosen theme. What rundr adds is its information (spaces, agents, panes) and the terminal
itself: its ground, ink, cursor and selection are the theme's (`look::terminal_theme`, `app/src/look.rs`), its 16 ANSI colours rundr's own
(`theme::ansi_set`, tabulated against every theme in "Colour themes" below).

Where the code is: the foundation every feature draws with is the crate `crates/rundr-ui` (`theme`, `scrolls`, `progress_row`, `widgets`, `buttons`, `dialog`, `fuzzy`; see `docs/architecture.md`, "Crate map"). Below, `theme.rs`, `scrolls.rs` and
`progress_row.rs` are its modules, `change::next::dialog` (the dialog presets: `Spec`, `layer`, `cancel`, `primary`) is `rundr_ui::dialog` and the buttons of `change::next::frame` are `rundr_ui::buttons`; the app mounts them under the old paths.

## Tokens

Every value a design chose is in one module, `rundr_ui::tokens` (`crates/rundr-ui/src/tokens/`, mounted as `crate::tokens` in the app), named as OpenCode (Rune) names it. A view says what a thing *is*:
`radius::CARD`, `elevation::raised`, `.edge(c.border_muted)`, `motion::HOVER_FADE`. It never writes a border width, a radius, a shadow stack, a duration or a colour of its own:
`scripts/guardrails.sh tokens` counts those per file and kind (`scripts/guardrails/tokens-exceptions.txt`) and the numbers only go down. A value a view needs that is not below is added here first,
with its OpenCode name.

### Colour (`tokens::Colors`, `tokens::colors(dark)`; the values are the theme in force's `Pal`)

| Token | `Pal` field | Use, and only this |
|---|---|---|
| `deep` | `bg_deep` | the window, the titlebar, the sidebar, the seams between cards |
| `base` | `bg_base` | every card, the headers inside one, the terminal's ground |
| `layer1` | `layer1` | a raised control on a card: menus, dialogs, toasts, settings groups, the segmented track |
| `layer2` | `layer2` | the one active panel tab, a launcher card's hover, the selected segment, a skeleton bar |
| `layer3`, `layer4` | `layer3`, `q.layer4` | keycaps and progress tracks; the grey primary button |
| `hover`, `pressed`, `row_active` | `hover`, `pressed`, `row_active` | alpha washes: every row, tab and ghost button under the pointer; a press and the selected row; a keyboard-lit list row |
| `border_muted`, `border`, `border_strong` | `border_muted`, `border`, `q.border_strong` | alpha hairlines at 8, 10 and 20 %, so they take the ground's hue: a rule under a header; an edge on an inner card; a hovered edge, a scroll thumb under the pointer |
| `text`, `muted`, `faint` | `text`, `muted`, `faint` | names and the focused thing; secondary words; dim words, counts, placeholders |
| `icon`, `icon_muted`, `icon_faint` | `icon`, `icon_muted`, `icon_faint` | active, at-rest and disabled glyphs |
| `accent`, `interactive`, `focus` | `accent`, `interactive`, `v2.border_focus` | links and the done mark; the drop line and a gutter `+`; the keyboard ring, never a selection |
| `success`, `warning`, `danger`, `info` | the same | status dots and rings, diff counts, destructive buttons; never a header's text |
| `scrim`, `dim`, `selection`, `frost` | the same | behind a modal; behind a destructive confirm; selected text (accent at 30 %); a control floating over scrolling content |

`border_weak` is retired: it was a solid grey that `palette::kit_from` never mapped, the same `#282828` / `#dbdbdb` in every theme. `theme::kit` maps the kit's own field onto
`border_muted`, so the kit's components follow the theme, and a view names `border_muted`. (Older paragraphs below that say "a 1 pt `border_weak` rule" mean that rule, now `border_muted`.)

### Borders (`tokens::border`)

A rule or an edge is a 0.5 pt alpha hairline (rune snaps a border under one pixel to one: crisp at 2x and at 1x). The width and the colour are not chosen at the call site.

| Token | Width | For |
|---|---|---|
| `.edge(c)` / `HAIR` | 0.5 | an edge on an inner card (`border`), a ring on a launcher card |
| `.rule_top(c)`, `.rule_bottom(c)`, `.rule_start(c)`, `.rule_end(c)` | 0.5 on one side | a rule under a header, over a footer, beside a rail (`border_muted`); drawn in the element's own box |
| `rule_h(c)`, `rule_v(c)` | one device pixel | a rule that is an element of its own: between sidebar sections, in a settings card |
| `.line(c)` / `LINE` | 1.0 | a field's edge while it has the keyboard, a mark's outline |
| `.ring(c)` / `RING` | 1.5 | the ring of a status mark, an empty checkbox |
| `.selected(c)` / `SELECTED` | 2.0 | the chosen picture card |

### Elevation (`tokens::elevation`)

OpenCode's three stacks of four shadows each (`Pal::raised`, `floating`, `overlay`), a dark and a light half. A thing that sits in the window is `raised`, what sits on it is `floating`,
what covers it is `overlay`.

| Token | Dark | Light | What gets it |
|---|---|---|---|
| `raised` | 2/4 and 1/2 drops at 30 %, a 0.5 ring at 16 % white, a lit top edge at 6 % white | 2/4 at 4 %, 1/2 (spread −1) at 8 %, a 0.5 ring at 12 % black | the pane cards, the Changes, Files, Settings, Automations and empty-window cards, the peek's card |
| `floating` | 8/16 and 4/8, ring, lit edge | 8/16 at 4 %, 4/8 at 8 %, ring | menus, popovers, toasts, a dragged row or tab |
| `overlay` | 16/32 and 8/16, ring, lit edge | 16/32 at 4 %, 8/16 at 8 %, ring | dialogs, the palette, sheets, the peek window, the drawer |
| `lift` | 1/2 drop, ring, lit edge | 1/1.5 drop, ring | a neutral button |
| `ring_in(c)`, `ring_out(c)` | a 0.5 hairline just inside, just outside the box | | an inner outline that is not a border |

The values were measured on the window, not copied from the table: the left edge of a pane card on the dark ground is `#080808`, `#070707`, `#060606`, then the ring `#242424`, then the card's `#161616`; in light
`#fafafa`, `#f9f9f9` … `#f6f6f6`, the ring `#d6d6d6`, then `#ffffff`. A card whose own element clips (`clip_rounded`) has no shadow, because a clip cuts the element's own shadow: see "Cards on a ground".

### Radius (`tokens::radius`)

| Token | pt | For |
|---|---|---|
| `MARK` | 2 | a keycap, a badge, the resize pill, a scroll thumb |
| `SMALL` | 4 | a menu row, the 20 pt close, a 24 pt action, a 16 pt avatar tile, a field in a dialog |
| `CONTROL` | 6 | a button, a tab, a row, a field, a menu's surface, a wash |
| `CARD_INNER` | 8 | a toast, a launcher card, a settings group, an inner card |
| `CARD` | 10 | a pane, the Changes, Files, Settings, Automations and empty cards, the peek |
| `POPOVER` | 12 | the palette, a list popover, a large dialog |
| `SHEET` | 16 | a sheet's top corners |
| `round(size)` | size / 2 | a dot, a ring, a pill |

Retired: 3, 3.5 (but for dots), 5, 7, 9 and 14. The old 5 and 7 are `CONTROL`.

### Space (`tokens::space`)

| Token | pt | For |
|---|---|---|
| `S1` … `S8` | 2, 4, 6, 8, 12, 16, 24, 32 | gaps and paddings |
| `INSET`, `SEAM` | 8, 8 | a card's distance from the window and from the sidebar; the gap between two cards, which is also the resize hit area |
| `H_SLOT`, `H_SMALL`, `H_CONTROL`, `H_LIST`, `H_SEARCH`, `H_BAR` | 20, 24, 28, 32, 36, 48 | a close, a small action and a terminal pane's header, every button/tab/row/field, a palette row, a list's search row, a card header that holds controls |
| `W_SIDEBAR` (`_MIN`, `_MAX`), `W_COLUMN` | 240 (136, 640), 696 | the sidebar; prose, an empty state and a settings column |
| `ICON`, `ICON_ROW` | 16, 14 | a glyph in a 28 pt slot; the lead of a row |

### Type (`tokens::ty`)

| Token | Size / weight / line | For |
|---|---|---|
| `UI`, `UI_MED` | 13 / 440 / 16, 13 / 530 / 16, tracking −0.04 | chrome words and secondary words; names, tab titles, buttons |
| `SECTION` | 12 / 530 / 16 | sidebar section heads |
| `UI_SMALL` | 12 / 440 / 16 | captions under rows |
| `COUNT` | 11 / 530 / 16, tabular, +0.05 | counts, avatar initials, keycaps, badges |
| `BODY`, `TITLE` | 13 / 440 / 20; 15 / 530 / 20, −0.13 | the sentences and titles of a dialog or an empty state |
| `MD`, `H1`, `H2` | 14 / 440 / 22.4; 17 / 600 / 24; 15 / 600 / 24 | prose |
| `CODE` | 13 mono / 20 | code blocks |

Retired in chrome: 10.5, 11 / 440 / 12, 12 / 500 / 18, 12 / 400 / 18 and weight 700. (The tokens declare the roles; the views move onto them surface by surface.)

### Motion (`tokens::motion`)

| Token | Curve | For |
|---|---|---|
| `INSTANT` | none | a row, tab or button's hover fill, both ways |
| `HOVER_FADE`, `reveal(e)`, `conceal(e)` | tween 0.15 ease | what *appears* on hover: the pane header's zoom and grip, the Changes view's row actions |
| `CONTROL`, `OVERLAY`, `DISCLOSURE` | spring 0.2, 0.24, 0.3 | a state change, an open or close, layout that moves (the kit's `k.motion.*`) |
| `POPOVER`, `POPOVER_CLOSE` | spring 0.12, 0.096 | a popover or menu opening, closing (the vendored popup) |
| `PANEL` | spring 0.3 | the sidebar and a side panel |
| `GLIDE` | spring 0.26 | the selected-row wash moving between rows |
| `TOAST_MOVE`, `TOAST_FADE` | tween 0.28 `(0.2,0,0,1)`, 0.16 ease-out | a toast taking its place, fading (the vendored stack) |
| `SHEET_IN`, `SHEET_OUT`, `SHEET_EASE` | 0.24 s, 0.2 s on `(0.2,0.8,0.2,1)` | a sheet sliding up, down (the narrow drawer) |
| `PILL_DELAY`, `PILL_IN`, `PILL_OUT` | 0.2 s then tween 0.15; tween 0.11 | the resize pill |
| `CHEVRON`, `PEEK_*`, `TAB_PULSE` | tween 0.15; 0.08 s, 0.18, 0.13; tween 0.18 | a disclosure chevron; the sidebar peeking from a rail; a busy tab |
| `TAB_PREVIEW_DELAY`, `TAB_PREVIEW_SKIP` | 0.75 s, 0.5 s (counts, not curves) | how long the pointer rests on a tab before its hover card shows; how soon after a card closed the next tab's shows at once (`tab_preview`, driven by the app's clock) |

### Cards on a ground

Everything that holds content under the titlebar is a card on the `deep` ground, and the ground shows between and around the cards:

- **A card** is `raised`, `radius::CARD`, filled `base` (a pane: the terminal's own ground, which is `base`). It is `INSET` from the sidebar, the right edge and the bottom of its area (`card::area`;
  the top is the titlebar's own 44 pt, whose controls sit 8 pt in) and `SEAM` from the next card. **Each pane of a split is its own card.** The seam is space, not a line: nothing is drawn in it at rest, and a
  2 pt `focus` line only while it is dragged. Its hit area is the whole 8 pt.
- **Two elements.** `card::raised(p)` is the card (fill, radius, shadows; the key and the size are the caller's) and holds one child, `card::clipped(content)`, which cuts the content to the corners. A card that
  clipped itself would have no shadow, because `clip_rounded` clips "this element and its descendants" (the first render of this change drew none). OpenCode's `card_frame` is built the same way.
  A card that flies (a pane, the peek: `matched_crop`) holds its content unclipped instead: a clip inside a flight takes the flight's landed rectangle, and the header and the first lines are hidden while it
  flies (seen in a render at 0.52 s of a split). A terminal's bottom corners are then the terminal's own, which paints no ground over the card's.
- **No bands.** A header, a peek bar, a sub-bar, a footer has the card's own fill and a 0.5 pt rule against the content (`.rule_bottom(border_muted)`, `.rule_top(border_muted)`), never a grey of its own.
- **Light.** The card is `#fff` on `#fafafa` (1.04:1) and reads as a card only by its rim and its shadow: the light half of `raised` is a 0.5 pt ring at 12 % and drops at 4 % and 8 %.
  `app/tests/design.rs` measures both from the render.
- **Overlays** keep `floating` and `overlay`; a peek is an `overlay` window on the `deep` ground with a `raised` card inside it, 8 pt in.

## Surfaces

| Surface | Built from | Where |
|---|---|---|
| Window frame | herdr-app's arrangement: the sidebar is the whole left side, full window height; right of it a column of the tab strip over the panes. The band (44 pt at zoom 1, `titlebar::band`) is shared by the sidebar's top strip and the tab strip, and both are `.window_drag()` regions (buttons in them keep their presses). The macOS traffic lights sit over the sidebar's top strip; `titlebar::lights` is what rune reports (`ChromeInsets::leading`, 0 in full screen and off macOS), divided by the zoom, and `Rundr::sidebar_width` makes a rail at least as wide as they are (`state::rail_width`: lights + 4, so 80). The tab strip clears whatever the sidebar's width leaves of them (`titlebar::tabs_room`: nothing now; all of them for a sidebar that is not there). Windows' caption buttons are the tab strip's trailing inset (`WindowTitlebar::from_insets`) | `views/mod.rs`, `views/titlebar.rs`, `views/sidebar/mod.rs` |
| Titlebar tab strip | a row of 28 pt controls on the 28 pt grid in the 44 pt band: the kit `WindowTitlebar` and `TabStrip` (OpenCode's anatomy: the selected tab is opaque `layer2`, names fade out at the cut instead of an ellipsis, a close button on hover and on the selected tab, a status dot when the tab's agent needs you: the kit's `TabWords`), then the new-tab `IconButton`, then, at the trailing edge, **Changes** and **Files** as 28×28 `IconButton`s (`titlebar-changes`, `titlebar-files`) whose tooltips say the label and the key (`tip_keys`: "Open changes" with the caps of `change.open`, "Open files" with those of `files.open`), 8 pt from the window's edge. Each is drawn only while its view's tab is closed (while open, its tab is in the strip and is selected: a second control beside it only did what the tab and `cmd-1`…`cmd-9` do). A strip that scrolls has edge fades (24 pt, kit) and one more 28 pt button, **all tabs** (`tabs-all`), that opens a menu listing every tab with its state (`Rundr::tabs_menu`, `opencode-ui`'s `Menu`: a check on the shown one, a dot on one that needs you); picking one selects it and scrolls it into view. **A tab's hover card** (`rundr_ui::preview`, driven by `views/tab_preview.rs`): resting on a real tab for `TAB_PREVIEW_DELAY` (0.75 s, OpenCode's) shows a floating `layer1` r8 card 8 pt under the tab, at most `W_PREVIEW` (320) wide, with the space's name, the tab's title and a line per pane (title, and for an agent its state, how long, and what it is doing); while the pointer hops to another tab within `TAB_PREVIEW_SKIP` (0.5 s) of a card the next one comes at once. It is never a target (the pointer passes through), draws no transition, and goes on any key, a press on a tab, a menu, a drag or the pointer leaving; after a key the same tab does not ask again until the pointer has left and come back. The machine is `rundr_ui::tab_preview` (a pure table-tested `State`/`Event`/`step`); the clock is the app's (`Tx::clock`, `Tx::wake_at`), so a window with a card up draws nothing more. The Changes and Files tabs have tooltips, not cards. The palette, machines and settings have no button here: `app.palette` is `ctrl-shift-p` (`cmd-shift-p`), `app.settings` is `ctrl-,` (`cmd-,`) and the sidebar footer's Settings row, `app.machines` is the palette's "Machines" entry | `views/titlebar.rs`, `views/tab_preview.rs`, `crates/rundr-ui/src/{tab_preview,preview}.rs` |
| Changes tab | the Changes view as a tab of the strip, a decision of Wes's: **the kit's own tab** (`TabItem` after the real ones, so the same pill, 16 pt icon slot, title, close button, hover, separators, width sharing, `matched("tab-rundr:changes")` and strip motion as a real tab; nothing about it is drawn by hand) with `icons::CHANGES` as its icon, always last. It exists while the space's Changes view is open (`ChangeUi.open`), is the selected tab (the kit's `pressed` fill, `text_base`) while the view is in front (`ChangeUi.front`), and then no real tab looks selected (the shown real tab keeps its status dot meanwhile). Its label is "Changes", or the space's request reference (`!565`, `#12`; `forge::reference`) where it has one; its tooltip is "Changes" with the keycaps of `change.open`, and with a request "Changes · !565 · <title>". It is rundr's own, kept in `ui.json` and never in the layout the core syncs (`Document::capture` is byte for byte the same with it open, behind or closed: a test), so no other client sees it. It is **not draggable** (the strip's `on_drag` is replaced by one that does nothing; presses select it) and not a drop target: real tabs reorder among themselves, a drop on or after it lands last among them (`on_reorder`), and it stays put while one is dragged past. Pressing it shows the view (`open_change`); pressing a real tab shows that tab and leaves it (`leave_change`); its close button, a middle press, `tab.close` while it is in front (`ctrl-shift-w`, `cmd-w`) and its menu's Close tab close the view (`close_change`) and the real tab shown before it is back (the model's selected tab, which the view never changed). `tab.next` and `tab.prev` walk the real tabs and then it, in strip order, wrapping; `tab.select:N` counts it as position N = real tabs + 1; `tab.new` makes and shows a real tab, the Changes tab staying last. Commands that act on "the shown tab" or "the focused pane" (`tab.rename`, `tab.settle`, `pane.split`, `pane.close`, `pane.zoom`, `pane.go`, `pane.swap`, `terminal.show`, `terminal.right_click`, `terminal.open` and `terminal.keep` to `right` or `down`) are refused with an error while it is in front, naming a target (a script's `id`, `pane`, `terminal`) is not: nothing acts on a terminal that is hidden behind the view. A space with no real tab but an open view has a strip of this tab alone; closing it shows the pane area's empty state | `views/titlebar.rs` (`changes_item`), `change/mod.rs` (`CHANGES_TAB`, `Place`, `strip_places`, `show_place`), `dispatch.rs` (`needs_a_shown_tab`, `closes_changes_tab`), `change/request.rs` (`tab_words`) |
| Sidebar top strip | a `.window_drag()` row of the band's height with the sidebar toggle (`IconButton`, `sidebar-toggle`) at its trailing edge; on a rail under the traffic lights it is bare (they fill it) and the toggle is in the head row beside New space. The sidebar is `W_SIDEBAR` (240) wide unless the person has dragged it (the remembered width wins; 136 to 640; under 136 it is the rail) | `views/sidebar/mod.rs` |
| Spaces list | ONE row anatomy for spaces and agents (`rundr_ui::rows::Row`): 28 pt high, radius 6, a 16 pt lead (the space's avatar, or the branch icon on a worktree space nested one `INDENT` (14) under its checkout), the name at 13 pt/440 (530 and `text` on the shown row, `muted` otherwise; it **fades out at the cut**, no ellipsis; the program or what an agent is doing rides in the same run as a faint span) and ONE trailing mark (`rows::Mark`: a 7×7 dot, or the ring spinner): an agent's state first (needs you: a danger dot; working: the spinner; done: the accent dot), then an automation's waiting message (a clock), then the ahead/behind count (`↑3`, `↓71`), else nothing. Everything else is on hover, in the tooltip or in the menu: the change chip (`Rundr::change_entry`, a 20 pt slot holding the 14 pt **progress ring**: an arc for the share of lines seen, a disc once all are seen, "Open changes · N of M lines seen"; an empty ring for a linked worktree with commits its target lacks) is the row's action revealed on hover and focus and still runs `change.open` for the row's space while the row's press stays `space.select`; the `where` words (repository, branch), the request line with its state, ahead and behind in words, "not connected" and the automation's message are in the row's tooltip; the machine header's state is a dot with its words in the tooltip; there is no placeholder sentence ("No spaces yet", "No agents": the empty window is the card). Headers are neutral `muted` 12/500 with the count in the same run, a 28 pt row; `+` and the sort toggle appear on hover. The shown row has ONE r6 `pressed` wash per list that slides to the row pressed on `motion::GLIDE` (OpenCode's spring) and is instant when the list itself changes; the keyboard has the row's inset ring. Rows of one group drag to reorder (the app's drag machine: a 2 pt `interactive` line, the row lifted at scale 1.03) when none is nested and there is more than one; right-click is the space menu (New tab here, Open changes, Open files, Automations, Rename, Close space); a double press renames | `views/sidebar/{mod,spaces}.rs`, `crates/rundr-ui/src/rows.rs`, `spaces.rs` |
| Agents list | below the Spaces list, a divider and its own scroll: a header with the sort toggle on hover, neutral group heads (Needs you, Done, Working, Idle: the count in the same run; **no "Needs you" pill**: the danger dot and the sort order say it) and the one row above (`ag-<address>`): the program's 16 pt icon, the space's name, ` · program > title` faint in the same run, the age as the row's hover action (also in the tooltip), and the mark: the ring spinner working, a ring idle, a dot done, a danger dot blocked. A row that has a last activity line or sub-agents has a disclosure chevron (`ag-toggle-<address>`, before the mark) that unfolds a raised `layer1` r8 card under it of 24 pt rows ("Agent activity rows", below). With no agent the list is its head and nothing else | `views/sidebar/{mod,agents}.rs`, `views/activity.rs`, `agents.rs`, `activity.rs` |
| Sidebar footer | a 0.5 pt `border_muted` rule (`tokens::border::rule_h`) and the same rows (`Automations`, `Settings`, `Add machine`), 28×28 cells on the rail | `views/sidebar/footer.rs` |
| Space avatar | OpenCode's: a 16 pt square, `radius::CONTROL` (6), in the space's colour with the first letter of its name (`ty::COUNT`; the theme's `avatar_fg` where it is 4.5:1 against the tile, else black or white: `theme::space_letter`): in front of every space that is its own entry in the Spaces list; not on a worktree space nested under its checkout (the branch icon), sub-agent rows. The rail's cell is a 28×28 `rows::cell` with the avatar and a top-end dot for the state. The tile colours are the theme's `Pal::avatars` (the six herdr hue names map onto six of them, `theme::SPACE_MARKS`, so stored colours and the assignment rules stay herdr-compatible); the colour and letter rules are `space_colors.rs` | `views/sidebar/spaces.rs` (`avatar`), `space_colors.rs` |
| Worktree icon | herdr-app's `branch.svg` shape (three nodes, a line and a curve): rundr's own `icons::BRANCH`, 14 pt drawn on 14 units (circles of radius 1 on pixel centres, the line on a pixel column) so it is crisp at scale 1 (`icons::tests::the_worktree_icon_is_crisp_…`); in the kit's row icon colour (`icon_muted`, `icon_base` on the shown row) | `icons.rs`, `views/sidebar/spaces.rs` |
| Empty window, new tab | the composed empty card (`rundr_ui::empty`): the raised card of the surface, the column sitting high (`TOP_EMPTY`, 96 pt under the card's top), a faint 56 pt mark at 10 % and, under it, launcher rows (`H_LAUNCHER` 41 high, `W_EMPTY` 560 wide at most, r8): each is a real command (no spaces: New space, Add machine, Automations; a space with no tab: New terminal, Open changes, Open files, New space, Automations). There is no filled button and no sentence the sidebar repeats | `views/main_area.rs` (`empty`), `crates/rundr-ui/src/empty.rs` |
| Terminal panes | each pane is its own card on the deep ground (`card::raised`, 8 pt seams, "Cards on a ground"); a 24 pt header in a split with the card's own fill and a 0.5 pt rule under it: the program icon (the grip replaces it on hover, a fade), the title (`text` focused, `faint` otherwise), `IconButton`s for zoom (revealed on hover and keyboard focus on `HOVER_FADE`) and close; the grid is `rundr-term` | `views/main_area.rs` |
| Changes view | in place of the pane area while its tab (the Changes tab, above) is the selected one (`change/`, state in `Rundr.changes`, whether it is open and in front, its mode and cursor in `ui.json`, never in the synced layout): a header of two rows on one grid (the first names the change and holds the mode and close, the second is a 28 pt sub-bar of figures and tools, one measure per mode: "The Changes header, two rows", below), the diff, a kit `TextInput` for `/` search, a 28 pt footer (the keys typed so far at the left, then at most four keys for what is under the cursor, the most useful first and never one for something that does nothing here, the last always `? all keys`; blank while a dialog, popover or panel is open, one 14 pt inset in every mode; the cursor's `file 1 of 4 · hunk 2 of 5 (3 counted) · line 10` at the right, its tooltip the row's own number; "Keys: one grammar", below). `q` (`change.back`) takes off what is over the diff one at a time (the file picker, the composer, a panel, the file buffer, the selection, the search) and with none left closes the tab; `Escape` (`change.peel`) takes off the same things and then does nothing: it never closes the tab (too easy to lose it by reflex), and it still drops keys typed so far first. The rows are the app's own over the kit's `DiffState` (parsed files, collapsed files, the unchanged lines still hidden and `DiffState::expand`): the kit's `DiffView` names a hunk by its `@@` numbers, draws no header where nothing is collapsed above a hunk, cannot re-word its collapse row, has no cursor and tints no search hits. A hunk's header is its signature (`path:line` when git found none); the cursor row is the kit's `info` wash with a `border_focus` bar. The unchanged lines between hunks are a bar that reads "N unchanged lines" and, in `text_muted`, their line numbers (`17–37`), with three pressable targets (each a 24 pt button with a tooltip): column A's expand icon opens all of them (so does pressing the row, `Enter` and `z o`), and a chevron up and one down after the text open `EXPAND_STEP` (20) more unchanged lines (`z k`, `z j`; after a file's last hunk only down, there being no hunk below to grow from). Progress has three measures that never stand in for each other ("What progress means", below): a changed line is *seen* once it has stayed in view for the dwell (600 ms, `RUNDR_EXPLAIN_DWELL_LINE_MS` overrides it) while the window is active, the view is in front in Review, nothing floats over it and the person has moved in the diff since Review was entered (a motion key or the wheel; a mode key, a source change, a header press or an overlay is not movement and starts the wait again); a hunk or a file is *viewed* only when the person says so: `m` marks the cursor's hunk and `M` every hunk of its file (and, on a file, takes the cursor on to the next file's header; on a file that is not counted nothing happens and the footer says "not counted"), as the file's box does; lock files, deleted files and binary files never count. A seen line carries a 2 pt mark in column A, a hunk's header a check once it is viewed (its tooltip has "n of m lines seen"; no fraction is drawn), a file's row its box and nothing else (no bar; "not counted", and all the status words of the row, "Added", "Renamed", "collapsed", "not counted", "whitespace only", are `small`/`text_faint` proportional: colour lives in the tree's status letter); the file being read has its row pinned at the top of the diff (`sticky-file`). With a walkthrough in the session, Review has a 280 pt rail on the left (`layer_01`, kit `SidebarSection` and `SidebarRow`s: number, title, file name, a 16 pt box that is a check once the step is done and a dash with the tooltip "context only" when its excerpt has no changed line) and a strip above the diff, "Step n of m" in `text_xsmall_medium` and the step title, for the step that owns the hunk under the cursor; after "Open in Review" the strip's end has a "Back to step n" (or "Back to the rest") button, the footer's first hint is `w back to step n`, and `w` goes back where it came from; `space s` moves the keys between rail and diff. Where the Changes card is under 900 pt wide, or the code column would be under 720 pt beside the rail and the file tree, the rail is not drawn: "Step n of m" in the strip is a button that opens the steps as a dropdown (`space s` opens it too; "The Read layout", below); in a window under 1440 pt the file tree stays away by default while the rail shows (`space t` shows it, and the rail then folds to its dropdown), a remembered choice of the space winning where there is room ("Width", below). Loading, empty ("Nothing ahead of origin/main", and a line that says the branch has no changes beyond it: nothing in it suggests something is wrong; "Show uncommitted changes" where the tree is dirty), failed (a "Try again" and a "Close"), another machine and "No walkthrough yet" are plain centred states, each with the next action where there is one | `change/view.rs`, `change/header.rs`, `change/layout.rs`, `change/mod.rs`, `change/rows.rs`, `change/keys.rs`, `change/grammar.rs`, `change/gate.rs`, `change/cover.rs`, `change/dwell.rs`, `change/steps.rs`, `change/notices.rs`, `change/tree.rs` |
| Source picker | the control at the left of the Changes view's header and the list it opens (`change/commitpick.rs`, `change/commits.rs`): the kit's `Button` (`GhostMuted`, `Large`, the branch icon, the words as a custom label: the source in weight 560 cut with an ellipsis, then a 16 pt `icon_muted` chevron; at most 440 pt and shrinking before anything else in the header, `.expanded` while open; off while the change is empty and the tree clean) that does not take the keyboard (`view::leaves_keys`); its words are "All changes" (the commit count is the sub-bar's, "3 commits · vs origin/main") or "3 of 7 · the subject", its tooltip names the commit and its parent. The list is the kit's popover pieces (`popover::anchored`, `popover::raised`, `scrim`; the kit's combobox cannot hold these rows): 560 pt wide, a 36 pt borderless `TextInput` with the search glyph over a `border_weak` divider, 28 pt rows in a virtual column at most 336 pt tall, a divider and a 32 pt footer in `small`/`text_faint` that says "Removed lines count in All changes only". A row is a 16 pt slot (the kit's `check_small` in `success.icon` only for a commit whose files are all viewed: in its own view, or, for a commit that removed nothing, the files of All changes that hold its added lines), the short id (`mono`, 64 pt, `text_muted`, `text_accent` for the commit shown), the subject (`ui_compact`, `text_base`, cut), "merge" (`small`, `text_faint`) for a merge, the age (`small`, `text_faint`: "2h ago"), and a 72 pt right-aligned block of `+N` in `success.fg` and `−M` in `danger.fg`; the first row is "All changes" (`text_accent` while it is shown) with its commit count and figure in `small`/`text_faint`; the highlighted row is `hover`. Keys in the field: arrows and `ctrl-n`/`ctrl-p` (wrapping), PageUp/PageDown, Home/End on an empty field, Enter chooses, Escape closes; a press chooses | `change/commitpick.rs`, `change/commits.rs` |
| Palette | `opencode-ui`'s LIST look (`views/palette.rs`, built from `popover::surface`, `search_row`, `List`, `option_tx` as the Changes view's file palette is): a 12 pt `layer1` surface under the window's top (`change::next::files::place`), a 36 pt search row over a half-point rule (`palette-input`), group headers (Recent, Commands, Spaces, Tabs, Agents: `palette-group-<name>`), 32 pt rows 2 pt apart (`palette-row-<n>`, its name in `words/label`; the lit row says what the command does in `words/about`, muted, at most 280 pt wide so the name is never what shrinks: one short plain sentence from `views/palette_about.rs`, never the command table's help, and none for a command as plain as its name) with the command's keys as kit `Keybind` caps at the end (`keys`). Ranking is `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2, ported line for line, the matcher Desktop's lists filter with) over the titles; typed, groups are whole and ordered by their best match; empty, the commands last run (`Ui.recent` in `ui.json`, five, newest first) are under "Recent" and not listed again below. Down/Up/ctrl-n/ctrl-p wrap, PageUp/PageDown/Home/End jump, Enter runs, Escape closes. "Theme…" (`app.color_theme`) opens the theme picker | `views/palette.rs`, `views/palette_about.rs`, `theme_picker.rs` |
| Peek overlay | a rundr surface: an `overlay` window on the deep ground, 8 pt padding, holding a `raised` card with a 36 pt header (the card's fill, a 0.5 pt rule under it) over a live terminal; the kit has no such surface | `views/overlays.rs` |
| Dialogs: confirm, rename, keys help, machines, add machine, walkthrough instructions, send review, notes list, repository search, summary, Which agent?, New worktree, paste and link questions, a send that was not typed, what rundr sees in a terminal | `opencode-ui`'s dialog presets through `change::next::dialog` (`Spec`, `layer`), in every view of the window, classic Changes view included: Normal (480 wide, `layer1`, 6 pt corners) for confirm, rename, machines (`machines-list`, rows `machine-row-<n>`, "Close" and a filled "Add machine"), add machine (`add-machine-body`: the ssh config's hosts as 40 pt rows, the typed target, a filled "Add"), the walkthrough instructions (`instructions-*`: the repository, which instructions apply, a field with its counter, a ghost "Clear" at the footer's left, "Cancel" and a filled "Save"), "Which agent?" (`change-ask-agents`, rows `ask-agent-<n>`, `ask-agents-keys` at the footer's left), the terminal's paste and link questions ("Terminal safety, find and prompt jumps", below) and **a send that was not typed** (`send-refused`, `views/send_refused.rs`: your own send, the question to the agent, notes, Rewind's Send, when the screen says something asks, text is on the input line or rundr cannot tell: the title is what rundr sees, "Claude Code in herdr-core is asking a question", the body says nothing was typed and why with the text that would have gone in a `layer2` box, the footer is a ghost "Cancel" that is focused (Enter types nothing), a ghost "Type anyway" only where typing cannot answer anything (`send-refused-anyway`) and the one filled "Copy instead" (`send-refused-copy`)); Large (680 wide, `bg_base`, 12 pt corners) for the keys help (`help-list`, a search row, one row per command with its keys as caps), the send review (`send-item-<n>`; Cancel is the focused button, so Enter sends nothing), the notes list, the repository search, the summary (one implementation of the search for both views; "Export notes" is the one filled button of the notes list and the summary) and **what rundr sees in a terminal** (`why-terminal`, `views/why_terminal.rs`: rows `why-fact-<n>` of a muted 150 pt label and its value, then `why-decision-<n>` for each way of typing, a muted hint line; a focused ghost "Close" and a filled "Copy details"). A title 15/530, a ghost button for what leaves things as they were, the one filled button naming what it does; Escape, the cross and a press outside close; under 768 pt wide each is its sheet. The classic dialogs of the Changes view have no kit `Dialog` left. New worktree is the Tall preset ("New worktree", below) | `views/overlays.rs`, `views/send_refused.rs`, `views/why_terminal.rs`, `change/next/dialogs.rs`, `change/next/send.rs`, `change/next/dialog.rs`, `change/panels.rs` |
| Walkthrough instructions field (Settings page) | kit `TextArea` (`explain-instructions`) and its counter (`explain-instructions-count`), the row's whole width, in the Walkthrough section's "Instructions" card; written at once, as every setting is | `settings_page/walkthrough.rs` |
| Toasts (at most 3, the ones the stack draws) | `opencode-ui`'s toast stack (`toast::view`): the host feeds it from `toasts.rs`'s queue (`Rundr::show_queued_toasts`), its timers pause while the window is hidden (`on_visibility`), a failure carries a "Copy details" button (`ToastAct::Copy`), the "Open request" action is a `ToastButton` | `toasts.rs`, `change/next/host.rs`, `main.rs` |
| Settings page | a page of the main window (`settings_page/`), in OpenCode's pattern (`features/settings`): a rail 200 or 240 wide (Back to app, a search, one item per section, each `settings-nav-<section>`), and a column at most 720 wide of a section title, a muted description, and cards: a group title 13/530 over a `layer1` card of 6 pt corners with a 1 pt `border_base` rule between rows; a row is at least 48 high, its words at the left (a label over a muted description, `<key>-words`, which shrink and wrap before the control does) and its control at the right. The controls are the kit's: `SegmentedControl`, `Switch`, `TextInput`, `TextArea`, `Combobox`, `IconButton`, `Button`. Every `Settings` field has an `Entry` (`settings_page::registry()`: key, section, group, title, detail, the fields it edits, the words the search also finds) and a test holds that none is missing; the search filters the entries of all sections, each in its card, and also lists matching shortcuts. **Appearance**: the theme as 47 cards (`theme-<id>`: a picture of the theme in its own colours, its name, an outline in `border_active` on the current one: `border-focus` is never a selection) with a search (`theme-search`) and System/Light/Dark, the accent (`accent-<name>`: eight swatches or the theme's own; it tints `text_accent`, `icon_accent`, `bg_accent` and the focus ring of the `Pal` and `Kit` the window is built with, `theme::pal`/`theme::kit`), coloured file icons, the Changes view, zoom, the code font, the terminal font and size. **Walkthrough**, under "Model" (a card keyed `walkthrough-model`, which "Choose model…" scrolls to): **Provider** (`explain-provider`), a `Combobox` listing Auto, every provider omp lists (`omp models --json`; each has a kind from `rundr_explain::generator::catalogue::ProviderKind`: `oauth`, `custom` or `not logged in`, never chosen) and Claude Code (its detail says why it cannot be used); **Model** (`explain-model`), a searchable `Combobox` of the provider's chat models ("Provider default" first) or, for Claude Code, a `TextInput` for an optional alias; **Environment for custom providers** (`explain-env`, field `explain-env-input`, shown unless Claude Code is the pick; `explain_env`: exact variable names, `Settings::clamped` keeps only exact names, once each, and never `HOME`, `PI_*` or `OMP_*`). The keys written are `explain_cli`, `explain_model` and `explain_env`. The page reads what omp and claude offer on a worker thread each time it opens (`models::begin_offer`; nothing is cached on disk; never in a scene or a test): a spinner row meanwhile, an `explain-error` row with the reason and "Retry" where omp cannot be used, and a saved model omp does not list is shown as "<model> (unavailable)" and kept. In-process tests measure that every control ends inside its row at 1000, 1280 and 1600 pt for every pick and state | `settings_page/`, `settings.rs` (`ModelPick`, `clean_env_names`) |
| Ask the agent prompt, its list and the toast's button | the prompt is a row under the diff built like the search's (`change-ask`, kit `TextInput` `change-ask-input` with a leading `ic::TERMINAL`, the placeholder and label "Ask the agent about <path>:<lines>", a trailing `small`/`text_faint` "Enter sends · Escape cancels"); the list is a kit `Dialog` (`change-ask-agents`) of 28 pt rows; the composer's button is a kit `IconButton`; the toast's button is the kit `Toast`'s own action | `change/ask.rs`, `change/askview.rs`, `requests/ask.rs`, `views/toasts.rs` |
| Send review: its button | the kit's `Button`, `Neutral`, with the shared caveat mark (`caveat-send`) beside it when it is off; the preview and the dialogs of a send going on and of one that failed are the `Large` and `Normal` presets above (`change/next/send.rs`): the confirm button is the only filled one on its screen, and Cancel (focused when the dialog opens, Tab reaches the confirm button) means Enter sends nothing (a send is "Sending a review (the one write to a forge)", below) | `change/send.rs`, `change/sendview.rs`, `change/next/send.rs`, `views/overlays.rs` (`Overlay::SendReview`), `views/toasts.rs` |
| Files tab and button | built like the Changes tab and button: the kit `TabItem` `rundr:files` (icon `ic::FILETREE`, label "Files", after the Changes tab, never dragged, closed by its cross or `tab.close`), selected while the pane is in front (`Ui.files[space].front`), then no other tab looks selected; the trailing button "Open files" (`titlebar-files`, same 26 pt pill as "Open changes", beside it, drawn only while the pane is closed). For a space on another machine the button is there in `text_faint` with the reason as its tooltip ("Files are read on this computer only"), and the space menu's row is off with the reason beside it | `views/titlebar.rs`, `menus.rs`, `files/mod.rs` |
| Files pane | in place of the panes while its tab is selected (`files/`, state in `Rundr.files`, open and front and the tree's width and open folders in `ui.json`, never in the synced layout): the Changes card's frame (`CARD_RADIUS`, `bg_base` on `bg_deep`, `INSET` at the right and bottom), a 40 pt strip (the tree toggle, the file tabs, a 40 pt `layer1` hover) over a 0.5 pt `border` rule, the tree column (default 280, 200 to 480, 0.5 pt `border_muted` hairline and a 6 pt resize handle) and the viewer. Under 640 pt the tree and the file take turns (the toggle swaps them). Tabs are 28 pt pills in the Changes tab's look with the file's badge, the name (the preview tab in italic), a dot while the disk changed under the tab, and a close cross that shows on hover or on the shown tab; a middle press closes, a double press keeps, a secondary press opens the tab menu | `files/view.rs`, `files/tabs.rs` |
| Files tree | the kit's `Tree` (`FileTree`, keyed `files-tree`; rows keyed by path) on OpenCode's measures (`.desk/opencode-rune/STUDY.md`): 40 pt filter row with the 28 pt filter field (`opencode_ui::panel_chrome::filter_field`, "Filter files") and three 24 pt tools (funnel with a menu of "Show ignored files" and "Show hidden files", expand all, collapse all, each with a tooltip), 28 pt rows, 21.5 pt a level, the file's badge, the name in `text_base` where git says the file changed and `text_muted` where not, git's letter in a 16 pt tail slot (11 pt, 530: added and untracked in `success`, deleted and conflicts in `danger`, others `text_muted`; a folder with a change under it has a 6 pt dot in `icon_muted` there), ignored, linked and special entries dim, the cursor row on `layer2`. Tests: `files::tests::the_tree_is_measured_as_opencode_s_is`, `app/tests/files.rs` for the inks | `files/treeview.rs`, `files/tree.rs` |
| Files code and previews | the code is `opencode-code-view`'s `CodeViewer` (the file view; `on_scroll` is the vendored patch 0011): a 48 pt head (the path with the file's name in `text_base`, "33 lines · 913 B", the selection's badge "L12–14", the Source or Preview `SegmentedControl` where the file has a second look, and 24 pt tools: wrap, find, go to line, copy path, open in editor, ask), the find bar (`FindBar`, the code view's own) and a go-to-line bar (32 pt, `layer1`, `p.raised`) at the top right. A page is the kit's `Markdown` on `opencode_ui::style::markdown_style` in a 696 pt column, a diagram `change::mermaid_view` (`Home::Files`); a picture the kit's `Stage` over an 8 pt checkerboard of `bg_base` and `layer2` (`files-checker`, pinned over the same rect as the picture, `artifact-media`); a table OpenCode's `table_view` (sticky header on `layer1`, 28 pt virtual rows, columns `48 + 7.5 × characters`, a 24 pt copy button over the end of the cell under the pointer). A state is one line, centred, in `text_muted` ("Binary file · 2.0 kB", "Too large to show · 3.0 MiB (the limit is 2 MiB)", "Deleted on disk · old.rs", "Reading the file…", a pipe's reason); the "Changed on disk · Reload" and "Deleted on disk" notices are a chip at the bottom centre | `files/view.rs`, `files/code.rs`, `files/preview.rs` |
| Scrollers | every scrolling surface (`scrolls.rs`; the vendored viewers and menus through patch 0013): while the content overflows 8 pt of its width are the bar's (a spacer, `<key>-gutter`, so `<key>-rows` is the viewport less 8), and the bar is `ScrollView`'s overlay pill in `scrollbar.css`'s sizes: a 4 pt `border_muted` pill 2 pt in from the edge (`border_strong` under the pointer), shown while the pointer is over the box or it scrolls, held 800 ms (rune-kit's `ScrollView` hold; its fields are private, so 750 is not reachable) and faded; it is rune's live-value bar and draws no frame once the hold has run out (`app/tests/scrolls.rs`). Where content is cut under an edge the edge fades (`Cue::List` 8 pt, `Cue::Body` 16 pt, `Cue::Side` a 16 pt feather; only while something is hidden under it). Boxes that something else builds (the palette's and the pickers' `popover::List`, Search in files' results among them, drawn menus, the classic diff's virtual rows, a table, the narration caption) have the pill over their edge without a gutter; the notes-to-the-agent preview's body is a dialog body (`dialog-body`, with the gutter). The rewind scrubber is Rune's own strip and does not scroll; a tip card never covers the strip (below, "Narrow windows"). The terminal's scrollback is the terminal's own (OpenCode's terminal does not use this bar); the story `scroller` draws a box that overflows and one that fits |
| Progress row | `progress_row.rs`, the one component every fraction is shown with (OpenCode's usage row): a label 13/530 at the left, the value at the right 13/440 tabular, a 4 pt bar under them (`layer_03` track, `text` fill, radius 2); optional muted detail under the label and figures before the value. Used by the Summary dialog (`summary-files`, `summary-lines`, `summary-hunks`, `summary-looks`; the classic Summary's two), "By kind" in both Overviews and the closing summary (`overview-kinds-grid-<kind>`), and the steps done above the walkthrough's step list (`steps-progress`) |
| Settings picture cards | the choices that change a layout are cards (`settings_page/cards.rs`, after OpenCode's Interface layout): Changes view (Classic, Next), diff layout (Unified, Split), walkthrough layout (Read, Play); 120 × 78, 10 apart, a picture of the layout in the theme's tokens, the chosen one with a 2 pt border and a check |
| Settings lit row | `app.settings:<row key>` (the palette's "Settings: <row>" entries, one for every row, listed once something is typed), Enter in the page's search and a section pressed while the search shows counts open the row: scrolled to, an accent wash (`<key>-reveal` over the row) that is whole for 50 ms and fades over 1.8 s on the app's clock; nothing is kept after it (`settings_page/reveal.rs`) |

## Rules

1. **Tokens only.** Colours, borders, radii, spacing, type, elevation and motion are `rundr_ui::tokens` (above), over the kit built for the chosen theme (`k.c.*`, `k.ty.*`, `k.motion.*`, or
   `theme::pal(dark)` where `opencode-ui` draws). No colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`, which hold the 16 ANSI colours of the terminal and the terminal's mapping;
   no border width, radius, shadow or duration chosen at a call site (`scripts/guardrails.sh tokens`); the space tiles (`Pal::avatars`), the agent status colours (`warning`, `danger`, `accent`) and the terminal's
   ground, ink and selection are read from the theme. The raw numbers left in views are layout metrics: row heights, widths, gaps.
2. **Kit components first.** Build by hand only what the kit lacks: the pane frame and header,
   the palette's list, the peek surface, the agent status mark, the toast stack's layout. When a
   kit component fits and rundr has its own, delete rundr's.
3. **One accent per screen.** `ButtonVariant::Contrast` marks the one thing a screen asks of
   the person (New space on the empty window). `ButtonVariant::Danger` is for destructive
   confirmations (Close space) and carries the action's name, not "OK". Status colours
   (`needs you`, `working`) are states, not actions. Colour has a budget in the Changes view: the warning
   tokens (`warning.*`) are for caveat marks, "Updated" (the badge and the tree's `U`) and the sub-bar's
   notice chips only; "Look closely" (badge, Read callout, scrubber dots), unresolved threads (bubble,
   edge, "N unresolved") and git's modified letter are neutral (`icon_base`, `border_strong`,
   `text_muted`, `layer_02` with a hairline); added and deleted keep their own tokens. The checked
   scenes name two known exceptions: the search-hit tint and the cursor row's wash tint from `warning` and `info`. The Find in files dialog's lit words are the same
   `warning` tint (`toolbox/find_view.rs::hit_wash`, stronger in the light theme, where the palette's `search_bg` is too close to the surface to read).
4. **Row, tab and button fills are instant; what appears on hover fades; nothing else sets a hover motion.** The window's root carries
   `.hover_motion_within(Anim::INSTANT, Anim::INSTANT)`, as does the settings window's, so a hover fill, kit controls and popups included, switches with no fade either way
   (`motion::INSTANT`). A control that is *revealed* by the pointer or the keyboard (the pane header's zoom and grip, the Changes view's row actions and chevrons) is
   `motion::reveal(e)`: `group_opacity(0, 1)` on its hover group with `group_motion(HOVER_FADE, HOVER_FADE)`, a 0.15 s ease tween (`motion::conceal` for the mark that gives its place to one).
   Never give an element its own `hover_motion` for a fill; every fade settles, and an idle window draws no frames (`app/tests/motion.rs`).
5. **Motion uses one set of springs.** The kit's `k.motion.control` (state changes),
   `k.motion.overlay` (things opening and closing) and `k.motion.disclosure` (folds, and layout
   that moves: the sidebar and its lists, the pane frames). A modal enters and leaves with
   `views::modal_transition` (scaled from 0.96 with a fade) on `k.motion.overlay`, its scrim fades
   on the same spring, and the kit's `Toast` and `Dialog` bring their own. A whole screen
   replacing another (connecting, the window, why it failed) uses `views::presence`: a 1.5 pt blur
   and a fade on the overlay spring. **Reduce Motion** is rune's: transitions turn into fades and
   layout springs land at once, so nothing here checks for it; do not add a motion that bypasses
   rune's (no hand-run timers for movement). Rune lands a change that no input of its frame caused in its final state (`Tx::unprompted`),
   and in this app an answer from the core and a tick of the app's own clock are such changes, so `Host::post` and `poll` ask for motion
   (`tx.animated()`): without it a kept peek would not fly into its tab and a split would not slide. Define a motion or shadow constant only
   once something uses it. What moves, and how:

   | What | How |
   |---|---|
   | Space and agent rows (new, gone, a machine's group folded away, a group folded) | list on `.motion(disclosure)` (neighbours slide), rows fade on `control` (`sidebar::present`); a machine's fold is the same list motion (a leaving row fades where it was while the rows below slide up) |
   | Sidebar width (toggle, resize), the tab strip and panes beside it | the body's `.motion(disclosure)` (the sidebar, the work column with the tab strip and the panes, all in that one row); a drag's own moves are instant |
   | Titlebar tabs | the kit `TabStrip`'s own motion; its tabs carry `matched("tab-<id>")` for the peek to land in |
   | Pane frames: split, close, move, swap, zoom | `El::matched("term:<address>")` + `matched_crop()` on the frame, on `disclosure` (below) |
   | Peek ↔ its pane, peek → a kept tab | the same `term:<address>` id on the peek card (`overlay`); the pane leaves a hole while it is peeked; the card is `matched("tab-<id>")` while kept |
   | Palette list while typing | the palette card's `.motion(control)`, and `tx.animated()` on a change of the text |
   | Drop targets while dragging a tab or a pane (the 2 pt line, the ring on a tab or a space row, the pane's half or edge zone) | `.motion(control)` on the overlay (`app/src/drag/view.rs`); the lifted copy follows the pointer instantly, a change of target is `tx.animated()`, the dwell is a clock the poll reads (no frames while the pointer holds still) and a finished or cancelled drag draws nothing |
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
   the key as keycaps. `views::tip(button, label)` is the label alone (the Settings page, which
   has no keymap); `views::tip_keys(&s.keymap, button, label, action)` adds the keycaps. A
   button whose key acts on something else than the button's own target shows the label only:
   the pane header's zoom and close show their keys on the focused pane's header, since the
   bindings act on the focused pane. The window sets the tooltip look once (`views::tooltips`).
8. **Copy.** Sentence case for every label, button, title and tooltip ("New space", "Close
   pane"). Proper nouns keep their capitals (rundr, herdr-core, Claude Code). One character for
   an ellipsis, `…`, for progress ("Attaching…") and for choices that open a further step. Name
   the action on a confirm button ("Close space"), never "OK" or "Yes".
9. **Menus are drawn, on every platform.** Right-click menus (space, tab, agent, sub-agent, terminal) and the Changes view's
   menus are `opencode-ui`'s popup menus (`Rundr::context_menu`, `Rundr::next_menu`), never rune's pop-up menu (`tx.popup_menu`:
   rune has none on Linux, where a right-click opened nothing). A scene drives one by pressing the row (`tap` on
   `popup-item-<id>`); the kit's `Menu` is for none of them.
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

The Changes view's scenes (`change-review`, `change-steps` (the same with a walkthrough of three steps, one over unchanged lines), `change-steps-seen`
(that, part way read: 5 of 10 changed lines seen, the first two steps done by hand, no hunk and no file viewed, and the chip a second space shows), `change-empty`, `change-loading`) are drawn from
literal data, with no git and no network, so keys and presses run on them the same way; their sessions are read from and written to `$RUNDR_HOME/explain`
(coverage a scene already has there is left as it is, so a second run over the same home starts where the first stopped). `app/tests/change.rs` drives
them with key scripts and reads the cursor's row, the row count, the header texts, the seen marks, the rail's boxes and the sidebar's chip back from
`--tree` (a row's key is `f<file>.h<hunk>.l<line>`; the cursor row holds the element keyed `cursor`). The dwell is `RUNDR_EXPLAIN_DWELL_LINE_MS`
(a headless run steps the app's clock virtually, so waits in a script are exact). A headless run ends without the app's quit hook: coverage reaches the
disk by its 150 ms debounce, so a script leaves the debounce time before `--at`.
The titlebar's Changes button is the element `titlebar-changes` (`itemSelected` while the view is in front, its tooltip in `help`; it carries no mark of a view open behind a tab). The Changes tab is the element `t-rundr:changes` (role `tab`, `itemSelected` while the view is in front, its text in `label`, the tooltip in `help`), after the real tabs' `t-<id>` in x order; its close button is `t-rundr:changes/pill/status/close`. `.desk/proof/titlebar/commands.sh` and `.desk/proof/tab/commands.sh` rebuild their pictures. `change-tab-behind` is `change-review` with the first real tab in front and the view open behind it (a golden); every `change-*` scene that has the view in front draws its tab selected.

`change-commits` is a change of three commits with no git (`change/fixture_commits.rs`: the diffs are made from the file texts, and the table of which commit wrote each line of the range is the data `git blame` would give), All changes
with the source picker in the header; scripts open the picker (`space c`), press its rows, filter it, go with `] g` and `[ g`, see a commit's lines seen by dwell raise both figures, and tick its file with `M` to tick its row (`app/tests/change.rs`, "one commit at a time"). A
script's commits are the ids `a1a1a1a…`, `b2b2b2b…` and `c3c3c3c…`; their ages are counted from the clock at the start of the run (2 hours, 26 hours and 5 days), so the pictures read the same on any day.

Milestone 4 adds `change-notes` (two saved notes, the rail's note count, a selection of two lines), `change-compose` (the composer open under
that selection, a note being typed), `change-summary` (the summary of a part-read change with its two notes) and one scene per change
style, `change-fill`, `change-bars` and `change-classic` (the `change-notes` state drawn in that style). The file list, a file's text and the
repository search a scene needs come from the fixture behind the same seam the loader uses (`change/blobs.rs`, `Blobs::Fixed`), so `space f`,
`space g` and the file buffer run in a scene too (a scene's search runs the same matcher as the real one, `find::Matcher`, over the fixture's text: `re:` still says regular expression). Elements a script finds: `selected` (a
mark inside each selected row), `f<file>.h<hunk>.n<note>` (a saved note's row), `f<file>.h<hunk>.compose`, `change-note-input`, `compose-add`,
`compose-cancel`, the picker's `change-files-picker-option-<path>`, `buffer-head` and `code<line>` (the file buffer), `grep-row-<n>`, the summary's
`reviewed`/`scrolled`/`pending` tiles (Viewed, Seen not viewed and Not seen: the keys are older than the words) and `export`. A script holds Shift for a press with `{"hold": "shift"}` and lets go with `{"hold": ""}`.
`.desk/proof/m4/commands.sh` rebuilds the pictures of this milestone.

The golden tests render every scene in both appearances and compare them with
`app/tests/golden/` (12 levels per channel, at most 200 pixels beyond that). A scene's terminals
use IBM Plex Mono, which the app ships, so the machine's fonts don't matter:

```sh
cargo test -p rundr --test golden
RUNDR_UPDATE_GOLDENS=1 cargo test -p rundr --test golden   # after an intended visual change
```

No test reads outside the repository. A test's input is a file in a `fixtures/` folder next to the code that reads it (`app/tests/fixtures/`: three walkthroughs a model wrote for rundr and nudge, 37 KB, and the
walkthrough whose node labels wrap, 12 KB), and `scripts/guardrails.sh no-desk` fails on any file that names the designers' working folder, which git leaves out and a fresh clone does not have (the
documents that only say where a round of work was proven are listed in `scripts/guardrails/no-desk-allow.txt`).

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

- **Terminal text** is thickened like rune's own text, which is dilated on macOS only (Windows and Linux draw Chromium's weight, plain, and so does `auto` there) (`rundr-term/src/smooth.rs`; `settings.json`'s `terminal_smoothing`, default `auto`).
  Sprites (box drawing, blocks, powerline) and emoji are not. Vertical hinting was measured and left out (the module's comment has the numbers).
- **Icons** have strokes on half units: a one-unit line centred on a whole unit covers half of two pixels at scale 1. rune's kit and the
  opencode theme draw eight of the icons the app shows that way (eleven at rune 7ed827a, see below), so `app/src/icons.rs` carries the app's own drawing of each (same shape and stroke
  width; `icons::install` hands them to rune's icon swap, which draws them wherever the original is asked for). An icon belongs there when its ridge
  share at scale 1 (the share of ink in pixels at the stroke's full coverage) is under 0.40; the `icons` tests measure every icon the app shows, keep
  the others (0.40 to 0.98) as rune draws them, and fail when rune fixes one of the eight (delete the copy then). Since rune draws a stroke no wider than
  a device pixel as a hairline (rune 2026-11-11), a curve cannot reach 0.40 (a circle on pixel centres measures 0.31), so the ridge share is a measure of straight strokes
  and a round icon is compared with a circle (`the_regenerate_arrow_…`). At rune b649516 the settings gear (0.53) and the circle with an exclamation mark (0.40) are
  rune's own again; the magnifying glass is a smaller drawing there (a circle of radius 4.5 on pixel centres, its handle on a diagonal through them), so its copy, drawn as the
  old larger one, is gone too; and expand and collapse are chevrons about a bar now, without the arrow shafts, so their copies are drawn that way.
  A new icon is drawn on half units, 45 degree strokes through pixel centres, circles with whole extremes.
- **Surfaces the window centres** (the peek) have whole-point margins (`views::centred`): a
  percentage of the window starts on a fraction of a point and everything inside draws soft.

### The Changes view's column grid

Every row of the Review is drawn on one grid, `change/layout.rs` (the kit has colours, type, radii, elevation and motion but no spacing
scale, so rundr's own is in the same file, the next section; the grid's names are its steps: the 3 pt bar, 12 and 24 pt code padding, the 8 pt inset, 16 pt
icons). Left to right: the bar (3 pt, a spacer on rows that are not added or removed lines; the cursor's bar overlays it), column A (a 24 pt
slot, the leading icon centred in it at 16 pt in `icon_base`: a file's collapse chevron, the bar's expand-all button, a hunk's chevron, a seen
line's mark), column B (the gutter: the old and new line numbers, right-aligned, mono; the same width on every row of a buffer; on a file row the
file-type icon sits at the new numbers' right edge), column C (the text from 12 pt after B: path, "N unchanged lines" and its range and expand buttons, signature, code) and
column D (`+N −M`, right-aligned 34 pt from the pane's edge: the room of a file's viewed box, below). A file row is the chevron, the file-type icon (`file_icons::file`), the path (directory in
`text_muted` regular, name in `text_base` medium), for a rename an arrow and the old path, then the figures and `+N −M`.
`app/tests/change.rs` (`every_kind_of_row_puts_its_icon_gutter_text_and_counts_on_the_same_grid_columns`) reads every x and size back from `--tree`. The split layout has its own columns on the same grid (below, "Split layout"; `layout.rs` has them).

The Diff style (`settings.json`'s `change_style`, set in the Settings page by a `SegmentedControl`) decides what is washed across a changed line and
what the first column holds: `fill` (default) tints the row and its gutter and has the 3 pt bar; `bars` has the bar and the coloured line number and no
background; `classic` has no background and a 12 pt column with a `+` or `-` in the bar's place (so column C moves 9 pt right, on every row alike). The
words that changed inside a line are marked in all three. A selection is washed in the kit's `icon_accent` over the plain background (one range, whichever
lines it holds), a line a note covers carries the comment icon in column A, and a saved note or the composer is a card in column C under its line.
Floating pieces: the notes list, the repository search, the summary and "Which agent?" are `opencode-ui` dialog presets (`change::next::dialog`; their list takes the keyboard when they open, so `j`, `k`
and `Enter` are the view's), the file jump is the kit's `Combobox` under the header's "Go to file" button. The summary's and the notes list's "Export notes" is the one filled button on that screen (the preset's `interactive` one),
and the composer's "Add note" is the one `ButtonVariant::Contrast` while it is open (the two are never open together).

### The Changes view's scale

The kit has no spacing scale; this is rundr's, and it is in code in one place, `change/layout.rs` (`space`, `control`, `band`, `row`, `icon`, `radius`, `dialog`,
`ty`): a padding, gap, margin, height or icon size in `change/` is one of these names, never a number. Measured basis and the review that set it:
`.desk/layout/` (`MEASURE.md`, `FINDINGS.md`, `SPEC.md`); `app/tests/change.rs` (`the_layout_holds_the_scale_in_every_main_scene_at_three_sizes`) reads it back from
`--tree` at 1000x700, 1280x800 and 1600x1000.

| Step | pt | Use |
|---|---|---|
| `hair` | 1 | rules, dividers |
| `nudge` | 2 | optical offsets only (a glyph's side bearing, a rule inside a band), never a gap between two things |
| `xs` | 4 | icon to its label, a tight cluster of icon buttons (sub-bar tools), `+N` to `−M`, a popover to its anchor |
| `sm` | 8 | between the buttons of a group, between pieces of text in a row, a row's fill inset in a panel or list, a card's padding y |
| `md` | 12 | a card's padding x, between a control group and the next, a list's text after its icon slot |
| `inset` | 14 | the card's side inset: the **glyph line** of every band (header, sub-bar, strips, footer, panels) |
| `lg` | 16 | a floating surface's padding (the kit `Dialog`), between a body and its footer |
| `xl` | 24 | a page's padding, the grid's trailing space, between sections inside a card |
| `2xl` | 32 | between the sections of a page |

**Bands** never change height between modes: header row 1 44, the Play transport 44 (42 and two rules), the secondary band 36 + 1 rule (the step strip in Walkthrough
**and** Review, the tree's head and filter, the picker's search), the sub-bar and the footer 28 (the tree's kinds band 28 + 1). **Rows**: a line of code 20, a list row 28
(tree, picker, menu, Overview check and commit, summary, hunk bar; no gap between rows), a two-line row 40 (rail step, notes-list row), a file head 40 (Review's file row,
the excerpt head of Read and Play), a Read row 32. **Controls** are the kit's sizes and a control is the height of its group: 28 (`Large`) in header row 1, the strips and
the transport; 24 (`Regular`) in the sub-bar, page heads, dialog and state-card actions; 20 (`Small`) inside a card, a list row, a popover body and for chips. Icon-only
buttons of one role are one size everywhere (step arrows 28, head tools 24); a checkbox is drawn 16 and pressed 24; the kit's own Dialog close (20) and Popover close (24)
stay as the kit draws them. **Glyph line:** a ghost control at a band's end is placed so its glyph, not its box, is on the 14 pt line (the picker's box at card + 8 with the
branch icon at card + 14; the close button's box ends at card − 8; the sub-bar tools end at card − 10); text in a band starts at 14. **Dialogs** are 400 (a confirmation),
520 (a form) or 620 (a list or preview) wide, pad 16, and at most the window less 64 high (the body between the header and the footer scrolls inside what they leave, so one is always at
least 32 from the window's edge); the footer is the last row: 16 above, 16 below, a rule above only when the body scrolls, buttons trailing with 8 between them
(`[Cancel] [Primary]`, the primary rightmost), an action that clears leading, a caption or keys hint leading in `small`/`text_faint`. Cancel is always `Neutral`. A card under
a line (a note, a thread, the composer) pads 12 x 8 with the text on column C + 12. A popover opens 4 from its anchor, edge-aligned to it; a link inside a line of text takes a
−4 margin so its text is on the line.

**Type by role**, one style each, in kit tokens (`layout::ty`): a page title (a Read step, "The rest" in Read and in Review, the Overview's request) 17 / 600 / 24; a card or
popover title and a section heading on a page `body_medium` 14 / 500 / 21; a dialog title the kit's 13 / 530 / 16 (a Dialog with a description draws 15, so none of ours has
one); a group label in a panel, list or dialog `small_medium` in `text_faint` 11 / 530 / 12 (the rail keeps the kit sidebar header's 12 / 500); the view title `ui_medium`
13 / 530 / 20; a row title `ui` 13 / 20 (`ui_medium` for the current row); a figure in the sub-bar `text_xsmall` 12 / 18; a caption, hint, status word or detail `small`
11 / 12; code in a diff or excerpt 13 mono on 20; code-like words and `+N −M` in a list the kit's `mono` 12 / 18; prose 14 / 22.4; a comment 13 / 20; narration 17 / 26.

Three rules above replaced earlier ones: the tree's default width and the Read notes column are the side-panel width 280 (264 and 300), and the Review strip is 36 + 1
as Walkthrough's (it was 27 + 1). A fourth the review asked for, the mode control at 288, is not applied: the kit's segments pad 12 each side, so "Walkthrough" needs 104 and 312 stays.

### Where things sit (placement, round 2)

The placement changes Wes chose from `.desk/layout/FINDINGS.md` (P1 to P13) are in `change/` and read back from `--tree` by `app/tests/change.rs` (`p1_…` to `p13_…`,
`the_play_stage_fills_a_large_window_…`, `no_screen_has_two_primaries`) at 1000x700, 1280x800 and 1600x1000. Where an older paragraph below says otherwise, this one wins.

- **Step arrows (P1).** Previous and next are two 28 pt `GhostMuted` `IconButton`s in the step strip, 8 pt apart and right after "Step n of m" (`view::step_arrows`; keys `read-prev` and
  `read-next-step` in Read, `walk-prev` and `walk-next` in Play and on its closing card): the same rect in both layouts (`step-count` is as wide as the widest count the walkthrough can
  have, so the arrows do not move from step to step). The Play transport (44 pt) is play and pause first (14 pt in, the one `Contrast` icon button), the scrubber, the speed and the mute switch.
- **Open in Review in Play (P7).** There is no button for it in the transport. The first excerpt's head, the panel's fixed `walk-code-head` (40 pt and its rule), is the press, as Read's excerpt head
  is: pointer cursor, the kit hover fill, role `button`, label "Open in Review: <path>", tooltip "Open this step in Review" with `Enter`, which still does it. It says "Open in Review" in `small`/`text_muted`
  (`walk-code-open`) before `+N −M`, so the counts stay on column D; the heads of further excerpts (`walk-code-head-<i>`) open their own. In every excerpt head the path keeps its width (its directory still gives
  way inside it) and the signature is what is cut first.
- **Read's pager (P10).** `read-footer` is at most the prose measure wide (470): "Previous" at the column's left edge (the prose's), "Next: …" or "Finish walkthrough" under the text's right edge, whatever the page's width.
- **The viewed box (P8).** The file row's box is its last item, after the figures; round 3 puts its edge on the 14 pt inset line (below) and the figures on column D at 34 pt. A file that has no box keeps the room (`tick-space`). The
  same row draws it in the split layout; Read's excerpt heads carry no box.
- **Dialog footers (P4).** Every dialog ends in `panels::footer`: a rule above (where the body scrolls), 16 above and below, the buttons trailing with 8 between them and the primary rightmost, a caption or the
  keys hint leading in `small`/`text_faint`. The notes list's "Send review…" and "Export notes" are there, with its keys line (`notes-keys`) at the left of the same row and nothing under them.
- **The composer (P9).** `[Add note] [Cancel]` leading, then "Ask agent" (`compose-ask`) at the right end of the row just before the key hint (`compose-hint`), which ends the row.
- **The send preview (P5).** The "Include: posts it as a new comment" box (`send-again-<n>`) of a note that was not sent is on its own line under the reason, 8 pt below it and on the list's left edge; the reason has the item's whole width.
- **State cards (P2).** Loading, empty ("Nothing ahead of origin/main"), "Can't read this change", another machine, the commit's and the uncommitted changes' walkthrough card, and every walkthrough state card (no
  walkthrough, generating, failed, summary) are one form (`view::state_card`, `layout::STATE_W`): a block 460 pt wide centred in the body, title (`body_medium`) and text left-aligned on one edge, a spinner or the buttons
  under the text from that edge, the primary first, at most one `Contrast` button on a screen (`no_screen_has_two_primaries` reads every scene).
- **The same bands in every state (P3, P12).** The sub-bar is drawn from the first frame, loading and failed and generating included (empty there, or with the mode's figure), and the 28 pt footer is drawn in the
  Overview and on every state screen with its own hints (the Overview: `j k move`, and `Enter opens it` on a row) or blank, so the body's top (the rule under the sub-bar) and bottom (the footer's top) are one y in every mode and state.
- **The strip is never blank (P13).** In Review with a walkthrough, a cursor outside every step (a file's header) shows the nearest step, by rows, as "Step n of m" and `· title` in `text_muted` (`step-nearest`: a
  press goes to it); with no walkthrough there is no strip and its room is the diff's, which never moves with the cursor.
- **Measures (P6).** A saved note, a thread and the composer are at most 640 pt wide (`layout::CARD_MEASURE`), starting on column C; the Overview's description (`overview-markdown`) is at most 640 inside its 780 column, and its
  check and commit rows keep the whole column.
- **Regenerate (P11).** In Walkthrough's sub-bar it sits one slot left of the last (`change-subbar-slot` stays empty), so it never occupies the pixel where Review has Diff options.
- **The Play column at large sizes.** An excerpt shorter than the panel's share makes the panel only its head and rows (never under 96 pt), the spare goes to the stage (up to 60 % of the column), then to the caption band
  (two lines' worth more, the narration centred in it in whole lines), and what is left is shared equally above the stage and under the panel, so the content is centred under the strip. A drawing is scaled up to fill
  a stage larger than it needs, to at most 1.6 times (`diagram::UPSCALE_MAX`), and its text only grows from the type scale it is drawn at (13 and 12 pt). A drag of the boundary (Manual) wins over all of this.

### Where things sit (layout, round 3)

Where an older paragraph says otherwise, this one wins. Read back from `--tree` by `app/tests/change.rs` (`p14_…`, `the_viewed_box_ends_14_pt_inside_the_diff_…`, `the_empty_viewed_box_has_an_edge_…`,
`every_dialog_is_at_most_the_window_less_64_high_…`, `a_dialog_with_no_list_of_its_own_scrolls_by_the_keys_…`) and by `diagram/tests.rs`.

- **A diagram is framed on what a step shows.** The drawing is placed once for the whole walkthrough (so nothing moves between steps), which is why step 1 of a six-node walkthrough shows three nodes and leaves the room of the
  other three empty. `diagram::layout` scales a drawing that fits its stage to `min(1.6, 0.8 × stage width ÷ drawing width, 0.8 × stage height ÷ drawing height)`, never under 1 (`diagram::FILL`; one that has to shrink
  goes down to 0.8 and scrolls, as before). `diagram::framing` then draws the nodes a step has introduced (and the lines and labels of its edges) as large as 1.6 times the built size and the same four fifths of the stage
  allow, **centred in the stage both ways**: the stage's drawing is scaled about its middle and moved (`El::scale`, `El::offset`, both on the kit's disclosure spring), so a step that brings in a node glides to the new
  framing. A drawing larger than its stage is not framed: it scrolls to the step's focus (see `pan.rs`). Read's Map draws the same, in its own box.
- **Column D ends 34 pt from the pane's edge** (`layout::COUNTS_END`): `+N −M` of a file's header, of a hunk's bar and of an excerpt's head (Read, Play) end there. A file's viewed box is the header's last item, **its right
  edge on the card's 14 pt inset line** (`layout::TICK_MARGIN`: the 24 pt hit area ends 10 short of the pane's edge, the 16 pt box 4 pt inside it), with the figures 4 pt before it. The pane is the diff's: with the tree
  open its edge is the tree's, so the box is 14 pt inside the diff, and with nothing beside the diff 14 pt inside the card; the rail makes no difference.
- **The box has an edge you can see on any row.** The kit's empty `Checkbox` has no colour to set and its `border_weak` outline is gone on the file header and on the current file's tinted row, so a 1 pt outline in
  `text_muted` is drawn over it (`tick-edge`); measured against the row's fill it is at least 3:1 in both themes, on the tinted row and on the others.
- **Every dialog is at most the window less 64 high, whatever it holds** (the preset's, `next::dialog::max_h`: its preset's height, 368 / 600, and never more than the window less 64): the title stays, the body scrolls (`dialog-body`) and the footer stays.
  The commit picker's popover has the same height cap on its content. A body with no list of its own is `fence::body` (`change/fence.rs`, now only that and `window_h`): it takes the keyboard when the dialog opens and `j` `k`, the arrows, `space`, Page Up and Page Down, Home and
  End scroll it; the dialogs with a list selection keep `j` and `k` for it, and the instructions' field keeps its arrows, a page key scrolling the body above its buttons. `fence::fenced`, `layout::dialog::{S, L, PAD, HEADER_H}` and the kit-`Dialog` versions are gone.

### Diff options, file ticks and the updated badge

**The Diff options button** (`change/options.rs`, `IconButton` `change-options`, `ic::SLIDERS`, `GhostMuted`, tooltip "Diff options") sits in Review's header between the file tree's button and the mode switch,
and opens the kit's `Menu` (rule 9: a menu inside the window; placement bottom-end, 264 pt wide, kept open by a pick so one visit sets several): two checked items, *Hide whitespace changes* and
*Wrap lines*, each with its key as the item's shortcut (`space w`, `space l`), a separator, a heading row "Diff style" with its key `space y` in the same right column as the toggles' (a disabled item) and three checked items (Fill, Bars, Classic: the setting the Settings
window has), a separator, a heading row "Layout" with its key `space v` in the same column and two checked items (Unified, Split; see below). It adds no accent button. A pick, a key, the palette's command and `settings.json` are one path (`change.option`, `Rundr::change_set_option`): the settings are the window's, so every
Changes view takes them (`Rundr::change_apply_options`), a hand edit of the file too (`reload_settings`). A scene never writes `settings.json` (`settings::write_atomic`), so the file is held by in-process tests.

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
unchanged lines (a press, `Enter`, `z o`); a hunk with a note, the composer or the selection in it is never collapsed. The file row's `+N −M` stay the real figures and say "(whitespace hidden)" in their tooltip; a
file whose changes are all whitespace says "whitespace only" where "not counted" would be, with no box. The header reads `N of M lines seen · H of K hunks · K whitespace-only not counted`; the excluded lines
(`rundr_explain::coverage::Excluded`, an argument of `summarize`) are in no total, `Cover::mark_via` drops them, and the sidebar's chip is read with the same set.

**Jumps while whitespace changes are hidden** (`ChangeView::reveal`, `line_row`, `quiet_partner`, `row_lines`, `emphasised_row`; `app/src/change/ws_jump_tests.rs` and the `change-spaces-steps` tests in `app/tests/change.rs`). Every jump to a
line (a step in the rail, "Open in Review" and `Enter` on the rail, a note in the notes list, the summary and the keys that go to a place) goes to the row that stands for the line, and never to a row that is not there: a removed line
that is drawn with its added partner is the partner's row; a line in a hunk that is one bar (`Row::Ws`) **opens the bar first**, as a press on it does (the person asked to see that code), and lands on the line's row; a jump to
a hunk, not a line (the summary's, a hunk note), lands on its header or its bar and opens nothing; the tree's jump to a file lands on its header. The washed rows of "Open in Review" are the rows that stand for the excerpt's
lines, so a row drawn for a removed line the excerpt names is washed, and in the split layout each half by its own line. `w` finds the step of a bar by its hunk and of a pair's row by either line (the step the player is on
wins when both hold). Search looks at the words of the rows that are drawn: it never looks inside a bar, a collapsed hunk or a collapsed file, as it does not inside a bar of unchanged lines; it finds a bar by its own words
("whitespace only", "unchanged") and a hunk once it is open. `n` onto a bar lands on the bar. The scene is `change-spaces-steps` (the whitespace fixture with the changes hidden and `fixture_ws::walkthrough`: step 1 starts on a removed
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
`sticky_left` as unified's is; the new half's is not. Rows that span both sides (file, hunk signature, bar of unchanged lines, note card, composer, the pinned header) keep bar, A and B, B one cell wide, and start their text at
the old text's x, so column C is one x on every kind of row; `+N −M` is column D as ever. Each half is washed in its own kind's tint (`view::wash`, `first_col`, `number_color` are the unified row's), the empty half of a pure
removal or addition in `layer_01` (in the cursor's colour on the cursor row, so the row reads as one), the selection and the step emphasis per half by the half's own line, the cursor's bar over the first two points.
Pressing a half's number selects that half's line; the unmarked half of a selected row stays unwashed. A pair's marks of the words that changed are the kit's (`marked_words`: not drawn when the pair here is another than the
kit's, as under whitespace pairing). Not wrapped, a half clips its text (`clip_rounded(0)`, the text given its own width because `rich` wraps whatever width it is given) and shifts it by `ChangeView.xscroll`, one offset for both
halves of every row (`z l` and `z h`, eight columns, up to `layout::split_reach`; no native scroll, so the wheel does not move it); wrapped, each half wraps in its own column and the row is as tall as the taller half
(`ChangeView::row_height`). Elements a script finds: the row `f<f>.h<h>.l<i>` (by the added line of a pair), `selected` (one per row with any selected line) with `selected-old` and `selected-new`, `gutter-new`, `bar-new`, `divider`, `code`, `code-new`.
`change-split` draws it (`fixture_split`), and `app/tests/change.rs` (the tests named for the split layout, at 1600x1000, and 1280x800 for the fall back) and `app/src/change/split_tests.rs` read it back.

**The file's box and its count.** On a file's header the kit's `Checkbox` (16 pt, key `tick`, no label; tooltip "Mark file as viewed" or "Viewed. Press to take the mark off" and the keycaps of `M`) stands before
the `+N −M`, which are in a block as wide as the widest file's figures (key `counts`, right-aligned to column D's edge as always), so the boxes of all files are one column. Ticking marks every hunk
that counts and collapses the file (its header stays, its path and words at 55% opacity, the box not); unticking takes the marks off (the lines that were seen stay seen) and expands it; a file read through by dwell is not viewed and not collapsed.
Files that are not counted have no box. The sub-bar shows `N of M files viewed` first, and ` · K updated` when some were pushed to; both are single-line texts that shrink with an ellipsis before the figures
that were there do. A file's `files` entry in `coverage.json` (`FileView`: `viewed`, `digest`) is written when its last hunk is marked and taken away when a hunk of it is unmarked; a refresh carries it
(`Cover::carry_files`), and a file whose digest then differs from its hunks' is "Updated". A file is viewed when ticked or when every one of its countable hunks is marked; nothing else makes it so.

**The "Updated" badge.** The kit's `Badge` geometry (16 pt high, 4 pt padding, radius 2, `small_medium` at 11 pt line height, 0.5 pt outline) in the kit's warning tokens (`warning.bg`, `warning.border`,
`warning.fg`), built by hand because `Badge` has no warning variant; key `changed`, tooltip "Pushed to since you viewed it", after the file's path and status words. The tree's check column shows a 16 pt square of the same
colours with the letter `U` (tooltip "Updated: pushed to since you viewed it") in place of the check. `change-options`, `change-spaces`, `change-spaces-hidden`, `change-wrap` and `change-ticks` draw
all of it; `app/tests/change.rs` (the tests from `space_w_hides_whitespace_changes…` on) and `app/src/change/options_tests.rs` read it back.

### What progress means: seen, viewed, done

One measure per level, and the words are not interchangeable (`.desk/audit/WORDING.md`):

| Level | Measure | Made by | Drawn as |
|---|---|---|---|
| A changed line | **seen** | time on screen (the dwell), after a movement; or a manual arrival at a walkthrough step that stayed; or credit from a commit | the 2 pt mark in column A |
| A hunk | **viewed** | `m`, or the file's box, or `M` | a check on its header; the tooltip says "Viewed · n of m lines seen" |
| A file | **viewed** | its box, `M`, or every countable hunk marked | the box (and the tree's one check); never a bar |
| A step | **done** | a manual arrival that stayed for the step dwell (its excerpts' lines are then seen), or its hunks marked | the rail's check, "2 of 6 steps done" in Walkthrough's sub-bar |

- **The dwell only draws the thin mark.** It never ticks a file, never completes a hunk and never feeds the sidebar's chip. It starts only after a *movement* in the diff since Review was entered
  (`j`, `k`, `ctrl-d`, `ctrl-u`, `gg`, `G`, `]c`, `[c`, `]`, `[`, a wheel or trackpad scroll: `change/gate.rs`, `is_movement`); a mode key, a source change (`]g`, `[g`, the picker), a jump in from another mode,
  a press on a header or a link and opening anything over the diff (a dialog, the picker, a panel, the composer, the search) are not movement and end the one that was (`ChangeView::forget_movement`). A scroll
  no key or press explains (the diff's scroll offset changed, with the same rows and the same viewport, outside the 0.8 s after a key) is the wheel. Auto-play counts nothing.
- **Viewed is explicit.** The Summary's buckets are "Viewed" (marked, which is what ticking a file does to its hunks), "Seen, not viewed" (some lines seen, not marked) and "Not seen", over the countable hunks, so
  they cannot contradict the rows; its first line is `N of M files viewed · n of m changed lines seen · K notes`. The sidebar's chip is a ring of the share of the files that count that are viewed (a green disc when all are);
  its tooltip has "1 of 3 files viewed · 12 of 40 lines seen". Review's sub-bar leads with "2 of 4 files viewed" and keeps the lines and hunks for its tooltip. A commit is ticked in the picker when all its
  files are viewed in its own view, or all its countable added lines are in files viewed in All changes (the half mark is the second, for a commit that also removed lines).
- **Credit** (blame) carries seen lines, and the marks of a hunk marked in a commit's view, between a commit and All changes as before; it never makes a file viewed in All changes.
- **Storage** is `coverage.json` as before (`hunks[].seen`, `marked`, `via`, and `files`); old files load. A file that the old rule counted as viewed by dwell (every line seen, no mark) is not viewed now: its lines
  stay seen, and a toast says once per space and run "Files now count as viewed only when you tick them" (`ChangeView::unticked_reads`, `coverage::read_through_unticked`). Unticking clears the marks, not the seen lines.
- **Walkthrough.** A step is done when its page or step was reached by hand and stayed for the step dwell (1.5 s), which marks its excerpts' lines seen (`via.walkthrough`) and counts the step done; it ticks no file.
  Auto-play counts nothing. A step whose excerpts hold no changed line is done only by marking its hunk. `coverage::step_done` is the one rule (the rail's box, the Summary's Look closely rows, the export's
  "N of M done" and the sub-bar's "1 look-closely step left" read it).
- **Tests:** `app/src/change/gate_tests.rs` (each movement key, what is not movement, the wheel, the two audit journeys: passing through Review to a failing check leaves 0 files viewed and only the lines moved over;
  two `]g` hops mark nothing), `crates/rundr-explain/tests/coverage.rs`.

### One commit at a time

The header's first control is the source picker (the table above). While a commit is the source, the header has no name group (the change's label and title are All changes'; the subject is the picker's words), a `merge` tag in
`text_xsmall`/`text_muted` (key `change-merge`, tooltip "Read against its first parent") for a merge, and the figure `this commit 12 of 40 · all changes 31 of 210` (`change-coverage`; "this commit has no lines to read"
where nothing counts) in place of the lines-and-hunks one; the files-viewed figure is the commit's own. The commit's view is the same element tree as the range's on the same column grid (the grid test
`the_rows_of_a_commit_sit_on_the_same_grid_columns_as_the_ranges` reads it back). A commit whose diff is empty says "No changes in this commit" in the plain centred state. The Summary offer
("Every file is viewed · Summary") is not made in a commit's view, and `space e` takes the view back to All changes first.

Walkthrough mode in a commit's view is a state card (`commit-walkthrough`, the 460 pt block of every state screen, "Where things sit"): the title "The walkthrough covers all changes" (`body_medium`), a line in `ui`/`text_muted`, the kit `Button`
"Go to All changes" (`Neutral`; the one button, no accent) and, where steps are about this commit's files, the heading "Steps in this commit's files" (`small_medium`/`text_faint`) over one `Ghost` `Small` button
per step (`commit-step-<n>`, "1. Step title"). The buttons do not take the keyboard. A press goes to All changes, in the player, on that step.

Credited lines look as every seen line does (the 2 pt mark in column A): credit between a commit and All changes is by the added lines (`rundr_explain::credit`), and the list's footer says removed lines count in All
changes only. A note written in a commit's view is a saved-note card in All changes with its commit ("commit 1a2b3c4") above its text and the hint "Edit it in that commit"; in the notes list it carries "commit 1a2b3c4" or
"From commit 1a2b3c4" in `small`/`text_faint` after its anchor. Elements a script finds: `change-commits-button` (the control; `source-text`, `source-chevron` inside it), `change-commits-popover`, `search`,
`change-commits-option-all` and `change-commits-option-<sha7>` (rows; `sha`, `subject`, `merge`, `age`, `adds`, `dels`, `detail`, and `tick` inside a commit whose files are viewed), `footer-text`, `change-merge`.
`change-commits` (the scene) draws it, and `.desk/proof/t3-b/commands.sh` the pictures of the picker, a commit and All changes after reading one.

### Uncommitted changes and the kinds of file

`change/uncommitted.rs` (the third source: loading, the 2 s and 10 s look at the tree, the reload that keeps the reader's place, the link and the chip), `change/kinds.rs` (the kinds in a view, Hide test files, the breakdown grid), `change/tree.rs` and `treeview.rs` (the chips),
`rundr_explain::worktree` and `rundr_explain::kinds` (the work; no app types). All of it is the kit's tokens and the existing rows; nothing has a colour of its own.

**The source.** The picker (the table above) has a row after "All changes": `change-commits-option-worktree`, the subject "Uncommitted changes", `detail` "N files" and `+N −M` in the commit rows' columns; with a clean tree it is the disabled "Working tree clean" (`Entry.disabled`, `text_faint`, no press, label "Working tree clean, not available").
The header's control says "Uncommitted changes · N files" (`source-text`); there is no name group and no `merge` tag; the sub-bar's figures are the lines-and-hunks figure with the caveat mark `caveat-uncommitted`
and `change-worktree-head` ("against HEAD 1a2b3c4", `text_xsmall`, `text_muted`). All changes gets a quiet link while the tree is dirty (`change-uncommitted-link`, 20 pt, `text_xsmall`/`text_muted`, the `hover` fill, "3 uncommitted files", a tooltip with the
lines; it does not take the keyboard), the Overview a line of the same words (`overview-uncommitted`) in its commits section. While the disk is ahead of what is shown and a composer, a selection or a panel is open, the sub-bar has `change-worktree-stale`
("Changed on disk · reload", the same chip metrics as the link; a press is `change.reload`). A file that cannot be shown (a nested repository, a binary file, one over 2 MB, one that could not be read) has a file header and a note row (`note`, `small`/`text_faint`)
that says why. Walkthrough mode is the plain card of a commit's view (`worktree-walkthrough`, 420 pt: "Walkthroughs cover committed changes", the one `Neutral` "Go to All changes" button `commit-card-all`). Rows are the same rows on the same column grid; nothing new is a Review row.

**The kinds.** Every file has one of five kinds (`source`, `tests`, `generated`, `docs`, `config`: the order of the grid's rows, the chips and the prompt). *Hide test files* is the second item of the Diff options menu (`change-options-menu-item1`, `space h`, "Toggle hide test files").
With it on, the test files have no rows in the diff or the Changed tree, and the diff ends with a bar (`hidden-tests`: a button row at the gap bars' height, `gap_bg`, `text`, the kit's expand glyph, "2 test files hidden · show"; the cursor can stand on it, Enter or a press turns the option off). The
figure carries `caveat-hidden-tests`. A jump to a hidden file lists it until the cursor leaves it (`ChangeView::visit`).

**The breakdown grid** (`kinds::grid`, keys `overview-kinds-grid` in the Overview's "By kind" section and `summary-kinds-grid` in the Summary): a header row (Files, Added, Removed, Lines seen in `text_faint`) and a row per kind (`<key>-<kind>`: name in `ui`/`text_base`, the counts right-aligned in `small`:
files `text_muted`, `+N` `success.fg`, `−N` `danger.fg`, "6 of 8" `text_muted`), a 1 pt `border_weak` rule and the Total row in `ui_medium` (`<key>-total`; its lines seen are the header's figure). Rows are 24 pt and the columns are fixed so the numbers line up; the grid's tooltip says what counts ("Lockfiles are outside every total; every other
generated file counts"). **The tree's chips** (`change-tree-kinds`, under the scope switch, wrapping; keys `kind-chip-all` and `kind-chip-<kind>`, label "Tests, 2"): 20 pt rows, `radius.sm`, the name in `text_xsmall_medium` and the count in `text_xsmall`/`text_faint`; the chosen one has the `pressed` fill, the others `hover` on pointer; one with no files, or Tests while they are hidden, is `text_faint` and does nothing, with a tooltip that says why. They narrow the tree only; generated files' names are dimmed.
Scenes `change-uncommitted` (the uncommitted changes in front, a fixed loader), `change-kinds` (Overview) and `change-tests-hidden` (Review, the bar and mark) have goldens in `golden.rs`, drawn on a Mac; `.desk/proof/n-h/commands.sh` draws them in both themes.

### The Overview

The third mode of the Changes view (`change/overview.rs`: its state, keys, what opens and how a description is made safe; `change/overview_view.rs`: the drawing; `requests/details.rs`: the reading of the request's details on the watcher's schedule).
Key `3` (`change.mode` with `overview`, the palette's "Show the request and commits"; `Mode::Overview`, remembered in `ui.json`), for every change, with a request or without one, in whatever state the change loads in (a change that is still loading or failed has its
request and its commits' state on the page). The header keeps the change's name and the mode control; the sub-bar has the request's state words (`change-request-state`: "checks failing · review from alice 2m ago"; the commit count where there is no request) and none of the reading figures or the walkthrough's regenerate button (a spark, `icons::GENERATE`, in Walkthrough mode only; the page has its own Refresh,
another glyph (the circular arrow: it re-reads the forge and spends no model run)); the notices (newer commits, a request that merges into another branch) are chips at the right of the sub-bar, not strips ("Notices are chips, not strips", below).

**Order, and the ⋯ menu.** The page runs head → Checks → Discussion → Description → Commits → By kind (`Section::ALL`; `]c` visits them in that order). Checks is its heading and one summary line ("8 passing") while every check passed or was skipped, and a press on the heading opens the list; a failing, running or pending check keeps it open. The head has Refresh and, beside it, a `GhostMuted` "⋯" `IconButton` (`overview-more`, tooltip "Walkthrough instructions", `leaves_keys`) that opens a kit `Menu` (rule 9) with "Walkthrough instructions…" alone, which closes the menu and opens the dialog; any key but the movement keys, Enter, Escape and Tab closes it and goes to the view (`Rundr::change_options_key`: the `menu_focus_…` contract). The button is there only where the view has a change to write instructions for. ("Tell the agent" and "Press Enter after it" were items of this menu; they are an automation now, `docs/automations.md`.)

**The page** is one scroll viewport (`overview-scroll`) over one column (`overview`, at most 780 pt, 24 pt from the viewport's edges all round and 32 pt between its sections), on `bg_base`. The head (`overview-head`): the request's number (`overview-open`, a 20 pt
link in `small_medium`/`text_muted` with the kit hover fill that runs `request.open`, its text on the column's line (a 4 pt margin takes the link's own padding); plain text where the address may not be opened), its title (the page-title style, 17 / 600 / 24, `text_base`, wraps) and the Refresh at the right: a kit `IconButton` (`overview-refresh`, `icons::REGENERATE`, `GhostMuted`, `Regular`, tooltip "Refresh",
label "Refresh request"; `leaves_keys`; it runs `requests.refresh`) with the kit's 14 pt `Spinner` in `icon_accent` before it while a read goes on (`overview-spinner`). Under it the state line (`overview-state`, wrapping, `small` in `text_muted` with `·` between): the state word the sidebar
uses (`state`, `small_medium`: `danger.fg` for "blocked", `success.fg` for "done", else `text_muted`; "merged" or "closed" for those; its tooltip is the checks' figures), "merges into develop" (and, in `text_faint`, "this view compares with origin/main" when that is another branch), "conflicts" in `danger.fg`,
and "weskor opened 3d ago · updated 2h ago". Then the labels as chips (`label-N`: 20 pt high, 8 pt padding, `layer_02`, `small`/`text_muted`, radius `sm`) and the reviewers (`reviewer-N`, label "bo, changes requested": a 14 pt mark and the login in `small`/`text_muted`; the marks are the app's `CHECK` in `success.icon`, the kit's
`XMARK_SMALL` in `danger.icon`, the comment glyph in `icon_muted` and an 8 pt ring in `icon_muted`; changes requested come first).

**The description** (`overview-description`, a section heading in `body_medium`, 14 / 500, like every section heading of a page) is the kit's `Markdown` (`rune-kit`'s `markdown` feature, which this crate turns on): headings, lists, code (the kit's highlighter), tables, quotes, and task-list boxes read-only (`tasks_read_only`: role `checkbox`, `itemSelected` for a checked one,
never focusable), selectable, `scroll_wide`. It is the forge's text and is not trusted, so its source is read once before the kit draws it (`overview::sanitize`, the same pulldown-cmark): an image is "Image: alt (`address`)" as text (the kit is given no pictures to show, so nothing
is fetched), a link whose address is not `https://` (a script, a file, `http://`, a relative address, an autolink of any of them) is its text with the address after it as inline code and is not a link at all, and a bare `https://` address is made a link (the kit's own autolinking is off, since it also links `http://`
and `www.`). A link that remains has its whole address as its tooltip (`link_help`) and opens through `Rundr::change_open_link`, which opens only `https://` (`overview::open_rule`: the origin's own host, or any other https host with the tooltip having shown it), with the opener a link in a terminal uses
(`rundr_term::links::open`, which the tests replace with a recorder), and takes the keyboard back to the view. A description of more than 200 KB is cut by the library and the heading says "cut at 200 KB". With no request it is the first commit's body ("from the first commit"), drawn the same way; with none, "No description." in `ui`/`text_muted`.

**The checks** (`overview-checks`, heading "Checks" with the summary line, `small`/`text_muted`, in its `note`): a group header per workflow or stage (`overview-group-N`, 28 pt, `small_medium`/`text_faint`; none when no check has a group) and a 28 pt row per check (`overview-check-N`, 8 pt inside, 8 pt gap, radius `md`, label "unit, failing"):
the status mark in a 16 pt slot (`mark`, label and tooltip the status word: a check in `success.icon`; a cross in `danger.icon`; the kit's `Spinner` (14 pt, `icon_accent`) running; a 10 pt ring in `icon_muted` pending; an 8 pt dot in `text_faint` cancelled; an 8 by 2 dash in `icon_muted` skipped; a `?` unknown), the name
(`ui`, `text_base`, cut), how long it took in `small`/`text_faint` and, where it has an address, a 14 pt `OUTLINE_ARROW_UP_RIGHT` in `icon_muted` and a press (role `button`, `hover` fill, the whole address as the tooltip, `leaves_keys`) that opens it. Order: the groups that hold a failing check first, then the library's order; in a group failing, running, waiting, unknown, cancelled,
skipped, passing. Not read yet: the kit's spinner and "Reading the request…" in its place (and the description's); failed: "Could not read the request" over the error's words (`ForgeError`'s: "glab is not installed or not on PATH", "gh is not logged in (run `gh auth login`)", "could not reach the forge", "could not find that request (or the account cannot see it)"); a read that failed
after one that worked keeps what was read. No request: the section is not there.

**The commits** (`overview-commits`, "Commits", "3 commits · vs origin/main"): the picker's own entries (`commitpick::entries`), a 28 pt row each (`overview-commit-<sha7>`: the short id in `mono` 12/16 `text_faint`, "merge" in `text_xsmall`, the subject in `ui` (`ui_medium` for the commit the view shows), a 16 pt tick in `success.icon` once the commit's files are viewed (the picker's rule), the age and `+N` `−M` in `small`), newest first; a press
(role `button`, tooltip "Show this commit in Review") goes to Review first and then shows the commit, so its view takes Review. Where the change is loading, failed or empty the section says so in `ui`/`text_muted`.

**No request** (`change-overview-none`): the head is the first commit's subject with Refresh, and under it a quiet line (`overview-none`, `small`/`text_muted`): "No open request for this branch", the watcher's error ("glab is not installed or not on PATH", "gh is not logged in (run `gh auth login`)") or "Watching requests is off, so this branch's request is not looked for. Refresh looks once."; the description and the commits follow; there are no checks.

**Keys** (`Rundr::overview_act`; `change.move`, `change.expand` and the sequencer's `gg`, `]c`, `[c` mean this here; the sequencer is given only the keys that start a sequence, `g`, `]` and `[`, so a stray `space` swallows nothing): `j` and `k` scroll the page 48 pt or, once `]c` or `[c` has put the cursor on a row, move it over the checks and then the commits (`k` from the first row lets the page scroll again);
`ctrl-d` and `ctrl-u` scroll half the viewport; `gg` and `G` go to the ends; `]c` and `[c` go to the next or previous section that is on the page, scroll it to the top of the viewport (as far as the page's end allows) and put the cursor on its first row (the description has none); `Enter` acts on the cursor's row (a check opens its page, a commit
shows in Review); `Escape` (`change.peel`) lets go of the cursor first; `o` is `request.open` (the only place `o` means anything: "Open in Review" is `Enter` in the player); `1`, `2` and `3` are the modes; `space r` opens the notices; the player's other keys, Review's marks, notes, search and selection do nothing here. The cursor row is the `pressed` fill with the 3 pt `border_focus` bar, key `cursor` inside it (as in Review). Tab is never taken; no key starts a generation. The scroll is the viewport's (`Tx::scroll_to_y`; `on_scroll_offset` reports where it is and `drawn_rect_into` where each section is, so a jump needs one frame in which
the page was drawn and `change.overview`, which `request::link`'s failing count runs from any mode, waits for the layout to stop moving before it jumps).

**Reading the details** (`requests/details.rs`, in the watcher): see "Requests, found by rundr" below and the README. Scenes: `change-overview` and `change-overview-none`, both goldens at 1280x800 (drawn on a Mac), `.desk/proof/t3-c/commands.sh` draws them in both themes. Elements a script finds: `overview-scroll`, `overview`, `overview-head`, `overview-title` (`title` inside), `overview-open`, `overview-refresh`, `overview-spinner`, `overview-state` (`state`, `target`, `target-differs`, `conflicts`, `who`),
`overview-labels` (`label-N`), `overview-reviewers` (`reviewer-N`), `overview-description` (`overview-description-head`, `overview-markdown`, `overview-no-description`), `overview-checks` (`overview-checks-head`, `overview-group-N`, `overview-check-N`, `overview-error`, `overview-reading`, `overview-no-checks`), `overview-commits` (`overview-commit-<sha7>`), `overview-none`, `cursor`, and in the header `change-request-group` and `change-request-failing`.

Scene `change-overview-passing` is the same request with every check passed: the Checks heading and its one summary line ("8 passing"), the list closed. Elements a script finds in the new head: `overview-more` (the "⋯" button) and, in its menu, `overview-more-menu-item{n}`.

### The request's discussion

`change/discuss.rs` (the state: `Threads` on the range's `ChangeView`, where a thread goes, the collapsed threads, the jumps, the words), `change/discussview.rs` (the drawing), `requests/discussion.rs` (the reading, in the watcher),
`rundr_explain::forge::discussions` and `rundr_explain::discussion` (the library: the forge's threads, and where each belongs against a diff). The forge's review threads, read-only, in Review, the Read layout and the Overview. Kit tokens
only; nothing has a colour of its own. A thread is the forge's text and is not trusted: its bodies go through `overview::sanitize` (an image is "Image: alt (`address`)" as text, a link that is not `https://` is text) and the kit's
`Markdown` (`autolink` off, tasks read-only, not selectable, `link_help` the whole address, a link opens through `Rundr::change_open_link`), set in `MarkdownStyle::from_kit(k)` with the diff's own sizes (`body_font(l.dir)`, 13 pt on a 20 line, and
`code_block_font(l.small)`) so a card does not outweigh the code it is about.

- **A thread among the rows** (`Row::Thread { f, h, t }`, key `f<f>.h<h>.t<t>`, put under line `after` of its hunk by `rows::Inserts` before the person's own notes and the composer; in the split layout under the pair that holds the line, across both halves; a hunk
  with a thread in it is never collapsed to a whitespace bar). On the grid: bar's room, **A** holds the speech bubble (`ic::SPEECH_BUBBLE`, 16 pt, key `lead-icon`, in `icon_base` while it waits for an answer and `text_faint` once resolved, tooltip "GitLab discussion, unresolved"; the same
  place and size as every row's leading icon), B is empty room (key `kind`, the gutter's width), **C** holds the card (key `thread`, `layer_01`, `radius.md`, 14 pt left and 10 pt right inside, 8 pt above and below, 4 pt between its parts, a 3 pt edge in the bubble's colour: distinct from a note's
  bordered card, which has no bubble and no edge). Its head (`head`): the author (`label`, 13 on 20 in `text_muted`, key `author`), a dot and how long ago (`small`, `text_muted`, key `age`), "Resolved" (`small`, `text_faint`) and, for a resolved thread, a quiet "Collapse" button at the right; then the first note's
  Markdown (key `body`); then, where there are replies, one 24 pt quiet button (`replies`, `small` in `text_muted` with a 14 pt chevron, the kit hover fill, role `button`, `leaves_keys`): "3 replies" (label "Show 3 replies"), which shows each reply under a 1 pt `border_weak` rule with its own head and body
  (`reply-<n>`) and then "Hide replies". The cursor on the row is `l.cursor` with the 2 pt bar as on every row.
- **Collapsed** (a resolved thread until it is expanded): one `BAR_H` (28 pt) row, the bubble centred in its slot, one `small`/`text_muted` line "Resolved · bo · 2 replies" in column C (key `folded`), a 14 pt chevron; a button (label "Resolved · bo · 2 replies: show the thread") that a press or `Enter` expands.
  Expanded, it is the card above with "Resolved" in its head and the "Collapse" button; `Enter` then shows its replies. Unresolved threads and plain comments are never collapsed. Which threads are expanded is the view's (`Threads.unfolded`, `Threads.replies`, by thread id), not saved.
- **The mark in column A** of the line a thread is under: the same bubble at 16 pt in the mark slot (key `thread-mark`, tooltip "Discussion thread"), after a letter and a note's mark and before the faint whitespace dot and the seen mark; where a pair of a split row has threads under either line, the one that waits wins.
- **The header's figure**: `change-discussion-unresolved`, a 20 pt pressable in `text_xsmall`/`text_muted` with the bubble icon among the sub-bar's figures in Review and the Overview ("4 unresolved", label "4 unresolved: show the first", tooltip "Go to the first thread that waits for an answer", `leaves_keys`): `change.discussion`.
  It counts every thread that waits for an answer, on a line of the diff or not, and is not there where none does.
- **Keys** (the sequencer: shipped sequences you can change in the Settings page or `keys.json`, in the keys help): `] d` and `[ d` the next and the previous thread among the rows (a toast says "No more discussion below." or "above", "The discussion is hidden: space d shows it." or "No discussion on the lines of this change."); `space d` shows or hides the
  discussion (`change.option` with `discussion`, the palette's "Toggle the request's discussion", the Diff options menu's *Show discussion*, after *Wrap lines* and only for a space that has a request; `change_discussion` in `settings.json`, on by default); `Enter` on a thread's row expands a collapsed one or shows and hides
  the replies of another. `] d` collides with nothing (`] c`, `] l`, `] g`, `d d` are other sequences); in the Overview `] d` and `[ d` move the cursor over the Discussion section's rows. `change.discussion` is the header's press.
- **The Overview's section** (`overview-discussion`, after the checks and before the description; heading `overview-discussion-head` "Discussion" with "5 unresolved · 7 threads" and the caveat mark `caveat-threads` where the forge's pages ran out): a 28 pt row per thread, unresolved first, the plain comments next, the resolved last, each group in the
  forge's order (`overview-thread-<n>`, label "bo, unresolved, src/review/parse.rs:10", role `button`, `leaves_keys`): the bubble (`icon_base` waiting, `icon_muted` resolved) in a 16 pt slot, `path:line` as it was written (`mono` 12/16, `text_faint`, cut at its start, at most 240 pt), the shared caveat mark `caveat-outdated` for a thread that is
  not on a line (its tooltip says why: "Outdated: the line was changed after it was written", "…its file is not in this change", "…its line is not in this change", "…could not be compared with this change"), the author and the first words of the first note as plain text, "2 replies" and the age in `small`/`text_faint`.
  `Enter` or a press on one that is on a line shows it in Review (the cursor on its row); on any other it says why in a toast. The cursor is the `pressed` fill and the 3 pt `border_focus` bar, as a check's. `]c` and `[c` take the page's sections in their order: the checks, the discussion, the description, the commits.
- **The Read layout** shows a thread under the excerpt line that holds its line (key `read-thread-<t>`, the same row as Review's, in the excerpt's block).
- **Where each thread belongs** (`rundr_explain::discussion::place`, pure): placed when its file and line are in the range's diff (a line of a hunk on the side it names) and it was made against the range's head, or the line is unchanged between that commit and the head (the diff of the two commits by its own lines: a context line stays,
  a removed line is gone, lines between hunks shift by what hunks above added or removed; a renamed file follows its rename; at most `MOST_PAIRS` (8) pairs of commits are compared per read); else outdated and in no row. Threads are never stored in `notes.json` and never in the export; coverage is untouched; a commit's view and
  the uncommitted changes have none of their own.

Scenes `change-discussion` (1280x800), `change-discussion-split` (1600x1000) and `change-discussion-overview` (`change/fixture_discuss.rs`: seven threads of a GitLab merge request on the standard fixture change: two that wait on `parse.rs`, one on a removed line, one on `fold.rs` with a picture, a resolved one, one whose line changed since, one on
the request as a whole and one resolved on a file the change does not touch; goldens drawn on a Mac). `app/src/change/discuss_tests.rs`, `app/src/requests/discussion_tests.rs` and the last tests of `app/tests/change.rs` read it back (the grid test for a thread, a collapsed line and the mark is
`a_thread_row_a_folded_one_and_the_mark_in_column_a_sit_on_the_same_grid_as_every_other_row`). `.desk/proof/n-i/commands.sh` draws the pictures in both themes and the real-`gh` check (`gh-real.txt`).

### The file tree

The tree on the right of Review's diff (`change/tree.rs`: the model, the rules and the keys; `change/treeview.rs`: the drawing) is the kit's `TreeModel` built
by `FileTree` from the change's `DiffIndex` (or, in the `All` scope, from the repository's files at the head: the list the file jump reads), drawn by the kit's `Tree`
inside a panel of the card: the scope switch (`SegmentedControl`, "Changed" and "All") on a row as tall as a file header (40 pt, its rule on the line the diff's first
file row's bottom edge is on), the filter (`TextInput::plain` on a faint fill, an outline only while it has the keys) and the rows. The panel is `layer_01` like the
steps rail, one 1 pt `border_weak` rule from the diff, no card or shadow; the rule's grab area (6 pt, `chg-tree-resize`) resizes it.

What was taken from Pierre's trees, and what was not. Taken: the tree beside the diff following it (`TreeModel::reveal` on the file being read, only when that
file changes, so a row the person moved to stays until the diff goes elsewhere; paused while a filter narrows the tree); empty folders flattened into one row (the
kit's `FileTree` does it); a git status per path as a trailing mark in the status colour (`success` A, `text_muted` M, `danger` D, `info` R and T; deleted names dimmed) with
folders carrying the count of what changed beneath them (Pierre lets folders reflect their descendants' status); a filter that hides what does not match
(`hide-non-matches`); decorations kept short and quiet, as Pierre's `renderRowDecoration` advises (here the note count and the read coverage); a row height that
is one setting for the whole tree (Pierre's `density`). Left: its search modes beyond hiding, renaming and drag and drop (a diff reader has no use for them), the
type-to-find the kit has (letters are the diff's keys here), fuzzy matching (the filter is a plain per-word substring, like the diff's search), and Pierre's own
icon set (the rows use `file_icons::file`, the one the diff's file rows draw, so one file has one icon in both panels).

Rows are 28 pt (the diff's hunk and bar rows; the diff's file rows are 40 pt headers with rules, which a tree of dozens of files cannot afford), the label 13/20 in the file
rows' medium weight (`text_base`, folders `text_muted`), icons 16 pt on a 14 pt indent grid with a chevron lane on every row so file and folder icons share a column, 8 pt
inset. After the label, right-aligned: the kit's `+N −M` (a file outside the totals draws its own at half strength), a note count (comment icon in `icon_accent`, as
the file row's), then two fixed columns, 24 pt for read coverage (the file row's 4 pt bar at 24 pt; a check in `success` once the file is viewed, that is every countable hunk of it read; the "Updated" badge's letter `U` for a file viewed that was pushed to since) and 12 pt
for the status letter, so both line up row under row at any depth. Selection is the kit's (`text_accent` at 24%); a focused tree draws a 1 pt `border_focus` ring inside the panel.

Behaviour that is rundr's. Width: `Ui.tree_width` (280 by default, the one side-panel width of `layout::PANEL_W`, 200 to 420), the view's width from the card's own `on_layout_tx` (`ChangeView.tree.card_w`); `tree::width` is the one
rule: hidden below 900 pt unless opened by hand (`ChangeUi.tree`: `shown` or `hidden`, absent when it was never said), never leaving the diff under 480 pt (it gives up
width down to 200 before it hides), none in Walkthrough mode. The rail, when there is one, takes its 280 pt before the tree is given any. Keys: `space t` and `space o` are
sequences in `change/keys.rs` (and the commands `change.tree` and `change.tree:focus`); the tree's own handler (`Rundr::change_tree_key`) replaces the kit's, feeds the
leader sequencer first (so the sequences work from inside the tree), moves only the row on the arrows (a move is not a jump; Enter and a press are), and returns false for
anything else, Tab included, so the diff's keys go on working. Coverage: a jump from the tree is `ChangeView::goto_file` (or the whole-file buffer), counted like any other
only after the person has moved in the diff (`change/gate.rs`) and the lines have stayed in view for the dwell; a press alone marks nothing.

`app/tests/change.rs` (the tests named for the tree, at 1280x800: at the usual 1000x640 the view is 724 pt wide and the tree hides itself) reads the rows, marks, counts, the
selected row, the widths and the keys back from `--tree` (rows are `treeitem`s keyed by path inside the element `change-tree`; the panel is `chg-tree`, its grab `chg-tree-resize`,
the header button `change-tree-toggle`, the scope switch `change-tree-scope`, the filter `change-tree-filter`). `change-tree` is the scene (part read, two notes), a golden at 1280x800.
`.desk/proof/tree/commands.sh` rebuilds the pictures.

### The Walkthrough player

Walkthrough mode (`change/player.rs`, state `change/walk.rs`, window side `change/playback.rs`) is a lesson player in the same card as Review. Left, the step
rail Review has (`view::rail_with`: the same rows and checks, the player's step selected; the rows are `view::step_row`, hand-built because the kit's `SidebarRow` cuts a
title to one line: a title wraps to two lines at most, and a row is 40 pt at least; a step's open box has the tooltip "N lines not read yet", from `steps::unread`) and nothing else;
right, the strip ("Step n of m", the previous and next step arrows Read has in the same place, and the title; Review's strip with the arrows), the diagram stage, the narration as a caption band under it, the transport bar (play or pause first
(`IconButtonVariant::Contrast`, the one accent of the screen) as a kit `IconButton` with its tooltip and key; one segment of scrubber per step, the current one filling with the position in the step and each with the step's title as its tooltip (`Step n: title`); the speed
button; the mute switch, a 16 pt `icons::SPEAKER` (`SPEAKER_MUTED` while off) in a small `GhostMuted` `IconButton`, key `walk-mute`, tooltip "Mute narration: M", macOS only; no skip buttons and no "Open in Review" button: the arrows are the strip's, and the code panel's head is the press) and the step's code on Review's column grid (`view::code_row`: bar, A holding the seen mark, the two numbers, the text with its
syntax colours and the Diff style's tints; the header is a file row's: file icon in B, path in C, `+N −M` in D). **How the column is shared out** is one pure function, `sizing::sizes` (`change/sizing.rs`): the player builds from it, the code panel's scroll and the keys and drag that resize it read what it gave (`ChangeView.sized`, set by each build), and the stage's size, which the pan clamp reads, is the height it gave the stage. Top to bottom: the strip (36 and its rule), the diagram stage, the caption band, the transport bar (44 pt) and the code panel, whose top edge is the boundary the person drags. **Auto** (`Ui.walk_code` absent in `ui.json`): the caption band is exactly the lines the narration takes at the width it has, one to four whole lines (a 1 pt rule, 12 pt above and below, 26 pt a line; a longer narration scrolls inside it, see Narration); the stage is as tall as its drawing needs at scale 1 and its padding (`diagram::needs`: the arrangement `layout` picks in a stage of the cap's height, at the scale it gets there, cut to 1; it depends on the stage's width and the column's height and never on the stage's own height, so nothing chases itself), never under 120 pt and never over 40 % of the column, past which the drawing is scaled down to 0.8 at most and then scrolls; the code panel has everything that is left, so it is the largest part (at 1280x800 the fixture's panel has room for 16 rows). An excerpt shorter than that panel makes the panel only its head and its rows (never under 96 pt, so a two-line excerpt has 15 pt of panel under its last row), and the spare goes to the stage (up to 60 % of the column), then to the caption band (two lines' worth more, the narration centred in it in whole lines), and what is still left is shared equally above the stage and under the panel (`Sizes::lead`, `trail`), so the content of the column is centred under the strip. A drawing is scaled up to fill a stage larger than it needs, to at most 1.6 times (`diagram::UPSCALE_MAX`); its text only grows from the type scale it is drawn at (13 and 12 pt at 1x). Resizing the window, a step with another caption and the rail toggling run the same function again, so only what the caption's lines (and an excerpt's length, through the spare) require moves. **Manual** (`walk_code` is a share of the column): the boundary between the transport bar and the code is the person's. Its handle (`walk-code-resize`) is a 7 pt strip centred on it, over the transport bar's bottom rule and the panel's head, with the resize-row cursor and a 2 pt `border_focus` line that shows while the pointer is over it (rule 4: `group_opacity`, instant) and while it is dragged. A drag is measured from the press (`Drag.dy`, the pointer's travel since it): the panel is its height at the press less that travel, held between 96 pt and what leaves the strip, one caption line, the transport bar and 120 pt of stage, so the pointer stays on the boundary, a press does not jump, and coming back from past a limit tracks the pointer at once. The stage takes what is left and scrolls (the `walk-pan` viewport) over a drawing that no longer fits it, and the band gives up whole lines before the stage gives up points: a drag is never refused, and nothing is given back or centred. A double press on the handle (`Drag.clicks`) gives the panel back to auto, and so does `\`; `=` and `-` make it three rows (60 pt) taller or shorter than it is shown now. `ui.json`'s `walk_code` is absent (auto) or a share, written when a drag ends or a key is pressed; a share stays a share across steps and window sizes, and the `0.35` the first versions wrote for everyone who never dragged is read as auto. The footer says where the player is and the keys, in `text_xsmall` (`text_xsmall_medium` for the position), the hint in `text_muted`.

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
- **Keys** (the `change` section of keys.json and the sequencer's `space` keys; the table is "Keys: one grammar", below; listed in the keys help): `space` is the leader and never plays: `p` plays or pauses (Read: speaks the step), `l` `right` next step, `h` `left` previous step (`n` is the
  search's next match and is not bound here; `m` is Review's mark and is not bound here), `r` replay, `<` `>` speed, `Enter` opens the step in Review (`o` is the Overview's open the request and is not bound here), `j` `k` `ctrl-d` `ctrl-u` scroll the code, `=` `-` make the code panel three rows taller or shorter and `\` gives it back to auto (`code-grow`, `code-shrink` and `code-auto`; none of the three is bound anywhere else, the app's zoom being `ctrl-=` and `ctrl--`), `shift-h` `shift-j` `shift-k` `shift-l` pan the diagram and `0` recentre it (all of
  them `change.walk:…` commands, so the help lists them as `change.walk pan-left` and so on), `1` `2` `3` modes, `space u` mutes or unmutes the narration, `space m` the Map, `space s` the steps, `space p` the layout (Read or Play), `w` (in Review) back to the step that owns the
  hunk under the cursor. Tab is never taken, and
  nothing here starts generation (no key does, anywhere: see below).
- **Open in Review** pauses, puts the cursor on the row of the step's first excerpt line (its file expanded) and washes the rows that stand for the excerpt's lines for 1.2 s. With "Hide whitespace changes" on, that
  line may have no row of its own, and the jump is to the row that stands for it (see "Hide whitespace changes", above).
- **No walkthrough**, and **summary**: a state card (the 460 pt block, text left, buttons under it), as the other states of the view are. The first says what a walkthrough is and how it is made and has the one
  `ButtonVariant::Contrast` of the screen, "Generate walkthrough"; the second shows the summary and the reasons the steps were dropped and has the same button to try again.
  While a run is going on the card shows its phases and "Cancel" in place of the button (see below). Before a run the no-walkthrough card says what will be used, and after a failed run it is the failure card (both below).

Scenes: `change-walk` (the fixture change with a walkthrough of three steps, six nodes and five edges, three of them labelled; a script presses space and `--at`
stops inside a step), `change-walk-summary`, and `change-review` with `1` pressed for the state with no walkthrough. `change-walk-file` plays a `walkthrough.json` named by
`RUNDR_WALK_FILE` over the fixture change (the steps' hunks are not in its diff, so the code panel shows each excerpt's own text): only for looking at what a model really
wrote. The scripted tests read the lit word (`walk-word-mark`: `index/count`), the nodes (`node-<id>`, labelled `…, lit` or `…, dim`; an absent one is not in the tree),
the edges (`edge-<n>`, labelled `…, drawn 0.88`) and the rail's checks from `--tree`. `.desk/proof/m5/commands.sh` rebuilds the pictures of this milestone.
The column's layout is read the same way: the parts are `step-strip`, `walk-stage`, `walk-narration` (the band: its text is `narration`, its viewport `walk-words-<step>`), `walk-transport-bar` and `walk-code` (its viewport `walk-code-<step>`), one under the other inside `walk-main`, and the handle is `walk-code-resize` with `walk-code-line` (its opacity says whether it shows). A script drags it with `{"type": "down"|"move"|"up", "x": …, "y": …}` events (a drag's `up` needs the pointer's position too, or it is released where the press was) or `double-click` on its key, and the keys are `=`, `-` and `\`. A scene never writes `ui.json` (every file of a scene is a fixture), so the stored share is proven in the unit tests (`a_dragged_share_is_written_to_ui_json_and_read_back_…`); `app/tests/change.rs` (`walk_layout_…`) reads every size back from `--tree` at 1280x800 and other windows. `.desk/proof/walk-layout/commands.sh` rebuilds the pictures of the layout, and the `change-walk*` goldens, drawn on a Mac, are redrawn for it with `RUNDR_UPDATE_GOLDENS=1`.

### Look closely, and the rest

`change/rest.rs` (the rules and the rail's state), `change/restview.rs` (the drawing), `Walkthrough.rest` and `Step.look` in `rundr_explain::model` (both optional, left out of the file when empty).

- **The badge.** A step with `look` carries the kit's `Badge` geometry (16 pt high, 4 pt padding, radius 2, `small_medium` at 11 pt line height, 0.5 pt outline) in neutral colours (`layer_02`, a `border_base` outline, `icon_base` and `text_base`: warning yellow is for caveat marks and "Updated" only, rule 3; built by hand
  because `Badge` has no neutral outline variant) with `icons::EYE` (12 pt, drawn on half units: a hexagonal outline with 45 degree flanks and a pupil on whole pixels; measured with the diagram glyphs by `icons::tests`) before the words
  "Look closely"; key `look`, tooltip the reason (`view::look_badge`). In the rail it is on the row's second line after the file; in the strip ("Step n of m" and the title, in Review and in the player) it is followed by the reason in `text_xsmall`,
  `text_muted`, cut with an ellipsis (`step-look-reason`), the row `step-look` carrying the whole reason as its tooltip. The player's scrubber has a 6 pt dot in `icon_base` (`scrub-look-<n>`) at the start of each such step's segment, above its track, and the segment's
  tooltip and label say `Step n: title. Look closely: reason`. A row's label ends `, look closely: reason`.
- **The rest in the rail** (`restview::rail_section`): under the steps, a kit `SidebarSection` "The rest" with the group count (key `rest`), a row per group (`rest-<g>`: the step rows' shape and padding, a chevron in the avatar slot, the title as a wrapping two-line label, "N files" in the caption line, the box in the 20 pt status slot,
  the note as the tooltip). The box is the step check once every file of the group that counts toward coverage is ticked (`ChangeView::group_figures`), an empty box with "k of n files viewed" before, nothing for a group with nothing that counts (a lockfile and
  a deleted file). An open group is followed by its files (`rest-<g>-<i>`: 28 pt, set in 32 pt, the file-type icon, the path with its directory dim, then the tree's marks in the tree's columns: `+N −M` (at 55 % opacity for a file outside the totals), a 16 pt tick column (the check
  in `read`, the "Updated" letter) and a 12 pt status letter in the tree's colours). Open groups are the view's (`Rail.open`), not saved. The rail's cursor (`Rail.cursor`) is an index into `ChangeView::rail_items` (steps, then groups with the files of the open ones), so
  for a step it is the step's number. With the rail holding the keys (`space s`): `j`/`k` move over all of it, `Enter` on a step shows it, on a group opens or closes it, on a file goes to its header in Review (`goto_file`: expanded, at the top of the view); `l` and `right` open the group
  (or go to its first file when open), `h` and `left` close it (or go from a file to its group). These two keys are bound to nothing else in Review (they are the player's next and previous), so the rail takes them before the keymap, only while it has the keys.
  A file the diff does not have (a walkthrough carried over a refresh) is drawn faint with no marks, and a press says so in a toast.
- **The closing card** (`player::closing`, `restview::card`). `Walk.closing`: "next" on the last step of a walkthrough with a rest (`ChangeView::walk_next`) shows the card in place of the stage, the narration and the code; the step stays the last one, nothing is playing or
  lit, no dwell runs (nothing is counted as seen), play and next do nothing, previous (or a press in the rail or the scrubber, replay) leaves it for a step. Auto-play stops at the last step as before; only a manual "next" goes on. The strip reads "After step n" and "The rest"; the card
  is a scroll column (`walk-rest`) of at most 640 pt: "The rest" (`body_medium`) and a line that counts the files and groups, then a section per group (`rest-card-group-<g>`: title in `ui_medium`, "N files" in `small` `text_faint`, the group's box, the note in `ui` `text_muted`, and its files as 28 pt pressable rows
  `rest-card-file-<g>-<i>` with the path and the same marks). A file opens in Review; `Enter` and "Open in Review" go to the first file of the rest. The transport stays: the scrubber is full; the strip's previous arrow is enabled and its next arrow is not.
- **`]l` and `[l`** (`keys.rs`: sequences, shipped and changeable, in the keys help): the cursor goes to the first line of the next or previous look-closely step's excerpt in the diff's order (not the walkthrough's), its file expanded (`ChangeView::jump_look`, `show_step`); where there is none that way a toast says so. They share the held `]` and `[` with `]c` and the bare file jumps (the bare ones still fire after the 250 ms wait).
- **Done** (`rundr_explain::coverage::step_done`, for every step, a look step included): a step is done when its hunk is marked, or its excerpt is covered and the hunk was seen through a manual arrival that stayed for the dwell (`via.walkthrough`); scrolling past in Review (`via.review`) and auto-play do not finish it. `via` is the hunk's, so two steps on one
  hunk share it once one was arrived at by hand and the other's lines were seen. The **Summary** (`space e`) has a section "Look closely" between the figures and the hunk list: its head (`look-head`) holds the words and `2 of 3 look-closely steps done` (`look-count`), then a row per step
  (`look-row-<n>`: the check, or an empty box, the title, its reason in `text_muted`, the place `path:lines` in `text_faint` cut at its start; tooltip the reason), the ones not done yet first; a press goes to the step in Review. `notes.md` opens, under its header, with `## Look closely`, `N of M done.` and one line per step
  (`- [x] **title** (`path:lines`, done): reason`, `not done` otherwise) in the walkthrough's order; none where the walkthrough has no look step (`notes_to_markdown`, unchanged, is that case).

Scenes: `change-walk-look`, `change-rest`, `change-summary-look` (`fixture::walkthrough_look`: the second and third steps ask for a look; the rest is the lockfile with the deleted file, and the renamed file). `app/src/change/rest_tests.rs` and the last tests of `app/tests/change.rs` read them back; the export's golden is
`app/tests/golden/notes-export-look.md`.

### Richer steps: several excerpts, lettered notes, look kinds

`Step.excerpts`, `Step.also`, `Step.questions` and `Look.kind` in `rundr_explain::model` (all optional with a serde default and left out of the file when empty; the version stays 1), the generator's rules in `gen/validate.rs` (rules 8 to 14), `change/stack.rs`
(the player's code panel), `change/steps.rs` (the pure rules).

- **The data.** A step has 1 to 4 `excerpts`, each `{ hunkId, hunkRef, path, lineStart, lineEnd, excerpt, caption (at most 120, may be empty), notes: [{ line (0-based inside the excerpt), title (at most 60), body (at most 280) }] (0 to 4) }`.
  The step's own `hunkId … excerpt` fields always mirror the first excerpt (`Step::set_excerpts`, `mirror_first`, which the store's `fit_walkthrough` applies to a file's steps), and a step with no stored `excerpts` is read as one built from them
  (`Step::excerpts()` yields both the same way, borrowed, so nothing allocates); one excerpt with no caption and no notes is not stored twice, so an old file is written back byte for byte. Two excerpts of a step may come from different files and
  hunks and may not share a line of one hunk; a note's line is inside its excerpt. `Look.kind` is `tradeoff`, `contract`, `product`, `risk` (what no kind means) or `accessibility`, said "A tradeoff to weigh", "A contract to check", "A product call",
  "A risk to judge", "An accessibility call" (`LookKind::label`). `also` is 0 to 8 `{ path, note (at most 120) }`, `questions` 0 to 3 texts of at most 160 characters.
- **What the model is asked, and what is checked.** The prompt describes all four with one compact example and asks for one to three excerpts where the change spans places, captions that say why this excerpt is shown, and notes only where a line needs
  one; its budget rules are unchanged, and the model still gets the diff in the prompt with every tool off. Each excerpt passes the checks the single one did; each new rule gives one named reason (excerpts not a list of 1 to 4, overlapping excerpts, a long
  caption, too many notes, a note line outside its excerpt, a long title or body, an unknown kind, an `also` path that is not in the diff, too many `also` files, too many or too long questions). The answer without `excerpts` (the old `hunk` and `excerpt`
  of the step) is still accepted. A file in a step's `also` is placed for the every-file rule (`gen/rest.rs`); `also` and `rest` for one file are allowed and `rest` wins for grouping.
- **Coverage.** `coverage::step_done`: every excerpt is read (its hunk marked, or every counting changed line seen); an excerpt with no changed line neither finishes nor blocks, a step none of whose excerpts has one is done only by marking a hunk, and an
  excerpt whose hunk is not in the diff blocks. `step_done` needs the hunk of each excerpt that has lines to be marked or arrived at by hand. A manual arrival marks every excerpt's lines (`ChangeView::mark_step`). The owner of a place in the diff (`steps::owner`,
  the rail's selection, the strip, `w`) is the first step with an excerpt on that hunk that holds the line, else the first step on it; the step the player is on wins when one of its excerpts holds the cursor's line.
- **The player's code panel** (`stack::panel`, on Review's column grid). The first excerpt's header is the panel's fixed head, as the one excerpt's always was (key `walk-code-head`); the others' headers (`walk-code-head-<i>`, 40 pt and a rule, the same cells) are rows of the
  scroll, each excerpt after the last one's notes. Under a header, the caption as one row in column C (`caption-<i>`, `ui`/`text_muted`, cut with an ellipsis, the whole in the tooltip), then the lines (`l<n>` in the first excerpt as ever, `e<i>l<n>` in the others, `n` the
  hunk's line index), then the notes. A note's letter is the kit's accent in a 16 pt square outlined 1 pt in `icon_accent` with the letter in `small_medium` (`view::letter_chip`, key `note-letter`, its text `letter`): in column A of the line the note is on (in place of the seen mark;
  `view::mark_slot`) and again in column A of the note's row under the excerpt (`note-<letter>`: the title in `ui_medium` with `line N` in `small`/`text_faint` after it, the body in `ui`/`text_muted`, wrapped, in column C). Nothing is off the grid: letters, captions and notes' words
  share the code rows' columns A and C. The panel's height is worked out from `stack::rows_of` (headers, captions, lines and the notes' wrapped lines, estimated from the panel's width). When an excerpt's hunk is not in the diff its own text is shown, without numbers.
  "Open in Review" goes to the first excerpt (the cursor on its first line, its lines washed); the rail's file line names the first excerpt's file and how many more files there are (`parse.rs +1`); the Summary's look row shows the first place and `+N`.
  The strip says the kind of a look that states one (`step-look-kind`, `text_xsmall_medium`/`text_base`, between the badge and the reason; the whole `step-look` is at most 480 pt so the title keeps room); a look with no kind says "Look closely" only, as it did.
  `also` and the questions are in the data and are not drawn by this player.
- **The export.** Under a look step the Summary's rule applies to the export (`notes::look_blocks`): `- [x] **title** (` + one `path:lines` per excerpt, comma separated + `, read): reason`, then one line per lettered note: `  - **A** `path:line`: title: body`
  (the new-side number, the old side with ` (old)` for a removed line).

Scenes: `change-walk-rich` (the player on the fourth step of `fixture::walkthrough_rich`) and `change-summary-rich`; `app/src/change/stack_tests.rs` and the last tests of `app/tests/change.rs` read them back, and the export's golden is `app/tests/golden/notes-export-rich.md`.
`.desk/proof/t3-e/commands.sh` rebuilds the pictures and the real generation.

### The Read layout, the steps' dropdown and the page of the rest

`settings.json`'s `walk_layout` (`read`, the default, or `play`) chooses how Walkthrough mode lays a step out (`change/read.rs`: rules, state, keys and what a press does; `change/readview.rs`: the drawing; `change/stack.rs`'s `part` draws the
excerpts for both layouts). It is one setting of the window, like the Diff options: the two-segment kit `SegmentedControl` "Read | Play" at the right of the walkthrough's step strip (key `walk-layout`, two 66 pt segments, tooltip with the keycap
`v`; a press runs `change.walk` with `layout-read` or `layout-play` and then `tx.blur()`, so the keys stay with the view), the key `v` in Walkthrough mode (`change.walk:layout`; it is bound to nothing else in any section, and in Review and
Overview it is not a key), and the palette's "Toggle Read and Play layout", "Read layout" and "Play layout" are one path (`Rundr::change_set_walk_layout`: settings.json is written, the step and the arrival stay). `walk_map` (`d`, `change.walk:map`, the
Map row's press) is the Map's open state. A scene is drawn with `walk_layout: play` (`scenes::base`) unless it is one of the Read scenes, so the player's pictures and tests are what they were.

**The strip** is a 36 pt row and its rule (`view::STRIP_LINE_H`, `sizing::STRIP_H` 37, in both modes: Review's strip is 36 + 1 as the player's, so switching modes moves nothing below it, and it is one secondary band with the tree's head and filter and the picker's search, `layout::band::SECOND`): "Step n of m" (`step-count`, `text_xsmall_medium`/`text_muted`), the
kit `IconButton`s previous and next right after it (`read-prev`, `read-next-step`, `Large`, 28 pt like every icon-only button of a strip, `GhostMuted`, `leaves_keys`, tooltip with the live key, no inline keycap; the same two in the same place in Play, as `walk-prev` and `walk-next`), the Read | Play control and,
where the system speaks (`speech::supported`, macOS), the speaker (`read-speak`, `icons::SPEAKER`, runs `change.walk:play`; unmuting first when narration is muted). The player's strip carries the same control after its title and look.

**The page** is one scroll viewport per page (`read-scroll-<page>`, so a page starts at its top; the page is the step's number, or one past the last for the rest) over `read-page` (24 pt sides, 24 above, 40 below, 24 between blocks, on `bg_base`). Top to bottom:
- **The head** (`read-head`, 12 pt gap): the title (`read-title`) in the kit's largest content heading, the Markdown's first level (17 on a 24 line, weight 600, `text_base`), and the narration (`read-prose`) as plain text in `k.ty.body` on the Markdown's
  22.4 line, `text_base`, `max_w` the width of 72 characters of that type (`readview::measure`, measured, about 470 pt). At rest it has no spans; while it is spoken (`walk.playing`, where there is a voice) the word being said is lit as the player's is.
- **The callout** (`read-look`, role `status`, only for a step with `look`): the neutral surface (`layer_02`, a 1 pt `border_base` hairline, `k.radius.md`, 14 pt by 12 inside, 10 pt gap, no warning fill and no coloured edge), the eye (`icons::EYE`, 12 pt, `icon_base`), the kind's label
  (`read-look-kind`, `ui_medium` in `text_base`: `LookKind::label`, "A risk to judge" for a look with no kind) and the reason (`read-look-reason`, body, `text_base`). The kit has no alert component; this is a quiet card on the page's own surface.
- **The Map** (`read-map`, only for a walkthrough with nodes): a 32 pt row (`read-map-head`, a button: a 16 pt chevron and "Map · 6 nodes", `ui_medium`/`text_muted`, the kit hover fill; the tooltip names `space m`) that is collapsed unless `walk_map`; open, the diagram (`diagram::draw` over
  `v.placed`, shared with the player's cache) at this step's state in a bordered stage (`read-map-stage`) as tall as its drawing needs (160 to 480 pt), with a `Frame` that is at rest (`playing: false`), so every edge of the step is whole: nothing is drawn in over time here.
  A drawing larger than the stage is a `scroll_xy` viewport (`read-map-pan`) with no pan keys.
- **An excerpt** (`read-excerpt-<i>`, `<i>` from 0, at most four; with notes to the right it is the left child of the row `read-excerpt-row-<i>`): a block with a 1 pt `border_weak` border, `k.radius.md`, `bg_base`, clipped. Its header is the player's (`stack::head`: the file's
  icon in B, the path with its directory dim in C, the signature, `+N −M` in D; key `read-head-<i>`, a pressable `button` with the tooltip "Open this excerpt in Review") over a rule, the caption (`caption-<i>`, `ui`/`text_muted`, wrapped, in column C), then the code
  (`read-code-<i>`, the lines `l<n>` in the first excerpt and `e<i>l<n>` in the others, exactly `stack::part`'s rows: `code_row_with` on Review's grid, the Diff style's tints, the settings' wrap: not wrapped, the lines scroll sideways inside the block (`scroll_x`) and the header and notes do
  not). A letter (`note-letter`, `view::letter_chip`) is in column A of a noted line, in place of the seen mark; a line the person wrote a note on has the note's mark (a letter wins), and the notes written there sit under the line as in Review (`panels::saved_row`), and so does the composer
  (`read-compose`). The cursor's line has the cursor's wash and bar; a line whose letter is lit has the emphasis wash.
- **The notes**: where the Change card is at least 1100 pt wide (`read::notes_right`; the page is then about a column's width less, 1004 pt at 1600) a 280 pt column (`read-notes-<i>`) 16 pt to the right of the block, from its top, one card per note (`note-<letter>`: 12 pt inside, 8 pt apart, 1 pt border,
  the letter chip, the title in `label`, `line N` in `small`/`text_faint`, the body in `dir`/`text_muted`); else the player's note rows under the block's last line (`stack::note`, in the block, on the grid's columns A and C). A note lit by the pointer on it (or on its line), or by the cursor on its line, has the
  cursor wash (`l.cursor`) and, as a card, an `icon_accent` border; the letter is the link, so the same note and line light together.
- **Also in this step** (`read-also`, only with `also` files): a heading (`body_medium`, 14 / 500) over a bordered list (`read-also-list`, 1 pt rules between its items); a row (`read-also-<j>`, 32 pt, a 16 pt chevron, the file icon, the path, the note right-aligned in `dir`/`text_muted` cut with an ellipsis, `+N −M` from the rest's marks) expands
  the file under it (`read-also-rows-<j>`): the file's own rows of `ChangeView::rows` drawn by `view::row_plain` (Review's rows with no press of their own: the hunk headers, the bars of unchanged lines and their buttons, the lines; the split layout where Review is in it), at most
  `read::ALSO_CAP` (400, a plain column: the virtual list needs a viewport of its own) and then a row `read-also-more` with "Showing the first 400 of N rows." and an "Open in Review" button. A file that is collapsed in Review is expanded by this (one collapse state, shared). Each row reports whether it is in the viewport
  (`on_visible`), and those rows are what the ordinary Review dwell reads (`ChangeView::watch_rows`).
- **Questions to consider** (`read-questions`): a heading over chips (`read-question-<q>`, 1 pt `border_weak`, `k.radius.md`, 12 pt by 6, `ui`/`text_muted`, at most the measure wide, hover fill, role `button`), and the kit `Button` "Ask about this step" (`read-ask`, `Small`, `Neutral`; no accent).
  A press runs `Rundr::read_ask`: the text is `read::question_text`: `[rundr] step 3 "<title>" (<path>:<lines>): <question>`, every part cleaned by `requests::tell::clean` and the whole cut at `tell::MESSAGE_MAX`; with no question it ends in `: `. It then takes the one path asking about lines takes (`Rundr::ask_the_agent`, "Ask the agent about a selection", below), which a press is the person's own act for: it does **not** need the space's "Tell the agent" (which stays about the watcher's automatic lines; the step questions needed it before), is not held to the watcher's one message a minute, and types into the space's agent terminal (a list asks which where there are several), with an Enter (`\r`) only where "Press Enter after it" is on and there is a question; the toast is "Typed into <agent>" with a "Show terminal" button.
  With no agent the text is copied (`Tx::copy`) and the toast is "No agent in this space · question copied"; a terminal the person typed in a moment ago is left alone (copied, with the reason). Nothing in the page starts a generation.
- **The footer** (`read-footer`, at most the prose measure wide): a quiet `GhostMuted` "Previous" (`read-previous`, the previous page; not on the first) at the left and at the right, under the text's right edge, the one `ButtonVariant::Contrast` button, `Large`: "Next: <title>" (`read-next`; its label wraps at the measure less 160 pt and the button grows by whole lines), "Next: the rest" or, on the last page, "Finish walkthrough" (`read-finish`: Review, then the Summary).
  All of these are `leaves_keys`.

**The page of the rest** (`walk.closing` is the page: "After step n" in the strip): the heading "The rest", a line that counts the files and groups, and for each group (`rest-card-group-<g>`) its title and file count, its note and a bordered list of its files (`rest-card-file-<g>-<i>`, 32 pt: icon, path, `+N −M`; a press opens the file in Review), in the same list style as "Also in this step"; then "Finish walkthrough".

**The steps' dropdown.** Where the Change card is under 900 pt wide, or the code would be under 720 pt beside the rail and the file tree (`read::rail_folded`, `tree::layout`; not before the card has been laid out), neither Review nor the two layouts of Walkthrough mode draw the rail (`Rundr::change_rail_shown`, which the tree's and the split layout's widths use too): the strip's "Step n of m" is a `GhostMuted` `Small` button
(`step-rail-button`, the words in `step-count`, a chevron, `.expanded` while open, tooltip "Steps: Step n of m" with the keycaps of `space s`; in Review with no step under the cursor it says "Steps"), in a row `step-rail-trigger` that the popover is anchored to. The popover (`step-rail-popover`, 440 pt, the kit's `popover::anchored` and `raised`, a `scrim`) has a 36 pt head ("Steps", and
"x of y steps done" in `steps-read`), a divider and a list at most 360 pt tall (`step-rail-list`): a row per step (`step-<n>`, 32 pt: a 20 pt bullet with the number, which is a check in `success.bg` once the step is done; the title, bold for the page's step; the Look closely badge with the kind in `small`/`text_muted` for a step that asks for a look), then a row per group of the rest
(`rest-<g>`; a press goes to the page of the rest). The popover is open while `ChangeView.rail.focus` is: `space s` (Review: `toggle_rail`; Walkthrough: `change.walk:steps`, the same key) or a press on the button open it, and Escape, a press outside it or a pick close it; while it is open `j` `k` (and the arrows) move the rail's cursor and `Enter` picks (a step goes there as a manual
arrival; in Review the cursor goes to the step's first line). The button and the rows do not take the keyboard.

**Keys** (`change` section of keys.json, bound in Walkthrough mode only; the sequencer is given only `g`, `]` and `[` there, as in the Overview, so `space` stays "play"): `l` `right` `n` next page, `h` `left` `p` previous (`change.walk:next|previous`), `j` `k` `ctrl-d` `ctrl-u` scroll 48 pt or half the viewport, `gg` `G` the ends, `]c` `[c` the next and previous block (the excerpts, then the also-files, then the questions),
`up` `down` (`change.walk:up|down`) inside a list (down from an excerpt's header into its lines; the rows of the also-files and the questions; never out of the list), `Enter` and `o` (`o` is `change.walk:open`) on the cursor (an excerpt or one of its lines: that excerpt in Review with the cursor on its first line and its lines washed; an also-file: `Enter` expands it, `o` opens it in Review; a question: `Enter` asks it; with
nothing under the cursor `o` is "Open in Review" of the step's first excerpt, or of the rest's first file), `c` on a focused line (the composer under it; with no line focused a toast says to move to one), `d`, `v`, `s`, `space` and `m` as above, `1` `2` `3`. `r` replays the step where there is a voice, and `<` `>` set its speed. Where there is no voice `space` does nothing and the footer's hint says so ("space speaking is not available here").

**Coverage.** The player's honesty, per excerpt (`ChangeView::read_watch`, from `walk_tick(read: true, …)`): a page counts only after a manual arrival, never the rest page; an excerpt's changed lines are marked (`mark_excerpt`: `via.walkthrough`) once it has been in the viewport for the step dwell (`RUNDR_EXPLAIN_DWELL_STEP_MS`, 1.5 s) with the window active
(`read::in_view`: half of the block, or half the viewport where the block is taller; each block's and the viewport's rects are `drawn_rect_into` lives that the page keeps in `ChangeView.read.frame`); a block that leaves the viewport starts over, and the step's own whole-page dwell does not run. The rail's check appears when every excerpt of the step is covered (`steps::check`). Read has no auto-advance
(`Walk.stay`): a step spoken to its end stops on its page.

**What the tests read.** `app/tests/change.rs` (the last tests: the page's content and its letters by line key, the notes' x at 1600 and their y at 1280, hover and cursor light-up, `v` and the control, pages by key and by the footer's buttons, scroll keys, the cursor's blocks and lists, also-files expanding, questions (copied, and typed with `change-read-agent`),
`c` and its note in the same store, the map, `space` without a voice, the dropdown in Read, Play and Review at 1000 pt, the dwell and every button leaving the keyboard) and `app/src/change/read_tests.rs` (the rules, the question's text and cleaning, the typed path with a fake terminal and the one-a-minute and Enter rules, the layout's persistence in settings.json, the dwell by hand, a recorded voice).
Scenes: `change-read` (1600x1000), `change-read-narrow` (1000x700, the dropdown open), `change-read-rest` and `change-read-agent`; `.desk/proof/t3-f/commands.sh` draws them in both themes and a real walkthrough in Read.

### The Change header, two rows

`change/header.rs` (it replaced `view::header`). Row 1 (`change-header`, 44 pt, the card's 14 pt sides and 12 pt gaps): the source picker, the request link, `change-name` (`change-label` in `ui_medium`/`text_muted`, `change-title` in `ui_medium`/`text_base`), the mode control (`change-mode`, 312 pt: three segments of 104, `layout::MODE_W`; the review's 288 does not hold "Walkthrough" in the kit's `SegmentedControl`, which pads a segment 12 pt each side) and close (`change-close`). The name has what the row leaves (`header::name_room`, from the card's width, the measured picker
and request link): the label leaves first (the title's tooltip then carries the branch), then the title is cut with an ellipsis and keeps 112 pt, which is at least 16 characters and the ellipsis (`header::TITLE_MIN`), so at 1000 pt the title is there and the picker shrinks to 150 pt before it goes; the picker, the link, the mode control and close never go, and at 1000, 1280 and 1600 pt of window every control of every mode is inside the card and overlaps none (tests read the rects at all three).
Row 2 (`change-subbar`, 28 pt, `layer_01`, a 1 pt `border_weak` rule under it) holds one measure per mode on the left (`change-subbar-figures`; `text_xsmall`/`text_muted`, shrinking with an ellipsis, 56 pt at least), then the notice chips, then the mode's tools on the right (`change-subbar-tools`): Walkthrough has `change-steps-done` ("2 of 6 steps done · 1 look-closely step left") and regenerate `change-generate`; Review has `change-files-viewed` ("2 of 4 files viewed · 1 updated", the lines and hunks in its tooltip, "5 of 10 lines seen · 1 of 3 hunks viewed"), `change-commits` ("3 commits · vs origin/main", the caveat marks) and, on the right, go to file `change-files`, the tree `change-tree-toggle` and Diff options `change-options`; a commit's view keeps its own `change-coverage` (`this commit … · all changes …`); the Overview has `change-request-state` (the request's state words, or the commit count with no request) and no tools, and keeps the bar so the page does not jump. Nothing repeats across modes: the three figures are the three modes' own. The tools are 24 pt buttons (`header::TOOL`) that never shrink. The Read | Play control is in the step strip, not here.

### Notices are chips, not strips

What used to be a 32 pt band under the sub-bar is one chip each at the right of the sub-bar (`change/notices.rs`; before the tools): "Newer commits" (`change-newer`, `refresh.rs`), "Walkthrough out of date" or "Instructions changed" (`change-stale`, `stale.rs`), "Changed on disk" (`change-worktree-stale`, `uncommitted.rs`), all in the caveat style (the kit's warning tokens: a legitimate warning use), and "merges into develop" (`change-target`, Review only), neutral. A press on a chip opens one popover (the kit's `Popover`, modal; it does not take the keyboard to a Tab stop) that lists every notice there is with its sentence and its button: "Refresh" (`change-refresh`, newer commits; `change-reload`, changed on disk: "reload" is "refresh") and "Regenerate walkthrough"
(`change-rewrite`, which opens the same "Regenerate walkthrough?" dialog as the sub-bar's button: nothing starts a run from here). When two notices exist both chips show; where the sub-bar cannot hold them (the card's width less the tools less 240 pt kept for the measure) they become one "2 notices" chip whose popover lists both; one notice never collapses. `space r` (in the keys help, every mode) opens the popover, and does nothing without notices; no key starts a refresh, a generation or a send. State: `Rundr.change_notices_open`, folded into `change_has_keys`, `change_floating` and `change_reading` (`change_notices_showing`). Tests: `app/src/change/notices_tests.rs`, `app/tests/change.rs` (the stale scene and the neutral target chip).

### Width: the file tree and the steps' rail

`tree::layout(card, window, saved, pref, has_rail)` decides what stands beside Review's diff: where the steps' rail would show and the Changes view's window (the card plus the sidebar and its 8 pt margin) is under 1440 pt (`tree::WIDE_WINDOW`), the file tree hides itself unless the person has chosen (`Pref::Auto`; the remembered choice `Ui.tree` of the space, Shown or Hidden, wins wherever there is room); `space t` shows it explicitly, and the rail then folds to its dropdown instead, so the two never squeeze the code under 720 pt (`tree::CODE_MIN`; `Rundr::change_layout`, `change_rail_shown`, `change_rail_folded`). At 1440 pt and wider with the default choice the tree shows and the rail with it where the code keeps 720 pt, else the rail is the dropdown. Tests: `tree::tests` (the rule and the 720 invariant) and `app/tests/change.rs` (`under_1440_pt_of_window_the_tree_starts_hidden…`).

### Keys: one grammar

`space` is the leader in every mode and never plays or pauses. A key bound in two places means the same in both (`change/grammar.rs` holds the decisions and the table the keys help is built from; `change/grammar_tests.rs` fails when one key has two meanings across modes, the movement keys and `h` `l` `left` `right` (steps in Walkthrough, a group's close and open in Review's rail) excepted, with the reason in the test). Places: **R** Review, **Rd** Read, **P** Play (the Walkthrough's layouts), **O** Overview.

| Key | Where | Meaning |
|---|---|---|
| `j` `k`, `ctrl-d` `ctrl-u` | R Rd P O | Move (cursor, page, code); half a page |
| `G`, `g g` | R Rd O | Bottom, top |
| `Enter` | R Rd P O | Open what has the cursor (hunk, file; Open in Review from a step; an Overview row) |
| `1` `2` `3` | R Rd P O | Walkthrough, Review, Overview |
| `q`, `Escape` | R Rd P O | Step back (`q` closes the tab last); Escape never closes the tab |
| `?` | R Rd P O | All the keys (`⌘/` or `Ctrl Shift /` too) |
| `/`, `n`, `N` | R | Search, next match, previous match (the Walkthrough has no search: `n` is unbound there) |
| `m`, `M` | R | Mark the hunk, the file, as viewed |
| `c`, `C`, `e`, `V`, `ctrl-p`, `w` | R (`c` also Rd) | Note on the line or selection (Rd: on the focused line), note on the hunk, edit the note, select lines, go to file, back to the step |
| `a` | R Rd | Ask the agent (the only ask key; `space a` is gone) |
| `p` | Rd P | Play or pause (Read: speak the step) |
| `h` `left`, `l` `right` | Rd P | Previous step, next step |
| `up` `down` | Rd P | Move |
| `r`, `<` `>` | Rd P | Replay the step; slower, faster |
| `shift-h/j/k/l`, `0` | P | Pan the diagram, recentre |
| `=` `-` `\` | P | Code panel taller, shorter, auto |
| `o` | O | Open the request in the browser |
| `] c` `[ c` | R Rd O | Next or previous hunk (block of a page, section of the Overview) |
| `] d` `[ d` | R O | Next or previous thread |
| `] [` `] l` `[ l` `] g` `[ g` `z …` | R | Files, looks, sources, folds, sideways |
| `d d` | R Rd | Delete the note under the cursor (Rd: on the focused line) |
| `space s` | R Rd P | Steps: the rail (Review), the dropdown where the rail is folded |
| `space c` | R Rd P O | Source picker |
| `space r` | R Rd P O | Open the notices (the sub-bar's chips) |
| `space n` `f` `g` `e` `t` `o` `w` `h` `l` `y` `v` `d` | R | Notes, files, repository search, summary, tree, tree keys, whitespace, tests, wrap, style, split view, discussion |
| `space u` | Rd P | Mute or speak the narration |
| `space m` | Rd | Map open or collapsed |
| `space p` | Rd P | Layout Read or Play |

**The Files pane is a fifth place, F** (`grammar::Place::Files`, not one of the Changes modes: it is not in `Place::ALL`, so the Changes tables are built over the four as before, and `grammar::files_rows` is its own table; `grammar_tests::the_files_pane_keeps_the_grammar_one_key_one_meaning_across_it_and_the_changes_modes` holds the union of both to one meaning per key). It honours, in the Changes view's own words: `j` `k` `ctrl-d` `ctrl-u` `Enter` (F: the tree's cursor, or the file's marked line, or open the file under the tree's cursor), `G` `g g`, `/` `n` `N` (the file's find; in the tree `/` is the filter), `]` `[` (the next and previous tab), `V` (select lines; `j` `k` stretch it), `a` (ask the agent about the selection), `space f` and `ctrl-p` (jump to any file of the folder), `space t` `o` `l` (tree, tree keys, wrap), `z R` `z M` (open and close every folder), `q` and `Escape`, `?`. `h` and `l` are the tree's close and open (the table's two-meaning keys, with the Walkthrough's steps and Review's rail). It does not honour marks, notes, hunks, threads, the Diff options, the source picker or the modes `1` `2` `3`: those keys are the window's again there. The pane's own actions are commands, in the palette and the shortcut editor, with no default key (`files.preview`, `files.reload`, `files.reopen` …).

Gone: `space` as play, `n` as next step, `d` as the Map, `v` as the layout, `s` as the steps, `m` as mute, `o` in the Walkthrough, `space a`, `p` as previous. The keys help groups the keys that mean the same in every mode under "Everywhere" and then lists "In Review", "In the Walkthrough" and "In the Overview" with only their own. The footer's hints are chosen by priority for what has the focus (Review: a file's row, a bar, a hunk, a saved note, a thread, a line, the search or a selection; after Open in Review `w back to step n` first; Read and Play: `p` where there is something to play, `h`/`l` for the steps that can be reached, `Enter`), at most four, the last always `? all keys`, none while a dialog, popover or panel is open and none for a key that does nothing here.

### Caveat marks

`change/caveat.rs`: one helper, `caveat::mark(k, key, what)`, draws every mark (a 14 pt `icons::CIRCLE_EXCLAMATION` in `warning.icon`, role `img`, label `Caveat: <what>`, the tooltip `what`), and one pure function per caveat gives its words, so every mark reads alike. A figure that is partial, or something left out, never stands without one:
`caveat-whitespace` (Review's lines figure: "N whitespace-only lines are not counted while whitespace changes are hidden"), `caveat-omitted` and `caveat-cut` (the walkthrough's sub-bar: "The model did not see N hunks: <files>"; `meta.omittedHunks` and `meta.cutHunks`, which `rundr_explain`'s generator records, resolved through the diff by `WalkthroughMeta::unseen_hunks`), `caveat-appended` (a rest group
the generator appended: `meta.appendedFiles`, on the rail's row and the closing card's group), `caveat-grep` (the repository search stopped at its cap), `caveat-buffer` (the file buffer holds the first 2 MB), `caveat-removed` (a commit's figure leaves out its removed lines: they count in All changes only), `caveat-checks` (the request's checks hit the page cap; GitHub's `gh` gives no marker, so 100 checks or more is taken as cut:
not verified against a real `gh`), `caveat-carried` (lines read in the previous range are in the figure, `Cover::carried`: in memory only, so a restart forgets it), `caveat-hidden-tests` (Review's figure while Hide test files is on: "N test files hidden, still counted"; `caveat::hidden_tests`) and `caveat-uncommitted` (the figure of the uncommitted changes: "Coverage of uncommitted changes does not carry into commits"; `caveat::uncommitted`). Scenes: `change-caveats`, `change-caveats-review`, `change-caveats-overview`.

**Three smaller things.** The Summary's Look closely rows are in the same cursor as its hunk list (`j` `k` `gg` `G` move over the look rows, then the hunks; `Enter` on a look row goes to the step in Review). A line of All changes that was seen through a commit's own view has the same 2 pt seen mark with the tooltip "Seen in commit <sha7>" (on the column A cell, which a pointer can find). The commit picker's and the Overview's tick is computed from the credit table in
the other direction too (`commits::tick_of`): a commit whose every countable added line is in a file that is viewed in All changes is ticked (`commits::origin_tallies`), and one that also removed lines shows the half mark (`tick-half`, `icons::MINUS`, "Removed lines count in All changes only"); its own view, with every file viewed, gives the whole tick.

**The player, since the Read layout.** Its strip is the 37 pt one above (so the numbers of the player section that mention the strip's 28 pt are 9 pt more: the code panel is 9 pt shorter at a given window height), the layout (`space p`), the Map (`space m`) and the steps (`space s`) are `space` keys in Walkthrough mode, and the up and down arrows scroll its code like `j` and `k`. Where the card is under 900 pt the player has no rail, and the dropdown is its "Step n of m".

### A walkthrough that outlives its range

`rundr_explain::lineage` (the work: `find_source`, `refit`, `carry`, `stale_note`), `change/stale.rs` (the banner and the stale excerpt's row), `Step::live_excerpts`/`is_outdated`, `steps::Check::Outdated` and `walk::Walk::next_live`. `change::load` calls `lineage::carry` before it opens the session, so a first load and a refresh meet the
same rule: nothing at `walkthrough.json` (a dangling link or a folder counts as something) and a walkthrough of kind `walkthrough` in a session of the same `repoKey` whose head is an ancestor of the new head, or whose `session.json` records the new change's branch (`ResolvedChange.branch`, written from now on, optional), the most
recently written wins; it is re-fitted to the new diff and published with the store's no-replace write. The original is never touched. Nothing here starts a run.

- **The notice** (`change-stale`, a chip in the sub-bar's right side in Review and Walkthrough mode, caveat style, "Walkthrough out of date" or "Instructions changed"; not in the Overview or a commit's view; "Notices are chips, not strips", below): its popover holds the caveat mark (`caveat-stale`, the tooltip says what it means), the sentence (`notice-change-stale`: "Written for abc1234 · 14 of 17 excerpts still match · 3 new files", then
  " · instructions changed since" where the instructions that apply are not the ones it was written with; with nothing stale, "Instructions changed since this walkthrough was written"), and the kit `Button` "Regenerate walkthrough" (`change-rewrite`, `Neutral`, `Small`, `leaves_keys`, not a Tab stop, gone while a run goes on), which is `change.generate`: with a file there the "Regenerate walkthrough?" dialog asks, only its Danger button sets `force`.
- **A stale excerpt** (`stack::stale_part`): its header is the ordinary one with the word "outdated" where the signature goes, and is not a button (key `read-head-<i>` in Read, `walk-code-head…` in Play); under it one row (`stale-<i>`: the grid's columns A and B empty, `stale-words` "This excerpt no longer matches the change" in `ui`/`text_muted` in column C, and at the right a `GhostMuted` `Small` button `stale-toggle-<i>`, "Show old text" or "Hide old text", `leaves_keys`, `.expanded` while open; `Rundr::change_stale_toggle`, state `ChangeView.stale_open`). Open, the old text follows on the
  grid at 55 % opacity (`view::DIMMED`) with no numbers, no seen mark, no press and no letters; its notes are not drawn. It is no stop for the Read cursor's lines (`stack::line_count` is 0), `excerpt_place` is `None` for it (so Open in Review says "… no longer matches this change", `]l` and `w` never land on it) and it is marked by nothing (`mark_excerpt`).
- **An outdated step** (every excerpt stale): in the rail the title is struck through (`El::strike`) in `text_faint` and the caption line says "<file> · outdated", the box is the dash in `border_weak` (`step_mark`, tooltip "Outdated: no excerpt of this step is in this change"); in the steps' dropdown the bullet is `border_weak` with the number in `text_faint`, the title struck and the word "outdated" (`outdated`) after it, and "x of y read" counts the steps that are not
  outdated; in the strip "Step n of m" the title is struck with "outdated" beside it, and the scrubber's tooltip says so. Next, previous, auto-play and the footer's "Next: …" skip it (`Walk::next_live`, `previous_live`, `read::next_of`); a press in the rail or the scrubber shows it. The player opens on the first step that is not outdated. `steps::check` is `Outdated` before anything else, `coverage::step_covered` uses live excerpts only, so such a step is never covered; `look_entries` leaves it out.
- **The summary and the export** say it: the Summary's head has `summary-stale` and `notes.md` has `- Walkthrough written for abc1234; 3 excerpts outdated` under the notes' count (`lineage::stale_note`, `notes_to_markdown_with_walkthrough`).
- **`rundr explain generate`** for a range whose only walkthrough is a carried, stale one: exit 3 without `--force` ("The walkthrough at … is a stale one carried over from an earlier range (written for abc1234) … Pass --force to rewrite it."), the ordinary rules with it (`GenError::Existing { carried_from }`).

Scene `change-stale-walk` (Read, 1600x1000, a golden drawn on a Mac): `fixture::walkthrough_stale`, whose second step and fourth step's second excerpt are stale and whose `legacy.rs` is in "New since the walkthrough". `app/src/change/entry_tests.rs` (the tests after `after_a_push`: a real worktree, the fake model, a commit that edits one excerpt's lines, a refresh) and `crates/rundr-explain/tests/{lineage,cli_carried}.rs` prove it.

### Making a walkthrough from the window, and the ways into the Changes view

`change/generate.rs` (the work), `change/genview.rs` (what it looks like), `change/refresh.rs` ("Newer commits available").

- **Generating.** `change.generate` (the palette's "Generate walkthrough", and the buttons) runs `rundr_explain::generator::generate`, the library and not a subprocess, on a worker
  thread for the view's pinned change. Its rules are the library's (a subscription login, the stripped environment, the checks, one retry, an atomic write, nothing on failure; for omp also the verified tools-off, below); the
  app passes no key and skips no step. No key in the `change` section and no sequence starts it, and a `keys.json` that binds it there is reported as a problem and ignored
  (`app/src/change/entry_tests.rs` walks every binding and every sequence and then presses them all, in both modes, with a walkthrough present: no run, no dialog, the file unchanged).
  Which CLI runs, and with which provider and model, is the Settings page's "Walkthrough model" section (above): it writes `explain_cli` (Auto, omp or Claude), `explain_model` and `explain_env`, which `options` in `generate.rs` copies into `GenOpts.cli`, `.model` and `.explain_env`. Auto tries, in order, omp with your own default model when that model's provider is usable (it has an OAuth login, or it is a custom provider your own omp configuration defines: `omp::access_of`), omp with the first provider that has an OAuth login (its first model, with a note; a custom provider that is not the default is never picked by Auto, only by a choice), then claude; each goes through its whole preflight (flags, the tools-off probe), and what the skipped ones said is kept for the one error that is shown if nothing works. A model with a `/` is omp's and one without is claude's; with an empty model and an explicit omp, omp runs the user's own default (`omp config get modelRoles --json`, the `default` role, `provider/name[:level]`, the level passed as `--thinking`) and claude its own; an explicit CLI with a model of the other kind is an error, and in Auto the CLI that cannot use the setting runs with its own default and the run says so. Where `claude` and `omp` are looked up is the process's `PATH`; the one seam is `RUNDR_TEST_CLAUDE_DIR` (read when the window is made, into `Rundr.generate_env`): a folder that is the generator's whole
  `PATH` and `HOME` (omp's login is then that folder's `.omp/agent`) and, where it holds a `tmp` folder, `TMPDIR` (the generator's scratch folders `explain-mr-*`, mode 0700, are made there and every one is removed when its run ends in any way, the process leaving mid-run included: the tests look in it), for tests and scenes with a fake `claude` or `omp`. It, `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS` and `RUNDR_EXPLAIN_WPM` are honoured only for a scene (`--scene`) or in the crate's own tests
  (`scenes::seam`); a normal launch ignores them. Nothing in the app sets them. `keys.json` cannot bind `change.generate` (or any command whose shorthand argument is `confirmed`) in any section: such a key is a problem and ignored.
  The child's environment has no `MISE_` names: the generator's allowlist is `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `TERM`, `TMPDIR`, `CLAUDE_CONFIG_DIR`, the proxy and CA variables, `LC_*` and `XDG_*`, minus anything that looks like a credential. A run whose model is a **custom provider's** (below) differs from that in exactly these ways, for omp only: `HOME` is the user's own and `XDG_*` are still not passed; `AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG` and `SSH_AUTH_SOCK` are passed when the parent has them, and so is every name in `explain_env`, even one the denylist would drop (the user named it; `HOME`, `PI_*` and `OMP_*` cannot be named); `PI_CONFIG_DIR` and `PI_NATIVES_DIR` are set by the generator (`env::omp_custom_env`).
- **Buttons.** The Walkthrough mode's no-walkthrough and summary cards carry "Generate walkthrough" (`ButtonVariant::Contrast`, the screen's one accent); once a walkthrough exists the header
  has a `GhostMuted` `IconButton` (the refresh glyph) with the tooltip "Regenerate walkthrough" (and the key of the command where one is bound: none is). Both are keyed `change-generate`.
  None of the walkthrough's own buttons takes the keyboard (`view::leaves_keys`): "Generate walkthrough", "Try again", "Choose model…", the step arrows, the player's play and pause, speed, mute, the code panel's head ("Open in Review") and Recentre
  are not Tab stops and a press leaves focus where it was, so the next `Space` is the player's play and pause (a focused button would press itself again: `next` moved two steps) and `l`, `j` and the rest are the view's.
  They stay controls for assistive technology, as the step rail's rows do: each keeps its role (`button`), its label and its press action (`Click`: the element is in the tree, labelled, enabled and pressable), and
  only the focus action and the Tab stop are gone. A screen reader user reaches them with the reader's own cursor and presses them from there; from the keyboard every one of them has its key (`space`, `h`, `l`, `<` `>`, `m`,
  `Enter` or `o`, `0`) or a palette command ("Generate walkthrough" for the first two; Settings, "Walkthrough model", for "Choose model…"). The regenerate dialog's own buttons ("Cancel", "Regenerate") and the
  note composer's are ordinary focusable buttons and Tab visits them (`the_replace_dialog_s_own_buttons_stay_focusable_and_tab_reaches_them`, must-pass 7).
- **A file is there.** The button first opens the kit's `Dialog` (`Overlay::Confirm`, the same as Close space): "Regenerate walkthrough?", a line saying the current one is replaced only if the new one
  passes its checks, "Cancel" and a `ButtonVariant::Danger` "Regenerate". The dialog opens focused on Cancel (`El::autofocus`, for every confirmation: not on the close button,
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
- **The ways in.** `change.open` from the palette ("Open changes") and its key (`ctrl-shift-d`; `cmd-shift-r`, ⌘⇧R, on macOS, where `cmd-shift-d` splits the pane down) act on the selected space; "Open changes" in the space's right-click menu and the sidebar chip act on the row's
  own space, which becomes the selected one; the titlebar's "Open changes" button (see the titlebar row; drawn only while the selected space's view is closed) opens the view's tab, selected, and is not drawn again while the tab is in the strip, which (or `cmd-1`…`cmd-9`) is the way back and forth between the view and the real tabs. All of them end in the Changes tab selected for that space. A linked worktree with commits its target lacks and no session yet has the quiet progress mark in the Spaces list (see there) so the way in is there before any coverage exists.
- **Newer commits.** The view pins the range it loaded. When the `folders` watcher looks at the repository again (`folder_answered`), each ready view of a space in that folder resolves the worktree's range again on a worker
  (`refresh::newer_of`); if HEAD or the merge-base differs, a "Newer commits" chip (`change-newer`, caveat style, in the sub-bar) appears; its popover says "The branch has N commits now" and has a `Neutral` "Refresh" button. (A notice of its own and not a
  part of the header: the 44 pt header already holds the label, the figures, the file jump and the mode switch at the narrowest window.) Refresh (`change.refresh`, never run by itself) loads the new range's session on a worker. The view is not
  blocked while it loads: what is read, marked or noted meanwhile goes to the old range's coverage and notes, and when the new range lands they are added to the new session's as they are then (coverage for every hunk whose id is
  still in the diff, lines seen and marks added to what is there, and every note, by id) and written at once. An open composer is put back under its hunk with the text typed so far; where the hunk is gone the text is saved as a note, listed
  as "unanchored" like any note whose hunk is gone, in the notes list (after the placed ones) and in the export's "Unanchored" section, and a toast says so. The old range's files are left where they are. A range with no walkthrough of its own gets the lineage's latest one, re-fitted (below, "A walkthrough that outlives its range"), when it loads or refreshes.
- **Two views of one session, and saving.** Several spaces can stand on one worktree, so a session can have several views. They share one coverage and one set of notes per session folder (`change/shared.rs`: the first view makes them, the
  next gets the same ones), so a note or a hunk read in one is in the other at once and neither's write deletes the other's. A write that fails (a full disk, a read-only folder) leaves the change unsaved: the 150 ms debounce tries again,
  and so does the next forced write (the view closing, the space closing, quitting); one toast ("Could not save coverage" or "…notes") is made for a run of failures, not one per try.
- **A walkthrough file that cannot be used.** "Is there a file" means the same to the generator and to the store's read: anything at the path, a link to nothing, a folder or a file without permission included
  (`store::present`, and `read_json` errors on what it cannot read instead of calling it nothing). When the library refuses with `GenError::Existing` the view reads the file; only one that was read goes back to the
  dialog, and one that cannot be read gets one toast naming its path and nothing starts. A walkthrough read from disk (`store::read_walkthrough`, which `rundr explain import`'s files go through when the view opens) is held to the diff:
  a step whose hunk is not in it, whose file is not the hunk's or whose lines are not inside the hunk is dropped, and with no step left the file is read as a summary whose reasons say why; what expands a step's line range
  (`steps::span`) clamps it to the hunk anyway.

Scenes: `change-generating` (no walkthrough, a run that has read the diff and is asking claude, no worker behind it: Cancel ends it), `change-replace-confirm` (the player over a walkthrough with the dialog open), `change-stale` (the notice),
`change-chips` (the sidebar's two chip states, the view closed) and `change-git` (the Changes view of the real worktree named by `RUNDR_CHANGE_REPO`, read by the real loader: the one scene that needs git, for generating over a real diff with a
fake `claude`). Elements a script finds: `change-generate` (both buttons), `change-generate-cancel`, `generate-phase-<n>` (labelled `…, done|now|next`), `generate-notice`, `change-newer-text`, `change-newer-count`, `change-refresh`,
`confirm-ok`, `confirm-cancel`, `change-chip-<space>`. `.desk/proof/m6/commands.sh` rebuilds the pictures of this milestone.

Scenes for the model that makes walkthroughs: `change-plan` (the no-walkthrough card with its plan line, "Uses Auto: omp · anthropic/claude-sonnet-5-5") and `change-auth-failed` (the same card after a run that could not use its model CLI: Auto
tried omp, whose default model is on a provider with no OAuth login, then claude, signed in with an API key; the failure is fixed data, since a scene calls no CLI). Elements a script finds: `walk-plan` and `walk-plan-label`, `generate-failure-reason`
(the whole text, selectable), `change-try-again`, `change-choose-model`. `app/tests/change.rs` reads them through `--tree` (and `a_run_with_no_cli_…` makes a real run fail with an empty PATH, no CLI of this machine involved); no golden yet.
`.desk/proof/modelpick/commands.sh` rebuilds the pictures.

### Walkthrough instructions

The person's own words for how their walkthroughs are written: emphasis and ordering ("start with the behaviour changes", "put the tests in the rest"), never the layout or which files are covered. `change/instructions.rs`
is the app's side; `rundr_explain::instructions` is the library's (what they are, how they are sanitised and kept, which applies).

- **Where they are written.** Globally in the Settings page ("Walkthrough instructions", `explain_instructions` in `settings.json`, at most 2000 characters, sanitised on load and on every change, with its counter); per
  repository in the dialog (the surface table). The dialog opens from the space menu's "Walkthrough instructions for this repository…" (only for a space on this computer whose repository is known: the item is not there for another
  machine's space or one outside a repository), from the Overview's quiet `GhostMuted` `Small` "Walkthrough instructions…" button (`overview-instructions`, a tooltip, `leaves_keys`) and from the palette's `change.instructions`. No key is
  bound to it and nothing in it makes a walkthrough.
- **Where they are kept.** The repository's own text is rundr's own state, `$RUNDR_HOME/explain/instructions/<repoKey>.md` (`<repoKey>` is the library's `repo_key`: the repository's name and a hash of its common git directory, the same for
  every worktree of it). Nothing reads instructions from a file inside the reviewed repository: the reviewed content is untrusted, and the only other file a run may be given is one the person names on the command line, which must not be in the repository.
- **Which applies.** The repository's own text where it has any, else the global text, else none (`instructions::applying`). The dialog says which ("Applies to this repository: its own instructions", "…: the global instructions (Settings)",
  "…: none") and, where the global text applies, shows it. A run reads it from disk as it starts (`generate::options`), puts it in the prompt before the fixed rules (which win) and records its scope and SHA-256 in the
  walkthrough's `meta.instructions`, never the text.
- **What the Walkthrough shows.** A quiet mark, not a caveat: `instructions-mark` in the sub-bar's figures in Walkthrough mode while `meta.instructions` is there (`instructions::mark`: a 14 pt `ic::SLIDERS` in `icon_muted`, role
  `img`, label "Custom instructions: repository" (or global, file), tooltip "Written with your repository instructions"). `instructions::changed(view, rundr)` says whether what applies now is not what the walkthrough was written with
  (the hash differs, or one side has none), from what the app keeps in `Rundr.instructions` (read where it can have changed: a view loads, the dialog saves or clears, `settings.json` reloads, a run starts; never in a frame).
- **Scene and proofs.** `change-instructions` (the player over the fixture walkthrough written with the repository's instructions; the dialog is closed and a script opens it); `app/tests/instructions.rs` drives it through the binary,
  `app/src/change/instructions_tests.rs` and `settings_instructions.rs` the rest. Pictures: `.desk/proof/n-g/instructions-{dialog,mark}-{dark,light}.png`.

### Requests, found by rundr

The line under a space (`!565 in review`, the dot: see the Spaces list row) comes from two sources, merged by `spaces::requests`: the native watcher's result for the space
(`requests::Watcher.found`, by space id) wins; for a space it has nothing for (another machine's, or the watcher off) the labels of a still-running `herdr-mr-watch` terminal are read as
before (`mr-watch.space`, `mr-watch.summary`, `mr-watch.status`), so nothing regresses for whoever still runs it. The row keeps its shape (a 40 pt row, the dot under the icon, the summary in `small`); its tooltip gains
`<summary> · <title>` for a native result. The dot's 16 pt slot (`request-<space>`, the dot itself `request-dot-<space>`) is a pressable `role("button")` with the tooltip "Open request in browser" when the result's address
may be opened, and the space's right-click menu has the same item; both run `request.open`. Only an address that is `https://` on the origin's own host (port and case aside, no user part) is opened,
with the opener a link in a terminal uses (`rundr_term::links::open`); anything else is a refusal ("is not an https address on <host>, so it is not opened"), and a label-sourced request has no address, so
no press target.

What looks and when (`requests.rs`, all of it a pure `Watcher` over a clock; `Rundr::poll_requests` runs it every 500 ms with the settings poll and starts each poll on a thread, as `probe_chips` does): a space on this computer with a branch and a
repository (`FolderInfo.head`, the commit from `git status`'s `# branch.oid`, is part of the question so a commit, checkout or pull is asked about at once) is polled when it first appears, when its branch or HEAD changes, every 90 s while its
request is open and every 5 minutes while it has none. A request not yet found is looked for with the branch's list (`forge::locate`: the checkout's project, and the `upstream` remote's for a fork's checkout); one that is found is asked about by number, **fingerprint first** (`Ask`: where it is and the last fingerprint; `forge::watch::step`), the full read only when the fingerprint moved, a refresh asked for it, or 30 minutes passed (`FULL_EVERY`). At most two polls at once; a poll is skipped while the space's previous one runs; a failure waits twice the space's interval, doubling, up to 15 minutes; a rate limit pauses that forge's host for 30 s, doubling to 15 minutes, and is no failure (an answer that comes while a host is paused does not end the pause); 8 failed reads in a row (the network being down and a timeout do not count) stop watching that request until `requests.refresh`, and the Overview says so; a missing CLI stops that forge and a login `glab` has no account for stops that host until the app restarts or `requests.refresh` (palette "Refresh requests"), with one quiet toast per forge or host per run; nothing runs once the window has been inactive for more than 10 minutes. The Settings page's
**Watch requests** (a kit `Switch` in a row of the window's own `toggle` shape, key `watch-requests`, `settings.json`'s `watch_requests`, default on) turns the whole watcher off: what was found goes, and a scene (`--scene`) never calls a forge whatever the setting says. The Overview says the watcher's own trouble (a rate limit, a login, the 8 failed reads) in a quiet line under the state (`overview-problem`).

**Narration** (macOS only; `settings_voice.rs`): a `toggle` row, key `speak-narration` (`settings.json`'s `speak_narration`, default on), and a row `narration-voice` with a kit `Combobox` (key `narration-voice-chooser`, 240 pt, searchable) of "System default" and every voice the Mac has installed (the voice's name, its language as the detail; read again each time the window opens), narration's language first; a saved voice that is not installed is listed disabled as "(not installed)" and kept.
**Reads only, except one.** Everything the watcher and the Overview ask of a forge is a read. The single write is "Sending a review (the one write to a forge)" (below), in its own module with its own allowlist test; `tests/forge.rs` and `tests/forge_glab.rs` still prove that every other call is a read.

The calls are read-only `gh pr list` / `glab mr list` (and `glab mr view`, `glab api … --method GET`) through `rundr_explain::forge`; `forge.rs` keeps the exact argument vectors in one place and says which were checked and where rundr differs from t3code. A `glab` call names its project and host (`-R <repo>` for `mr`, the URL-encoded project path and `--hostname` for `api`, `GITLAB_HOST` in the environment), never `:fullpath`, and the output is `--output json` with `--per-page`/`--page`; a list over 8 MB is asked again with half the page. The Overview's details (`forge::request_details`, `forge/details.rs`) add `gh pr view <n> -R <repo> --json …` (verified against gh 2.104.0 and a real merged pull request), `glab mr view --output json -R <repo> -- <iid>` and, for GitLab's approvals, reviewers' states and the head pipeline's stages and jobs, one `glab api --hostname <host> --method POST --input - --header "Content-Type: application/json" graphql` of a **query** (the only POST there is; `tests/forge.rs` and `tests/forge_glab.rs` read every body sent and fail on anything that is not a `query` document), with `glab api --method GET …/merge_requests/<iid>/approvals` and `…/pipelines/<id>/jobs?per_page=100` where it is refused (asked again with 25 when the answer was too large to hold). The watcher's reads (`forge/watch.rs`) are the fingerprint and the full read, GraphQL first (the full query, then one without `discussions`, then REST; what a host answered is remembered per host for an hour, `glab::reads_for`). Shapes taken from t3code's `glab` integration (MIT, T3 Tools Inc.; GitLab fields not seen in a real answer are marked unverified in `forge.rs`, and none of it ran against a real GitLab here). The children inherit the environment, and with it glab's own login variables, `GITLAB_TOKEN`, `GITLAB_ACCESS_TOKEN` and `OAUTH_TOKEN`: a deliberate exception to the generator's rule that nothing credential-like reaches a child, for glab's default host only (`GITLAB_HOST`, else gitlab.com); a host that is not the default runs with the three blank, so a token for one GitLab is never offered to another. Failures are told apart by the CLI's own words (`glab::failure_of`, t3code's lists): `NotLoggedIn(forge, host)` (`glab auth login`, `invalid_grant`, `has not been authenticated`, `Unauthorized`; `gh` exiting 4), `RateLimited` (`API rate limit exceeded`, `Too Many Requests`, HTTP 429), `Offline` (Go's network errors), `NotFound` (a bare 404, `Could not resolve to a PullRequest`), `MissingCli`, `Timeout`. A remote on a host not named GitHub or GitLab is a GitLab when `glab auth status --hostname <host>` has an account for it (or it is `GITLAB_HOST`; asked once, a no again after five minutes). URLs in the answer reach the app only through `forge::safe_url` (the origin's host) or `forge::https_host` (any https host, kept apart as `Check::external_url`); the description is capped at 200 KB; nothing in it is fetched.

An event of a watched request (`forge::events`: a check fails, the checks pass, the checks that were running finish after a failure, someone else comments or reviews, the branch starts to conflict, the request is merged or closed) is a toast (`error` look for bad news: failed checks, conflicts, changes requested, closed) titled `<space>: <reference> <words>` (`!565 checks failed`, `!565 review from alice`) whose body is the request's title, or for failed checks the failing ones (`check failed: "test" (stage test)`), and a system
notification when Notifications is on (`RUNDR_NO_NOTIFY` silences it, as for agents); one per event, never on a space's first look after the app starts, never twice for the same state (the memory is `forge::events::Seen`; a push makes a failure, a pass or a conflict that is still there news for the new commit), and for a person's own comments and reviews never (the account's login is asked once per host: `glab auth status`, else `glab api user`, or `gh api user`; until it is known nothing about people is told, and what waited is told when it is). Merged or closed ends the watch of that request until it is reopened (told apart, silently) or the branch gets another.

**The latest event's words** stand in for the request's state for `requests::EVENT_SHOWN` (ten minutes) and then the state is back: the sidebar's second line (`!565 review from alice`, in the blocked colour for bad news, `done` for settled good news such as the checks passing, an approval or a merge, the state's own colour for the rest), and the Overview's state word (`state`, with the same colours and its tooltip). A merged or closed request keeps its line for those ten minutes and then it goes. Scene `requests-events` (the sidebar of `requests-native` with `checks failed` on the GitLab request and `review from alice` on the GitHub one) and `change-overview-tell`; `.desk/proof/t3-d/commands.sh` draws both in both themes.

**Tell the agent** is an automation now (`docs/automations.md`, `crates/rundr-automations`, driven by `automations.rs`); `requests/tell.rs` keeps what the other flows use: the text rules (`clean`, `MESSAGE_MAX`), the `Teller` that remembers when the person typed in a terminal, and `Rundr::type_into`. The old per-space choice is `Ui.tell` in `ui.json`, read once to make the automation (`Engine::migrate_tell`) and never written again. There is no switch, menu item or command (`request.tell`, `request.tell_enter`) left in the window: the Overview's "⋯" menu is "Walkthrough instructions…" alone, and the space's right-click menu has "Open request in browser" for a space with a native request. The automation types, through `Rundr::type_into` (the terminal's own input, which does not count as the person typing), the one line `[rundr] !565: check failed: "test" (stage test). See Overview.` into the terminal of the space's selected tab that is its focused pane when that runs an agent, else the only agent that tab has, and only where the app has that terminal attached, so a space that is not in front waits for it ("waiting for <space> to be in front"). Plain text only (`clean` takes out ANSI/OSC/DCS escapes, every control character and line break, zero-width and bidirectional marks, and cuts names at 40 characters and the line at 300); the only control byte ever typed is the `\r` of Enter, and only with the automation's mode `enter`. The rules are the delivery machine's (`deliver.rs`, a clock passed in): at most one message a minute for a workspace; none while the person typed in that terminal in the last ten seconds (`Rundr::person_typed`, from the terminal's input and `send:` keys); messages that wait join; one that cannot be delivered for ten minutes pauses the automation with the reason and keeps the event. `docs/requests.md` says the rest.

The Changes view shows the request too (`change/request.rs`): its number (`!565`, `#12`) as a quiet link, 20 pt high in `small_medium` and `text_muted` with the kit hover fill, keyed `change-request`, right of the change's label (a plain label
where the address may not be opened); and, when the request's target branch is not the branch the view compared with (`ResolvedChange.against`, `origin/main` and `main` being the same), a neutral chip in the sub-bar's right side in Review
(`change-target`, "merges into <branch>", its popover the sentence "This request merges into <branch>; this view compares with origin/main"; "Notices are chips, not strips", below). The view still compares with what `for_space` says.
The request's number in the header now has the request's checks with it (`request::link`): its tooltip is the sidebar's line and the title and, on a second line, the figures of the checks ("12 passing · 1 failing · 2 running", read from the Overview's details; the watcher's own word, "Checks failing", before they are read); and with failing checks a second quiet control follows it, a `·` in `text_faint` and a 20 pt pressable in `small_medium`/`danger.fg` (key `change-request-failing`, role `button`, label "1 check failing: show the checks", "checks failing" before the checks were read, tooltip "Show the failing checks"; `view::leaves_keys`) that runs `change.overview` with `section` `checks`. Both sit in a row keyed `change-request-group`; with no failing check the link stands alone as before.

Scenes: `requests-native` (the sidebar of `sidebar-local` with two native results, `refunds-as-a-joined-table` on GitLab with failing checks and `Shop App` on GitHub approved, and `holiday-banner`'s line from the labels of a fake `herdr-mr-watch`
terminal) and `change-request` (`change-review` whose worktree has a request aimed at `develop`), both goldens at 1280x800. `.desk/proof/requests/commands.sh` rebuilds the pictures.

### The Automations page

`app/src/autopage/` (the page), `app/src/settings_page/automations.rs` (its Settings section), `app/src/scenes/automations.rs` (every state below as a scene), `app/src/stories/automations.rs` (the components alone) and
`app/tests/automations.rs` (every scene, in both themes and at 1280x800, 1000x700 and 760x1000). The page is a page of the main window like Settings (`page_front()`; one of the two is open, the sidebar stays whole), in
OpenCode's anatomy (`packages/app/src/automations/`, strings from `automations.*` of its `en.json`, MIT, `THIRD_PARTY_NOTICES.md`):

- **Header** (48 pt): back arrow (tooltip "Back to app (Escape)"), the title 15/560, in a workspace's view its name and a `SegmentedControl` Automations | History and "All workspaces", the search field (200 pt; a second line
  under the header when narrow), and **New automation** (`Contrast`, `automations-new`; hidden while the editor is open).
- **List** (360 pt, 300 under 1100 pt of window; the whole width when narrow): groups Global, then each workspace (12/500 headings with a count; "Completed" folds behind a disclosure), rows of 3 lines: the 8 pt status dot
  (`success` active; `faint` paused by you; `warning` waiting for review; `danger` paused by itself; a ring for done and expired and off), the name 13/530, "trigger · scope", "where · mode", "fired 4m ago" with the
  odometer (`auto-last-<id>`) and, for a timer, "next in 23h". Hover shows a quick Pause/Resume and a `⋯` (24 pt, tooltip "More"); the menu is the drawn `opencode-ui` popup (rule 9). In a workspace's view a global
  automation has a `Switch` and "Customise for this workspace" / "Reset to global".
- **Inspector** (at most 728 pt): the name, "status · trigger · scope" and Pause/Resume, Edit, `⋯`; a banner for what waits (`warning`), what paused itself (`danger`, with Resume and Show last output) or cannot work
  here; When (words, zone, next run, "Live: it is listening"), Action (words, where it goes and how, the text in a code surface with a copy button that turns into a check, folded after 12 lines), Last output, Workspaces,
  History (a line each: when, what, the exact text typed behind a chevron), and the quiet footer (Last run, Runs in, Created by). Narrow: the list alone, a row opens the inspector with a back row.
- **Editor** (replaces the inspector's place; 720 pt column, Settings' rows and cards): General, When, What it does, Where it goes, Limits, **Test**, and a footer ("Not saved yet" / what to fix, Cancel, **Save automation**,
  disabled until the form is valid). A problem is in `danger` under its own field. The mode is a `SegmentedControl` of "Type it and wait for me" and "Type it and press Enter"; the second says in one line that the agent then acts
  without you and is never preselected (the form shows an error under it until the person presses it themselves). The script is a `TextArea` in the mono face, coloured by `rune_kit::syntax`, with the engine's own check
  live under it ("line 3, column 80"). A customising form shows only the instruction or script, where it goes and the mode.
- **Test panel** (a card at the editor's end): a sample (a `Menu`) and **Test**; the result is "The instruction", "The event as data, labelled untrusted" (a `warning` rule on its left, the label as its first line),
  "The exact line that would be typed", "Where it would go", the state it would keep, and always "Nothing was sent."
- **Dialogs** (`DialogSize::Normal`, Run now `Large`; Cancel first and focused, one filled button that names what it does): Delete automation, Discard changes?, Run now (a search field in the list look (`filter_field`),
  then the sample events in a list of its own that scrolls, a group per server, then the workspace, and that it is a real run), Resume
  "<name>"? for one that presses Enter ("Resume and let it press Enter"), Forget this workspace's automations, and a run's whole last output (`Large`).
- **A message that waits** (a list row's last line, `warning` ink, 12 pt): "Waiting to type into <workspace>: <reason>", then (muted, `auto-waiting-hint`) the one sentence of what to do where an agent never
  reports, and (muted, `auto-waiting-itself`) "It types by itself once the terminal is back at an empty input line." where a question, a block, text on the line or a scrolled-back screen is in the way; then small buttons by what could help:
  **Deliver now** (`auto-deliver-<id>`, brings the workspace to the front) only where trying again right now could work (the agent is busy, the screen is changing, a minute or a failed typing is over),
  **Show terminal** (`auto-show-<id>`, focuses that terminal) where a question, a block, an unknown screen or text on the line is in the way, always **Skip this event** (`auto-skip-<id>`) and **Why isn't it
  typing?** (`auto-why-<id>`, opens the panel `why-terminal`); a row whose source this machine cannot read says "Not available on <machine>: <reason>" in `muted` (`auto-unavailable`). A replayed run's history line carries a `replayed`
  chip (18 pt, 1 pt `border`, `muted` text) after its event words.
- **Marks:** a 14 pt clock (`warning`) at the end of a workspace's row and of an agent's row, the tooltip saying which automation and when; the pane's header (shown even for a tab of one pane while a message waits) says
  "Automation typed a message · press Enter to send or clear it" in `warning`.
- **Keys:** Tab reaches every row, button, field and checkbox; Escape clears the search, then leaves the editor (a changed form asks first), then the page; a dialog's Escape closes it and focus returns to the row or
  button that opened it (`mode::Effect::Focus`). Light and dark use only `Pal` and kit tokens.

Scenes (the proof folder's `render.sh` draws them): `automations-empty`, `-defaults`, `automations` (mixed), `-paused`, `-paused-all`, `-outside`, `-history`, `-workspace`, `-workspace-history`, the editor in each family
(`-editor-event`, `-idle`, `-behind`, `-at`, `-every`, `-cron`), `-editor-conditions`, `-editor-script`, `-editor-enter`, `-editor-test`, `-editor-test-script`, the dialogs (`-delete`, `-run`, `-resume-enter`, `-forget`,
`-discard`), `-mark`, `-toast`, `-waiting`, `-unavailable`, `-blocked`, `-unknown`, `-draft`, `-confirmed`, `-unconfirmed`, `-fresh-tab`, `-replayed` and `settings-automations`. Stories: `automation-row`, `automation-status-dots`, `trigger-builder`, `test-panel`.
The five scenes after `-unavailable` are what an automation does **not** do: `-blocked` (the agent asks for permission: the row says so and nothing was typed), `-unknown` (an agent that never reports a status),
`-draft` (text already on the input line is left alone), `-confirmed` (the text was seen on the input line, then Enter was pressed: "Typed and sent") and `-unconfirmed` (the screen never showed it: "Typed, not
sent: could not confirm…"). The agent behind them is `scenes/agent.rs`, a fixed stand-in for Claude Code's screen that shows what is typed on its input line; no scene types into a prompt that shows a question
(`-mark` and `-toast` type only into an agent that is at its empty input line, and the mark of an earlier message is gone once it was sent). `-busy` is an agent that is working: the message waits and the row offers
"Deliver now". `-why` is the same row with the panel of what rundr sees open (`why-terminal`). **A send of your own** (ask the agent, send notes, rewind) is typed only where an automation would type; where it
would not, nothing is typed and the dialog `send-refused` says what rundr sees (scenes `send-refused-asking`, `-blocked`, `-draft`, `-unknown`, `-shell`; each with "Copy instead", and "Type anyway" only for
`-unknown` and `-shell`).


### Ask the agent about a selection

`change/ask.rs` (the view's side), `change/askview.rs` (what it draws) and `requests/ask.rs` (the rules; also what a step's question in the Read layout does, one path for both: `Rundr::ask_the_agent`). **Opening it:** `a` in Review
(`Act::Ask`, listed in the keys help as "a" (`space a` is gone); the keymap's `a` and the palette's "Ask the agent about this selection", both `change.ask`, are the same act, and `a` is the key in the Read layout too), or the composer's
small `IconButton` (`compose-ask`, `ic::TERMINAL`, `ControlSize::Small`, `GhostMuted`, in the composer's button row after Cancel while it is open on lines; tooltip "Ask the agent about this selection" with the keycap `a`, `view::leaves_keys`).
It asks about the selection, the cursor's line with none, and in the Read layout the line of the excerpt that has the cursor; with the cursor on anything else (a file's or hunk's header, a bar, a note) a toast says so and nothing opens, and over a panel or the
file buffer a toast says to close it first. **The prompt** is one row under the diff (after the search's place, before the footer; before the player's footer in the Read layout) on `layer_01`, 10 pt by 6: a kit `TextInput` (`change-ask-input`) with the
leading terminal icon and the words "Ask the agent about src/review/parse.rs:10-11" as its placeholder and label; `Enter` sends, `Escape` cancels (the input's `on_key`), an empty question is allowed. While it is open it has the keyboard
(`ChangeView::keys_free` is false, as for the search); after sending, cancelling or `q`/`Escape` from the view the keyboard is the view's again (`tx.blur()`; where the composer is open the composer's field takes it back), so `j` moves at once.
**What is sent** is `[rundr] <path>:<start>-<end> (<new|old> side, <all changes|commit 1a2b3c4|uncommitted>): <question>` (`requests::ask::About::message`; one line is `<path>:<n>`): the side is old for a removed line or a range that starts on one, with that side's
numbers; the source is the view's (`Source`); the text is cleaned by `requests::tell::clean` (escape sequences, control characters, line breaks, invisible marks out; the path at 100 characters, the question at 160, the whole at 300) and with no question ends in `: `.
No code is pasted. **Where it goes:** the terminals of the space whose live record says `program.agent` (the programs table), most recently focused first (`requests::ask::pane_order`: the focused pane, the panes it left newest first, then the rest; the tab in front
first, then the others). One that the app has attached (the panes of the tab in front; the core's input needs an attachment): it. Several: **the list**, a kit `Dialog` `change-ask-agents` (420 pt, "Which agent?", `fit`, over a `scrim`; its rows `ask-agent-<n>`, 28 pt, a 16 pt
program icon, the program's name in `ui`/`text_base` and the tab's title in `small`/`text_muted`, the one the keys are on on `layer_02` with the 2 pt `border_focus` mark, hover fill; `j` `k` move, `Enter` or a press chooses, `Escape` or a press outside cancels; the keys go
to it as the notes list's do and nothing behind it takes one). None: the text is copied, "No agent in this space · question copied"; agents only in tabs that are not in front: "<agent> is in another tab · question copied". **What is typed:** `Rundr::type_into` with
the text, with no Enter (the old "Press Enter after it" is an automation's `mode` now). **What decides whether it is typed:** the delivery machine's own checks (`requests/send.rs` feeds `deliver::State` an `Offer` with `Dest::Explicit`): the agent's report, the screen's ordinary empty input line, two looks 400 ms apart. When they pass it is typed; when they do not **nothing is typed** and the dialog `send-refused` says what rundr sees (a terminal you typed in during the last ten seconds, `Teller::quiet`, still copies the text and says "You typed in the agent's terminal a moment ago. · question copied"); `Teller::sent` records what was typed, so the watcher's own lines wait their minute. **The toast** is "Typed into <program>" with a button "Show terminal" (the kit `Toast`'s `action`,
`ToastView.show`): a press runs `agent.focus` for that terminal, which selects its tab (and its space, if it is another) and puts the Changes view behind it. Nothing is sent to any model and no key starts a generation. Scene `change-ask` (1280x800, a golden drawn on a Mac): Review
with lines 10 and 11 of `parse.rs` selected and the prompt open with a question typed; the second tab runs Claude Code. `app/src/change/ask_tests.rs` (in process: the message, the sides and sources, the order and choice of agents, what is typed, the setting, the quiet rule, the toast and its
button, the list's keys and rows, the prompt's keyboard, the composer's button, the Read layout and its step questions) and `app/tests/ask.rs` (the real binary: the keys, the toast, its button).

### Sending a review (the one write to a forge)

`change/send.rs` (the rules, the state `Rundr.send`, the worker), `change/sendview.rs` (what it draws) and `rundr_explain::forge::post` (the library: the plan, the four calls, the failures; its allowlist test is `crates/rundr-explain/tests/forge_post.rs`). Until it existed rundr only read from forges; the statement "nothing is ever posted"
was true of every other part and is still true of them (threads are read-only, nothing replies, resolves, approves or merges). Kit tokens only; the kit's `Dialog`, `Button`, `Spinner`.

- **The switch.** A kit `Switch` in the Settings page's "Requests" section, a `toggle` row (key `allow-posting`, `settings.json`'s `allow_posting`, default **off**): "Allow sending reviews to GitLab", and under it in `small`/`text_muted`, wrapping: "With this on, "Send review" posts your
  notes as comments on the request under your account. Nothing is ever sent without the preview and its confirm button, and rundr never approves, merges, replies or resolves." (`toggle`'s words column is `min_w(0)` and shrinking, 16 pt from the switch, so a long description wraps.) With it off nothing about sending is drawn.
- **The button** (`send-review-button`, `sendview::button`, a `Neutral` kit `Button`, never the accent: the summary's accent is "Export notes"), in the footer of the Summary (before "Export notes") and in the footer of the notes list (before "Export notes", under a rule, the keys line at the left of the same row). Only with the setting on:
  "Send review…" when `Rundr::send_ready` is `Go`, "Refresh first" when the request's head is not the range's (`Refresh`: it reads the request again and loads the range again where the repository has moved on), and the same "Send review…" **disabled** with its reason in the shared caveat mark beside it (`caveat-send`, `caveat::mark`: the tooltip is the words) otherwise: no open GitLab request, the request
  is being read or could not be, is merged or closed, GitHub, the view is a commit's or the uncommitted changes' ("Sending is from All changes"), no note left to send. The summary and the notes list ask for the request when they open (`change_send_wants`: reading only). **No key and no sequence is bound to it**, `keys.json` cannot bind `change.send`, and the palette's one entry, "Send review…", only opens the preview.
- **The preview** (kit `Dialog` `send-review`, 620 pt, title "Send 5 comments to !565?"): the request's title (`send-title`, `ui_medium`/`text_base`, wraps), "Merges into develop" (`send-target`) and "As weskor on gitlab.com" (`send-as`; "As your signed-in account on <host>" until the login is known) in `small`/`text_muted`; a scroll list (`send-items`, at most 420 pt) with one block per comment
  (`send-item-<n>`: a head row with the place in `small_medium` (`label`: `src/a.rs:12`, `src/a.rs:10-14`, `src/a.rs:7 (old)`, `src/a.rs:30 (hunk)` or `general comment`, cut at its start), "not on a line" (`general`) for a general comment, "sent before: a new comment" (`again`) and "Leave out" (`send-leave-<n>`) for one chosen with Send again, the caveat mark `caveat-send-cut` for one cut at 60 KB; then the text whole in a `layer_02` block
  (`body-block`, `radius.md`, 10 by 8 pt, the interface's `ui` type, never mono, wrapping, selectable)); a 1 pt `border_weak` rule and "Not sent (2)" (`send-unsent`, `small_medium`/`text_faint`) with a row per note (`send-unsent-<n>`: its place, and its reason in `small`/`text_muted` across the item's whole width; for one that was sent and written to since, on a line of its own under the reason, an "Include: posts it as a new comment" checkbox (`send-again-<n>`)) and "1 note was already sent, left out." (`send-already`); then, right-aligned, **Cancel**
  (`Neutral`, key `send-cancel`, `autofocus`: Enter does not press a focused button in rune, so Enter sends nothing) and the one `ButtonVariant::Contrast` "Send 5 comments" (`send-confirm`). Tab moves from one to the other; Escape, the close button and a press outside close it.
- **While it sends** (kit `Dialog` `send-review-progress`, title "Sending 5 comments to !565"): a 14 pt `Spinner` in `icon_accent` and the words (`send-progress-text`): "Checking the request…", "Creating comment 3 of 5…", "Publishing the review…"; a quiet line ("Nothing is visible to anyone until the last step." / "…it cannot be cancelled."); "Cancel" (`send-cancel`) until the publish begins (then it is gone), and "Stopping, and taking away what was made…" once pressed.
  Escape and the close button do nothing meanwhile.
- **When it fails** (kit `Dialog` `send-review-failed`, a dialog and not only a toast; its title is `PostError::title`, "Nothing was sent", "1 draft left on GitLab", "5 drafts left on GitLab, not published"): the library's whole outcome as selectable text (`send-failure`, `ui`/`text_base`, `PostError::explain`: what happened, what was removed, what was not, what to do), "Open request" (`send-open`, only where drafts are left on GitLab) and **Close**
  (`send-cancel`, `autofocus`). Nothing is marked as sent.
- **When it went:** the dialog closes, the notes are stamped (`posted` in `notes.json`, written at once) and a kit `Toast` "Review sent to !565" ("5 comments as weskor") has the kit's own action **Open request** (`ToastView.open`: `https://` on the request's own host only). A note that was sent says so in `small`/`text_faint`: "Sent 2h ago" and, once its text was changed, "Sent 2h ago · edited since" (`sent`): in its card among the rows (under its text, column C), and in the notes list after its anchor.
- **Scene and tests.** `change-send-review` (1280x800, a golden drawn on a Mac; `fixture::send_notes`: the two notes of `two_notes`, a note on a removed line, one on the first hunk of `fold.rs`, one whose hunk is gone, one empty, one sent two hours ago, one sent and edited since): the preview over Review; a scene calls no forge and its send is `send::scene_post`, whose outcome a script
  chooses with `RUNDR_SEND_OUTCOME` (`sent`, `fail3`, `stuck`, `publish`, `forever`; honoured for a scene only). `app/src/change/send_tests.rs` (in process: the setting, every reason the button is off, the preview's words, Cancel's focus, Enter, Tab, the named button, Send again, what a send does to the notes, the failure dialogs, the progress and Cancel, and that no key, no sequence and no palette command sends: all the poster seam, never `glab`), `app/tests/change.rs`
  ("sending a review": the real binary) and the library's tests against a fake `glab`. `.desk/proof/n-j/commands.sh` draws the pictures in both themes and writes the transcripts. **Only a fake `glab` has been used; nothing was run against a real GitLab.**

### The next Changes view (preview)

`change/next/` draws Review on OpenCode (Rune)'s own crates (`vendor/opencode/`, patches in `vendor/opencode/PATCHES.md`), chosen by the Settings page's **Changes view** row (a `SegmentedControl`, "Classic" or "Next (preview)", `settings.json`'s `changes_ui`;
`RUNDR_CHANGES_UI` in the environment of a launch wins over it, and the row says so). The setting is applied to the Changes tabs that are open and to new ones without a restart; classic is the default and is not touched. Its numbers are OpenCode's (48 pt header and
toolbar, 28 pt controls, 24 pt code and separator rows, a 33 pt sticky file header), its colours `opencode_ui::palette`, and every file is drawn with the tree's grey type badge, never a coloured logo.

- **A line a note is on** keeps its added or removed tint under a wash of the accent at 6 %, a line in the selection under the accent at 20 %; the bar and the word marks keep the diff's colours (`app/tests/next.rs` reads the tint from a picture).
- **A separator** is one 24 pt row with one button and one glyph centred in the gutter. A range with lines at both ends has one button that opens twenty lines at each end (as its words do, and Shift opens all); one end at a time is `z k` and `z j`.
  A hunk that has no separator above it (it starts the file, or the lines above it are open) shows its signature on a 24 pt label row of its own, in the separator's look.
- **Diff options** has *Hide whitespace changes* and *Hide test files* with the semantics, keys (`space w`, `space h`), persistence and caveat marks of the classic view: a whitespace-only pair is one row, a hunk of nothing else is one row ("whitespace only · N lines"),
  the lines left out of the figure carry the caveat mark in the toolbar, and hidden test files are in no row and in every total, with a chip ("2 test files hidden") that lists them again.
- **Expand all and collapse all** are an 80×28 pair beside the layout pair (12 apart), on `z R` and `z M` (the next view's own keys; the classic view's help does not list them and they do nothing there).
- **Narrow.** Below OpenCode's 768 pt breakpoint the tree is a sheet over the diff that its toggle (or `space t`) opens, and a file chosen in it or a press on the scrim closes. Where the diff's half of the toolbar is short of room it gives controls up in one order, and each is an item of the header's `⋯`
  menu from then on: the expand-all and collapse-all pair, the layout pair (the menu's Diff options has it all along), the counts ("5 open", "2 notes"), the viewed toggle; the arrows, the index and the marks stay (`review::Folded`, `slice1b_tests.rs`).
- **Walkthrough** (`change/next/{walk,stepsview,read,play,excerpt,states}.rs`, scenes `next-read*` and `next-walk*`, tests `next/walk_tests.rs`) keeps every rule of the classic
  one (arrivals and the dwell that counts a step or an excerpt as seen, `p` `h` `l` `space s` `space p` `space m`, `a`, the questions, the rest, speech where the system speaks, the
  diagram's pan and framing, "Open in Review" and `w`, the regenerate confirmation) and draws it as OpenCode draws a session.
  - **The step list** is the tree's column (240, a 48 pt header with `Steps`, `done/total` faint, 28 pt `‹ ›` and the 80×28 Read | Play pair; rows of 28: the number faint,
    the title 13/440 (530 for the current step), the file muted after it, the eye of a look-closely step and the check of a done one at the right; "The rest" under it as groups in
    the same rows). Under 900 points of card it is the `Step 4 of 4 ▾` button in the page's 48 pt header and a popover (`space s`).
  - **Read** is the page centred in at most 696: the title 17/600, the narration 14/440 on 22.4, the look-closely callout as a `layer1` fill with no outline, "Map · 6 nodes" as
    a collapsible row with OpenCode's triangle, each excerpt as an inline edit card (a 32 pt header: the grey badge, the folder muted and the name medium, `+1 −1`, a chevron that says
    "Open in Review" on hover; 24 pt rows; the caption above the card in muted 13) drawn by `opencode-code-view` with the walkthrough's notes and the person's notes hanging under
    their lines as in Review (no gutter letters, no column of notes), "Also in this step" as 28 pt rows that open in Review, the questions as rows, and "Next step →" as the one filled button.
  - **Play** is two panes. Left (at least 400): the stage on the pane's fill, the narration (14/440/22.4, within 696, centred) and the transport capsule in the composer's anatomy (10 pt
    corners, `layer1`, 12 from the pane's edges: play as the one filled 28 pt button in the look of the composer's send button, a scrub line with a dot at each step, the time, `1x ▾`).
    Right: the step's excerpts under `Step 2 · parse.rs` and "Open in Review"; the lines the narration has reached (the runs of changed lines share the narration equally, in order)
    are washed as a selection and scrolled to. The divider drags (`=` `-` `\` move it from the keyboard) and its share is kept in `ui.json`'s `walk_split`. Under 1000 points of card the panes
    stack (stage, narration and transport above, the code below, the divider horizontal), which keeps both usable at 1000x700.
  - **States** are a title, a muted sentence and the one next action, at most one filled button: no walkthrough yet (Generate walkthrough; Read the diff), being written (the phases as rows in
    the list's place, the ring in the header, the tab `Writing… 2/5`, a faint Cancel), failed (Try again; Choose model…), a summary only (Try again), stale (one 32 pt row at the top of the list with
    Regenerate: no chip in the header), written with instructions (a quiet row with Edit…), and a regeneration that failed over a walkthrough that was kept (a row with Dismiss).
    The generator reports phases, not steps, so what arrives while it writes is the phases.
- **Overview** (`next/overview.rs`, scenes `next-overview*`) is one column of at most 696 (the width of OpenCode's settings pages), centred: the request's title 17/600, one muted line of what it is (number, branch → target, author, age; "No open request for
  this branch" where there is none), the labels and the reviewers as small letter avatars with their state, then sections in the settings pattern, each a 28 pt head (title 13/530 and a muted count) over one `layer1` card of rows with hairlines between:
  **Checks** (one collapsed row "8 passing" while all pass, else a row per check, `N failing` in the danger ink in the head), **Discussion**, **Description**, **Commits** (the dirty tree is the row before them; a tick slot only
  where some commit has a tick) and **By kind**. No row is under 48. Keys, the cursor and every element key are the classic page's (`overview-check-N`, `overview-commit-<sha7>`, `o` opens the request, `]c` goes by section).
- **Dialogs** (`next/dialog.rs`, `dialogs.rs`, `summary.rs`, `send.rs`, `grep.rs`) are `opencode_ui::widgets::sized_modal`: Normal (480 wide, 6 pt corners, `layer1`) or Large (680 wide, 12 pt corners, `bg_base`), at most the window less 64 tall (and OpenCode's 368 or 600) with the body scrolling and
  the head and foot fixed, and a sheet from the foot under 768 wide. A title 15/530 with a close cross, `Cancel`/`Close` as a ghost button and at most one filled button. Escape closes the top one and gives the keys back to the view; no key but a press on the filled
  button replaces a walkthrough or sends a review (Enter in the confirmation does nothing). They are: *Send review* (a plain list of every comment in full, the unsent ones named under it, then the working and failed states), *Summary* (usage-style rows with 4 pt bars; a
  row goes to the first thing unread), *Replace walkthrough?*, *Ask the agent* and *Which agent?*, *Walkthrough instructions*, *Search the repository*, and the keys help (`?`, a searchable list in the palette's titles; a command with two chords is one row).
- **Menus, popovers and tooltips** are `opencode_ui::popup` and `popover`, never the kit's: the header `⋯`, the Diff options submenu, a note's `⋯`, the speed menu and the tree's funnel (Changed files / All files and the kinds, each with what it holds)
  are drawn menus of 28 pt rows with the row's keys as keycaps and a check at the right. They close on a pick and on Escape and hand nothing to a button: focus rests on an element with no handler (`host::SINK`), so a key that is not the menu's closes it and is the view's.
  The notes, steps, notices and source popovers use `list::under` (OpenCode's LIST look: r12, `layer1`, a hairline under the search row, 32 pt rows), and the source picker and the file jump (`space f`, `ctrl-p`) are that list with a search field.
- **Toasts** are `opencode_ui::toast` at the window's lower right (320 wide, a stack of the newest); what the classic stack said, this says, and a toast that took you to an agent has a "Show agent" button.
- **The file buffer and the repository search** (`next/buffer.rs`, `grep.rs`) are `CodeViewer` over a whole file with the added lines' tint and bar and the cursor's mark (patch 0009), and a Large dialog of file groups and hit rows.
- **States** (`next/frame.rs`, `states.rs`): loading is the header, the tree column saying `Loading…` in muted 12 and an empty code ground (no card, nothing to press); failed is a title, the reason and one filled `Try again`; empty names what it is compared with and has
  `Compare against…` (or `Show all changes` from a commit or the disk); another machine says so and has no spinner. A request that is being read has the ring in the header.
- **Proof and parity.** `.desk/proof/slice2b/commands.sh` draws every screen, dialog, menu and state in both themes at 1280x800 and in dark at 1000x700, 1600x1000 and 900x600; `DONE.md` there has the table of every classic command, key and menu entry and what `next` does with it.

### The window around the sidebar, and traffic lights

The sidebar spans the window top to bottom and the tab strip starts at its right edge (`app/src/views/window_tests.rs`
draws a scene in process and checks that open, as a rail and with the lights, at three window sizes, and that the
top strips drag, double-press and let their buttons press). The traffic lights are macOS-only. A headless run can
lay out as macOS does and paint them: `RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --scale 2`
(room kept at the leading edge, the rail 80 points wide; rune's `--chrome` paints the three lights and lists any element within
4 points of them: "0 overlapping elements" is the pass). It cannot show the system's own drag, the lights' hover or full screen.

### Narrow windows, back and forward, and dragging tabs and panes

**Narrow** is a window under OpenCode's 768 pt (`app/src/narrow.rs`; the Changes tree sheet, the Files pane and the app all read `narrow::BREAKPOINT`). It is
measured from the window's laid-out width, so a tiled half screen is narrow whatever the sidebar was. Proof sizes: 960x1080 (wide), 760x1000, 640x800 and 480x800.
- **The sidebar is a drawer** over the content (`drawer`, 268 pt, `Transition::move_edge(Leading)`, a `drawer-scrim` behind it). The titlebar's leading button
  (`titlebar-sidebar-toggle`, `sidebar.toggle`) opens it; the scrim, Escape and any command chosen in it close it; while it is open the focus stays inside it
  (`modal_tx`). It holds the whole sidebar: Spaces, Agents, the footer. Widening the window drops it and brings the sidebar back; narrowing does not open it.
- **The Settings rail is a selector** under a Back row (OpenCode's `narrow_bar`: Back, and the section as a popup menu button, `settings-mobile-menu`), the search under it; every section is an item of it, Developer (the last) included.
- **The palette and the dialogs are sheets** from the bottom edge (`opencode_ui::sheet`, 16 pt top radius): `palette-sheet`; the dialogs through `change::next::dialog::layer` (the notes-to-the-agent preview among them: `tell-notes-sheet`); Search in files, which draws its own surface in the palette's look, the same way (`find-sheet`, a press on its scrim or Escape in its field closes it). `toolbox/shell_tests.rs` draws each at 760, 640 and 480 wide. A tip card (`toast-stack`) is inset 32 pt from the window's edge, 16 where it is narrow, so it is never over the scroller's 8 pt strip.
- **Split panes** show one at a time, the focused one, under a row of chips (`pane-switcher`, `pane-chip-<id>`) when any pane would get under 360 pt
  (about 44 columns at the terminal's 13 pt; `narrow::PANE_MIN_W`). A chip press and `pane.go`/`pane.swap` move the shown pane (the keyboard's neighbours are the panes
  before and after it in the tab's order). **PTY sizes:** hidden panes are not built, so they are not laid out and not resized; the shown pane gets one resize to its
  new width; nothing is closed and no split weight changes in the core, so widening the window restores the split and each grid is refitted once.

**Back and forward** (`app/src/nav.rs`) walk the last 50 places: a tab, the Changes tab (with the file or step being read) and the Files tab. Keys: `ctrl-alt-left/right`
(`keys.json`), `cmd-ctrl-left/right` (`keys.macos.json`); the commands are `nav.back` and `nav.forward` ("Go back", "Go forward" in the palette and the shortcut editor).
OpenCode draws no arrows for this (commands, a menu and keys only), so the titlebar has none. A tab that is closed is skipped; scrolling and the next file or step update the
entry in place; a jump to a file or step that is not next to this one becomes an entry only after one second there. One state machine, `nav::step`, with its tests.

**Dragging** (`app/src/drag/`, the shape of OpenCode's `features/tab-groups/src/drag`: place a tab, join a group, combine tabs; rundr's own model, no tab groups).
A press becomes a drag past 4 pt (8 for touch); one pure machine, `drag::machine::step`, says what a release would do, and the app runs the command of the same
name the keyboard has, so a drop and its command cannot differ:
| Drag | Release | Command (palette, shortcut editor) |
|---|---|---|
| a tab along the strip | the line (2 pt, `interactive`) at the seam | `tab.shift` (Move tab left/right/first/last) |
| a tab on another space's row | the row rings | `tab.to_space` (Move tab to the next/previous space) |
| a tab on an edge of a pane of the shown tab | the half-pane wash | `tab.merge` with the pane and the edge (the palette's Merge tab into the next/previous tab is the same beside the focused pane) |
| a tab held 220 ms on another tab | the tab rings; release combines them | `tab.merge` (Merge tab into the next/previous tab) |
| a pane header on another pane's edge or middle | the half or the whole pane washes; edge moves beside, middle swaps | `pane.move`, `pane.dock` (Dock pane left/right/top/bottom) |
| a pane header on the strip | the line | `pane.to_tab` (Make pane a tab) |
Escape, or the pointer lost, puts everything back; a target that would change nothing or that the model refuses (a space's last tab, the only pane of a tab becoming a tab,
a space on another machine) is no target. No move ends a terminal. The neighbours do not shift while a tab is carried (OpenCode's do); the carried tab stays dimmed in its
place.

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


## Colour themes, menus, toasts and the small components

**One colour source.** `app/src/theme.rs` is the tokens module. Settings' `color_theme` (default `oc-2`; any of OpenCode's 47 ids, clamped through
`theme::known`) picks the theme; `theme::apply(&Settings)` sets it (at start, on reload, in scenes). `theme::kit(dark)` / `theme::pal(dark)` give
the whole window's colours; `theme::preview_color_theme` shows another one without saving (the picker's highlight) and `theme::set_color_theme`
saves. A change bumps `theme::version()`; the view restyles the terminals when it moves. Scenes take `--theme <id>`, `<id>:light` or `<id>:dark`
(`dark` and `light` alone stay rune's appearance).

**The picker.** The Settings page's Appearance section shows the 47 themes as cards (`theme-<id>`: a picture in the theme's own ground, layers, text and
accent, its name, an outline on the current one) with a search and System, Light and Dark; pressing a card saves it and shows it at once. The palette command
"Theme…" opens `opencode-ui`'s searchable popup menu with two swatches per row instead (accent and text); moving the highlight previews the theme live in the
window behind, Enter saves it, Escape puts the saved one back.

**The terminal follows the theme.** Ground = `bg_base`, ink and cursor = the theme's terminal ink, selection = the accent at 25 % (dark) or 20 %
(light) over the ground. The 16 ANSI colours are rundr's own (`ANSI_DARK`, `ANSI_LIGHT`) and do not change with the theme; where one falls under
3:1 against a theme's ground the table is in `.desk/proof/wave1/DONE.md`. Agent status: working = `warning`, blocked = `danger`, done = `accent`,
idle = `faint`. The six herdr space hues are six entries of `Pal::avatars`.

**Menus** (rule 9): `app/src/menus.rs` builds the rows (`terminal`, `space`, `agent`, `sub_agent`, `tab`, `changes_tab`) with
`opencode_ui::popup::Item`; a destructive row is `.danger(true)`; keycaps only on terminal rows, the keys that act on the focused pane.
`Rundr::context_menu(menu, at, tx, pick)` opens one at the pointer. Down and Up move, Enter picks, Escape closes and puts the focus back on the
terminal, a press outside or any other key closes it (a searchable menu keeps its keys for its field).

**Toasts.** `toasts::Toasts` is only the queue (`show`); the host shows it in `opencode-ui`'s stack (at most 3, at the window's bottom right). The
stack pauses its timers while the window is hidden. A failure gets "Copy details" (the whole message to the clipboard). A toast that offers
something ("Open request") is one `ToastButton`.

**Small components.** One ring spinner everywhere (`views::spinner(k, size)` = `style::busy_glyph`, in `icon_muted`); the odometer for the
Review header's adds and dels, the Steps count and the Agents group counts; `widgets::status_dot` for the sidebar's request mark (failed, connected,
needs_auth for blocked, done, anything else); the focus ring is `FocusExt` (`focus_inset` on trees and rows, `focus_default` on the titlebar's
buttons); tooltips are `TooltipStyle::from_kit(.., Compact)` with `tip_keys` keycaps; dialogs are `DialogSize` presets (Normal: confirm, rename).

**Icons.** OpenCode's icon wins wherever it has an equivalent (`icons::swap`); rundr keeps its own only where OpenCode has none (the player's
play, pause, step and speaker, `CHANGES`, `CLOCK`, `LAYERS`, `GENERATE`, `RECENTRE`, `CHEVRON_UP` and the module, function, data and actor kinds)
and a test (`no_icon_here_is_one_opencode_draws`) fails if one is added that OpenCode draws. A glyph that looks soft at scale 1 is
judged by `.desk/proof/wave1/icons/NOTES.md`.

**File icons.** Lists, headers, the "Go to file" palette and the grep results draw OpenCode's coloured file badges (Material Icon Theme, MIT:
`THIRD_PARTY_NOTICES.md`); the file trees, the classic one included, stay grey (Pierre's glyphs). Settings' "Coloured file icons"
(`coloured_file_icons`, default on) turns the badges grey. `RUNDR_GREY_FILE_ICONS=1` does the same in a scene.

**Code font.** Settings' Font accepts `OpenMono` and `OpenMono Nerd Font` for the terminal (the second adds the Nerd icon set to the fallback
chain); "Code font" (`code_font`: empty is IBM Plex Mono, or `OpenMono`) is the diff's. The fonts are embedded (`app/assets/fonts/`, 3.8 MB);
scenes take `RUNDR_FONT` and `RUNDR_CODE_FONT`. Licences: `THIRD_PARTY_NOTICES.md`.

**The Settings page in a scene.** `--scene settings` (and `settings-appearance`, `-terminal`, `-changes`, `-requests`, `-walkthrough`, `-notifications`,
`-shortcuts`, `-machines`) draws the page at that section, and `--script` presses it as in any scene; scenes never write a file. This replaces the
`--settings-window` flag, which is gone with the second window.

**The shortcut editor** (`settings_page/shortcuts.rs`, `keyedit.rs`; the recorder and its clash dialogue follow OpenCode's `features/settings`
shortcuts page, MIT, `THIRD_PARTY_NOTICES.md`). One row for each command with a chord or a sequence, in General, Terminal and Changes view groups, each
key a kit `Keybind` chip (`shortcut-<id>-<n>`), a `+` to add another (`shortcut-<id>-add`), a reset where the row differs from the shipped keys. Pressing a
chip makes the row take the next key (`Press keys…`; the row is lit): Escape cancels, Backspace takes the last key typed off (or, with nothing typed, takes
the key off the command), Enter commits what is typed. A key that starts a Changes-view sequence (`g`, `space`, `]`) goes on recording, so `space f` and
`] l` are recorded key by key; anything else is one key. A key another command already has is not taken silently: the row says "Ctrl+Shift+T is already New
tab. Give it to this command instead?" with Cancel and Reassign (`shortcut-clash-reassign`). A key that would break the Changes view's grammar (one key, one
meaning in every mode: `change::grammar`) is refused with the words of the table, and nothing is written. The result is `keys.json` as the loader reads it
(`Editor::keymap` is the one parse, so what is shown is what loads): `mod-shift-t` words (`mod` is Ctrl on Linux and ⌘ on a Mac), an action named `none` to
take a key away, a `change` key of several words, `"space f": "change.files"`, as a sequence, and `seq:<name>` for a sequence with no command of its own. The
sequencer reads its table from the keymap (`change::keys::use_table`), so a person's sequences work in the view at once; the shipped table is the default.
"Reset all" renames the file to `keys.old-<time>.json`. A file that does not parse is said (`shortcuts-problem`) and never written over.

**Notifications** (`alerts.rs`, `settings_page/notifications.rs`). `Settings.alert_kinds` is a map from a kind's id (`needs_you`, `finished`,
`checks_failed`, `checks_passed`, `comment`, `review`, `conflicts`, `ended`) to `{notify, sound}`, both on for a kind that is not there (an older file loads
unchanged); the master `sounds` and `notifications` switches stay and are checked first. Only "needs you" and "finished" have a sound, rundr's own
`request.mp3` and `done.mp3`; the others are notifications. Each row's **Test** goes through `alerts::seam` (the one place a notification is sent and a sound
played, which a test replaces and a scene logs to `RUNDR_NOTIFY_LOG`), ignores the row's own switches (it is how you hear what they would do) and still obeys
`RUNDR_NO_NOTIFY` and `RUNDR_NO_SOUND`.

**The focus ring.** One style for every control: 2 points of `border-focus`, 2 out from the control (`opencode_ui::focus`). The window sets it as the view's
default (`Cx::focus_ring` in `views::view`), so a control that sets nothing has it; rows, tabs and controls flush with an edge that clips use
`FocusExt::focus_inset` (inside), and the kit's widgets draw the same ring from the kit's `border_focus`, which `theme::kit` sets from the same `Pal`
(the accent, where one is chosen, tints both). Where a kit widget draws its ring itself (a segmented control's inside, a text input's inside) it is the
same colour and width; its offset is the kit's and is not a token, so it is not changed here. The classic Changes view's file jump is the kit's `Combobox`,
which has no icon slot, so its rows have no file icons (the `next` view's "Go to file" has them).


## OpenCode adoption, wave 2b: open in, terminal safety, diagrams, new worktree, agent activity

### Agent activity rows

A row of the Agents list (`ag-<address>`) that has a last activity line or sub-agents ends, between its age and its mark, in a 16 pt chevron button (`ag-toggle-<address>`: OpenCode's `style::arrow`, `icon_faint`, `radius.sm`, hover instant, focusable so Tab reaches it, Space presses it; tooltip and label "Show activity" / "Hide activity", `expanded` set). A row with nothing to unfold (no title, no sub-agent) has none. Unfolded, under the row and one `INDENT` in (`INDENT` more per level of sub-agent): the agent's **last activity line** (`act-<address>`, `ROW_HEIGHT`, `small` in `text_muted`, one line cut with an ellipsis, the whole line in the tooltip; at its end the time since its state last changed as an odometer, `act-time-<address>`, `small` `text_faint`; pressing it shows the agent's terminal as its row does) and one row per **sub-agent** (`sub-<address>`, `ROW_HEIGHT`, OpenCode's `subagent_card` anatomy): a 16 pt mark (`sub-mark-<address>`: the ring spinner `views::spinner` while it works; `status_dot` otherwise: `connected` green done, `failed` red, `needs_auth` amber waiting, faint with no word), the title (`text_xsmall`, `text_base`, room by character count up to 112 pt), its muted detail (`small`, `text_muted`, its terminal's title; left out when under 40 pt of room, never a bare ellipsis) and its run time as an odometer (`sub-time-<address>`, `small`, `text_faint`): counting from `created_ms` while it works or waits, frozen at its last change once done or failed, none when the record has no start. Pressing a sub-agent peeks (`terminal.peek`), its right-click menu is `menus::sub_agent`. Rows arrive on the list's own `disclosure` spring (the kit's motion for the list). Folded is the default; the choice is per agent terminal in `ui.json` (`agents_open`, never synced, forgotten when the agent ends: `agents::forget_ended`). Times tick from the window's twice-a-second poll (`Rundr::activity_tick`) only while an unfolded row has a counting time; the clock is `activity::Clock` (the real one, or pinned by a scene/test). No setting, no command: the chevron is a control of the row. Rail unaffected. | `activity.rs` (pure: `derive`, `elapsed`, `Clock`), `views/activity.rs`, `views/sidebar.rs` (`agent_row`)

What the core's record gives (no new protocol), for every program alike (claude, codex, omp, any program that reports a 7501 status): the terminal's `title` (the last line), `status` word and `status_ms` (when it last changed), `created_ms`, `finished_ms`, `parent`, `name`. A sub-agent is a live terminal whose `parent` is the agent's. The `records` field (other 7501 records by id) is not read: its shape is not documented.


Scenes (fixed data, activity clock pinned at `activity_scenes::NOW`): `agents` (all folded), `agents-open` (a working agent with a running, a done and a failed sub-agent, and one that needs you with a waiting sub-agent, unfolded), `agents-long` (long words cut), `agents-empty`, `agents-rail`. Script key: `ag-toggle-<address>`. Proof: `.desk/proof/wave2b/agents/commands.sh`.

### Terminal safety, find and prompt jumps

- **Paste guard** (`term_safety.rs`): every person's paste (paste key, menu Paste, middle click, files dropped) goes through `Rundr::paste_text`. OpenCode's rule (`terminal-surface/src/paste.rs`): one line sent as is; one line plus a break sent without the break; several lines or control characters (not tab/newlines) into a program WITHOUT bracketed paste ask first; with bracketed paste everything is sent whole except text holding `ESC[201~`, which asks in both. Dialog `terminal-paste-dialog` (Normal preset): title "Paste N lines into the terminal?" / "Paste control characters into the terminal?", scrolling preview `paste-preview` (lines `paste-line-N`, control characters in caret notation `^[`, `^C`, `^?`, capped at 200 lines x 240 chars), `paste-cancel` (autofocused; Enter does nothing, Space presses it), `paste-confirm` ("Paste", sends without the last break), checkbox `paste-dont-ask` (applies on Paste only; writes `terminal_paste_warning: false`). Setting off: pastes go whole, as before.
- **Link question**: `rundr_term::links::doubt(target, shown)`. Opens at once when the link is what it says and is http/https/file (or an existing file); asks when an OSC 8 link's text differs from its target (trailing `/` ignored) or the scheme is not http/https/file (ssh, mailto, tel...). Dialog `terminal-link-dialog`: `link-shown`, `link-target`, `link-cancel` (autofocused), `link-confirm` ("Open"). Opening goes through `links::open`; tests and scenes replace it with `links::set_opener`.
- **Find in terminal** (`term_find.rs`, `Terminal::find`): libghostty's search API over screen + scrollback (ASCII case-blind; the case switch keeps exact matches). Bar `term-find` over the pane's top right: field `term-find-input`, count `term-find-at` / `term-find-total` (odometers, "n of m", newest = 1) or `term-find-none` ("No results"), `term-find-case`, `term-find-prev`, `term-find-next`, `term-find-close`. All matches washed (theme `find_match`), current in `find_current`; Enter older, Shift+Enter newer, Escape closes and returns the keys.
- **Prompt jumps**: `Terminal::jump_prompt` scrolls by libghostty's OSC 133 row marks; no marks -> toast "No prompts to jump to". No shell integration is injected and no prompt-pattern heuristic exists (OpenCode has neither for this).
- Settings: `terminal_paste_warning` (Settings > Terminal > Safety, row `paste-warning`). Commands: `terminal.find` (ctrl-shift-f), `terminal.prompt-prev` (ctrl-shift-up), `terminal.prompt-next` (ctrl-shift-down); palette "Find in terminal", "Jump to previous/next prompt"; Terminal group of the shortcut editor. (macOS cmd-f is not bound: `cmd` means Ctrl on Linux in the shared keys.json and would collide with readline.)
- Scenes: term-paste-lines, term-paste-controls, term-paste-long, term-paste-ticked, term-link-text, term-link-scheme, term-link-both, term-find, term-find-matches, term-find-none, term-find-case, term-prompt-landed, term-prompt-none.

### Open in (`open_in.rs`, `open_in/menu.rs`, `settings_page/open_in.rs`)

A space's folder, a terminal's working directory, a tab's, or a file of the Changes view at a line, opened in an editor or shown in the file manager. Adapted from
OpenCode's `features/open-in` (`anomalyco/opencode-rune@be828df`, MIT; THIRD_PARTY_NOTICES.md).

- **Apps.** `open_in::APPS` is OpenCode's editor list in its macOS order (VS Code, Cursor, Zed, TextMate, Antigravity, Xcode, Android Studio, Sublime Text); Linux and Windows
  have VS Code, Cursor, Zed, Sublime Text. Each is found by the programs on `PATH` (`code`, `cursor`, `zed`/`zeditor`, `subl`/`sublime_text`) and, on macOS only, by bundle (`open -b`).
  Detection runs once on a thread at start (`open_in::detect`, from `Rundr::new`), never in a frame; `open_in::installed()` reads it. Terminals are not listed (a terminal cannot open a file).
  Marks are `rune_theme_opencode::app_icons` through `Item::app_icon`; the file manager uses `file-explorer`.
- **Arguments** (`open_in::plan`, pure): `app -- path` for a folder or file (OpenCode's form); with a line `code --goto path:line`, `cursor --goto path:line`, `zed path:line`, `subl path:line`;
  macOS bundles `open -b <bundle> -- path`. The file manager: `xdg-open <folder>` (a file's folder) on Linux, `open -R -- path` on macOS, `explorer.exe /select,path` on Windows. A path is one
  argument whatever is in it; one starting with `-` is a `./` path (or after `--`). Never a shell.
- **One seam.** `open_in::launch` is the only place anything starts. `System` starts the program detached (own process group, streams on nothing, reaped on a thread). Tests put a
  `Launcher` and an installed list in with `open_in::set_seam(Seam { launcher, installed })`; a scene run takes `RUNDR_TEST_OPEN_IN_LOG=<file>` (each launch is a JSON line
  `["program","arg",…]`) and `RUNDR_TEST_OPEN_IN_APPS=vscode,cursor,zed` from the environment (`scenes::seam`, scenes and tests only). A scene or test with neither drops launches.
- **Failure.** A spawn error is a toast `Couldn't open in <app>` with `<program>: <reason>` (no `os error N`) and "Copy details" (the existing failure toast).
- **Where.** Rows `open-preferred` ("Open in <editor>", with its mark), the submenu `open-in` (every editor found, the preferred checked, "Custom command" when it parses) and `open-files`
  ("Show in file manager"/"Finder"/"File Explorer") are added by `open_in::menu::add` to the space menu (before Rename), the terminal menu (before Close pane) and the tab menu (before Close tab), keys
  `popup-item-open-preferred`, `popup-item-open-in`, `popup-item-open-files`, `popup-item-open-app-<id>`, `popup-item-open-custom`, `popup-item-open-none`. The Changes view's menus
  (`open_in::menu::changes`, titled by what they open: `parse.rs:10`) open on a right-click on a classic row (file header `f<n>`, hunk, line, bar, a buffer line `code<n>`), a tree row (both views; the Menu key too),
  a `next` file header (`df<n>`) and the `next` diff's and buffer's code (the line under the pointer, by the code view's row key `df<n>.n<line>`, `cl<n>`).
- **Which line.** A header is its file's first changed line, a hunk its first change, a line its new-side number (a removed line: where the lines after it start), a buffer line its own. The
  file is always the working tree's: in a commit's view, and while the working tree has changes of its own (`worktree.dirty()`), the line is left out and the title says `name · working tree copy`.
- **Off, with the reason on the first row:** a space or tab on another machine ("Only for spaces on this computer"), a file the change deleted ("Deleted in this change"), a file or folder not on disk
  ("Not in the working tree", "The folder is gone"). Nothing at all where a terminal's folder is not known. No editor found: `open-none` "Open in an editor · None found: add one in Settings".
- **Settings** (Terminal › Open in): `open_in` (`auto`, an editor id, or `custom`; one not installed is `auto`) as a kit `Combobox` (`open-in-box`; options Auto, the editors found with their paths,
  Custom command; an editor chosen and gone stays, disabled "(not installed)"), a line saying what a file at a line would run (`open-in-runs-text`), and `open_in_custom` (`open-in-custom-input`):
  words split at blanks, quotes group, `{path}`/`{line}` put in after (`{line}` is 1 where none), no shell; a command with no `{path}`, an empty program, a placeholder as program or an open quote
  is said on the row in the blocked ink (`open-in-custom-said-text`).
- **Command** `app.open_in` (palette "Open in editor") and `app.open_in:files` (palette "Show in file manager"): the Changes cursor's file and line when the view is in front, else the focused
  terminal's folder, else the selected space's. No default chord; both are rows in the shortcut editor (General) and bindable.
- **Scenes** `openin-sidebar` (a remote space among local ones), `openin-remote`, `openin-terminal`, `openin-terminal-unknown`, `openin-review`, `openin-next`, `openin-buffer`, `openin-next-buffer`,
  `openin-worktree`, `openin-commit`, `openin-settings`, `openin-settings-bad`, `openin-settings-gone`, `openin-failed` (their files and folders are really on the scene's `RUNDR_HOME`).

### Diagrams in prose (`change/mermaid.rs`, `change/mermaid_view.rs`)

A fenced ```` ```mermaid ```` block at the top level of a step's narration (Read page, classic and `next`) or of the Overview's description is drawn by `rune-mermaid` through the kit (`MarkdownStyle::from_kit`, so the colour theme, dark and light, and the next view's palette). Nothing else reads the source: no HTML, no link, no fetch. The text is cut at each diagram (`mermaid::split`, pulldown-cmark offsets; the first word of the info string, any case, `mermaid {a=b}` and `mermaid,x` count); the prose between stays what it was: plain text in a Read page (the word being spoken lit where it is, its range rebased onto the run), the kit's Markdown in the Overview (one per run, 12 pt apart). A text with no top-level fence is drawn exactly as before (one paragraph, one Markdown, same keys). A fence in a list item or a quote is not cut out: the kit draws it in place, unless it is over the caps (`mermaid::guard` turns its `mermaid` into `text`). Threads of the discussion keep the kit's own Markdown; `mermaid::cap` makes any fence of one over the caps plain code.

- **Card**: the kit's diagram surface and hairline, `k.radius.md`, `w_full` up to the prose column (Read: the 72-character measure; Overview: `PROSE_MEASURE` classic, `CONTENT_W − 32` next). Head (`control::LARGE`): the diagram's first line, `ty::caption`, `text_muted`; then four quiet icon buttons (`ControlSize::Small`, `GhostMuted`, tooltips, `leaves_keys`): Zoom out, Zoom in, Fit to the column, Copy source (`Tx::copy` and a toast "Diagram source copied"). Under it a viewport as wide as the card and as high as the drawing at its zoom plus `space::MD` all round, at most 480 (`HEIGHT_MAX`, the Read map's limit).
- **Pan and zoom**: the viewport is a `scroll_xy` with `scroll_edge_fade(space::LG)` (the Read map's): the wheel and a trackpad scroll it both ways, dragging the background pans it (`Cursor::Grab`), Ctrl+wheel and a pinch zoom about the pointer (`on_magnify`), the buttons zoom about the middle by 1.25 (0.5 to 4, the end button is disabled), Fit is zoom 1, scrolled to the start. Zoom 1 is the size `rune-mermaid` laid the drawing out at for the column (a wide left-to-right flowchart turns top-down; a wider drawing is shrunk to 0.6 and then scrolls). No keys: the grammar's keys are the page's. The zoom is kept per diagram in `ChangeView::mermaid` (`Panes`), the scroll by rune.
- **Caps** (an untrusted text): source over 20 KB (`MAX_SOURCE`), more than 6 diagrams in a text (`MAX_DIAGRAMS`), an empty source, a type or source `rune-mermaid` does not read (it also leaves drawings of more than 400 items), a drawing that panics (caught). The laid-out drawing is kept by source, width and colours, so it is laid out once. The worst source the reader accepts lays out in ≈0.3 s in a debug build; a source at 20 KB is refused before that.
- **Not drawn**: the ordinary code block (the kit's) with a muted line over it, "Could not draw this diagram" (`ty::caption`, `text_muted`), whose tooltip says why (over the size cap, over the count cap, nothing in it, not a diagram it can draw, drawing failed). Over, not under: a source over the cap is hundreds of lines.
- **Notes** of a sequence diagram are `layer_02` with `border_base`, not the kit's warning yellow (warning tokens are for caveat marks and "Updated" only).
- **Accessibility**: the drawing is role `img` (exposed as `image`), name `Diagram: <first line>`, description the source; the note's description is the reason.
- **Element keys** (`{id}` is `read-{step}-{n}` or `overview-{n}`, `n` counting the text's diagram fences from 0): `diagram-{id}` (the card, or the column of a diagram not drawn), `-head`, `-caption`, `-zoom-out`, `-zoom-in`, `-fit`, `-copy`, `-pan` (the viewport and its scroll key), `-sheet`, `-drawing`; `-note`, `-source` for one not drawn; prose runs `read-prose` (the first), `read-prose-{n}`, `overview-markdown` (one run) or `overview-markdown-{n}`.
- **Settings / commands**: none.
- **Scenes** (fixed data, `fixture_mermaid`): `change-read-diagram` (flowchart and sequence diagram), `-wide` (a sequence diagram wider than the column and a tall chain), `-bad` (an unknown type, a header with nothing under it, and a diagram after them), `-cap` (a source over 20 KB), `-many` (seven in a row), `change-overview-diagram`; each also as `next-…`. Proof: `.desk/proof/wave2b/mermaid/commands.sh`.
- **Not changed**: the generator's prompt, the walkthrough map (`diagram.rs`), the Play layout's caption, the Read cursor, keys, coverage and dwell. The narration's speech still reads a fence's source aloud (the schedule is built from the narration as it is).

### New worktree

**New worktree dialog.** `worktree.new` (palette "New worktree…", no default chord; bindable in the shortcut editor, which lists every palette command) and the space menu's "New worktree…" (a space on this computer inside a git repository; on another machine the row is there, off, with the note "Only for spaces on this computer"; outside git there is no row). OpenCode's `DialogSize::Tall` preset (480 wide, a short form that reveals a list under a choice), built on `change::next::dialog` (`Spec`, `layer`), in every view of the window.

| Element | Keys a script finds |
|---|---|
| dialog, mode (kit `SegmentedControl`: New branch / Existing branch) | `worktree-dialog`, `worktree-mode` (`segment0`, `segment1`) |
| branch name (kit `TextInput`, invalid ring only after typing), the rule it breaks (12/18, `danger` after typing, else muted) | `worktree-name`, `worktree-name-hint` |
| base / existing-branch field (32 pt on `layer2`, branch icon, chevron) and its list (LIST look: search row, rows of 32, tick on the choice; a branch checked out elsewhere is faded with "Checked out in <folder>") | `worktree-base`, `worktree-base-text`, `worktree-picker`, `worktree-search`, `worktree-list`, `worktree-option-<id>`, `worktree-empty` |
| folder line (mono 12 muted, selectable, copy button), its problem | `worktree-folder`, `worktree-folder-copy`, `worktree-place-hint` |
| "Open as a new space" switch (default on) | `worktree-open-space` |
| quiet note for a dirty checkout | `worktree-note` |
| why the button is off (footer left; only when no field says it) | `worktree-reason` |
| failure card (git's first six lines, selectable; "Copy details"; the folder and the branch that stay) | `worktree-error`, `worktree-error-text`, `worktree-error-copy`, `worktree-error-left`, `worktree-error-branch` |
| refusal (not a repository, bare, no commits) | `worktree-refusal` |
| footer: Cancel (ghost) and the one filled "Create worktree" (off until valid; ring + "Creating…" while git runs) | `worktree-cancel`, `worktree-create` |

While git runs, Escape, the cross, Cancel and a press outside do nothing (the process is quick and is never killed halfway). With the list open, what follows it (folder, switch, notes) waits. Colours are tokens only (`danger`, `muted`, `faint`, `layer2`, `interactive`, `on_fill`). No settings. Command: `worktree.new` (arg `space`). Scenes: `worktree`, `worktree-valid`, `worktree-bad-name`, `worktree-duplicate`, `worktree-folder-exists`, `worktree-inside`, `worktree-base`, `worktree-existing`, `worktree-existing-picked`, `worktree-dirty`, `worktree-notrepo`, `worktree-bare`, `worktree-unborn` (fixed data, `worktree_scene.rs`; `RUNDR_WORKTREE_OUTCOME=ok|fail|left|forever` picks what `git worktree add` does in a scene).

### Palette sentences, keys help, shortcut editor

**Keys help and shortcut editor**: both name a key by `keyedit::title_of` (the palette's title where the palette has the command, else the act's or a written phrase): "Go to tab 3", "Paste an image",
`Type “^W” into the terminal` (a control character as `^W`, Escape as `Esc`), never `tab.select 3`, `terminal.paste_image` or `types "\u{17}"` as the help used to say for what the palette does not list
(`views::overlays::help_groups` calls `title_of`; its own command-name fallback is gone). Test: `no_default_key_is_named_by_a_command_id_or_a_control_character`.


## Tools: rewind, tips, search in files, dictation and the stories

All four live in one module, `app/src/toolbox/` (state `Rundr.toolbox`), and a fifth thing, the story playground, in `app/src/stories/`. The shared files they touch are few and each edit is one block (see
`.desk/proof/lane-tools/DONE.md`). Every command is in the palette and the shortcut editor, every setting has a row in the Settings page, and a key keeps one meaning.

**Rewind layout debugger** (`toolbox/rewind.rs`; Rune's `rewind` module, `Scrub` and `Clip`). Setting `dev_rewind` ("Frame rewind", in Settings → **Developer**, the last section of the rail, which holds this row only; the tips row stays under Notifications and the dictation row under Terminal, where a person looks for them; **off by default**). With it
on, the poll attaches a `Rewind` recorder to the window (`Tx::record_rewind`); with it off nothing is allocated, `record_rewind` is never called and the poll's look is one comparison of a bool. The command
`app.rewind` (Ctrl+Alt+Shift+R, ⌘⌥⇧R on a Mac, "Rewind the window's frames") freezes the window (`time_scale(0)` on the window's root only while it is open) and puts Rune's scrubber over the last minute
of frames: the elements that moved are outlined, a jump is marked on the track. The scrubber has every key while it is open (Escape or the chord closes it; Ctrl+S saves). **Send** writes the bundle
under `$RUNDR_HOME/rewind/<ms>/` and types its path into the front space's attached agent terminal through the ask seam (`requests::ask`: no Enter, and
the clipboard when nothing can be typed into); **Save** writes it and says where. The newest 20 folders are kept. A bundle holds `summary.md` (the note typed in the scrubber, the stretch, the jumps and what moved most),
`trace.jsonl` (every element's rectangle and opacity per frame, in motion-lint's format) and `contact.png` (twelve frames drawn from the recorded rectangles). It holds geometry, opacity and element keys (which can name
a file, a space or a terminal's address) and the note; it holds no pixels of the window and no terminal text. The scrubber is Rune's own and draws in Rune's dark ink in a light theme too.

**Tips** (`toolbox/tips.rs`, `toolbox/clock.rs`; the idea is OpenCode's `features/tips`). A state machine, `step(&mut Phase, &mut History, Event) -> Vec<Effect>`, with no clock or window in it. At most one
card a day (`INTERVAL_MS`, 24 h after the last one was closed); the first only after an hour of use (the time the window was shown: a hidden window or one that has lost focus is not use); only while
the window is shown, no input for 4 s and nothing modal, menu or panel open (a card that a dialog opens over is taken away, not handled, and comes back). A card stays until its
cross, its button, or "Don't show tips" (the setting `tips`, Settings → Notifications). Each tip is shown once, and the one that was shown and not closed is shown again first. Nine tips, each for a thing
rundr does (the keys help, a space's menu, Requests, the Next Changes view, the Files pane, Search in files, Find in a terminal, notes to the agent, themes); a card names the key as the keymap has it now.
`tips.json` in `$RUNDR_HOME` keeps what was shown and handled and the hours of use. The clock is a trait (`Clock`); `tips/tests.rs` moves a fake one.

**Search in files** (`toolbox/find_files.rs`, `find_view.rs`; the engine is `rundr_explain::find`). The command `files.search` (Ctrl+Shift+G, ⌘⇧G; "Search in files"; Ctrl+Shift+F stays the terminal's find)
opens a `DialogSize::Large` dialog in the LIST look over the selected space's folder: a field, the case / whole-word / regex switches (Ctrl+Alt+C, Ctrl+Alt+W, Ctrl+Alt+R; Cmd+Option on macOS: a bare Alt or Option letter types a character on many layouts; the chords are in the switches' tooltips), and results grouped by file, each with its line, a preview and the match
lit. Results stream while the search runs and are ranked when it ends (a file named for the query, then its folder, then the most matches, the shallowest path); the arrows and Ctrl+N/P move,
Enter opens the file at the line in the Files pane, the row's menu has "Open in editor". The engine is one for this and for the Changes view's repository search: `rg --json` when `rg` is on the PATH (run
through the process seam with an argv, so nothing is parsed by a shell), the built-in matcher (the `regex` crate; `git ls-files` or a walk) when it is not, `git grep` over commits and the working tree for
the Changes view. It runs on a thread, is cancelled by closing the dialog or typing again (the child is killed within 40 ms), stops at 2000 matches or 20 s and says so, and respects `.gitignore` (git's list
when the folder is a repository; `rg`'s own rules). A remote space has it disabled, with the reason ("Files are read on this computer only"). A query of fewer than two characters searches nothing.

**Dictation** (`toolbox/dictation/`; the idea is OpenCode's `features/dictation` and its `hex-client`). Hold-to-talk with the command `app.dictate` (Ctrl+Shift+M, ⌘⇧M; "Dictate"; a press shorter than
0.3 s listens on until the next press, Escape throws it away), a mic button in the focused pane's header, a Settings row (Terminal → Dictation, **off by default**) that names Hex's download as text and
says rundr does not start it. States: idle, listening, transcribing, inserting, failed (`machine.rs`, pure). The transport is one trait, `Transport`, faked in the tests; the real one is a minimal
loopback HTTP client for Hex's local API (`hex.rs`). The words are inserted at the caret of a text field that has the keyboard, else as a paste into the focused terminal through the paste guard (`paste_text`):
several lines ask first, like any paste. **What is verified:** the client against the `hex-client` crate's source (its paths, headers, bodies and error codes) and against a stand-in server in
`dictation/hex/tests.rs`; the machine and the insertion in tests. **What is not:** no real Hex was run (so the audio, the recognition and Hex's answers beyond those the client's source lists are unproven), its endpoint
file's location on macOS and Windows is not checked on a machine with Hex, and rundr's hold-to-talk was not compared with OpenCode's app running. rundr never downloads, installs or launches Hex.

**Stories** (`app/src/stories/`; OpenCode's `apps/desktop/src/stories` is the model). `rundr --list-stories` prints the names; `rundr --story NAME [--theme dark|light] [--snap out.png] [--size 1280x800]`
draws one component alone on the neutral ground (`bg_base`) with the real tokens; every flag a scene takes works (`--script`, `--tree`, `--at`, `--scale`). 43 stories cover the components of this
document: controls (button, icon button, text input and area, switch, segmented control, keybind, tooltip, focus ring, chips, the scroller: a box that overflows and one that fits), menus and overlays (menu, toasts, the three dialog presets, the palette), status
(dots, spinner, odometer, rings, agent marks, avatars, empty / loading / failed states, theme card), the Changes view's and the Files pane's pieces (drawn from their scenes), and the four tools above. A test
(`stories::tests::every_story_draws_in_both_themes`) draws each in both themes and fails on a panic or an empty stage; the order is `app/src/stories/ORDER`, held to the list by a test and by
`scripts/check-stories.sh`. No pixel is compared: a story is for looking.

### State machines, and the toolbar's source label

Behaviour with modes or phases is one explicit state machine, one `State` enum and one pure `step` ([`docs/architecture.md`](architecture.md), "Explicit state machines", with the
list of the machines). A view reads its look off the state and never keeps a second flag beside it.

**Overlays and where the keyboard goes** (`app/src/overlay/machine.rs`): the dialogs, the palette, the keys help, the peek and the previews are the layers of one stack. Opening one records what
held the keyboard; closing it by Escape, the cross, a press outside or its Cancel gives the keyboard back to that control, or to the view's root (`host::SINK`, which takes no key) when the control
has gone from the window, never to a neighbour that would act on Enter or Space. A close that did the work (a confirm that ran its command, a send that ended) asks for nothing: the work says
where the keyboard goes. What a command of the palette or a drawn menu opens goes back to where the palette or menu was opened from. Every footer button of a dialog takes focus (Tab reaches it,
Space presses it); the one a dialog opens on is its Cancel, and Enter on it does nothing.

In a Since view (`Since agent stopped`, `Since you last looked`) the toolbar's source label is whole at 1280 and at 1000 wide: the totals (`+n −n`) move from the tree half to the
diff half, after the file index, and the tree half is as wide as the label needs (`review.rs::left_cell`), so the label is never cut to `Since stop`.
