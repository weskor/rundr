# rundr design system

> Paths below are the ones the design system was written against (`app/src/views/`, `settings_page/`, `crates/features/automations-ui/`, `files/`, `change/`). The Files pane, the Automations page, the Settings page and the tools have since moved into crates (`crates/features/<id>/`, `docs/architecture.md`, "Which crate do I touch"); the tokens and widgets are `crates/rundr-ui/`. The look is the same.

rundr is a terminal app drawn in the language of OpenCode (Rune): lit, raised cards on a deeper ground, hairlines that take the theme's hue, one type voice, controls that answer the pointer. A terminal costs rows, so the
language is kept everywhere it is free and bent in the few places it is not (the terminal's ground, inset, row height: "The terminal's exceptions").

Where the code is:

| What | Where |
|---|---|
| The tokens: every colour role, border, shadow, radius, space, type role and motion | `crates/rundr-ui/src/tokens/` (`colors`, `border`, `elevation`, `radius`, `space`, `ty`, `motion`) |
| The pieces every surface is built from | `crates/rundr-ui/src/`: `card` (the raised card), `pane` (a pane's header and the seam), `rows` (the 28 pt row of the sidebars), `empty` (the composed empty card), `agent_mark` (an agent's state), `problem` (a failure and a wait), `page` (a page's header and its split), `command` (a command to run), `when` (a time), `preview` and `tab_preview` (the tab's hover card), `skeleton`, `ring`, `buttons`, `dialog`, `scrolls`, `widgets`, `progress_row`, `theme` |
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

Every value a design chose is in `rundr_ui::tokens`, named as OpenCode names it. A view says what a thing *is* (`radius::CARD`, `.raised(p)`, `.edge(c.border)`, `motion::HOVER_FADE`), never a width, a radius, a
shadow stack, a duration or a hex of its own. `scripts/guardrails.sh tokens` counts those per file and kind (`scripts/guardrails/tokens-exceptions.txt`, only ever lowered), and `theme-tokens` bans a colour literal outside `theme.rs`
and `look.rs`. A value a view needs that is not below is added here first, with its OpenCode name.

### Colour (`tokens::Colors`, `tokens::colors(dark)`; the values are the theme in force's `Pal`)

| Token | `Pal` field | Use, and only this |
|---|---|---|
| `deep` | `bg_deep` | the window, the titlebar, the sidebar, the seams between cards |
| `base` | `bg_base` | every card, the headers inside one, the terminal's ground |
| `layer1` | `layer1` | a raised control on a card: menus, dialogs, toasts, the tab card, settings groups, the segmented track, launcher cards, an agent's activity card |
| `layer2` | `layer2` | the one active panel tab (a titlebar button that is on), a launcher card's hover, the selected segment in light (`rundr_settings::rows::pick_kit`: in dark it is `base`, as the kit draws it), a skeleton bar |
| `layer3`, `layer4` | `layer3`, `q.layer4` | keycaps and progress tracks; the grey primary button |
| `hover`, `pressed`, `row_active` | the same; `pressed` made stronger in `theme::pal` where a theme's is too near its `hover` (`tokens::selected_wash`) | alpha washes: a row, tab or button under the pointer; a press and the selected row; a keyboard-lit list row. **Hover is not selection**: laid over `base`, `deep` and `layer1`, `pressed` is at least 1.15 times `hover` in contrast in every theme (a test holds it), the selected row's name is `UI_MED` in `text`, and a selected row under the pointer takes no second wash (`rows::Row`), so two lit rows never look alike |
| `border_muted`, `border`, `border_strong` | `border_muted`, `border`, `q.border_strong` | alpha hairlines at 8, 10 and 20 %, so they take the ground's hue: a divider inside a list, an inner card's ring; a header's rule, a seam, an edge on a chip or a code block; a hovered edge, a scroll thumb under the pointer ("What gets a rule", below) |
| `text`, `muted`, `faint` | the same, made readable in `theme::pal` | `text` is the thing itself; `muted` is what a person needs to read about it (a count or a status they act on, a path, a second line); `faint` is what may be skipped (a placeholder, a separator, a caption under a row). All three are words: **4.5:1 on `base` and on `deep` in every theme**, in that order, each 1.15 times the next where `text` leaves room |
| `icon`, `icon_muted`, `icon_faint` | the same | active, at-rest and disabled glyphs |
| `accent`, `interactive`, `focus` | `accent`, `interactive`, `v2.border_focus` | the theme's own hue as a dot, a ring, an icon or a fill: the unread dot and the done check (**done, of an agent or of reading, is the accent check and nothing else**); the drop line and a gutter `+`; the keyboard ring, never a selection. Words in these hues: the text forms below |
| `success`, `warning`, `danger`, `info` | the same | the theme's own hue as a ring, an icon, a bar or a fill (`success` is **"passed"**: a check that ran, a `+`, an arc of progress; never "done"); never a header's text and never words (the text forms below). `warning` is for what the person is to look at again: a file *Updated* since it was viewed, a note's *Code changed since*, an agent that needs them; a caveat that only says what a figure leaves out ("Whitespace hidden", "Uncommitted", "N test files hidden") is `icon_muted` with `muted` words. A state is `agent_mark`, never a hue on a dot |
| `success_text`, `warning_text`, `danger_text`, `info_text`, `accent_text`, `interactive_text` | the hue above moved toward `text` | WORDS in that hue: a `+12` count, "Live", an error line, a link. 4.5:1 on `base` and on `deep` in every theme; on `layer1`, `layer2` or a wash, `Colors::words_on(Hue, Surface, Ground)`. **A word is never drawn in `success`, `warning`, `danger`, `info`, `accent` or `interactive`** (the `leftovers` guardrail counts every call that does, `word-hue`, and only lets the number fall; the danger button's label is the words form too). The kit's own `text_accent` stays the theme's hue: it makes the selection wash, a selected row and a link's underline, which are not words |
| `scrim`, `dim`, `selection`, `frost` | the same | behind a modal; behind a destructive confirm; selected text (accent at 30 %); a control floating over scrolling content |

**Words are 4.5:1.** Where a theme's palette becomes rundr's roles (`theme::pal` and `theme::kit`; `crates/rundr-ui/src/tokens/colors.rs`), one function, `tokens::ensure(ink, on, ratio, toward)`, moves an ink toward the theme's `text` by the
least amount that reaches the ratio on `on` (the ink itself when it already does). It makes `text`, `muted` and `faint` reach 4.5:1 on `base` and on `deep` in all 47 themes and both halves, and gives each hue a second role for words. The hue and its
text form are two roles so that a caller names what it draws: a dot, a ring, an icon, a bar, a fill, an edge take `success`; a `+12` takes `success_text`. `faint` is words too (rundr writes real things in it: a placeholder, a caption), so it
is held to 4.5:1 like the others; what keeps it faint is its place in the order, not a lower ratio. The three stay in order and at least 1.15 times apart wherever `text` leaves room for it (asserted by `tokens::colors::tests`, which prints the
halves where it does not); **a count is `muted`, never `faint`** (the side strip's, the Changes bar's), and so is a status a person acts on. In a few themes the author's `faint` was under 4.5:1 and moved darker (light halves most), so `faint` can sit nearer the author's `muted` than the
author meant: that is the price of reading it.

**On a wash there is one dim ink, and the piece chooses it.** `muted` and `faint` are for words directly on `base` or `deep`; if any ancestor up to the card has a `layer1`/`layer2` fill or a hover/pressed/lit wash, the dim ink is `muted_on(that surface, what it is over)`, and nothing is `faint` there. `colors().muted_on(Surface, Ground)` is `muted` moved toward `text` the least it must to read 4.5:1 on THAT surface (`Surface::Hover | Pressed | Lit | Layer1 | Layer2`, laid over `Ground::Base | Deep | Layer1`), never brighter than `text`, and at most `text` over 1.15 where `text` leaves room; there is no second wash ink (what would have been `faint` on a wash is `muted_on` too). Where `text` itself is under 4.5:1 on a wash (one-dark and solarized dark on a pressed or lit row over `layer1`: 4.44 and 4.48) the ink is `text` and nothing reads better; the test lists those.
**A shared piece knows its surface, a caller does not choose for it.** A piece takes `tokens::On` (the plain card, `On::Card`, is its default; `On::LAYER1`, `HOVER`, `PRESSED`, `LIT` the others) and draws its dim words with `Colors::dim(on)`: `rows::Row` (a selected row's detail and count, a quiet row's name: `Row::ground`), `preview`, the confirm and prompt bodies, `widgets::key_line` and `key_alternatives`, `problem::Failed` and `Waiting` (`.on(..)`), `page::Header` (`.on(..)`), `send_line::line_on`, the palette's lit description, and `command_block`, whose fill is one layer up from its surface (`layer2` on a dialog's `layer1`, which otherwise has no fill left). A new piece that sets words on anything but `base` or `deep` takes an `On` the same way.

There is no solid grey for a line: the kit's `border_weak` is mapped to `border_muted` in `theme::kit`, so the kit's own components follow the theme.

### Borders (`tokens::border`)

A rule is a border of rune's, in an alpha token of the theme: `border_sides` + `border_layout`, as OpenCode's `rune::rule` is. rune snaps a border's width to whole device pixels as Chromium snaps a CSS border (a width under one pixel is one pixel, above that it floors), so a 0.5 pt rule is one crisp pixel at 1x, 1.25x, 1.5x and 2x and a 1 pt rule is one pixel up to 1.5x and two at 2x. The width and the colour are not chosen at the call site; the weights are two, 0.5 and 1.

| Token | Width | For |
|---|---|---|
| `.edge(c)` / `HAIR` | 0.5 | an edge on a chip, a badge, a code block, a launcher row (`border`) |
| `.rule_top(c)`, `.rule_bottom(c)`, `.rule_start(c)`, `.rule_end(c)`, `.rule_cell(c)` | 0.5 on one side (a table cell's end and bottom) | a rule under a pane's header or a strip (`border`), over a footer (`border_muted`), between the rows of an inner card (`border`), drawn in the element's own box |
| `rule_h(c)`, `rule_v(c)` | one device pixel | a 0.5 rule that is an element of its own: under a strip, between the rows of a card, between sidebar sections |
| `line_top(e, c)`, `line_bottom(e, c)`, `line_start(e, c)`, `line_end(e, c)` | 1.0 on one side | the rule under a toolbar and under a file's header, and the inner edge of a sidebar column (`border`), drawn in the element's own box (`border_layout`: it takes its room from the contents) |
| `line_h(c)`, `line_v(c)` | 1.0 | a 1 pt rule that is an element of its own: a divider between sidebar sections (`border_muted`), a Play pane's divider, the line along a seam that is dragged (`focus`) |
| `.line(c)` / `LINE` | 1.0 all round | a field's edge while it has the keyboard, a mark's outline |
| `.ring(c)` / `RING` | 1.5 | the ring of a status mark, an empty checkbox |
| `.selected(c)` / `SELECTED` | 2.0 | the chosen picture card |
| `ring_in(c)`, `ring_out(c)` (`tokens::elevation`) | a 0.5 pt shadow just inside, just outside the box | the outline of an inner card (`ring_in(border_muted)`), of a control group and a button's face (`ring_out(border)`, `ring_out(border_strong)`): a ring is not a rule, and at 1x it has half coverage, as Chromium draws a box-shadow |

**What gets a rule** (OpenCode's, each read from its source):

1. **A card is raised by ground and elevation, never by a border.** Panes, the Changes, Files, Settings and Automations cards, the side card, dialogs, menus and toasts take `raised`, `floating` or `overlay`, whose ring is part of the recipe. A card has no `edge`.
2. **An inner card on a card** (a Settings group, an Overview section, an Automations banner or code card) is `layer1` under `ring_in(border_muted)`, its rows parted by a 0.5 `border` rule inset as their words are. A control group (a segmented switch) is `layer1` under `ring_out(border)`, the half that is on is `bg_base` under `ring_out(border_strong)`. A chip, a badge, a code block and a launcher row take a 0.5 `edge(border)`.
3. **A header or a strip that holds controls has a rule under it**: 0.5 `border` for a pane's header, the side strip, the Files strip; 1 pt `border` inside the 48 of a toolbar (the Changes bar) and under a file's header (and over the next file's). A footer under a list that scrolls has a 0.5 `border_muted` rule over it.
4. **Two regions side by side that scroll on their own are parted by a 1 pt `border` rule down the inner edge of the sidebar one**, the full height from under the strip, inside its box (the review tree, the Files tree, the Walkthrough's steps, the Automations list). The tree's rows stand 8 pt from the column's start and 14 from its end, as OpenCode's Pierre tree (8 and the bar's 6 pt gutter: `TREE_GUTTER`); the steps and the Automations list are not that tree, and keep the scroller's own gutter. The resize handle lies over it (the pill, after the pointer has rested) and draws no line of its own. Two cards parted by the window's ground (panes, the side region) need none.
5. **A divider inside a list or a menu is `border_muted`**: 0.5 in a popover or a menu, 1 pt between sidebar sections, inset 8.
6. **Rows are parted by space, not rules, and a selected row is a wash** (`pressed`), never a border.
7. **Focus is the keyboard ring** (2 pt `focus`, outside or inset), or a 1 pt `focus` line on a field that has the keyboard; never a selection.
8. **A rule is a border, not a fill, and its width and ink are the token's.** The `tokens` guardrail fails a fill 0.5 or 1 pt thin and full-width or full-height (a fill snaps its two edges to the pixel grid one by one, and a 0.5 pt one that lands on a half pixel at 1x is not drawn), `rune::rule(`, `.hairline(` and a rule or an edge drawn in a text, icon or fill colour.

### Elevation (`tokens::elevation`)

OpenCode's three stacks of four shadows (`Pal::raised`, `floating`, `overlay`), a dark and a light half. A thing that sits in the window is `raised`, what sits on it is `floating`, what covers it is `overlay`.

| Token | Dark | Light | What gets it |
|---|---|---|---|
| `raised` | 2/4 and 1/2 drops at 30 %, a 0.5 ring at 16 % white, a lit top edge at 6 % white | 2/4 at 4 %, 1/2 (spread −1) at 8 %, a 0.5 ring at 12 % black | every card, the peek's inner card |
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
| `MARK` | 2 | a badge, a scroll thumb |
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
| `TREE_GUTTER` | 6 | a file tree's bar gutter at its end, kept whether or not the rows overflow; the rows stand `INSET` + this (14) from the column's end and `INSET` from its start |
| `H_SLOT`, `H_SMALL`, `H_CONTROL`, `H_LIST`, `H_SEARCH`, `H_BAR` | 20, 24, 28, 32, 36, 48 | a close and a row's end slot; a small action and a terminal pane's header; every button, tab, row and field; a palette row; a list's search row; a card header that holds controls |
| `W_SIDEBAR` (`_MIN`, `_MAX`), `W_COLUMN` | 240 (136, 640), 696 | the sidebar; prose, an empty state and a settings column |
| `ICON`, `ICON_ROW` | 16, 14 | a glyph and a mark (an avatar, a program icon) in a 28 pt slot; the lead of a nested row |
| `H_LAUNCHER`, `W_EMPTY`, `TOP_EMPTY`, `W_PREVIEW`, `GAP_PREVIEW` | 41, 560, 96, 320, 8 | a launcher row, the empty column, where it starts under the card's top, the tab card and its gap |

### Type (`tokens::ty`; Inter Variable, tracking −0.04 on 13)

Sixteen roles and two tabular variants, three weights of our own (440 and 530 in chrome, 600 in headings; the census sees 420 and 500 too, which are the dependencies' below). **A text is a role: no size, weight, line height, tracking or feature string is set outside `tokens::ty`** (the `tokens` guardrail's `type` kind counts them; none is left). A row's or a control's height is its own (`.h(..)`, a row token), never its text's line height: where a text is taller than its row, the row is wrong.

| Token | Size / weight / line | For |
|---|---|---|
| `UI`, `UI_MED` | 13 / 440 / 16, 13 / 530 / 16 | chrome words and secondary words; names, tab titles, header titles, buttons, paths |
| `BODY`, `BODY_MED` | 13 / 440 / 20, 13 / 530 / 20 (OpenCode's) | the sentences of a dialog, a page, an empty state, a card; the kit's `ui` |
| `UI_SMALL` | 12 / 440 / 16 | one line under a name, a status, a crumb |
| `NOTE` | 12 / 440 / 18 | a hint, an explanation or a caption that wraps; the kit's `text_xsmall` |
| `SECTION` | 12 / 530 / 16 | sidebar section heads, a group's name, a small label, the count after a name |
| `SMALL` | 11 / 440 / 16, +0.05 | adds and removes, a chip's words, a step's figures, a caption in a card |
| `COUNT` | 11 / 530 / 16, +0.05 | status letters, counts, avatar initials, keycaps, badges |
| `TITLE` | 15 / 530 / 20, −0.13 | a dialog's title, the empty card's title, an item's title on a page |
| `MD`, `H1`, `H2` | 14 / 440 / 22.4; 17 / 600 / 24; 15 / 600 / 24 | prose and its headings |
| `CODE`, `MONO`, `MONO_NODE` | 13 mono / 440 / 20; 12 mono / 440 / 16; 13 mono / 440 / 16 | code blocks and the diff; a path, a hash, a signature, a short piece of code in chrome; a node's name in a drawn diagram |
| `UI_TNUM`, `UI_SMALL_TNUM` | `UI` and `UI_SMALL` with `'tnum' 1, 'lnum' 1` | a run that holds a number |

`tokens::ty::kit()` is the kit's own scale (`Kit::ty`: what every kit widget and `k.ty.*` read) set to these roles (`ui` is `BODY`, `small` is `SMALL`, `text_xsmall` is `NOTE`, `mono` is `MONO`), and a text area's lines are `BODY` (`Kit::metrics.text_area`, in `theme::kit`), so a kit widget draws in a role too. `opencode_ui::palette::kit(p)` has the kit's own scale: a screen draws with `theme::kit`. What OpenCode's crates draw is the roles too, through `vendor/opencode/patches/0026-*.patch`: the keycaps' labels (`COUNT`), the file header's status letter and counts, a separator's "N unchanged lines" (`UI`), its signature and a note's line (`MONO`), a Markdown diagram's labels (`UI`), the popup's group heads, the popover's shortcut and badge. **The census counts every style on screen** (`scripts/census.sh --all -v`: 27 styles, 5 weights); a style that is not a role is one of OpenCode's own or the kit's below, each one a thing a dependency draws that rundr cannot patch (`rune-kit`, `rune-parts` and Rune's rewind scrubber are git dependencies) or one whose reason is its own. A new style on screen is a role, or a row here:

| Style (family, size / weight / line, tracking) | Where | Why it stays |
|---|---|---|
| OpenMono 13 / 440 / 24 | the code view's lines (the diff, a file, a hunk's excerpt) | the row is 24 pt (`LINE_H`): the view lays out and scrolls by it; `CODE` is the same face on 20 for a block in the chrome |
| Inter 13 / 530 / 16, 0 tracking | a tab's title (`rune:crates/rune-kit/src/shell/tab_strip/tab.rs` `title`: "no tracking, where the kit's compact UI type has −0.04") | hard-coded in the kit |
| Inter 13 / 440 / 13 | a segmented control's labels (`rune:crates/rune-kit/src/controls/segmented.rs`, `line_height: 13.0`) | hard-coded in the kit |
| Inter 12 / 440 / 14, −0.04 | a diagram's edge labels (`rune-mermaid`: the node font less 1 and its line less 2) | derived from the node font, which is `UI` |
| Inter 14 / 420 / 21, 14 / 600 / 21 (−0.1), 12.5 / 500 / 18, OpenMono 11.5 / 440 / 16 | a generated card's body, title, label and chip (`rune-parts`, `view.rs`: ``` ```ui ``` blocks of the Changes view's prose) | constants of the git dependency; they set the weights 420 and 500 |
| Inter 12 / 500 / 15, OpenMono 12 / 500 / 15 | Rune's rewind scrubber | the framework's own layer |
| Inter 13 / 530 / 16 italic | a Files preview tab's name (`UI_MED`, italic: "not kept yet") | a variant of a role, by design |

**The code font** (`rundr_settings::code_font`; every `mono()` style, the kit's mono slot): **OpenMono**, by default, as OpenCode's; IBM Plex Mono, the system's monospace or an installed family are Settings choices. It is set at 13 / 440 in the diff and 12 / 440 elsewhere, and a mono style's weight lands on a cut by OpenCode's declaration (`rundr_ui::fonts`): **OpenMono Regular answers every weight below 600, Bold answers 600 and up**, so 400, 440, 450 and 530 are Regular and 600 and 700 are Bold; IBM Plex Mono has Regular and Medium and needs none. OpenMono's advance is 0.6 em (measured from the font: 600 of 1000 units), which the code view's gutter and sideways scroll width assume. The terminal's font is its own setting.

**Text rendering** (`rundr_settings::rendering`, OpenCode's Appearance › Text rendering): the windows' own text is rasterised in one `rune::FontSmoothing` mode, picked live; the default is **the text without font smoothing on a Mac** (`FontSmoothing::default()` is the stem-thickened `On` there, which draws heavier and more saturated than OpenCode's) and rune's own elsewhere. The terminal's `Auto` follows the window's mode. Nothing is drawn in a mode this machine cannot draw: it says why and draws the default.

Every style a number is set in is tabular (`SECTION`, `COUNT`, `SMALL`, the `*_TNUM`): a count or a time does not shift as it changes. Retired: 10, 10.5, 11.5, 11 / 440 / 11 and 12 and 14, 11 / 450, 11 / 530 / 11, 12 / 400 / 18 and 16, 12 / 440 / 20, 12 / 500 (16, 18, 28), 12.5, 13 / 400 / 24, 15 / 560, 14 / 500 and the weights 400, 420, 450, 500, 520, 560 and 700 in the app's own text.

### Motion (`tokens::motion`)

The tokens are named here; **what moves, why and how long is one table, "Motion policy" below** (it has every token: a row there names its token). A token that is not in that table is not used.

| Token | Curve | For |
|---|---|---|
| `INSTANT` | none | a row, tab or button's hover fill, both ways |
| `HOVER_FADE`, `reveal(e)`, `conceal(e)`, `fade_group(e)` | tween 0.15 ease | what *appears* on hover or keyboard focus: a header's actions, a row's close and chevron |
| `CONTROL`, `OVERLAY`, `DISCLOSURE` | spring 0.2, 0.24, 0.3 | the kit's `k.motion.*`: what the few places that move use (the drag's targets, the drawer, the player's figure and its framing, a flying pane) |
| `POPOVER`, `POPOVER_CLOSE` | spring 0.12, 0.096 | a popover or menu opening, closing (the vendored popup) |
| `PANEL` | spring 0.3 | a side panel opening, closing, maximising |
| `SHEET_IN`, `SHEET_OUT`, `SHEET_EASE` | 0.24 s, 0.2 s on `(0.2,0.8,0.2,1)` | a sheet sliding up, down |
| `CHEVRON` | tween 0.15 `(0.4,0,0.2,1)` | a disclosure chevron turning |
| `LOADING_DELAY`, `LOADING_FADE` | 0.25 s, 0.15 s | a loading indicator (a spinner, skeleton rows, a "Reading…" line) shows only after this long (OpenCode's placeholder delay), then fades in |
| `LOADING_HOLD` | 0.3 s | a loading indicator that has shown stays this long after its work ends (`rundr_ui::loading`), so a result landing just after it appeared does not make it flash; the rows then land at once |
| `flight()` | `DISCLOSURE` as a `matched` element's curve | a pane that a drag dropped somewhere else flying to its place |

## Cards on a ground

- **A card** is `raised`, `radius::CARD`, filled `base` (a pane: the terminal's own ground, which is `base`). It is `INSET` from the sidebar, the right edge and the bottom of its area (`card::area`) and `SEAM` from the next card.
  **Each pane of a split is its own card.** The seam is space, not a line.
- **Two elements.** `card::raised(p)` is the card (fill, radius, shadows; the key and the size are the caller's) and holds one child, `card::clipped(content)`, which cuts the content to the corners. A card that clipped itself would have no
  shadow, because `clip_rounded` clips "this element and its descendants". A card that flies (a pane a drag dropped: `matched_crop`) holds its content unclipped instead: a clip inside a flight takes the flight's landed rectangle and hides the
  header while it flies. The card then flies as a second matched element beside its content on the same spring.
- **No bands.** A header, a peek bar, a toolbar or a footer has the card's own fill and a rule against the content (`.rule_bottom(border)` for a header or a strip, `line_bottom(e, border)` for a toolbar, `.rule_top(border_muted)` for a footer: "What gets a rule", rule 3), never a grey of its own.
- **Light.** The card is `#fff` on `#fafafa`; the rim (a 0.5 ring at 12 %) and the drops at 4 and 8 % are what make it one.
- **Overlays** keep `floating` and `overlay`; the peek is an `overlay` window on the `deep` ground with a `raised` card inside it, 8 pt in.

## Pane chrome and seams

**The header** (`rundr_ui::pane::header`, built by `views/main_area.rs`) is on every pane, single or split, 24 pt (`H_SMALL`) high, on the card's own fill with a 0.5 pt `border` rule under it (OpenCode's `pane.rs`: `rune::rule(0.5, p.border)`; key `header-<pane>`).

| Part | Anatomy |
|---|---|
| Lead (`lead-<pane>`) | the program or agent mark, 16 pt (`ICON`); the grip (two rows of three 2 pt dots, `grip-<pane>`) takes its place while the pointer is in the header and while the pane is dragged. The header drags the pane |
| Title (`title-<pane>`) | the terminal's own title, else the name the core knows it by, else its program. `UI_MED` 13/530 in `text` on the focused pane, `UI` 13/440 in `faint` on the others (**`muted` in the light theme**, where `faint` is under 4.5:1 on the card); it fades out at the cut (`truncate_fade`) |
| Held message strip (`header-mark-<pane>`) | while an automation holds a message for the agent (Hold for me: nothing was sent): the needs-you mark (`agent_mark`, 7 pt) and the words ("An automation has a message for this agent") in `muted`, always shown, then the strip's one button form (the ghost with its `border` edge at rest, as the queue strip's Show): Send, Edit and Discard (`held-send-<pane>`, `held-edit-<pane>`, `held-discard-<pane>`) |
| Port chip (`ports-<pane>`) | at the header's end, before the actions: `COUNT` in `muted` in a chip (`border` edge, `radius::MARK`), never centred and never louder than the title |
| Queue strip (`header-queue-mark-<pane>`) | a count badge (`COUNT`, `border` edge: a ring is the sidebar's Idle), the words "queued for Claude Code · …", and the same ghost **Show** button (`pane::strip_button`: edge at rest, `hover` wash) |
| Actions (`zoom-`, `split-`, `menu-`, `close-<pane>`; the dictation's `dictate-mic`) | 24 pt ghost icon buttons. Close is always visible. Zoom, split right and the pane menu (⋯) **take no room at rest**: they are laid over the title's end, **before** the held or queue strip, the chip and the mic (the order is lead · title · [revealed, on the card's fill] · strip · chip · mic · close), so they never cover a control and nothing is reserved for them at rest; they **fade in on `HOVER_FADE`** while the pointer or the keyboard is in the header (`motion::reveal` over `fade_group`). They are **built only for a header the pointer is over or the keyboard is in** (`pane::Lit`: rune gives a hidden hover-group member the presses of its rect, so a header at rest has none to take a press aimed at its title), and only where the title slot is 144 pt or more (72 pt of title stays beside them); in a narrower slot the menu is the right-click and every command has its key. **A microphone that is on is unmistakable**: a `danger` dot before "Recording…" and a `danger` rule under the header while it records; a failure is "Dictation failed · why" in `danger` words, in view until the next press |
| Context menu | a right-click on the header, and ⋯, open the pane's menu (`menus::pane_at`, `pane_under`): Split right, Split down, Zoom pane / Show all panes, Close pane, each acting on **that** pane whichever has the keyboard. The same commands have their keys (`pane.split`, `pane.zoom`, `pane.close`), the palette and the terminal's own context menu, so nothing is reachable only by hover |

**Width.** A pane keeps its minimum (`PANE_MIN_W`, 320 pt: about 39 columns) **at any window width**: the floor is a clamp on each pane (`narrow::min_width`, `pane_widths`: a pane that would get less is held at the floor and the others share what is left, so a three-way split at 1280 shows all three). Only when the floors and the seams of a tab do not fit the terminals' room are its panes shown one at a time under the switcher, as in a narrow window; then the header keeps its lead and actions and drops its title (the lit chip is the title). **The focused header's lead icon is `icon`, an unfocused one `icon_faint` at 60 %**: a second cue beside the title's weight.

**Focus.** The focused pane is told by its title (weight and ink), not by a border or a band. While the keyboard put focus in a split, the focused card also carries OpenCode's keyboard ring: 2 pt `focus`, inset in the card's
corners (`focus_visible_within_ring`; a click does not draw it). A single pane has no ring.

**The seam** (`rundr_ui::pane::seam`, key `divider-<container>-<n>`): `SEAM` (8 pt) of the ground between two cards, nothing drawn in it at rest. The pointer over it is a resize cursor (`ResizeColumn` for cards side by side, `ResizeRow` one over the
other). There is no pill: OpenCode removed its resize pill (`77eb24f`), and the strip is the hit area and the cursor; while the seam is dragged a 1 pt `focus` line runs along it.
The drag resizes the two siblings as before (`geometry::resize_pair`), the keyboard's resize is unchanged, and a split whose container is not resizable has no cursor. The edge of a sidebar column (the review tree, the Files tree: `pane::edge_handle`)
is the same: an 8 pt strip and the resize cursor, nothing drawn. An idle window draws no frame (`app/tests/all/slow/idle.rs`).

## Density and one type voice

- **One voice.** Chrome text, the words under the sidebar, the titlebar and a pane's header, is set in four styles only: `UI` 13/440/16, `UI_MED` 13/530/16, `SECTION` 12/530/16 and `COUNT` 11/530/16. A fifth is a defect to look for
  (`scripts/look.sh shell`, dark and light). Dialogs and empty states add `BODY` and `TITLE`; pages add `UI_SMALL`, `NOTE`, `SMALL` and prose.
- **Density.** At rest the sidebar carries at most about 1.7 visible text runs per 100 × 100 pt (OpenCode's is 1.0–1.25; rundr's was 2.75), and a pane header at most one text run and one control (OpenCode's panel header: 2.64 and 0.99).
  What is not needed at rest is hover-only (below).
- **Names fade, sentences end in an ellipsis.** A single-line name, title, label, subject or file name that is cut fades out over 1.5 em (`truncate_fade`, OpenCode's eased 16-stop mask); a path in a crumb is cut in the middle (`elide_middle`); a
  sentence (a description, a reason, the first line of a message) keeps `…`.
- **One mark size.** An avatar tile, a program icon and a status mark's slot are 16 pt (`ICON`); rows of a nested level take the 14 pt branch glyph (`ICON_ROW`); a state is an `agent_mark` (14 pt in a row's 20 pt slot, 7 pt in a tab's end slot) and a busy thing is the one busy form of that size.
- **Numbers are tabular** (`ty`, above).
- **Loading** (the rules, OpenCode's practice): work that is done in a quarter of a second shows nothing, because a loading indicator shows only after `LOADING_DELAY` (`motion::loading`, a keyframe sequence of rune's own that
  holds the element invisible, then fades it in over `LOADING_FADE`; one that goes before that was never seen, and one that is up stays up as long as the work goes on). Content that is being refreshed stays on screen under a
  header's spinner, never replaced by a loading card. A list whose shape is known and that usually takes long shows `rundr_ui::skeleton` rows (bars 8 high, `radius::SMALL`, `layer2`, 56/38/66/46/30/52 % wide) and no sentence;
  everywhere else a busy thing has the one busy form (`rundr_ui::widgets::spinner(k, size)`, which is `agent_mark::busy`: **one form per size, whoever asks**: the 3×3 grid whose head turns under 24 pt, the kit's radar from 24; `icon_muted` ink where the working mark is `icon`; 14 pt in rows, headers, notices and dialogs; the window's own "Connecting to herdr-core…" card, which has nothing else on it, draws it at 20). A spinner is for what the person waits on or what an agent is doing, not for what usually takes 150 ms.
- **A command to the automation engine** (`crates/features/automations-ui/src/calls.rs`): the control that sent it is disabled at once and, after `LOADING_DELAY`, the one busy glyph (`rundr_ui::widgets::spinner`) stands beside it; where the store is the truth and the engine only has to notice (the settings, a pause) the row already shows the result. A refusal, or no answer in two seconds, is an inline banner (`page::banner`, `Tone::Failed`) on the row it was for (the inspector, the page, the held message's strip, the dialog's field) with the engine's words and "Try again" (the same command, sent again) and "Dismiss"; never a toast the person has to catch. The migration of the old switches says "Updating the automation engine\u2026" on the page while it waits.
- **One focus ring**: 2 pt `focus`, outside a control with room round it (`focus_default`, the view's default) or inside a row, tab or card that clips (`focus_inset`); the colour is the theme's `Pal::v2.border_focus`; it is keyboard-only and never a selection.
- **Cursors**: the arrow on every control (rune's default); a resize cursor on a seam and a divider; grab on a pane's header and while a pane or row is lifted; the I-beam on text; the pointing hand only on a picture card and on a link-like jump in a
  diff.

## The side region

The Changes view and the Files pane are panels of a **side region** to the right of the terminals, inside the main area: `terminals card | 8 divider | panel card | 8`, the same card recipe as a pane (`card::raised`, `radius::CARD`, `base`, `raised`; `card::area_beside` leaves the terminals' right inset to the divider). Anatomy (`crates/features/side/src/view.rs`):

| Part | Anatomy |
|---|---|
| Strip | `H_BAR` 48, 12 in from each side, a 0.5 `border` rule under it. A tab for each open panel: 28 high, `radius::CONTROL`, padding 10/4, an icon, the name in `UI_MED` (the base ink while the panel has the keyboard, `muted` while not: OpenCode's resting label), a `COUNT` `muted` count, a 20×20 cross (always on the front tab, on `HOVER_FADE` on the other); the front tab is `layer2`. `+` (28×28 ghost) only while a panel is closed |
| End of the strip | the maximise or restore button (`ic::EXPAND`/`COLLAPSE`, as a pane's zoom; no restore button while a narrow window keeps it maximised) and the close button (`icons::PANEL_RIGHT`), both 28×28 ghost with their keys in the tooltip |
| Divider | `SEAM` 8 in the gap, `ResizeColumn`, nothing drawn at rest; while dragged a 1 pt `focus` line; a double press resets the width |
| Focus | the focused terminal's header is in the base ink (`UI_MED`) and the others faint, **also beside a single pane**; the panel's front tab label is the base ink while it has the keyboard; the keyboard ring (2 pt `focus`, inside the corners, an overlay after the content, keyboard-only) is drawn on a pane card that a key focused, beside a panel or in a split; the panel's card draws none (OpenCode's `#review-panel` opts out: `no_focus_ring`): its content takes the focus itself |
| Motion | the card comes in on `PANEL` (spring 0.3, opacity) and goes the same way, what it shows lands at once; the terminals' column lands at once so each program gets one resize, and the divider is `tx.instant()` while dragged |

Numbers (`crates/features/side/src/width.rs`, layout points): **the panel gets what it wants for what it shows first, the terminals the rest.** It wants **480** (unified diff, a file, the Overview, Read: OpenCode's `REVIEW_FIT_W`), **840** (a split diff: two halves of 420) and **1 000** (the Walkthrough's Play). The terminals keep **80 columns** (`COMFORT_COLUMNS`), so the last two take only what is left after them, and never less than 480; **only to bring the panel up to 480 do the terminals give up columns below 80**, down to their floor of **60** (`FLOOR_COLUMNS`; OpenCode's chat beside a review gives way to 450), whatever the panel shows. Their drag floor is 40, their default **100**; the panel's drag minimum is **320**. A column is 8 pt at the default 13 pt font (the cell is the advance rounded to a device pixel), a card adds the 12 pt inset each side, so 60 columns are 504 pt, 80 are 664 pt, 100 are 824 pt. So: a unified diff has 480 while the terminals grow with the window from 504 to 824 pt, then the terminals stay and the panel grows; a split diff or Play has what is left after 664 pt (never under 480) until the terminals reach 824. At 1280 with the sidebar open every want gets 480 and the terminals 536 (64 columns), where 80 columns would leave 352. A window that cannot give the terminals 60 columns **and** the panel 480 (under 1 248 with the sidebar open, 1 060 with the rail) opens the panel maximised. A width the person dragged is kept and never replaced by the default: `terminal_width` is written only by a drag, so there is no stored default to mistake for one.

Breakpoints are measured on the **panel**, never the window: under 768 the Changes tree is a sheet and the Files tree and file take turns; under 900 the Walkthrough's rail folds; under 1 000 Play stacks; the Changes bar's mode switch is three icons under 640 and has its counts from 840 ("The Changes view's bar", below).

## Components

### Titlebar (44; controls 28 at y 8)

The kit's `WindowTitlebar` and `TabStrip`: the sidebar's toggle, the tabs, `+` (new tab), then at the trailing edge **Changes** and **Files** as 28 pt ghost buttons (`titlebar-changes`, `titlebar-files`), 8 pt from the window's edge: the icon alone under 1,100 pt of window, **the icon and its label (`GhostMuted`) from 1,100 pt up** (OpenCode's titlebar says "Open changes" in words). They are
always there (on the empty window there is nothing to open, so they are not drawn), with a tooltip of the label and the key (`Open changes`, `Open files`); while their view is in front a button is **on**: its glyph `icon` on the `layer2` fill the
active panel tab has, and pressing it toggles that panel of the side region: off it opens it beside the terminals, on and in front it closes the region, on behind the other it brings it forward. For a space on another machine Files is there and off, with the reason in its tooltip. The band is a window drag region; a double press zooms.

### Tabs

The kit tab: 28 high, `radius::CONTROL`, padding 6, gap 6, a 16 pt avatar and a `UI_MED` title that fades at the cut; the selected tab is opaque `layer2`, the others clear, a hover is a `hover` wash. The end slot (20×20) is the status
(`agent_mark` at `MarkSize::Dot` for every state: the busy grid working, the triangle for needs you, the check when done; never the kit's own yellow or accent dot: the kit is given a placeholder in the slot and `titlebar::end_mark` draws the mark over it; a `danger` dot of the same size is a live microphone in a pane of a tab that is not shown); on hover the × replaces it. Separators are 1.5×12 `layer2` between unselected neighbours. **The selected tab wears a 0.5 pt `border` ring**, so it reads on a light ground too. Tabs share the strip from 224 pt down to **96** (`TAB_MIN`: the kit gives every tab one width, and under about 90 pt the selected tab's title is cut to two letters; at 96 it shows) and then scroll with 24 pt edge fades and a
`tabs-all` menu button. **The hover card** (`rundr_ui::preview`, the machine `rundr_ui::tab_preview`): resting `TAB_PREVIEW_DELAY` (0.75 s) on a real tab shows a `floating` `layer1` `CARD_INNER` card 8 pt under it, at most 320 wide: the space's
name, the tab's title and a line per pane. It is never a target, draws no transition, goes on any key, press, menu or drag, and a window with a card up draws nothing more. 

### Sidebar (240; 136 to 640; under 136 a 52 pt rail)

- **Top strip** (44): the toggle, 28×28, at its end.
- **Sections**: a 28 pt head (`SECTION` `muted`, its count in `muted` in the same run) with its one action (`+`, sort) as a 20×20 ghost shown on hover. **A machine's head and a status group's head are captions, not sections** (`Head::sub`): `UI_SMALL` `faint`, 24 pt, so they read a step below "Spaces" and "Agents"; a machine that is not connected says so after its name ("nas · not connected", "asleep") and has no count. **Height by content**: Spaces is as tall as its rows up to 45 % of the column, Agents takes the rest and scrolls (a 24 pt fade at the cut); a section with nothing in it is its head and one `faint` line ("No agents running", "No spaces yet"), so a head never stands over nothing; sections are separated by a 1 pt `border_muted` rule inset 8 (OpenCode's `opencode-rune:apps/desktop/src/shell/view/sidebar/auto_sections.rs`: `mx(8)`, `h(1.0)`).
- **Row** (`rundr_ui::rows::Row`): 28 high, `radius::CONTROL`, padding 8, gap 8; a 16 pt lead (the space's avatar, a program icon, or the branch glyph on a nested worktree); the name `UI` (`UI_MED` in `text` on the shown row, `muted`
  otherwise) that fades at the cut, then a faint span in the same run **and nothing else**. **An agent's row is named by its task** (the terminal's own title first; a tab's name only when the person named the tab; the program last: `titles::agent_label`, also in the palette's agent entries), and the space is the faint span only where the row is not under that space's head (by priority, pinned); two spaces of one name take the folder's parent as the faint span ("Billing · acme"); and ONE trailing mark in a 20 pt slot: an agent's state (`agent_mark`, "An agent's state"), else an automation's waiting clock, else the ahead/behind count (`↑3`). The where-words, request, age, "asleep" and "Not connected" are the row's tooltip; the change chip, the age and the
  head's actions are revealed on hover.
- **Selection** is one `pressed` wash on the selected row, there in the frame the selection moves: a key, a press or the core's answer all land at once (OpenCode's sidebar glides it, 0.26 s; rundr's selection moves when the core confirms it, a commit
  no input caused, so there is nothing to carry the press across; see "Motion policy").
- **Hover is not selection.** A row, tab or card under the pointer takes `hover`; the selected one keeps `pressed` and its name in `UI_MED` `text`. `hover` is at most half of `pressed` on `base`, `deep` and `layer1` (`tokens::selected_wash` makes `pressed` a `STEP` over it), and `hover` is at least `HOVER_MIN` (1.2:1, light) or `HOVER_MIN_DARK` (1.12:1, dark: a step more would put the words of a selected row under 4.5:1) over `deep` (`tokens::hover_wash`, one test for both), so the titlebar's and the footer's wash shows; two lit rows are never alike. A selected row under the pointer does not change, and a press shows `pressed` over its own wash for as long as it is down.
- **What a row reveals.** A row's revealed actions (its close, chevron, age, quick action) appear in the row's own end slot on `HOVER_FADE`, and take no room from what was there at rest. The title gives way (it fades at its cut) and the revealed thing does not: an agent's age takes the 40 pt time column inside the row's padding (`Row::action_time`). A revealed action is a control: `text` ink, the ghost's edge on a filled card and a 24 pt hit box; it is revealed the same way when the keyboard is on the row **only if the keyboard can reach it** (a chevron, `→`): a revealed action that is a pointer's way (the Automations row's Pause, which the inspector's own button gives the keyboard) shows under the pointer alone (`hover_group_pointer`). A chevron that opens a row's activity is the pointer's way: the row opens it with → and closes it with ←, and its tooltip shows the key as a cap.
- **Agent activity**: a disclosure chevron (the kit's 12 pt stroke chevron in `icon_faint`, never a filled triangle; hover/focus, and while open) unfolds a `layer1` `CARD_INNER` card of 24 pt `UI` `muted` rows (the last activity and sub-agents). Every row has a 20 pt lead slot (on the first row a neutral speech bubble in `icon_faint`, not the state again, which is on the row above; the sub-agent's mark on the others) and a time in its own 40 pt tabular column (`Mark::Time`, `when::short`: one unit; the full form is the tooltip). **A space's row ends in the state at dot size** (`Mark::Dot`, 7 pt), so the Agents section stays the loud one; a sub-agent's row is its name and its status word, the sentence of what it does is its tooltip.
- **Avatar**: a 16 pt tile, `radius::SMALL`, the space's colour (`Pal::avatars`, herdr's six hue names map onto six of them) with its initial in `COUNT`; black or white by whichever reads 4.5:1.
- **Footer**: Automations, Settings and Add machine as three 28 pt rows after a 0.5 pt `border_muted` rule (a footer under a scrolling list). **Collapsed rail**: a 28×28 `rows::cell` per space with its avatar and a top-end dot; the pointer on the rail's edge (a 15 pt corridor) peeks the
  sidebar after 0.08 s (`PEEK_*`). A section with nothing to show says so in one `faint` line under its head (`rows::empty_line`); the empty window's card says the rest.

### Empty window and new tab

The card (`rundr_ui::empty`): a column at most 560 wide starting 96 pt under the card's top, a faint 56 pt mark at 10 %, a `TITLE`, one `BODY` `muted` sentence and launcher rows (41 high, padding 14, gap 16, `layer1`, a 0.5 `edge`, `layer2` on hover,
a 16 pt `icon_muted` glyph, the title `UI`, the detail `UI` `muted` fading, the keys as caps). Each launcher is a real command: no spaces: New space, Add machine, Automations; a space with no tab: New terminal, Open changes, Open files, New space,
Automations. There is no filled button; **the first launcher rests on `layer2`** (the one most people want), and the titles share a 120 pt column so the details start at one place, **each detail at most 32 characters** so it fits the 560 pt card ("Diff against the base branch"). An empty pane (a terminal attaching) is the faint mark alone for 300 ms of a saved window and then a wait (`problem::Waiting`: the working mark and its one line, sitting high): "Connecting to the terminal service…" before the core answers (the one status of the wait, never in the titlebar); with the core there, "Attaching…".

### Peek

An `overlay` window on the `deep` ground, `radius::CARD`, padding 8, holding a `raised` `radius::CARD` card with a live terminal under a 36 pt header on the card's fill with a 0.5 pt `border` rule (program icon 16, the name `UI_MED`, a 7×7 state dot and its word, "from
parent" faded; Keep and ×). It opens and closes at once.

### Palette, menus, dialogs, toasts

- **Palette** (`opencode-ui`'s list look): a `POPOVER` `layer1` surface under the window's top, a 36 pt search row ("Search commands, spaces and agents…") over a half-point rule, group heads, 32 pt rows 2 apart with the lit row's one-line sentence muted and the keys as caps at the end, **on every row, the lit one too** (`Selected` tone: a stronger cap; no button sits on a row: Ctrl+Enter sets the lit command's shortcut and the foot says so, "Enter Run" and a dim "Ctrl Enter Shortcut…"). After the commands come the **Spaces**, the shown space's **Tabs** and the **Agents** by name: an agent is its task and its space, with its state word on the lit row.
- **Menus** are drawn on every platform by `opencode-ui`'s popup (`Rundr::context_menu`, `next_menu`): `floating`, `CONTROL` surface, `SMALL` rows; destructive rows `danger`. **Menu rows** are built with `rundr_ui::menu`: a row that toggles shows its state as a check (`menu::toggle`); a row that cannot be used is dimmed with its reason after a `·` in `muted` (`menu::off`; one reason that disables a group is written once, on the group's first row: `off_group`, which is how Open in says "The folder is gone"); a row that destroys is `danger`, decided by `Command::destroys`. **The trigger of an open menu stays `pressed`** while the menu is open (`menu::trigger`, with `Rundr::menu_open_at`). **A menu grows to the window's free height** (to 16 pt above the bottom) before its rows scroll (`Rundr::show_menu`, `context_menu`: `fitted`), never to less than its 11.5 rows. **A toggle in a menu whose other rows lead with icons** is an empty 14 pt box outline in the slot's muted icon ink while off and the check in the icon ink while on (`menu::toggle_among_icons`); in a menu without icons it is the check at the end (`menu::toggle`). **A row that opens a submenu** ends in a `▸` (a 12 pt chevron in `icon_faint`), lights like any row, opens its submenu after 0.2 s of hover or at once on → or Enter, beside the row and top-aligned with it; the pointer can cross to it diagonally; ← or Escape closes it and returns to its row; a disabled one says why, as any disabled row does.
- **Dialogs** are `DialogSize` presets (`rundr_ui::dialog`): Normal 480 wide on `layer1`, Large 680 on `base` with `POPOVER` corners, Tall; `overlay`; a `TITLE`, a ghost button for what leaves things as they were and the one filled
  button naming what it does; under 768 pt each is a sheet (`SHEET` top corners). The add-machine dialog's hosts are 32 pt list rows (`UI_MED` host, `UI` `faint` address) that show skeleton rows while the ssh config is read.
- **Toasts** are `opencode-ui`'s stack (at most 3, `floating`, `CARD_INNER`), with "Copy details" on a failure. One anatomy: a lead (a failure's circle; an agent's `agent_mark` at `Glyph` size, as in the sidebar: `toast::Entry::lead`, vendored patch 0022), the title, one sentence (the space's name in it never breaks at its hyphen: a non-breaking one), the primary action outlined and the secondary ghost, which, first in its row, is aligned by its words and not by its box ("Copy details"). A failure's title says what did not work in a person's words ("Couldn't split the pane", `keyedit::failed_words`), never a command's name; the keys of a tip are in its sentence, not a command's name.

### Buttons, keycaps, tooltips

Every button is 28 high (`H_CONTROL`), icon buttons 28×28 (24 in a header or a bar), `CONTROL` radius; a ghost button is clear with a `hover` wash. **The filled primary is the neutral contrast fill**, drawn as OpenCode draws its dialog primary (the kit's `Contrast`, with its
`lift`): in light, near-black with white words; **in dark, a mid-grey (`bg_contrast`, about 40 % white) with white words**, a plate that is lighter than the card it sits on, not white. It is in a dialog and on a page alike (`buttons::text_button(.., true)`, `dialog::primary`, `page::primary`), never the accent blue: the accent is
for links, the unread dot and done. **A confirmation that destroys** (deletes, discards, closes what is running, replaces what a person has) **or acts on what its own dialog calls risky** (a link whose text is not its address, a paste with control characters) is **one call**, `dialog::Spec::destroys`, which returns a `Confirm`: Cancel with the first focus (Enter keeps things as they are), **its ring shown from the first frame however the dialog was opened** (a default nobody can see is no default: Cancel takes the any-focus ring, not the keyboard-only one), and the
danger button, which is the kit's Danger variant: outlined on the dialog's own ground, the label in the words form of `danger`. A `Confirm` has no `button`, so it cannot get a second filled button or a second Cancel. No other call builds a danger button, and **whether a command destroys is a field of the command** (`.destroying()`, `.keeping()` after its entry: `Command::destroys`; `commands::destroys(name)` reads it), not a list a view compares: `tables-check` fails a command whose name says close, delete, discard, remove, forget, reset, replace or kill that declares neither. A disabled primary is `layer2` with `faint` words (`dialog::primary_off`).
Every icon button has a tooltip (`views::tip`, `tip_keys`).

**Tooltips.** A tooltip says what the control does not already say: the action for an icon, its keys as caps, a reason, or the full form of what was cut. It never repeats the label (a row or a button that says "Settings" has a tooltip of its keys alone, `tip_keys_only`, or none), and is never the only place a fact lives. It shows after 0.5 s (0.75 s for the tab card), at once while another closed less than 0.5 s ago, and goes on any key or press. **Where it sits:** under a button in a bar; on the trailing side of a row in a list (`widgets::tip_row`: 8 pt past the row's end, centred down it as Rune places a side tooltip, flipping to the leading side at the window's edge), never under a row, where it would cover the next row and the target of the next arrow key. A control that is not available is drawn as unavailable and its tooltip is the reason alone. A stepper's tooltip is the setting's label in sentence case ("Increase background opacity"). **A tooltip is not the keys' only place:** a control that only the pointer takes has a palette entry and says so (the ports chip).

**Keycaps** are OpenCode's (`opencode_ui::keycap`, Compact Square), drawn in one place (`widgets::hint`) that every entry point of `rundr_ui::widgets` ends in, chosen by what the caller has: **a `Chord`** → `key_caps(&chord_caps(chord), ..)`; **a literal sequence or a label** (`space u`, the grammar's keys) → `key_hint(label, ..)`; **a tooltip** → `help_keys(el, keys)`; **a line of hints in words** → `key_line` (`key_alternatives` parts two chords of one command by "or"). **Keys are caps, everywhere.** A key inside a tooltip, a hint or a sentence is a cap (`help_keys`, `key_hint`, `key_line`); a key written as text, such as "(space n)", "Ctrl+Shift+G" in a sentence or "esc resume", is a leftover (`scripts/guardrails.sh leftovers`, kind `keys-as-text`, counted by file). No surface writes a key as text in a label, in a tooltip's words (`page::back`'s tooltip is "Back to app" with an Escape cap) or builds a cap of its own; `widgets::keycaps(label)` is for a menu row that holds a label and has no chord, and the `leftovers` guardrail counts it. One square per key, 18×18 (`Size::Md`: `r 4`, gap 3, 11/530 tabular; the caps of a menu, the palette, the keys help, Settings › Shortcuts, a launcher) or 15×15 (`Size::Sm`: `r 3.5`, gap 2.5, 10/530; a tooltip's and a hint line's); a key of more than one character (`Ctrl`, `Shift`, `Esc`, `Page Down`) grows with 5 (4) pt either side. The fill is `text` at α 0.082 dark / 0.062 light on a plain row (`Tone::Row`), 0.135 / 0.098 on the lit row (`Tone::Selected`, which also takes `text` ink: the lit palette row keeps its caps), 0.05 / 0.04 for a quiet one (`Tone::Quiet`): not a theme layer, so the caps follow any theme's neutral. **One case and one spelling**: the cap draws every name in capitals, and `widgets::spell` is the one function that writes a key, for every caller and every platform (`Enter` is the word `Enter`, drawn in capitals like `Esc` and `Tab`, never a glyph; `Escape` `Esc`, `space` `Space`; a modifier is the Mac's glyph `⌃ ⌥ ⇧ ⌘` on a Mac and OpenCode's word `Ctrl`, `Alt`, `Shift` elsewhere; `mod` is the platform's main modifier). Where a `Chord` exists the caps are built from it, so `Page Down` alone is one cap. A key hint is one group named as a person says it (a chord: "Control Shift N"; a sequence: "G, then G") and its caps are hidden from the accessibility tree. The gap between two hint groups is 12 pt (`key_line`, the palette's foot); a hint line and a foot use `Sm` caps, a row and a launcher `Md`. A sentence that names a key in prose (a tip, a help paragraph) takes the platform's names from `Keymap::sentence_for` (a toast is the vendored one: text only). The tooltips' caps (`widgets::tooltips`) are the `Sm` row caps, drawn by rune's tooltip, which does not use the pixel scale; the window gives that scale each frame (`keycap::set_scale`) to the caps drawn in the tree (the palette, menus, the keys help), which centre their glyphs on it.

**Every confirm in the app, and what each command that destroys has instead** (`Command::destroys`):

| Confirm or undo | Kind | Its action |
|---|---|---|
| Close space? (`space.close`) | danger | Close space |
| Close tab (`tab.close`): confirms as `space.close` does when it ends running terminals (`confirmed` skips it) | danger | Close tab |
| Close pane (`pane.close`): no confirm, its undo is `closed.reopen` while the terminal runs, and the palette says so | undo | Reopen closed |
| End a terminal (`terminal.kill`, from the peek and the agent's menu): no confirm yet, the shell area adds `Spec::destroys` | danger | End terminal |
| Regenerate walkthrough? (`change.generate`, only where it replaces one) | danger | Regenerate |
| Delete this note? (`change.note_delete`, from a note's menu, "Delete…" in the danger ink: the menu reads `Command::destroys`; the keys `d d` delete at once, two presses being the ask) | danger | Delete |
| Discard changes? (Automations) | danger | Discard changes |
| Discard the held message? (`automations.held_discard`, from the row, the pane's strip and the palette; a press names its terminal and workspace, which are checked against what is held before it asks and before it acts) | danger | Discard |
| Reset keys and view? (`app.reset`, from the palette: Cancel changes nothing; the reserved key, the escape hatch, runs it with `confirmed` and resets at once with no dialog, because a person whose keys are broken may not be able to answer one) | danger | Reset |
| Reset all shortcuts? (Settings › Shortcuts, "Reset all") | danger | Reset all shortcuts |
| Delete automation (Automations) | danger | Delete |
| Forget this workspace's automations | danger | Delete its automation data |
| Paste, with control characters or the end of a bracketed paste | danger | Paste |
| Open link?, when its text is not its address or its scheme is not a web one | danger | Open |
| Paste, lines only; Open link?, an ordinary one | neutral | Paste, Open |
| Open in another app?; Open a file outside the folder?; Open outside the folder in the editor? | neutral | Open |
| Resume and let it send; Run it now (Automations) | neutral | as named |
| Automations keep running when rundr is closed | neutral | Quit, Open settings |

A command that ends something has a row above; the one marked "no confirm yet" is the shell area's to bring to a `Spec::destroys` or an undo.

### Keyboard: regions, Tab and roving groups

While a terminal has the keyboard it takes every key, Tab included: the chrome is reached by a key or the palette, never by Tabbing out of a shell.

The window has **regions** (`rundr_core::regions::Region`): the sidebar, the titlebar, the pane headers of the shown tab, the side region (Changes or Files), a page (Settings, Automations, the Board) and the tip card while it is shown. `focus.next_region` and `focus.prev_region` (**Ctrl+F6 and Ctrl+Shift+F6** from anywhere, and plain F6 and Shift+F6 wherever no terminal has the keyboard; a terminal gets the plain keys for its program, which may be htop, mc or nano: the keymap's `terminal` section says `"f6": "terminal"`, and Rune's own F6, which cycles landmarks, never takes it first: the window's root takes it; in the keymap, the palette and the keys help) move between the regions that are on screen, in that order and round the ends, and land on the stop the region had when the keyboard last left it, else on its first stop; **Escape in a region gives the keyboard back to the terminal it came from** (the side region has its own Escape). A dialog, the palette or a menu holds the keyboard until it closes, so F6 does nothing under one. **Where the keyboard is, is where Rune's focus is**: the region whose wrapper holds the ring, never what the side region's machine says (Tab does not stop at a region's end, so the ring can stand on a sidebar row while the machine still has the panel owning the keys: the panel's views take no key then, and Escape is the sidebar's). F6 lands in the side region on the tree's cursor row where the panel in front draws a tree (Files', or the Changes view's when the card has room for it), else on the region's first stop; a scene of the side region with the terminals beside it (`change-side`, `files-side`, `change-overview-side`) is what its poses start from. A region is an element the view names (`rundr_ui::region::wrap`), and which one is next and what each remembers is a state machine of its own (`rundr_core::regions`, with its table test).
Inside a region Tab and Shift+Tab move between stops in reading order (top to bottom, then leading to trailing); Tab does not stop at the edge of a region (Rune walks the document), so a region is short by being made of few stops, and F6 is the way across. A dialog keeps Tab inside itself and opens with the keyboard on its first field (New worktree: "Branch name"), or on Cancel for a `Confirm`.

**A roving group is one Tab stop** (`rundr_ui::roving`): the arrows move inside it (↑ and ↓ in a list or tree, ← and → in a row of controls, tabs or a segmented control, all four in a grid), Home and End go to its ends, the stop is the selected member, else the one the keyboard was last on, and Space or Enter acts. A caller builds its members as it always did and wraps them (`roving::list`, `toolbar`, `tabs`, `grid`, or `around` where the role is already right), once, and the wrapper takes no room. A control nested in a member is not a member of the group: it is a pointer's way if a key does the same (→ and ← open and close an agent's activity). The groups: a list of rows (the sidebar's spaces, agents and footer, Settings' nav, a page's list, a checks list, a rail, a Summary list, threads), a tree, tabs (the titlebar's, a panel's strip, Files' tabs), a segmented control (Unified/Split, System/Light/Dark, Read/Play), a toolbar (the titlebar's buttons, a pane header's actions, the Changes bar after the mode switch, a diagram's tools) and a grid (the themes). **Settings:** each card of rows is one list (its switches, steppers and fields are walked with ↑ and ↓; a segmented control inside it keeps its own ← and →), the accents are a toolbar, the themes a grid, and a card of shortcuts is a list of its keys, which are members only while no key is being recorded (the recorder takes every key). **Automations and the Board:** the rows are one list; what a row carries that a key does too (its Pause, its ⋯) is the pointer's way, and what sends or destroys (Send, Edit, Discard, Deliver now, Forget) is a member. A field below the fold scrolls into view when the keyboard reaches it.
**The focused row of a list or tree:** when it has the keyboard exactly one row is its cursor, `row_active` plus the 2 pt `focus_inset` ring when the keyboard put it there; the container draws no ring of its own; the cursor starts on the selected row; Enter and Space act on it. **A tree has two marks and they never merge:** the file the view shows keeps its `pressed` wash and its name in `text` wherever the cursor is (the Changes tree's is the file the diff follows), and the cursor row wears `row_active` and the ring; on the shown file's own row both are there. A scroller brings a focused control whole into view with 8 pt to spare (`scrolls::area`'s `scroll_margin`), so a ring is never cut by the edge it scrolled to.

A control may stay **pointer-only** when a named key or a palette entry does the same thing to the same target and its tooltip shows that key as caps (the Changes bar's next-step `›` and `→`, Play's `P`, the ports chip and the palette's "Open the port of this terminal…"). **Never pointer-only:** whatever sends (to an agent, to a forge), destroys, approves or commits a form (a checkbox or switch in a dialog, "Create", "Send", "Save"): it is a Tab stop or a member of a reachable group. The tip card is a region while it is shown, so its two buttons are reached with F6; a modal tool that takes every key (Rewind) says its keys as caps (`key_line`).

**A region is never entered on a control that ends something** (`rundr_core::regions::entry_key`, with its table test): the sidebar is entered on its Spaces group (the selected row; "Toggle sidebar" is a stop of the strip above, which Ctrl+Shift+B does as well), the titlebar on the selected tab, the pane headers on the first control of the focused pane's header in reading order (Zoom pane; "Close pane" is the group's last member), and **Escape gives the keyboard back to the terminal without the ring** (the terminal's own sign of having the keyboard is its caret). A page's detail scroller leaves 16 pt under a control the keyboard brings into view (`scroll_margin`), so a focused field shows whole.

**Enter presses the button that has the ring**, as Space does. Rune presses a button on Space only, and a view that holds the keyboard has a key handler on an ancestor (the diff's line takes Enter to start a note), which is asked first; so every button of a bar, a toolbar or a lone Tab stop ("Cancel", "Add note") is built with `buttons::member`, which answers Enter itself with the Space it stands for. A dialog's confirm is the exception, on purpose: it opens on Cancel, and Enter in it presses nothing, so a stray Enter can never confirm or send. The Changes view's mode switch is a `toolbar` of tabs, not a `tablist`: a letter typed with the ring on it is the view's key (`o`, `r`, `w`), never "move to the tab that starts with it".

**A text field in a card is a Tab stop of its own** (`rundr_ui::roving::field`): a card is one roving group, and Rune never roves out of a field (the arrows, Home and End stay with the caret), so a field that was a member would trap the keyboard in it and leave what comes after it in the card unreachable. Every field of a page wraps itself in `roving::field`; the card's other controls stay one group, reached by Tab and the arrows, and a test walks every Settings section from the page's region and fails on a control it cannot reach.

### An agent's state

One function draws an agent's state for every surface: `rundr_ui::agent_mark::agent_mark(k, key, state, size)` (a row's end slot, a tab's, the rail's corner, the peek, a sub-agent's row, the boot preview, a toast's lead, a send line's lead, a page header's status). **Five marks, the one table:**

| State | Shape | Ink | Moves |
|---|---|---|---|
| Working | a 3×3 dot grid whose lit head turns (the kit's radar at 24 pt; `agent_mark::busy`, which `widgets::spinner` draws too: one busy form per size) | `icon` | yes, the only one |
| Idle | a hollow ring | `icon_faint` | no |
| Done | a check: **done, of an agent or of reading, is this mark and no other** (`success` is "passed") | `accent` | no |
| Needs you | a solid triangle | `warning` | no |
| Failed | a cross | `danger` | no |

*Starting* is the Working mark, with "Starting" in the tooltip and in the row's words; *waiting on another* is the Idle ring with words ("Waiting on #8"): `AgentState::from_word` and `status_words` map the core's seven words to these five. Three sizes: `MarkSize::Dot` (7 pt: a tab's end slot, the rail's corner), `Glyph` (14 pt box, the shape 10 pt: a row's slot, the peek, an activity row)
and `Badge` (24 pt, ringed in the state's ink: a failed or waiting composition). Each state is told from the others by **shape before colour**, at 7 and 14 pt and at 1x (`scripts/look.sh`, the `agent-states` story, rendered at `--scale 1`). **The caller keys the mark** (`key` is required; the element is `<key>-<state>`), so two marks of one state among siblings never collide; **a lead slot has one box size for every state** (a send line's lead is 14 pt whether it waits, works or is answered), so the words do not move when the state does. A saved window (or Reduce motion) draws Working as a still grid, never a ring (a ring is Idle), and every mark at 45 %.

**Who may draw a hollow ring or a solid disc.** The solid `accent` disc is the unread dot, and nothing else (done is a check, needs you a triangle). **No element draws an agent's or a task's state except `agent_mark` and `board::list::mark`** (the `by-hand` kind of the `leftovers` guardrail counts a 7×7 disc drawn by hand). A hollow ring is Idle; the "would be active" ring of an automation that is on but not listening is the one other use, in `icon` at 55 %, and says why in words. **An automation's dot** (`automations-ui::parts::dot`, the Board's `mark` too) is drawn in the same inks as the sidebar: `icon` for what is on or working, `faint` for what the person paused, the warning ink for what waits for them, the danger ink for what stopped by itself, a ring for what is finished or off; never `success`, which is "passed".
The Board's task states are tasks, not agents, but the two that share their words with the agents' take the agents' marks (**Needs you** is the triangle, a claim that is looked after is the **Working** grid: `agent_mark` at `Glyph` in `board::list::mark`); the rest keep the 8 pt dots and rings of `board::list::mark` (a faint dot for a claim nobody looks after, a ring for what has not started or is over), which are the one other place a solid dot or a ring may mean something else; the Board area says what each means in words beside it. **`warning` is only ever "you are needed" and `danger` only ever "it failed", and the one live microphone** (a `danger` dot before "Recording…", a `danger` rule under the header of the pane that is heard, and the same dot on the tab that holds it when it is not shown), inside the kit as well: a time that is running out ("under 1 min left") is plain text.
The words ("Needs you") are the row's tooltip and the mark's accessible name (`AgentState::words`). The Board host's logo of a program is `program_mark`. Story `agent-states`.

### A thing that failed, a thing that waits

`rundr_ui::problem` is the one composition for a pane, a page or a card that has nothing to show: **`Failed`** (a terminal that will not start, a boot that fails, no agent to write a walkthrough, git busy, a change that cannot be read) and **`Waiting`** (a terminal still starting, a walkthrough being written). It sits where
the empty card sits: a column at most 560 wide, under the top by **the smaller of 96 pt (`TOP_EMPTY`) and a fifth of the height**, never centred in its card, and it scrolls when it still does not fit (a terminal pane 200 pt wide). **In a dialog or a card of its own the composition starts under that surface's padding** (`Failed::hugging`: the dialog is as tall as what it says, with its own bottom padding), not 96 pt down. A failure says, in this order: the **mark** (`agent_mark` Failed, the 24 pt `Badge`), a **title** in sentence case that says what happened in a person's words ("Couldn't start the terminal"),
**one sentence** that says what to do, an optional **command** (`.command(..)`, a `command_block`) for a failure whose fix is a command, **the buttons**, then the **detail** (the raw error in `muted` mono with a copy button; behind "Details" when it is more than one short line). The buttons are `fix(key, label, press)`, the one filled button that does the fix, and `quiet(key, label, press)`, one ghost that **always says what it closes**
("Close pane", "Quit": never a second fix such as "Try again"), so a caller cannot pass two filled ones; the composition takes `.on(On)` for the surface it sits on (a dialog's `layer1`: its sentence, its detail and its command block follow); they wrap, and in a column under 240 pt they stack at the full width. The filled button is never "Try again" when trying again cannot help: it names what can ("Choose agent…"). A wait is the working mark (it fades in after `LOADING_DELAY`), **a line** that says what is happening, what happens to what the person does **meanwhile**, and at most one quiet button. Stories `problem-failed` (200×260, 300×400 and 1,000×700), `problem-waiting`.

**One place for "nothing to show".** The empty state of a page or pane (`empty::state`: a title, a sentence, one action; the Walkthrough's "No walkthrough yet", its summary and the Files states) stands where `Failed` and `Waiting` stand (`problem::placed`: the same column, the same top offset) and is **one alignment: a centred column**, the `TITLE` role, a `BODY` `muted` sentence centred line by line (at most four fifths of the column), the action centred below: what `Failed` draws without its mark. No pane has a left-aligned block for it. Its action is the page's primary (`page::primary`, the contrast fill) or a ghost button, never the `layer2` plate, which is the disabled primary's look. The wait for a run (the Walkthrough while it is written) is `Waiting` with one quiet button ("Stop writing"), not a state of its own. A failure whose cause is a missing sign-in names the command that fixes it (`command`), keeps the library's long text behind Details, and its quiet button says where it goes ("Read the diff"). A list that says what is outdated says it in a word in the row's trailing slot, never only in a tooltip, and its head counts the rows it lists. A bar of icons never has two of one glyph: Go to file is a button in words from 1,000 pt of pane, else its magnifier, and Find in the file is then the cursor-in-a-box glyph.

### A page's frame

Settings, Automations and the Board share one frame (`rundr_ui::page`), **all three** with the header; Files and the Changes view are cards under the same tokens but have their own bars ("The Changes view's bar"). A page is a card (`card::area` + `card::raised`) with the header, a rule under it ("What gets a rule", rule 3) and a body. **The header** is 48 pt (`H_BAR`) over a 0.5 pt rule: back (28 pt, tooltip "Back to app" with an Escape cap), the title, an optional **count with its noun** ("11 tasks"; none is not said, except while the search has a value: then "0 automations" is the answer), then at the end the **search** (`page::Search`: the page gives the value and where it is kept; the kit draws the 28 pt, 200 wide field with its magnifier),
**at most one status** (`page::Status`: a kind and its words, the kit draws the mark; a page whose status is fine says nothing, so it has none) and the **primary button**, 28 pt high (`page::primary`). Settings' search lives in the header as the Automations' does; its nav column (in three groups, Look, Work and App) stays under it. **The app's sidebar is the same on all three pages**: as the person left it, and the rail in a window under 1,000 pt, where the page needs the width for its two columns. The header says where the person is while editing ("New automation", "Edit name"), and a running engine says nothing in it. The header's dim words follow `.on(On)` like every shared piece.
**The body is `page::split(k, key, side, detail_open, list, detail, to_list)`**. **It measures its own width** (the row keyed `key`, as the last frame laid it out; a caller passes none, so the breakpoints flip at the same place on every page): `Side::ListFirst` is the list in a 360 pt column (300 under 1,100 pt) with a 1 pt rule down its end, beside the detail in a column of at most **728 pt** (`DETAIL_W`: the page's one width; Settings' groups sit in it); `Side::InspectorEnd(w)` is a wide list and an inspector `w` wide at the end (the Board); `Side::NavFirst(w)` is Settings' nav column of `w` beside its section. Under 720 pt it is one column, the detail when `detail_open` and the list when not, **and the detail has the way back to the list**: a 48 pt strip over it holding `to_list`, a `page::back_to(k, key, "Back to the list")` the caller gives its press. The detail is the scroller's content: `split` builds the scroller. A page's empty state is `empty`, and a failure is `problem`.
Settings groups are `layer1` `CARD_INNER` cards under a 0.5 `ring_in(border_muted)` with a 0.5 `border` rule between rows, inset 16 (a row at least 48 high); **words in a group are `muted_on(Layer1, Base)`** (the `On::LAYER1` of the shared pieces); controls are the kit's. The Changes view is the same card under the same tokens, drawn with OpenCode's `opencode-ui` and `opencode-code-view`; its code view keeps its own greys (the diff's gutters and tints), which are the diff's, not chrome. Story `page-header` shows the three pages' real shapes and the narrow one.
**A page's banner** is one piece, `page::banner(k, key, Tone, title, body, actions)` (`page::banner_row` gives it the page's padding): a `layer1` card under the ring with the tone's mark, a title in the `text` ink (the mark carries the state, never a hue on words), a `muted` sentence and at the end the buttons that mend it. `Tone::Waits` is the Needs-you triangle (the engine is not running, automations are paused, a file will not read), `Tone::Failed` the Failed cross (a command that did not go through: "Couldn't pause "…"" with "Try again" and "Dismiss"), `Tone::Note` the muted info mark (not available here). **"The automation engine is not running" is the same banner on Automations and the Board**, its body "It stopped 2 h ago. Nothing runs until it is started." (`NotRunning::person`: never a process id). An empty page's mark is the page's own icon, the sidebar footer's (`empty::column(k, glyph, …)`: the clock, the checklist), not the terminal.

### A command a person runs

`rundr_ui::command::command_block(k, key, command, on)`: mono text on the layer one up from `on` (`layer1` on a card, `layer2` on a dialog's `layer1`) with a 0.5 `ring_in(border_muted)`, 6 pt corners, selectable, one line or several (a long one wraps at a space that is outside quotes, and anywhere only inside a word that is wider than the block: a quoted argument is one word, so `rundr board tasks cancel 14 "no longer needed"` is copied as it runs), with a 24 pt copy button at its top right that is a check for `COPIED_FOR` (1.5 s) after it copies. **The kit owns "copied"**: it remembers the block's key and the window's poll ends it (`command::tick`), so a caller keeps no field and no timer. A trailing line break is not copied: pasted, it would run. Use it wherever the way forward is a command
(the Board's `tasks approve`, an empty page's how-to, `problem::Failed::command`); never faint text with no way to copy it. Story `command-block`.

### Times

There are **no other ways to write a time** than `rundr_ui::when` (its words are `rundr-when`, pure, so the engine, the board's command line and the model, `rundr-change`, write their times with them too, through `rundr_kernel::when`; `rundr_ui::when` re-exports them and adds `stamp`): `ago` ("just now", "26 min ago", "1 h ago", "3 d ago", "11 mo ago", "1 y ago"; a time that has not come is "just now"), `until` ("in 23 h", "in under 1 min"; a time that has come is "now"), `left` ("12 min left", "1 h 59 min left", "under 1 min left", "expired": `duration`'s two units, so a person is told what is left, not half of it), `duration` ("under 1 s", "45 s", "1 min 59 s", "12 min", "1 h 5 min", "2 d 3 h": seconds only under ten minutes), `short` (`duration`'s largest unit alone, floored: "0 s", "42 s", "3 min", "1 h": the form for a column, at most 40 pt in `UI_SMALL_TNUM`, as the activity rows' times are; the full form goes in the tooltip beside it) and, as the tooltip's text, `full` ("5 Dec 2026, 09:34", the person's zone, read once; the text is made once per time).
A unit is a space and an abbreviation (`s`, `min`, `h`, `d` up to 59, then `mo`, `y`), floored, never "26m", "26 minutes" or "40 m". The words are lowercase fragments ("Started 26 min ago"); one that stands alone takes `capitalised` ("Just now"). The figures are tabular (`ty::UI_TNUM`, `ty::UI_SMALL_TNUM`); `when::stamp` (a past time) and `when::stamp_until` (a future one) are the text element with both. **A list of times wakes when a word changes**: a view that lists stamps asks its host for one redraw after `when::soonest_change(times, now)` (`next_change` of each: `tx.wake_after`)
while it is on screen, so "just now" never shows past its minute and a list of old times sleeps for hours; an idle window draws nothing else. Story `time-words`.

### Small things a person must hit

A pressable thing is at least **24 pt across each way** (`space::HIT`) to hit, whatever it draws: `widgets::hit_box` keeps the drawing (a 20 pt close, a 16 pt disclosure, a 16 pt text action) and its hover wash and takes no more room (a negative margin), so only where the pointer lands changes; the pressed wash is the whole box's. `widgets::slot_button` is the 20 pt slot button; the dialog's cross and the strip and send-line actions use it. **Keep 2 pt inside a clipping parent** (`card::clipped`, a scroller): the extra is clipped at its edge. Where two such things stand closer than 24 pt (the box overlaps the gap; the later one in the tree is hit there) say so where they are placed. Story `hit-boxes`.

What is not ours to resize is made 24 another way, and the census (`small-hit-kinds`) says what is left. **The switch** is 24 high to the pointer (`rundr_ui::switch::build`: its element is `HIT` high round the kit's 36 by 16 track). **The kit's tab close** is a 20 pt `IconButton` in `rune:crates/rune-kit/src/shell/tab_strip/tab.rs` (`SLOT`, `ControlSize::Small`): `widgets::hit_ring` puts four role-less boxes round it that take its press (the button stays the control a reader finds, and the ring never covers it), so a press 2 pt past the drawing closes the tab. **OpenCode's own** (the code view's gutter `+`, a toast's dismiss, the filter field's clear) are 24 in `vendor/opencode/patches/0026-*.patch`; the gutter's `+` is the line's own 24 pt, and it stands in a 24 pt slot between the number cell and the code that every line reserves (`vendor/opencode/patches/0032-*.patch`): under the pointer, quiet (the `icon` ink, no fill) on the cursor's line, filled on the last line of a held range, and never over a character of code. **The sidebar's resize handle** starts 2 pt inside the sidebar's edge, so a 24 pt box of an action 4 pt from the edge keeps its width. A card behind the front toast of a collapsed stack is drawn at 95 % and 90 % with its contents hidden: its controls have no role until it is in front. What stays under 24 in the census, with why: **a link in a line of Markdown** is the line's own box (22.4 high: 5 kinds; the line height is `MD`'s, which the walkthrough's layout plans with, `LINE`), **a task list's checkbox** is a read-only row of the same height (`rune:crates/rune-kit/src/markdown.rs`; the app sets `tasks_read_only`: nothing presses it) and **the kit's tab close** is 20 on the census, 24 to the pointer.

### Words

One name per thing; sentence case everywhere; the person's words, never the machine's. Say X, not Y:

- **Names.** *space*, not workspace; *request* (with the forge's own `!565` or `#12`), not "merge request" or "pull request" outside a forge's own wording; *agent* for the program that works, *terminal* for the pane; *Claude Code*, *Codex*, *omp*: **agents by their product names**, never a lowercase program name ("claude"); *Changes* for the view and "Open changes", not "Open change";
  *Refresh*, not "reload"; *Keyboard shortcuts*, not "Show the keys"; *Automations*, *Board*, *Settings*. One spelling: the docs write British ("colour", "customise").
- **Reviewing.** *seen*, not "read" or "scrolled past" (a line the person scrolled by); *viewed*, not "reviewed" or "marked" (a file or hunk marked as reviewed); *step*, with *excerpt* inside it, not "page", "stop", "block" or "part"; *done*, not "read", for a step ("1 of 4 steps done"); *note* until sent (then "as a comment"), not "comment" or "review"; *thread* for one forge item and *Discussion* for the section, not "comment" for a thread;
  *Updated*, not "Changed" (a file pushed to since viewed); *checks failing* ("1 check failing"), not "pipeline failed" or "job"; *unchanged lines*, not "unmodified", "collapsed" or "chunk"; *collapse* and *expand*, not "fold"; *not counted*, not "outside every total" (a lock file, a deleted or binary file: in the tree, in no total; a figure that has no lines to count says "not counted", never a dash); *Diff style*, not "Change style"; *Summary*, not "Closing summary"; *merges into develop*, not "targets develop";
  *Generate walkthrough* and *Regenerate walkthrough*, never "rewrite" or "replace"; *The rest* for what a walkthrough skips, not "Not on the tour".
- **Marks.** One ellipsis character, `…`, for progress and for a choice that opens a further step ("Choose agent…", never "..."). A sentence has a full stop; a label, a title and a button do not. A button says what it does or closes ("Close pane", "Quit"), not "Close" or "OK"; **a dialog that only shows something (the Machines list, the queue, the last output, what rundr sees) has no ghost in its foot**: the cross and Escape close it, and a dialog that asks (Add a machine) has "Cancel". One word per machine state, `rundr_core::machine_state::Reach` ("Connected", "Connecting…" for a machine that is reached and whose spaces have not come, "Asleep", "Not connected"), in the sidebar (no count beside it) and in the lists, in the muted ink beside the Idle ring (no dot for Connected; not danger words with a grey dot); **"Sign-in failed" is its own word in the danger ink** beside the Failed mark, because it needs the person, and the core's own word and error are the tooltip. **A name is drawn as it is**: a run that holds a space's or a program's name takes `ty::SECTION_NAME` / `ty::SMALL_NAME` (the tabular feature of `SMALL` and `SECTION` widens the hyphen of "herdr-core" into a gap), and the non-breaking hyphen is used only where a line may break (a toast's body), never on a page. **No warning words on the Automations page**: a row that waits for the person or holds a message says so with the Needs-you triangle and `muted` words, as the inspector does.
- **Numbers and times.** Decimal units: *MB*, not "MiB"; times as in "Times" (`ago`, `until`, `left`, `duration`), a unit with its space and its abbreviation.
- **No machine names** in a person's text: no ids ("t2", "s2", "H2"), "nodes", "pid", no lowercase program or service name in a sentence ("herdr-core" is "the terminal service"); a raw error is the *detail*, `muted` mono, below a sentence that says what to do. One name per thing in a title and its button ("No agent to write the walkthrough", "Choose agent…").
- **Length.** A description is one line of at most 80 characters; the rest is a tooltip or the docs. A title is a few words and a dialog's is a short question ("Send anyway?"). Keycaps are written once, in "Buttons, keycaps, tooltips".

### Send lines, queue strips and the "would be active" dot

What became of a send to an agent is one quiet line, drawn alike under a note's card, in a notes-list row, under an Ask's result and in the Overview (`rundr_ui::send_line`): a lead (`agent_mark`, always the 14 pt box: the Idle ring while it waits its turn, the Working mark while the agent works, the Done check when it was answered, the Needs-you triangle when you are needed, none when it is not known), `UI_SMALL` words in the dim ink of the surface (`send_line::line` on a card, `line_on` elsewhere; `text` when you are needed), and small text actions (`UI_SMALL`, `text_base`, `hover` wash, 24 high) after them.
In a row of a list the words are one line that fades at the cut and the actions are left to the card. A queue's strip in a pane header (`rundr_ui::pane::queued`) is the same ring, the words in `UI` `text_muted` and a "Show" action, and sits beside the automations' warning-dot strip (which waits for a decision) without being mistaken for it. The same hollow ring means **"would be active"**: an automation that is switched on but not listening (the engine is down, or older) shows a hollow `success` ring at 55 % in the list and the inspector, never the filled dot, and its words say why.

### The Changes view's bar

Under the side panel's strip (48) there is **one** bar (48, `H_BAR`, 12 in, a 1 pt `border` rule inside its 48: OpenCode's toolbar) for all three modes: two bars of chrome above the code, as OpenCode has (its strip, then one toolbar), not three. The same height in the same place in every mode, so switching modes does not move it. Anatomy, left to right: the **mode switch** (`rundr_ui::view_bar`), the mode's own controls (Review: the tree toggle, the source and its totals, the arrows and the index, the chips; the index is `1/4`, its own run in `COUNT`, then **one phrasing of the viewed figure at every width, "N of M viewed"**, M being the files that count, the one count of files (`rundr_change::count::FileCount`: the Review tab, the panel's tab, the bar, the Summary and Your review all write it; a file that is not counted is said where a person would wonder, "2 not counted (Cargo.lock, legacy.rs)"); Walkthrough: the steps button, the arrows, the speaker; Overview: nothing, the page says the request), a space, the mode's controls at the right (Review: expand/collapse, the layout pair, viewed; Walkthrough: Open in Review and the Read | Play pair, two 28 pt tabs in words as the mode switch draws its own, the one that is on in `layer2`; a play triangle is only the transport's), then the notices' chips, the spinner and `⋯`. Controls are the 28 pt ghost icon buttons of the system, a pair is a 80 pt `layer1` group with the half that is on in `bg_base`; every control has a tooltip with its key.

**The switch** is Review · Walkthrough · Overview, keys `1` `2` `3` (the order the view opens in: Review), in three forms chosen by the panel's width alone (`rundr_change::bar::switch_form`): from 840 the three tabs in words with their counts, from 640 in words, below 640 a segmented control of three icons (a 96 pt `layer1` track, the half that is on in `layer2`, the system's selected segment). A mode never changes it. **What gives way** around it, in a fixed order per mode (`rundr_change::bar::order`, table-tested at each width): Review: the words of expand/collapse ("Expand all", "Collapse all") and of the layout pair ("Unified", "Split"), which become their icons; the viewed toggle's words; what fails in the request; the faint counts; the hidden-tests words; the way back; the index `1/4` (the viewed figure stays); the totals; expand/collapse; the layout pair; the source's name (it is its icon); the viewed toggle; previous and next file. Walkthrough: the request's number; Open in Review to its icon; the speaker; `Step 2 of 4` to `2/4`; the arrows; Open in Review; Read | Play to one button. Overview: nothing (the page's Request and Checks say what the bar would). A control that has gone is an item of `⋯` or has its key; nothing overlaps or is cut mid-glyph; the tree toggle, the steps button and the source's icon never go. The change's title is the Overview's page title and the panel tab's tooltip, not in the bar.

**The bar under the keyboard.** Three stops, in this order: the switch (tabs, ← and →), the mode's own controls after it (Review: the tree toggle, the source, the arrows, the chips and counts; Walkthrough: the steps button, the arrows, the speaker) as one roving toolbar, and everything after the space (the fold pair and the Unified/Split or Read/Play pair, "Mark as viewed", the request, the notices, the menu) as a second one (`change::header`, `roving::toolbar`; a member is `buttons::member`: the keyboard reaches it and a press leaves the keys where they were). A layout a panel has no room for (Split under 840 pt, `options::split_cramped`) is drawn unavailable: `icon_faint`, no wash under the pointer, its tooltip the reason alone. In the file tree and in Files' tree the cursor is `roving::cursor_row`: `row_active` and the inset ring, only while the keyboard is on the tree; the tree draws no ring of its own. Review's source picker lights a row with the arrows and skips the rows that cannot be chosen (`commitpick::lit_after`); Enter picks the lit one. A line of the diff under the pointer washes its number cell and shows the gutter's `+`, never its code; a range of lines selected from the numbers has its `+` on its last line, shown without the pointer, with the tooltip "Note on lines 12–13" (vendored patch 0031).

### Separators

"N unchanged lines" (the person's word; OpenCode's label says "unmodified", `vendor/opencode/patches/0023`): the sans at 13 on the 24 pt row, in `muted`, with the button in the gutter. The enclosing signature (`pub fn read_header(text: &str)`, useful, so kept) is **subordinate**: after the count, in the code font at its small size (11.5 / 400), in `faint`, on one line that fades at the cut and never wraps (`vendor/opencode/patches/0016`).

## Motion policy

**Instant unless it is listed.** OpenCode's rule ("Switching tabs is always instant", "Lists swap at once", "Results land at once: no row fades in or slides to its place", "at once while keys drive the dock") is how rundr is arranged, in `rundr_ui::motion`:

- The window's content (the sidebar, the titlebar, the panes, the pages, the side panel) is one `instant_changes` element: whatever appears, goes, moves or changes size inside it lands in its frame, whatever caused the commit. rundr does
  **not** call `tx.instant()` at hundreds of handlers as OpenCode does (814 sites there): one element and one rule do it, and a commit that nothing in the window caused (a poll, a result from another thread) is applied in its final state by rune anyway
  (`Tx::unprompted`; `poll` and `Host::post` no longer say `tx.animated()`).
- A key and a command (`Rundr::run_as`: a key, a button, the palette, a menu) make their commit instant before anything else (`motion::at_once`), colours included (`motion::colours_at_once`); a key being held lands the same way.
- What does move is a **named place and a named reason** (`motion::Reason`): the element is wrapped in `motion::animated` (the instant rule stops there), the commit that means it calls `motion::animate`. The `motion` guardrail counts both
  and every element with a transition, a spring, a flight or a track, per file with the reason each moves (`scripts/guardrails/motion-exceptions.txt`), and fails a literal curve or spring at a call site and a hand-made `tx.animated()`.

What moves, and how long (`rundr_ui::tokens::motion`):

| What | Reason / token | Time |
|---|---|---|
| The side panel opening, closing, maximising (by key or by press); what it shows lands at once | `Reason::SidePanel`, `PANEL` | spring 0.3 s |
| A menu or popover growing out of its trigger; it is gone in the frame it closes | `Reason::Popover`, `POPOVER` (the vendored popup's knobs) | 0.12 s |
| A toast taking its place, fading in and out, pulsing when a second one like it comes, and leaving when its time is up (a key or a press that closes it is at once) | `Reason::Toast`; OpenCode's `toast` (vendored values): the move a tween `(0.2,0,0,1)`, the fade ease-out, the content's fade, the pulse to ×1.025 and back, the exit down on `Spring::new(0.25, 0.0)` | move 0.28 s, fade 0.16 s, content 0.4 s, pulse 0.16 s, exit spring 0.25 (no bounce) |
| A number or a word changing in place (an agent's age, a count) | the vendored odometer, `roll::ROLL` | spring 0.36 (Motion's `visualDuration` 0.30 s), no bounce |
| The narrow window's sidebar drawer and its scrim | `Reason::Drawer`, `OVERLAY` | spring 0.24 s |
| A tab, a pane or a row dragged: what it passes steps aside, where it would land moves to its target, the drop flies to its place; the dragged thing follows the pointer exactly | `Reason::Drag`, `Reason::Flight`, `CONTROL`, `flight()` | 0.2 s, 0.3 s |
| What is revealed by the pointer or the keyboard (a header's actions, a row's close and chevron, a card's hover ring) | `reveal`, `conceal`, `fade_group`, `HOVER_FADE` | 0.15 s |
| The walkthrough player's own choreography: the figure's nodes rise and fade in, its framing and pan glide (content, not chrome) | `Reason::Player`, `OVERLAY`, `DISCLOSURE` | 0.24 s, 0.3 s |
| A loading indicator appearing | `LOADING_DELAY`, `LOADING_FADE` | after 0.25 s, 0.15 s |
| A loading indicator that has shown, once its work ends | `LOADING_HOLD` | held 0.3 s, then the rows land at once |
| The busy form turning (the grid's head, the radar), a busy tab's pulse | `agent_mark::busy`, the kit's `Spinner` and `TAB_PULSE` (tween 0.18 ease-out) | its own loop, 1.8 s |
| The sidebar peeking from a collapsed rail | `PEEK_DELAY`, `PEEK_IN`, `PEEK_OUT` | 0.08 s before, then 0.18 s in and 0.13 s out |
| The tab card (`TAB_PREVIEW_DELAY`, `TAB_PREVIEW_SKIP`: counts, not curves) | OpenCode's `tab_preview.rs` `OPEN_DELAY` and `SKIP_WINDOW` | after 0.75 s resting on a tab; at once when another card closed less than 0.5 s ago |

Everything else is instant, on purpose: the window's content at connect (no scale or blur entrance), switching a terminal tab, a side-panel tab, a Changes mode, a list or tree expanding, results landing (a diff, a tree, search results, request facts,
commits, checks, a discussion, a walkthrough's steps), a sidebar row changing with an agent's status, the selected-row wash, dialogs and the palette (OpenCode's `modal`: its scrim and layer are `Transition::none()`), the find bar, a pane arriving with
its tab or splitting, closing or zooming by a key or a press, a switch, a segmented control, a jump to a line, anything while a key is held. Hover fills are instant both ways (the window's root carries `hover_motion_within(INSTANT, INSTANT)`).

**Reduce motion** is a setting (Settings › Appearance › Reduce motion: System, On, Off; default System, which follows the system's own preference: the XDG portal on Linux, the accessibility switch on macOS). It is resolved in one place
(`rundr_settings::ReduceMotion::resolve`, handed to rune by `views::view` and to what runs by hand by `motion::set_reduced`). With it on, every motion in the table lands at once: `motion::animate` makes its commit instant,
`motion::animated`, `motion::transition` and `motion::curve` give the place nothing to play, the player's pan cuts. The busy ring holds one still pose (rune's `Spinner`, as OpenCode's does); a loading indicator is shown when it mounts.
**Everything settles.** No motion keeps the window drawing once it has landed: an idle window draws no frames (`app/tests/all/slow/idle.rs`). **A terminal's grid changes once.** A pane's flight draws the frame at its landed size cropped
to the moving rect (`matched_crop`); the grid is fitted once and the program gets one SIGWINCH.

## Boot

The window is there at once: the first frame of a launch is the window as it was, drawn from a small saved snapshot (`boot.json`; `docs/architecture.md`, "Performance"), before the core has answered. The core's
layout then replaces it in one frame, with no motion (the window's content is instant). What the preview shows, and how it says it is not live:

- **The same views, the saved model.** Spaces, tabs, how each tab is split, the panes' titles, the agents' words, the folders' branches. No terminal contents were saved, so a pane is the empty pane a terminal
  that is attaching has: its mark and one faint line.
- **Statuses are faint and still** (`rundr_ui::stale`, 0.45 of their ink): a working ring does not turn, a busy tab does not pulse, a dot is a dot at half strength. A status is the one thing in the preview that may
  no longer be true, so it is the one thing that is drawn as a memory. Nothing else is dimmed (OpenCode's own preview is not either).
- **Quiet for 300 ms, then one mark.** A connection quicker than that shows nothing. After it, the empty pane of a terminal says "Connecting to the terminal service…" once (`Rundr::pane_wait`, no spinner, nothing in the titlebar); a key typed
  before the core answers shows it at once, as a refused command says why in a toast. Nothing else changes when the core answers: the mark goes, the statuses take their ink and turn.
- **A refused connection** shows the failure card (the same words, Try again) over the preview, which is dimmed behind it (`failure::over`). The first launch has no preview and shows the card that says it is
  connecting.
- **Safe while it is a copy.** No terminal is attached, nothing is written to the core or the disk, a key is dropped (never held), and only the window's own commands run (Settings, the palette, the sidebar toggle;
  a command that would act on a terminal answers "Still connecting to herdr-core").

The pair `boot-connecting` and `boot-live` (`scripts/look.sh`, the `perf` area; `rundr --scene boot-connecting`) is the swap: they differ in the panes' line and the four statuses, nothing else.

## A terminal that is starting

A terminal that is being asked for is an empty pane (`rundr_ui::empty::starting`: the same card as the terminal that replaces it, the same size, in the same place, instant): its **header carries the title it will have**, and the body is the mark. The one busy ring (`widgets::spinner`)
mounts with the pane and fades in only after `LOADING_DELAY` (0.25 s), so a terminal that comes in a few milliseconds shows nothing but its title; `LOADING_HOLD` is not used (a ring held over a terminal that is ready would delay the terminal). After 2 s it is a wait (`problem::Waiting`): "Still starting…", what typed text did not do (a sentence), and a quiet **Cancel**; failed it is a failure (`problem::Failed`): "Couldn't start the terminal", "Try again, or close the pane.", the reason as the detail, **Try again** and **Close pane**. Nothing animates but the ring. Scenes `term-starting`, `term-still-starting`, `term-start-failed` (`scripts/look.sh terminal`).

## What is hover-only

On `HOVER_FADE`, shown by the pointer or the keyboard being in the group: a pane header's zoom, split, ⋯, the automation's words and the dictation mic; a tab's ×; a sidebar head's `+` and sort; a space row's change chip; an agent row's age and
chevron. **What moved to a tooltip or a menu**: the words "Open changes" and "Open files" under 1,100 pt (the buttons' tooltips and the palette), the "Needs you" pill (the mark), ahead and behind in words and the request line (the row's tooltip and menu), placeholder sentences (the empty card). **Never hover-only**: close on a pane, a recording that is on, a warning dot for a message waiting on a terminal.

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
| Panels | panes stay a tiling tree of cards; the Changes and Files panels open in a side region beside it (its own card, see "The side region"), never over it unless maximised; no 696 pt column in a terminal |
| Selection, find | the terminal's own washes (`look::terminal_theme_of`) |

The grid size is told to the program once when the view first fills its card and again only when the card's size or the inset or the font change (`crates/rundr-term/tests/all/element.rs`).

## Themes

Every one of the 47 themes works in its light and dark half: every text role (`text`, `muted`, `faint` and the text form of each hue) is 4.5:1 on `base` and on `deep` (the `*_text` forms are not moved to read on `layer1` and `layer2` as well: that would grey a hue by up to 67 in a channel in onedarkpro and alabaster dark, so a word there takes `words_on`), and is held to a least contrast on every surface it is drawn on, computed from the tokens (a test of `tokens/colors.rs` owns the words on `base` and `deep`, the dim ink and `words_on` of every hue on every wash and layer, wherever `text` itself reads there; `scripts/guardrails/contrast.mjs` owns what the test does not: `text` on `layer1`, `layer2` and the selection wash at the same 4.5:1, a code view's line number 3:1, the diff inks on their washes, a search hit's wash told from its surface by 1.25:1, the hairlines 1.04 and 1.06:1); the shortfalls that remain are the ratchet `scripts/guardrails/contrast-exceptions.txt`, which only shrinks. The ground,
card, hairlines and elevation come from each theme's own `Pal`; the cards of a light theme are told by rim and shadow. Scenes take `--theme dark`, `light`, `<id>`, `<id>:light` or `<id>:dark`.

## Rules

1. **Tokens only** (above). No colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`; no border, radius, shadow or duration at a call site. The raw numbers left in views are layout metrics.
2. **Kit components first.** Build by hand only what the kit lacks; when a kit component fits and rundr has its own, delete rundr's. The exception is the **checkbox**: the kit's unchecked box has no edge that shows on a dialog's or a card's fill, so the one checkbox the window draws is `rundr_ui::checkbox::checkbox` (a 16 pt box ringed in `border_strong`, filled with `text` and carrying a check in `bg_base` when on), used by every dialog and card that has one (the Review dialogs, Files' ask, the paste question, the Automations editor). **It is a Tab stop and Space presses it** (`focusable`, the pointer's press focuses it): a form is completed with the keyboard, so "I approve this exact command" is reached by Tab. The **switch** is the same exception: the kit's on-state is the accent fill, which the window keeps for the unread dot, so every switch is built through `rundr_ui::switch::build` (on in `text` with a `bg_base` knob, as the checkbox is). A visual piece that two features need lives in `rundr-ui`, not in each.
3. **One accent per screen.** `ButtonVariant::Contrast` marks the one thing a screen asks of the person, in a dialog too (never the accent blue); `Danger` is for a destructive confirmation and names the action, and its dialog opens on Cancel. Status colours are states, not actions and never a header's text.
4. **Fills are instant; what appears fades; nothing else sets a hover motion** (Motion policy).
5. **Floating surfaces are raised, not outlined.** A 1 pt border is not elevation.
6. **Every icon button has a tooltip**: its label and, where the live keymap binds the command, its keys as caps. A button whose key acts on something else than its target shows the label only.
7. **Copy.** "Words" (above): sentence case; one name per thing; one character for an ellipsis, `…`; the action's name on a confirm button, never "OK"; times only through `rundr_ui::when`.
8. **Menus are drawn** on every platform (`opencode-ui`'s popup), never rune's pop-up menu.
9. **State machines.** Behaviour with phases is one `enum State` and one `step` (`docs/architecture.md`).
10. **A drag selection** (a range of lines selected by a drag) washes whole rows, gutter included, in `selection`; the same 2 pt `accent` bar that marks a note's anchored lines runs from its first line to its last; the action on the range (the `+`) sits on its last line and its tooltip names the lines.
11. **Verify by looking**, in light and dark, headless (below): `scripts/look.sh`. There is no test of how the window looks; do not add one.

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

**Poses.** A still of a scene at rest never shows a hover wash, a revealed control, a focus ring, a pressed button or an open menu with a row lit, and those are what a person meets all day. A **pose** is a scene plus a short script of
input, named `scene@label` (`split@header-hover`) and declared by element key, never by coordinates (`rundr_kernel::poses`): `Hover(key)`, `Tap(key)`, `Press(key)` (stays down), `Drag(from, to)`, `Key(name)`, `Chord("ctrl+k")`,
`Tab(n)`, `Focus(key)` (the keyboard reached by Tab: **the runner finds the count**, pressing Tab until `key` has the keyboard, to `TAB_CAP`, and fails if it never does, so a changed tab order moves a pose and never breaks it; `scripts/pose-tabs.sh POSE` prints it), `Region(word)` (F6 or Shift+F6 from the window's start, so a `Focus` after it counts from the region's first stop), `Expect(key)` (where the keyboard must be after the keys before it: the arrows of a roving group, F6), `Type(text)`. `rundr --pose NAME` draws it (it writes `pose-script.json` and `pose-expect.json` in `RUNDR_HOME`, which it refuses to run without: point it at a folder of your own; the run fails when a key a `Hover`, `Tap` or `Press` names is not in the tree, because then its input never landed; like `--scene` it is in every build, not gated), `--list-area AREA` lists it
(`pose NAME`), `scripts/look.sh AREA` renders it dark and light **with the pointer drawn where the script left it** and the keys as keycaps, and `scripts/census.sh` measures it like a scene, in lines of its own (`pose-…`, so the scenes' counts do not
move). The census adds **`pose-far-stops`** (poses whose `Focus` takes more than 6 Tabs: a control the keyboard reaches slowly wants a roving group or a `Region`), **`pose-focus-clipped`** (a ring with a side missing, as a scroller cuts it: the pixels along one edge do not change when the window loses the keyboard) and **`pose-focus-unseen`**: a pose in which the keyboard's focus is on an element (the tree's `focusVisible`) with no indicator a person can see; the tree does not carry the ring, so the pose is drawn again with
the window not in front, and again without the steps that move the keyboard, and the pixels within 4 pt of the element must differ in one of them (`scripts/census-focus.mjs`, self-tested). **A new hover-revealed or focusable piece gets a pose**
in the poses file of its feature (`crates/features/*/src/poses.rs`) or, for the window's areas, in `crates/rundr-kernel/src/poses.rs`; a control the keyboard cannot reach (Tab never lands on it) cannot be posed with `Focus`, and that is a finding, not a gap.

**The census** (`scripts/census.sh`) renders the element tree of every scene and story, dark and light, headless, and counts what the trees say: text runs under 4.5:1 and under 3:1 on what is painted under them, the distinct type styles and
weights of the scenes, the kinds (and the number) of pressable thing under 24 pt on a side, the kinds (and the number) of pressable or editable thing with no accessible name, the pressable or editable things a later element that takes input covers (`covered-controls`: a press there lands on the wrong control, at 860 pt wide too; a modal, a menu, a toast stack and the float cover on purpose and are not counted there, `scripts/census.mjs` says what is), and the ones a toast or the float covers, across layers (`covered-by-floating`: a press under a toast lands on it). *Covered* (`scripts/census-cover.mjs`, its cases in `scripts/census-cover.selftest.mjs`) is: the cover takes the control's centre point, or a quarter or more of its box, or, for a small control (32 pt or less across both ways), a third or more of either side; so a thin strip or a corner along a small button counts and a 6 pt edge along a 300 pt header does not, and boxes that overlap by under 1 pt only touch. Every area's `covered-controls` is 0: a handle stops short of the control, or the control moves in by the handle's width, and the framework's warnings. *What is painted under a text* is what
a person sees: every box beneath its centre in paint order at its own alpha, a faded group (`layer_opacity`) as one layer faded over what lies under it (the renderer paints it so: a white label on a dark fill at 0.4 is 0.4 of white over the card;
checked on the pixels of a disabled button), and every box over the text composited too, except a box of 0.9 alpha or more and a modal's scrim (a key ending in `scrim`), which hide it: a hidden text is reported, not measured. A text under a
disabled control (found by the control's own path) is counted in a line of its own. Each count is a ratchet in `scripts/guardrails/census.txt` (`area/metric | n`): only areas are kept (the total over all of them is reported, not kept), a number
may only fall, and the number of trees and of text runs measured is a floor that may not fall except with `--update` and its reason in the commit (a deleted scene would lower every other count). A tree that is missing or does not parse fails
the run. `scripts/test.sh gate` and `changed` run `scripts/census.sh --changed`: the areas whose files the diff touches (`scripts/census.sh --areas`), seconds each; a rise or a fall of a floor fails, a number that could be lowered is reported.
`scripts/test.sh census` is `--all --strict` for a merge: it fails on a number that could be lowered too, and `--update` (which refuses a rise) brings the file down.

**Frame times.** A change to a view is also checked by its cost: `scripts/test.sh perf` (`docs/architecture.md`, "Performance") measures the stress scenes headless and holds each to its budget, and the palette's **Developer: frame times** draws the last second of frames in a real window (a debug build, or `RUNDR_DEVELOPER=1`): a graph, p50, p95 and max against 4 ms and 8.3 ms, and what animated. The overlay is a card in the corner (`rundr_ui::frame_times`), drawn only while it is on, and it asks for no frame.

**The leftovers** (`scripts/guardrails.sh leftovers -v`, `scripts/guardrails/leftovers-exceptions.txt`): every call that still does what a shared piece replaced (a word in a raw hue, a feature's own time words, own empty and failed states, own page header, own copy of a command, an accent fill that is not the unread dot, `widgets::keycaps(label)`, a state drawn by hand), by file and with what replaces it. The list is empty and a new call fails the guardrail; what a kind matches is the shape of the old thing (a column keyed `-empty`, not a keyed word; a press that copies, not a command that copies its result and says so; a 7×7 disc that is not the accent, which is the unread dot), and a shape it should not match is fixed in `scripts/guardrails/leftovers.mjs` with a self-test case both ways, never by renaming a key.

Checks: `scripts/test.sh fast` while working, `scripts/test.sh gate` before a push (the tests with a fresh `TMPDIR` and the leak check, the guardrails, their self-tests, clippy), `scripts/vendor-opencode.sh --check` when
`vendor/opencode/` changed. Tests are for harm, loss and silent wrong answers (`docs/architecture.md`, "Testing"); the look of a window is looked at.

**Crisp at scale 1.** A Mac without a Retina display draws at scale 1, where a stroke off whole pixels is a soft grey line. Terminal text is thickened like rune's own text (macOS only; `terminal_smoothing`), icons have strokes on half units
(`app/src/icons.rs` carries the app's own drawing of those rune draws soft), and surfaces the window centres have whole-point margins. Borders under one pixel are drawn as one (`HAIR`).
