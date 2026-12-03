# rundr design system

> Paths below are the ones the design system was written against (`app/src/views/`, `settings_page/`, `crates/features/automations-ui/`, `files/`, `change/`). The Files pane, the Automations page, the Settings page and the tools have since moved into crates (`crates/features/<id>/`, `docs/architecture.md`, "Which crate do I touch"); the tokens and widgets are `crates/rundr-ui/`. The look is the same.

rundr is a terminal app drawn in the language of OpenCode (Rune): lit, raised cards on a deeper ground, hairlines that take the theme's hue, one type voice, controls that answer the pointer. A terminal costs rows, so the
language is kept everywhere it is free and bent in the few places it is not (the terminal's ground, inset, row height: "The terminal's exceptions").

Where the code is:

| What | Where |
|---|---|
| The tokens: every colour role, border, shadow, radius, space, type role and motion | `crates/rundr-ui/src/tokens/` (`colors`, `border`, `elevation`, `radius`, `space`, `ty`, `motion`) |
| The pieces every surface is built from | `crates/rundr-ui/src/`: `card` (the raised card), `pane` (a pane's header and the seam), `rows` (the 28 pt row of the sidebars), `empty` (the composed empty card), `preview` and `tab_preview` (the tab's hover card), `skeleton`, `ring`, `buttons`, `dialog`, `scrolls`, `widgets`, `progress_row`, `theme` |
| The theme in force | `rundr_ui::theme::pal(dark)` and `kit(dark)`: OpenCode's `Pal` and the rune kit built from it, for any of the 47 themes (`settings.json`'s `color_theme`), each with a light and a dark half |
| The window | `app/src/views/` (`mod`, `titlebar`, `sidebar/`, `main_area`, `overlays`, `palette`, `tab_preview`), the pages (`settings_page/`, `crates/features/automations-ui/`, `files/`, `change/`) |
| What a feature does | `docs/window-features.md` |

The vendored `opencode-ui` (drawn menus, toasts, the ring spinner, the odometer, dialog presets, the focus ring) and `rune-kit` (buttons, fields, tabs, tree, diff) are used where they fit; rundr builds by hand only what they lack.

## Composition

```
┌ ground (bg_deep) ───────────────────────────────────────────────────────────────┐
│ sidebar 240        titlebar 44 : [≡] tabs… [+]                    [changes][files]│
│ Spaces             ┌ card (raised, r10) ─────────────┐ 8 ┌ card ───────────────┐  │
│  ▢ rundr           │ header 24 · title · ⋯ ✕          │ s │ header 24           │  │
│ Agents             ├──────────────────────────────────┤ e ├─────────────────────┤  │
│  Working 1         │ terminal  (inset 12 / 8)         │ a │ terminal            │  │
│                    │                                  │ m │                     │  │
│ Automations        └──────────────────────────────────┘   └─────────────────────┘  │
│ Settings                                                         8 from the edge  │
└──────────────────────────────────────────────────────────────────────────────────┘
```

- The **ground** (`deep`) is the window, the titlebar and the sidebar. Nothing in them is a box.
- Everything that holds content under the titlebar is a **card** (`base`, `radius::CARD` 10, `raised`): each pane of a split, the Changes, Files, Settings and Automations pages, the empty window. A card is 8 pt from the
  sidebar, the right edge and the bottom, and 8 pt (`SEAM`) from the next card. The top is the titlebar's own 44 pt, whose controls sit 8 pt in.
- What sits on a card is `layer1` and `floating` (menus, popovers, toasts, the tab card); what covers the window is `overlay` (dialogs, the palette, sheets, the peek window, the narrow drawer).
- The window is 44 pt of titlebar over cards. The grid is 4 and 8: controls are 28 high (`H_CONTROL`), small actions 24, slots 20, list rows 32.

## Tokens

Every value a design chose is in `rundr_ui::tokens`, named as OpenCode names it. A view says what a thing *is* (`radius::CARD`, `.raised(p)`, `.edge(c.border_muted)`, `motion::HOVER_FADE`), never a width, a radius, a
shadow stack, a duration or a hex of its own. `scripts/guardrails.sh tokens` counts those per file and kind (`scripts/guardrails/tokens-exceptions.txt`, only ever lowered), and `theme-tokens` bans a colour literal outside `theme.rs`
and `look.rs`. A value a view needs that is not below is added here first, with its OpenCode name.

### Colour (`tokens::Colors`, `tokens::colors(dark)`; the values are the theme in force's `Pal`)

| Token | `Pal` field | Use, and only this |
|---|---|---|
| `deep` | `bg_deep` | the window, the titlebar, the sidebar, the seams between cards |
| `base` | `bg_base` | every card, the headers inside one, the terminal's ground |
| `layer1` | `layer1` | a raised control on a card: menus, dialogs, toasts, the tab card, settings groups, the segmented track, launcher cards, an agent's activity card |
| `layer2` | `layer2` | the one active panel tab (a titlebar button that is on), a launcher card's hover, the selected segment, a skeleton bar |
| `layer3`, `layer4` | `layer3`, `q.layer4` | keycaps and progress tracks; the grey primary button |
| `hover`, `pressed`, `row_active` | the same | alpha washes: a row, tab or button under the pointer; a press and the selected row; a keyboard-lit list row |
| `border_muted`, `border`, `border_strong` | `border_muted`, `border`, `q.border_strong` | alpha hairlines at 8, 10 and 20 %, so they take the ground's hue: a rule under a header; an edge on an inner card; a hovered edge, a scroll thumb under the pointer |
| `text`, `muted`, `faint` | the same | names and the focused thing; secondary words; dim words, counts, placeholders |
| `icon`, `icon_muted`, `icon_faint` | the same | active, at-rest and disabled glyphs |
| `accent`, `interactive`, `focus` | `accent`, `interactive`, `v2.border_focus` | links and the done mark; the drop line and a gutter `+`; the keyboard ring, never a selection |
| `success`, `warning`, `danger`, `info` | the same | status dots and rings, diff counts, destructive buttons; never a header's text |
| `scrim`, `dim`, `selection`, `frost` | the same | behind a modal; behind a destructive confirm; selected text (accent at 30 %); a control floating over scrolling content |

There is no solid grey for a line: the kit's `border_weak` is mapped to `border_muted` in `theme::kit`, so the kit's own components follow the theme.

### Borders (`tokens::border`)

A rule or an edge is a 0.5 pt alpha hairline (rune snaps a border under one pixel to one: crisp at 2x and at 1x). The width and the colour are not chosen at the call site.

| Token | Width | For |
|---|---|---|
| `.edge(c)` / `HAIR` | 0.5 | an edge on an inner card (`border`), a ring on a launcher card |
| `.rule_top(c)`, `.rule_bottom(c)`, `.rule_start(c)`, `.rule_end(c)` | 0.5 on one side | a rule under a header, over a footer, beside a rail (`border_muted`), drawn in the element's own box |
| `rule_h(c)`, `rule_v(c)` | one device pixel | a rule that is an element of its own: between sidebar sections, in a settings card |
| `.line(c)` / `LINE` | 1.0 | a field's edge while it has the keyboard, a mark's outline |
| `.ring(c)` / `RING` | 1.5 | the ring of a status mark, an empty checkbox |
| `.selected(c)` / `SELECTED` | 2.0 | the chosen picture card |

### Elevation (`tokens::elevation`)

OpenCode's three stacks of four shadows (`Pal::raised`, `floating`, `overlay`), a dark and a light half. A thing that sits in the window is `raised`, what sits on it is `floating`, what covers it is `overlay`.

| Token | Dark | Light | What gets it |
|---|---|---|---|
| `raised` | 2/4 and 1/2 drops at 30 %, a 0.5 ring at 16 % white, a lit top edge at 6 % white | 2/4 at 4 %, 1/2 (spread −1) at 8 %, a 0.5 ring at 12 % black | every card, the peek's inner card, the resize pill |
| `floating` | 8/16 and 4/8, ring, lit edge | 8/16 at 4 %, 4/8 at 8 %, ring | menus, popovers, toasts, the tab card, a dragged row or tab |
| `overlay` | 16/32 and 8/16, ring, lit edge | 16/32 at 4 %, 8/16 at 8 %, ring | dialogs, the palette, sheets, the peek window, the drawer |
| `lift` | 1/2 drop, ring, lit edge | 1/1.5 drop, ring | a neutral button |
| `submit` | 1/2 drop, the submit ring, a lit top edge | 1/1.5 drop, ring, two inner washes | the primary button (the walkthrough's play) |
| `ring_in(c)`, `ring_out(c)` | a 0.5 hairline just inside, just outside the box | | an outline that is not a border |

Measured on the window: the left edge of a pane card on the dark ground is `#080808`, `#070707`, `#060606`, the ring `#242424`, then the card's `#161616`; in light `#fafafa` … `#f6f6f6`, the ring `#d6d6d6`, then `#ffffff`
(a white card on a 1.04:1 ground reads as a card only by its rim and its shadow: look at it, `scripts/look.sh shell`). A card that clips itself has no shadow, which is why a card is two elements.

### Radius (`tokens::radius`)

| Token | pt | For |
|---|---|---|
| `MARK` | 2 | a keycap, a badge, the resize pill, a scroll thumb |
| `SMALL` | 4 | a menu row, the 20 pt close, a 24 pt action, a 16 pt avatar tile, a skeleton bar |
| `CONTROL` | 6 | a button, a tab, a row, a field, a menu's surface, a wash |
| `CARD_INNER` | 8 | a toast, a launcher card, a settings group, the tab card, an inner card |
| `CARD` | 10 | a pane, the Changes, Files, Settings, Automations and empty cards, the peek |
| `POPOVER` | 12 | the palette, a list popover, a large dialog |
| `SHEET` | 16 | a sheet's top corners |
| `round(size)` | size / 2 | a dot, a ring, a pill |

Retired: 3, 3.5 (but for dots), 5, 7, 9 and 14.

### Space (`tokens::space`)

| Token | pt | For |
|---|---|---|
| `S1` … `S8` | 2, 4, 6, 8, 12, 16, 24, 32 | gaps and paddings |
| `INSET`, `SEAM` | 8, 8 | a card's distance from the window and the sidebar; the gap between two cards, which is also the resize hit area |
| `H_SLOT`, `H_SMALL`, `H_CONTROL`, `H_LIST`, `H_SEARCH`, `H_BAR` | 20, 24, 28, 32, 36, 48 | a close and a row's end slot; a small action and a terminal pane's header; every button, tab, row and field; a palette row; a list's search row; a card header that holds controls |
| `W_SIDEBAR` (`_MIN`, `_MAX`), `W_COLUMN` | 240 (136, 640), 696 | the sidebar; prose, an empty state and a settings column |
| `ICON`, `ICON_ROW` | 16, 14 | a glyph and a mark (an avatar, a program icon) in a 28 pt slot; the lead of a nested row |
| `H_LAUNCHER`, `W_EMPTY`, `TOP_EMPTY`, `W_PREVIEW`, `GAP_PREVIEW` | 41, 560, 96, 320, 8 | a launcher row, the empty column, where it starts under the card's top, the tab card and its gap |

### Type (`tokens::ty`; Inter Variable, tracking −0.04 on 13)

| Token | Size / weight / line | For |
|---|---|---|
| `UI`, `UI_MED` | 13 / 440 / 16, 13 / 530 / 16 | chrome words and secondary words; names, tab titles, header titles, buttons |
| `SECTION` | 12 / 530 / 16 | sidebar section heads, and the count after the name in the same run |
| `UI_SMALL` | 12 / 440 / 16 | captions under rows |
| `COUNT` | 11 / 530 / 16, +0.05 | counts, avatar initials, keycaps, badges |
| `BODY`, `TITLE` | 13 / 440 / 20; 15 / 530 / 20, −0.13 | the sentences and titles of a dialog or an empty state |
| `MD`, `H1`, `H2`, `CODE` | 14 / 440 / 22.4; 17 / 600 / 24; 15 / 600 / 24; 13 mono / 20 | prose, code blocks |
| `UI_TNUM`, `UI_SMALL_TNUM`, `TNUM` | `UI` and `UI_SMALL` with `'tnum' 1, 'lnum' 1` | a run that holds a number |

Every style a number is set in is tabular (`SECTION`, `COUNT`, the `*_TNUM`): a count or a time does not shift as it changes. Retired in chrome: 10.5, 11 / 440 / 12, 12 / 500 / 18, 12 / 400 / 18 and weight 700.

### Motion (`tokens::motion`)

| Token | Curve | For |
|---|---|---|
| `INSTANT` | none | a row, tab or button's hover fill, both ways |
| `HOVER_FADE`, `reveal(e)`, `conceal(e)`, `fade_group(e)` | tween 0.15 ease | what *appears* on hover or keyboard focus: a header's actions, a row's close and chevron |
| `CONTROL`, `OVERLAY`, `DISCLOSURE` | spring 0.2, 0.24, 0.3 | a state change, an open or close, layout that moves (the kit's `k.motion.*`) |
| `POPOVER`, `POPOVER_CLOSE` | spring 0.12, 0.096 | a popover or menu opening, closing (the vendored popup) |
| `PANEL`, `GLIDE` | spring 0.3, 0.26 | the sidebar and a side panel; the selected-row wash moving between rows |
| `TOAST_MOVE`, `TOAST_FADE` | tween 0.28 `(0.2,0,0,1)`, 0.16 ease-out | a toast taking its place, fading |
| `SHEET_IN`, `SHEET_OUT`, `SHEET_EASE` | 0.24 s, 0.2 s on `(0.2,0.8,0.2,1)` | a sheet sliding up, down |
| `PILL_DELAY`, `PILL_IN`, `PILL_OUT` | 0.2 s then tween 0.15 `(0.2,0.8,0.2,1)`; tween 0.11 `(0.4,0,1,1)` | the resize pill |
| `CHEVRON` | tween 0.15 `(0.4,0,0.2,1)` | a disclosure chevron turning |
| `PEEK_DELAY`, `PEEK_IN`, `PEEK_OUT` | 0.08 s, 0.18, 0.13 | the sidebar peeking from a collapsed rail |
| `TAB_PULSE` | tween 0.18 ease-out | a busy tab |
| `TAB_PREVIEW_DELAY`, `TAB_PREVIEW_SKIP` | 0.75 s, 0.5 s (counts, not curves) | how long the pointer rests on a tab before its card shows (OpenCode's `tab_preview.rs` `OPEN_DELAY`); how soon after a card closed the next tab's shows at once (`SKIP_WINDOW`) |

## Cards on a ground

- **A card** is `raised`, `radius::CARD`, filled `base` (a pane: the terminal's own ground, which is `base`). It is `INSET` from the sidebar, the right edge and the bottom of its area (`card::area`) and `SEAM` from the next card.
  **Each pane of a split is its own card.** The seam is space, not a line.
- **Two elements.** `card::raised(p)` is the card (fill, radius, shadows; the key and the size are the caller's) and holds one child, `card::clipped(content)`, which cuts the content to the corners. A card that clipped itself would have no
  shadow, because `clip_rounded` clips "this element and its descendants". A card that flies (a pane, the peek: `matched_crop`) holds its content unclipped instead: a clip inside a flight takes the flight's landed rectangle and hides the
  header while it flies. The card then flies as a second matched element beside its content on the same spring.
- **No bands.** A header, a peek bar, a toolbar or a footer has the card's own fill and a 0.5 pt rule against the content (`.rule_bottom(border_muted)`, `.rule_top(border_muted)`), never a grey of its own.
- **Light.** The card is `#fff` on `#fafafa`; the rim (a 0.5 ring at 12 %) and the drops at 4 and 8 % are what make it one.
- **Overlays** keep `floating` and `overlay`; the peek is an `overlay` window on the `deep` ground with a `raised` card inside it, 8 pt in.

## Pane chrome and seams

**The header** (`rundr_ui::pane::header`, built by `views/main_area.rs`) is on every pane, single or split, 24 pt (`H_SMALL`) high, on the card's own fill with a 0.5 pt `border_muted` rule under it (key `header-<pane>`).

| Part | Anatomy |
|---|---|
| Lead (`lead-<pane>`) | the program or agent mark, 16 pt (`ICON`); the grip (two rows of three 2 pt dots, `grip-<pane>`) takes its place while the pointer is in the header and while the pane is dragged. The header drags the pane |
| Title (`title-<pane>`) | the terminal's own title, else the name the core knows it by, else its program. `UI_MED` 13/530 in `text` on the focused pane, `UI` 13/440 in `faint` on the others; it fades out at the cut (`truncate_fade`) |
| Held message strip (`header-mark-<pane>`) | while an automation holds a message for the agent (wait mode: nothing was typed): a 7×7 `warning` dot and the words ("An automation has a message for this agent") in `muted`, always shown, then the small text buttons Send, Edit and Discard (`held-send-<pane>`, `held-edit-<pane>`, `held-discard-<pane>`) |
| Actions (`zoom-`, `split-`, `menu-`, `close-<pane>`; the dictation's `dictate-mic`) | 24 pt ghost icon buttons. Close is always visible. Zoom, split right, the pane menu (⋯) and the mic **fade in on `HOVER_FADE`** while the pointer or the keyboard is in the header (`motion::reveal` over `fade_group`); a recording that is on stays in view |
| Context menu | a right-click on the header, and ⋯, open the pane's menu (`menus::pane_at`, `pane_under`): Split right, Split down, Zoom pane / Show all panes, Close pane, each acting on **that** pane whichever has the keyboard. The same commands have their keys (`pane.split`, `pane.zoom`, `pane.close`), the palette and the terminal's own context menu, so nothing is reachable only by hover |

**Focus.** The focused pane is told by its title (weight and ink), not by a border or a band. While the keyboard put focus in a split, the focused card also carries OpenCode's keyboard ring: 2 pt `focus`, inset in the card's
corners (`focus_visible_within_ring`; a click does not draw it). A single pane has no ring.

**The seam** (`rundr_ui::pane::seam`, key `divider-<container>-<n>`): `SEAM` (8 pt) of the ground between two cards, nothing drawn in it at rest. The pointer over it is a resize cursor (`ResizeColumn` for cards side by side, `ResizeRow` one over the
other). After resting 0.2 s OpenCode's resize pill fades in on it (4 by 40, `radius::MARK`, `icon_muted`, `raised`; `PILL_IN` 0.15 s, out in `PILL_OUT` 0.11 s; `seam-pill`); while the seam is dragged the pill is `icon` and a 2 pt `focus` line runs along
it. The drag resizes the two siblings as before (`geometry::resize_pair`), the keyboard's resize is unchanged, and a split whose container is not resizable has neither cursor nor pill. Every fade settles: an idle window draws no frame
(`app/tests/all/slow/idle.rs`).

## Density and one type voice

- **One voice.** Chrome text, the words under the sidebar, the titlebar and a pane's header, is set in four styles only: `UI` 13/440/16, `UI_MED` 13/530/16, `SECTION` 12/530/16 and `COUNT` 11/530/16. A fifth is a defect to look for
  (`scripts/look.sh shell`, dark and light). Dialogs and empty states add `BODY` and `TITLE`; pages add `UI_SMALL` and prose.
- **Density.** At rest the sidebar carries at most about 1.7 visible text runs per 100 × 100 pt (OpenCode's is 1.0–1.25; rundr's was 2.75), and a pane header at most one text run and one control (OpenCode's panel header: 2.64 and 0.99).
  What is not needed at rest is hover-only (below).
- **Names fade, sentences end in an ellipsis.** A single-line name, title, label, subject or file name that is cut fades out over 1.5 em (`truncate_fade`, OpenCode's eased 16-stop mask); a path in a crumb is cut in the middle (`elide_middle`); a
  sentence (a description, a reason, the first line of a message) keeps `…`.
- **One mark size.** An avatar tile, a program icon and a status mark's slot are 16 pt (`ICON`); rows of a nested level take the 14 pt branch glyph (`ICON_ROW`); a status is a 7×7 dot or the 14 pt ring spinner, in a 20 pt slot.
- **Numbers are tabular** (`ty`, above).
- **Loading is skeletons.** A list that is loading shows `rundr_ui::skeleton` rows (bars 8 high, `radius::SMALL`, `layer2`, 56/38/66/46/30/52 % wide); never a sentence or a spinner in a list body. A busy header has the one ring spinner
  (`views::spinner`, 14 pt, `icon_muted`).
- **One focus ring**: 2 pt `focus`, outside a control with room round it (`focus_default`, the view's default) or inside a row, tab or card that clips (`focus_inset`); the colour is the theme's `Pal::v2.border_focus`; it is keyboard-only and never a selection.
- **Keycaps** in tooltips: a control that has a key says its label, then its keys as `Keybind` caps (`views::tip_keys`).
- **Cursors**: the arrow on every control (rune's default); a resize cursor on a seam and a divider; grab on a pane's header and while a pane or row is lifted; the I-beam on text; the pointing hand only on a picture card and on a link-like jump in a
  diff.

## Components

### Titlebar (44; controls 28 at y 8)

The kit's `WindowTitlebar` and `TabStrip`: the sidebar's toggle, the tabs, `+` (new tab), then at the trailing edge **Changes** and **Files** as 28×28 ghost icon buttons (`titlebar-changes`, `titlebar-files`), 8 pt from the window's edge. They are
always there (on the empty window there is nothing to open, so they are not drawn), with a tooltip of the label and the key (`Open changes`, `Open files`); while their view is in front a button is **on**: its glyph `icon` on the `layer2` fill the
active panel tab has, and pressing it shows that tab. For a space on another machine Files is there and off, with the reason in its tooltip. The band is a window drag region; a double press zooms.

### Tabs

The kit tab: 28 high, `radius::CONTROL`, padding 6, gap 6, a 16 pt avatar and a `UI_MED` title that fades at the cut; the selected tab is opaque `layer2`, the others clear, a hover is a `hover` wash. The end slot (20×20) is the status
(the ring spinner working, a 7×7 dot for needs-you or unread); on hover the × replaces it. Separators are 1.5×12 `layer2` between unselected neighbours. Tabs share the strip from 224 pt down to 28 and then scroll with 24 pt edge fades and a
`tabs-all` menu button. **The hover card** (`rundr_ui::preview`, the machine `rundr_ui::tab_preview`): resting `TAB_PREVIEW_DELAY` (0.75 s) on a real tab shows a `floating` `layer1` `CARD_INNER` card 8 pt under it, at most 320 wide: the space's
name, the tab's title and a line per pane. It is never a target, draws no transition, goes on any key, press, menu or drag, and a window with a card up draws nothing more. The Changes and Files tabs have tooltips, not cards.

### Sidebar (240; 136 to 640; under 136 a 52 pt rail)

- **Top strip** (44): the toggle, 28×28, at its end.
- **Sections**: a 28 pt head (`SECTION` `muted`, its count in the same run) with its one action (`+`, sort) as a 20×20 ghost shown on hover; sections are separated by a 0.5 pt `border_muted` rule inset 8.
- **Row** (`rundr_ui::rows::Row`): 28 high, `radius::CONTROL`, padding 8, gap 8; a 16 pt lead (the space's avatar, a program icon, or the branch glyph on a nested worktree); the name `UI` (`UI_MED` in `text` on the shown row, `muted`
  otherwise) that fades at the cut, then the program or what an agent does as a faint span in the same run **and nothing else** (the row is a name and a faint program); and ONE trailing mark in a 20 pt slot: an agent's state (a danger dot for
  needs-you, the ring spinner working, an accent dot done), else an automation's waiting clock, else the ahead/behind count (`↑3`). The where-words, request, age, "asleep" and "Not connected" are the row's tooltip; the change chip, the age and the
  head's actions are revealed on hover.
- **Selection** is one `pressed` wash per list that glides between rows on `GLIDE` and lands at once when the list itself changes.
- **Agent activity**: a disclosure chevron (hover/focus, and while open) unfolds a `layer1` `CARD_INNER` card of 24 pt `UI` `muted` rows (the last activity and sub-agents).
- **Avatar**: a 16 pt tile, `radius::SMALL`, the space's colour (`Pal::avatars`, herdr's six hue names map onto six of them) with its initial in `COUNT`; black or white by whichever reads 4.5:1.
- **Footer**: Automations, Settings and Add machine as three 28 pt rows after a 0.5 pt rule. **Collapsed rail**: a 28×28 `rows::cell` per space with its avatar and a top-end dot; the pointer on the rail's edge (a 15 pt corridor) peeks the
  sidebar after 0.08 s (`PEEK_*`). With nothing to show a list shows nothing: the empty window's card says it.

### Empty window and new tab

The card (`rundr_ui::empty`): a column at most 560 wide starting 96 pt under the card's top, a faint 56 pt mark at 10 %, a `TITLE`, one `BODY` `muted` sentence and launcher rows (41 high, padding 14, gap 16, `layer1`, a 0.5 `edge`, `layer2` on hover,
a 16 pt `icon_muted` glyph, the title `UI`, the detail `UI` `muted` fading, the keys as caps). Each launcher is a real command: no spaces: New space, Add machine, Automations; a space with no tab: New terminal, Open changes, Open files, New space,
Automations. There is no filled button. An empty pane (a terminal attaching) is the mark and one faint line, sitting high.

### Peek

An `overlay` window on the `deep` ground, `radius::CARD`, padding 8, holding a `raised` `radius::CARD` card with a live terminal under a 36 pt header on the card's fill with a 0.5 pt rule (program icon 16, the name `UI_MED`, a 7×7 state dot and its word, "from
parent" faded; Keep and ×). It flies from its pane and back (`matched`).

### Palette, menus, dialogs, toasts

- **Palette** (`opencode-ui`'s list look): a `POPOVER` `layer1` surface under the window's top, a 36 pt search row over a half-point rule, group heads, 32 pt rows 2 apart with the lit row's one-line sentence muted and the keys as caps at the end.
- **Menus** are drawn on every platform by `opencode-ui`'s popup (`Rundr::context_menu`, `next_menu`): `floating`, `CONTROL` surface, `SMALL` rows; destructive rows `danger`.
- **Dialogs** are `DialogSize` presets (`rundr_ui::dialog`): Normal 480 wide on `layer1`, Large 680 on `base` with `POPOVER` corners, Tall; `overlay`; a `TITLE`, a ghost button for what leaves things as they were and the one filled
  button naming what it does; under 768 pt each is a sheet (`SHEET` top corners). The add-machine dialog's hosts are 32 pt list rows (`UI_MED` host, `UI` `faint` address) that show skeleton rows while the ssh config is read.
- **Toasts** are `opencode-ui`'s stack (at most 3, `floating`, `CARD_INNER`), with "Copy details" on a failure.

### Buttons, keycaps, tooltips

Every button is 28 high (`H_CONTROL`), icon buttons 28×28 (24 in a header or a bar), `CONTROL` radius; a ghost button is clear with a `hover` wash; the filled primary is `layer4` with `lift`; a destructive confirm is `danger`. A keycap is 14 high,
`radius::MARK`, `layer3`, `COUNT` caps, gap 2. Every icon button has a tooltip (`views::tip`, `tip_keys`).

### Pages in cards

Settings, Automations, Files and the Changes view are cards (`card::area` + `card::raised`) with a header of `H_BAR` (48) that holds controls, a 0.5 pt rule under it and a content column at most `W_COLUMN` (696; 720 for Settings) wide. Settings groups are
`layer1` `CARD_INNER` cards with a 0.5 `border_muted` rule between rows (a row at least 48 high); controls are the kit's. The Changes view is the same card under the same tokens, drawn with OpenCode's `opencode-ui` and `opencode-code-view`; its code view keeps its own greys (the diff's gutters and tints),
which are the diff's, not chrome.

## Motion policy

1. **Fills are instant, what appears fades.** The root carries `hover_motion_within(INSTANT, INSTANT)`: a row, tab, button or menu fill under the pointer switches at once, both ways. Anything *revealed* by the pointer or the keyboard is
   `motion::reveal` (or `conceal` for the mark that gives its place), a 0.15 s ease; nothing else sets a hover motion.
2. **Springs.** State change `CONTROL` (0.2), open and close `OVERLAY` (0.24), layout that moves `DISCLOSURE` (0.3): the sidebar and its lists, the pane frames and the cards flying as a pane splits, closes, moves or zooms (`matched` +
   `matched_crop`). The selected-row wash is `GLIDE`. A modal enters scaled from 0.96 with a fade on `OVERLAY`; a screen replacing another uses a 1.5 pt blur and a fade.
3. **The pill** waits 0.2 s, fades in 0.15 s and out in 0.11 s.
4. **Everything settles.** No motion keeps the window drawing once it has landed: an idle window draws no frames (`app/tests/all/slow/idle.rs`). **Reduce Motion** is rune's: transitions become fades and layout springs land at
   once; nothing here bypasses it (no hand-run timers for movement).
5. **A terminal's grid changes once.** While a pane's frame flies, `matched_crop` draws it at its landed size cropped to the moving rect; the grid is fitted once to the landed size and the program gets one SIGWINCH.

## What is hover-only

On `HOVER_FADE`, shown by the pointer or the keyboard being in the group: a pane header's zoom, split, ⋯, the automation's words and the dictation mic; a tab's ×; a sidebar head's `+` and sort; a space row's change chip; an agent row's age and
chevron; the seam's resize pill (after 0.2 s). **What moved to a tooltip or a menu**: the words "Open changes" and "Open files" (the buttons' tooltips and the palette), the "Needs you" pill (the dot), "asleep" and "Not connected" (the machine
head's dot), ahead and behind in words and the request line (the row's tooltip and menu), placeholder sentences (the empty card). **Never hover-only**: close on a pane, a recording that is on, a warning dot for a message waiting on a terminal.

## The terminal's exceptions

A terminal app pays for chrome in rows, so the language bends where it would cost them:

| Where OpenCode differs | rundr |
|---|---|
| Ground | the terminal is on `base` like the card, selection 25 % (dark) / 20 % (light) of the accent; its 16 ANSI colours are rundr's own and do not follow the theme |
| Inset | 12 pt across, 8 pt down (`terminal_padding`, Settings › Terminal › Padding); OpenCode's 14 / 12 would cost a column and half a row more. Stored settings keep their own value |
| Header | 24 pt on every pane: OpenCode's 48 pt panel bar over a terminal is 3.6 rows; 24 is one and a bit |
| Row height | 1.15 × the font's ascent + descent (herdr-app's, rundr's own, 19.5 pt at 13 pt) by default; Settings › Terminal › **Line height**: Comfortable 1.15, Compact 1.05, Tight 1.0 (OpenCode's cell is the ascent + descent) |
| Text size | the person's font size (13 default), not the 14 of OpenCode's terminal |
| Scroll | the terminal's own scrollback and its 8 pt gutter overlay |
| Panels | panes stay a tiling tree of cards; no 800 pt side panel, no 696 pt column in a terminal |
| Selection, find | the terminal's own washes (`look::terminal_theme_of`) |

The grid size is told to the program once when the view first fills its card and again only when the card's size or the inset or the font change (`crates/rundr-term/tests/all/element.rs`).

## Themes

Every one of the 47 themes works in its light and dark half: every text role is held to a least contrast on every surface it is drawn on, computed from the tokens (`scripts/guardrails/contrast.mjs`: body 4.5:1, muted 3:1, faint 2:1 and a code view's line number 3:1, accent 4.5:1, status 3:1, the diff inks on their washes, a search hit's wash told from its surface by 1.25:1, the hairlines 1.04 and 1.06:1); the shortfalls that remain are the ratchet `scripts/guardrails/contrast-exceptions.txt`, which only shrinks. The ground,
card, hairlines and elevation come from each theme's own `Pal`; the cards of a light theme are told by rim and shadow. Scenes take `--theme dark`, `light`, `<id>`, `<id>:light` or `<id>:dark`.

## Rules

1. **Tokens only** (above). No colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`; no border, radius, shadow or duration at a call site. The raw numbers left in views are layout metrics.
2. **Kit components first.** Build by hand only what the kit lacks; when a kit component fits and rundr has its own, delete rundr's. A visual piece that two features need lives in `rundr-ui`, not in each.
3. **One accent per screen.** `ButtonVariant::Contrast` marks the one thing a screen asks of the person; `Danger` is for a destructive confirmation and names the action. Status colours are states, not actions and never a header's text.
4. **Fills are instant; what appears fades; nothing else sets a hover motion** (Motion policy).
5. **Floating surfaces are raised, not outlined.** A 1 pt border is not elevation.
6. **Every icon button has a tooltip**: its label and, where the live keymap binds the command, its keys as caps. A button whose key acts on something else than its target shows the label only.
7. **Copy.** Sentence case; proper nouns keep their capitals; one character for an ellipsis, `…`, for progress and for choices that open a further step; the action's name on a confirm button, never "OK".
8. **Menus are drawn** on every platform (`opencode-ui`'s popup), never rune's pop-up menu.
9. **State machines.** Behaviour with phases is one `enum State` and one `step` (`docs/architecture.md`).
10. **Verify by looking**, in light and dark, headless (below): `scripts/look.sh`. There is no test of how the window looks; do not add one.

## Verification

Scenes are synthetic states in `app/src/scenes/`: they build the model, the core's records and the terminal contents from fixed values, so they need no core. `--scene` starts the window from one; nothing is written outside `$RUNDR_HOME`.
The scenes and the stories are grouped into areas (`app/src/scenes/areas.rs`), and `scripts/look.sh` renders an area, everything, or what `git diff` touched, dark and light, headless:

```sh
scripts/look.sh shell                  # an area: shell, changes, walkthrough, diagrams, files, settings, automations, dialogs, tools, terminal (--areas)
scripts/look.sh --changed --size 1000x640 --theme light
scripts/look.sh --all                  # every scene and story
# One by hand:
export RUNDR_HOME=$(mktemp -d /var/tmp/rundr-home.XXXX) RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1
target/debug/rundr --scene split --theme light --size 1280x800 --at 2 --snap /var/tmp/split-light.png --tree /var/tmp/split-light.json
# Scripted input: the pointer, a press, a key, at times of the app's own (virtual) clock.
target/debug/rundr --scene split --script ev.json --snap out.png --tree out.json --size 1280x800 --at 1.0
```

A script is `[{"t":0.3,"type":"move","key":"header-p2"}, {"t":0.9,"type":"tap","key":"menu-p2"}, …]`; `--tree` writes every element's key, path, rect, fill, radius, shadows, text and text style; `--snap` writes the frame
at `--at`; `rune:` lines on stderr give the animating and at-rest frame counts and the terminals' grid changes.

Checks: `scripts/test.sh fast` while working, `scripts/test.sh gate` before a push (the tests with a fresh `TMPDIR` and the leak check, the guardrails, their self-tests, clippy), `scripts/vendor-opencode.sh --check` when
`vendor/opencode/` changed. Tests are for harm, loss and silent wrong answers (`docs/architecture.md`, "Testing"); the look of a window is looked at.

**Crisp at scale 1.** A Mac without a Retina display draws at scale 1, where a stroke off whole pixels is a soft grey line. Terminal text is thickened like rune's own text (macOS only; `terminal_smoothing`), icons have strokes on half units
(`app/src/icons.rs` carries the app's own drawing of those rune draws soft), and surfaces the window centres have whole-point margins. Borders under one pixel are drawn as one (`HAIR`).
