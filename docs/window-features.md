# How the window's features behave

What the Changes view, the walkthrough, the Files pane, requests, the Automations page, Settings and the toolbox do, as they were built milestone by milestone, with the scenes and tests that prove each. It is
the behaviour of the pieces; how they are drawn (tokens, cards, components, motion) is `docs/design-system.md`. Where a paragraph here names an older value (a solid `border_weak`, a 268 pt sidebar, a 26 pt "Open changes" pill,
a band of `layer_02`, a Changes button that is drawn only while its tab is closed), the design system's current one is the truth: `border_muted`, 240, a 28 pt icon button, no band, a button that is always there and on while its view is in front.

The Changes view was drawn twice for a while (an older drawing and the OpenCode one); the older one is gone and the OpenCode drawing is the only Changes view.

**Tests named below.** Where a paragraph says a behaviour is "read back from `--tree`" by a test in the old `change`, `golden`, `design` or `motion` test files of `app/tests/` and the like, or has a golden "drawn on a Mac", that test is gone
(`docs/architecture.md`, "Testing": tests are for harm, loss and silent wrong answers; how the window looks and how its keys feel is looked at). The paragraph still says what the window does; look at it with `scripts/look.sh <area>`
(the scene it names is in an area). What stays tested in process, in `app/src/hosts/review_tests/` and `app/src/hosts/walkthrough_tests/`, is the rule, not the picture.


## The side region (Changes and Files beside the terminals)

Code: `crates/features/side` (the machine, the divider's gesture, the widths, the held resizes, what `ui.json` keeps, the strip, card and divider) and `app/src/side/` (the driver: the hooks of each panel, the keyboard, the commands, the scenes' states). The README's "The side panel" says what a person sees; this is how it is built.

- **State.** `Ui.side[space]` is `SideUi { state, terminal_width }`; `state` is the machine's `State`: `Closed`, `Open { tabs, focus: Terminal | Panel }` or `Maximised { tabs, by: Person | Narrow }`, with `tabs` = the panel in front and, when both are open, the one behind it. `step(&mut state, event) -> effects` is pure; its table test (`machine_tests.rs`) meets every state with every event (`Show`, `Toggle`, `Select`, `CloseTab`, `Close`, `Maximise`, `Restore`, `FocusPanel`, `LeavePanel`, `PressedPanel`, `Reveal`, `Measured`). `fits` (the terminals keep their 60 to 80 columns beside the panel) is measured and comes in as an event field.
- **One owner of the keyboard**: `State::owner()`. `Rundr::keyboard_key` gives a terminal the keys only when the panel is not the owner; `change_has_keys` and `files_has_keys` give the panel the keys only when it is. A press in the panel's card is `PressedPanel`; a terminal chosen by a command (a tab, a pane, an agent, `pane.go`, the toast's Show) or a press in its pane is `Reveal`; `side.focus` and Escape at the panel's top level are `FocusPanel` and `LeavePanel`. A maximised panel hides the terminals (alive, not drawn), so `Reveal` restores them if they fit and otherwise (a narrow window) closes the panel.
- **In front** is `Rundr::change_front()` and `rundr_feature_files::files_front()`: the panel in front of the region of the selected space (beside the terminals or maximised). Every reader of "the Changes view is shown" means that: coverage and the dwell (`change_reading`), the newer-commits notices, the request watcher's unread counts (`requests.rs`), the player and its voice, the file tree and the poll. A panel that stops being in front is let go of as the view was when its tab was left (`panel_hidden`, `panel_closed`: a look ends, nothing floats over it, nothing is read, the walkthrough pauses); one that comes in front reads nothing until a key is pressed in it (`panel_shown`).
- **Widths** (`width.rs`): `row` = window − sidebar − 2×8 − 8; the terminals' card is the stored width (dragged to between 40 columns and `row` − 320) or, by default, the terminals keep 80 columns (664 pt) up to 100 and the panel takes what it wants of the rest (480, 840, 1000), never less than 480: only to bring the panel to 480 do the terminals give up columns below 80, down to 60 (504 pt); the panel is the remainder. `fits` is `row ≥ 504 + 480` by default (the terminals' 60-column floor and the panel's 480) and `row ≥ the stored width + 320` for a width the person dragged. A terminal column is the grid's own cell width (`Terminal::cell_px`, 8 pt at the default 13 pt font), and a card adds the terminal inset (12 pt each side).
- **Breakpoints** are the panel's: the Changes tree is a sheet under 768 (`review::narrow`, `tree.card_w`), the Walkthrough's rail folds under 900 and Play stacks under 1 000 (`read::rail_folded`, `play::stacked`), the split diff falls back to unified under two halves of 420 (`rundr_change::layout::split_fits`), the Files pane takes turns between its tree and the file under 768 (`files::view::panel_narrow`), the Changes view's bar draws its mode switch as three icons under 640, its tabs' counts under 840, and gives the rest up in a fixed order (see "The Changes view's one bar").
- **Resizes** are told to the core as the grid changes; while the divider is dragged they are held (`hold.rs`): at most one flush every 50 ms and one at the end, so a 1 s drag sends at most 21 per terminal and never more than the columns it crossed.
- **Scenes**: `side-closed`, `side-changes`, `side-changes-terminal` (keyboard in the terminal), `side-changes-split` (beside three panes), `side-files`, `side-both-changes`, `side-both-files`, `side-maximised`, `side-narrow` (the same state as `side-changes`: at `--size 700x500` it maximises itself), `side-dragging` (the divider's pill). `scripts/look.sh shell` draws them; the region is in `look.sh changes` and `files` through the scenes from before it (maximised).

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
(that, part way read), `change-empty`, `change-loading`) are drawn from
literal data, with no git and no network, so keys and presses run on them the same way; their sessions are read from and written to `$RUNDR_HOME/explain`
(coverage a scene already has there is left as it is, so a second run over the same home starts where the first stopped). The dwell is `RUNDR_EXPLAIN_DWELL_LINE_MS`
(a headless run steps the app's clock virtually, so waits in a script are exact). A headless run ends without the app's quit hook: coverage reaches the
disk by its 150 ms debounce, so a script leaves the debounce time before `--at`.
The titlebar's Changes button is the element `titlebar-changes` (always there on a space; on while the view is open in the side region). The Changes view is a **panel of the side region** (below), not a tab: the scenes from before the region (`change-*`, `files-*`) draw their panel **maximised**, the whole main area, so their content is what they show; the scenes about the region are `side-*` (below).

`change-commits` is a change of three commits with no git (`crates/rundr-change/src/fixture_commits.rs`: the diffs are made from the file texts, and the table of which commit wrote each line of the range is the data `git blame` would give), All changes
with the source picker in the toolbar; scripts open the picker (`space c`), press its rows, filter it, go with `] g` and `[ g`, see a commit's lines seen by dwell raise both figures, and tick its file with `M` to tick its row. A
script's commits are the ids `a1a1a1a…`, `b2b2b2b…` and `c3c3c3c…`; their ages are counted from the clock at the start of the run (2 hours, 26 hours and 5 days), so the pictures read the same on any day.

`change-notes` (two saved notes, a selection of two lines), `change-compose` (the composer open under
that selection, a note being typed) and `change-summary` (the summary of a part-read change with its two notes) show the notes. The file list, a file's text and the
repository search a scene needs come from the fixture behind the same seam the loader uses (`crates/rundr-change/src/blobs.rs`, `Blobs::Fixed`), so `space f`,
`space g` and the file buffer run in a scene too (a scene's search runs the same matcher as the real one, `find::Matcher`, over the fixture's text: `re:` still says regular expression).
A script holds Shift for a press with `{"hold": "shift"}` and lets go with `{"hold": ""}`.

`scripts/look.sh --all` renders every scene in both appearances; the pictures are looked at, not compared with kept goldens (`docs/architecture.md`, "Testing"). A scene's terminals
use IBM Plex Mono for the terminals (the app ships it, so the machine's fonts don't matter) and OpenMono, the default code font, for everything that is code; a scene's settings are `Settings::default()` (see "Scenes show the defaults").

No test reads outside the repository. A test's input is a file in a `fixtures/` folder next to the code that reads it (`app/tests/fixtures/`: three walkthroughs a model wrote for rundr and nudge, 37 KB, and the
walkthrough whose node labels wrap, 12 KB), and `scripts/guardrails.sh no-desk` fails on any file that names the designers' working folder, which git leaves out and a fresh clone does not have (the
documents that only say where a round of work was proven are listed in `scripts/guardrails/no-desk-allow.txt`).

### Motion

A scene with a script stops at fixed times (`--at`), reading
presented rects and opacities from `--tree` and the statistics rune and the terminals print:
the grid-size changes during a split and a zoom, animation reaching rest (`at-rest frames`, "the
window draws none"), and Reduce motion (Settings › Appearance: System, On or Off, default System, which follows the system's own preference; `RUNDR_REDUCE_MOTION=1` forces it on for a headless run, whatever
the setting says); `app/tests/all/slow/idle.rs` is the one test of it that remains (an idle window draws no frames, a grid changes size once per layout change). Most of the window lands at once and only what is listed in
`docs/design-system.md`, "Motion policy", moves: a person looks at it with scripts on the virtual clock: a script that presses at a time `t`, a snapshot at `t + 0.15` and one at `t + 0.5` (`--at`), compared byte for byte;
the differences left should be a terminal's cursor, a turning spinner and a tooltip that came after its delay. A scene has no core, so a split in one starts a
terminal that is only a name. To look at a motion that is kept, write PNGs at times inside it, in both themes:

```sh
target/debug/rundr --scene split --script zoom.json --theme light --snap out.png --size 1000x640 --at 0.6
```

Text and blending differ between macOS and other systems: look at every changed image.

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

### The Changes view's drawing

The Changes view is drawn on OpenCode (Rune)'s own crates: `opencode-ui` for the chrome and `opencode-code-view` for the diff (`vendor/opencode/`, patches in `vendor/opencode/PATCHES.md`). Its numbers are OpenCode's (a 48 pt bar under the panel's strip, 28 pt controls, 24 pt code and separator rows, a 33 pt sticky file header), its colours `opencode_ui::palette`, and every file is drawn with the tree's grey type badge, never a coloured logo.
The Changes view has **one 48 pt bar** under the side panel's strip, for all three modes (below); there is no row for a hunk header, no counts in the tree and no footer of key hints (the keys are in tooltips, in the `⋯` menu and in the keys help). What each part draws is in the `//!` header of its module in `app/src/change/` (`codeview.rs` is the map); `scripts/look.sh changes` and `scripts/look.sh walkthrough` draw its scenes.

- **A line a note is on** keeps its added or removed tint under a wash of the accent at 6 %, a line in the selection under the accent at 20 %; the bar and the word marks keep the diff's colours. A line that has been seen has a dimmer bar on its number.
- **A separator** is one 24 pt row with one button and one glyph centred in the gutter. A range with lines at both ends has one button that opens twenty lines at each end (as its words do, and Shift opens all); one end at a time is `z k` and `z j`.
  A hunk that has no separator above it (it starts the file, or the lines above it are open) shows its signature on a 24 pt label row of its own, in the separator's look.
- **Diff options** are a submenu of the header's `⋯` menu ("Diff options, file ticks and the updated badge", below). With whitespace changes hidden a whitespace-only pair is one row, a hunk of nothing else is one row ("whitespace only · N lines"),
  and the lines left out of the figure carry the caveat mark in the toolbar; hidden test files are in no row and in every total, with a chip ("2 test files hidden") that lists them again.
- **Expand all and collapse all** are an 80×28 pair beside the layout pair, on `z R` and `z M`.
- **Narrow.** Below OpenCode's 768 pt breakpoint the tree is a sheet over the diff that its toggle (or `space t`) opens, and a file chosen in it or a press on the scrim closes. Where the bar is short of room it gives controls up in one order (below), and each is an item of the bar's `⋯` menu or has its key.
  menu from then on: the expand-all and collapse-all pair, the layout pair (the menu's Diff options has it all along), the counts ("5 open", "2 notes"), the viewed toggle; the arrows, the index and the marks stay (`review::Folded`, `slice1b_tests.rs`).
- **Walkthrough** (`change/{walkview,stepsview,readview,play,excerpt,states}.rs`, scenes `change-read*` and `change-walk*`, tests `walk_tests.rs`) obeys the rules below (arrivals and the dwell that counts a step or an excerpt as seen, `p` `h` `l` `space s` `space p` `space m`, `a`, the questions, the rest, speech where the system speaks, the
  diagram's pan and framing, "Open in Review" and `w`, the replace confirmation) and is drawn as OpenCode draws a session.
  - **The step list** is the tree's column (240, a 48 pt header with `Steps`, `done/total` faint, 28 pt `‹ ›` and the 80×28 Read | Play pair; rows of 28: the number faint,
    the title 13/440 (530 for the current step), the file muted after it, the eye of a look-closely step and the check of a done one at the right; "The rest" under it as groups in
    the same rows). Under 900 points of card it is the `Step 4 of 4 ▾` button in the page's 48 pt header and a popover (`space s`).
  - **Read** is the page centred in at most 696: the title 17/600, the narration 14/440 on 22.4, the look-closely callout as a `layer1` fill with no outline, "Map · 6 nodes" as
    a collapsible row with OpenCode's triangle, each excerpt as an inline edit card (a 32 pt header: the grey badge, the folder muted and the name medium, `+1 −1`, a chevron that says
    "Open in Review" on hover; 24 pt rows; the caption above the card in muted 13) drawn by `opencode-code-view` with the walkthrough's notes and the person's notes hanging under
    their lines as in Review, "Also in this step" as 28 pt rows that open in Review, the questions as rows, and "Next step →" as the one filled button.
  - **Play** is two panes. Left (at least 400): the stage on the pane's fill, the narration (14/440/22.4, within 696, centred) and the transport capsule in the composer's anatomy (10 pt
    corners, `layer1`, 12 from the pane's edges: play as the one filled 28 pt button in the look of the composer's send button, a scrub line with a dot at each step, the time, `1x ▾`).
    Right: the step's excerpts under `Step 2 · parse.rs` and "Open in Review"; the lines the narration has reached (the runs of changed lines share the narration equally, in order)
    are washed as a selection and scrolled to. The divider drags (`=` `-` `\` move it from the keyboard) and its share is kept in `ui.json`'s `walk_split`. Under 1000 points of card the panes
    stack (stage, narration and transport above, the code below, the divider horizontal), which keeps both usable at 1000x700.
  - **States** are a title, a muted sentence and the one next action, at most one filled button: no walkthrough yet (Generate walkthrough; Read the diff), being written (the phases as rows in
    the list's place, the ring in the header, the tab `Writing… 2/5`, a faint Cancel), failed (Try again; Choose model…), a summary only (Try again), stale (in Walkthrough mode one 32 pt row at the top of the list with
    Regenerate; the other modes have a chip), written with instructions (a quiet row with Edit…), and a regeneration that failed over a walkthrough that was kept (a row with Dismiss).
    The generator reports phases, not steps, so what arrives while it writes is the phases.
- **Overview** (`crates/features/overview/src/view.rs`, scenes `change-overview*`) is one column of at most 696 (the width of OpenCode's settings pages), centred: the request's title 17/600, one muted line of what it is (number, branch → target, author, age; "No open request for
  this branch" where there is none), the labels and the reviewers as small letter avatars with their state, then sections in the settings pattern, each a 28 pt head (title 13/530 and a muted count) over one `layer1` card of rows with hairlines between:
  **Checks** (one collapsed row "8 passing" while all pass, else a row per check, `N failing` in the danger ink in the head), **Discussion**, **Description**, **Commits** (the dirty tree is the row before them; a tick slot only
  where some commit has a tick) and **By kind**. No row is under 48. Keys and the cursor are the Overview's own ("The Overview", below: `o` opens the request, `]c` goes by section).
- **Dialogs** (`rundr_ui::dialog`, `app/src/views/dialogs.rs`, `summary.rs`, `send.rs`, `grep.rs`) are `opencode_ui::widgets::sized_modal`: Normal (480 wide, 6 pt corners, `layer1`) or Large (680 wide, 12 pt corners, `bg_base`), at most the window less 64 tall (and OpenCode's 368 or 600) with the body scrolling and
  the head and foot fixed, and a sheet from the foot under 768 wide. A title 15/530 with a close cross, `Cancel`/`Close` as a ghost button and at most one filled button. Escape closes the top one and gives the keys back to the view; no key but a press on the filled
  button replaces a walkthrough or sends a review (Enter in the confirmation does nothing). They are: *Send review* (a plain list of every comment in full, the unsent ones named under it, then the working and failed states), *Summary* (usage-style rows with 4 pt bars; a
  row goes to the first thing unread), *Replace walkthrough?*, *Ask the agent* and *Which agent?*, *Walkthrough instructions*, *Search the repository*, and the keys help (`?`, a searchable list in the palette's titles; a command with two chords is one row).
- **Menus, popovers and tooltips** are `opencode_ui::popup` and `popover`, never the kit's: the header `⋯`, the Diff options submenu, a note's `⋯`, the speed menu and the tree's funnel (Changed files / All files and the kinds, each with what it holds)
  are drawn menus of 28 pt rows with the row's keys as keycaps and a check at the right. They close on a pick and on Escape and hand nothing to a button: focus rests on an element with no handler (`host::SINK`), so a key that is not the menu's closes it and is the view's.
  The notes, steps, notices and source popovers use `list::under` (OpenCode's LIST look: r12, `layer1`, a hairline under the search row, 32 pt rows), and the source picker and the file jump (`space f`, `ctrl-p`) are that list with a search field.
- **Toasts** are `opencode_ui::toast` at the window's lower right (320 wide, a stack of the newest); a toast that offers something has its button ("Show terminal", "Open request").
- **The file buffer and the repository search** (`crates/features/review/src/buffer.rs`, `grep.rs`) are `CodeViewer` over a whole file with the added lines' tint and bar and the cursor's mark (patch 0009), and a Large dialog of file groups and hit rows.
- **States** (`app/src/change/frame.rs`, `states.rs`): loading is the header, the tree column saying `Loading…` in muted 12 and an empty code ground (no card, nothing to press); failed is a title, the reason and one filled `Try again`; empty names what it is compared with and has
  `Compare against…` (or `Show all changes` from a commit or the disk); another machine says so and has no spinner. A request that is being read has the ring in the header.

### The Changes view's scale

The kit has no spacing scale; the numbers the view names that OpenCode's presets do not give are in code in one place, `crates/rundr-change/src/layout.rs`: the spacing steps (`space`: `HAIR` 1, `XS` 4, `SM` 8, `MD` 12, `INSET` 14, `LG` 16, `XXL` 32), the heights of controls, which are the kit's sizes (`control`: `SMALL` 20, `REGULAR` 24, `LARGE` 28), the list row (`row::LIST`, 28),
the icon sizes (`icon`: 16 and 14), how far a dialog keeps from the window's edge (`dialog::EDGE`, 32, so a dialog is at most the window less 64 high), the side panels' width (`PANEL_W`, 280), the narrowest half of a split row (`MIN_HALF`, 420) and the type scale by role (`ty`: a card or popover title is the kit's `body_medium`, a row title `ui` 13 / 20 with `ui_medium` for the current row, a caption, hint, status word or detail `small` 11 / 12).
A padding, a gap, a height or a size in `change/` is one of these names, not a number; the kit's own metrics stay as the kit draws them. Where OpenCode's own crates draw (the header and toolbar, the code view, the dialog presets) the numbers are theirs.

### Where things sit

- **A diagram is framed on what a step shows.** The drawing is placed once for the whole walkthrough (so nothing moves between steps), which is why step 1 of a six-node walkthrough shows three nodes and leaves the room of the
  other three empty. `diagram::layout` scales a drawing that fits its stage to `min(1.6, 0.8 × stage width ÷ drawing width, 0.8 × stage height ÷ drawing height)`, never under 1 (`diagram::UPSCALE_MAX`, `diagram::FILL`; one that has to shrink
  goes down to 0.8 and scrolls). `diagram::framing` then draws the nodes a step has introduced (and the lines and labels of its edges) as large as 1.6 times the built size and the same four fifths of the stage
  allow, **centred in the stage both ways**: the stage's drawing is scaled about its middle and moved (`El::scale`, `El::offset`, both on the kit's disclosure spring), so a step that brings in a node glides to the new
  framing. A drawing larger than its stage is not framed: it scrolls to the step's focus (see `pan.rs`). Read's Map draws the same, in its own box.
- **Every dialog is at most the window less 64 high, whatever it holds** (`rundr_ui::dialog`: its preset's height, 368 for Normal and 600 for Large, and never more than the window less 64): the title stays, the body scrolls and the footer stays. The source picker's popover has the same height cap on its content. A body with no list of its own takes the keyboard when the dialog opens and `j` `k`, the arrows, `space`, Page Up and Page Down, Home and
  End scroll it; the dialogs with a list selection keep `j` and `k` for it, and the instructions' field keeps its arrows, a page key scrolling the body above its buttons.

### Diff options, file ticks and the updated badge

**The Diff options** are a submenu of the header's `⋯` menu (`app/src/change/menu.rs`, `crates/features/review/src/options.rs`; the menu is `opencode_ui::popup`, rule 9: a menu inside the window), enabled in Review: *Hide whitespace changes* (`space w`), *Hide test files* (`space h`), *Wrap lines* (`space l`), *Show discussion* (`space d`, only for a space that has a request) and the layout, *Unified* and *Split* (`space v`; see below).
Each is a checked item with its key as the item's shortcut. They are settings of the window (`settings.json`'s `change_hide_whitespace`, `change_hide_tests`, `change_wrap_lines`, `change_discussion` and `change_layout`), so every Changes view takes them (`Rundr::change_apply_options`), a hand edit of the file too (`reload_settings`), and a pick, a key, the palette's command and the file are one path
(`change.option`, `Rundr::change_set_option`). A scene never writes `settings.json` (`settings::write_atomic`), so the file is held by in-process tests.

**The keyboard around it.** The view has the keys while nothing is focused (its keys reach it through the window's `on_key`), and a menu or popover hands focus back to its trigger as it closes, where a focused button would take `Space`, the start of every `space …` sequence, and press itself again. So the header's buttons that open something floating (the `⋯` menu, the source picker, the notices) do not take the keyboard (`leaves_keys`: not focusable, a press leaves focus where it was; each has its key or palette command),
and however the menu, the file jump or the replace dialog closes the keys are the view's at once. A menu that is open (`opencode_ui::popup`) closes on a pick and on Escape, hands nothing to a button (focus rests on an element with no handler, `host::SINK`), and a key that is not the menu's closes it and is the view's, so `j` moves the cursor and `space w` hides whitespace changes as the item's shortcut says.
A press on the scrim of a popover or a dialog closes it and does nothing else: it does not reach the row under it. The walkthrough's own buttons are in the same class (see "Buttons", below).

**Hide whitespace changes** (rules: `rundr_explain::whitespace`; rows: `rows::Quiet`). Display only: the diff, its hunk ids, the notes and `coverage.json` are the same either way. A whitespace-only
pair is one untinted row (the added line's text and numbers; the removed line of a pair has no row, and a note under it follows its partner's place). A hunk whose every
change is whitespace only is one row (`Row::Ws`: "whitespace only · N lines") that opens like the separator of unchanged lines (a press, `Enter`, `z o`); a hunk with a note, the composer or the selection in it is never collapsed. The file's `+N −M` stay the real figures; the lines left out
(`rundr_explain::coverage::Excluded`, an argument of `summarize`) are in no total, `Cover::mark_via` drops them, the toolbar's figure carries the caveat mark `caveat-whitespace`, and the sidebar's chip is read with the same set.

**Jumps while whitespace changes are hidden** (`ChangeView::reveal`, `line_row`, `quiet_partner`, `row_lines`; `app/src/hosts/review_tests/ws_jump_tests.rs`). Every jump to a
line (a step in the walkthrough, "Open in Review" and `Enter` on a step, a note in the notes list, the summary and the keys that go to a place) goes to the row that stands for the line, and never to a row that is not there: a removed line
that is drawn with its added partner is the partner's row; a line in a hunk that is one row (`Row::Ws`) **opens it first**, as a press on it does (the person asked to see that code), and lands on the line's row; a jump to
a hunk, not a line (the summary's, a hunk note), lands on its row and opens nothing; the tree's jump to a file lands on its header. The rows washed after "Open in Review" are the rows that stand for the excerpt's
lines. `w` finds the step of a row by its hunk and of a pair's row by either line (the step the player is on wins when both hold). Search looks at the words of the rows that are drawn: it never looks inside a collapsed hunk or a collapsed file, as it does not inside a separator of unchanged lines. The scene is `change-spaces-steps` (the whitespace fixture with the changes hidden and `fixture_ws::walkthrough`: step 1 starts on a removed
half of a pair, step 2 on an added half, step 3 in a hunk that is one row, step 4 in a file that is one).

**Wrap lines** (`change_wrap_lines`, on by default; the one wrap setting: an older settings file's `change_next_wrap` is still read). Wrapped, a long line breaks inside the code column; unwrapped, the code scrolls sideways, with the wheel and with `z l` and `z h`.

**Split layout** (`crates/rundr-change/src/split.rs`: the pairing, pure; `crates/features/review/src/splitview.rs`: the layout the width allows, and `z l`/`z h`). `settings.json`'s `change_layout`
(`unified`, the default, or `split`) is the person's choice, put in by the same path as the other options (`space v`, the Diff options' *Unified* and *Split*, the toolbar's layout pair,
`change.option` with `layout`, the palette's "Toggle split view"). What a view draws is `ChangeView.split`: the choice, when the diff column (the Change card less the file tree, from the
card's own layout, so nothing waits for a built frame) is at least 2 × `layout::MIN_HALF` = 840 pt wide, or has not been laid out yet; `Rundr::change_fit_layouts` runs it before every frame and a change of the answer builds the
rows again with the cursor on its line. Where there is less the view is unified, the choice stays, and the *Split* item carries the hint "Split needs a wider view" (`options::SPLIT_CRAMPED`).

The rows are the unified model's list, with the pairs sharing a row: `Row::Line { f, h, i }` is named by the added line of a pair (the one line of any other row), `split::Mates` says which line shares a row with which (the
kit's `Line::pair`, which also gives the word marks; with hide whitespace on, whitespace-only pairs by `rundr_explain::whitespace`, whose partners win), `ChangeView::line_row` finds the row of any line, and every
consumer (dwell, step lookup, anchors, jumps, notes, selection, search text) goes through those, so nothing else knows there are two layouts. A file with one side (added or deleted) has no mates and is
drawn unified in one column (`ChangeView::split_file`). Pressing a half's number selects that half's line. `z l` and `z h` scroll the code sideways (eight columns). `change-split` draws it (`fixture_split`), and `app/src/hosts/review_tests/split_tests.rs` reads the rules back.

**The file's box and its count.** On a file's header a checkbox (`viewed`, role `checkbox`; shown on hover and kept once the file is viewed; tooltip "Mark as viewed (M)" or "Viewed (M)") and the toolbar's toggle for the file being read (`change-viewed`) are one act (`Rundr::change_tick`): ticking marks every hunk
that counts and collapses the file (its header stays, its name muted, the check kept); unticking takes the marks off (the lines that were seen stay seen) and expands it; a file read through by dwell is not viewed and not collapsed.
Files that are not counted (a lockfile, a deleted or binary file) have no box, and `M` on one says "<path> is not counted toward coverage" in a toast. The toolbar says where the cursor is and how many files are viewed (`3/7 · 2 viewed`). A file's `files` entry in `coverage.json` (`FileView`: `viewed`, `digest`) is written when its last hunk is marked and taken away when a hunk of it is unmarked; a refresh carries it
(`Cover::carry_files`), and a file whose digest then differs from its hunks' is "Updated". A file is viewed when ticked, that is, when every one of its countable hunks is marked; nothing else makes it so.

**The "Updated" badge.** A file that was viewed and was pushed to since is not viewed, and says so in the kit's warning tokens (the one place a warning hue is for besides caveat marks): the word "Updated" after the file's name in its header (key `updated`, tooltip "Updated: pushed to since you viewed it"), and the letter `U` (same tooltip) in the tree in place of the check. `change-wrap`, `change-spaces`, `change-spaces-hidden` and `change-ticks` draw
all of it; `app/src/hosts/review_tests/options_tests.rs` and `ticks_tests.rs` read the rules back.

### What progress means: seen, viewed, done

One measure per level, and the words are not interchangeable (`.desk/audit/WORDING.md`):

| Level | Measure | Made by | Drawn as |
|---|---|---|---|
| A changed line | **seen** | time on screen (the dwell), after a movement; or a manual arrival at a walkthrough step that stayed; or credit from a commit | a dimmer bar on its line number |
| A hunk | **viewed** | the file's box, or `M` (every hunk of the file that counts) | the Summary's "hunks viewed" |
| A file | **viewed** | its box, or `M` | the box on its header and the toolbar's toggle, and the tree's check; never a bar |
| A step | **done** | a manual arrival that stayed for the step dwell (its excerpts' lines are then seen), or its hunks marked | the step list's check; the Walkthrough tab says how many are done ("Walkthrough 2/4") |

- **The dwell only draws the thin mark.** It never ticks a file, never completes a hunk and never feeds the sidebar's chip. It starts only after a *movement* in the diff since Review was entered
  (`j`, `k`, `ctrl-d`, `ctrl-u`, `gg`, `G`, `]c`, `[c`, `]`, `[`, a wheel or trackpad scroll: `crates/features/review/src/gate.rs`, `is_movement`); a mode key, a source change (`]g`, `[g`, the picker), a jump in from another mode,
  a press on a header or a link and opening anything over the diff (a dialog, the picker, a panel, the composer, the search) are not movement and end the one that was (`ChangeView::forget_movement`). A scroll
  no key or press explains (the diff's scroll offset changed, with the same rows and the same viewport, outside the 0.8 s after a key) is the wheel. Auto-play counts nothing.
- **Viewed is explicit.** The Summary (`space e`) has a row for the files viewed, one for the changed lines seen, one for the hunks viewed and, where the walkthrough has look-closely steps, one for those done, over the countable hunks, so
  they cannot contradict the rows; a press on a row goes to the first thing of it not read yet. The sidebar's chip is a ring of the share of the files that count that are viewed (a green disc when all are);
  its tooltip has "1 of 3 files viewed · 12 of 40 lines seen". Review's toolbar says where the cursor is and how many files are viewed (`3/7 · 2 viewed`). A commit is ticked in the picker when all its
  files are viewed in its own view, or all its countable added lines are in files viewed in All changes (the half mark is the second, for a commit that also removed lines).
- **Credit** (blame) carries seen lines, and the marks of a hunk marked in a commit's view, between a commit and All changes as before; it never makes a file viewed in All changes.
- **Storage** is `coverage.json` as before (`hunks[].seen`, `marked`, `via`, and `files`); old files load. A file that an older rule counted as viewed by dwell (every line seen, no mark) is not viewed now: its lines
  stay seen, and a toast says once per space and run "Files now count as viewed only when you tick them" (`ChangeView::unticked_reads`, `coverage::read_through_unticked`). Unticking clears the marks, not the seen lines.
- **Walkthrough.** A step is done when its page or step was reached by hand and stayed for the step dwell (1.5 s), which marks its excerpts' lines seen (`via.walkthrough`) and counts the step done; it ticks no file.
  Auto-play counts nothing. A step whose excerpts hold no changed line is done only by marking its hunk. `coverage::step_done` is the one rule (the step list's box, the Summary's look-closely row and the export's
  "N of M done" read it).
- **Tests:** `app/src/hosts/review_tests/gate_tests.rs` (each movement key, what is not movement, the wheel, the two audit journeys: passing through Review to a failing check leaves 0 files viewed and only the lines moved over;
  two `]g` hops mark nothing), `crates/rundr-explain/tests/all/coverage.rs`.

### One commit at a time

The first control of Review's controls in the bar is the source picker (`crates/features/review/src/commitpick.rs`: the rows and the keys; `crates/features/review/src/source.rs`: the drawing, in OpenCode's list look). It says what is shown ("All changes · 7 commits", "3 of 7 · the subject") and its popover, a filter over a list, has a row for All changes and one for each commit of the range, newest first: the short id, the subject, how long ago, `+N −M`, a `merge` mark for a merge (read against its first parent)
and a tick once every line of the commit that counts has been seen. The filter finds a commit by its subject or its id; `space c` opens the picker, `] g` and `[ g` move through the sources without it, and the control does not take the keyboard (`leaves_keys`), so however the popover closes the keys are the view's again. A commit's view is the same Review on a session of its own (`<parent12>..<sha12>`, made through `rundr_explain::store`),
so everything Review has works in it. A commit whose diff is empty says "No changes in this commit". The closing summary and "Send review…" are made in All changes: from a commit's view (or the uncommitted changes) they take the view back to All changes first.

Walkthrough mode in a commit's view is a state (`commit-walkthrough`, "The walkthrough covers all changes", one line of why) with one button, "Go to All changes" (`commit-card-all`) and, where steps are about this commit's files, the heading "Steps in this commit's files" over one quiet row
per step (`commit-step-<n>`, "1. Step title"). The buttons do not take the keyboard. A press goes to All changes, in the player, on that step.

Credited lines look as every seen line does: credit between a commit and All changes is by the added lines (`rundr_explain::credit`), and removed lines count in All changes only. A note written in a commit's view is listed in All changes with its commit ("commit 1a2b3c4" where it is on a line of this diff, "From commit 1a2b3c4" where it is not: `rundr_explain::credit::map_notes`).
Elements a script finds: `change-commits-button` (the control; `source-text`, `source-chevron` inside it), `change-commits-popover`, `change-commits-option-all` and `change-commits-option-<sha7>` (rows; `sha`, `age`, `merge`, `detail`, and `tick` inside a commit whose files are viewed).
`change-commits` (the scene) draws it, and `scripts/look.sh changes` the pictures.

### Uncommitted changes and the kinds of file

`crates/features/review/src/uncommitted.rs` (the third source: loading, the 2 s and 10 s look at the tree, the reload that keeps the reader's place), `crates/features/review/src/kinds.rs` (the kinds in a view, Hide test files, the breakdown), `crates/features/review/src/tree.rs` and `treeview.rs` (the funnel's kinds),
`rundr_explain::worktree` and `rundr_explain::kinds` (the work; no app types). All of it is the kit's tokens and the existing rows; nothing has a colour of its own.

**The source.** The picker (the table above) has a row after "All changes": `change-commits-option-worktree`, the subject "Uncommitted changes" with `+N −M` and its file count in the commit rows' columns; with a clean tree it is the disabled "Working tree clean" (no press, label "Working tree clean, not available").
The header's control says "Uncommitted changes · N files"; there is no `merge` mark; the toolbar's figure has the caveat mark `caveat-uncommitted`. While the tree is dirty the Overview has a row of the same words in its Commits section (`overview-uncommitted`: "3 uncommitted files"; a press shows them in Review). While the disk is ahead of what is shown and a composer, a selection or a panel is open, the notices have
"Changed on disk" (`change-worktree-stale`; its popover's button, `change-reload`, is `change.reload`). A file that cannot be shown (a nested repository, a binary file, one over 2 MB, one that could not be read) has a file header and a row that says why. Walkthrough mode is the state of a commit's view (`worktree-walkthrough`: "Walkthroughs cover committed changes", the one "Go to All changes" button `commit-card-all`). Rows are the same rows; nothing new is a Review row.

**The kinds.** Every file has one of five kinds (`source`, `tests`, `generated`, `docs`, `config`: the order of the breakdown's rows, the funnel and the prompt). *Hide test files* is an item of the Diff options (`space h`, "Toggle hide test files").
With it on, the test files have no rows in the diff or the Changed tree, and the toolbar has the chip `change-hidden-tests` ("2 test files hidden", a press turns the option off). The
figure carries `caveat-hidden-tests`. A jump to a hidden file lists it until the cursor leaves it (`ChangeView::visit`).

**The breakdown** (`overview-kinds`, the Overview's "By kind" section: a row per kind, `overview-kinds-grid-<kind>`, with its files, added and removed lines and lines seen, and a total row, `overview-kinds-grid-total`, whose lines seen are the toolbar's figure). The funnel of the tree lists the kinds with their counts (`kind-<kind>`, "Tests · 2"); one with no files, or Tests while they are hidden, is off with a hint that says why ("Hidden: turn off Hide test files (space h)"). They narrow the tree only; generated files' names are dimmed.
Scenes `change-uncommitted` (the uncommitted changes in front, a fixed loader), `change-kinds` (Overview), `change-kinds-review` and `change-tests-hidden` (Review, the chip and mark); `scripts/look.sh changes` draws them in both themes.

### The Overview

The third mode of the Changes view (`crates/features/overview` (`state.rs`, `keys.rs`, `checks.rs`) and `rundr_change::safe` (how a description is made safe); `crates/features/overview/src/view.rs`: the drawing; `crates/rundr-change/src/watcher/details.rs`: the reading of the request's details on the watcher's schedule).
Key `3` (`change.mode` with `overview`, the palette's "Show the request and commits"; `Mode::Overview`, remembered in `ui.json`), for every change, with a request or without one, in whatever state the change loads in (a change that is still loading or failed has its
request and its commits' state on the page). The header keeps the tabs, the request's number and what fails in it; the notices (newer commits, a request that merges into another branch) are chips in the header ("The Change header, and the notices", above).

**The page** is one column of at most 696 pt (`CONTENT_W`), centred, in a scroll viewport (`overview-scroll`): the request's title (`overview-title`), one muted line of what it is (`!565 · feature/branch → develop · weskor · updated 2h ago`, where the number is the link that opens the request, `request.open`, `overview-open`; "No open request for this branch" where there is none), the labels as badges (`overview-labels`) and the reviewers as letter avatars with the state of their review (`overview-reviewers`),
then the sections, each a title and a count over one card of rows: **Checks**, **Discussion**, **Description**, **Commits** (the uncommitted changes are the row before them) and **By kind**. Refresh (`requests.refresh`: it re-reads the forge and spends no model run) and the request's settings are in the header's `⋯` menu ("Refresh request"), not on the page. `]c` visits Checks, Discussion, Description and Commits in that order (`Section::ALL`).

**The description** (`overview-description`) is the kit's `Markdown` (`rune-kit`'s `markdown` feature, which this crate turns on): headings, lists, code (the kit's highlighter), tables, quotes, and task-list boxes read-only (`tasks_read_only`: role `checkbox`, `itemSelected` for a checked one,
never focusable), selectable, `scroll_wide`. It is the forge's text and is not trusted, so its source is read once before the kit draws it (`overview::sanitize`, the same pulldown-cmark): an image is "Image: alt (`address`)" as text (the kit is given no pictures to show, so nothing
is fetched), a link whose address is not `https://` (a script, a file, `http://`, a relative address, an autolink of any of them) is its text with the address after it as inline code and is not a link at all, and a bare `https://` address is made a link (the kit's own autolinking is off, since it also links `http://`
and `www.`). A link that remains has its whole address as its tooltip (`link_help`) and opens through `Rundr::change_open_link`, which opens only `https://` (`overview::open_rule`: the origin's own host, or any other https host with the tooltip having shown it), with the opener a link in a terminal uses
(`rundr_term::links::open`, which the tests replace with a recorder), and takes the keyboard back to the view. A description of more than 200 KB is cut by the library and the heading says "cut at 200 KB". With no request it is the first commit's body ("from the first commit"), drawn the same way; with none, "No description."

**The checks** (`overview-checks`, "Checks" with a summary note): one row, "8 passing", while every check passed or was skipped, and a press on it opens the list; a failing, running or pending check keeps it open and the title carries `1 failing`. A check's row (`overview-check-N`, label "unit, failing") has its status mark, its name, how long it took and, where it has an address, an arrow that opens it
(a press, the whole address as the tooltip, `leaves_keys`). Not read yet: a ring and "Reading the request…" in its place (and the description's); failed: "Could not read the request" over the error's words (`ForgeError`'s: "glab is not installed or not on PATH", "gh is not logged in (run `gh auth login`)", "could not reach the forge", "could not find that request (or the account cannot see it)"); a read that failed
after one that worked keeps what was read. No request: the section is not there.

**The commits** (`overview-commits`, "Commits"): the picker's own entries (`commitpick::entries`), a row each (`overview-commit-<sha7>`: the short id, the subject, a tick once the commit's files are viewed (the picker's rule), the age and `+N` `−M`), newest first; a press
(tooltip "Show this commit in Review") goes to Review first and then shows the commit, so its view takes Review. Where the change is loading, failed or empty the section says so.

**No request** (`change-overview-none`): the head is the first commit's subject, and under it a quiet line (`overview-none`): "No open request for this branch", the watcher's error ("glab is not installed or not on PATH", "gh is not logged in (run `gh auth login`)") or "Watching requests is off, so this branch's request is not looked for. Refresh looks once."; the description and the commits follow; there are no checks.

**Keys** (`Rundr::overview_act`; `change.move`, `change.expand` and the sequencer's `gg`, `]c`, `[c` mean this here; the sequencer is given only the keys that start a sequence, `g`, `]` and `[`, so a stray `space` swallows nothing): `j` and `k` scroll the page 48 pt or, once `]c` or `[c` has put the cursor on a row, move it over the rows (the checks, the discussion's threads, the commits; `k` from the first row lets the page scroll again);
`ctrl-d` and `ctrl-u` scroll half the viewport; `gg` and `G` go to the ends; `]c` and `[c` go to the next or previous section that is on the page, scroll it to the top of the viewport (as far as the page's end allows) and put the cursor on its first row (the description has none); `Enter` acts on the cursor's row (a check opens its page, a commit
shows in Review, a thread shows in Review); `Escape` (`change.peel`) lets go of the cursor first; `o` is `request.open` (the only place `o` means anything); `1`, `2` and `3` are the modes; `space r` opens the notices; the player's other keys, Review's marks, notes, search and selection do nothing here. Tab is never taken; no key starts a generation. The scroll is the viewport's (`Tx::scroll_to_y`; `on_scroll_offset` reports where it is and `drawn_rect_into` where each section is, so a jump needs one frame in which
the page was drawn and `change.overview`, which `request::link`'s failing count runs from any mode, waits for the layout to stop moving before it jumps).

**Reading the details** (`crates/rundr-change/src/watcher/details.rs`, in the watcher): see "Requests, found by rundr" below and the README. Scenes: `change-overview`, `change-overview-none` and `change-overview-passing` (the same request with every check passed: the Checks row and its one summary, the list closed); `scripts/look.sh changes` draws them in both themes.

### The request's discussion

`crates/features/review/src/discuss.rs` (the state: `Threads` on the range's `ChangeView`, where a thread goes, the collapsed threads, the jumps, the words), `crates/features/review/src/cards.rs` and `crates/features/review/src/diff.rs` (a thread's card under its line), `crates/rundr-change/src/watcher/discussion.rs` (the reading, in the watcher),
`rundr_explain::forge::discussions` and `rundr_explain::discussion` (the library: the forge's threads, and where each belongs against a diff). The forge's review threads, read-only, in Review, the Read layout and the Overview. Kit tokens
only; nothing has a colour of its own. A thread is the forge's text and is not trusted: its bodies go through `overview::sanitize` (an image is "Image: alt (`address`)" as text, a link that is not `https://` is text) and the kit's
`Markdown` (`autolink` off, tasks read-only, not selectable, `link_help` the whole address, a link opens through `Rundr::change_open_link`).

- **A thread among the rows** (`Row::Thread { f, h, t }`, put under line `after` of its hunk by `rows::Inserts` before the person's own notes and the composer; in the split layout under the pair that holds the line, across both halves; a hunk
  with a thread in it is never collapsed to a whitespace row). Its card (`crates/features/review/src/cards.rs`) is a flat `layer1` card under the line: who and how long ago, the first note as Markdown, and, where there are replies, "3 replies" as a quiet text button that shows each reply under it and then "Hide replies".
  The cursor on the row is the cursor of a line.
- **Collapsed** (a resolved thread until it is expanded): one line, "Resolved · bo · 2 replies", that a press or `Enter` expands. Expanded, it is the card with "Resolved" in its head and a "Collapse" button; `Enter` then shows its replies. Unresolved threads and plain comments are never collapsed.
  Which threads are expanded is the view's (`Threads.unfolded`, `Threads.replies`, by thread id), not saved.
- **The toolbar's count**: "5 open" (`change-open-threads`, a quiet button among the figures of Review's toolbar; tooltip "Go to the first thread that waits for an answer (] d)"): `change.discussion`. It counts every thread that waits for an answer, on a line of the diff or not, and is not there where none does.
- **Keys** (the sequencer: shipped sequences you can change in the Settings page or `keys.json`, in the keys help): `] d` and `[ d` the next and the previous thread among the rows (a toast says "No more discussion below." or "above", "The discussion is hidden: space d shows it." or "No discussion on the lines of this change."); `space d` shows or hides the
  discussion (`change.option` with `discussion`, the palette's "Toggle the request's discussion", the Diff options menu's *Show discussion*, only for a space that has a request; `change_discussion` in `settings.json`, on by default); `Enter` on a thread's row expands a collapsed one or shows and hides
  the replies of another. `] d` collides with nothing (`] c`, `] l`, `] g`, `d d` are other sequences); in the Overview `] d` and `[ d` move the cursor over the Discussion section's rows.
- **The Overview's section** (`overview-discussion`, after the checks and before the description; its heading counts the unresolved threads and all of them, with the caveat mark `caveat-threads` where the forge's pages ran out): a row per thread, unresolved first, the plain comments next, the resolved last, each group in the
  forge's order: `path:line` as it was written (cut at its start), the shared caveat mark `caveat-outdated` for a thread that is
  not on a line (its tooltip says why: "Outdated: the line was changed after it was written", "…its file is not in this change", "…its line is not in this change", "…could not be compared with this change"), the author and the first words of the first note as plain text, "2 replies" and the age.
  `Enter` or a press on one that is on a line shows it in Review (the cursor on its row); on any other it says why in a toast. `]c` and `[c` take the page's sections in their order: the checks, the discussion, the description, the commits.
- **The Read layout** shows a thread under the excerpt line that holds its line, the same row as Review's.
- **Where each thread belongs** (`rundr_explain::discussion::place`, pure): placed when its file and line are in the range's diff (a line of a hunk on the side it names) and it was made against the range's head, or the line is unchanged between that commit and the head (the diff of the two commits by its own lines: a context line stays,
  a removed line is gone, lines between hunks shift by what hunks above added or removed; a renamed file follows its rename; at most `MOST_PAIRS` (8) pairs of commits are compared per read); else outdated and in no row. Threads are never stored in `notes.json` and never in the export; coverage is untouched; a commit's view and
  the uncommitted changes have none of their own.

Scenes `change-discussion` (1280x800), `change-discussion-split` (1600x1000) and `change-discussion-overview` (`crates/rundr-change/src/fixture_discuss.rs`: seven threads of a GitLab merge request on the standard fixture change: two that wait on the fixture's parse.rs, one on a removed line, one on its fold.rs with a picture, a resolved one, one whose line changed since, one on
the request as a whole and one resolved on a file the change does not touch). `app/src/hosts/review_tests/discuss_tests.rs` and `crates/rundr-change/src/watcher/discussion_tests.rs` hold the rules.

### The file tree

The tree on the left of Review's diff (`crates/features/review/src/tree.rs`: the model, the rules and the keys; `crates/features/review/src/treeview.rs`: the drawing) is the kit's `TreeModel` built
by `FileTree` from the change's `DiffIndex` (or, in the "All files" scope, from the repository's files at the head: the list the file jump reads), drawn by the kit's `Tree` in OpenCode's style (`rune_theme_opencode::tree_icons`): the filter (`change-tree-filter`, a 28 pt field with no fill until it is used) with the funnel at its end
(`change-tree-funnel`: a menu of "Changed files" and "All files" and, under "Kind", every kind with its count; a kind whose files are hidden says why) and the rows (`change-tree`). Rows are 28 pt, 21.5 per level, a folder is a chevron alone, a file has the grey badge of its type and its name in 12/500; there is nothing but what a file is: no counts (they are in the row's tooltip),
a letter only for a file added, deleted or renamed, and a viewed file has its badge faint and a check where the letter would be (`U`, "Updated: pushed to since you viewed it", for one that was viewed and pushed to since). The kind chips narrow the tree only, never the diff.

What was taken from Pierre's trees, and what was not. Taken: the tree beside the diff following it (`TreeModel::reveal` on the file being read, only when that
file changes, so a row the person moved to stays until the diff goes elsewhere; paused while a filter narrows the tree); empty folders flattened into one row (the
kit's `FileTree` does it); a git status per path as a mark; a filter that hides what does not match
(`hide-non-matches`); decorations kept short and quiet, as Pierre's `renderRowDecoration` advises; a row height that
is one setting for the whole tree (Pierre's `density`). Left: its search modes beyond hiding, renaming and drag and drop (a diff reader has no use for them), the
type-to-find the kit has (letters are the diff's keys here), fuzzy matching (the filter is a plain per-word substring, like the diff's search), and Pierre's own
icon set (the rows use OpenCode's grey type badges, the same ones the diff's file headers draw, so one file has one icon in both).

Behaviour that is rundr's. Width: "Width: the file tree and the step list", above. Keys: `space t` and `space o` are
sequences in `crates/features/overview/src/keys.rs` (and the commands `change.tree` and `change.tree:focus`); the tree's own handler (`Rundr::change_tree_key`) replaces the kit's, feeds the
leader sequencer first (so the sequences work from inside the tree), moves only the row on the arrows (a move is not a jump; Enter and a press are), and returns false for
anything else, Tab included, so the diff's keys go on working. Coverage: a jump from the tree is `ChangeView::goto_file` (or the whole-file buffer), counted like any other
only after the person has moved in the diff (`crates/features/review/src/gate.rs`) and the lines have stayed in view for the dwell; a press alone marks nothing.

Scenes: `change-tree` (part read, two notes) and `change-tree-menu` (the funnel's menu); `scripts/look.sh changes` draws them.

### The Walkthrough player

Walkthrough mode (`crates/rundr-change/src/walk.rs`: the state and the clock, pure; `crates/features/walkthrough/src/playback.rs`: the window's side, what each key and press does and what the poll does on every frame; `crates/features/walkthrough/src/walkview.rs`: which screen the mode is on) is a lesson player in the same card as Review, in two layouts that share the one `Walk` of a view
(step, playing, arrival, speed, position): Read, a reading page per step ("The Read layout…", above), and Play (`crates/features/walkthrough/src/play.rs`). Both have the step list at the left (`crates/features/walkthrough/src/stepsview.rs`) and the same rules. In Play the card is two panes: on the left the diagram's stage, the narration under it and the transport at the bottom (play or pause first, the one filled button of the screen; a scrub line with one stretch per step as long as its narration, a dot where each begins, a ring for a step that asks for a close look; the time; the speed menu; the speaker, `walk-mute`, where the system speaks), on the right the step's excerpts under `Step 2 · parse.rs` with "Open in Review".
The divider between the panes drags, `=` and `-` make the code pane taller and shorter and `\` gives it back to its own share (`code-grow`, `code-shrink` and `code-auto`; none of the three is bound anywhere else, the app's zoom being `ctrl-=` and `ctrl--`), and where it was left is `ui.json`'s `walk_split`, the code pane's share of the card (a `walk_code` of an older `ui.json` is ignored). Under 1000 points of card the panes stack ("The Changes view's drawing").

- **Clock.** One `Walk` per `ChangeView`: Review's `w` and "Open in Review" read the same step. Playback adds the
  time between polls (`Tx::clock`, so `--at` is deterministic; at most 0.1 s a poll) times the speed (1, 1.25, 1.5, 2); 170 words a minute, or
  `RUNDR_EXPLAIN_WPM`. A word of five letters is one beat, a sentence end waits 0.8 of a beat and a clause end 0.4. At the end of a step it rests 600 ms, then the
  next step arrives by itself and play goes on; the last step stops. Leaving the mode or the view pauses. While a step plays the poll asks for the next frame
  and reports a change only when what is drawn differs (a new word, a pixel of the scrubber, an edge on its way).
- **Voice** (`speech/`, `crates/rundr-change/src/walk.rs`'s `voiced`, `epoch`, `heard`, `heard_end`). On macOS `AVSpeechSynthesizer` speaks the step and its `willSpeakRange` events (UTF-16 ranges, mapped
  to the schedule's words by `speech::word_for_byte`) are the clock: the lit word is the one the voice reports, the schedule's clock only fills in the position between two words and never passes the next word's start, and
  `didFinish` begins the 600 ms rest. The schedule stays the one list of words; the voice only replaces the clock. `speech::plan` maps the transport to one command (speak, pause, resume, stop; pure, tested) from what the
  player wants (`Want`: step, `Walk::epoch` (bumped by every arrival at a step, replay and play at the very end), speed, voice, whether it plays) and what is being said. The rate is the system's default (0.5) at 1x and the
  measured points of `speech::RATES` for 1.25x, 1.5x and 2x. Callbacks reach the window through `Host::post`; an event for an utterance that is no longer the current one is dropped. A voice that says nothing in 5 s is
  given up on for the session (the clock has the step, a toast says so); one that has started but reports no word for 2 s (`walk::VOICE_SILENCE`; some voices never do) hands the clock back for the rest
  of that utterance. A new speed, voice or unmute while a step rests after its last word (`Want::at_end`) says nothing; the next step is spoken at the new rate. Muted, unavailable, `RUNDR_NO_SOUND`, a scene and the unit tests speak nothing.
- **Narration.** Under the stage in Play, centred within 696 pt: one text whose colours are respanned when the lit word changes (the words said in full ink, the one being said on a soft accent fill, the rest muted); the lit word changes
  colour and fill only, never weight or size, so the lines do not re-wrap as the words light up. Its viewport is whole lines and follows the word by whole lines, so no line is ever cut at its top or bottom. At rest at the start of a step no word is lit.
- **Arrival and coverage.** A step is reached `Initial` (the one the mode opened on), `Manual` (next, previous, a press in the step list or the scrubber, replay, `w`
  from Review, play on an `Initial` step) or `Auto` (the player moved on). Only a manual arrival that has been shown for the dwell (1.5 s,
  `RUNDR_EXPLAIN_DWELL_STEP_MS`) with the window active and the mode in front counts its changed lines as seen (`via.walkthrough`); the step list's checks and the Walkthrough tab's count
  follow at once.
- **Diagram** (`crates/features/walkthrough/src/diagram.rs`, `crates/features/walkthrough/src/diagram/labels.rs`, `crates/features/walkthrough/src/diagram/wrap.rs`, `crates/rundr-change/src/reveal.rs`, `crates/features/walkthrough/src/pan.rs`). A layered layout of the whole walkthrough, placed once per stage size (left to right, or top to
  bottom, whichever fits at full size first, the loose spacing before the tight; boxes 48 pt high on the 8 pt grid, 64 pt for a label of two lines; 24 pt of padding; orthogonal edges with a port per edge on a
  box's side and a lane per bending edge in a gap, the lanes in the order with the fewest crossings, runs that fall on one another moved 4 pt apart, arrowheads with room before the
  box). **Node labels** longer than 28 characters are on two lines: broken at the best place at or before the 28th, a separator kept at the end of the first line (`/`, then `::`, `.`, `_`, `-`, last a
  space, which is dropped; of one kind the last wins; a first line of 8 characters at least and a second line that fits whole are wished for before the kind, and given up where nothing grants them),
  or at the 28th where the label has no place (`diagram/wrap.rs`); the box grows a line on the grid and the layout places it at that size, so nothing overlaps (the kind word and the glyph stay on the box's first row). Only a label
  longer than two lines is cut, with one ellipsis ending the second, and then the whole label is the node's tooltip (before its detail where it has one). **Edge labels** are chips on their own edge: the gap in the middle of a labelled edge gets a rank of its own (a band) in which the chip is an item and every other edge that
  crosses the gap passes beside it, so a chip never touches a box, another chip, an arrowhead or another edge's line, and its own line passes behind it (the chip is filled with the
  stage's `bg_base` and outlined by 1 pt of `border_base` (`border_weak` once dim), and all chips are drawn over all lines). A chip's label is never cut: it wraps onto two or three lines at 16 characters (left to right, where a chip's width is room
  between ranks) or 26 (top to bottom). **Composition:** the drawing is centred in the stage both ways, and one that does not fit is scaled down to 0.8 at most (its text still reads), after which it is larger than the stage (`Placed::extent`); one that fits is framed on what the step shows ("Where things sit").
  **A drawing larger than its stage** is reachable all over: the stage is then a rune `scroll_xy` viewport (`walk-pan`) over it, so the wheel and a trackpad move it on both axes (rune clamps the scroll to the drawing, whose
  24 pt of padding is all round it, so at either end most of the stage still shows it), a drag of the background moves it with the pointer (the cursor is the grab hand; the diagram's text is not selectable, so a drag selects nothing), and `shift-h` `shift-j` `shift-k` `shift-l` move it 64 pt (`pan-left` `pan-down` `pan-up` `pan-right` of `change.walk`), `0` (`recentre`) goes back to the step's focus. On arriving at a step
  (by hand or by the player, and when the stage is resized) the view glides to the step's focus and the ends of the edges it draws (`diagram::pan_of`: a window that holds them with a little room, whose edges cross no box or chip
  where that can be had) on the kit's `disclosure` spring, unless every node of the focus is already whole in the stage, when it stays; a pan by hand holds until the step changes. Sides that have more of the drawing behind them fade
  (`scroll_edge_fade`, rune's own: no colour, so no token), and while the view is away from the step's focus (not where the step put it, the focus not whole in the stage, no glide on its way) an icon button (`icons::RECENTRE`, a crosshair
  drawn on the pixel grid), key `walk-recentre`, sits at the stage's top right with the tooltip "Recentre" and its key. A drawing that fits has none of this: no viewport, no drag, no fades, no button, and the keys do nothing.
  A step decides what shows: nodes not introduced yet are absent, earlier ones dim (`text_faint`, `border_weak`; their edges `border_weak` hairlines, their chips' words `text_faint`),
  the step's focus lit (`text_base`, an `icon_accent` border and bar); a node comes in with a rise and a fade on the kit's overlay spring (and its colours change on the control
  spring); the step's edges draw in along their paths (`Shape::stroke_path` trimmed to the window the narration gives each, in `icon_accent`), earlier ones stay as
  `border_weak` hairlines, and at rest at the start of a step they are whole. Each node's corner glyph is one of nine drawn in `icons.rs` on the pixel grid
  (the `icons` tests measure them like the others); the diagram's text is the mono face, 13 pt for a label, 12 pt for the kind and an edge's label (advances 7.8 and 7.2 pt).
- **Keys** (the `change` section of keys.json and the sequencer's `space` keys; the table is "Keys: one grammar", above; listed in the keys help): `space` is the leader and never plays: `p` plays or pauses (Read: speaks the step), `l` `right` next step, `h` `left` previous step (`n` is the
  search's next match and is not bound here), `r` replay, `<` `>` speed, `Enter` opens the step in Review, `j` `k` `ctrl-d` `ctrl-u` scroll the code, `=` `-` make the code pane taller or shorter and `\` gives it back (`code-grow`, `code-shrink` and `code-auto`), `shift-h` `shift-j` `shift-k` `shift-l` pan the diagram and `0` recentre it (all of
  them `change.walk:…` commands, so the help lists them as `change.walk pan-left` and so on), `1` `2` `3` modes, `space u` mutes or unmutes the narration, `space m` the Map, `space s` the steps, `space p` the layout (Read or Play), `w` (in Review) back to the step that owns the
  hunk under the cursor. Tab is never taken, and
  nothing here starts generation (no key does, anywhere: see below).
- **Open in Review** pauses, puts the cursor on the row of the step's first excerpt line (its file expanded) and washes the rows that stand for the excerpt's lines for 1.2 s. With "Hide whitespace changes" on, that
  line may have no row of its own, and the jump is to the row that stands for it (see "Hide whitespace changes", above).
- **No walkthrough**, and **summary**: states (`crates/features/walkthrough/src/states.rs`): a short title, a muted sentence and the one thing to do next, at most one filled button. The first says what a walkthrough is and how it is made and has the one
  filled button of the screen, "Generate walkthrough"; the second shows the summary and the reasons the steps were dropped and has "Try again" (which asks first).
  While a run is going on the phases are rows in the step list's place and the header's tab says `Writing… 2/5` (see below). Before a run the no-walkthrough state says what will be used, and after a failed run it is the failure state (both below).

Scenes: `change-walk` (the fixture change with a walkthrough of three steps, six nodes and five edges, three of them labelled; a script presses space and `--at`
stops inside a step), `change-walk-summary`, and `change-review` with `1` pressed for the state with no walkthrough. `change-walk-file` plays a `walkthrough.json` named by
`RUNDR_WALK_FILE` over the fixture change (the steps' hunks are not in its diff, so the code pane shows each excerpt's own text): only for looking at what a model really
wrote. Elements a script finds: the lit word (`walk-word-mark`: `index/count`), the nodes (`node-<id>`, labelled `…, lit` or `…, dim`; an absent one is not in the tree),
the edges (`edge-<n>`, labelled `…, drawn 0.88`), and the layout's parts, `walk-stage`, `walk-narration` and `walk-transport`. A script drags the divider with `{"type": "down"|"move"|"up", "x": …, "y": …}` events (a drag's `up` needs the pointer's position too, or it is released where the press was), and the keys are `=`, `-` and `\`. A scene never writes `ui.json` (every file of a scene is a fixture), so the stored share is held by the unit tests.
`scripts/look.sh walkthrough` draws the scenes in both themes.

### Look closely, and the rest

`crates/features/walkthrough/src/rest.rs` (the rules and the step list's state), `crates/features/walkthrough/src/stepsview.rs` (the drawing), `Walkthrough.rest` and `Step.look` in `rundr_explain::model` (both optional, left out of the file when empty).

- **The mark.** A step with `look` has the eye of a look-closely step in its row of the step list and of the steps' dropdown (key `look`; its label and tooltip are the reason, "Look closely: <reason>"; a row's label ends `, look closely: reason`). The Read page has the reason as a callout (below). The Play layout's scrub line has a ring where such a step begins (`scrub-look-<n>`). The eye is neutral: warning yellow is for caveat marks and "Updated" only, rule 3.
- **The rest in the step list** (`stepsview::rest_section`): under the steps, "The rest" (key `rest`, with the group count; a press is the page of the rest) and a row per group (`rest-<g>`: a chevron, the title, "N files", and a check once every file of the group that counts toward coverage is viewed (`ChangeView::group_figures`); nothing for a group with nothing that counts, a lockfile and a deleted file).
  An open group is followed by its files (`rest-<g>-<i>`: the file's grey badge, the path, then the tree's marks: `+N −M`, dimmed for a file outside the totals, the viewed check, the "Updated" letter). Open groups are the view's (`Rail.open`), not saved. The list's cursor (`Rail.cursor`) is an index into `ChangeView::rail_items` (steps, then groups with the files of the open ones), so
  for a step it is the step's number. With the list holding the keys (`space s`): `j`/`k` move over all of it, `Enter` on a step shows it, on a group opens or closes it, on a file goes to its header in Review (`goto_file`: expanded, at the top of the view); `l` and `right` open the group
  (or go to its first file when open), `h` and `left` close it (or go from a file to its group). These two keys are bound to nothing else in Review (they are the player's next and previous), so the list takes them before the keymap, only while it has the keys.
  A file the diff does not have (a walkthrough carried over a refresh) is drawn faint with no marks, and a press says so in a toast.
- **The page of the rest** (`Walk.closing`). "next" on the last step of a walkthrough with a rest (`ChangeView::walk_next`) shows it, in the Play layout in place of the stage, the narration and the code, in the Read layout as the last page; the step stays the last one, nothing is playing or
  lit, no dwell runs (nothing is counted as seen), play and next do nothing, previous (or a press in the step list or the scrubber, replay) leaves it for a step. Auto-play stops at the last step as before; only a manual "next" goes on. The steps' button reads "After step n". The page has "The rest", a line that counts the files and groups, and a section per group (`rest-card-group-<g>`: its title and file count, its note, and its files, `rest-card-file-<g>-<i>`, as rows that open the file in Review);
  `Enter` and "Open in Review" go to the first file of the rest. The transport stays: the scrubber is full.
- **`]l` and `[l`** (`keys.rs`: sequences, shipped and changeable, in the keys help): the cursor goes to the first line of the next or previous look-closely step's excerpt in the diff's order (not the walkthrough's), its file expanded (`ChangeView::jump_look`, `show_step`); where there is none that way a toast says so. They share the held `]` and `[` with `]c` and the bare file jumps (the bare ones still fire after the 250 ms wait).
- **Done** (`rundr_explain::coverage::step_done`, for every step, a look step included): a step is done when its hunk is marked, or its excerpt is covered and the hunk was seen through a manual arrival that stayed for the dwell (`via.walkthrough`); scrolling past in Review (`via.review`) and auto-play do not finish it. `via` is the hunk's, so two steps on one
  hunk share it once one was arrived at by hand and the other's lines were seen. The **Summary** (`space e`) has a row "Look closely" (`summary-looks`: "2 of 3", the steps the walkthrough asks you to read closely), and a press on it goes to the first one not done in Review. `notes.md` opens, under its header, with `## Look closely`, `N of M done.` and one line per step
  (`- [x] **title** (`path:lines`, done): reason`, `not done` otherwise) in the walkthrough's order; none where the walkthrough has no look step (`notes_to_markdown`, unchanged, is that case).

Scenes: `change-walk-look`, `change-rest`, `change-summary-look` (`fixture::walkthrough_look`: the second and third steps ask for a look; the rest is the lockfile with the deleted file, and the renamed file). `app/src/hosts/walkthrough_tests/rest_tests.rs` holds the rules; the export's reference text is `app/tests/fixtures/notes-export-look.md`.

### Richer steps: several excerpts, notes on lines, look kinds

`Step.excerpts`, `Step.also`, `Step.questions` and `Look.kind` in `rundr_explain::model` (all optional with a serde default and left out of the file when empty; the version stays 1), the generator's rules in `gen/validate.rs` (rules 8 to 14), `crates/features/walkthrough/src/excerpt.rs`
(the excerpts on screen), `crates/rundr-change/src/steps.rs` (the pure rules).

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
  the step list's selection, `w`) is the first step with an excerpt on that hunk that holds the line, else the first step on it; the step the player is on wins when one of its excerpts holds the cursor's line.
- **Excerpts on screen** (`crates/features/walkthrough/src/excerpt.rs`). Each excerpt of the step on the page has a code view document of its own: the lines of its hunk it quotes, with no separators and no unchanged lines opened around them, under a 32 pt header (the grey badge, the folder and the name, `+N −M`, a chevron that says "Open in Review" on hover) with its caption above the card. A note of the walkthrough hangs under its line as a remark, as the person's notes do in Review, so the two share one place. When an excerpt's hunk is not in the diff its own text is shown, without numbers. "Open in Review" goes to the first excerpt (the cursor on its first line, its lines washed).
  `also` and the questions are drawn by the Read layout (above); the Play layout draws the excerpts only.
- **The export.** Under a look step the Summary's rule applies to the export (`notes::look_blocks`): `- [x] **title** (` + one `path:lines` per excerpt, comma separated + `, read): reason`, then one line per note of an excerpt: `  - **A** `path:line`: title: body`
  (the new-side number, the old side with ` (old)` for a removed line).

Scenes: `change-walk-rich` (the player on the fourth step of `fixture::walkthrough_rich`) and `change-summary-rich`; the export's reference text is `app/tests/fixtures/notes-export-rich.md`.

### The Read layout, the steps' dropdown and the page of the rest

`settings.json`'s `walk_layout` (`read`, the default, or `play`) chooses how Walkthrough mode lays a step out (`crates/features/walkthrough/src/read.rs`: rules, state, keys and what a press does; `crates/features/walkthrough/src/readview.rs`: the drawing; `crates/features/walkthrough/src/excerpt.rs` draws the
excerpts for both layouts). It is one setting of the window, like the Diff options: the two-segment Read | Play control in the step list's header (`walk-layout`; a press runs `change.walk` with `layout-read` or `layout-play` and then `tx.blur()`, so the keys stay with the view), the key `space p` in Walkthrough mode (`change.walk:layout`), and the palette's "Toggle Read and Play layout", "Read layout" and "Play layout" are one path (`Rundr::change_set_walk_layout`: settings.json is written, the step and the arrival stay). `walk_map` (`space m`, `change.walk:map`, the Map row's press) is the Map's open state. A scene is drawn with `walk_layout: play` (`scenes::base`) unless it is one of the Read scenes.

**The page** is one scroll viewport per page (`read-scroll-<page>`, so a page starts at its top; the page is the step's number, or one past the last for the rest), centred in at most 696 pt. Top to bottom:
- **The head**: the title (`read-title`) and the narration (`read-prose`) as plain text. At rest it has no spans; while it is spoken (`walk.playing`, where there is a voice) the word being said is lit as the player's is.
- **The callout** (`read-look`, only for a step with `look`): a `layer1` fill with no outline and no warning hue, the eye, the kind's label (`read-look-kind`: `LookKind::label`, "A risk to judge" for a look with no kind) and the reason (`read-look-reason`).
- **The Map** (`read-map`, only for a walkthrough with nodes): a collapsible row (`read-map-head`, "Map · 6 nodes"; the tooltip names `space m`) that is collapsed unless `walk_map`; open, the diagram (`diagram::draw`) at this step's state in a stage (`read-map-stage`), with a `Frame` that is at rest (`playing: false`), so every edge of the step is whole: nothing is drawn in over time here.
  A drawing larger than the stage is a `scroll_xy` viewport (`read-map-pan`) with no pan keys.
- **An excerpt** (`read-excerpt-<i>`, `<i>` from 0, at most four): a card drawn by the code view, with its caption above it. Its header (the file's grey badge, the folder and the name, `+N −M`, a chevron that says "Open in Review" on hover; key `read-head-<i>`) is a press that opens that excerpt in Review. The walkthrough's own notes on a line of the excerpt and the person's notes hang under their lines, as in Review, and so does the composer (`read-compose`). The cursor's line has the cursor's wash and bar.
- **Also in this step** (`read-also`, only with `also` files): a heading over a list (`read-also-list`); a row (`read-also-<j>`: the file's badge, its folder and name, the note, `+N −M`) opens the file in Review.
- **Questions to consider** (`read-questions`): a heading over rows (`read-question-<q>`, role `button`), and the ghost button "Ask about this step" (`read-ask`).
  A press runs `Rundr::read_ask`: the text is `read::question_text`: `[rundr] step 3 "<title>" (<path>:<lines>): <question>`, every part cleaned by `requests::tell::clean` and the whole cut at `tell::MESSAGE_MAX`; with no question it ends in `: `. It then takes the one path asking about lines takes (`Rundr::ask_the_agent`, "Ask the agent about a selection", below), which a press is the person's own act for: it does **not** need the space's "Tell the agent" (which stays about the watcher's automatic lines; the step questions needed it before), is not held to the watcher's one message a minute, and sends to the space's agent terminal (a list asks which where there are several) with one `terminal.send` (the core presses Enter); the toast is "Sent to <agent>" with a "Show terminal" button.
  With no agent the text is copied (`Tx::copy`) and the toast is "No agent in this space · question copied"; a refused send is the dialog `send-refused`. Nothing in the page starts a generation.
- **The pager** (at the foot of the page): a quiet "Previous" (`read-previous`; not on the first page) and, after the last block, the one filled button: "Next step →" (`read-next`), "The rest →" or, on the last page, "Finish walkthrough" (`read-finish`: Review, then the Summary).
  All of these leave the keys with the view (`leaves_keys`).

**The page of the rest** (`walk.closing` is the page: "After step n" in the steps' button): the heading "The rest", a line that counts the files and groups, and for each group (`rest-card-group-<g>`) its title and file count, its note and a list of its files (`rest-card-file-<g>-<i>`; a press opens the file in Review); then "Finish walkthrough".

**The steps' dropdown.** Where the Change card is under 900 pt wide (`read::rail_folded`; not before the card has been laid out), the step list is not drawn beside the page: the page's header has the `Step n of m ▾` button (`step-rail-button`; in Review with no step under the cursor it says "Steps") and the list is its popover (`step-rail-popover`): a row per step (the number, which is a check once the step is done; the title; the eye of a step that asks for a look), then a row per group of the rest (a press goes to the page of the rest), and "x of y steps done" (`steps-read`). The popover is open while `ChangeView.rail.focus` is: `space s` (Review: `toggle_rail`; Walkthrough: `change.walk:steps`, the same key) or a press on the button open it, and Escape, a press outside it or a pick close it; while it is open `j` `k` (and the arrows) move the rail's cursor and `Enter` picks (a step goes there as a manual
arrival; in Review the cursor goes to the step's first line). The button and the rows do not take the keyboard.

**Keys** (`change` section of keys.json, bound in Walkthrough mode only; the sequencer is given only the keys that start a sequence there, as in the Overview, and `space`, whose next key a stray press swallows): `l` `right` next page, `h` `left` previous (`change.walk:next|previous`), `j` `k` `ctrl-d` `ctrl-u` scroll 48 pt or half the viewport, `gg` `G` the ends, `]c` `[c` the next and previous block (the excerpts, then the also-files, then the questions),
`up` `down` (`change.walk:up|down`) inside a list (down from an excerpt's header into its lines; the rows of the also-files and the questions; never out of the list), `Enter` on the cursor (an excerpt or one of its lines: that excerpt in Review with the cursor on its first line and its lines washed; an also-file: the file in Review; a question: asks it), `c` on a focused line (the composer under it; with no line focused a toast says to move to one), `d d`, `space s`, `space p`, `space m`, `space u` as in the table below, `1` `2` `3`. `p` plays (speaks the step) where there is a voice, `r` replays it, and `<` `>` set its speed.

**Coverage.** The player's honesty, per excerpt (`ChangeView::read_watch`, from `walk_tick(read: true, …)`): a page counts only after a manual arrival, never the rest page; an excerpt's changed lines are marked (`mark_excerpt`: `via.walkthrough`) once it has been in the viewport for the step dwell (`RUNDR_EXPLAIN_DWELL_STEP_MS`, 1.5 s) with the window active
(`read::in_view`: half of the block, or half the viewport where the block is taller; each block's and the viewport's rects are `drawn_rect_into` lives that the page keeps in `ChangeView.read.frame`); a block that leaves the viewport starts over, and the step's own whole-page dwell does not run. The step list's check appears when every excerpt of the step is covered (`steps::check`). Read has no auto-advance: a step spoken to its end stops on its page.

Scenes: `change-read` (1600x1000), `change-read-first` (the step list at the left, the page, one excerpt), `change-read-narrow` (1000x700, the dropdown open), `change-read-rest`, `change-read-map`, `change-read-look` and `change-read-agent`; `scripts/look.sh walkthrough` draws them in both themes.

### The Change header, and the notices

`app/src/change/header.rs`. One 48 pt row (`change-header`) holds the three modes as tabs at the left (`change-tabs`: `tab-review`, `tab-walkthrough`, `tab-overview`, with the tooltips "Review (1)", "Walkthrough (2)" and "Overview (3)"; the Walkthrough tab says how many steps are done, "Walkthrough 2/4", and `Writing… 2/5` while a run goes on; Review's count is its files; the Walkthrough and Review tabs are off while the change is empty),
the change's title after them (`change-title`: the request's title, else the change's own, else the branch, which is in its tooltip; not on the Overview, whose page says it), the request's number and what fails in it ("The Changes view shows the request too", above), after "Open in Review" from a step the way back (`step-back`, "Back to step 3"; `w` does the same),
the walkthrough's caveat marks while Walkthrough mode is in front (`caveat-omitted`, `caveat-cut`), the notice chips, a ring while something is read or written (`change-busy`), the `⋯` menu (`change-menu`) and close (`change-close`). There is no sub-bar and no hint line: the keys are in tooltips and in the menu.

**The `⋯` menu** (`app/src/change/menu.rs`; `opencode_ui::popup`, rule 9: a menu inside the window) has "Compare against…" (`space c`; where the view has a source picker), "Regenerate walkthrough…" (asks first), "Walkthrough instructions…" (for a space whose repository is known), "Walkthrough model…" (the Settings page's section), "Export notes", "Send review…" (opens the preview, which is the only thing that sends), "Refresh request" (for a space with a request), then what the bar has no room for at this width (below), the **Diff options** submenu (Review only; "Diff options, file ticks and the updated badge", above), "Automations for this workspace…" and "Keyboard shortcuts" (`?`). Each entry runs the command it always had (a key, the palette and a press are one path), and none of them starts a generation or a send by itself.

**The Changes view's one bar** (`app/src/change/header.rs`; the pure give-way order is `rundr_change::bar`, its table test is `bar_tests.rs`) is 48 pt under the side panel's strip, the same in every mode so switching modes does not move it: the **mode switch** at its left, the mode's own controls after it, then the notices' chips, a spinner while something is read or written, and `⋯`. The change's title is not in it (it is the Overview's page title and the panel tab's tooltip). **The switch** (`rundr_ui::view_bar`) is a function of the panel's width alone, the same in every mode: the three tabs in words with their counts (`Walkthrough 2/4`, `Review 4`) from 840 pt, in words from 640, and under 640 a segmented control of three icons (a 96 pt `layer1` track, the mode that is on in `layer2`; tooltips `Review (1)`, `Walkthrough (2)`, `Overview (3)`; the order is the order the view opens in, Review first). What is after it gives way in a stated order until the rest fits, and nothing is ever cut mid-glyph or overlaps; a control that has gone is an item of the `⋯` menu (or has its key), so nothing is out of reach:

| Mode | Controls, left to right | Gives way, first to last |
|---|---|---|
| Review | tree toggle `change-tree-toggle`, the source picker, the change's `+N −M`, `file-prev` and `file-next` with the index `3/7 · 2 viewed`, the caveat marks of the figure, the chip `change-hidden-tests`, "N open" (`change-open-threads`) and "N notes" (`change-notes-trigger`), the way back to a step (`step-back`); at the right the expand-all and collapse-all pair `change-fold`, the layout pair `change-layout` and the viewed toggle `change-viewed` | the request's number and what fails in it; the faint counts (menu items); the hidden-tests chip's words (its mark stays); the way back (`w`, menu); the index; the totals; the expand/collapse pair (menu); the layout pair (menu, Diff options); the source's name (its icon stays); the viewed toggle (`M`, menu); previous and next file (`[`, `]`, menu) |
| Walkthrough | the steps button `Step 2 of 4 ▾`, previous and next step, the speaker, the caveat marks; at the right "Open in Review" (the player's) and the Read \| Play pair | the request's number; "Open in Review" to its icon; the speaker; the steps button to `2/4 ▾`; the arrows (menu); "Open in Review" (`Enter`, menu); Read \| Play to one button that switches to the other |
| Overview | the request's number and what fails in it (a press shows the checks) | the request's number (the page says it) |

The notices' chips are one per notice where the bar has the room for them whole, else one `N notices` chip, else the warning mark alone (its tooltip and popover say what they are): a chip is never cut mid-word. The tree toggle, the steps button and the source never go; the marks of a figure that is not the whole thing stay at any width. The bar is measured on the panel, never the window. At the default 352 pt panel it is the three icons, the tree toggle, the source's icon and `⌄`, the arrows and `⋯`; at 480 the viewed toggle comes back; maximised on a 1280 window it is everything.

**Notices are chips.** What is true of the view that the person may want to act on is one chip each in the header, before the menu (`app/src/change/notices.rs`): "Newer commits" (`change-newer`, `refresh.rs`), "Walkthrough out of date" or "Instructions changed" (`change-stale`, `stale.rs`), "Changed on disk" (`change-worktree-stale`, `uncommitted.rs`), all in the caveat style (the kit's warning tokens: a legitimate warning use), and "merges into develop" (`change-target`, Review only), neutral. A press on a chip opens one popover (`change-notices`) that lists every notice there is with its sentence and its button: "Refresh" (`change-refresh`, newer commits; `change-reload`, changed on disk: "reload" is "refresh") and "Regenerate walkthrough"
(`change-rewrite`, which opens the same "Replace walkthrough?" dialog as the menu's item: nothing starts a run from here). In Walkthrough mode the "out of date" notice is a row at the top of the step list instead of a chip (`stale-regenerate`, "Regenerate", which asks the same way). When two notices exist both chips show; where the header cannot hold them they become one "2 notices" chip (`change-notices-chip`) whose popover lists both; one notice never collapses. `space r` (in the keys help, every mode) opens the popover, and does nothing without notices; no key starts a refresh, a generation or a send. The popover is a state machine (`notices/popover.rs`): open for a space, or closed, and it closes itself the moment what it was opened for is gone. Tests: `app/src/change/notices_tests.rs` and `notices/popover_tests.rs`.

### Width: the file tree and the step list

`tree::width(card, rail, saved, pref)` decides what stands beside Review's diff: the tree hides itself in a Change view narrower than `tree::SHOW_FROM` (900 pt) unless the person has chosen (`Pref::Auto`; the remembered choice of the space, `Shown` or `Hidden`, in `ui.json`, wins wherever there is room), and is never drawn where the diff would be left with less than `tree::DIFF_MIN` (480 pt): it gives up width down to 200 pt first, then hides. Its width is the space's `ChangeUi.tree_width` (what the person dragged, 200 to 420; a double press on the handle gives the default back) or `Ui.tree_width` (280 by default, the side-panel width of `layout::PANEL_W`, drawn at 240 in Review while it is the default). The column's inner edge is OpenCode's 1 pt `border` rule, the full height from under the bar and inside the column's width (`ui.panelSidebar`); its rows stand 8 pt in from it; the resize handle (`pane::edge_handle`, the pill after the pointer rests on it) lies over the edge and draws no line. The Files pane's tree, the Walkthrough's steps and the Automations list are parted from what is beside them the same way (`docs/design-system.md`, "What gets a rule"). `space t` shows or hides it. Below OpenCode's 768 pt breakpoint it is a sheet over the diff. The Walkthrough's step list is the `Step n of m ▾` button and its popover under 900 pt of card (`read::RAIL_FOLDS_BELOW`).

### Keys: one grammar

`space` is the leader in every mode and never plays or pauses. A key bound in two places means the same in both (`crates/rundr-settings/src/grammar.rs` holds the decisions and the table the keys help is built from; `app/src/change/grammar_tests.rs` fails when one key has two meanings across modes, the movement keys and `h` `l` `left` `right` (steps in Walkthrough, a group's close and open in the step list) excepted, with the reason in the test). Places: **R** Review, **Rd** Read, **P** Play (the Walkthrough's layouts), **O** Overview.

| Key | Where | Meaning |
|---|---|---|
| `j` `k`, `ctrl-d` `ctrl-u` | R Rd P O | Move (cursor, page, code); half a page |
| `G`, `g g` | R Rd O | Bottom, top |
| `Enter` | R Rd P O | Open what has the cursor (hunk, file; Open in Review from a step; an Overview row) |
| `1` `2` `3` | R Rd P O | Review, Walkthrough, Overview |
| `q`, `Escape` | R Rd P O | Step back (`q` closes the tab last); Escape never closes the tab |
| `?` | R Rd P O | All the keys (Cmd+/ or `Ctrl Shift /` too) |
| `/`, `n`, `N` | R | Search, next match, previous match (the Walkthrough has no search: `n` is unbound there) |
| `M` | R | Mark the file as viewed, or take the mark off |
| `c`, `C`, `e`, `V`, `ctrl-p`, `w` | R (`c` also Rd) | Note on the line or selection (Rd: on the focused line), note on the hunk, edit the note, select lines, go to file, back to the step |
| `a` | R Rd | Ask the agent (the only ask key) |
| `p` | Rd P | Play or pause (Read: speak the step) |
| `h` `left`, `l` `right` | Rd P | Previous step, next step |
| `up` `down` | Rd P | Move |
| `r`, `<` `>` | Rd P | Replay the step; slower, faster |
| `shift-h/j/k/l`, `0` | P | Pan the diagram, recentre |
| `=` `-` `\` | P | Code panel taller, shorter, auto |
| `o` | O | Open the request in the browser |
| `] c` `[ c` | R Rd O | Next or previous hunk (block of a page, section of the Overview) |
| `] d` `[ d` | R O | Next or previous thread |
| `] [` `] l` `[ l` `] g` `[ g` `z …` | R | Files, looks, sources, folds (open, expand all, collapse all), sideways |
| `d d` | R Rd | Delete the note under the cursor (Rd: on the focused line) |
| `space s` | R Rd P | Steps: the keys go to the list of steps (a dropdown where the list is folded) |
| `space c` | R Rd P O | Source picker |
| `space r` | R Rd P O | Open the notices (the header's chips) |
| `space n` `f` `g` `e` `t` `o` `w` `h` `l` `v` `d` | R | Notes, files, repository search, summary, tree, tree keys, whitespace, tests, wrap, split view, discussion |
| `space u` | Rd P | Mute or speak the narration |
| `space m` | Rd | Map open or collapsed |
| `space p` | Rd P | Layout Read or Play |

**The Files pane is a fifth place, F** (`grammar::Place::Files`, not one of the Changes modes: it is not in `Place::ALL`, so the Changes tables are built over the four as before, and `grammar::files_rows` is its own table; `grammar_tests::the_files_pane_keeps_the_grammar_one_key_one_meaning_across_it_and_the_changes_modes` holds the union of both to one meaning per key). It honours, in the Changes view's own words: `j` `k` `ctrl-d` `ctrl-u` `Enter` (F: the tree's cursor, or the file's marked line, or open the file under the tree's cursor), `G` `g g`, `/` `n` `N` (the file's find; in the tree `/` is the filter), `]` `[` (the next and previous tab), `V` (select lines; `j` `k` stretch it), `a` (ask the agent about the selection), `space f` and `ctrl-p` (jump to any file of the folder), `space t` `o` `l` (tree, tree keys, wrap), `z R` `z M` (open and close every folder), `q` and `Escape`, `?`. `h` and `l` are the tree's close and open (the table's two-meaning keys, with the Walkthrough's steps and the step list's groups). It does not honour marks, notes, hunks, threads, the Diff options, the source picker or the modes `1` `2` `3`: those keys are the window's again there. The pane's own actions are commands, in the palette and the shortcut editor, with no default key (`files.preview`, `files.reload`, `files.reopen` …).

The keys help groups the keys that mean the same in every mode under "Everywhere" and then lists "In Review", "In the Walkthrough" and "In the Overview" with only their own.

### Caveat marks

`crates/rundr-ui/src/caveat.rs`: one helper, `caveat::mark(k, key, what)`, draws every mark (a warning glyph in `warning.icon`, role `img`, label `Caveat: <what>`, the tooltip `what`), and one pure function per caveat gives its words, so every mark reads alike. A figure that is partial, or something left out, never stands without one:
`caveat-whitespace` (Review's figure: "N whitespace-only lines are not counted while whitespace changes are hidden"), `caveat-omitted` and `caveat-cut` (beside the title in Walkthrough mode: "The model did not see N hunks: <files>"; `meta.omittedHunks` and `meta.cutHunks`, which `rundr_explain`'s generator records, resolved through the diff by `WalkthroughMeta::unseen_hunks`), `caveat-appended` (a rest group
the generator appended: `meta.appendedFiles`), `caveat-grep` (the repository search stopped at its cap), `caveat-buffer` (the file buffer holds the first 2 MB), `caveat-checks` (the request's checks hit the page cap; GitHub's `gh` gives no marker, so 100 checks or more is taken as cut:
not verified against a real `gh`), `caveat-carried` (lines read in the previous range are in the figure, `Cover::carried`: in memory only, so a restart forgets it), `caveat-hidden-tests` (Review's figure while Hide test files is on: "N test files hidden, still counted"; `caveat::hidden_tests`), `caveat-uncommitted` (the figure of the uncommitted changes: "Coverage of uncommitted changes does not carry into commits"; `caveat::uncommitted`), `caveat-threads` (the Overview's discussion where the forge's pages ran out) and `caveat-outdated` (a thread that is not on a line: why). Scenes: `change-caveats`, `change-caveats-review`, `change-caveats-overview`.

**One smaller thing.** The commit picker's and the Overview's tick is computed from the credit table in
both directions (`commits::tick_of`): a commit whose every countable added line is in a file that is viewed in All changes is ticked (`commits::origin_tallies`), and one that also removed lines shows the half mark (`tick-half`, `icons::MINUS`, "Removed lines count in All changes only"); its own view, with every file viewed, gives the whole tick.

### A walkthrough that outlives its range

`rundr_explain::lineage` (the work: `find_source`, `refit`, `carry`, `stale_note`), `crates/features/walkthrough/src/stale.rs` (the notice and the stale excerpt's row), `Step::live_excerpts`/`is_outdated`, `steps::Check::Outdated` and `walk::Walk::next_live`. `change::load` calls `lineage::carry` before it opens the session, so a first load and a refresh meet the
same rule: nothing at `walkthrough.json` (a dangling link or a folder counts as something) and a walkthrough of kind `walkthrough` in a session of the same `repoKey` whose head is an ancestor of the new head, or whose `session.json` records the new change's branch (`ResolvedChange.branch`, written from now on, optional), the most
recently written wins; it is re-fitted to the new diff and published with the store's no-replace write. The original is never touched. Nothing here starts a run.

- **The notice** (`change-stale`, a chip in the header in Review and the Overview, caveat style, "Walkthrough out of date" or "Instructions changed"; not in a commit's view; in Walkthrough mode the same words are a row at the top of the step list, `stale-regenerate`; "Notices are chips", above): its popover holds the sentence ("Written for abc1234 · 14 of 17 excerpts still match · 3 new files", then
  " · instructions changed since" where the instructions that apply are not the ones it was written with; with nothing stale, "Instructions changed since this walkthrough was written"), and the "Regenerate walkthrough" button (`change-rewrite`, `leaves_keys`, not a Tab stop), which is `change.generate`: with a file there the "Replace walkthrough?" dialog asks, only its filled button sets `force`.
- **A stale excerpt** (drawn by `excerpt`): its header says "outdated" beside the path and is not a press; under it a row says "This excerpt no longer matches the change" (`stale-words`) and a button `stale-toggle-<i>` ("Show old text" or "Hide old text", `leaves_keys`; `Rundr::change_stale_toggle`, state `ChangeView.stale_open`) shows the old text dimmed, with no numbers, no seen mark and no press; its notes are not drawn. It is no stop for the Read cursor's lines, `excerpt_place` is `None` for it (so Open in Review says "… no longer matches this change", `]l` and `w` never land on it) and it is marked by nothing (`mark_excerpt`).
- **An outdated step** (every excerpt stale): in the step list the title is struck through and the file line says "<file> · outdated"; in the steps' dropdown the title is struck too, and "x of y steps done" (`steps-read`) counts the steps that are not
  outdated. Next, previous, auto-play and the pager's "Next step →" skip it (`Walk::next_live`, `previous_live`, `read::next_of`); a press in the step list or the scrubber shows it. The player opens on the first step that is not outdated. `steps::check` is `Outdated` before anything else, `coverage::step_done` uses live excerpts only, so such a step is never done; `look_entries` leaves it out.
- **The summary and the export** say it: the Summary's body has `summary-stale` and `notes.md` has `- Walkthrough written for abc1234; 3 excerpts outdated` under the notes' count (`lineage::stale_note`, `notes_to_markdown_with_walkthrough`).
- **`rundr explain generate`** for a range whose only walkthrough is a carried, stale one: exit 3 without `--force` ("The walkthrough at … is a stale one carried over from an earlier range (written for abc1234) … Pass --force to rewrite it."), the ordinary rules with it (`GenError::Existing { carried_from }`).

Scene `change-stale-walk` (Read, 1600x1000): `fixture::walkthrough_stale`, whose second step and fourth step's second excerpt are stale and whose `legacy.rs` is in "New since the walkthrough". `app/src/change/entry_tests.rs` (the tests after `after_a_push`: a real worktree, the fake model, a commit that edits one excerpt's lines, a refresh) and `crates/rundr-explain/tests/all/{lineage,cli_carried}.rs` prove it.

### Making a walkthrough from the window, and the ways into the Changes view

`crates/features/walkthrough/src/generate.rs` (the work), `crates/features/walkthrough/src/states.rs` (what it looks like), `crates/features/review/src/refresh.rs` ("Newer commits available").

- **Generating.** `change.generate` (the palette's "Generate walkthrough", and the buttons) runs `rundr_explain::generator::generate`, the library and not a subprocess, on a worker
  thread for the view's pinned change. Its rules are the library's (a subscription login, the stripped environment, the checks, one retry, an atomic write, nothing on failure; for omp also the verified tools-off, below); the
  app passes no key and skips no step. No key in the `change` section and no sequence starts it, and a `keys.json` that binds it there is reported as a problem and ignored
  (`app/src/change/entry_tests.rs` walks every binding and every sequence and then presses them all, in both modes, with a walkthrough present: no run, no dialog, the file unchanged).
  Which CLI runs, and with which provider and model, is the Settings page's "Walkthrough model" section (above): it writes `explain_cli` (Auto, omp or Claude), `explain_model` and `explain_env`, which `options` in `generate.rs` copies into `GenOpts.cli`, `.model` and `.explain_env`. Auto tries, in order, omp with your own default model when that model's provider is usable (it has an OAuth login, or it is a custom provider your own omp configuration defines: `omp::access_of`), omp with the first provider that has an OAuth login (its first model, with a note; a custom provider that is not the default is never picked by Auto, only by a choice), then claude; each goes through its whole preflight (flags, the tools-off probe), and what the skipped ones said is kept for the one error that is shown if nothing works. A model with a `/` is omp's and one without is claude's; with an empty model and an explicit omp, omp runs the user's own default (`omp config get modelRoles --json`, the `default` role, `provider/name[:level]`, the level passed as `--thinking`) and claude its own; an explicit CLI with a model of the other kind is an error, and in Auto the CLI that cannot use the setting runs with its own default and the run says so. Where `claude` and `omp` are looked up is the process's `PATH`; the one seam is `RUNDR_TEST_CLAUDE_DIR` (read when the window is made, into `Rundr.generate_env`): a folder that is the generator's whole
  `PATH` and `HOME` (omp's login is then that folder's `.omp/agent`) and, where it holds a `tmp` folder, `TMPDIR` (the generator's scratch folders `explain-mr-*`, mode 0700, are made there and every one is removed when its run ends in any way, the process leaving mid-run included: the tests look in it), for tests and scenes with a fake `claude` or `omp`. It, `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS` and `RUNDR_EXPLAIN_WPM` are honoured only for a scene (`--scene`) or in the crate's own tests
  (`scenes::seam`); a normal launch ignores them. Nothing in the app sets them. `keys.json` cannot bind `change.generate` (or any command whose shorthand argument is `confirmed`) in any section: such a key is a problem and ignored.
  The child's environment has no `MISE_` names: the generator's allowlist is `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `TERM`, `TMPDIR`, `CLAUDE_CONFIG_DIR`, the proxy and CA variables, `LC_*` and `XDG_*`, minus anything that looks like a credential. A run whose model is a **custom provider's** (below) differs from that in exactly these ways, for omp only: `HOME` is the user's own and `XDG_*` are still not passed; `AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG` and `SSH_AUTH_SOCK` are passed when the parent has them, and so is every name in `explain_env`, even one the denylist would drop (the user named it; `HOME`, `PI_*` and `OMP_*` cannot be named); `PI_CONFIG_DIR` and `PI_NATIVES_DIR` are set by the generator (`env::omp_custom_env`).
- **Buttons.** The no-walkthrough state carries "Generate walkthrough" (the one filled button of the screen); once a walkthrough exists "Regenerate walkthrough…" is an item of the header's `⋯` menu and the button of the "Walkthrough out of date" notice (`change-rewrite`); no key is bound to the command. The state's button is keyed `change-generate`.
  None of the walkthrough's own buttons takes the keyboard (`leaves_keys`): "Generate walkthrough", "Try again", "Choose model…", the step arrows, the transport's play and pause, speed and mute, "Open in Review" and Recentre
  are not Tab stops and a press leaves focus where it was, so the next `Space` is the view's (a focused button would press itself again and move a step) and `l`, `j` and the rest are the view's.
  They stay controls for assistive technology, as the step list's rows do: each keeps its role (`button`), its label and its press action (`Click`: the element is in the tree, labelled, enabled and pressable), and
  only the focus action and the Tab stop are gone. A screen reader user reaches them with the reader's own cursor and presses them from there; from the keyboard every one of them has its key (`p`, `h`, `l`, `<` `>`, `space u`,
  `Enter`, `0`) or a palette command ("Generate walkthrough" for the first two; Settings, "Walkthrough model", for "Choose model…"). The replace dialog's own buttons ("Cancel", "Replace") and the
  note composer's are ordinary focusable buttons and Tab visits them.
- **A file is there.** The command first opens the confirmation (`Overlay::Confirm`, `dialogs::confirm`, the same as Close space): "Replace walkthrough?", a line saying the current one is replaced only if the new one
  passes its checks, "Cancel" and the one filled "Replace". The dialog opens focused on Cancel (`El::autofocus`, for every confirmation: not on the close button,
  which is first in the dialog's order, and never on the filled button). `Enter` does not press a focused button in rune (Space does; Return goes to a default button, which a dialog does not
  have), so it does nothing; `Escape` closes. Only the filled button runs `change.generate` with `confirmed: true`, which is `force: true` in the library. With no file there is no dialog and `force` is false;
  a file that appeared since the view loaded is met by the library's own refusal (`GenError::Existing`), and the view then takes it up and asks.
- **Progress.** The phases the library reports (resolve, diff, select, call, validate, retry, write; `select` only when there is something to tell) are one row each in the step list's place (`generate-phase-<n>`, labelled `…, done|now|next`): a check once done, a ring for the one going on, a dot for what is still to come. The header's Walkthrough tab says `Writing… 2/5` and the ring spins in the header;
  "Cancel" (a faint text button, `change-generate-cancel`) raises the library's `Cancel`: it kills the model's process group. The poll drains the worker's channel (a headless run gives the worker 40 ms a poll, so a script and `--at` see where the run really is). Closing the view, closing the space and loading the view again drop the
  run, which cancels it (`Drop for Run`); quitting cancels every run, waits up to four seconds for the library to kill the groups and then kills what is left.
- **Outcomes.** A walkthrough written: the player opens on step 1 and a quiet toast (title "Walkthrough made with omp", one line and cut, so the model comes first in the body: "Model anthropic/claude-opus-5-5.") names the CLI and the model that made it, with the library's `notes` after it when there are any
  (omp could not be used and claude ran, with the reason; a model setting that did not reach the CLI that ran: "claude used its default model; the model setting applies to omp." or "omp used its default model (…); the model setting … applies to claude."). A summary written, or the existing file kept, after two answers that failed the checks: a toast ("Only a summary was made", "The walkthrough is
  unchanged"; the body names who answered and has the notes) and, over a walkthrough that was kept, a row in the step list (`walk-kept`) with the reasons in its tooltip and a Dismiss button. Every failure of the model CLI is a toast, and the view keeps it (below): the title is the cause in a line ("claude is not on PATH", "claude is not signed in with a subscription", "omp is not logged in with a subscription", "omp still offers tools", "claude took too long", "The model setting cannot be used", "Neither omp nor claude is on PATH", "No model CLI can be used"…) and the body is the library's whole text for it (`ModelCliError::explain`: the CLI, provider and model that were tried, the precise reason, and one sentence of what to do; "Generation cancelled" for a cancel, which keeps nothing); the file is never touched and what the view shows stays.
  The progress row for the model call names who is asked (`Ask omp (anthropic/claude-opus-5-5, medium thinking)`, `Ask claude (default model)`, from the library's event), and so does the generating state's sentence (before the call, the plan's label); when Auto chose in a way worth telling (a fallback to claude, a provider other than the default's, a model setting that went to the other CLI) a row "Choose the model CLI" (the library's `select` phase, whose detail is the notes) comes before it.
- **Before a run: what will be used.** `crates/features/walkthrough/src/plan.rs`: `Rundr.walk_plan` holds `rundr_explain::generator::plan` for the current `(explain_cli, explain_model)`, which is `generate`'s own choice of CLI and model (one function, `pick`, serves both) minus the help, version and probe runs and any model call: omp is on PATH, has a login, and `choose_model` settles the model; claude's whole preflight. A worker thread finds it when the Walkthrough mode is in front and it is not known (`poll_walk_plan`, never in a scene unless a test seam names the folder), the result is kept for the session, and a change of the two settings or a failed run forgets it. The no-walkthrough state shows it in a `walk-plan` row: "Uses" and the label (`omp · anthropic/claude-sonnet-5-5`, `Auto: omp · anthropic/claude-sonnet-5-5 (medium thinking)`, `claude · Anthropic · its default model`); while it is being found a ring and "Checking which model will be used…"; where nothing can be used the row says "No model can be used right now" with the reason, whole, and "Choose model…" sits by "Generate walkthrough". Nothing is shown before the first look (a scene).
- **A failure stays.** A failure of the model CLI (not a cancel) is kept in the view (`State::Failed`, until the next run starts) because a toast's title is one line and goes in 12 s. In a state with nothing to play ("The walkthrough could not be made") the first line of the library's text (who was tried: the CLI, its provider and the model, and why) is the sentence under the title (`generate-failure-reason`, selectable), the rest (a line for each CLI where several were tried, then the one sentence of what to do) is behind "Details", and under it are `Try again` (`change.generate`) and `Choose model…` (`app.settings` with `section: "walkthrough-model"`). With a walkthrough kept over a failed regeneration the row in the step list says so (`walk-kept`). The text never holds an account's name: omp's account list is only counted.
- **When the login is not where the isolated run looks.** The run links `agent.db` of the agent directory omp would use, and nothing else. If there is no login there the error names the folder (and the profile, or "the default profile") and says so; if an auth broker is configured (`OMP_AUTH_BROKER_URL`, or `auth.broker.url`, asked with `omp config get`) it says that omp keeps its logins at the broker, which the run cannot see, and that Claude Code or turning the broker off with `omp login <provider>` are the ways out; if `XDG_DATA_HOME` holds an `omp` folder with `agent.db` it names that folder. On macOS omp 19.1.0 keeps its logins in `~/.omp/agent/agent.db` as on Linux (the Keychain is used only to decrypt a browser's cookies).
- **A custom provider** (`gen/custom.rs`; omp 19.1.0's `omp:docs/models.md`). A provider your own `models.yml` (`models.yaml` where there is none) defines under `providers:` with models of its own is custom; only the provider ids (and, for the tools-off check below, each model's `api` and `compat.supportsMidConversationToolChanges`) are read from the file (block YAML or JSON; anything else is reported by the catalogue as `custom providers: could not be told (…)`, never with a value). Its credential is the user's own arrangement (an `apiKey` that is an environment variable's name or `!<command>`, run by omp with its `HOME`), so the run is the OAuth one except that: its scratch agent directory also links `models.yml` (and nothing else of the configuration), its `HOME` is the user's, the variables above pass, and omp's config root is moved into the scratch directory (`PI_CONFIG_DIR`, a path from `HOME`) so omp's logs and state never reach the real `~/.omp`. The probe, the per-run tool check and the "answered through the expected provider" check are the same; the probe's cache is `omp-preflight-custom.json`, keyed by the model, the size, modification time and a hash of the bytes of `models.yml` and the `HOME` used (and, with the omp version, the flags and the overlay, by what is cached at all), and each entry says how tools-off was shown (`reported` or `loopback`). A failure shows omp's own words with tokens and keys redacted (`llm::redact_secrets`) and, in place of `omp login`, "Check the credential helper of provider <x> in your omp configuration; if it needs an environment variable, add its name to explain_env in Settings." `.desk/proof/custom-provider/commands.sh` runs the real omp against local fakes and shows all of this.
- **Tools off where omp does not report a request's tools** (`gen/loopback.rs`, `omp::loopback_probe`; `requestControls`, which omp 19.1.0 reports only for an `api: anthropic-messages` model whose `compat` sets `supportsMidConversationToolChanges: true`). The reported-tools probe finds the events silent, and the check is made on the wire: the same run (flags, overlay, environment, `HOME`, the user's `models.yml`) against a local `127.0.0.1` endpoint (one thread, std only, a hard deadline) that records the tools of every request, with the scratch agent directory holding, instead of the link to the user's file, a generated copy of it (mode 0600, byte for byte the user's text plus one provider, `rundr-loopback`, with the same `api` as the real model where the endpoint speaks it: `anthropic-messages`, `openai-completions` or `openai-responses`; else `anthropic-messages`, and the run's notes say so), removed with the scratch directory; the selector is `rundr-loopback/<the real model's name>` and `NO_PROXY` names `127.0.0.1`. It passes only if no request declared a tool of any kind and the events show no tool call or result; a tool is `tools-not-off` naming the tools (names only), a probe that cannot run (no port, a configuration omp rejects, a request that cannot be read, none seen, the deadline) is `probe-unavailable` with the reason, and nothing is sent. Nothing of this is drawn: the app shows it as the library's text (a toast's title "omp still offers tools" or "The tools check could not run", the first run's "Choose the model CLI" row and note: "omp's request to <model> was checked on a local endpoint before anything was sent: 1 request (<api>) declared no tool."), and the walkthrough's `meta.toolsOff` (`reported` or `loopback`; absent for Claude and older files) says which way it was shown. `rundr explain models` says per custom provider "omp reports its tools" or "checked through a local probe".
- **What it is compared with** (`rundr_explain::change::for_space`). The work is `merge-base(target, HEAD)..HEAD`, where the target is the branch it will merge into, never its own remote copy (a pushed branch's `@{upstream}` equals HEAD, which would make the change empty).
  The target, in order: the branch's `@{upstream}` when it names another branch than the current one (`--track origin/develop`, a branch stacked on another: the user said where it merges); else the repository's default branch, found as
  `refs/remotes/<remote>/HEAD` (resolved), `<remote>/main`, `<remote>/master`, then the local `main`, `master`, where `<remote>` is the upstream's remote (`branch.<name>.remote`) before `origin`. HEAD on the default branch itself
  compares with its `@{upstream}` (the unpushed commits) and is empty, not an error, where it has none; a detached HEAD uses the default branch. Nothing found is a `ChangeError` that names the refs looked for. `ResolvedChange.against`
  (`origin/main`; absent from older `session.json` files, which still load) says what it was compared with, and the header and the empty state show it. The sidebar's ahead number stays the tracking branch's and is a different number.
  A session is named by the range (base and head), so the range a user reviewed before pushing an unpushed branch (target already the default branch) is the same after the push; a branch that had an upstream under the old rule (compared with that upstream) has another base now, so another session folder, and nothing is migrated.
- **The ways in.** `change.open` from the palette ("Open changes") and its key (`ctrl-shift-d`; `cmd-shift-r`, ⌘⇧R, on macOS, where `cmd-shift-d` splits the pane down) act on the selected space; "Open changes" in the space's right-click menu and the sidebar chip act on the row's
  own space, which becomes the selected one; the titlebar's "Changes" button (`titlebar-changes`, always there on a space, on while the panel is open) toggles the panel: it opens it beside the terminals with the keyboard, closes the region while the panel is in front, brings it forward from behind the Files panel; `cmd-1`…`cmd-9` choose terminal tabs. All of them end in the Changes panel in front for that space. A linked worktree with commits its target lacks and no session yet has the quiet progress mark in the Spaces list (see there) so the way in is there before any coverage exists.
- **Newer commits.** The view pins the range it loaded. When the `folders` watcher looks at the repository again (`folder_answered`), each ready view of a space in that folder resolves the worktree's range again on a worker
  (`refresh::newer_of`); if HEAD or the merge-base differs, a "Newer commits" chip (`change-newer`, caveat style, in the header) appears; its popover says "The branch has N commits now" and has a "Refresh" button. (A notice of its own: "Notices are chips", below.) Refresh (`change.refresh`, never run by itself) loads the new range's session on a worker. The view is not
  blocked while it loads: what is read, marked or noted meanwhile goes to the old range's coverage and notes, and when the new range lands they are added to the new session's as they are then (coverage for every hunk whose id is
  still in the diff, lines seen and marks added to what is there, and every note, by id) and written at once. An open composer is put back under its hunk with the text typed so far; where the hunk is gone the text is saved as a note, listed
  as "unanchored" like any note whose hunk is gone, in the notes list (after the placed ones) and in the export's "Unanchored" section, and a toast says so. The old range's files are left where they are. A range with no walkthrough of its own gets the lineage's latest one, re-fitted (below, "A walkthrough that outlives its range"), when it loads or refreshes.
- **Two views of one session, and saving.** Several spaces can stand on one worktree, so a session can have several views. They share one coverage and one set of notes per session folder (`crates/rundr-change/src/shared.rs`: the first view makes them, the
  next gets the same ones), so a note or a hunk read in one is in the other at once and neither's write deletes the other's. A write that fails (a full disk, a read-only folder) leaves the change unsaved: the 150 ms debounce tries again,
  and so does the next forced write (the view closing, the space closing, quitting); one toast ("Could not save coverage" or "…notes") is made for a run of failures, not one per try.
- **A walkthrough file that cannot be used.** "Is there a file" means the same to the generator and to the store's read: anything at the path, a link to nothing, a folder or a file without permission included
  (`store::present`, and `read_json` errors on what it cannot read instead of calling it nothing). When the library refuses with `GenError::Existing` the view reads the file; only one that was read goes back to the
  dialog, and one that cannot be read gets one toast naming its path and nothing starts. A walkthrough read from disk (`store::read_walkthrough`, which `rundr explain import`'s files go through when the view opens) is held to the diff:
  a step whose hunk is not in it, whose file is not the hunk's or whose lines are not inside the hunk is dropped, and with no step left the file is read as a summary whose reasons say why; what expands a step's line range
  (`steps::span`) clamps it to the hunk anyway.

Scenes: `change-generating` (no walkthrough, a run that has read the diff and is asking claude, no worker behind it: Cancel ends it), `change-replace-confirm` (the player over a walkthrough with the dialog open), `change-stale` (the notice),
`change-chips` (the sidebar's two chip states, the view closed) and `change-git` (the Changes view of the real worktree named by `RUNDR_CHANGE_REPO`, read by the real loader: the one scene that needs git, for generating over a real diff with a
fake `claude`). Elements a script finds: `change-generate`, `change-generate-cancel`, `generate-phase-<n>`, `change-refresh`, `confirm-ok`, `confirm-cancel`.

Scenes for the model that makes walkthroughs: `change-plan` (the no-walkthrough state with its plan line, "Uses Auto: omp · anthropic/claude-sonnet-5-5") and `change-auth-failed` (the same state after a run that could not use its model CLI: Auto
tried omp, whose default model is on a provider with no OAuth login, then claude, signed in with an API key; the failure is fixed data, since a scene calls no CLI). Elements a script finds: `walk-plan` and `walk-plan-label`, `generate-failure-reason`
(the first line, selectable), `change-try-again`, `change-choose-model`. `.desk/proof/modelpick/commands.sh` rebuilds the pictures.

### Walkthrough instructions

The person's own words for how their walkthroughs are written: emphasis and ordering ("start with the behaviour changes", "put the tests in the rest"), never the layout or which files are covered. `crates/features/walkthrough/src/instructions.rs`
is the app's side; `rundr_explain::instructions` is the library's (what they are, how they are sanitised and kept, which applies).

- **Where they are written.** Globally in the Settings page ("Walkthrough instructions", `explain_instructions` in `settings.json`, at most 2000 characters, sanitised on load and on every change, with its counter); per
  repository in the dialog `instructions` ("Walkthrough instructions", `crates/features/walkthrough/src/instructions.rs`). The dialog opens from the space menu's "Walkthrough instructions for this repository…" (only for a space on this computer whose repository is known: the item is not there for another
  machine's space or one outside a repository), from the header's `⋯` menu ("Walkthrough instructions…"), from the quiet row a walkthrough written with instructions has in the step list ("Edit…") and from the palette's `change.instructions`. No key is
  bound to it and nothing in it makes a walkthrough.
- **Where they are kept.** The repository's own text is rundr's own state, `$RUNDR_HOME/explain/instructions/<repoKey>.md` (`<repoKey>` is the library's `repo_key`: the repository's name and a hash of its common git directory, the same for
  every worktree of it). Nothing reads instructions from a file inside the reviewed repository: the reviewed content is untrusted, and the only other file a run may be given is one the person names on the command line, which must not be in the repository.
- **Which applies.** The repository's own text where it has any, else the global text, else none (`instructions::applying`). The dialog says which ("Applies to this repository: its own instructions", "…: the global instructions (Settings)",
  "…: none") and, where the global text applies, shows it. A run reads it from disk as it starts (`generate::options`), puts it in the prompt before the fixed rules (which win) and records its scope and SHA-256 in the
  walkthrough's `meta.instructions`, never the text.
- **What the Walkthrough shows.** A quiet mark, not a caveat: a row in the step list (`walk-written-with`: `instructions-mark`, "Custom instructions", the tooltip "Written with your repository instructions" (or global, file) and an "Edit…" button, `walk-instructions`) while `meta.instructions` is there. `instructions::changed(view, rundr)` says whether what applies now is not what the walkthrough was written with
  (the hash differs, or one side has none), from what the app keeps in `Rundr.instructions` (read where it can have changed: a view loads, the dialog saves or clears, `settings.json` reloads, a run starts; never in a frame).
- **Scene and proofs.** `change-instructions` (the player over the fixture walkthrough written with the repository's instructions) and `change-instructions-dialog` (the dialog open);
  `app/src/hosts/walkthrough_tests/instructions_tests.rs` holds the rules.

### Requests, found by rundr

The line under a space (`!565 in review`, the dot: see the Spaces list row) comes from two sources, merged by `spaces::requests`: the native watcher's result for the space
(`requests::Watcher.found`, by space id) wins; for a space it has nothing for (another machine's, or the watcher off) the labels of a still-running `herdr-mr-watch` terminal are read as
before (`mr-watch.space`, `mr-watch.summary`, `mr-watch.status`), so nothing regresses for whoever still runs it. The row keeps its shape (a 40 pt row, the dot under the icon, the summary in `small`); its tooltip gains
`<summary> · <title>` for a native result. The dot's 16 pt slot (`request-<space>`, the dot itself `request-dot-<space>`) is a pressable `role("button")` with the tooltip "Open request in browser" when the result's address
may be opened, and the space's right-click menu has the same item; both run `request.open`. Only an address that is `https://` on the origin's own host (port and case aside, no user part) is opened,
with the opener a link in a terminal uses (`rundr_term::links::open`); anything else is a refusal ("is not an https address on <host>, so it is not opened"), and a label-sourced request has no address, so
no press target.

What looks and when (`crates/rundr-change/src/watcher.rs`, all of it a pure `Watcher` over a clock; `Rundr::poll_requests` runs it every 500 ms with the settings poll and starts each poll on a thread, as `probe_chips` does): a space on this computer with a branch and a
repository (`FolderInfo.head`, the commit from `git status`'s `# branch.oid`, is part of the question so a commit, checkout or pull is asked about at once) is polled when it first appears, when its branch or HEAD changes, every 90 s while its
request is open and every 5 minutes while it has none. A request not yet found is looked for with the branch's list (`forge::locate`: the checkout's project, and the `upstream` remote's for a fork's checkout); one that is found is asked about by number, **fingerprint first** (`Ask`: where it is and the last fingerprint; `forge::watch::step`), the full read only when the fingerprint moved, a refresh asked for it, or 30 minutes passed (`FULL_EVERY`). At most two polls at once; a poll is skipped while the space's previous one runs; a failure waits twice the space's interval, doubling, up to 15 minutes; a rate limit pauses that forge's host for 30 s, doubling to 15 minutes, and is no failure (an answer that comes while a host is paused does not end the pause); 8 failed reads in a row (the network being down and a timeout do not count) stop watching that request until `requests.refresh`, and the Overview says so; a missing CLI stops that forge and a login `glab` has no account for stops that host until the app restarts or `requests.refresh` (palette "Refresh requests"), with one quiet toast per forge or host per run; nothing runs once the window has been inactive for more than 10 minutes. The Settings page's
**Watch requests** (a kit `Switch` in a row of the window's own `toggle` shape, key `watch-requests`, `settings.json`'s `watch_requests`, default on) turns the whole watcher off: what was found goes, and a scene (`--scene`) never calls a forge whatever the setting says. The Overview says the watcher's own trouble (a rate limit, a login, the 8 failed reads) in a quiet line under the state (`overview-problem`).

**Narration** (macOS only; `app/src/settings_page/walkthrough.rs`): a `toggle` row, key `speak-narration` (`settings.json`'s `speak_narration`, default on), and a row `narration-voice` with a kit `Combobox` (key `narration-voice-chooser`, 240 pt, searchable) of "System default" and every voice the Mac has installed (the voice's name, its language as the detail; read again each time the window opens), narration's language first; a saved voice that is not installed is listed disabled as "(not installed)" and kept.
**Reads only, except one.** Everything the watcher and the Overview ask of a forge is a read. The single write is "Sending a review (the one write to a forge)" (below), in its own module with its own allowlist test; `tests/forge.rs` and `tests/forge_glab.rs` still prove that every other call is a read.

The calls are read-only `gh pr list` / `glab mr list` (and `glab mr view`, `glab api … --method GET`) through `rundr_explain::forge`; `forge.rs` keeps the exact argument vectors in one place and says which were checked and where rundr differs from t3code. A `glab` call names its project and host (`-R <repo>` for `mr`, the URL-encoded project path and `--hostname` for `api`, `GITLAB_HOST` in the environment), never `:fullpath`, and the output is `--output json` with `--per-page`/`--page`; a list over 8 MB is asked again with half the page. The Overview's details (`forge::request_details`, `forge/details.rs`) add `gh pr view <n> -R <repo> --json …` (verified against gh 2.104.0 and a real merged pull request), `glab mr view --output json -R <repo> -- <iid>` and, for GitLab's approvals, reviewers' states and the head pipeline's stages and jobs, one `glab api --hostname <host> --method POST --input - --header "Content-Type: application/json" graphql` of a **query** (the only POST there is; `tests/forge.rs` and `tests/forge_glab.rs` read every body sent and fail on anything that is not a `query` document), with `glab api --method GET …/merge_requests/<iid>/approvals` and `…/pipelines/<id>/jobs?per_page=100` where it is refused (asked again with 25 when the answer was too large to hold). The watcher's reads (`forge/watch.rs`) are the fingerprint and the full read, GraphQL first (the full query, then one without `discussions`, then REST; what a host answered is remembered per host for an hour, `glab::reads_for`). Shapes taken from t3code's `glab` integration (MIT, T3 Tools Inc.; GitLab fields not seen in a real answer are marked unverified in `forge.rs`, and none of it ran against a real GitLab here). The children inherit the environment, and with it glab's own login variables, `GITLAB_TOKEN`, `GITLAB_ACCESS_TOKEN` and `OAUTH_TOKEN`: a deliberate exception to the generator's rule that nothing credential-like reaches a child, for glab's default host only (`GITLAB_HOST`, else gitlab.com); a host that is not the default runs with the three blank, so a token for one GitLab is never offered to another. Failures are told apart by the CLI's own words (`glab::failure_of`, t3code's lists): `NotLoggedIn(forge, host)` (`glab auth login`, `invalid_grant`, `has not been authenticated`, `Unauthorized`; `gh` exiting 4), `RateLimited` (`API rate limit exceeded`, `Too Many Requests`, HTTP 429), `Offline` (Go's network errors), `NotFound` (a bare 404, `Could not resolve to a PullRequest`), `MissingCli`, `Timeout`. A remote on a host not named GitHub or GitLab is a GitLab when `glab auth status --hostname <host>` has an account for it (or it is `GITLAB_HOST`; asked once, a no again after five minutes). URLs in the answer reach the app only through `forge::safe_url` (the origin's host) or `forge::https_host` (any https host, kept apart as `Check::external_url`); the description is capped at 200 KB; nothing in it is fetched.

An event of a watched request (`forge::events`: a check fails, the checks pass, the checks that were running finish after a failure, someone else comments or reviews, the branch starts to conflict, the request is merged or closed) is a toast (`error` look for bad news: failed checks, conflicts, changes requested, closed) titled `<space>: <reference> <words>` (`!565 checks failed`, `!565 review from alice`) whose body is the request's title, or for failed checks the failing ones (`check failed: "test" (stage test)`), and a system
notification when Notifications is on (`RUNDR_NO_NOTIFY` silences it, as for agents); one per event, never on a space's first look after the app starts, never twice for the same state (the memory is `forge::events::Seen`; a push makes a failure, a pass or a conflict that is still there news for the new commit), and for a person's own comments and reviews never (the account's login is asked once per host: `glab auth status`, else `glab api user`, or `gh api user`; until it is known nothing about people is told, and what waited is told when it is). Merged or closed ends the watch of that request until it is reopened (told apart, silently) or the branch gets another.

**The latest event's words** stand in for the request's state for `requests::EVENT_SHOWN` (ten minutes) and then the state is back: the sidebar's second line (`!565 review from alice`, in the blocked colour for bad news, `done` for settled good news such as the checks passing, an approval or a merge, the state's own colour for the rest), and the Overview's state word (`state`, with the same colours and its tooltip). A merged or closed request keeps its line for those ten minutes and then it goes. Scene `requests-events` (the sidebar of `requests-native` with `checks failed` on the GitLab request and `review from alice` on the GitHub one) and `change-overview-tell`; `.desk/proof/t3-d/commands.sh` draws both in both themes.

**Tell the agent** is an automation now (`docs/automations.md`, `crates/rundr-automations`, driven by `automations.rs`); `requests/tell.rs` keeps what the other flows use: the text rules (`clean`, `MESSAGE_MAX`), the `Teller` a scene or a test reads what was last sent from. The old per-space choice is `Ui.tell` in `ui.json`, read once to make the automation (`Engine::migrate_tell`) and never written again. There is no switch, menu item or command (`request.tell`, `request.tell_enter`) left in the window: the space's right-click menu has "Open request in browser" for a space with a native request. The automation types, through `Rundr::type_into` (the terminal's own input, which does not count as the person typing), the one line `[rundr] !565: check failed: "test" (stage test). See Overview.` into the terminal of the space's selected tab that is its focused pane when that runs an agent, else the only agent that tab has, and only where the app has that terminal attached, so a space that is not in front waits for it ("waiting for <space> to be in front"). Plain text only (`clean` takes out ANSI/OSC/DCS escapes, every control character and line break, zero-width and bidirectional marks, and cuts names at 40 characters and the line at 300); the only control byte ever typed is the `\r` of Enter, and only with the automation's mode `enter`. The rules are the delivery machine's (`deliver.rs`, a clock passed in): at most one message a minute for a workspace; none while the person typed in that terminal in the last ten seconds (`Rundr::person_typed`, from the terminal's input and `send:` keys); messages that wait join; one that cannot be delivered for ten minutes pauses the automation with the reason and keeps the event. `docs/requests.md` says the rest.

The Changes view shows the request too (`app/src/change/request.rs`): its number (`!565`, `#12`) as a quiet link in the header (a plain label where the address may not be opened); and, when the request's target branch is not the branch the view compared with (`ResolvedChange.against`, `origin/main` and `main` being the same),
a neutral chip in the header (`change-target`, "merges into <branch>", its popover the sentence "This request merges into <branch>; this view compares with origin/main"; "Notices are chips", below). The view still compares with what `for_space` says.
The request's number in the header has the request's checks with it (`request::link`): its tooltip is the sidebar's line and the title and, on a second line, the figures of the checks ("12 passing · 1 failing · 2 running", read from the Overview's details; the watcher's own word, "Checks failing", before they are read); and with failing checks a second quiet control follows it, a `·` and a pressable (key `change-request-failing`, role `button`, label "1 check failing: show the checks", "checks failing" before the checks were read, tooltip "Show the failing checks"; `leaves_keys`) that runs `change.overview` with `section` `checks`. Both sit in a row keyed `change-request-group`; with no failing check the link stands alone.

Scenes: `requests-native` (the sidebar of `sidebar-local` with two native results, `refunds-as-a-joined-table` on GitLab with failing checks and `Shop App` on GitHub approved, and `holiday-banner`'s line from the labels of a fake `herdr-mr-watch`
terminal) and `change-request` (`change-review` whose worktree has a request aimed at `develop`). `.desk/proof/requests/commands.sh` rebuilds the pictures.

### The Automations page

`crates/features/automations-ui/` (the page), `app/src/settings_page/automations.rs` (its Settings section), `app/src/scenes/automations.rs` (every state below as a scene), `crates/features/automations-ui/src/stories.rs` (the components alone) and
`app/src/stories/smoke_tests.rs` (every scene, in both themes and at 1280x800, 1000x700 and 760x1000). The page is a page of the main window like Settings (`page_front()`; one of the two is open, the sidebar stays whole), in
OpenCode's anatomy (`opencode-rune:packages/app/src/automations/`, strings from `automations.*` of its `en.json`, MIT, `THIRD_PARTY_NOTICES.md`):

- **Header** (48 pt): back arrow (tooltip "Back to app (Escape)"), the title 15/560, in a workspace's view its name and a `SegmentedControl` Automations | History and "All workspaces", the search field (200 pt; a second line
  under the header when narrow), and **New automation** (`Contrast`, `automations-new`; hidden while the editor is open).
- **List** (360 pt, 300 under 1100 pt of window; the whole width when narrow): groups Global, then each workspace (12/500 headings with a count; "Completed" folds behind a disclosure), rows of 3 lines: the 8 pt status dot
  (`success` active; `faint` paused by you; `warning` waiting for review; `danger` paused by itself; a ring for done and expired and off), the name 13/530, what it does in one sentence (`auto-summary`: "When a pipeline fails, sends to the agent in each workspace") and the one state it is in (`auto-status`: "Active · fired 4m ago" with the
  odometer (`auto-last-<id>`) and, for a timer, "next in 23h"; or "Held for you in <workspace>: 1 message"; or "Waiting in <workspace>: <why>"). Hover shows a quick Pause/Resume and a `⋯` (24 pt, tooltip "More"); the menu is the drawn `opencode-ui` popup (rule 9). In a workspace's view a global
  automation has a `Switch` and "Customise for this workspace" / "Reset to global".
- **Inspector** (at most 728 pt): the name, its status and when it last fired, and Pause/Resume, Edit, `⋯`; a banner for what waits (`warning`), what paused itself (`danger`, with Resume and Show last output) or cannot work
  here; one sentence of what it does with the zone, the next run and "Live: it is listening" under it; the Message (where it goes and how it is delivered, then the text as a surface with a copy button that turns into a check, folded after 12 lines, its data references (`{job}`) drawn as chips; or the Script, or the Command); What happened (the last run's output, then the history: a line each with its outcome, when, what, the exact text sent behind a chevron); Workspaces, and the quiet footer (Last run, Runs in, Created by). Narrow: the list alone, a row opens the inspector with a back row.
- **Editor** (replaces the inspector's place; 720 pt column, Settings' rows and cards): General, When, What, Where, How it is delivered (Hold for me or Send), Limits, **Test**, and a footer ("Not saved yet" / what to fix, Cancel, **Save automation**,
  disabled until the form is valid). A problem is in `danger` under its own field. The mode is a `SegmentedControl` of "Type it and wait for me" and "Type it and press Enter"; the second says in one line that the agent then acts
  without you and is never preselected (the form shows an error under it until the person presses it themselves). The script is a `TextArea` in the mono face, coloured by `rune_kit::syntax`, with the engine's own check
  live under it ("line 3, column 80"). A customising form shows only the instruction or script, where it goes and the mode.
- **Test panel** (a card at the editor's end): a sample (a `Menu`) and **Test**; the result is "The instruction", "The event as data, labelled untrusted" (a `warning` rule on its left, the label as its first line),
  "What herdr will be asked to send", "Where it would go, and how", the state it would keep, and always "Nothing was sent."
- **Dialogs** (`DialogSize::Normal`, Run now `Large`; Cancel first and focused, one filled button that names what it does): Delete automation, Discard changes?, Run now (a search field in the list look (`filter_field`),
  then the sample events in a list of its own that scrolls, a group per server, then the workspace, and that it is a real run), Resume
  "<name>"? for one that sends ("Resume and let it send"), Forget this workspace's automations, and a run's whole last output (`Large`).
- **A message that waits** (a list row's last line, `warning` ink, 12 pt): "Waiting to send to <workspace>: <reason>", then (muted, `auto-waiting-hint`) the one sentence of what to do where an agent never
  reports, and (muted, `auto-waiting-itself`) "It is sent by itself once the agent is idle." where a question or a working agent is in the way; then small buttons by what could help:
  **Deliver now** (`auto-deliver-<id>`, brings the workspace to the front) only where trying again right now could work (the agent is busy, a minute or a failed call is over),
  **Show terminal** (`auto-show-<id>`, focuses that terminal) where a question, a block or an unknown terminal is in the way, always **Skip this event** (`auto-skip-<id>`) and **Why isn't it
  sending?** (`auto-why-<id>`, opens the panel `why-terminal`); a row whose source this machine cannot read says "Not available on <machine>: <reason>" in `muted` (`auto-unavailable`). A replayed run's history line carries a `replayed`
  chip (18 pt, 1 pt `border`, `muted` text) after its event words.
- **A message held for you** (Hold for me; nothing was sent; `auto-held-<id>`): "Held for you in <workspace>: 1 message" in `warning` (with the count where several are held: they are sent together
  as one), the text in `muted` (`auto-held-text`), and the buttons **Send** (`auto-held-send-<id>`), **Edit** (`auto-held-edit-<id>`) and **Discard** (`auto-held-discard-<id>`); while it is being sent "Sending…", and
  when the core refused it the reason in `danger` (`auto-held-failed`) with the message kept. **Edit** opens the small dialog `held-edit` (the Normal preset: a field with the text, Cancel and Send).
- **Held messages elsewhere:** the pane's header strip (a 7×7 `warning` dot, "An automation has a message for this agent", Send · Edit · Discard; shown even for a tab of one pane), a tooltip on the workspace's row
  and the agent's row in the sidebar, a toast when the workspace is not in front (its "Show terminal" shows the terminal), and the palette's commands "Automations: send / edit / discard the held message" for the terminal that has the keyboard.
- **Keys:** Tab reaches every row, button, field and checkbox; Escape clears the search, then leaves the editor (a changed form asks first), then the page; a dialog's Escape closes it and focus returns to the row or
  button that opened it (`mode::Effect::Focus`). Light and dark use only `Pal` and kit tokens.

Scenes (the proof folder's `render.sh` draws them): `automations-empty`, `-defaults`, `automations` (mixed), `-paused`, `-paused-all`, `-outside`, `-history`, `-workspace`, `-workspace-history`, the editor in each family
(`-editor-event`, `-idle`, `-behind`, `-at`, `-every`, `-cron`), `-editor-conditions`, `-editor-script`, `-editor-enter`, `-editor-test`, `-editor-test-script`, the dialogs (`-delete`, `-run`, `-resume-enter`, `-forget`,
`-discard`), `-mark` (the pane's strip and the sidebar's marks of a held message), `-toast`, `-held` (its row on the page), `-held-edit` (the Edit dialog), `-held-failed` (the core refused it), `-waiting`, `-unavailable`, `-blocked`, `-unknown`, `-busy`, `-sent`, `-why`, `-fresh-tab`,
`-replayed` and `settings-automations`. Stories: `automation-row`, `automation-status-dots`, `trigger-builder`, `test-panel`. The scenes `-waiting`, `-blocked`, `-unknown` and `-busy` are what an automation in `enter` mode does **not** send:
the row says why and nothing was sent. The agent behind them is `scenes/agent.rs`, a fixed stand-in for Claude Code's screen that shows what is sent to it; a scene with no core answers a send from the terminal's record as the core would.
`-sent` is the history of a message that went in (what the core said: the status, the turn). **A send of your own** (ask the agent, send notes, rewind) is one call that sends; where the core would refuse it or has no status, nothing is sent and the dialog
`send-refused` says what rundr sees (scenes `send-refused-blocked`, `-unknown`, `-shell`; each with "Copy instead", and "Send anyway" only for `-unknown` and `-shell`).


### Ask the agent about a selection

`crates/features/review/src/ask.rs` (the view's side), `crates/features/review/src/askview.rs` (the two dialogs) and `requests/ask.rs` (the rules; also what a step's question in the Read layout does, one path for both: `Rundr::ask_the_agent`). **Opening it:** `a` in Review
(`Act::Ask`, listed in the keys help as "a"; the keymap's `a` and the palette's "Ask the agent about this selection", both `change.ask`, are the same act, and `a` is the key in the Read layout too), or the composer's
"Ask agent" button (`compose-ask`, in the composer's row while it is open on lines; tooltip "Ask the agent about this selection" with the keycap `a`, `leaves_keys`).
It asks about the selection, the cursor's line with none, and in the Read layout the line of the excerpt that has the cursor; with the cursor on anything else (a file's header, a separator, a note) a toast says so and nothing opens, and over a panel or the
file buffer a toast says to close it first. **The prompt** is the dialog `change-ask` ("Ask the agent", the Normal preset): the lines it is about (`parse.rs:10-11`, `change-ask-place`), one field (`change-ask-input`, placeholder "Ask a question…", label "Ask the agent about src/review/parse.rs:10-11"),
`Cancel` and the one filled "Ask agent" (`change-ask-send`); `Enter` sends, `Escape` cancels (the input's `on_key`), an empty question is allowed. While it is open it has the keyboard
(`ChangeView::keys_free` is false, as for the search); after sending, cancelling or `q`/`Escape` from the view the keyboard is the view's again (`tx.blur()`; where the composer is open the composer's field takes it back), so `j` moves at once.
**What is sent** is `[rundr] <path>:<start>-<end> (<new|old> side, <all changes|commit 1a2b3c4|uncommitted>): <question>` (`requests::ask::About::message`; one line is `<path>:<n>`): the side is old for a removed line or a range that starts on one, with that side's
numbers; the source is the view's (`Source`); the text is cleaned by `requests::tell::clean` (escape sequences, control characters, line breaks, invisible marks out; the path at 100 characters, the question at 160, the whole at 300) and with no question ends in `: `.
No code is pasted. **Where it goes:** the terminals of the space whose live record says `program.agent` (the programs table), most recently focused first (`requests::ask::pane_order`: the focused pane, the panes it left newest first, then the rest; the tab in front
first, then the others). One (or the one you chose for good with **Always use this agent for this workspace** in the list, stored as the core label `rundr.main=1`): it, whether or not a tab shows it: the core sends to any terminal. Several: **the list**, the dialog `change-ask-agents` ("Which agent?", the Normal preset; a row `ask-agent-<n>` for each, with the
program's icon, the program's name and the tab's title, the one the keys are on lit; `j` `k` move, `Enter` or a press chooses, `Escape` or a press outside cancels; the keys go
to it as the notes list's do and nothing behind it takes one). None: the text is copied, "No agent in this space · question copied". **What is sent:** one `terminal.send` (`requests/send.rs` runs `explicit::State`: no `if`, never `force`; the core presses Enter). **What decides whether it is sent:** the core: it refuses a program that is blocked, and the dialog `send-refused` says what rundr sees; a terminal the core has no status for asks first ("Send anyway"). **The toast** is "Sent to <program>" with a button "Show terminal" (`toast-show`):
a press runs `agent.focus` for that terminal, which selects its tab (and its space, if it is another) and puts the Changes view behind it. Nothing is sent to any model and no key starts a generation. Scene `change-ask`: Review
with lines 10 and 11 of the fixture's parse.rs selected and the dialog open with a question typed; the second tab runs Claude Code. `app/src/hosts/review_tests/ask_tests.rs` (in process: the message, the sides and sources, the order and choice of agents, what is typed, the setting, the quiet rule, the toast and its
button, the list's keys and rows, the prompt's keyboard, the composer's button, the Read layout and its step questions) holds the rules.

### What came of a note: the send record

**A note or a question that went to an agent is not forgotten the moment it was typed.** Each explicit send (Changes: Ask, Send notes, one note's Send; Files: Ask; Rewind's Send only where it carries a place: it does not) leaves a **send record**
(`rundr_automations::sendrec::Record`, kept as `sends.json` beside the working tree's snapshots under `$RUNDR_HOME/snapshots/<repo key>/<tree>/`, written atomically under a lock, at most 100 records, a finished one dropped after 30 days, an open one never for age). The record
says where the message was about (path, lines, side, the note's id), the terminal and the program, the time, what the core answered to `terminal.send` (`status`, `started`, `turn`) and a **snapshot of the working tree taken just before the send**
(`rundr_explain::snapshot::take_for_send`: a copy under rundr's own folder, never anything inside the repository; the same tree twice is one snapshot; at most 12 are kept). The window reads it, follows it, and says what it can.

**One machine, `sendrec.rs`** (`State`, `Event`, `step`, the table `sendrec_table.rs`, listed in `scripts/guardrails/machines.txt`): `queued → sent → working → answered | needs you | not started | gone | superseded | unknown`.
`Delivered` (the core's answer) moves a queued or sent record to `working` if the core says the agent started, else to `not started`. After that **only the core's own record of the terminal moves it**: its status word, its `turn` and when the status last changed.
`answered` happens **only when the core's `turn` has moved past the send's turn and the status is at rest** (`idle`, `done`, `error`; `blocked` is `needs you`, which becomes `answered` when the turn ends later); at rest on the very turn the send started for longer than 20 s
is `unknown`, never `answered`. The terminal being closed is `gone`; the same notes sent again make the earlier record `superseded`. No thread waits for a turn and nothing reads a terminal's screen for this: the record follows what the window already keeps up to date from the core's events, so
**a window that was closed and opens again meets what went on** (the first look at the core's terminals feeds the same events; a record whose terminal is gone is `gone`, one the core cannot say anything about is `unknown`) and sends nothing to resolve it.

**What it shows**, everywhere alike (`rundr_change::sends::line`, drawn by `rundr_ui::send_line`): under the note's card and its row in the notes list, under an Ask's result strip, and in the Overview's section **Sent to agents**: "Queued for Claude Code · 2nd in line", "Claude Code is working on this…" (the one busy ring), "Answered 3m ago · 2 files changed since your note"
(with **Show changes** and **Show**), "Needs you in the terminal", "Not started", "Terminal closed", "Sent 2h ago · rundr cannot tell what came of it". **Show changes** opens the Review source **"Since your note 14:02"** (`Source::Since(Kind::Send)`: the snapshot taken just before the send against the working tree now, like "Since the agent stopped" but for this send), scrolled to the
first changed hunk nearest the note. **Show** puts the agent's terminal in front, keyboard in it. Where the answer changed the lines a note sat on, the note carries the existing outdated treatment, "The code under this note changed" (`Record.touched`, counted once when the turn ended: the note's lines against the snapshot's hunks). The Changes tab on the side strip carries a dot
while an answer is **unseen** (it goes after the panel has been in front for six seconds with the window active, or when the person presses "Show changes"). When the panel is **closed**, one toast tells it, once: "Claude Code answered your note" with **Show changes**; with the panel shown nothing floats. `sends.show_changes` and `sends.show_terminal` are palette commands (and in the shortcut editor).

**What it does not say.** It says "answered" for **the agent's turn ending**, "N files changed since your note" for what differs between the snapshot and the working tree now, and nothing about who changed them (you, a tool, another agent: **never "the agent changed"**) or what the agent replied (its terminal has that). It cannot read an agent that never reports a status (Claude Code without the status integration): that record
is "rundr cannot tell what came of it". It never scrapes a terminal. A turn whose end the core did not record (rundr was not connected, the program restarted) is `unknown`, not `answered`. Safety tests: no `answered` without a turn end by the core's record (`sendrec_tests.rs`), a snapshot never touches the repository
(`crates/rundr-explain/tests/all/snapshot.rs`), and a window that was closed and opens again resolves stale records and sends nothing (`ledger.rs`).

### Send when it's idle: the person's queue

When the agent a note, a question or a message is going to is **working**, the send buttons say what will happen: the primary becomes **Send when it's idle** and the secondary **Send now** (Ask's prompt in Changes and in Files, the Send notes preview and one note's Send). Send when it's idle puts the message in the agent's **queue**: a message *held* in the engine's held store
(`docs/automations.md`, "The person's queue"), one queue per terminal, in order, each delivered by the engine when the core's record puts the agent at rest and its screen asks nothing, **one message at a time, the next after the next turn ends**. A queued note or question makes its send record in state `queued` at once ("Queued for Claude Code · 2nd in line"); the engine moves it to `working` (or `not started`)
and takes the snapshot when it types. Where no engine runs, the buttons do not offer the queue (Send now is the only send). **Where it shows:** the pane header's strip ("2 queued for Claude Code · waiting for it to finish", or "waiting: the agent needs you" while it is blocked, with **Show**), and the same line at the top of the Changes notes list. **Show** (or the palette's "Show the messages queued for the agent",
`sends.queue`) opens the dialog `queue`: each message in the order it goes with its first line, where it came from ("note on src/a.rs:12", "question about src/a.rs:12-14"), its place (when it expires is in the row's tooltip, with the whole message, which the list cuts with a fade), and **Edit** (the held-message dialog on that one message; Save keeps it in its place), **Send now** (one `terminal.send`, no `if`, never forced) and **Remove**. The list has the keyboard:
Up and Down move, **Alt+Up and Alt+Down move the message**, Enter or E edit, S sends it now, Delete removes it, Escape closes. (Dragging a row is not built: the keys do it.) Removing a message, or its expiring, deletes its record and takes the "sent to agent" stamp off its notes, so a note that never went does not look sent.

Honest limits: queued messages are sent by the **engine**, so they go while the window is closed; a blocked agent, a question on its screen or a status rundr does not know sends nothing and the message stays queued; nothing is ever forced. A person's queued message does not wait behind an automation's wait-mode message (that one waits for you), and **Send** on an automation's held messages never sends yours.

### Sending a review (the one write to a forge)

`crates/features/review/src/send.rs` (the rules, the state `Rundr.send`, the worker), `crates/features/review/src/sendview.rs` (what it draws) and `rundr_explain::forge::post` (the library: the plan, the four calls, the failures; its allowlist test is `crates/rundr-explain/tests/all/forge_post.rs`). Until it existed rundr only read from forges; the statement "nothing is ever posted"
was true of every other part and is still true of them (threads are read-only, nothing replies, resolves, approves or merges).

- **The switch.** A kit `Switch` in the Settings page's "Requests" section, a `toggle` row (key `allow-posting`, `settings.json`'s `allow_posting`, default **off**): "Allow sending reviews to GitLab", and under it in `small`/`text_muted`, wrapping: "With this on, "Send review" posts your
  notes as comments on the request under your account. Nothing is ever sent without the preview and its confirm button, and rundr never approves, merges, replies or resolves." (`toggle`'s words column is `min_w(0)` and shrinking, 16 pt from the switch, so a long description wraps.) With it off nothing about sending is drawn.
- **The button** (`send-review-button`, a ghost button; `sendview::button`, `summary::send_button`) in the footer of the Summary dialog and in the footer of the notes list, beside the one filled "Export notes". Only with the setting on:
  "Send review…" when `Rundr::send_ready` is `Go`, "Refresh first" when the request's head is not the range's (`Refresh`: it reads the request again and loads the range again where the repository has moved on), and the same "Send review…" **disabled** with its reason in the shared caveat mark beside it (`caveat-send`, `caveat::mark`: the tooltip is the words) otherwise: no open GitLab request, the request
  is being read or could not be, is merged or closed, GitHub, the view is a commit's or the uncommitted changes' ("Sending is from All changes"), no note left to send. The summary and the notes list ask for the request when they open (`change_send_wants`: reading only). **No key and no sequence is bound to it**, `keys.json` cannot bind `change.send`, and the header menu's "Send review…" and the palette's entry only open the preview.
- **The preview** (the dialog `send-review`, the Large preset, title "Send 5 comments to !565?"): the request's title (`send-title`), "Merges into develop" (`send-target`) and "As weskor on gitlab.com" (`send-as`; "As your signed-in account on <host>" until the login is known); a scroll list (`send-items`) with one block per comment
  (`send-item-<n>`: its place in the code's face (`label`: `src/a.rs:12`, `src/a.rs:10-14`, `src/a.rs:7 (old)`, `src/a.rs:30 (hunk)` or `general comment`, cut at its start), "not on a line" (`general`) for a general comment, the caveat mark `caveat-send-cut` for one cut at 60 KB, and for one chosen with Send again a checkbox "Included: posts as a new comment" (`send-leave-<n>`) to leave it out; then the text whole as the forge draws it
  (the interface's type, never mono, selectable)); a rule and "Not sent (2)" (`send-unsent`) with a row per note (`send-unsent-<n>`: its place, and its reason; for one that was sent and written to since, an "Include … as a new comment" checkbox (`send-again-<n>`)) and "1 note was already sent, left out." (`send-already`); then, right-aligned, **Cancel**
  (key `send-cancel`, `autofocus`: Enter does not press a focused button in rune, so Enter sends nothing) and the one filled "Send 5 comments" (`send-confirm`). Tab moves from one to the other; Escape, the close button and a press outside close it.
- **While it sends** (the dialog `send-review-progress`, the Normal preset, title "Sending 5 comments to !565"): a ring and the words: "Checking the request…", "Creating comment 3 of 5…", "Publishing the review…"; a quiet line ("Nothing is visible to anyone until the last step." / "…it cannot be cancelled."); "Cancel" (`send-cancel`) until the publish begins (then it is gone), and "Stopping, and taking away what was made…" once pressed.
  Escape and the close button do nothing meanwhile.
- **When it fails** (the dialog `send-review-failed`, a dialog and not only a toast; its title is `PostError::title`, "Nothing was sent", "1 draft left on GitLab", "5 drafts left on GitLab, not published"): the library's whole outcome as selectable text (`send-failure`, `PostError::explain`: what happened, what was removed, what was not, what to do), "Open request" (`send-open`, only where drafts are left on GitLab) and **Close**
  (`send-cancel`, `autofocus`). Nothing is marked as sent.
- **When it went:** the dialog closes, the notes are stamped (`posted` in `notes.json`, written at once) and a toast "Review sent to !565" ("5 comments as weskor") has the action **Open request** (`https://` on the request's own host only). A note that was sent says so: "Sent 2h ago" and, once its text was changed, "Sent 2h ago · edited since" (`sendview::sent_words`): in its card among the rows, and in the notes list after its anchor.
- **Scene and tests.** `change-send-review` (`fixture::send_notes`: the two notes of `two_notes`, a note on a removed line, one on the first hunk of `fold.rs`, one whose hunk is gone, one empty, one sent two hours ago, one sent and edited since): the preview over Review; a scene calls no forge and its send is `send::scene_post`, whose outcome a script
  chooses with `RUNDR_SEND_OUTCOME` (`sent`, `fail3`, `stuck`, `publish`, `forever`; honoured for a scene only). `app/src/hosts/review_tests/send_tests.rs` (in process: the setting, every reason the button is off, the preview's words, Cancel's focus, Enter, Tab, the named button, Send again, what a send does to the notes, the failure dialogs, the progress and Cancel, and that no key, no sequence and no palette command sends: all the poster seam, never `glab`)
  and the library's tests against a fake `glab` (`crates/rundr-explain/tests/all/forge_post.rs`) hold the rules. **Only a fake `glab` has been used; nothing was run against a real GitLab.**

### The window around the sidebar, and traffic lights

The sidebar spans the window top to bottom and the tab strip starts at its right edge (`app/src/views/window_tests.rs`
draws a scene in process and checks that open, as a rail and with the lights, at three window sizes, and that the
top strips drag, double-press and let their buttons press). The traffic lights are macOS-only. A headless run can
lay out as macOS does and paint them: `RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --scale 2`
(room kept at the leading edge, the rail 80 points wide; rune's `--chrome` paints the three lights and lists any element within
4 points of them: "0 overlapping elements" is the pass). It cannot show the system's own drag, the lights' hover or full screen.

### A terminal that is starting

A new space, a new tab, a split, an agent's tab and a worktree's first terminal (they are the same three commands, `space.new`, `tab.new` and `pane.split`, with a program) **appear in the frame the key was pressed**: the pane is a placeholder (`Content::Starting`) while herdr-core is asked, on the `rundr-start` worker, for the terminal
(`crates/rundr-core/src/start.rs`: one machine for each pane; `starts.rs`: the set; `app/src/starts/`: the driver). The press never waits for the core (a core that takes 3 s or never answers: `app/src/starts/tests.rs`). What the pane says:

| State | The pane | Keys |
|---|---|---|
| starting (< 2 s) | its header with the title it will have, the mark, and after the loading delay (0.25 s) the one busy ring; nothing else | text and Enter (and Backspace) are **held for this pane**: at most 256 bytes; a paste is held only as one plain line and within the bound, else refused with the note and not truncated; any other key (an arrow, a chord of the program's) is not sent, and the pane says so |
| slow (≥ 2 s) | "Still starting…" and Cancel | what was held is let go ("What you typed while it was starting was not sent"); keys typed now are not held (the same words) |
| failed (the core said no, or nothing in 10 s) | why, "Try again" (the same request: a terminal made by the first try that comes late fills the pane, and one made by the second is ended) and "Close" | nothing is held |

**Typing safety.** Held keys go to the terminal this pane gets, in order, in one write once it is attached, and to no other: the pane takes the keyboard itself (it is a focusable element, so a terminal beside it never hears the keys), the buffer stays with the pane when the focus moves, and nothing is delivered after a
slow start or a failure. A locally running core answers in milliseconds, so the usual "new tab, then type at once" arrives whole. **Closing** a starting pane (the cross, Cancel, Close, `pane.close`, its tab or space) cancels the start: if the core answers with a terminal later it is killed, and nothing appears; no terminal is orphaned. The layout document (`doc.set`) is written when the
core has answered: a placeholder is left out of the document and of the saved window (`mirror::Document::capture`, `boot::Snapshot::capture`; tests in `starts_tests.rs`), so herdr-app never sees half a pane. Two quick presses are two panes in the order pressed, each with its own request, whichever answers first.
Pictures: `scripts/look.sh terminal` (`term-starting`, `term-still-starting`, `term-start-failed`, dark and light).

### Quitting

Quitting closes the window at once. What is the window's is written first on the UI thread (the saved window, `view.json`, `ui.json`, the notes and coverage, the first-quit notice's state); what is left (the last write of the layout to herdr-core, and the stop of an engine this window started when "Keep automations
running" is off) runs on threads of the exiting process that it waits for **at most one second** after the window is gone (`rundr_core::goodbye`), then exits whatever is left. What the cap can cut: the last layout change if the core takes more than a second to take it (the next launch
reads the core's layout and puts back, by their labels, the terminals it does not show), and the confirmation that an engine stopped (the stop is sent first, and the engine ends on its own time).

### Narrow windows, back and forward, and dragging tabs and panes

**Narrow** is a window under OpenCode's 768 pt (`app/src/narrow.rs`; the Changes tree sheet, the Files pane and the app all read `narrow::BREAKPOINT`). It is
measured from the window's laid-out width, so a tiled half screen is narrow whatever the sidebar was. Proof sizes: 960x1080 (wide), 760x1000, 640x800 and 480x800.
- **The sidebar is a drawer** over the content (`drawer`, 268 pt, `Transition::move_edge(Leading)`, a `drawer-scrim` behind it). The titlebar's leading button
  (`titlebar-sidebar-toggle`, `sidebar.toggle`) opens it; the scrim, Escape and any command chosen in it close it; while it is open the focus stays inside it
  (`modal_tx`). It holds the whole sidebar: Spaces, Agents, the footer. Widening the window drops it and brings the sidebar back; narrowing does not open it.
- **The Settings rail is a selector** under a Back row (OpenCode's `narrow_bar`: Back, and the section as a popup menu button, `settings-mobile-menu`), the search under it; every section is an item of it, Developer (the last) included.
- **The palette and the dialogs are sheets** from the bottom edge (`opencode_ui::sheet`, 16 pt top radius): `palette-sheet`; the dialogs through `rundr_ui::dialog::layer` (the notes-to-the-agent preview among them: `tell-notes-sheet`); Search in files, which draws its own surface in the palette's look, the same way (`find-sheet`, a press on its scrim or Escape in its field closes it). `scripts/look.sh shell` draws each at 760, 640 and 480 wide. A tip card (`toast-stack`) is inset 32 pt from the window's edge, 16 where it is narrow, so it is never over the scroller's 8 pt strip.
- **Split panes** show one at a time, the focused one, under a row of chips (`pane-switcher`, `pane-chip-<id>`) when any pane would get under 360 pt
  (about 44 columns at the terminal's 13 pt; `narrow::PANE_MIN_W`). A chip press and `pane.go`/`pane.swap` move the shown pane (the keyboard's neighbours are the panes
  before and after it in the tab's order). **PTY sizes:** hidden panes are not built, so they are not laid out and not resized; the shown pane gets one resize to its
  new width; nothing is closed and no split weight changes in the core, so widening the window restores the split and each grid is refitted once.

**Back and forward** (`app/src/nav.rs`, the machine `rundr_core::nav`) walk the last 50 places: a terminal tab, the Changes panel (with the file or step being read) and the Files panel; a place is where the keyboard is. Keys: `ctrl-alt-left/right`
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
| a space's row between two rows | the line (2 pt, `interactive`) between two blocks; the dragged block is dimmed in its place | `space.move`; one place at a time, `space.shift` (Move space up/down, `ctrl-alt-up`/`ctrl-alt-down`, `cmd-ctrl-up`/`cmd-ctrl-down` on macOS) |
**Spaces.** A space is a block: a checkout and the worktrees nested under it move together (the copy that follows the pointer holds the rows, and all of them are dimmed in place), and land
between the blocks of the checkouts of the same machine, never inside another checkout's block. A nested worktree moves among its checkout's worktrees and only there. Order is one order
per machine, the one the core's document keeps (`Document.spaces`, a list): the nesting is not stored, it is what git says (`spaces::ordered`: a worktree hangs under the first space on its
repository's own checkout, wherever it is in the list), so a move only writes the order, nothing herdr-app does not read, and the worktrees of a checkout keep the order they have in that
list. `Model::move_block` puts the block (the checkout and its worktrees, in the model's order) in one run before or after the other block; it refuses, changing nothing, for a space of another
machine. `space.shift` and the space menu's Move space up / Move space down (off at the ends of the space's level, with the keys) do the same one place at a time, on the selected space by default.
A space on a machine whose layout cannot be written (a machine that is away) is refused as any change to it is. Scenes: `spaces-nested`, `spaces-menu`, `spaces-drag-block`, `spaces-drag-nested`,
`spaces-drag-invalid` (`scripts/look.sh shell`).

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

**One colour source.** `crates/rundr-ui/src/theme.rs` is the tokens module. Settings' `color_theme` (default `oc-2`; any of OpenCode's 47 ids, clamped through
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
`THIRD_PARTY_NOTICES.md`); the file trees stay grey (Pierre's glyphs). Settings' "Coloured file icons"
(`coloured_file_icons`, default on) turns the badges grey. `RUNDR_GREY_FILE_ICONS=1` does the same in a scene.

**Code colours.** Code and diffs are drawn in Pierre's colours by default (Settings › Appearance › "Code colours", `code_colors`: `pierre` or `theme`; a file with no key is `pierre`): the ground (#0a0a0a dark, white light) and text, Pierre's syntax colours, the line numbers (the text 65 % toward the ground, the added or removed colour on a changed line), and the changed lines with Pierre's formulas (a row is the ground mixed in Lab 20 % dark, 12 % light toward the added or removed colour; a changed word is that colour at alpha 0.20 / 0.15 over the row; a separator is the ground 15 % toward white or 4 % toward black). `theme` is OpenCode's, from the colour theme as before. It follows everywhere code is drawn (Review, split, Walkthrough excerpts and Read pages, the Files viewer, notes and threads, the Overview's code blocks). Chrome around the code (cards, bars, the tree) keeps the theme's. Where Pierre has no value: selection is `#009fff` at 20 % over the ground, hover and the cursor line are Lab mixes of the ground (9 % / 3 %), the seen bars keep their 40 % dimming, find matches are the theme's warning, a renamed file's letter is `muted`, and the syntax has no kind for markup tags (they are keywords). The Review tree's rows end in `+N −M` and the status letter in Pierre's git colours. `RUNDR_CODE_COLORS=theme` draws a scene with the theme's. Pierre's values: `@pierre/theme` 2.1.0 and `@pierre/diffs` 1.7.2, Apache-2.0 (THIRD_PARTY_NOTICES.md).

**Code font.** The windows' monospace text (diffs, excerpts, Read pages, paths, figures, the Files viewer, hunk separators, inline code) is one font, **OpenMono by default** as in OpenCode: Settings › Appearance › "Code font" (`code_font`, saved by name) is a choice of OpenMono, IBM Plex Mono and the system's monospace (`ui-monospace`: SF Mono on a Mac), or an installed family typed beside them; the row shows a line of code in the font in force. A `settings.json` from before the choice says `""` (what the old switch wrote for IBM Plex Mono and for never having chosen): that is the default, as OpenCode's own migration; a file that names OpenMono, IBM Plex Mono, the system's or a family keeps it. The terminal's font (Settings, Font) is not this setting and is unchanged: it accepts `OpenMono` and `OpenMono Nerd Font` (the second adds the Nerd icon set to the fallback chain). The fonts are embedded (`app/assets/fonts/`, 3.8 MB), given to every window with the app, and **OpenMono's Regular answers every weight below 600 and its Bold 600 and up** (`rundr_ui::fonts`, OpenCode's `FACE_WEIGHTS`: inline code at weight 530 is Regular, not Bold). OpenMono's advance is 0.6 em, which the code view assumes for its gutter and its sideways scroll width (measured: 600 of 1000 units, as IBM Plex Mono's). Scenes take `RUNDR_FONT` (the terminal's) and `RUNDR_CODE_FONT` (a choice by name). Licences: `THIRD_PARTY_NOTICES.md`.

**Text rendering** (Settings › Appearance › "Text rendering", `text_renderer`; the palette's "Cycle text rendering", `app.text_rendering`) is OpenCode's: how the windows' own text is rasterised, switched live, each pick saying which it is in a toast. The choices are the default, Windfoil (macOS weight, Chromium weight, RGB subpixel), Slug, Chromium-like, ClearType (Windows), Retina-like and Hinted GPU; one this machine cannot draw is listed disabled with its reason, and one that falls back draws what it can and says why (`rundr_settings::rendering`, a state machine: unapplied, applied, fell back). **The default draws without font smoothing on a Mac** ("CoreText's text without font smoothing, as official draws it"): rune's own default there is the stem-thickened text, which is heavier and more saturated than OpenCode's; elsewhere it is rune's default (Windfoil with Chromium's weight). The terminal's "Text smoothing" is `Auto` by default and follows it: it thickens where the window's mode does (so it does not on a Mac by default, beside labels that do not), and On and Off decide for the terminal alone. A run started with `--font-smoothing MODE` draws that mode.

**The Settings page in a scene.** `--scene settings` (and `settings-appearance`, `-terminal`, `-changes`, `-requests`, `-walkthrough`, `-notifications`,
`-shortcuts`, `-machines`) draws the page at that section, and `--script` presses it as in any scene; scenes never write a file. This replaces the
`--settings-window` flag, which is gone with the second window.

**The shortcut editor** (`crates/features/settings/src/shortcuts.rs`, `keyedit.rs`; the recorder and its clash dialogue follow OpenCode's `features/settings`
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

**Notifications** (`alerts.rs`, `crates/features/settings/src/notifications.rs`). `Settings.alert_kinds` is a map from a kind's id (`needs_you`, `finished`,
`checks_failed`, `checks_passed`, `comment`, `review`, `conflicts`, `ended`) to `{notify, sound}`, both on for a kind that is not there (an older file loads
unchanged); the master `sounds` and `notifications` switches stay and are checked first. Only "needs you" and "finished" have a sound, rundr's own
`request.mp3` and `done.mp3`; the others are notifications. Each row's **Test** goes through `alerts::seam` (the one place a notification is sent and a sound
played, which a test replaces and a scene logs to `RUNDR_NOTIFY_LOG`), ignores the row's own switches (it is how you hear what they would do) and still obeys
`RUNDR_NO_NOTIFY` and `RUNDR_NO_SOUND`.

**The focus ring.** One style for every control: 2 points of `border-focus`, 2 out from the control (`opencode_ui::focus`). The window sets it as the view's
default (`Cx::focus_ring` in `views::view`), so a control that sets nothing has it; rows, tabs and controls flush with an edge that clips use
`FocusExt::focus_inset` (inside), and the kit's widgets draw the same ring from the kit's `border_focus`, which `theme::kit` sets from the same `Pal`
(the accent, where one is chosen, tints both). Where a kit widget draws its ring itself (a segmented control's inside, a text input's inside) it is the
same colour and width; its offset is the kit's and is not a token, so it is not changed here.


## OpenCode adoption, wave 2b: open in, terminal safety, diagrams, new worktree, agent activity

### Agent activity rows

A row of the Agents list (`ag-<address>`) that has a last activity line or sub-agents ends, between its age and its mark, in a 16 pt chevron button (`ag-toggle-<address>`: OpenCode's `style::arrow`, `icon_faint`, `radius.sm`, hover instant, focusable so Tab reaches it, Space presses it; tooltip and label "Show activity" / "Hide activity", `expanded` set). A row with nothing to unfold (no title, no sub-agent) has none. Unfolded, under the row and one `INDENT` in (`INDENT` more per level of sub-agent): the agent's **last activity line** (`act-<address>`, `ROW_HEIGHT`, `small` in `text_muted`, one line cut with an ellipsis, the whole line in the tooltip; at its end the time since its state last changed as an odometer, `act-time-<address>`, `small` `text_faint`; pressing it shows the agent's terminal as its row does) and one row per **sub-agent** (`sub-<address>`, `ROW_HEIGHT`, OpenCode's `subagent_card` anatomy): a 16 pt mark (`sub-mark-<address>`: the ring spinner `views::spinner` while it works; `status_dot` otherwise: `connected` green done, `failed` red, `needs_auth` amber waiting, faint with no word), the title (`text_xsmall`, `text_base`, room by character count up to 112 pt), its muted detail (`small`, `text_muted`, its terminal's title; left out when under 40 pt of room, never a bare ellipsis) and its run time as an odometer (`sub-time-<address>`, `small`, `text_faint`): counting from `created_ms` while it works or waits, frozen at its last change once done or failed, none when the record has no start. Pressing a sub-agent peeks (`terminal.peek`), its right-click menu is `menus::sub_agent`. Rows arrive on the list's own `disclosure` spring (the kit's motion for the list). Folded is the default; the choice is per agent terminal in `ui.json` (`agents_open`, never synced, forgotten when the agent ends: `agents::forget_ended`). Times tick from the window's twice-a-second poll (`Rundr::activity_tick`) only while an unfolded row has a counting time; the clock is `activity::Clock` (the real one, or pinned by a scene/test). No setting, no command: the chevron is a control of the row. Rail unaffected. | `activity.rs` (pure: `derive`, `elapsed`, `Clock`), `views/activity.rs`, `views/sidebar/` (`agent_row`)

What the core's record gives (no new protocol), for every program alike (claude, codex, omp, any program that reports a 7501 status): the terminal's `title` (the last line), `status` word and `status_ms` (when it last changed), `created_ms`, `finished_ms`, `parent`, `name`. A sub-agent is a live terminal whose `parent` is the agent's. The `records` field (other 7501 records by id) is not read: its shape is not documented.


Scenes (fixed data, activity clock pinned at `activity_scenes::NOW`): `agents` (all folded), `agents-open` (a working agent with a running, a done and a failed sub-agent, and one that needs you with a waiting sub-agent, unfolded), `agents-long` (long words cut), `agents-empty`, `agents-rail`. Script key: `ag-toggle-<address>`. Proof: `.desk/proof/wave2b/agents/commands.sh`.

### Terminal safety, find and prompt jumps

- **Paste guard** (`crates/features/terminal-safety/src/guard.rs`): every person's paste (paste key, menu Paste, middle click, files dropped) goes through `rundr_feature_terminal_safety::paste_text`. OpenCode's rule (`opencode-rune:features/terminal-surface/src/paste.rs`): one line sent as is; one line plus a break sent without the break; several lines or control characters (not tab/newlines) into a program WITHOUT bracketed paste ask first; with bracketed paste everything is sent whole except text holding `ESC[201~`, which asks in both. Dialog `terminal-paste-dialog` (Normal preset): title "Paste N lines into the terminal?" / "Paste control characters into the terminal?", scrolling preview `paste-preview` (lines `paste-line-N`, control characters in caret notation `^[`, `^C`, `^?`, capped at 200 lines x 240 chars), `paste-cancel` (autofocused; Enter does nothing, Space presses it), `paste-confirm` ("Paste", sends without the last break), checkbox `paste-dont-ask` (applies on Paste only; writes `terminal_paste_warning: false`). Setting off: pastes go whole, as before.
- **Link question**: `rundr_term::links::doubt(target, shown)`. Opens at once when the link is what it says and is http/https/file; asks when an OSC 8 link's text differs from its target (trailing `/` ignored) or the scheme is not http/https/file (ssh, mailto, tel...). Dialog `terminal-link-dialog`: `link-shown`, `link-target`, `link-cancel` (autofocused), `link-confirm` ("Open"). Opening goes through `links::open`; tests and scenes replace it with `links::set_opener`.
- **A path an agent prints is a link** (`crates/rundr-term/src/paths.rs`, `Terminal::path_at`, `Rundr::open_path` in `app/src/terms.rs`). Same hover as a URL: the link modifier (Cmd on macOS, Ctrl elsewhere; Shift may be held too) underlines it (the terminal's text cursor stays, as over a URL). A word is looked at when it has a `/` or a dot or a place after it; quotes, backticks and brackets around it, the punctuation after it, a diff's "a" and "b" prefixes, `~/`, absolute and relative paths are handled, and so are the places `:42`, `:42:7`, `:42-50` and `(42,7)`, over lines the terminal wrapped. It is a link only when the file exists, resolved against the terminal's folder and then the space's (`and/or`, `1/2`, version numbers, a missing file are not links; a folder is one only when the word ends in `/`). **The disk is looked at by a worker, never on hover** (`Looks::ask` hands the job to the window, which runs it off the UI thread and looks for the link again when it is back; the answer is kept for 10 s per folder and word), so the underline appears a moment after the modifier is first held over a word. Clicking opens it beside the terminal with the keyboard staying in it (unless the panel is maximised): in **Review** at that new-side line (the nearest line the hunks show, the last one for a line past the end of the file) when the file is part of the open change, else in the **Files** viewer at that line (the last line for one past the end), a folder in its tree. With Shift the file opens at its line in the Open in editor. A path outside the space's folder (a `..` out of it, an absolute path elsewhere, a link that leaves it: judged by where the file really is) asks first with the Files pane's question and shows nothing before the answer. Nothing runs, nothing goes through the system's opener, and no other question is asked: what the text shows is what opens. A terminal on another computer has no path links ("Files are read on this computer only"). Right-clicking a path link has the Open in rows of the file. No palette command: a keyboard way to open the path under the cursor is not offered.
- **Find in terminal** (`crates/features/terminal-safety/src/find.rs`, `Terminal::find`): libghostty's search API over screen + scrollback (ASCII case-blind; the case switch keeps exact matches). Bar `term-find` over the pane's top right: field `term-find-input`, count `term-find-at` / `term-find-total` (odometers, "n of m", newest = 1) or `term-find-none` ("No results"), `term-find-case`, `term-find-prev`, `term-find-next`, `term-find-close`. All matches washed (theme `find_match`), current in `find_current`; Enter older, Shift+Enter newer, Escape closes and returns the keys.
- **Prompt jumps**: `Terminal::jump_prompt` scrolls by libghostty's OSC 133 row marks; no marks -> toast "No prompts to jump to". No shell integration is injected and no prompt-pattern heuristic exists (OpenCode has neither for this).
- Settings: `terminal_paste_warning` (Settings > Terminal > Safety, row `paste-warning`). Commands: `terminal.find` (ctrl-shift-f), `terminal.prompt-prev` (ctrl-shift-up), `terminal.prompt-next` (ctrl-shift-down); palette "Find in terminal", "Jump to previous/next prompt"; Terminal group of the shortcut editor. (macOS cmd-f is not bound: `cmd` means Ctrl on Linux in the shared keys.json and would collide with readline.)
- Scenes: term-paste-lines, term-paste-controls, term-paste-long, term-paste-ticked, term-link-text, term-link-scheme, term-link-both, term-find, term-find-matches, term-find-none, term-find-case, term-prompt-landed, term-prompt-none, term-path-hover, term-path-files, term-path-review.

### Open in (`crates/features/open-in/src/menu.rs`, `app/src/hosts/open_in.rs`, `settings_page/open_in.rs`)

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
  (`open_in::menu::changes`, titled by what they open: `parse.rs:10`) open on a right-click on a tree row (the Menu key too), a file header (`df<n>`) and the diff's and buffer's code
  (the line under the pointer, by the code view's row key `df<n>.n<line>`, `cl<n>`).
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
- **Scenes** `openin-sidebar` (a remote space among local ones), `openin-remote`, `openin-terminal`, `openin-terminal-unknown`, `openin-review`, `openin-review`, `openin-buffer`, `openin-buffer`,
  `openin-worktree`, `openin-commit`, `openin-settings`, `openin-settings-bad`, `openin-settings-gone`, `openin-failed` (their files and folders are really on the scene's `RUNDR_HOME`).

### Diagrams in prose (`crates/rundr-ui/src/mermaid.rs`, `crates/rundr-ui/src/mermaid_view.rs`)

A fenced ```` ```mermaid ```` block at the top level of a step's narration (Read page) or of the Overview's description is drawn by `rune-mermaid` through the kit (`MarkdownStyle::from_kit`, so the colour theme, dark and light, and the view's palette). Nothing else reads the source: no HTML, no link, no fetch. The text is cut at each diagram (`mermaid::split`, pulldown-cmark offsets; the first word of the info string, any case, `mermaid {a=b}` and `mermaid,x` count); the prose between stays what it was: plain text in a Read page (the word being spoken lit where it is, its range rebased onto the run), the kit's Markdown in the Overview (one per run, 12 pt apart). A text with no top-level fence is drawn exactly as before (one paragraph, one Markdown, same keys). A fence in a list item or a quote is not cut out: the kit draws it in place, unless it is over the caps (`mermaid::guard` turns its `mermaid` into `text`). Threads of the discussion keep the kit's own Markdown; `mermaid::cap` makes any fence of one over the caps plain code.

- **Card**: the kit's diagram surface and hairline, `k.radius.md`, `w_full` up to the prose column (Read: the page's prose column; Overview: `CONTENT_W − 32`). Head (`control::LARGE`): the diagram's first line, `ty::caption`, `text_muted`; then four quiet icon buttons (`ControlSize::Small`, `GhostMuted`, tooltips, `leaves_keys`): Zoom out, Zoom in, Fit to the column, Copy source (`Tx::copy` and a toast "Diagram source copied"). Under it a viewport as wide as the card and as high as the drawing at its zoom plus `space::MD` all round, at most 480 (`HEIGHT_MAX`, the Read map's limit).
- **Pan and zoom**: the viewport is a `scroll_xy` with `scroll_edge_fade(space::LG)` (the Read map's): the wheel and a trackpad scroll it both ways, dragging the background pans it (`Cursor::Grab`), Ctrl+wheel and a pinch zoom about the pointer (`on_magnify`), the buttons zoom about the middle by 1.25 (0.5 to 4, the end button is disabled), Fit is zoom 1, scrolled to the start. Zoom 1 is the size `rune-mermaid` laid the drawing out at for the column (a wide left-to-right flowchart turns top-down; a wider drawing is shrunk to 0.6 and then scrolls). No keys: the grammar's keys are the page's. The zoom is kept per diagram in `ChangeView::mermaid` (`Panes`), the scroll by rune.
- **Caps** (an untrusted text): source over 20 KB (`MAX_SOURCE`), more than 6 diagrams in a text (`MAX_DIAGRAMS`), an empty source, a type or source `rune-mermaid` does not read (it also leaves drawings of more than 400 items), a drawing that panics (caught). The laid-out drawing is kept by source, width and colours, so it is laid out once. The worst source the reader accepts lays out in ≈0.3 s in a debug build; a source at 20 KB is refused before that.
- **Not drawn**: the ordinary code block (the kit's) with a muted line over it, "Could not draw this diagram" (`ty::caption`, `text_muted`), whose tooltip says why (over the size cap, over the count cap, nothing in it, not a diagram it can draw, drawing failed). Over, not under: a source over the cap is hundreds of lines.
- **Notes** of a sequence diagram are `layer_02` with `border_base`, not the kit's warning yellow (warning tokens are for caveat marks and "Updated" only).
- **Accessibility**: the drawing is role `img` (exposed as `image`), name `Diagram: <first line>`, description the source; the note's description is the reason.
- **Element keys** (`{id}` is `read-{step}-{n}` or `overview-{n}`, `n` counting the text's diagram fences from 0): `diagram-{id}` (the card, or the column of a diagram not drawn), `-head`, `-caption`, `-zoom-out`, `-zoom-in`, `-fit`, `-copy`, `-pan` (the viewport and its scroll key), `-sheet`, `-drawing`; `-note`, `-source` for one not drawn; prose runs `read-prose` (the first), `read-prose-{n}`, `overview-markdown` (one run) or `overview-markdown-{n}`.
- **Settings / commands**: none.
- **Scenes** (fixed data, `fixture_mermaid`): `change-read-diagram` (flowchart and sequence diagram), `-wide` (a sequence diagram wider than the column and a tall chain), `-bad` (an unknown type, a header with nothing under it, and a diagram after them), `-cap` (a source over 20 KB), `-many` (seven in a row), `change-overview-diagram`. Proof: `.desk/proof/wave2b/mermaid/commands.sh`.
- **Not changed**: the generator's prompt, the walkthrough map (`diagram.rs`), the Play layout's caption, the Read cursor, keys, coverage and dwell. The narration's speech still reads a fence's source aloud (the schedule is built from the narration as it is).

### New worktree

**New worktree dialog.** `worktree.new` (palette "New worktree…", no default chord; bindable in the shortcut editor, which lists every palette command) and the space menu's "New worktree…" (a space on this computer inside a git repository; on another machine the row is there, off, with the note "Only for spaces on this computer"; outside git there is no row). OpenCode's `DialogSize::Tall` preset (480 wide, a short form that reveals a list under a choice), built on `rundr_ui::dialog` (`Spec`, `layer`), in every view of the window.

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

While git runs, Escape, the cross, Cancel and a press outside do nothing (the process is quick and is never killed halfway). With the list open, what follows it (folder, switch, notes) waits. Colours are tokens only (`danger`, `muted`, `faint`, `layer2`, `interactive`, `on_fill`). No settings. Command: `worktree.new` (arg `space`). Scenes: `worktree`, `worktree-valid`, `worktree-bad-name`, `worktree-duplicate`, `worktree-folder-exists`, `worktree-inside`, `worktree-base`, `worktree-existing`, `worktree-existing-picked`, `worktree-dirty`, `worktree-notrepo`, `worktree-bare`, `worktree-unborn` (fixed data, `crates/features/worktree/src/fixture.rs`; `RUNDR_WORKTREE_OUTCOME=ok|fail|left|forever` picks what `git worktree add` does in a scene).

### Palette sentences, keys help, shortcut editor

**Keys help and shortcut editor**: both name a key by `keyedit::title_of` (the palette's title where the palette has the command, else the act's or a written phrase): "Go to tab 3", "Paste an image",
`Type “^W” into the terminal` (a control character as `^W`, Escape as `Esc`), never `tab.select 3`, `terminal.paste_image` or `types "\u{17}"` as the help used to say for what the palette does not list
(`views::overlays::help_groups` calls `title_of`; its own command-name fallback is gone). Test: `no_default_key_is_named_by_a_command_id_or_a_control_character`.


## Tools: rewind, tips, search in files, dictation and the stories

All four are crates (`crates/features/{find-files,rewind,tips,dictation}/`) that `app/src/toolbox/` (state `Rundr.toolbox`) aggregates, and a fifth thing, the story playground, in `app/src/stories/`. The shared files they touch are few and each edit is one block (see
`.desk/proof/lane-tools/DONE.md`). Every command is in the palette and the shortcut editor, every setting has a row in the Settings page, and a key keeps one meaning.

**Rewind layout debugger** (`crates/features/rewind/src/lib.rs`; Rune's `rewind` module, `Scrub` and `Clip`). Setting `dev_rewind` ("Frame rewind", in Settings → **Developer**, the last section of the rail, which holds this row only; the tips row stays under Notifications and the dictation row under Terminal, where a person looks for them; **off by default**). With it
on, the poll attaches a `Rewind` recorder to the window (`Tx::record_rewind`); with it off nothing is allocated, `record_rewind` is never called and the poll's look is one comparison of a bool. The command
`app.rewind` (Ctrl+Alt+Shift+R, ⌘⌥⇧R on a Mac, "Rewind the window's frames") freezes the window (`time_scale(0)` on the window's root only while it is open) and puts Rune's scrubber over the last minute
of frames: the elements that moved are outlined, a jump is marked on the track. The scrubber has every key while it is open (Escape or the chord closes it; Ctrl+S saves). **Send** writes the bundle
under `$RUNDR_HOME/rewind/<ms>/` and types its path into the front space's attached agent terminal through the ask seam (`requests::ask`: no Enter, and
the clipboard when nothing can be typed into); **Save** writes it and says where. The newest 20 folders are kept. A bundle holds `summary.md` (the note typed in the scrubber, the stretch, the jumps and what moved most),
`trace.jsonl` (every element's rectangle and opacity per frame, in motion-lint's format) and `contact.png` (twelve frames drawn from the recorded rectangles). It holds geometry, opacity and element keys (which can name
a file, a space or a terminal's address) and the note; it holds no pixels of the window and no terminal text. The scrubber is Rune's own and draws in Rune's dark ink in a light theme too.

**Tips** (`crates/features/tips/src/lib.rs`, `crates/rundr-kernel/src/clock.rs`; the idea is OpenCode's `features/tips`). A state machine, `step(&mut Phase, &mut History, Event) -> Vec<Effect>`, with no clock or window in it. At most one
card a day (`INTERVAL_MS`, 24 h after the last one was closed); the first only after an hour of use (the time the window was shown: a hidden window or one that has lost focus is not use); only while
the window is shown, no input for 4 s and nothing modal, menu or panel open (a card that a dialog opens over is taken away, not handled, and comes back). A card stays until its
cross, its button, or "Don't show tips" (the setting `tips`, Settings → Notifications). Each tip is shown once, and the one that was shown and not closed is shown again first. Nine tips, each for a thing
rundr does (the keys help, a space's menu, Requests, the Changes view, the Files pane, Search in files, Find in a terminal, notes to the agent, themes); a card names the key as the keymap has it now.
`tips.json` in `$RUNDR_HOME` keeps what was shown and handled and the hours of use. The clock is a trait (`Clock`); `app/src/hosts/tips_tests.rs` moves a fake one.

**Search in files** (`crates/features/find-files/src/lib.rs`, `crates/features/find-files/src/view.rs`; the engine is `rundr_explain::find`). The command `files.search` (Ctrl+Shift+G, ⌘⇧G; "Search in files"; Ctrl+Shift+F stays the terminal's find)
opens a `DialogSize::Large` dialog in the LIST look over the selected space's folder: a field, the case / whole-word / regex switches (Ctrl+Alt+C, Ctrl+Alt+W, Ctrl+Alt+R; Cmd+Option on macOS: a bare Alt or Option letter types a character on many layouts; the chords are in the switches' tooltips), and results grouped by file, each with its line, a preview and the match
lit. Results stream while the search runs and are ranked when it ends (a file named for the query, then its folder, then the most matches, the shallowest path); the arrows and Ctrl+N/P move,
Enter opens the file at the line in the Files pane, the row's menu has "Open in editor". The engine is one for this and for the Changes view's repository search: `rg --json` when `rg` is on the PATH (run
through the process seam with an argv, so nothing is parsed by a shell), the built-in matcher (the `regex` crate; `git ls-files` or a walk) when it is not, `git grep` over commits and the working tree for
the Changes view. It runs on a thread, is cancelled by closing the dialog or typing again (the child is killed within 40 ms), stops at 2000 matches or 20 s and says so, and respects `.gitignore` (git's list
when the folder is a repository; `rg`'s own rules). A remote space has it disabled, with the reason ("Files are read on this computer only"). A query of fewer than two characters searches nothing.

**Dictation** (`crates/features/dictation/`; the idea is OpenCode's `features/dictation` and its `hex-client`). Hold-to-talk with the command `app.dictate` (Ctrl+Shift+M, ⌘⇧M; "Dictate"; a press shorter than
0.3 s listens on until the next press, Escape throws it away), a mic button in the focused pane's header, a Settings row (Terminal → Dictation, **off by default**) that names Hex's download as text and
says rundr does not start it, and a second row, **Longest recording** (`dictation_max_secs`, 30 s to 10 min, 2 minutes by default). States: idle, listening, transcribing, inserting, failed (`machine.rs`, pure).
**The microphone is on exactly in the listening phase** (`Phase::is_recording`), and the mic's words say "Recording…" in it and in no other. The listening phase carries what ends it: the key that started it while it
is still down (its release, and only its release, ends a hold; a key repeating presses nothing; a release with no hold is ignored), when it began, and where the keyboard was. A second press, Escape, the window
losing the keyboard focus, Dictation being turned off, the app quitting, the keyboard leaving the pane the recording began in (the pane closed, another pane, or the keyboard moved to a side panel: `side.focus`, a press in the panel) and a failure from Hex each end it
(Hex is told to throw it away, or to stop, as the case is: the table in `machine/table_tests.rs`); and a recording on for longer than the longest recording ends by itself as a release would, with a toast that says so.
A recording that begins where no pane has the keyboard (the Changes or Files panel has it, dictating into its search) has no pane header to show it: that is a known gap, bounded by the longest recording and ended by the events above and by the keyboard coming back to a pane. The transport is one trait, `Transport`, faked in the tests; the real one is a minimal
loopback HTTP client for Hex's local API (`hex.rs`). The words are inserted at the caret of a text field that has the keyboard, else as a paste into the focused terminal through the paste guard (`paste_text`):
several lines ask first, like any paste. **What is verified:** the client against the `hex-client` crate's source (its paths, headers, bodies and error codes) and against a stand-in server in
`crates/features/dictation/src/driver_tests.rs`; the machine (its table, and a hold ending on its key's release through rune's own key release) and the insertion in tests, with a fake Hex. **What is not:** nothing here was tested against the real Hex app, and no real Hex was run (so the audio, the recognition and Hex's answers beyond those the client's source lists are unproven), its endpoint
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
