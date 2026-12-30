# How the window's features behave

What the window does now, and the rules and reasons a change must not break. It is for the person who changes the code.

| Looking for | Read |
|---|---|
| the Changes view: Review, Walkthrough, Overview, notes, asking the agent | [changes-view.md](changes-view.md) |
| what a person can do, part by part | [guide.md](guide.md) |
| how it is drawn: tokens, sizes, components, motion, focus | [design-system.md](design-system.md) |
| state machines, crates, tests | [architecture.md](architecture.md) |
| automations, forge requests, skills, the Agent panel | [automations.md](automations.md), [requests.md](requests.md), [skills.md](skills.md), [agent-panel.md](agent-panel.md) |

**To look at a feature**, run `scripts/look.sh <area>`; `scripts/look.sh --areas` lists the areas. Each section names its area or its scenes. [Scenes](#scenes)
has what to know about them.

## Contents

| Part | Sections |
|---|---|
| Layout and keyboard | [The side region](#the-side-region) · [Regions and the keyboard](#regions-and-the-keyboard) · [Overlays and where the keyboard goes](#overlays-and-where-the-keyboard-goes) · [The floating pane](#the-floating-pane) · [Narrow windows](#narrow-windows) · [Back and forward](#back-and-forward) · [Dragging](#dragging) |
| Terminals | [A terminal that is starting](#a-terminal-that-is-starting) · [Undo a close](#undo-a-close) · [Quitting](#quitting) · [Paste guard](#paste-guard) · [Links and paths in a terminal](#links-and-paths-in-a-terminal) · [Find and prompt jumps](#find-and-prompt-jumps) · [Ports](#ports-what-a-terminal-listens-on) |
| Sidebar and pages | [The Spaces list](#the-spaces-list) · [Space avatars](#space-avatars) · [Agent activity rows](#agent-activity-rows) · [Requests, found by rundr](#requests-found-by-rundr) · [The Repositories page](#the-repositories-page) · [The Automations page](#the-automations-page) · [The Files pane](#the-files-pane) |
| Opening things | [Open in](#open-in) · [New worktree](#new-worktree) |
| Commands and settings | [Keys help and shortcut editor](#keys-help-and-shortcut-editor) · [Set a command's shortcut from the palette](#set-a-commands-shortcut-from-the-palette) · [Notifications and toasts](#notifications-and-toasts) · [Updates](#updates) · [rundr's skills for agents](#rundrs-skills-for-agents) |
| Appearance | [Colour themes](#colour-themes) · [Terminal colours](#terminal-colours) · [Code colours, code font and text rendering](#code-colours-code-font-and-text-rendering) · [Crisp at scale 1](#crisp-at-scale-1) |
| Tools | [Rewind, tips, search in files, dictation and the stories](#tools-rewind-tips-search-in-files-dictation-and-the-stories) |
| Checking | [Scenes](#scenes) |

## The side region

Changes, Files and the Agent panel stand beside the terminals. Code: `crates/features/side` (the machine, the divider, the widths, the strip) and
`app/src/side/` (the driver). To look: the `side-*` scenes, area `shell`.

**State.** Each space has one state, kept in `ui.json`: closed, open (which panel is in front, who has the keyboard) or maximised (by the person, or because the
window is narrow). The machine's `step` is pure: whether the panel fits is measured outside and comes in with the event.

**One owner of the keyboard.** `State::owner()` says whether the terminal or the panel has it, and nothing else may decide.

- A press in the panel's card gives the panel the keyboard. So does `side.focus`.
- Choosing a terminal by a command, or pressing its pane, gives it to the terminal. So does Escape at the panel's top level.
- A maximised panel hides the terminals; they stay alive. Choosing a terminal then brings them back, or closes the panel where the window is too narrow for
  both.

**In front.** A panel counts as shown only when it is the one in front in the selected space. Coverage, the request notices, the player's voice and the polls
all ask that one question (`Rundr::change_front()`, `files_front()`). A panel that stops being in front is let go of: nothing floats over it, nothing is read
and the walkthrough pauses. One that comes in front counts nothing as read until the person moves in it.

**Widths** (`crates/features/side/src/width.rs`):

- By default the terminals keep 80 columns, up to 100 where there is room, and the panel gets the rest.
- The panel is never under 480 pt by default. To give it that, the terminals go down to 60 columns.
- A width the person dragged is theirs: at least 40 columns for the terminals and 320 pt for the panel.
- A window that cannot hold both maximises the panel.

Breakpoints inside a panel are measured on the panel, never on the window.

**Resizes** go to the core as the grid changes. While the divider is dragged they are held back (`crates/features/side/src/hold.rs`): at most one every 50 ms
and one at the end, so programs are not flooded with size changes.

## Regions and the keyboard

`focus.next_region` and `focus.prev_region` walk the window's regions: the sidebar, the titlebar, the pane headers, the side region, a page, and the tip card
while it is up. The rules for Tab, regions and roving groups are in `docs/design-system.md`, "Keyboard: regions, Tab and roving groups".

Code: `crates/rundr-shell/src/regions.rs` (the machine), `crates/rundr-ui/src/region.rs`, `crates/rundr-ui/src/roving.rs` and `app/src/nav.rs` (the driver). To
look: the poses `split@region-*`, `names@space-row-focus`, `agents-open@agent-row-arrows` and `tabs-many@tab-arrows`.

| Keys | Where they work |
|---|---|
| Ctrl+F6, Ctrl+Shift+F6 (Cmd+F6, Cmd+Shift+F6 on macOS, which keeps Ctrl+F6 for itself) | everywhere, a terminal included |
| F6, Shift+F6 | everywhere but in a terminal: programs use plain function keys, so the terminal gets them |

- From a terminal, next goes to the first region on screen and previous to the last.
- A region gives the keyboard to the stop it had when it was last left, else to its first stop.
- Escape in a region gives the keyboard back to the terminal it came from. The side region has its own Escape (above).
- With a dialog, the palette or a menu open there are no regions to walk.
- Arrows on the titlebar's tabs select the tab they land on, and the keyboard stays on the strip. A press on a tab gives it to the terminal.
- → and ← on an agent's row open and close its activity.

## Overlays and where the keyboard goes

The dialogs, the palette, the keys help and the peek are layers of one stack: `crates/rundr-shell/src/overlays.rs`.

- Opening a layer records what held the keyboard. Closing it by Escape, the cross, Cancel or a press outside gives the keyboard back to that control.
- When that control has gone, the keyboard goes to the view's root, which takes no key. It never goes to a neighbour that would act on Enter or Space.
- A close that did the work (a confirm that ran, a send that ended) asks for nothing: the work says where the keyboard goes.
- What a palette command or a menu opens goes back to where the palette or the menu was opened from.
- A confirmation opens on Cancel, and Enter there does nothing. Tab reaches every footer button and Space presses it.
- A press on a scrim closes the layer and does nothing else: it never reaches the row under it.

**Menus** (`app/src/menus.rs`; rows and order in `crates/rundr-ui/src/menus.rs`) are drawn by the app on every system. Each row runs the same command a key or
the palette runs.

## The floating pane

"Float pane" (`pane.float`, Ctrl+Shift+I, Cmd+Shift+I on a Mac) lifts a pane out of its tab into a card above the terminals and the side panel, below dialogs
and menus. The card is there in every tab of its space. Code: `crates/features/float` (the machine and the gesture) and `app/src/float/` (the driver). To look:
the `float-*` scenes.

- **It is the same terminal.** Floating and docking never restart or detach it. It is drawn once: by the card, not by the tab's tree.
- **The shared layout does not change.** The pane stays in its tab there, so other clients see it docked, and Dock back puts it where it was. Only `ui.json`
  knows it floats.
- One pane floats in a space; floating another docks the first. A pane that closes stops floating.
- The card is moved by its header and sized by its edges. It stays inside the area when the window shrinks, and its place is remembered for each space.
- Minimise makes it a small capsule; a press brings the card back. Close is the ordinary `pane.close`.
- A tab whose only pane floats says "Its pane is floating" and offers Dock back. A floating pane cannot be zoomed.
- **Keyboard.** A press in the card gives it the keyboard. Escape does not take it away, because a terminal needs Escape. `side.focus` goes terminal, side
  panel, floating pane, terminal. Any other move of the keyboard takes it from the card.
- A card on screen counts as the terminal being in view, so there is no "needs you" alert for it. A capsule does not count.

## Narrow windows

A window under 768 pt is narrow. It is one breakpoint for the whole app, measured on the window's laid-out width. Code: `app/src/narrow.rs` and
`crates/rundr-shell/src/narrow.rs`. To look: `scripts/look.sh shell`.

- **The sidebar is a drawer** over the content. The titlebar's leading button opens it; the scrim, Escape or a command chosen in it closes it. While it is open
  the focus stays inside. Widening the window brings the sidebar back; narrowing does not open the drawer.
- **The Settings rail is a selector** under a Back row, with every section in it.
- **The palette, the dialogs and Search in files are sheets** from the bottom edge.

**Split panes show one at a time**, under a row of chips, when any pane would get under 320 pt (`PANE_MIN_W`), whatever the window's width. A chip, `pane.go`
and `pane.swap` move the pane that is shown. A hidden pane is not laid out, so its program is not resized while it is out of sight. Nothing is closed and the
split keeps its weights, so widening the window restores it.

## Back and forward

`nav.back` and `nav.forward` walk the last 50 places: Ctrl+Alt+Left and Right, Cmd+Ctrl+Left and Right on a Mac. A place is where the keyboard is: a terminal
tab, the Changes panel (with its file or step) or the Files panel. Code: `crates/rundr-shell/src/nav.rs` (the machine) and `app/src/nav.rs`.

- A closed tab is skipped.
- Scrolling, or going to the next file or step, updates the entry in place. A longer jump becomes an entry of its own after one second there.
- There are no arrows in the titlebar: the keys and the palette are the way.

## Dragging

Code: `app/src/drag/`, on the machine in `rundr_shell::drag`. The machine says what a release would do, and the app then runs the same command the keyboard has,
so a drop and its command cannot differ.

| Drag | Command | From the keyboard |
|---|---|---|
| a tab along the strip | `tab.shift` | Move tab left, right, first, last |
| a tab onto another space's row | `tab.to_space` | Move tab to the next or previous space |
| a tab onto an edge of a pane, or held on another tab | `tab.merge` | Merge tab into the next or previous tab |
| a pane header onto another pane: an edge puts it beside, the middle swaps | `pane.move` | `pane.dock`: Dock pane left, right, top, bottom |
| a pane header onto the strip | `pane.to_tab` | Make pane a tab |
| a space's row between two rows | `space.move` | `space.shift`: Ctrl+Alt+Up and Down, Cmd+Ctrl+Up and Down on a Mac |
| a space's row onto a folder's head | `folder.put` | the space menu's Move |
| a folder's head between two folders | `folder.move` | `folder.shift`, in the folder's menu |

- Escape, or a lost pointer, puts everything back. **No move ends a terminal.**
- A target that would change nothing, or that the model refuses, is no target: a space's last tab, the only pane of a tab, a space on another machine.

**Spaces move in blocks.** A checkout and the worktrees nested under it move together, and land between the blocks of other checkouts of the same machine. A
nested worktree moves only among its own checkout's worktrees.

- The order is one list per machine, in the shared layout. The nesting is not stored: it follows from git. So a move only writes the order.
- The layout of a machine that is away cannot be written, so the move is refused.
- Folders are rundr's own (`crates/rundr-shell/src/space_folders.rs`, in `ui.json`); the shared order knows nothing of them. A row dropped beside a row in a
  folder joins that folder. `space.shift` stays inside the folder.

To look: the `spaces-*` scenes, area `shell`.

## A terminal that is starting

A new space, a tab, a split and a worktree's first terminal **appear in the frame the key was pressed**. The pane is a placeholder while a worker asks
herdr-core for the terminal; the press never waits for the core.

Code: `crates/rundr-shell/src/start.rs` (a machine for each pane), `crates/rundr-shell/src/starts.rs` (the set) and `app/src/starts/` (the driver). To look:
`scripts/look.sh terminal`.

| State | What the pane shows | What happens to typed keys |
|---|---|---|
| starting | its header with the title it will have; a busy ring after a short delay | text, Enter and Backspace are **held for this pane**, at most 256 bytes |
| slow, after 2 s | "Still starting…" and Cancel | what was held is dropped, and the pane says so; new keys are not held |
| failed: the core refused, or 10 s passed | the reason, Try again and Close | nothing is held |

**Typing safety:**

- Held keys go to the terminal this pane gets, in order, in one write, and to no other. The pane itself has the keyboard, so a terminal beside it never hears
  them.
- Nothing is delivered after a slow start or a failure.
- A paste is held only as one plain line within the bound. Otherwise it is refused with a note, never cut. Arrows and chords are not sent, and the pane says so.

**No orphans.** Closing a starting pane cancels the start: a terminal the core makes later is ended. After Try again, a late first terminal fills the pane and
the second one is ended. Two quick presses are two panes in the order pressed.

The shared layout is written only once the core has answered. A placeholder is never in it, so no other client sees half a pane.

## Undo a close

Closing a pane, a tab or a space takes it off the screen at once, but its terminals **keep running**, agents included, for as long as Settings › Terminal ›
"Keep closed terminals for" says: Off, 10 s (the default), 30 s or 1 min. The notice counts down and offers **Undo**. When the time is up the terminals end,
sub-agents too. Off ends them at once.

Code: `crates/rundr-core/src/closed.rs` (the machine and the list), `crates/rundr-shell/src/closing.rs` (the driver) and `app/src/closed/` (the window's side).

**Undo** (the notice's button, the palette's "Reopen closed", Ctrl+Alt+Z, Cmd+Shift+T on a Mac) puts back the newest close, then the ones before it:

- They are the same terminals with their scrollback; nothing is started. They return to the same place, share and order, and so does the keyboard.
- Where the place is gone, a pane comes back as a tab in its space, or as a space if that is gone too.
- A terminal that a pane shows again meanwhile (another window brought it back) is neither put in a second pane nor ended.
- No terminal of that close is left parked without a pane. Keys typed meanwhile went to the pane that had the keyboard, never to the closed one.

**In the shared layout** a closed thing is gone at once. Its terminals are parked: their space and tab labels are cleared, so no window adopts them as orphan
tabs. The core calls run in the order they were asked, so a close and a quick Undo cannot cross.

**Nothing runs for ever.** A parked terminal carries the label `rundr.closed` with the time it must end:

- Any rundr window that lists the core ends a terminal past that time, but only when it is also parked as a close parks it, still running and in no pane. The
  label alone is not trusted.
- A quit ends what is pending. So does the core coming back after a lost connection.
- A kill the core refused is asked again every 30 s.
- Only a rundr window does this. Without one, an overdue terminal runs until the next window starts; the automation service does not end it.

Changes coverage, side-region state, float state and a space's own automations are forgotten when the close **ends**, not when it starts, so Undo brings them
back. An idle window with nothing pending draws no frames.

## Quitting

Quitting closes the window at once.

1. What is the window's is written first, on the UI thread: the saved window, `view.json`, `ui.json`, the notes and the coverage.
2. What is left runs on threads the process waits for, **at most one second** (`crates/rundr-shell/src/goodbye.rs`): the last layout write to herdr-core, ending
   pending closes, and stopping the engine when "Keep automations running" is off.

If the core is slower than that, the last layout change can be lost. The next launch reads the core's layout and puts back the terminals it does not show, by
their labels.

## Paste guard

Every paste of the person goes through one function, `paste_text` in `crates/features/terminal-safety/src/guard.rs`: the paste key, the menu, a middle click,
dropped files, dictation.

| What is pasted | What happens |
|---|---|
| one line | sent as it is |
| one line and a line break | sent without the break |
| several lines, or control characters, into a program **without** bracketed paste | asks first |
| anything into a program with bracketed paste | sent whole |
| text holding `ESC[201~`, the end of a bracketed paste | asks first in both cases |

The dialog shows the text with control characters made visible, and opens on Cancel. Its "don't ask again" box applies only when you press Paste. The setting is
`terminal_paste_warning` (Settings › Terminal › Safety); with it off, pastes go whole.

**A pasted picture** (`crates/features/terminal-safety/src/pasted.rs`, `crates/rundr-term/src/pasted.rs`). When the clipboard holds a picture and no text, the
paste key and the menu's Paste write it to a file and paste the path: an agent reads a picture that way.

- The file is in the folder `pasted` in rundr's own folder. Both are readable by the person alone, and a link in the folder's place is refused.
- The same picture twice is one file. With each paste, pictures older than a day and those beyond the newest twenty are removed. Nothing else clears the folder.
- For a terminal on another machine the file is sent there, and its path there is pasted.
- Ctrl+V goes to a program on this computer as the key it is, because an agent may read the clipboard itself. For a terminal on another machine the window takes
  it when there is a picture.

## Links and paths in a terminal

Hold Ctrl (Cmd on macOS) over a link to see it underlined, and click to open it. Code: `crates/rundr-term/src/links.rs`, `crates/rundr-term/src/paths.rs`,
`crates/features/terminal-safety/src/guard.rs` and `app/src/terms.rs`.

**Addresses.** `links::open` itself holds these rules, so no caller can skip them.

| Target | What happens |
|---|---|
| `http`, `https` | opens at once; when the link's text differs from its target it asks first and shows both |
| `mailto` | asks |
| the editor schemes `vscode`, `vscode-insiders`, `cursor`, `zed` | **always** asks, and shows the whole address |
| any other scheme, no scheme, or a control character in the target | opens nothing; a toast names the scheme |
| `file:` | treated as a path (below); **never** handed to the system's opener, which on macOS would run a `.command` file |

**Paths.** A path an agent prints is a link when the file exists, looked up in the terminal's folder and then in the space's. Places such as `:42`, `:42:7`,
`:42-50` and `(42,7)` are understood, over wrapped lines too.

- The disk is read by a worker, never on hover, so the underline comes a moment later. Two threads do it, so a mount that does not answer holds up only one.
- A click opens the file beside the terminal, and the keyboard stays in the terminal: in **Review** at that line when the file is part of the change, else in
  **Files**. A folder opens in the tree. With Shift the file opens in your editor.
- **A path outside the space's folder asks first**, judged by where the file really is, and shows nothing before the answer. After Open the file is looked at
  again: a path that has become a link to another file is refused.
- Nothing is run, and nothing goes through the system's opener.
- A terminal on another computer has no path links: files are read on this computer only.

There is no command for "open the path under the cursor".

## Find and prompt jumps

Code: `crates/features/terminal-safety/src/find.rs`.

- **Find** (`terminal.find`, Ctrl+Shift+F) searches the screen and the scrollback, ignoring case unless the switch is on. Enter goes to the older match,
  Shift+Enter to the newer, Escape closes. It is not on Cmd+F, which would collide with a shell's own Ctrl+F.
- **Prompt jumps** (`terminal.prompt-prev`, `terminal.prompt-next`, Ctrl+Shift+Up and Down) use the marks a shell sends (OSC 133). Without marks a toast says
  so. rundr neither injects shell integration nor guesses prompts.

To look at all of terminal safety: the `term-*` scenes, `scripts/look.sh terminal`.

## Ports: what a terminal listens on

A pane's header has a quiet chip, `localhost:5173`, for the TCP ports its programs listen on; with several, the first and `+2`. Code:
`crates/rundr-shell/src/ports.rs` finds them, `crates/features/ports` shows them. To look: `scripts/look.sh ports`.

- A press opens the port in the browser; with several, a menu lists each with its program. A right press also offers Copy address. The tooltip and the agent's
  row in the sidebar list every port.
- The chip is for the pointer. The keyboard has the palette's "Open the port of this terminal…" (`terminal.open-port`).
- Loopback and "all interfaces" are shown as `localhost`. A port bound only to another interface shows that address.

**Only the terminal's own programs.** A port counts only when it is in the LISTEN state and held by a process of the terminal's own process tree. A database or
another terminal's server is never shown. A process whose id was reused between two reads shows nothing.

**Quiet.** A worker looks at most every 2 s, only at terminals of the space on screen, only while the window is shown. A port appears after **two looks in a
row** and goes at the first look that misses it, so a short-lived test server never flashes.

Limits:

- A terminal on another machine shows nothing; there is no remote probing. Windows finds nothing.
- Programs in another network or process namespace (a container, Flatpak) are not seen.
- The macOS code compiles and has never run on a Mac.

## The Spaces list

Code: `app/src/views/sidebar/spaces.rs` (the rows), `crates/rundr-shell/src/spaces.rs` (what is listed). To look: the `spaces-*` scenes.

- Branch, ahead and behind come from a read-only `git status`, never on the UI thread: when a terminal's folder or the repository's HEAD changes, and every 60 s
  while the window is in front, for what moves no file here, such as a push.
- A new space waits at most 1.5 s for these facts before it is listed, so a worktree appears under its repository and does not jump there.
- A fold, of a folder or of worktrees, never hides the space in front, and its row shows the most urgent state it hides.
- Two spaces of one name are told apart by their parent folder, else their branch, else their folder.
- **Add machine** runs `hc machine add`. When that needs an answer (a password, a new host key, an install), the same command runs in a terminal the
  person can type in.

## Space avatars

Code: `crates/rundr-settings/src/space_colors.rs`; what a person needs to know is in [the guide](guide.md#space-avatars). The rules and the six hues are
herdr-app's, the same in light and dark:

- A colour is kept by the space's id and never worked out from it. A space without one gets, once, the hue the fewest spaces use, in the order of the table
  below. So closing, adding or renaming a space changes no other colour.
- The home folder's space (`~`) is given none and shows the first hue.
- herdr-app's own file is read for the spaces it has coloured, and **never written**. rundr's is `space-colors.json`.

The letter is dark ink, not herdr-app's white, because white does not read on these hues. A test fails when a letter falls under 4.5:1. The contrast of each
hue:

| Hue | `#rrggbb` | black letter | white letter | chip on the dark sidebar | chip on the light sidebar |
|---|---|---|---|---|---|
| ansi6 teal | `#22a99a` | 7.21 | 2.91 | 6.88 | 2.79 |
| ansi3 orange | `#e3814f` | 7.52 | 2.79 | 7.17 | 2.68 |
| ansi4 blue | `#5b8def` | 6.50 | 3.23 | 6.20 | 3.09 |
| ansi5 purple | `#8b7cf6` | 6.31 | 3.33 | 6.02 | 3.19 |
| ansi2 green | `#3fae6a` | 7.47 | 2.81 | 7.13 | 2.69 |
| ansi1 pink | `#d9649a` | 6.24 | 3.37 | 5.95 | 3.22 |

On a light sidebar some chips are under 3:1. So the avatar is never the only thing that names a space; the row's text does.

## Agent activity rows

A row of the Agents list with something to show ends in a small arrow. Unfolded, it shows the agent's last activity line and a row for each sub-agent: its
state, its title, what it is doing and how long it has run. Code: `app/src/activity.rs` (pure: what is shown, the clock) and `app/src/views/activity.rs`. To
look: the `agents*` scenes.

- It uses only what the core's record of a terminal says (title, status, times, parent), so it is the same for every agent program. A sub-agent is a live
  terminal whose parent is the agent's.
- A run time counts while the sub-agent works or waits, and stops when it is done or failed. Without a start in the record there is no time.
- Folded is the default. The choice is kept for each agent in `ui.json` and forgotten when the agent ends.
- Times tick only while an unfolded row has a counting time, so an idle window stays idle.
- Pressing a sub-agent peeks at its terminal.

## Requests, found by rundr

A space's row has a second line for the request of its branch (`!565 in review`), with a sign for its state. What is watched, how often, which events are told
and how `gh` and `glab` are asked is in [requests.md](requests.md). This is what the window does with it.

Code: `crates/rundr-change/src/watcher.rs` (the watcher, pure over a clock), `crates/rundr-forge/src/lib.rs` (the calls), `app/src/requests.rs` (the
driver). To look: the `requests-*` scenes.

- **Reads only.** Every call to a forge is a read. Tests read every body that is sent and fail on anything but a query.
- **Tokens stay where they belong.** `glab` gets its own login variables for its default host only. For any other host they are blanked, so a token for one
  GitLab is never offered to another.
- **Addresses.** Pressing the sign, or the menu's "Open request in browser", opens the request (`request.open`). Only an `https://` address on the repository's
  own host is opened; anything else is refused, and said. Nothing in a forge's text is fetched.
- **Two sources.** rundr's own watcher wins. Where it has nothing for a space, the labels of a running `herdr-mr-watch` terminal (`mr-watch.space`,
  `mr-watch.summary`, `mr-watch.status`) are shown; those have no address and so nothing to press.
- **Events.** A failed check, a comment, a review, a conflict or a merge is one toast, and a notification where they are on. The latest event's words stand in
  for the state for ten minutes. A merged or closed request keeps its line that long, then it goes.
- **When it rests.** Nothing is asked once the window has been inactive for ten minutes, nor in a scene. **Watch requests** (Settings › Requests,
  `watch_requests`) turns the watcher off, and what was found goes.
- A press on the line opens the Overview. What the Changes view shows of a request is in [changes-view.md](changes-view.md#where-the-request-shows).

## The Repositories page

The open requests of every repository that a space of this computer is a checkout of, in one page (`repositories.open`, **Repositories** in the sidebar's
footer). Code: `crates/features/repositories/src/lib.rs`. To look: `scripts/look.sh repositories`.

**What it lists** (`crates/features/repositories/src/model.rs`). A request is listed once.

1. **Needs you**, over all repositories: reviews asked of you, the longest waiting first, then your own requests with failing checks, conflicts or changes
   requested. The sidebar's number counts these.
2. A card for each repository with what is left. Drafts, and what a program opened (Renovate, Dependabot, a project's token), are one row that unfolds.
3. In the card, what was merged in the last three days, also one row that unfolds. **New** marks what landed since you last left the page.
4. The repositories with nothing to list have no card. One quiet line at the end names them ("Nothing open in rundr"), and one names those on neither GitHub
   nor GitLab. A repository that was not read yet, or could not be, keeps its card and says so.

**Review** makes a worktree of the request's branch where New worktree would, opens it as a space and shows it in Review. When a space has the branch already,
the button is **Open**. One checkout is made at a time.

**What a checkout never does** (`crates/features/repositories/src/checkout.rs`, tested against real git):

- touch a checkout that is already on the branch;
- move or drop your commits: a local branch that is behind is only fast-forwarded, and one with commits of its own stays as it is, which a toast says;
- take a folder that is in use;
- delete, reset, force or push anything.

A request from a fork becomes a branch `pr-12` or `mr-12`, because its own name may be one of yours. The space then shows the changes, but not the request's own
line, which is found by the branch's name.

**When the forges are read** (`crates/features/repositories/src/poll.rs`): on opening and every 3 minutes while the page is in front. Otherwise every 15
minutes, for the count, and only with Watch requests on and someone at the window. It is one read-only list call for each repository, and one more for what was
merged while the page is in front. A read that fails keeps what the last one found and says why.

**Summarise merged** (`crates/features/repositories/src/summary.rs`). A small model writes a sentence or two about what was merged.

- It runs **only by a press**, never by a timer or by opening the page. A press while it works stops it.
- It uses the provider that Walkthrough model chooses, with the walkthrough's guards: no tools and no API key.
- It is sent the repositories' names, the titles and the authors, nothing else.
- The tooltip names the model. Summaries are kept in `repositories.json` in rundr's own folder.

## The Automations page

A page of the main window, like Settings. What an automation is, what is sent and when, and the trust rules are in [automations.md](automations.md). This is how
the page behaves. Code: `crates/features/automations-ui/src/lib.rs`; what the page is doing is one machine, `crates/features/automations-ui/src/mode.rs`. To
look: `scripts/look.sh automations`.

**The list** is grouped by what each automation is doing: Needs you (waits for review, or paused itself), Active, Paused, Completed and Examples. Examples are
the shipped ones the person never turned on; they are not counted.

- A row says what it does, when it starts and when it last fired, and has a switch. Turning on one that sends asks first. One that waits for review has no
  switch: it is read first.
- One that paused itself says why.
- A space's own view has the global automations and that space's. There, a global one's switch is for that space only, and it can be customised or reset.

**The inspector** shows one automation: its status, one sentence of what it does, the message and where it goes, what happened (with the exact text sent) and
the details. One that failed offers **Fix with agent**, which names the automation and never quotes its output.

**New automation** asks an agent of the space to make one from your words. **Set up by hand** opens the editor. What an agent makes arrives **paused**, under
Needs you.

**Trying sends nothing.** **Try it** and the editor's **Test** run an automation over an example event and show what would go where. They send, hold, count and
save nothing. **Run now** is a real run, and says so.

**The editor** checks as you type; an invalid automation cannot be saved. A message is delivered by **Hold for me** or **Send**. **Send is never chosen for
you**: the form asks for the press.

**A message held for you** was not sent. It has Send, Edit and Discard (which asks) on the page, in the agent's pane header and in the palette. The space's and
the agent's rows in the sidebar are marked, and a space that is not in front gets a toast. Edit changes only the instruction. The event's data is shown apart,
read-only and labelled untrusted, and goes back unchanged.

**A message that waits** says why, and offers one button: **Deliver now** only where trying again could work, **Show terminal** where a question or a blocked
agent is in the way. Its menu has Skip this event and "Why isn't it sending?".

**Automations** and **Activity** are the page's two tabs, in its header. Activity lists what the automations did in the open spaces, newest first; the button
beside the search says whose. An automation's own page has what happened first, then its message and how it is set up.

**The line under a space** (`crates/features/automations-ui/src/trace.rs`): a run that did something or failed is the second line of its space's row until it
was **listed** on Activity. Opening the page is not enough, because a run the window did not have yet must not count as seen. In a space with a request, only a
run that failed, or whose agent works, takes the request's line.

**Escape** clears the search, then leaves the editor (a changed form asks), then the page.

## The Files pane

The space's folder as a tree and its files in tabs. Code: `crates/features/files/src/lib.rs`; what may be opened is `crates/features/files/src/safe.rs`. To look:
`scripts/look.sh files`.

- **It never writes.** A test, `the_pane_reaches_no_write_api`, reads the pane's sources for any call that could.
- **Paths are held inside the folder**, judged by where the file really is. A link that leads outside is a row, never entered, and opens only after a question.
- `/proc`, `/sys`, `/dev`, sockets, devices and named pipes are never opened. The read does not block, and what was opened is checked again to be a plain file.
- **Nothing is fetched.** A picture in Markdown is a link to its file. A web or mail link asks first, and any other scheme is refused.
- **Keeping up.** With the pane in front and the window active, the open folders, git's letters and the open files are looked at every 2 s. A file that changed is
  read again at once only when its reader is within 72 pt of the top; else a row offers Reload. A deleted file keeps its text.
- The letters are `git status` of the working tree; what is committed in the range is the Changes view's.

## Open in

Opens a space's folder, a terminal's folder, a tab's, or a file of the Changes view at a line, in an editor or in the file manager. Code:
`crates/features/open-in/src/lib.rs` (which apps, what runs), `crates/features/open-in/src/menu.rs` (the menu rows) and `app/src/hosts/open_in.rs`. To look: the
`openin-*` scenes.

- **Which editors.** Installed ones are found once, on a thread at start, never in a frame. Terminals are not listed, because a terminal cannot open a file.
- **What runs.** A program and its arguments, **never a shell**. A path is one argument whatever is in it, and one that starts with `-` cannot be read as an
  option. `plan` decides this and is pure.
- **One place starts anything**: `launch`. A test puts its own launcher there. A scene writes to the file `RUNDR_TEST_OPEN_IN_LOG` names; without one it starts
  nothing.
- **Which line.** A file header is the first changed line, a hunk its first change, a line its own number. The file is always the working tree's. In a commit's
  view, and while there are uncommitted changes, the line is left out and the title says "working tree copy".
- **Off, with the reason on the row:** a space on another machine, a file the change deleted, a file or folder that is gone. With no editor found, the row
  points to Settings.
- **A failure to start** is a toast with "Copy details".
- **Command** `app.open_in` ("Open in editor", "Show in file manager"): the Changes cursor's file and line when that view is in front, else the focused
  terminal's folder, else the space's.

**Your own command** (Settings › Terminal › Open in, `open_in_custom`): words split at blanks, quotes group, `{path}` and `{line}` are put in afterwards. A
command without `{path}`, without a program or with an open quote is refused on the row.

## New worktree

Makes a git worktree for a new or an existing branch, and by default opens it as a space. What a person can choose is in
[the guide](guide.md#new-worktree). Code: `crates/rundr-shell/src/worktree.rs` (what git says, what would run),
`crates/features/worktree/src/lib.rs` (the dialog) and `app/src/hosts/worktree.rs`. To look: `scripts/look.sh worktree`.

- It is offered for spaces on this computer in a git repository. On another machine the menu row is there but off, with the reason.
- The button stays off until the form is valid, and the dialog says which rule is broken. A bad branch name offers a corrected one in one press.
- It runs one `git worktree add`, off the UI thread. It never deletes, forces or resets, and never changes your own checkout.
- While git runs, Escape, Cancel and a press outside do nothing: git is quick and must not be killed halfway.
- When git fails, the dialog shows its words and names a folder or branch that was left behind.
- Not a repository, a bare one, or one with no commits: the dialog closes and a toast says why.

`RUNDR_WORKTREE_OUTCOME` (`ok`, `fail`, `left`, `forever`) picks what git does in a scene.

## Keys help and shortcut editor

Code: `crates/rundr-settings/src/keyedit.rs`, `crates/rundr-settings/src/recorder.rs`, `crates/rundr-settings/src/keysave.rs` (the rules) and
`crates/features/settings/src/shortcuts.rs` (the page). The keymap is `app/assets/keys.json`, with `app/assets/keys.macos.json` for a Mac.

- Both name a key by what it does ("Go to tab 3"), never by a command id or a raw control character.
- The recorder takes the next key. Escape cancels, Backspace takes a key off. A key that starts a sequence of the Changes view goes on recording, so `space f`
  is recorded key by key.
- **A clash is never taken silently**: the row names the command that has the key and asks.
- A key that would mean two things in the Changes view is refused ([Keys: one grammar](changes-view.md#keys-one-grammar)).
- Some commands can never be bound: `change.generate`, and any command whose first argument answers a confirmation.
- What is shown is what loads: the editor and the loader read `keys.json` with one parser. An action named `none` takes a key away.
- "Reset all" asks, then keeps the old file as `keys.old-<time>.json`. A file that does not parse is reported and **never written over**.

### Set a command's shortcut from the palette

On a lit command row, Ctrl+Enter (Cmd+Enter on a Mac) records a new key for it. The rules and the saving are the shortcut editor's own. Code:
`app/src/views/palette.rs` and `crates/features/settings/src/rebind.rs`.

- The new key replaces the command's first key. Ctrl+Shift+Enter takes the first key off.
- Escape stops, and `keys.json` is not touched.
- A key another command has is not saved until you choose Replace.
- Spaces, tabs, agents and Settings rows have no shortcut to set.

## Notifications and toasts

Code: `app/src/alerts.rs`, `crates/rundr-settings/src/alerts.rs`, `crates/features/settings/src/notifications.rs` and `crates/rundr-service/src/notify.rs`. What
a person can set is in [the guide](guide.md#notifications).

- Each kind has its own switches, on unless `settings.json` says otherwise. The two master switches are checked first. Only the two kinds an agent makes ("needs
  you", "finished") have a sound.
- Sounds and notifications go out through one place. A test records them there; a scene writes them to the file `RUNDR_NOTIFY_LOG` names.
- **Test** ignores a row's own switches, because it is how you hear what they would do. It still obeys `RUNDR_NO_NOTIFY` and `RUNDR_NO_SOUND`.
- A press on a notification goes where it was about, by the command a toast's button would run. When that terminal or space is gone, the window stays as it is.
  On a Mac this needs the app bundle that `scripts/install-app.sh` makes.
- **Taking back.** An agent's notification is removed when the person looks at its terminal, or when it stops being true. An ask in the Agent panel has its own,
  which goes when the panel is looked at or the ask ends. A "finished" one is left to the desktop.
- One that waits for the person is time-sensitive. While the window is not in front it also asks the window manager for attention, once, and only when that
  kind's notification is on.
- A space's notifications share a group, but not on Linux, where the desktop would replace one with the next.

**Toasts** (`app/src/toasts.rs`) hold their timers while the window is hidden or the pointer is over them. A failure stays longer and has "Copy details".

## Updates

Code: `crates/features/updates/src/engine.rs`. How a release is made and signed, and how to try an update, is in `docs/development.md`, "Making a release".

- Nothing is replaced before the person presses "Restart and update". An update without rundr's signature is refused, and a version that does not come up is taken
  back.
- Started as a systemd user service, the new window runs in a scope of its own. Otherwise systemd would end it together with the old one.
- The Linux installer moves a launcher entry that `scripts/install-app.sh` made to the new copy, and leaves one the person changed.

### herdr-core when the window starts

rundr carries no herdr-core. When the start finds none, or one older than `crates/rundr-core/distribution/core-version`, the card has a button that puts it right (`crates/rundr-core/src/setup.rs`; the
card: `crates/features/updates/src/start_card.rs`; the state: `Repairing` in `crates/rundr-shell/src/boot.rs`):

- **Install** fetches herdr's own installer and runs it when it is there in full. The card shows the command, says where the download comes from and where it goes. There is no button on Windows, or when
  `HERDR_CORE_DIRS` names the folders to look in.
- **Update** is `hc update`: it swaps the program and restarts the core with the terminals kept. A core that a package manager installed is not touched: the card says how to update it there.
- Only a press starts either, a worker runs it, a second press does nothing, and after 10 minutes it is ended with all it started. When it is done the window connects. When it fails the card says why, with the command to run by hand.

## rundr's skills for agents

Settings › Terminal › Agents (`agent_skills`); the row is `app/src/toolbox/skills.rs`. The rules are in [skills.md](skills.md). To look: the scene
`settings-agents`.

| Choice | What it does |
|---|---|
| Off | agents are told nothing |
| Agents rundr starts (the default) | an agent started from rundr gets a short note that `rundr skill` exists; nothing is written outside rundr |
| Install for my agents | also writes the skills into the folders the agents on this machine read; rundr touches only files it wrote |

The row says what is true now, from the last look: which agents are told, where each folder stands, what is still on disk when the setting is Off, and which
agent rundr cannot teach. A failure is said on the row, not in a dialog.

## Colour themes

`crates/rundr-ui/src/theme.rs` is the one source of colour. The setting `color_theme` picks one of OpenCode's 47 themes, each with a light and a dark half; an
unknown id is the default. Tokens and rules are in `docs/design-system.md`.

- The picker (Settings › Appearance, or the palette's "Theme…") previews the lit theme on the whole window. Enter saves it, Escape puts the saved one back.
- The terminal's ground, text, cursor and selection follow the theme. Its 16 ANSI colours are rundr's own and do not, because no theme carries them.
- **Icons** are OpenCode's wherever it has one. `crates/rundr-ui/src/icons.rs` holds the few it lacks, and a test fails on one that OpenCode draws. File badges
  are coloured in lists and headers (`coloured_file_icons` turns that off) and grey in trees.

A scene takes `--theme <id>`, `<id>:light` or `<id>:dark`.

## Terminal colours

Settings › Terminal › Colours: the terminals follow the app's theme (the default) or a colour scheme imported from Ghostty or iTerm2. The window around them
never changes. Code: `crates/rundr-settings/src/scheme/` and `crates/features/settings/src/colours.rs`.

- **Import copies.** The scheme is written to the folder `terminal-colors` in rundr's own folder, so it keeps working when the source moves. Importing the same
  name again replaces it. "Use my Ghostty config" takes the theme your config names, light and dark apart when it names both.
- **All or nothing.** A file that is not whole is refused, with the line or key at fault.
- **Never unreadable by accident.** A scheme that is gone or does not read falls back to the app's theme with a notice; the setting keeps its name. A scheme is
  not "fixed": when its text is under 3:1 on its background, the row says so.
- Display P3 colours are converted to sRGB. Calibrated and unnamed colour spaces are read as sRGB, which is an approximation.
- The scheme's text colours for the cursor and the selection are kept but not applied: the terminal draws neither.
- Reading, listing and importing happen on a worker, and an answer for an older pick is dropped. On a launch the first frame has the app's colours until the
  scheme is read.

The commands are `terminal.colors`, `terminal.colors-import` and `terminal.colors-ghostty`. `RUNDR_TERMINAL_COLORS=<name>` draws a scene in a scheme.

## Code colours, code font and text rendering

In Settings › Appearance, except the last.

- **Code colours** (`code_colors`): Pierre's by default, or the theme's own. It holds everywhere code is drawn: diffs, excerpts, the Files viewer, code blocks.
  Cards, bars and trees around the code keep the theme's. Scenes: `RUNDR_CODE_COLORS=theme`.
- **Code font** (`code_font`, by name): OpenMono by default, IBM Plex Mono, the system's monospace or an installed family. It is for all monospace text of the
  window, **not** the terminal, which has its own font setting. OpenMono has two weights in rundr: Regular below 600, Bold from 600. Scenes: `RUNDR_CODE_FONT`,
  and `RUNDR_FONT` for the terminal's.
- **Text rendering** (`text_renderer`, `crates/rundr-settings/src/rendering.rs`): how the window's own text is drawn, switched live. A choice this machine
  cannot draw is off with its reason; one that falls back says why. The default draws **without** font smoothing on a Mac, as OpenCode does, because the
  smoothed text is heavier.
- **A terminal's rows** (`terminal_line_height`) are 1.15, 1.05 or 1.0 times the font's ascent and descent. Changing it, the padding or the font fits each
  terminal again once, and its program is told the new size once.
- **Text smoothing of the terminal** (`terminal_smoothing`, Settings › Terminal): Auto follows the window's text rendering; On and Off decide for the terminal alone.

The sources and licences of colours, fonts and icons are in `THIRD_PARTY_NOTICES.md`.

## Crisp at scale 1

A display without high density draws the window at scale 1, where a stroke that is not on whole pixels is a soft grey line. Look at a change with `--scale 1` as
well as `--scale 2`.

- **Icons**: draw strokes on half units, diagonals at 45 degrees through pixel centres, circles with whole extremes.
- **Surfaces the window centres** have whole-point margins (`widgets::centred` in `crates/rundr-ui/src/widgets.rs`). A percentage of the window starts on a
  fraction of a point, and everything inside is soft.
- **Terminal text** is thickened like the window's own text (`crates/rundr-term/src/smooth.rs`). Box drawing, blocks and emoji are not. Hinting was measured and
  left out; the module says why.

Text and blending differ between macOS and other systems.

**The traffic lights** are macOS's alone. This lays a headless run out as macOS does, and lists any element too close to them:

```sh
RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene sidebar --chrome --snap out.png --scale 2
```

It cannot show the system's own drag, the lights' hover or full screen.

## Tools: rewind, tips, search in files, dictation and the stories

Each tool is a crate; `app/src/toolbox/` holds their state. What they do for a person is in
[the guide](guide.md#tools).

### Rewind

`crates/features/rewind/src/lib.rs`, command `app.rewind`, setting `dev_rewind` (Settings › Developer), **off by default**. It freezes the window over its last
minute of frames and shows what moved. It is for finding why a layout jumped.

- Off, it costs nothing: nothing is recorded or allocated.
- Open, it takes every key. Escape or the same shortcut closes it.
- **Save** writes a folder under `$RUNDR_HOME/rewind/`. **Send** writes it and sends its path to the front space's agent, or copies the path where there is
  none. The newest 20 folders are kept.
- A folder holds geometry, opacity, your note and element names, which can name a file, a space or a terminal. It holds **no pixels and no terminal text**.

### Tips

`crates/features/tips/src/lib.rs`. The pacing is a machine that knows no clock and no window.

- At most one card a day, the first after an hour of use. Time with the window hidden or out of focus is not use.
- A card comes only while the window is shown, untouched for a few seconds, and with no dialog, menu or panel open. One that a dialog opens over goes away and
  comes back.
- Each tip is shown once. "Don't show tips" turns the setting off. What was shown is in `tips.json`.

### Search in files

`crates/features/find-files/src/lib.rs`, command `files.search`. The engine, `rundr_git::find`, is the one the Changes view's repository search uses.

- It uses `rg` when that is installed, called with an argument list and no shell, else a built-in matcher. Both respect `.gitignore`.
- It runs on a thread. Closing the dialog or typing again cancels it and kills the child.
- It stops at 2,000 matches or 20 s, and says so. A query under two characters searches nothing.
- Results arrive while it runs and are ranked at the end. Enter opens the file at the line in Files.
- It is off for a space on another machine, with the reason.

### Dictation

`crates/features/dictation/src/lib.rs`, command `app.dictate`, **off by default** (Settings › Terminal). Speech to text through Hex's local API. **rundr never
downloads, installs or starts Hex.** The machine (`crates/features/dictation/src/machine.rs`) is idle, listening, transcribing, inserting or failed.

- **The microphone is on exactly while it is listening**, and the pane's header says "Recording…" then and at no other time.
- Hold the key to talk, and its release ends it. A press shorter than 0.3 s listens until the next press. Escape throws the recording away.
- These also end it: the window losing focus, the keyboard leaving the pane it began in, dictation being turned off, quitting, a failure in Hex, and the longest
  recording (`dictation_max_secs`, 2 minutes by default).
- The words go to the text field that has the keyboard, else into the terminal through the paste guard, so several lines ask first.

Known gaps: a recording begun in the Changes or Files panel has no pane header to show it. The client was written against Hex's client source and a stand-in
server; it has not been run against the real Hex.

### Stories

`rundr --story NAME` draws one component alone, with the real tokens; `rundr --list-stories` names them. Every flag of a scene works. Code: `app/src/stories/`.
The order is the file `app/src/stories/ORDER`, held by `scripts/check-stories.sh`. No pixels are compared: a story is for looking.

## Scenes

A scene is a fixed state drawn without a core, git, a forge or a model. How to add one is in `AGENTS.md`, "Add a scene and look at it"; `docs/development.md`,
"Checking a change", has the commands.

```sh
export RUNDR_HOME=$(mktemp -d) RUNDR_NO_SOUND=1 RUNDR_NO_NOTIFY=1   # nothing is read or written in your own home
target/debug/rundr --list-scenes
target/debug/rundr --scene split --theme dark --size 1280x800 --at 2 --script ev.json --snap out.png --tree out.json
```

- A scene's settings are the defaults, and it never writes `settings.json` or `ui.json`. The Changes view's sessions go to `$RUNDR_HOME/explain`; a second run
  over the same home continues where the first stopped.
- The clock is virtual, so waits in a script are exact. A headless run ends without the quit hook: to see what was written, leave the 150 ms save delay before
  `--at`.
- `RUNDR_EXPLAIN_DWELL_LINE_MS`, `RUNDR_EXPLAIN_DWELL_STEP_MS`, `RUNDR_EXPLAIN_WPM` and the `RUNDR_TEST_*` names work only in scenes and tests. A normal launch
  ignores them.
- `RUNDR_CHANGE_REPO` names a real worktree for `change-git`, the one scene that needs git. `RUNDR_WALK_FILE` names a `walkthrough.json` for `change-walk-file`.
- To look at a motion, take pictures at times inside it (`--at 0.6`), in both themes. What moves is listed in `docs/design-system.md`, "Motion policy". The one
  test of it: an idle window draws no frames.
- No test reads outside the repository. A test's input is a file in a `fixtures` folder beside the code that reads it.
