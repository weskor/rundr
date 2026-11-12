# rundr

A desktop client for [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`), written in Rust with the
[rune](https://github.com/anomalyco/rune) UI framework. It shows what the core keeps: spaces,
tabs, split panes of live terminals, and the agents running in them (Needs you / Done / Working /
Idle, sub-agents, peek, keep as tab). Terminals keep running in the core when rundr closes. The sidebar is one
tree of projects (see [The sidebar](#the-sidebar)).

## Build and run

```sh
cargo build -p rundr          # needs the Rust toolchain in rust-toolchain.toml and Zig (see .cargo/config.toml)
cargo run -p rundr
cargo test -p rundr
```

`hc` (herdr-core) must be installed; rundr starts it if needed and shows an error view when it
is missing or too old. Settings, keys and window state live in `$RUNDR_HOME` (default
`~/.config/rundr`): `settings.json` (also edited by the Settings window, ⌘,; reloaded live),
`keys.json` (herdr's `keys.json` format, merged over the defaults), `ui.json`, `view.json`,
`agents.json`, `reviews.json` (the last review of each work item) and `lead/` (see [The lead](#the-lead)).

**Terminal text.** `font` (a family, or a comma-separated list; empty: the system's monospace, Menlo on a Mac) and `font_size` (points,
13 by default) choose the face. `terminal_smoothing` (`"auto"`, `"on"`, `"off"`; also a row in the Settings window) is macOS font smoothing's
stem thickening, which rune applies to its own text and herdr-app gets from CoreGraphics: each glyph's outline grows by a radius that rises with the
ink's brightness and the size, so light text on a dark ground is as firm as the chrome beside it (a 13 pt stem at scale 1 gains about 0.3 px for graphite's
text and 0.14 px for paper's). `auto` does what rune does to its own text on the platform (thicken, on macOS, Windows and Linux alike), `on` and `off`
force it, `off` being the plain outlines rundr drew before. Emoji and box-drawing characters are never thickened. To see herdr-app's text
beside rundr's, give both the same face and size: herdr-app's `settings.json` (`~/.config/herdr-app/`) has `"font": "JetBrains Mono", "font_size": 14` by default and
ships the font; for rundr, install JetBrains Mono and put the same two lines in rundr's `settings.json`.

## Layout

- `crates/rundr-core`: the protocol and the shared model, no UI (`hc` connection, layout tree,
  layout documents, sync with the core).
- `crates/rundr-term`: libghostty-vt screen state plus a rune element and a wgpu pass that draws
  the grid.
- `crates/rundr-lead`: the leads' projects and workspaces, the work registry, worktrees, `gh`/`glab` reviews and merging, no UI.
- `app`: the window (`rundr` binary): sidebar, titlebar tabs, panes, palette, settings, the review board; and the
  `rundr work` / `rundr review` commands the lead runs.

## herdr-core and herdr-app

rundr is just another client of the core, like herdr-app (the GPUI client). It speaks the same
protocol and keeps the same layout document (`doc.get`/`doc.set`, name `herdr-app`), so both can
share one core and see the same spaces. Its logic (model, layout, mirror, programs, commands,
keys) is copied from herdr-app and trimmed, not depended on.

**No mods.** herdr-app runs JavaScript mods; rundr has none (by decision). Everything is Rust.
A pane or block whose content is a mod (`{"mod": ...}`) is kept in the document untouched when
rundr edits other panes, and shown as an inert labelled placeholder. Layout/mod/update commands
are not in rundr's command table.

## The lead

rundr can run a long-living **lead** agent per project (Claude Code or [omp](https://github.com/can1357/oh-my-pi), the
`lead.agent` setting) that orchestrates the work on that project: it creates git worktrees, starts worker agents
in them, talks to them with `hc`, reads their review comments and watches their merge requests. You supervise
the leads instead of watching every pane. A **project** is a git repository, identified by its git common directory (what
`git rev-parse --git-common-dir` says, made canonical): a linked worktree, a bare repository's worktrees, a symlinked
path and a subfolder all belong to one project, a submodule is a project of its own, and two repositories that happen
to have the same folder name are two projects. The name is only for people (the repo folder's, and `name (parent)` in
the sidebar when two projects share it); the lead's folder under `$RUNDR_HOME/lead/` is that name as one word
(`My App` → `my-app`) for the first repository to ask, and the name plus eight hex digits of the id for a second
one, each claimed by an `ID` file inside. A lead is an ordinary core terminal in a space named **Lead · <project>**,
labelled `rundr.role=lead` and `rundr.project=<id>`; it keeps running when rundr closes and is found again by
those labels. Its sidebar header's right-click menu offers what a space row's does for the lead's space (rename,
close, end the terminal) and restart when the agent has ended.

- **Open it**: `lead.open` (palette: "Open the lead"; ⌘⇧A on macOS, Ctrl+Shift+A elsewhere) acts on the project
  of the shown space (or of the lead terminal you are in): it shows that project's lead, or starts it in
  `$RUNDR_HOME/lead/<slug>/`, continuing its last session there when it has one (Claude Code:
  `claude --continue`, only when a session of that folder exists; omp: `omp --continue`). The project's
  repository is added to the agent's workspace (`claude --add-dir <repo>`, `omp --add-dir=<repo>`) so the lead
  can read it. A shown space that is not in a git repository gets a message instead.
- **Work and reviews**: a lead runs the `rundr` binary itself (`rundr work start|ls|done`, `rundr review
  status|comments|merge`; `rundr` with no command opens the window). Each worker is a terminal in its own
  worktree (`<repo>-wt-<branch>`), labelled with the project (its id), adopted by rundr as its own space and shown under
  its project's lead in the agent list. A command run from a lead's (or a worker's) terminal is scoped to its
  project, which `rundr` reads from the terminal's `rundr.project` label, and a **worker is refused** the commands
  that change things (`work start`, `work done`, `review merge`; the read-only ones stay allowed). A worker's
  parent is its project's lead only while that lead's agent runs; with none running the worker has no parent (and
  `work start` says so), so a report is never typed into a shell prompt: `work start` refuses a `--repo` of
  another project, `work ls` and `review status` show only that project (`--all`: every project), and
  `work done`, `review comments` and `review merge` refuse another project's items.
- **Review**: rundr polls each active work item's merge request every `lead.poll_seconds` (default 60,
  at least 15; a changed interval counts from each item's last poll) with `gh` (GitHub) or `glab` (GitLab);
  items whose request is merged or closed are not polled any more (only Refresh on that item, or a merge, asks);
  **`gh` / `glab` must be installed and logged in** (`gh auth login`, `glab auth login`). A work item's request
  shows on its worktree's row in the sidebar tree (below); right-click for the request in the browser, Merge (only
  when ready), refresh, mark done. `review.board` (⌘⇧R / Ctrl+Shift+R) opens the board: the work as a **flow diagram**.
  A lane per project starts at the project's lead (its name and status; press it to open or start the lead, as
  the sidebar's header does); along the lane run the stations drafting → in review → ready → merged joined by
  lines, under "in review" the fix loop to "needs fixing" (comments and failing checks, out down the left and back up
  the right), and "closed" as an exit drawn over the line. Each work item is a small token at its station (the worker's
  mark, the branch, a glyph for comments or failing checks, a red mark for a failed fetch); stations are counted and
  line up across projects. Nothing is dragged: when a request changes state its token **travels along the lines** (a
  spark runs the route, through the loop for the fix cycle, and the line lights up and fades; the token settles in
  at the new station), a new item enters from its lead, a merged one arrives at the end, and when news for the
  lead is sent a spark runs from the item back along the lines to the lead. Under Reduce Motion everything lands
  at once; when nothing changes the window draws nothing. Press a token (or Tab to it and press Enter) for its detail
  under the lanes: the request and its title, checks, unresolved threads, a failed fetch in full, Go to worker,
  Open request and Merge… (only when ready; it asks first and merges only that request at that commit);
  hovering shows the same in short, and right-click has the menu. `review.refresh` polls now.
- **Review a work item's change**: `review.open` (palette: "Review a work item's change"; Ctrl+Shift+D, ⌥⌘R on macOS, since ⌥⌘D is the system's Dock hiding;
  also the review icon on a worktree row, the row's and a board token's menu, and the board detail's Review changes
  button) opens a large surface for one item. The head has the branch, the request's number, title, state, target
  branch, checks and approvals, a failed fetch, and says **what is compared with what**: the worktree as it is now
  (committed, uncommitted and new files) against its merge base with the request's target branch, else the branch the
  worktree was cut from, else the repository's default branch. Left: the changed files as the kit's file tree with
  `+added −removed`, `A`/`D`/`R`, and a dot on files that carry unresolved threads; right: the kit's diff view, unified or
  split (remembered), syntax-coloured, with the unchanged lines between hunks that open. The request's **unresolved
  threads** (read with `gh`/`glab`, nothing is ever written to the forge: no replies, no resolving) sit under the lines they
  refer to with author and Markdown text; next and previous thread walk the placed ones.
  - **Where a thread sits.** On the side its comment is on: a comment on a deleted line is under that old line, not under the new
    line that has the same number. And only where it still points at what it was written on. GitHub gives the text of the
    commented line (the end of the comment's diff hunk), and a thread is drawn only on a line that has that text; GitLab gives
    none, so its threads are drawn only while the worktree is exactly the request's head (same commit, no edits to tracked files).
    Every other thread is listed in the head with why (no line, outdated, not on a line the diff shows, or "may have moved: this
    worktree is not the request's pushed version"), never drawn on a line it may not belong to. GitLab's API says where a note was
    written and which head the request had then, not whether the code moved since: a note written on another head than the
    request has now is called outdated and is listed. (Built from GitLab's documented shapes; `glab` is not run against a GitLab
    here.) The count is the review threads only, the number the sidebar and the board show; a reviewer's own words with the
    changes they asked for (GitHub) are listed in the head and are not counted.
  - **Send to worker.** Press a line number (or drag, Shift-click) to select lines, write a note and press Send (or Enter, which
    does the same: once per press, a send in flight takes no second). Lines are numbered as the file is now, as the worker edits it:
    an unchanged line is its new number whichever side the diff reports it on, and only a range of deleted lines is on the old
    side, and says so. What the worker's terminal gets is exactly one line,
    `<rundr review="w3" file="src/a.rs" lines="12-14" side="new">The user selected these lines of src/a.rs. The lines: "…" / "…"
    (and N more lines). Their note: …</rundr>`, with at most the first 3 lines of the selection, 100 characters each. Everything
    in it that is not the tag is text escaped for a reader that is not a person: `& < > "` as `&amp; &lt; &gt; &quot;`, and
    `$`, `` ` ``, `\` and `!` as `&#36; &#96; &#92; &#33;` (so that were the line ever typed into a shell, nothing in it would
    expand); line breaks and tabs become spaces, and every other control character (escape, `^C`, DEL, C1) and the
    characters that hide or reorder text (zero-width and bidirectional marks) are dropped. It is sent only while the worker's
    agent is in the foreground, and the core is told to type it only if the agent still has the state it had when you pressed
    Send (hc's `if`), so an agent that ends while the core waits for you to finish typing in that terminal (up to a minute) gets
    nothing typed into the shell it leaves. A failure is said and the note kept. What you write while a send is in flight is
    kept (only the part that was sent goes), and so is a selection you moved; each item keeps its unsent note for the session when
    you switch to another item, and a send that finishes while you are on another item is told in a toast.
  - **When it is read.** The change is read off the UI thread with `git` in the worktree when the surface opens, on Refresh, when
    the request's state, head, thread count or target changed, and when the worktree changed (each poll looks at the worktree's
    commit and the state of each file that differs; a poll that finds the same changes nothing and leaves a load that is running
    alone, so a slow diff still appears). A newer load stops the older one's `git`; the selected file survives, and reopening an
    item returns to its file. The unresolved-thread fetch is one at a time.
  - **Limits, read while reading.** A patch is read up to 12 MB (6 MB with every file whole; past that the usual three lines of
    context) and cut at the last whole file under 120,000 lines; a new file bigger than what is left of that is not read at all;
    each file left out is in the file list with its reason as a badge and in the head: `too big`, `not read` (past the 300 new
    files that are read), `nested repo` (a folder with a repository of its own), `unreadable` (with the reason), and `binary`
    or `no patch` for what git itself shows no text for. A diff from an external diff program is never shown: the program is
    never run (below), the diff is git's own.
  A work item with no request yet still has its diff; a missing worktree, an empty change, a failure to compare, a worktree
  that is refused, binary files, renames and deleted files each say what they are. `review.request` opens the request in
  the browser.
- **Project settings**: right-click a project's header (sidebar, rail, board lane): **Project settings…**. A project sets
  which agent runs its lead (and its workers by default), whether its lead may merge when a request is ready, and the base
  branch its workers are cut from when `work start` gets no `--base`; each is "Global" until set, and the dialog says which
  is in force. Stored in `$RUNDR_HOME/projects.json`, keyed by project id (not in the lead's folder, which the lead writes
  in); the CLI honours them (`work start`'s default agent and base, `review merge`'s guard; a project file that does not
  read stops a merge instead of letting it through, and the "ready" news says "do not merge" then too) and so do the lead's
  start and the wording of the "ready" news. The base branch is saved when you press Enter, leave the field or close the
  dialog, not on each key; a failed save says it failed and the dialog stays usable (only a file that does not read locks it).
  A project whose lead may merge shows **may merge** on its header and on the board. The Settings window's Lead section says
  projects can override.
- **Memory**: right-click a project's header: **Memory**. Read-only: the project's `MEMORY.md`, the shared `USER.md` and the daily
  notes (`memory/YYYY-MM-DD.md`, newest first, pick a day) as Markdown, read again when the files change on disk (on a thread of
  its own: a lead with hundreds of notes does not slow the window). A missing or empty file says "Nothing written yet"; a file
  past 512 KB is cut and says so; bytes that are not UTF-8 are shown as replacement characters and it says so. **Open in
  editor** opens the file in a terminal pane in the lead's space, with the editor as set where that pane runs: the core is
  asked for its `$VISUAL`, else `$EDITOR` (the app's own environment may differ), the setting may have arguments or quotes
  (`code -w`, as `git` allows), and the action is offered only when one is set, the project has a lead space and that space is
  on this machine (the notes are here).
- **Cost**: one poll of an item with a request is 2 `gh` calls (`gh pr view`, one GraphQL query, and the
  review threads, one GraphQL query; more only past 100 threads) or 3 `glab api` calls (the request list, the
  request, its discussions); an item whose branch has no request yet costs 1. At the 60 s default that is
  120 GitHub calls an hour per item (about 120 of the 5,000 GraphQL points a token gets), or 180 GitLab calls;
  10 items on GitHub use about a quarter of the hour's points, shared with your own `gh` use and with the
  leads' `rundr review status`, which makes the same calls. Raise `lead.poll_seconds` when you have many.
- **News**: when a request starts needing the worker (new comments, failing checks), turns ready, is merged or is
  closed, rundr shows a toast and types a one-line `<rundr review="w3" event="comments" …>` message into the
  terminal of **that item's project's lead, and no other** (`terminal.send`). A change that happened while rundr was
  closed counts too (the last review of each item is kept in `$RUNDR_HOME/reviews.json`). With no lead terminal for
  the project it is a toast only. A lead counts as running while its terminal's foreground program is the agent: a
  labelled terminal that shows a shell (the agent ended) is "not running" (the board and the Review section say
  so), `lead.open` starts the agent again in it, and news is kept (in `$RUNDR_HOME/unsent.json`, so a restart keeps
  it too) and typed in once the agent runs. A send the core refuses (the lead is waiting on a question) is said once
  and tried again at the next poll. A newer event for an item replaces an older one that was not delivered yet; none
  is dropped while an earlier send of that item is still in flight. With two labelled terminals for one project the
  one running the agent (the lowest address by number) is the lead and the other is left alone. **Known limit:** two
  rundr windows sharing one `$RUNDR_HOME` each poll and each send news (the lead hears it twice); run one.
- **Merging**: Merge on a card or row always asks first, naming the request, its title and its target branch, and
  merges only that request at that commit. A lead may merge on its own only where that is turned on (`rundr review merge`
  refuses from an hc terminal otherwise, and says only that merging by a lead is not turned on for the project); the app
  itself never merges without the confirmation.
- **Who may merge, and what that does not stop.** An agent can write any file you can, so a setting in a file is not a
  permission. `merge_when_ready` (in the Settings window, `settings.json`'s `lead`, or a project's in `projects.json`) is a
  *request*; it counts only where rundr's own dialogs confirmed it, in `$RUNDR_HOME/merge-grants.json`, sealed with a key
  kept beside it (`merge-grants.key`, readable by you alone). Pressing Allow in Project settings, or the Settings window's
  switch, writes it; nothing else does. So a lead that writes `{"merge_when_ready": true}` anywhere (its own folder, the
  home, `projects.json`, `settings.json`) gets nothing: `rundr review merge` reads the confirmation, not the file. When the app
  sees a file ask for merging that nothing confirmed, or a grants file it did not write, it says so in a toast naming the
  project and shows the setting as off until you turn it on there. The permission in force is shown on the project's header
  and on the board whenever it is on. **Limits.** (1) An agent that reads the key file and seals a grants file itself is
  indistinguishable from you to the CLI: it runs as you. The app notices a grants file that is not what it last wrote and
  says so, but only after the fact and only while it runs. (2) A changed `work.json` (the item's `project`, `worktree`) or a
  forged `HC_TERMINAL_ID` is not guarded here; the CLI's scoping to a project and refusing workers rely on the terminal's
  labels, which an agent can relabel with `hc`. (3) With the key readable, a file restored from an older sealed copy is
  accepted. A person at a shell (no `HC_TERMINAL_ID`) is trusted as before. The smallest fix that would make (1) sound is
  to keep the key where an agent cannot read it (an OS keychain, or a separate user); this does not.
- **Git on a worktree.** A worktree is an agent's, and an agent that can write files in it (or run `git config`, which writes
  the repository's config shared by all its worktrees) can name programs in git's config. Every `git` that rundr runs goes
  through one function (`rundr_lead::exec`): always with the filesystem monitor off (`core.fsmonitor=false`), the `ext::`
  transport off, no external diff program, no pager, and without rewriting the index. The commands that read a worktree's files (the review's diff and the check
  before `work done --remove-worktree`, through `rundr_lead::exec::Git`) also run with hooks off and with each `filter.<name>.clean`, `smudge` and `process` the config
  names set empty (as `git` lists them), and with `--git-dir` naming the worktree's git directory, found once, so a `.git` file
  swapped in later is never read. A worktree whose git directory is not inside the project's repository (the `.git` file
  forged to point at a directory the agent made) is **refused**, with the reason in the surface, before anything reads it.
  **What remains possible:** a partial clone's lazy fetch talks to the configured remote (`remote.<name>.uploadpack`,
  `core.sshCommand`, a credential helper are the user's config and are run as git runs them); `gh` and `glab` run their own `git`
  (always with an explicit repository, but not through this function); `git worktree add/remove` in the main repository
  checks out files with the configured filters and runs its hooks as for the user's own use; and the user's own global
  config is trusted. The repository's `info/attributes` and `.gitattributes` can still select a filter, but the filters the
  config names are empty commands.

Files in `$RUNDR_HOME`: `reviews.json` (the last review of each active item), `unsent.json` (news a lead has not got
yet), `projects.json` (each project's own lead settings: agent, merge_when_ready, base; written by Project settings…),
`merge-grants.json` and `merge-grants.key` (what merging is confirmed, above) and `lead/`:

```
lead/USER.md                 who you are and what you prefer; shared by all leads, theirs, created when missing
lead/work.json               every project's work items (each carries its repo and project id), written by the
                             `rundr work` commands and the app's "Mark done" (the same locked update), read and
                             watched by the app
lead/<slug>/AGENTS.md        the lead's instructions for this project (its repo path, ../USER.md), generated by rundr
                             and overwritten on every lead start (omp reads it)
lead/<slug>/CLAUDE.md        generated: imports AGENTS.md (Claude Code reads it)
lead/<slug>/REPO             generated: the repository's path
lead/<slug>/ID               generated: the project's id; it is what claims the folder
lead/<slug>/MEMORY.md        this project's lasting facts and decisions, kept short; the lead's, created when missing
lead/<slug>/memory/          daily notes YYYY-MM-DD.md; the lead's
```

Settings (`settings.json`, also in the Settings window, global to every lead): `lead.agent` (`"claude"` or
`"omp"`), `lead.merge_when_ready` (default `false`; set it in the Settings window: a `true` written by hand is a request that
counts only once the switch is turned on there, see "Who may merge"), `lead.poll_seconds` (default 60).

## The sidebar

One tree replaces the Spaces, Agents and Review lists. Every level is a place, and a place has at most one agent:

```
[C] Payments API  lead working   project header = the project and its lead (press: open or start the lead)
    ⑂ main                               a checkout of it, always shown: the main one, only while a space is open there
      Refactor the router                a space's further agents (other tabs, panes): a row each, pressing goes to its pane
    ⑂ fix/login-redirect   comments      a work item's worktree: its worker (the mark), its request (the words)
      └ reviewer                         sub-agents hang under their row; a lead's own helpers under its header
    ⑂ spike/term-fonts                   another worktree a space is open in: a plain row
[H] herdr-core                   [Start]  no lead running: Start alone (the name keeps the room; a lead's status word yields first)
    ⑂ feat/rate-limits     checks failing
[Q] HQ                                   a space outside any git repository: an entry of its own, with its own avatar
```

A project is a git repository (see above). **It is called by the space the person named**, as herdr-app shows that space: the
space in the repository's main checkout when it has a name someone gave it (a rename in herdr-app or rundr, not the folder's),
else the first such space in the order the layout keeps them (a worktree space counts: `Storefront Toolkit` with no main
checkout open); a work item's space (rundr's) and a lead's never name it. With no named space it is the repository folder's
name. Two projects called the same are told apart on the header by their repository folder (`Billing (api)`), or by the folder
they are in when those match too. A rename shows at once, without a restart; the header's key, the lead's folder under
`lead/` and the work registry go by the repository, never by the name. The header's **avatar** is that space's: its colour
and the first letter of the name the header shows (see Space avatars); with no named space it is the main checkout's space's
colour, else the first other space's; with no space open at all (a lead folder or work items only) it has a hue of its own, chosen
from the repository's id (see Space avatars).
Nothing folds: a project's rows are always under its header (only a remote machine's group still folds). A row carries the
branch icon (herdr-app's `branch.svg`, 14 points) in front of its name, so every name starts in one column, and says only
what the header does not: a space's own name is left out where it is the header's. With no header above it (the plain list, a
machine's spaces, a space outside any repository, the flat view) a row is an entry of its own with its space's avatar and
name, as the Spaces list had them; two rows on one branch say their folders.

A space sits where it lives (its first terminal's checkout, as the space is named), never where the focused pane happens to
be, and a work item's row is where its registered worktree is. A row stands for its space and its most urgent agent;
pressing a row whose agent needs you goes to that agent's pane. A project appears when it has a lead (running, or a lead
folder), a work item, or a space open in it; a lead's own space is not a row. Spaces outside any repository come after the
projects, with no header of their own (each has its avatar; they were under an "Other" header before). Remote-machine spaces
stay in a group per machine under them. The sort button switches to a flat list across all projects, most urgent
first (needs you, comments and failing checks, done or ready, working or in review, idle), each row naming its
project; the choice is saved in `agents.json` (`"project"` or `"urgency"`; the older `"priority"` / `"grouped"` load as
`"project"`). With one project and nothing but spaces there is no header and the list is as plain as it always was.
The collapsed sidebar (rail) shows a number and a status mark per entry, and the numbers are **places on the screen**,
in the order the sidebar shows (a project's lead first, then its rows, pinned rows first; the flat list in its own
order): `space.select` by number (Alt+1…9), `space.next` / `space.prev` and the rail all use that order, a lead's space
included, and `agent.next` / `agent.prev` walk the agents in it (a lead, then each row's agents, the space's own
first). A blocked agent is never hidden: it is on its row (always shown), in the flat list and in the rail.

### The window around it

As in herdr-app, the sidebar runs the window's whole height down the left, and the titlebar (the space's tabs, new tab,
palette, machines, settings) is a strip over the panes, right of it:

```
┌───────────────┬────────────────────────────────────────────┐
│ ●●●        ▣  │ ▸ tab  tab  +                      ⌕ ▭ ⚙   │  one band, 44 points tall
│ Spaces  ⊞ ⟳ + ├────────────────────────────────────────────┤
│ ▾ rundr  …    │ panes                                      │
└───────────────┴────────────────────────────────────────────┘
```

The sidebar's top strip carries the macOS traffic lights (left, over bare strip) and the toggle that folds the sidebar
to its rail and opens it again (right, as in herdr-app). Both the strip and the tab strip's empty stretch move the
window and a double press zooms it (macOS follows System Settings); a button in either keeps its press, and nothing
that is pressed or read sits under the traffic lights. On macOS the rail is as wide as the lights need (80 points, in
herdr-app 76); there they fill its strip, so the toggle is in the head row below, beside New space. In full screen the
lights are gone, and the rail is 52 points again. On Windows the caption buttons are at the right end of the tab strip
(rune keeps clear of them); on Linux the native frame stays. The sidebar's right edge (the full height) drags to resize,
and folding, resizing and the panes beside it move on the kit's folding spring as before. rundr has no hidden sidebar:
it is open or the rail (herdr-app's Cmd+B hides it; here `sidebar.toggle` folds it to the rail).

### Space avatars

A space has herdr-app's avatar: an 18-point rounded square in the space's colour with the first letter of its
name (upper-cased; `?` for no name; the name is the space's own, else its folder's, as in herdr-app). Rules, from
herdr-app's `defaults/mods/spaces/main.js` (the picker draws the same):

- A colour is **kept per space id**, never derived from it: one of six hues (herdr-app's names `ansi6 ansi3 ansi4 ansi5
  ansi2 ansi1`, teal, orange, blue, purple, green, pink) or a picked `#rrggbb`. A space seen without one gets the hue the
  fewest spaces use, once (the first in that order on a tie), spaces taken in the order of the layout; the entry of a
  space that no longer exists is dropped. Closing, adding or renaming a space moves no other colour. A space named `~` (the
  home folder) gets none and shows the first hue.
- herdr-app keeps its colours in its own folder (`shared.json`, key `space.colors`; `$HERDR_APP_HOME`, else
  `~/.config/herdr-app`). rundr keeps its own in `$RUNDR_HOME/space-colors.json` (same shape) and takes herdr-app's colour for every
  space it names, reading its file (never writing it) when it changes; so on one machine the same space is the same
  colour in both. A space herdr-app has not coloured yet is coloured by rundr with the same rule over what rundr
  has, and follows herdr-app's colour once it has one: until then the two may differ, as two herdr-app installs would.
- rundr's letter is dark ink (the kit's black), not herdr-app's white: white on the hues is 2.8 to 3.4:1; the dark letter is
  6.2 to 7.5:1 (the table is in `docs/design-system.md`).

Where it is: in front of **each project header** (the space the project is named after: its colour, and the first letter of the
name the header shows), and in front of each **space that is an entry of its own**: the spaces outside any repository, a remote
machine's, and every row of the flat urgency view and the plain list. The rows under a header carry the branch icon instead (the
header's avatar stands for the project; repeating it on its rows would show one square per row for the same project). A project with
no space open has an avatar of its own: the first letter of the name its header shows and one of the same six
hues, chosen from the repository's id (below); once a space is open for it, that space's colour takes over. In the flat urgency
view, which has no headers, a work item whose worktree is not open as a space has an avatar too: its project's colour and the
first letter of its own name (its branch). Sub-agent rows and a space's further
agents have no avatar. The rail keeps herdr-app's numbers: they are the Alt+1…9 places, and a square with a number and a mark does
not fit a 52-point cell in line.

**The hue of a project with no space** is `PALETTE[low32(FNV-1a-64(id)) mod 6]` (`tree::tone`; the low 32 bits of the 64-bit FNV-1a
of the project's id, which is the repository's canonical common git directory: the identity the header's key and the lead's
folder are made from, never the display name): naming a space later, renaming it, or another project with the same
name moves nothing. It is a pure function of that path text (no random seed, no per-run state), so it is the same on every build,
every restart and every machine for the same repository path. It is kept nowhere: `space-colors.json` and herdr-app's file are
per space id and are not written for it.

## Testing

Never run against your own core. Use an isolated core session and a scratch home:

```sh
export HC_SESSION=rundr-mine RUNDR_HOME=$(mktemp -d)
cargo run -p rundr
hc server stop      # with the same HC_SESSION, when done
```

`RUNDR_NO_SOUND=1` and `RUNDR_NO_NOTIFY=1` silence alerts. rune's headless tooling drives the app
with scripted input and writes a PNG or element tree, against the same session core:

```sh
target/debug/rundr --script events.json --snap out.png --tree out.json --size 1280x800 --at 4
```

Scripts can tap by element key (`divider-<container>-0`, `header-<pane>`, `sidebar-resize`),
drag, answer menus (`menu-pick`) and type.

`RUNDR_TRAFFIC_LIGHTS=1` lays a run out as macOS's window does (room for the traffic lights; the rail 80 points wide) on a machine that has none, and
`--chrome` then paints them where macOS puts them and lists any element within 4 points of them:
`RUNDR_TRAFFIC_LIGHTS=1 target/debug/rundr --scene projects --chrome --snap out.png --size 1280x800 --scale 2 --at 2`.
It changes nothing in a window that really has the lights.

`RUNDR_TERM_SMOOTHING=auto|on|off` sets the terminals' text smoothing in a scene (a scene ignores `settings.json`; see above):
`RUNDR_TERM_SMOOTHING=off target/debug/rundr --scene pane --snap plain.png --size 1280x800 --scale 1 --at 2`.

### Scenes and golden snapshots

`--scene NAME` starts the window from a synthetic state instead of a core (`--list-scenes` names
them): `empty`, `pane`, `split`, `palette`, `toast`, `toasts`, `needs-you`, `confirm`, `peek`,
`review` (two projects, each with a lead, and work in every state, with the Review section in the sidebar)
`board` (the same under the review board, one lead's agent ended; Ctrl+1 … Ctrl+6 change the work as the forge would, for
scripted renders: a draft goes into review, comments are answered, comments arrive, a ready request is merged, the lead
starts an item, a request is closed), `review-item` (a work item's change: patch texts with several files, a rename, a binary file, a deleted file, threads on lines, on none and an outdated one; `-split`, `-note` with lines selected and a note written, `-norequest`, `-error` for a failed fetch, `-empty`, `-missing`, `-files` with 200 changed files and `-huge` with a 30,000-line diff; Ctrl+1 / Ctrl+2 make the request ready or give it comments again), `memory`, `project-settings` (none of them runs `git`, `gh` or `glab`, meets the core or writes a file), `board-one` (one project) and `board-many` (four projects, thirty items with long
branch names), `projects` (four projects with long names and branches, work items with and without an open space; `rail` is the same with the sidebar folded to its rail), `avatars` (nine
spaces outside any repository: the six hues, the first again, a Japanese name, an accented one, `ß`, and the home folder's `~`), `names` (how a project gets its name: by its main checkout's space, by a worktree's alone, by its folder, two called `Billing`, a lead folder with no space, two outside spaces) and `trees` (the sidebar with two repositories of one name).
They live in `app/src/scenes.rs` and depend on no core, hostname or shell prompt, so scripts can
run on top of them:

```sh
target/debug/rundr --scene split --theme light --snap out.png --size 1280x800 --at 2
```

The golden tests draw each scene headless in light and dark and compare it with the PNG in
`app/tests/golden/`, allowing 12 levels per channel on up to 200 pixels. A scene's terminals use IBM Plex Mono (shipped
with the app, so a family named `IBM Plex Mono` in `settings.json` works too). They run on macOS,
where the goldens are made, and skip elsewhere.

```sh
cargo test -p rundr --test golden                          # compare
RUNDR_UPDATE_GOLDENS=1 cargo test -p rundr --test golden   # rewrite after an intended change
```

`app/tests/scripted.rs` drives a scene with a `--script` and reads the `--tree` dump back (pressing a
toast dismisses it and focuses its agent; the Review section's order, going to a worker, the lead's
key, the board's lanes and detail, merging asking first).

`app/tests/motion.rs` checks motion the same way: frames at fixed times after a scripted split,
zoom, keep-as-tab or sort (a scene's split starts a terminal that is a name only), the number of
times a terminal's grid changes size, that the window goes back to drawing nothing, and Reduce
Motion (`RUNDR_REDUCE_MOTION=1`). It includes a work item's token travelling the line between stations on the review board (the spark's pixels on the line
between two labels), the fix loop travelled out on its left and back on its right, the news travelling back to the lead,
and the window settling afterwards.

A failing scene writes its render to the temporary folder and names it in the failure. See
[docs/design-system.md](docs/design-system.md) for what the surfaces are built from and the rules
a UI change follows.
