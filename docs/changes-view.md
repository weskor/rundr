# How the Changes view behaves

What the Changes view does now, and the rules and reasons a change must not break. It is for the person who changes the code.

The Changes view is a panel beside the terminals where a person reads what an agent changed, takes notes and asks the agent about it. It has three modes:
**Review** (the diff), **Walkthrough** (a lesson over the change that a model wrote) and **Overview** (what the change is and where its request stands). The
rest of the window is in [window-features.md](window-features.md); what a person can do, part by part, is in [the guide](guide.md#the-changes-view).

## Contents

| Part | Sections |
|---|---|
| The whole view | [Where the code is](#where-the-code-is) · [What it compares](#what-it-compares) · [The bar, the menu and the notices](#the-bar-the-menu-and-the-notices) · [Where the request shows](#where-the-request-shows) · [Keys: one grammar](#keys-one-grammar) · [Buttons, menus and the keyboard](#buttons-menus-and-the-keyboard) · [Caveat marks](#caveat-marks) |
| Review | [Reading the diff](#reading-the-diff) · [Diff options](#diff-options) · [Split layout](#split-layout) · [The file tree](#the-file-tree) · [One commit at a time](#one-commit-at-a-time) · [Uncommitted changes](#uncommitted-changes) · [Since the agent last stopped](#since-the-agent-last-stopped) · [Kinds of file](#kinds-of-file) |
| Progress and saving | [What progress means](#what-progress-means-seen-viewed-done) · [Newer commits](#newer-commits) · [Saving](#saving) |
| Overview | [The Overview](#the-overview) · [The request's discussion](#the-requests-discussion) · [Diagrams in prose](#diagrams-in-prose) |
| Walkthrough | [The Walkthrough player](#the-walkthrough-player) · [Read](#read) · [Play](#play) · [The diagram](#the-diagram) · [What a step holds](#what-a-step-holds) · [Look closely, and the rest](#look-closely-and-the-rest) · [A walkthrough that outlives its range](#a-walkthrough-that-outlives-its-range) |
| Making a walkthrough | [Making a walkthrough](#making-a-walkthrough) · [What the model CLI may do and see](#what-the-model-cli-may-do-and-see) · [Walkthrough instructions](#walkthrough-instructions) |
| Talking to the agent | [Sending to the agent](#sending-to-the-agent) · [Ask the agent about a selection](#ask-the-agent-about-a-selection) · [Send the notes](#send-the-notes) · [What came of a note](#what-came-of-a-note-the-send-record) · [Send when it's idle](#send-when-its-idle-the-persons-queue) |

## Where the code is

| Part | Code |
|---|---|
| the model: rows, sources, coverage, notes, the player's clock | `crates/rundr-change/src/lib.rs` |
| Review | `crates/features/review/src/lib.rs` |
| Walkthrough | `crates/features/walkthrough/src/lib.rs` |
| Overview | `crates/features/overview/src/lib.rs` |
| the bar, the `⋯` menu, the notices | `app/src/change/header.rs`, `app/src/change/menu.rs`, `app/src/change/notices.rs` |
| the work without a window: git, the store, the generator, the forge readers | `crates/rundr-explain/src/lib.rs` |
| what the features ask the window for | `app/src/hosts/review.rs`, `app/src/hosts/walkthrough.rs`, `app/src/hosts/overview.rs` |

The diff is the kit's own diff view; the whole-file views and the chrome are OpenCode's crates in `vendor/opencode/`. Sizes shared by the view's parts have
names in `crates/rundr-change/src/layout.rs`: use a name, not a number.

**To look at it:** `scripts/look.sh changes`, `scripts/look.sh walkthrough`, `scripts/look.sh overview` and `scripts/look.sh diagrams`. The scenes are named
`change-*`, `since-*`, `tell-notes*`, `send-refused-*` and `queue-*`; `target/debug/rundr --list-scenes` lists them.

## What it compares

The change is `merge-base(target, HEAD)..HEAD` of the space's folder: committed work only. `rundr_git::change::for_space` finds the target, the branch the
work will merge into, in this order:

1. The branch's upstream, when that is **another** branch (`--track origin/develop`): the person said where it merges.
2. The repository's default branch: the remote's `HEAD`, its `main` or `master`, then the local `main` or `master`. The upstream's remote goes before `origin`.
3. On the default branch itself: its upstream, so the unpushed commits. With no upstream the change is empty, which is not an error.

A pushed branch is **never compared with its own remote copy**: that equals `HEAD`, and the change would be empty. A detached `HEAD` uses the default branch.
When nothing is found, the error names the refs that were looked for. The sidebar's ahead number is the tracking branch's and is another number.

- **A session is named by the range**, `<base12>..<head12>`, in the folder `$RUNDR_HOME/explain/sessions`, by repository. Coverage, notes and the walkthrough
  live there. Another base is another session, and nothing is migrated.
- Reading never writes to the repository.
- Folders on this computer only. A space on another machine says so.

**Ways in:** the palette's "Open changes" (`change.open`, Ctrl+Shift+D, Cmd+Shift+R on a Mac), the space's menu, the Changes button that its row shows under the
pointer, and the titlebar. The mode and the cursor are kept for each space in `ui.json`. The panel itself is in [The side
region](window-features.md#the-side-region).

## The bar, the menu and the notices

The side panel's strip has the three modes as tabs and, at its end, the `⋯` menu: in one place, whichever mode is shown. Under it is **one 36 pt bar** with only
what acts on the view: the mode's own controls, the notices and a spinner while something is read or written. The Overview has no controls, so it has no bar
unless there is a notice; its spinner is beside `⋯`.

| Mode | Controls |
|---|---|
| Review | tree toggle, source picker, `+N −M`, previous and next file with `3/7 · 2 viewed`, caveats, hidden tests, threads waiting, notes, the way back to a step, the layout pair, the viewed toggle |
| Walkthrough | the steps button, previous and next step, the speaker, caveats, "Open in Review", Read \| Play |

**Giving way** (`crates/rundr-change/src/bar.rs`, pure and table-tested). Where the panel is narrow, controls lose their words and then go, in one stated order.

- Nothing is ever cut mid-word, and nothing overlaps.
- What has gone is an item of the `⋯` menu or has its key, so nothing is out of reach.
- The tree toggle, the steps button and the source never go, and `⋯` is in the strip at any width. A caveat mark stays at any width.
- The bar is measured on the panel, never on the window.

**The `⋯` menu** runs the same commands as the keys and the palette: Compare against…, Regenerate walkthrough…, Walkthrough instructions…, Walkthrough model…,
Refresh request, what the bar had no room for, Diff options, Automations and Keyboard shortcuts. No entry starts a generation or a send by itself.

**Notices** are chips in the bar. A press opens one popover that lists every notice with its sentence and its button. `space r` opens it from the keyboard, and
does nothing when there are no notices.

| Notice | When | Its button |
|---|---|---|
| Newer commits | the branch has moved since the view loaded | Refresh |
| Walkthrough out of date, or Instructions changed | the walkthrough was made for another range or with other instructions | Regenerate walkthrough (asks first) |
| Changed on disk | the disk is ahead of what is shown, and something is open that a refresh would disturb | Refresh |
| merges into develop | the request's target is not the branch the view compares with; neutral, Review only | none |

Without room for all, the chips become one "2 notices" chip, then a mark alone. In Walkthrough the "out of date" notice is a row at the top of the step list
instead. The popover (`crates/rundr-change/src/notices/popover.rs`) closes itself when what it was opened for is gone. **No key starts a refresh, a generation
or a send.**

## Where the request shows

When the space has a request, the Overview has its number after the title, a link that opens it. In Review and the Walkthrough only a failure shows, in the
bar: a quiet "1 failing" chip that goes to the checks. Code: `app/src/change/request.rs`. The number is a plain label when its address may not be opened (see
[Requests, found by rundr](window-features.md#requests-found-by-rundr)).

The request's target does not change what the view compares ([What it compares](#what-it-compares)). When the two differ, the "merges into" notice says so.

## Keys: one grammar

**A key bound in two places means the same in both.** `crates/rundr-settings/src/grammar.rs` holds the table the keys help is built from, and a test fails when
one key gets two meanings. The exceptions are `h`, `l`, `left` and `right`: a step back and forward in the Walkthrough, close and open in a tree or list.

`space` is the leader in every mode. It never plays or pauses. Tab is never bound. **No key starts a generation**, and `keys.json` cannot bind one.

Places: **R** Review, **Rd** Read, **P** Play (the Walkthrough's two layouts), **O** Overview.

| Key | Where | Meaning |
|---|---|---|
| `j` `k`, `ctrl-d` `ctrl-u` | R Rd P O | Move (cursor, page, code); half a page |
| `G`, `g g` | R Rd O | Bottom, top |
| `Enter` | R Rd P O | Open what has the cursor (a hunk, a file, a row; from a step: Open in Review) |
| `1` `2` `3` | R Rd P O | Review, Walkthrough, Overview |
| `q`, `Escape` | R Rd P O | Step back. `q` closes the tab last; Escape never closes it |
| `?` | R Rd P O | All the keys |
| `/`, `n`, `N` | R | Search, next match, previous match |
| `M` | R | Mark the file as viewed, or take the mark off |
| `c` | R Rd | Note on the line or selection |
| `C`, `e`, `V`, `ctrl-p`, `w` | R | Note on the hunk, edit the note, select lines, go to a file, back to the step |
| `a` | R Rd | Ask the agent (the only ask key) |
| `p` | Rd P | Play or pause (Read: speak the step) |
| `h` `left`, `l` `right` | Rd P | Previous step, next step |
| `up` `down` | Rd P | Move |
| `r`, `<` `>` | Rd P | Replay the step; slower, faster |
| `shift-h` `shift-j` `shift-k` `shift-l`, `0` | P | Pan the diagram, recentre |
| `=` `-` `\` | P | Code pane taller, shorter, automatic |
| `o` | O | Open the request in the browser |
| `] c` `[ c` | R Rd O | Next, previous hunk (a block of a page, a section of the Overview) |
| `] d` `[ d` | R O | Next, previous thread |
| `]` `[`, `] l` `[ l`, `] g` `[ g` | R | Next, previous file; look-closely step; source |
| `z o` `z a` `z k` `z j`, `z R` `z M`, `z h` `z l` | R | Open a fold, collapse a file, open twenty lines up or down; open or close all folds; scroll sideways |
| `d d` | R Rd | Delete the note under the cursor |
| `space s` | R Rd P | The steps |
| `space c` | R Rd P O | Source picker |
| `space r` | R Rd P O | The notices |
| `space n` `f` `g` `e` | R | Notes, files, repository search, summary |
| `space t` `o` | R | Tree, keys to the tree |
| `space w` `h` `l` `v` `d` | R | Whitespace, tests, wrap, split view, discussion |
| `space u` | Rd P | Mute or speak the narration |
| `space m` | Rd | Map open or closed |
| `space p` | Rd P | Read or Play |

**The Files pane is a place of its own** (`Place::Files`) and keeps the same meanings for the keys it takes: moving, `/` `n` `N`, `V`, `a`, `space f`, `space t`
`o` `l`, `z R` `z M`, `q`, Escape and `?`. In it `]` and `[` are the next and previous tab. It does not take the modes, marks, notes, hunks, threads or sources.

In the Overview and the Walkthrough, only the keys that start a sequence there wait for a second key, so a stray press swallows nothing.

## Buttons, menus and the keyboard

The view has its keys while nothing in it is focused. A focused button would take Space, which starts every `space …` sequence, and press itself again. So:

- The bar's controls and the step list's rows can be reached with Tab, and Enter and Space press them there. A **press with the pointer never gives them the
  keyboard**.
- The buttons inside a page (Generate, Try again, Choose agent…, play, the chips, the pager) are not Tab stops. They keep their role, label and press action for
  a screen reader, and each has a key or a palette command.
- However a menu, a popover or a dialog closes, the keys are the view's again at once. A press on a scrim closes and does nothing else.
- The buttons of a dialog and of the note composer are ordinary Tab stops.

Dialogs, their sizes and their scrolling are in `docs/design-system.md`. Two rules matter here: a confirmation opens on Cancel, and only a press on the filled
button does the thing. Enter does nothing there.

## Caveat marks

**A figure that is partial, or something left out, never stands without a mark.** The mark is a small warning glyph whose tooltip says exactly what is missing.
`crates/rundr-ui/src/caveat.rs` draws every one and `crates/rundr-change/src/caveat.rs` has the words. Warning colours are for these marks, the notice chips and
"Updated" only.

| Where | What it says |
|---|---|
| Review's figure | whitespace-only lines that are not counted while hidden; test files that are hidden but still counted; that progress in uncommitted changes does not carry into commits; lines that were read in the previous range |
| the Walkthrough's bar | hunks the model did not see, left out or cut for size |
| a group of the rest | files the generator added because no step placed them |
| the repository search, the whole-file view | stopped at its cap; only the first 2 MB |
| the Overview | the checks or the threads stopped at the forge's page limit; why a thread is outdated |

GitHub's `gh` does not say when a list of checks was cut, so 100 or more is taken as cut. That "lines were carried over" is kept in memory only: a restart
forgets it.

## Reading the diff

- **A row stays its own colour.** Under the cursor, a selection or a note, a line keeps the tint of added, removed or plain, only lighter or darker. An accent
  over green or red would read as a third diff state.
- **There is no row for a hunk's header.** Git's signature is the faint text of the separator above the hunk, or a label row where there is no separator.
- **A separator** stands for unchanged lines. Its button opens twenty lines at a time, and all with Shift.
- **Colour marks what a line is, not whether you saw it.** A line that was seen has a dimmer bar at its number, and nothing more.
- Lock files, deleted files and binary files start collapsed.
- **A jump never lands on a row that is not there.** "Open in Review", a note, a thread and the summary all go to the row that stands for the line. A hidden or
  collapsed hunk is opened first when the jump is to a line in it. A jump to a whole hunk opens nothing.
- The search looks at the rows that are drawn. It does not look inside a separator, a collapsed file or a collapsed hunk.

While the change loads, the view says so and offers nothing to press. A change that failed to load gives the reason and "Try again". An empty one says what it
was compared with and offers another comparison.

## Diff options

A submenu of the `⋯` menu, in Review. Code: `crates/features/review/src/options.rs`.

| Option | Key | Setting |
|---|---|---|
| Hide whitespace changes | `space w` | `change_hide_whitespace` |
| Hide test files | `space h` | `change_hide_tests` |
| Wrap lines (on by default) | `space l` | `change_wrap_lines` |
| Show discussion, for a space with a request (on by default) | `space d` | `change_discussion` |
| Unified or Split | `space v` | `change_layout` |

They are settings of the window, so every Changes view takes them. A press, a key, the palette and a hand edit of `settings.json` go one way.

**They change what is drawn, never what is stored.** The diff, its hunk ids, the notes and the coverage file are the same with an option on or off.

**Hiding whitespace changes** (`rundr_git::whitespace`):

- A removed and an added line that differ in whitespace only are one row, without a tint.
- A hunk of nothing else is one row, "whitespace only · N lines", that opens. It is never collapsed while a note, a thread, the composer or the selection is in
  it.
- The lines left out are in no total and are never marked seen, and the figure carries a caveat mark. The file's own `+N −M` stays the real figure.

**Hiding test files** takes them out of the diff and the tree, never out of the totals. A chip, "2 test files hidden", brings them back. A jump to a hidden file
lists it until the cursor leaves it.

**Wrapping** breaks a long line inside its column. A wrapped line is still one row for the cursor, a note and the coverage.

## Split layout

Old text left, new text right. Code: `crates/rundr-change/src/split.rs` (which lines share a row, pure) and `crates/features/review/src/splitview.rs`. Scene:
`change-split`.

- **Split is a second drawing of the same rows, not a second model.** Everything that looks for a line's row asks one function (`line_row`), so nothing else
  knows there are two layouts.
- It needs a diff of two halves of 420 pt. Where there is less, the view is unified, the person's choice stays, and the menu says "Split needs a wider view".
- A file with one side only, added or deleted, is drawn in one column.
- A press on a half's number selects that half's line, so a note can be about the old text.

## The file tree

The tree beside Review's diff. Code: `crates/features/review/src/tree.rs` (the model, the rules, the keys) and `crates/features/review/src/treeview.rs` (the
drawing). Scenes: `change-tree`, `change-tree-menu`.

- **A row says what a file is**: its type badge and its name. It has a letter only when the file was added, deleted or renamed. A viewed file is faint with a
  check; one that was viewed and then pushed to has the caveat mark. The counts are in the tooltip.
- **It follows the diff.** The row of the file being read is lit and in view, but only when that file changes, so a row the person moved to stays put. It stops
  following while the filter narrows the tree.
- **A filter or a kind narrows the tree only, never the diff.** The funnel also switches between "Changed files" and "All files". A file the change does not
  touch opens as a whole file.
- A chain of folders that hold nothing else is one row. There is no type-to-find, because letters are the diff's keys here.
- **A press marks nothing as read.** It is a jump: the lines count only after the person moves in the diff.
- With the keys in the tree (`space o`) the arrows move the row, and Enter or a press jumps. Any key the tree does not know is the diff's.

**Width** (`tree::width`). The tree is 240 pt wide until the person drags it, between 200 and 420; a double press on the handle gives the default back. It hides
itself in a view under 900 pt unless the person chose otherwise for this space. It is never drawn where the diff would keep less than 480 pt: it gives up width
first, then hides. In a view under 768 pt it is a sheet over the diff. The Walkthrough has no tree.

## One commit at a time

The source picker (`space c`) says what is shown and lists All changes, the uncommitted changes, the "Since…" sources and each commit of the range, newest
first. `] g` and `[ g` go through All changes, the commits and the uncommitted changes without it. Code: `crates/features/review/src/commitpick.rs` (rows and
keys) and `crates/features/review/src/source.rs` (the drawing). Scene: `change-commits`.

- A commit is read against its first parent, a merge too. It has a session of its own (`<parent12>..<sha12>`), so notes, ticks and search work in it.
- **Credit** (`rundr_explain::credit`): lines seen in a commit count as seen in All changes, and the other way round. Only added lines can be credited; removed
  lines count in All changes only. Credit never makes a file viewed in All changes.
- A commit has a tick when all its files are viewed, in its own view or through All changes. It has a half mark when that is so but the commit also removed
  lines.
- A note written in a commit's view is listed in All changes with its commit.
- **The Walkthrough and the summary are about All changes.** Walkthrough mode in a commit's view says so and has one button back, with the steps about this
  commit's files. The summary goes back to All changes first.

## Uncommitted changes

What is on disk and not committed: `HEAD` against the working tree, staged, unstaged and untracked together. Code: `crates/features/review/src/uncommitted.rs`
and `rundr_git::worktree`. Scene: `change-uncommitted`.

- **Nothing is written to the repository**, not even git's index: an ordinary `git diff` would refresh it, so the diffs use a private copy. A test compares
  every byte of `.git` before and after.
- A file is never read through a link that leaves the worktree. A file that cannot be shown (binary, over 2 MB, a nested repository, unreadable) has a header
  and a row that says why.
- Progress and notes are in a session of their own (`<head12>..worktree`). They count for nothing in All changes, and the figure's caveat mark says so.
- **Keeping up.** With the source in front and the window active, the disk is looked at every 2 seconds, and every 10 after a quiet minute. In All changes it is
  every 10 seconds.
- A change on disk reloads the view by itself and keeps the reader's place. With a composer, a selection or a panel open it waits, and the "Changed on disk"
  notice stands.
- There is no walkthrough of uncommitted changes.

## Since the agent last stopped

Three sources compare the working tree now with a copy rundr took earlier: "Since the agent last stopped", "Since my last look" and "Since your note". Code:
`crates/features/review/src/since.rs`, `crates/rundr-change/src/since.rs` and `rundr_git::snapshot`. Scenes: `since-*`.

- **The copies are rundr's own**, under `$RUNDR_HOME/snapshots`, never anything in the repository. They are taken on a worker.
- One is taken when an agent stops working, when the Changes panel is closed or hidden, and just before a note or question is sent.
- A row with no copy yet is off and says "Not recorded yet". The setting is `change_snapshots`, on by default.
- They show what differs, not **who** changed it. The words must never claim that the agent did.
- Each has a session of its own (`<snapshot12>..since`).

## Kinds of file

Every file has one of five kinds: `source`, `tests`, `generated`, `docs`, `config` (`rundr_explain::kinds`; the rules and `change_kinds` are in [the
guide](guide.md#kinds-of-file)). They are used by Hide test files, the tree's funnel, the Overview's By kind section and the walkthrough's prompt. In the
funnel, a kind that lists nothing is off and says why. Scenes: `change-kinds`, `change-kinds-review`, `change-tests-hidden`.

## What progress means: seen, viewed, done

One measure for each level. The words are not interchangeable.

| Level | Word | Made by | Shown as |
|---|---|---|---|
| a changed line | **seen** | time on screen after a movement; a step reached by hand that stayed; credit from a commit | a dimmer bar at its number |
| a file (every hunk of it) | **viewed** | its box, the bar's toggle or `M` | the box, the toggle, a check in the tree |
| a step | **done** | reached by hand and stayed on; or its hunks were marked | a check in the step list; "2/4 done" in the tab |

**Time on screen counts only after a movement in the diff** (`crates/features/review/src/gate.rs`): a movement key, or a scroll. These are **not** movements,
and they end the one before: a mode key, a change of source, a jump from another mode, a press on a header or a link, and opening anything over the diff. So
passing through Review marks nothing. A line then needs 600 ms in view, with the window active and nothing over the diff.

**Viewed is explicit.** Scrolling through a file never ticks it.

- Ticking a file marks every hunk that counts and collapses the file. Unticking takes the marks off and opens it; lines that were seen stay seen.
- Lock files, deleted files, binary files and files whose type changed do not count. They have no box, and `M` on one says so.
- **Updated**: a file that was viewed and then pushed to is no longer viewed, and says so. The hunks that did not change keep their marks.
- A session from before this rule loads with files that were only scrolled through as not viewed, and says so once.

**The Summary** (`space e`) counts files viewed, lines seen and look-closely steps done. A press on a row goes to the first one still to do. The Changes
button of a space's row says in its tooltip how many files of All changes are viewed.

**In the Walkthrough**, a step is done by one rule, `rundr_explain::coverage::step_done`:

- The person came to it themselves (next, previous, a press in the list, `w`) and it was in view for 1.5 s with the window active. Its lines are then seen.
- Or its hunks are marked in Review.
- **Playing by itself counts nothing**, scrolling past in Review does not finish a step, and a step never ticks a file.
- Every excerpt has to be read. One without a changed line neither finishes nor blocks. A step with no changed line at all is done only by marking its hunk.

## Newer commits

The view keeps the range it loaded. When the branch moves, a notice offers **Refresh** (`change.refresh`); it never refreshes by itself. Code:
`crates/features/review/src/refresh.rs`.

- The view stays usable while the new range loads. What is read, marked or noted meanwhile goes to the old session and is added to the new one when it lands.
- Coverage carries over for each hunk whose id is still in the diff, and every note carries over. A note whose hunk is gone is kept and listed as "unanchored".
- An open composer goes back under its hunk with its text. When the hunk is gone, the text becomes a note and a toast says so.
- The old session's files stay where they are.

## Saving

- Several spaces can stand on one worktree. Views of one session share one coverage and one set of notes (`crates/rundr-change/src/shared.rs`), so neither
  overwrites the other's.
- Writes are atomic and come a moment after the last change, and when the view or the space closes or the app quits.
- A write that failed is tried again, and a run of failures is one toast.
- A `walkthrough.json` that is there but cannot be read counts as **there**: a link to nothing, a folder, a file without permission. rundr names its path and
  does not write over it.
- A walkthrough read from disk is checked against the diff. A step whose hunk, file or lines are not in it is dropped. With no step left it is shown as a
  summary, with the reasons.

## The Overview

One page that says what the change is and where its request stands, for every change, with or without a request, also while the change loads. Code:
`crates/features/overview/src/view.rs`; what is read from the forge is `crates/rundr-change/src/watcher/details.rs`. To look: `scripts/look.sh overview`.

**Layout** (`crates/features/overview/src/layout.rs`, pure, measured on the panel). Under 880 pt it is one column of at most 720. From 880 there is a main
column of at most 760 and a rail beside it that stays in place while the page scrolls. 880 is where the rail still leaves the text about 65 characters a line.
The rail has only what asks something of the person: Needs you, Checks, Your review, By kind and what was sent.

| Section | What it has |
|---|---|
| The head | the title and the request's number; under it, in one line, the branch, what it is compared with, the author and the age; then the reviewers and the labels |
| Needs you | what waits for the person: threads that wait for an answer, an agent that answered or needs them. When nothing does, one line: "Nothing needs you"; when only a check failed, no section, since Checks says it right below |
| Checks | the checks that are not passing, then one row for the others ("3 passing, 1 skipped"); "Show" lists them |
| Your review | the person's own progress (in the rail only) |
| Discussion | the threads that wait first; resolved ones behind one row |
| Description | the request's text; a long one is folded, with "Show all" right under it; with no request, the first commit's body |
| Commits | newest first, the uncommitted changes above them; a press shows one in Review |
| By kind | files and lines for each kind |
| Sent to agents | what came of each note and question |

**A forge's text is not trusted** (`crates/rundr-change/src/safe.rs`). It is read once before it is drawn:

- **Nothing is fetched.** An image is shown as its alternative text and its address.
- Only an `https://` address is a link, and its tooltip has the whole address. Any other address is plain text.
- Task boxes are read-only. A description over 200 KB is cut, and the heading says so.

**When there is nothing to show**, the page says why: no open request for this branch, the forge's tool is missing or not logged in, or Watch requests is off. A
read that fails after one that worked keeps what was read. "Refresh request" in the `⋯` menu reads the forge again; it never runs a model.

**Keys.** `j` and `k` scroll the page until `] c` or `[ c` puts the cursor on a row; then they move over the rows. `] c` goes by section: Checks, Discussion,
Description, Commits. Enter acts on the row, Escape lets go of the cursor. Review's marks and notes do nothing here.

## The request's discussion

The forge's review threads, **read-only**, in Review, in Read and in the Overview. Code: `crates/features/review/src/discuss.rs` (where a thread goes, the
jumps), `crates/features/review/src/cards.rs` (the card), `rundr_explain::discussion` (which line a thread belongs to). What is read and when is in
[requests.md](requests.md#the-requests-discussion). Scenes: `change-discussion*`.

- A thread is a card under its line, before the person's own notes. Replies are behind a quiet button. A resolved thread is one line until it is opened.
- **"5 waiting"** in the bar counts every thread that waits for an answer, on a line of the diff or not. `] d` and `[ d` go from thread to thread; `space d`
  shows or hides them all.
- Which threads are open is not saved.

**Where a thread belongs** (`discussion::place`, pure). It stands on a line when that line is in the diff and is still the line it was written about: the thread
was made against this head, or the line did not change between that commit and this head. Otherwise it is **outdated**: it is in no row of the diff, and the
Overview lists it with the reason. At most 8 pairs of commits are compared for one read.

Threads are never written to `notes.json`, never exported and never touch coverage. A commit's view and the uncommitted changes have none.

## Diagrams in prose

A fenced `mermaid` block in a step's narration (Read) or in the Overview's description is drawn as a picture. Code: `crates/rundr-ui/src/mermaid.rs` (what is
drawn, the caps) and `crates/rundr-ui/src/mermaid_view.rs`. To look: `scripts/look.sh diagrams`.

- **The source is not trusted.** Nothing else reads it: no HTML, no link, no fetch. A drawing that crashes is caught.
- **Caps:** 20 KB of source, 6 diagrams in one text. Past them, and for a kind rundr cannot draw, the source is shown as code, folded to 8 lines, with a line
  over it that says why.
- The wheel scrolls it, a drag moves it, Ctrl+wheel and a pinch zoom. The card has buttons for zoom, fit and copying the source. It has no keys, because the
  page's keys are the grammar's.
- Only a block at the top level of the text gets the card. One inside a list or a quote is drawn in place. In a thread there is no card either, but the caps
  hold.
- The narration's voice still reads the source aloud.

**Generated `ui` blocks** (`crates/rundr-ui/src/richview.rs`) are cards, lists and facts that a model wrote in a fenced `ui` block, drawn in the same two
places. The model is offered them only with "Rich blocks in walkthroughs" on (`walk_rich_blocks`, off by default). At most 4 in a text and 8 KB each. A block
the checker refuses is shown as text, with a line that says so.

## The Walkthrough player

A lesson over the change, one step at a time. It has two layouts over one state (which step, playing or not, speed): **Read**, a page for each step, and
**Play**, the narration spoken beside the code. The setting is `walk_layout`, Read by default; `space p` switches and stays on the step.

Code: `crates/rundr-change/src/walk.rs` (the state and the clock, pure), `crates/features/walkthrough/src/playback.rs` (what each key does),
`crates/features/walkthrough/src/walkview.rs` (which screen is shown), `app/src/speech/` (the voice). To look: `scripts/look.sh walkthrough`.

**The step list** stands at the left, with each step's title, an eye for one that asks for a close look and a check for one that is done. Under 900 pt it is a
button, "Step 4 of 4", with a popover. `space s` gives it the keys.

**Three ways to reach a step.** The one the mode opened on, one the person went to, and one the player moved on to. Only the second counts as reading
([What progress means](#what-progress-means-seen-viewed-done)).

**The clock.** The player runs at 170 words a minute times the speed (1, 1.25, 1.5, 2), with a pause at the end of a sentence and of a step. The last step
stops. Leaving the mode or the view pauses. A frame is drawn only when something in it differs.

**The voice** (macOS; settings `speak_narration` and `narration_voice`). The system's voice speaks the step, and the word it reports is the one that is lit.

- The list of words is always the schedule's. The voice only replaces the clock.
- An event of an utterance that is no longer current is dropped.
- A voice that says nothing for 5 s is given up for the session, and a toast says so. One that speaks but reports no words for 2 s gives the clock back for that
  utterance.
- Muted, `RUNDR_NO_SOUND`, a scene, a test or a system without a voice: nothing is spoken.
- The lit word changes colour only, never weight, so the lines do not wrap again.

**Open in Review** pauses, puts the cursor on the step's first line and washes its lines for a moment. `w`, or "Back to step 3" in the bar, goes back.

## Read

A page for each step, then one for the rest. Code: `crates/features/walkthrough/src/read.rs` (rules and keys), `crates/features/walkthrough/src/readview.rs`
(the drawing), `crates/features/walkthrough/src/layout.rs` (widths, pure). Scenes: `change-read*`.

From top to bottom: the title and narration, why to look closely, the Map (the diagram at this step, folded with `space m`), the excerpts with the walkthrough's
remarks and the person's notes under their lines, other files of the step, questions to consider, and the pager. The prose keeps at most 720 pt; code and the
Map use the page's width, up to 1100.

- `] c` and `[ c` go from block to block. Up and down move inside a list or the lines of an excerpt. Enter opens an excerpt or a file in Review, or asks a
  question. `c` writes a note on a line.
- **Coverage is by excerpt.** Its lines are seen once half of it (or half the viewport, for a tall one) was in view for 1.5 s on a page the person came to. One
  that scrolls out starts over.
- Read never goes on by itself. A step spoken to its end stops on its page.
- A press on a question, or on "Ask about this step", sends it the way [asking about a selection](#ask-the-agent-about-a-selection) does.

## Play

Two panes. Left are the diagram, the narration and the transport (play, a scrub line with a dot for each step, the speed); right is the step's code. Code:
`crates/features/walkthrough/src/play.rs`. Scenes: `change-walk*`.

- The lines the narration has reached are washed and scrolled to. The changed lines share the narration equally, in order: it is a guess at the timing, not
  something the model said.
- The divider drags; `=`, `-` and `\` move it from the keyboard. Its place is kept in `ui.json`. Under 1000 pt the panes stack.

## The diagram

Code: `crates/features/walkthrough/src/diagram.rs`, `crates/features/walkthrough/src/pan.rs` and `crates/rundr-change/src/reveal.rs`.

- **It is laid out once for the whole walkthrough**, so nothing moves between steps. A step decides what shows: parts not introduced yet are absent, earlier
  ones are dim, the step's own are lit.
- **It is framed on what the step shows**, enlarged up to 1.6 times and centred. Without this, an early step would leave most of the stage empty.
- Text stays readable: a drawing that does not fit shrinks to 0.8 at most and then scrolls. It goes to the step's focus on arrival, a drag or `shift-h` `j` `k`
  `l` moves it, and `0` or the button brings it back. A pan by hand holds until the step changes.
- A box's label wraps to two lines, and only a longer one is cut, with the whole in its tooltip. An edge's label is never cut and never touches a box, another
  label or another line.
- In Play a step's lines draw in over time; in Read they are whole.

## What a step holds

Every field of the file is in [walkthrough-files.md](walkthrough-files.md#walkthroughjson). The model is `crates/rundr-explain/src/model.rs`; what an answer
must satisfy is `crates/rundr-explain/src/gen/validate.rs`. Every field below is optional in the file, and an older file is written back byte for byte.

| Field | Limits |
|---|---|
| `excerpts`: lines of one hunk, a caption, notes on lines | 1 to 4; two may not share a line of a hunk; caption 120 characters; 0 to 4 notes, title 60, body 280 |
| `look`: why to read closely, and its kind | 10 to 200 characters, on at most half of the steps; `tradeoff`, `contract`, `product`, `risk` (the default) or `accessibility` |
| `also`: other files that belong to the step | 0 to 8, a note of 120 characters |
| `questions` | 0 to 3, of 160 characters |

- The step's own `hunkId … excerpt` fields always mirror its first excerpt, for older readers.
- **Every file of the change is placed**: in a step, in a step's `also`, or in the rest. For grouping, `rest` wins over `also`.
- When an excerpt's hunk is not in the diff, its own stored text is shown, without line numbers.
- `w` goes from a line in Review to the first step with an excerpt that holds the line, else the first step on that hunk. The step the player is on wins when it
  holds the line too.

## Look closely, and the rest

Code: `crates/features/walkthrough/src/rest.rs`. Scenes: `change-walk-look`, `change-rest`, `change-summary-look`.

- **Look closely** marks a step that needs a person. The eye in the step list has the reason in its tooltip, and Read shows it as a callout. It is neutral,
  never a warning colour. `] l` and `[ l` go through these steps in the order of the **diff**, not of the walkthrough.
- **The rest** is the files no step is about, in groups. They stand under the steps, and a press on a file opens it in Review. A group has a check once each of
  its files that counts is viewed.
- **The page of the rest** follows the last step, only by the person's own "next": the player stops at the last step. Nothing on it is counted as seen.

## A walkthrough that outlives its range

A new commit makes a new range, with a session that has no walkthrough. Rather than start over, the view takes the latest walkthrough of the same line of work
and fits it to the new diff. Code: `crates/rundr-explain/src/lineage.rs` and `crates/features/walkthrough/src/stale.rs`. Scene: `change-stale-walk`.

- **Which one:** the most recent in the same repository whose head is an ancestor of the new head, or that was made on the same branch, which covers a rebase.
  Never a summary.
- **It is a copy.** The original is not touched, and a file that is already there is never replaced. Nothing here runs a model.
- Each excerpt is looked for in the new diff by its text. One that is not found is **stale**: it says that it no longer matches, and its old text is behind a
  button. It is not a place in the diff: nothing jumps to it, and nothing in it counts as seen.
- A step with only stale excerpts is **outdated**: struck through, skipped by next and by playing, never done and not counted. A press on it still shows it.
- Files the walkthrough never placed are in the group "New since the walkthrough".
- The notice says "Written for abc1234 · 14 of 17 excerpts still match", and offers to regenerate. `rundr explain generate` refuses to write over a carried
  walkthrough without `--force` (exit 3).

## Making a walkthrough

`change.generate`: the "Generate walkthrough" button, the palette, or "Regenerate walkthrough…" in the `⋯` menu. Code:
`crates/features/walkthrough/src/generate.rs` (the run), `crates/features/walkthrough/src/states.rs` (what it looks like),
`crates/features/walkthrough/src/plan.rs` (what will be used), `crates/rundr-explain/src/gen/mod.rs` (the generator, a library that runs on a worker thread).

**Only a press starts it.** No key does. `keys.json` cannot bind it, nor any command whose first argument answers a confirmation; a test presses every binding
to prove it.

**Before a run** the page says what will be used, for example "Uses Auto: omp · anthropic/claude-sonnet-5-5", found by the same function that chooses for the
run. When nothing can be used it says why.

**A walkthrough that is there** is replaced only after "Regenerate walkthrough?", by its filled button, and **only when the new one passes its checks**. A file
that appeared since the view loaded is met by the library's refusal, and the view then asks.

**While it runs** the page shows the phases, the tab says `Writing… 2 of 5`, and "Stop" ends it. Closing the view or the space, loading the view again and
quitting cancel the run. Cancelling kills the model's whole process group; quitting waits up to four seconds for that and then kills what is left.

**Afterwards:**

- Written: the player opens on step 1, and a toast names the CLI and the model, and anything that did not go as set.
- Two answers in a row failed the checks: a summary only, or the walkthrough that was there stays, with the reasons.
- The model CLI failed: the file is untouched. The reason **stays on the page** with "Try again" and "Choose agent…", because a toast goes away. The text never
  holds an account's name.

Scenes: `change-plan`, `change-generating`, `change-replace-confirm`, `change-auth-failed`, `change-walk-regenerating`. `RUNDR_TEST_CLAUDE_DIR` names a folder
with a fake `claude` or `omp` and is read only in a scene or a test.

## What the model CLI may do and see

The diff is untrusted text that a model reads, so the run is closed in. **These rules are not optional, and the window skips none of them.** Code:
`crates/rundr-explain/src/gen/`.

**A subscription login and no API key.** The child gets an allowlist of environment names (path, home, locale, proxy, certificates), less anything that looks
like a credential (`crates/rundr-explain/src/gen/env.rs`).

**Every tool is off**, and that is checked before the prompt is sent. If it cannot be shown, nothing is sent.

- claude must offer the flag that turns its tools off, and be logged in with a subscription.
- omp reports which tools a request has, for some models. For the others the same run is first made against a local endpoint on `127.0.0.1` that records what a
  request declares (`crates/rundr-explain/src/gen/loopback.rs`). One declared tool of any kind fails the check.
- For omp, the walkthrough records which way it was shown (`meta.toolsOff`).

**Which CLI and model** (Settings › Walkthrough model: `explain_cli`, `explain_model`, `explain_env`):

- A model with a `/` is omp's; one without is claude's. An explicit CLI with the other's model is an error.
- Auto tries omp with your default model, then omp with the first provider that has a login, then claude. Each goes through its whole check.
- When Auto fell back, or a model setting did not reach the CLI that ran, the run says so.
- Auto uses a custom provider only when it is your own default.

**omp's login.** The run has a scratch folder of its own, readable by you alone and removed however the run ends. Only omp's login file is linked into it. When
there is no login where the run looks, the error names the folder, and names a login broker or an `XDG_DATA_HOME` when that is the cause.

**A custom provider** (`crates/rundr-explain/src/gen/custom.rs`), one that your own omp `models.yml` defines, gets its credential from your own helper. So its
run differs in exactly these ways:

- `HOME` is yours, a fixed list of cloud and helper variables passes, and so does every name in `explain_env`, because you named it.
- `models.yml` is linked too, and nothing else of the configuration.
- omp's logs and state still go to the scratch folder, never to your own `~/.omp`.
- rundr reads the providers' ids and what the tools check needs from the file, never a credential.
- A failure shows omp's words with tokens and keys taken out.

`rundr explain models` lists what could be used, and how each custom provider's tools check is done. The command's options and exit codes, the scratch folder and
the tools checks in full are in [walkthrough-files.md](walkthrough-files.md).

## Walkthrough instructions

The person's own words for how walkthroughs are written: emphasis and order, never the layout or which files are covered. Code:
`crates/features/walkthrough/src/instructions.rs` and `crates/rundr-explain/src/instructions.rs`. Scenes: `change-instructions`, `change-instructions-dialog`.

- **Two places**: for every repository in Settings (`explain_instructions`), and for one repository in the dialog "Walkthrough instructions…". The repository's
  own text wins over the global one. At most 2000 characters.
- **They are never read from the reviewed repository**, because that is untrusted. A repository's text is rundr's own file under
  `$RUNDR_HOME/explain/instructions/`, the same for all its worktrees.
- In the prompt they stand before the fixed rules, and the fixed rules win.
- The walkthrough records which scope applied and a hash, never the text. When what applies now differs, the "Instructions changed" notice says so.

## Sending to the agent

Asking, sending the notes and the queue are the person's own press. They need no automation and are not held to an automation's limits. **None of them forces a
message in or makes a walkthrough.** What the core does with a send is in
[automations.md](automations.md#what-the-core-guarantees-what-rundr-adds-and-the-two-ways-to-deliver).

## Ask the agent about a selection

`a` in Review and in Read, or "Ask agent" in the note composer (`change.ask`). It asks about the selection, or the cursor's line. Code:
`crates/features/review/src/ask.rs`, `crates/features/review/src/askview.rs`, `crates/rundr-automations/src/ask.rs` (the rules) and `app/src/requests/ask.rs`.
Scenes: `change-ask`, `change-ask-agents`, `send-refused-*`.

**What is sent** is one line, and never the code itself:

```text
[rundr] <path>:<start>-<end> (<new|old> side, <all changes|commit 1a2b3c4|uncommitted>): <question>
```

Escape sequences, control characters, line breaks and invisible marks are taken out. The path is cut at 100 characters, the question at 160 and the whole at 300.
An empty question is allowed.

**Where it goes:** to an agent's terminal in the space, in front or not.

| Agents in the space | What happens |
|---|---|
| one, or one chosen with "Always use this agent for this workspace" | it goes there |
| several | a list asks which, the most recently used first |
| none | the text is copied, and a toast says so |

**How:** one `terminal.send`, in which the core presses Enter. The core refuses a program that is asking something, and the dialog says what rundr sees. That
dialog opens on Cancel and offers "Copy instead". It offers "Send anyway" only when the core has no status for the terminal or does not know the program as an
agent, never while the program asks something. After a send, the toast's "Show terminal" goes there.

## Send the notes

"Send to agent" sends the person's notes that were not sent yet, as one message of at most 4000 characters. Code: `crates/features/review/src/tellnotes.rs` and
`crates/features/review/src/tell.rs`. Scenes: `tell-notes*`.

- It is one press without a dialog, so **the button says where the notes go**: "Send to Claude Code", "Send when it's idle", "Send to agent…" (a list opens) or
  "Copy notes".
- A press on a label that is out of date sends nothing.
- Notes on their way are not sent twice.
- It has no key by default.

## What came of a note: the send record

Each note or question that goes to an agent leaves a record, so the window can say what came of it. Code: `crates/rundr-automations/src/sendrec.rs` (the
machine), `crates/rundr-change/src/sends.rs` (the words). Scenes: `since-send-*`.

The record has the place, the terminal, the time, the core's answer and a copy of the working tree **from just before the send**. It is in `sends.json` beside
the copies, under `$RUNDR_HOME/snapshots`. At most 100 are kept, a finished one for 30 days.

| State | It means |
|---|---|
| queued, sent, working | on its way; the agent works on it |
| answered | **the agent's turn ended**, by the core's own record of the terminal |
| needs you | the agent is asking something in its terminal |
| not started | the core says the message started no turn |
| gone, superseded | the terminal closed; the same notes were sent again |
| unknown | rundr cannot tell |

**Only the core's record of the terminal moves it.** Nothing reads the terminal's screen, and no thread waits.

- "Answered" needs a turn that moved past the send's own and an agent at rest. At rest on the same turn for over 20 s is "unknown".
- An agent that never reports a status is "unknown", and so is a turn whose end the core did not record.
- A window that was closed catches up from the core when it opens. It sends nothing to find out.

**It shows** under the note, in the notes list, after an Ask and in the Overview: "Claude Code is working on this…", "Answered 3m ago · 2 files changed since
your note". **Show changes** opens the source "Since your note". **Open terminal** goes to the agent. A note whose lines changed says "The code under this note
changed".

- The Changes tab has a dot while an answer is unseen. With the panel closed, one toast tells it, once. With the panel in front nothing floats.
- **It never says "the agent changed"**: the copy shows what differs, not who did it. It does not repeat what the agent replied either.

## Send when it's idle: the person's queue

When the agent is working, asking offers **Send when it's idle** first and **Send now** second. Queued messages are kept by the automation engine
([The person's queue](automations.md#the-persons-queue-shared-with-the-held-messages)). Code: `app/src/views/queue.rs` (the dialog). Scenes: `queue-*`.

- One queue for each terminal, in order, **one message at a time**: the next goes after the next turn ends.
- The engine delivers when the core says the agent is at rest and its screen asks nothing. A blocked agent or an unknown status sends nothing, and the message
  stays.
- The engine sends, so messages go while the window is closed. Without an engine the queue is not offered.
- The copy of the working tree is taken when the message is sent, not when it is queued.
- The queue shows in the pane's header and at the top of the notes list. **Show** (`sends.queue`) lists the messages, each with Edit, Send now and Remove.
- In the list: Up and Down move, Alt+Up and Alt+Down move the message, Enter or `e` edits, `s` sends now, Delete removes, Escape closes.
- Removing a message, or its expiring, also takes "sent to agent" off its notes: a note that never went must not look sent.
- An automation's held message does not hold up yours, and Send on it never sends yours.
