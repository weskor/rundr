# The guide

What rundr does, part by part, and what to do when something does not work. New here? Read [Getting started](#getting-started) and look the rest up when you need it.

| Part | Sections |
|---|---|
| The window | [Getting started](#getting-started) · [The sidebar](#the-sidebar) · [Tabs and panes](#tabs-and-panes) · [Working in a terminal](#working-in-a-terminal) · [The side panel](#the-side-panel) |
| Reading a change | [The Changes view](#the-changes-view) · [Review](#review) · [Notes and asking the agent](#notes-and-asking-the-agent) · [The Overview](#the-overview) · [The Walkthrough](#the-walkthrough) |
| More | [The Files pane](#the-files-pane) · [The agent panel](#the-agent-panel) · [The Repositories page](#the-repositories-page) · [New worktree](#new-worktree) · [Open in](#open-in) · [Automations](#automations) · [Tools](#tools) |
| Making it yours | [The command palette](#the-command-palette) · [Settings](#settings) · [Notifications](#notifications) · [Updates](#updates) |
| Look it up | [Keyboard shortcuts](#keyboard-shortcuts) · [Where your files are](#where-your-files-are) · [What leaves your computer](#what-leaves-your-computer) · [When something does not work](#when-something-does-not-work) |

Shortcuts are written for Linux, with the Mac's after them: Ctrl+Shift+P (⌘⇧P).

## Getting started

**What you need**

| Program | What for |
|---|---|
| herdr-core (`hc`) | needed: it runs your terminals. rundr starts it when it is not running, and offers to install it when you do not have it |
| git | needed for changes and worktrees |
| `gh` (GitHub) or `glab` (GitLab), signed in | optional: pull and merge requests |
| Claude Code or omp, signed in with a subscription | optional: walkthroughs |

**The words**

| Word | What it is |
|---|---|
| space | a workspace, usually one folder: its tabs, its agents and its changes |
| tab | one screen of a space, with one or more panes |
| pane | one terminal in a tab |
| agent | a coding agent that runs in a terminal, such as Claude Code or Codex |
| request | a pull request (GitHub) or a merge request (GitLab) |

**A first round**

1. Press the `+` beside **Spaces**, or Ctrl+Shift+N (⌘N). The new space starts in the folder of the terminal you were in.
2. Go to your project's folder in the terminal and start your agent.
3. The agent appears under **Agents** in the sidebar. It moves to **Needs you** when it asks something, and to **Done** when it has finished.
4. Press Ctrl+Shift+D (⌘⇧R) to read what it changed.

Closing the window ends nothing: your terminals and agents keep running, and the next launch shows them again.

## The sidebar

Spaces are at the top, agents below, and a footer with the pages. Ctrl+Shift+B (⌘B) folds the sidebar to a narrow rail and opens it again. Drag its edge to change the width.

### Spaces

A row has the space's avatar, its name and one mark:

| Mark | Meaning |
|---|---|
| red dot, spinner, dot | an agent there needs you, is working, or is done |
| clock | an automation holds a message for you |
| `↑3`, `↓2` | commits ahead of or behind the branch's remote copy |

The tooltip has the rest, such as the folder and the branch. A Changes button appears when you point at the row; its tooltip says how many files you have viewed.

**The second line** is the open request of the space's branch, such as `#12 in review` or `!565 checks failing`. Press it to open the [Overview](#the-overview). What an automation did there, and you have not looked at yet, shows as a bolt; press it to see what it did.

| Sign | The request |
|---|---|
| dashed ring | is a draft |
| ring with a dot | is in review |
| half-filled ring | has checks running |
| green check | is approved |
| red cross | needs work: failing checks, conflicts or requested changes |

**What you can do**

- Double press a name to rename the space. Right-click a row for everything else.
- **Worktrees** stand under the space of their main checkout. `←` and `→` on the row fold and show them. Folded, their number is after the name (`2 ›`).
- **Folders** keep spaces together. Make one with **Move › New folder…** in a space's menu, or drag a space onto a folder. Removing a folder keeps its spaces.
- Drag a row to reorder. A space and its worktrees move together.

**Machines.** **Add machine** in the footer adds a computer you reach over ssh: pick a host from `~/.ssh/config`, or type how ssh reaches it. If it asks something first, such as a password, a terminal opens for you to answer. With more than one machine, each has its own heading. Changes, Files, worktrees and "Open in" work for spaces on this computer only.

### Space avatars

A space's avatar is a coloured square with the first letter of its name. The colour is given once and stays when you rename, add or close spaces. There are six colours, and a new space gets the one used least.

If you also use herdr-app, a space it has coloured has the same colour in rundr. rundr reads herdr-app's file and never writes it.

### Agents

Agents are grouped by what they are doing: **Needs you**, **Done**, **Working**, **Idle**. The button beside the heading groups them by space instead.

- Press a row to go to that terminal. Alt+Down and Alt+Up (⌘] and ⌘[) go through the agents.
- The small arrow at a row's end shows its last activity and its sub-agents. Press a sub-agent to peek at its terminal.
- The right-click menu has **Peek**, **Open changes**, **Pin to the top** and **End terminal**. A sub-agent has **Keep as tab**.

### The footer

**Repositories** (with the number of requests that wait for you), **Automations**, **Settings** and **Add machine**. A row **Update rundr** appears above them when a new version is ready.

## Tabs and panes

- **Tabs.** `+` or Ctrl+Shift+T (⌘T) makes one. A tab shows the name you gave it, else what its program says it is doing. Double press to rename. **Put away** in its menu hides a tab that keeps running; it comes back when an agent in it needs you.
- **Panes.** Split right with Ctrl+Shift+O (⌘D) and down with Ctrl+Shift+E (⌘⇧D). Drag the line between two panes to resize them. **Zoom pane** shows one alone.
- **Drag** a tab along the strip, onto a pane or onto another space. Drag a pane's header onto another pane to put it beside or swap them, or onto the strip to make it a tab. Escape puts everything back. No move ends a terminal.
- **Floating pane.** Ctrl+Shift+I (⌘⇧I) lifts a pane into a card above the others, and it stays there in every tab of the space. It can be moved, resized, made small and docked again. One pane floats in a space.
- **Back and forward** go through the places you were: Ctrl+Alt+Left and Right (⌘Ctrl+Left and Right).

**Closed something by mistake?** A closed pane, tab or space keeps running for 10 seconds. Press **Undo** in the notice, or Ctrl+Alt+Z (⌘⇧T), and it comes back as it was. Settings › Terminal › "Keep closed terminals for" changes the time or turns it off. After it the terminals end, agents too.

**A narrow window** shows one pane at a time, with a row of chips to switch, and the sidebar becomes a drawer. Widen it and everything is back.

**A new terminal** that is slow to start keeps what you type for 2 seconds. After that it says "Still starting…" and drops the keys, so nothing is typed later by surprise.

## Working in a terminal

- **Copy and paste**: Ctrl+Shift+C and Ctrl+Shift+V (⌘C and ⌘V), or the right-click menu.
- **Pictures**: paste one from the clipboard, and rundr saves it to a file and pastes the path, which an agent can read.
- **Find**: Ctrl+Shift+F, or "Find in terminal" in the palette. Enter goes to the older match, Shift+Enter to the newer.
- **Jump between prompts**: Ctrl+Shift+Up and Down. Your shell must mark its prompts (OSC 133); rundr says so when it does not.
- **Ports**: when a program in the terminal listens on a port, the pane's header shows it, such as `localhost:5173`. Press it to open your browser. This does not work for terminals on other machines or for programs in a container.

On a Mac, find and prompt jumps have no key until you [give them one](#change-a-shortcut).

### Safe pasting

rundr asks before a paste that could run commands by itself: several lines, or control characters, into a program that does not handle pastes as one piece. The question shows the text. One line is pasted without its line break, so it never runs by itself. Settings › Terminal › "Ask before pasting commands" turns the question off.

### Links and paths

Hold Ctrl (⌘) and click.

| What you click | What happens |
|---|---|
| a web address | opens in your browser. When the text and the real address differ, rundr asks and shows both |
| a mail or editor link | asks first |
| any other kind of address | is not opened |
| a path, also with a line such as `src/main.rs:42` | opens beside the terminal, in Review when the file is part of the change, else in Files. With Shift it opens in your editor |
| a path outside the space's folder | asks first |

Nothing you click is ever run. Paths on another machine are not links.

## The side panel

Changes, Files and what an agent shows you open beside the terminals. Each space remembers its own panel.

| To | Do |
|---|---|
| open or close it | press the button at the right end of the titlebar |
| open Changes | Ctrl+Shift+D (⌘⇧R) |
| open another panel | press `+` in the panel's strip |
| move the keyboard between terminal and panel | Ctrl+Shift+L (⌘⇧L). Escape goes back to the terminal and leaves the panel open |
| give it the whole window | Ctrl+Shift+Enter (⌘⌥Enter), or a double press on the strip. The terminals keep running behind it |
| change its width | drag the line between; a double press resets it |

In a window that is too narrow for both, the panel opens over the terminals.

## The Changes view

Read what an agent changed, beside the terminal it works in. It has three modes: **Review** (`1`), **Walkthrough** (`2`) and **Overview** (`3`). `?` shows all keys, and `q` or Escape steps back.

**What you see** is the committed work of your branch, compared with the branch it will merge into: the one its upstream names, else the repository's default branch. On the default branch itself you see your unpushed commits. To compare with another branch, choose **Compare against…** in the `⋯` menu.

rundr never writes to your repository to show you this.

### Review

Move with `j` and `k`, go to the next hunk with `] c` and the next file with `]`. `/` searches the diff, and `space g` the whole repository. `ctrl-p` jumps to a file.

**Choose what to read** with `space c`:

| Source | What it shows |
|---|---|
| All changes | every commit of the branch together |
| one commit | that commit alone |
| Uncommitted changes | what is on disk and not committed yet. It follows the disk by itself |
| Since the agent last stopped, Since my last look, Since your note | what differs in the working tree from that moment. It says what changed, not who changed it |

The "Since" sources need copies that rundr keeps in its own folder. Turn them off in Settings › Changes › "Remember the working tree for Since".

**Change how it looks** under **Diff options** in the `⋯` menu:

| Option | Key |
|---|---|
| Hide whitespace changes | `space w` |
| Hide test files | `space h` |
| Wrap lines | `space l` |
| Show discussion | `space d` |
| Unified or Split | `space v` |

Hidden test files and whitespace never change your notes or what you have read. Split needs a wide panel; when there is no room you get the unified view.

**The file tree** (`space t`) narrows by name, or by kind with the funnel. Narrowing the tree does not narrow the diff.

### What you have read

- A line counts as **seen** when it was on screen for a moment while you moved through the diff. Its bar becomes dimmer.
- A file is **viewed** only when you say so: tick its box or press `M`. When it changes later, it says **Updated** and is no longer viewed.
- Lock files, deleted files and binary files do not count.
- `space e` shows a summary, and each row goes to what is left.

**When the branch gets new commits**, a notice offers **Refresh**. rundr does not refresh while you read. Your notes stay, and so do the marks on hunks that did not change.

A small warning sign beside a figure means something is left out; its tooltip says what.

### Kinds of file

Each file is source, tests, generated, docs or config. "Hide test files", the tree's funnel and the Overview use this. The first rule that fits wins:

| Kind | Which files |
|---|---|
| your own rules | Settings › Changes › "Your own rules for kinds" |
| generated | lock files, `*.min.js`, `*.min.css`, `*.snap`, `*.pb.go`, `*_pb2.py`, `*.g.dart`, `*.generated.*`; everything in `dist`, `build`, `vendor`, `node_modules` or `target`; files git marks `linguist-generated` |
| tests | folders such as `test`, `tests`, `spec`, `e2e`, `fixtures`; names such as `*_test.*`, `*.test.*`, `*.spec.*`, `test_*.py` |
| docs | `*.md`, `*.mdx`, `*.rst`, `README*`, `LICENSE*`, `CHANGELOG*`, folders such as `docs` |
| config | dotfiles, CI folders, `Dockerfile*`, `Makefile`, and TOML, YAML and JSON files |
| source | everything else |

In your own rules, a pattern without `/` matches a name in any folder, and one with `/` the whole path. `*` stays in one folder, `**` crosses folders, and a `/` at the end means everything below. You can have 64 rules.

### Notes and asking the agent

**Write a note**: put the cursor on a line, or select lines with `V`, and press `c`. `C` is about the whole hunk. Ctrl+Enter (⌘Enter) saves it. `e` edits, `d d` deletes, and `space n` lists your notes. Notes stay on your computer until you send them.

**Send your notes**: the button in the notes list sends every note not sent yet, as one message. It says where they go, such as "Send to Claude Code". With no agent in the space it says **Copy notes**.

**Ask about lines**: press `a`, type your question and send. The agent gets the file's path, the line numbers and your question, not the code itself.

- With several agents in the space you choose one. **Always use this agent for this workspace** remembers it.
- When the agent is working, **Send when it's idle** queues the message, and it goes when the agent is at rest. **Send now** does not wait. The queue shows in the terminal's header; **Show** lets you edit, reorder and remove messages.
- When the agent is asking something, your message is **not** sent, because it could answer the question for you. You can copy it instead.

**What came of it** stands under the note, for example "Answered 3m ago · 2 files changed since your note". **Show changes** shows what differs since you sent it. "Answered" means the agent's turn ended; "rundr cannot tell" means the agent does not report what it is doing.

### The Overview

One page about the change: the request and who reviews it, what needs you, the checks, the discussion and description, the commits, the files by kind, and what came of the notes you sent. It works without a request too.

- `o` opens the request in your browser, only at an `https` address of the repository's own host.
- **Refresh request** in the `⋯` menu reads the request again.
- Pictures in a description are not loaded; you see their text and address.

### The request's discussion

Review threads from GitHub or GitLab show as cards under their lines, in Review and in Read, and in a list in the Overview. They are read-only: answer them on the forge. `] d` and `[ d` go from thread to thread. A thread about code that has changed since is called outdated and is only in the Overview.

### The Walkthrough

A model orders the change into 3 to 6 steps, explains each one and draws how the parts fit.

| Layout | What it is |
|---|---|
| **Read** | a page for each step: the text, the diagram ("Map") and the code |
| **Play** | the explanation plays beside the code; on a Mac it can be spoken |

`l` and `h` go to the next and previous step, `space p` switches the layout, `p` plays or pauses, `space u` mutes. An eye marks a step you should read closely. **The rest** lists the files that no step is about. A step counts as done when you went to it yourself and stayed; one that only played does not.

**Make one**

1. Open the Walkthrough and press **Generate walkthrough**. The page says which model will be used.
2. Wait, or press **Stop**. You can go on working.
3. When the answer does not pass rundr's checks twice, you get a short summary instead.

rundr makes a walkthrough only when you press that button. **Regenerate walkthrough…** in the `⋯` menu asks first, and replaces the old one only when the new one is good. After new commits the old walkthrough stays, and says which parts still fit.

**Which model**: Settings › Walkthrough.

- **Auto** tries your default in omp, then the first omp provider you are logged in to, then Claude Code.
- rundr uses your subscription login and never an API key it finds. A provider you set up yourself in omp uses the credential you gave it there. If that needs an environment variable, name it under "Environment for custom providers".
- The model gets no tools: it cannot read files, run commands or use the network. rundr checks this first, and sends nothing when it cannot be sure.

**Your instructions**, at most 2000 characters, say what to stress and in what order. Write them in Settings for every repository, or under **Walkthrough instructions…** in the `⋯` menu for one. rundr never takes instructions from the repository itself.

[What leaves your computer](#what-leaves-your-computer) says what the model gets. To make walkthroughs from a script, see [`rundr explain`](walkthrough-files.md#the-command).

### Diagrams

A `mermaid` block in a walkthrough, a request's description, a Markdown file or an agent's page is drawn as a picture. Drag to move it, Ctrl+wheel or pinch to zoom, and copy its source with the button. A block over 20 KB, or after the sixth in one text, stays code with a line that says why.

## The Files pane

Browse and read the space's files: `+` in the side panel's strip, **Open files** in the space's menu, or the palette. **It only reads.** To change a file, open it in your editor.

- **Tree.** Files that git ignores and dotfiles are hidden; the funnel shows them. Letters at the end of a row are git's: `M` changed, `A` added, `D` deleted, `R` renamed, `U` untracked.
- **Tabs.** One press opens a file in a preview tab (in italics), which the next file replaces. A double press keeps it.
- **Preview.** Markdown, SVG, CSV and TSV have a Source | Preview switch. Pictures can be zoomed.
- **Ask.** Select lines with `V` or by their numbers and press `a`, as in Review.
- **Changes on disk.** A file that changes while you read far down says "Changed on disk" and offers **Reload**.

| Limit | |
|---|---|
| text file | 2 MiB; for a larger one you get a button to open it in your editor |
| picture | 16 MiB |
| table | the first 1,000 rows |
| a link in the folder that points outside it | asks before it opens |

| Key | Does |
|---|---|
| `j` `k`, `g g` `G`, `ctrl-d` `ctrl-u` | move |
| `Enter`, `l`, `h` | open; open and close a folder |
| `/`, `n`, `N` | find in the file, or filter the tree |
| `]` `[` | next and previous tab |
| `space f` or `ctrl-p` | go to a file |
| `space t`, `space o` | show the tree; move the keys to it and back |
| `space l` | wrap lines |
| `z R` `z M` | open and close all folders |

**Search in files**, Ctrl+Shift+G (⌘⇧G), searches the text of every file in the space's folder. Switches turn on matching case, whole words and regular expressions. Enter opens the file at the line. It leaves out what `.gitignore` names, and stops at 2,000 matches or 20 seconds.

## The agent panel

An agent can show you a page, or ask you something with buttons, a list or a text field, beside its terminal instead of in it. A dot on the panel's button and on the **Agent** tab says there is something new. The panel never opens by itself and never takes the keyboard from you.

- Your answer goes to the agent when you press a button or **Send**.
- The head names the agent. Its cross clears what it shows.
- An agent cannot run code in the window. rundr draws the page from a fixed set of parts.

Agents learn this from a skill that rundr carries. Settings › Terminal › "rundr's skills for agents" decides who is told:

| Choice | What it does |
|---|---|
| Off | agents are told nothing |
| Agents rundr starts (the default) | an agent started from rundr gets a short note; nothing is written outside rundr |
| Install for my agents | also writes the skills into your agents' own folders. rundr changes only files it wrote |

`rundr skill status` shows what is installed where, and `rundr skill uninstall` removes it. More: [skills](skills.md), and [the agent panel](agent-panel.md) for writing pages.

## The Repositories page

**Repositories** in the sidebar's footer lists the open requests of every repository you have a space for.

- **Needs you** is first: reviews asked of you, and your own requests with failing checks, conflicts or requested changes.
- Each repository has a card with the rest. Drafts and requests made by bots are folded, and so is what was merged in the last three days. Repositories with nothing open are named in one line at the end.
- **Review** makes a worktree of the request's branch, opens it as a space and shows the change. When you have a space for that branch already, the button says **Open**.
- **Summarise merged** asks a small model for a sentence or two about what was merged. It runs only when you press it.

Review never deletes, resets or pushes anything. A branch where you have commits of your own stays as it is, and rundr says so.

The page reads through `gh` and `glab`, so you need to be signed in there. It was written for both forges, but GitLab support has not been tried against a real GitLab.

## New worktree

A worktree is a second folder of the same repository, on another branch, so two agents do not get in each other's way.

1. Right-click a space and choose **New worktree…**.
2. Choose **New branch** or **Existing branch**. A new one starts from your current commit unless you choose another start.
3. Check the folder. By default it is `~/.herdr/worktrees/<repository>/<branch>`.
4. Press **Create worktree**. With "Open as a new space" on, the space appears under its repository.

Your own checkout is not touched. Uncommitted changes stay where they are, and are not in the new worktree. rundr says why when it cannot make one, for example because the branch is checked out somewhere else.

## Open in

Right-click a space, a tab, a terminal, a file or a line of a diff to open it in your editor or show it in the file manager. A file opens at its line.

rundr finds VS Code, Cursor, Zed and Sublime Text, and on a Mac also TextMate, Antigravity, Xcode and Android Studio (without the line for those four). Choose one in Settings › Terminal › "Open in", or give your own command there:

```text
my-editor --line {line} {path}
```

`{path}` is required. The command is run as it is, without a shell.

## Automations

An automation does something when something happens: a pipeline fails, a review comes in, an agent stops, or it is nine o'clock. Open the page from the sidebar's footer or with Ctrl+Shift+A (⌘⇧A).

**Make one.** **New automation** asks an agent of the space to write it from your words. **Set up by hand** opens the editor. There are examples to start from, all switched off.

| Part | Choices |
|---|---|
| When | an event of a request, an agent or git; a timer (once, every so often, or a cron line); or only when you run it |
| What | send a message to an agent, run a small script, run a fixed command, or show a notification |
| Where | an agent in the space, or a fresh agent in a new tab each time |
| How | **Hold for me** or **Send** |

**Hold for me or Send**

- **Hold for me** sends nothing. The message waits in the agent's terminal header and on the page until you press Send, Edit or Discard. It is dropped after 24 hours, unless you change that in Settings.
- **Send** gives the message to the agent when it is idle, and the agent acts on it without you. rundr never chooses this for you.

rundr does not send while the agent works, asks something, shows a password prompt or a list of choices, or does not report what it is doing. The message waits, and the page says why. After 10 minutes the automation pauses itself and keeps the event for when you resume it. A space gets at most one such message a minute.

**Try it** and **Test** show what would be sent, and send nothing. **Run now** is a real run. **Activity** lists what was done, with the exact text.

**They run without the window.** A small process of rundr's keeps them going after you quit. Settings › Automations turns that off, and "Run automations" there stops all of them. Your computer must be on. A timer that was missed runs once, later.

**What keeps you safe**

- An automation that an agent made arrives **paused**. Only you can turn it on, unless you allow otherwise in Settings.
- Commands are off until you turn on "Allow shell actions in automations", and then you approve each exact command once.
- What someone wrote in a comment reaches your agent only when their login is on your list under "Comment authors". Everyone else's is only a reference.
- These protect you from an agent's mistakes. They cannot stop a hostile program that runs as you.

**A message to an agent is an instruction to it.** Job names and logins come from other people, so think before you choose Send.

An automation that fails three times in a row pauses and says why. **Fix with agent** asks an agent to look at it.

Fields for messages, scripts with [examples](automations.md#script-examples), and the command line (`rundr automations`, `rundr automation`) are in [Automations](automations.md).

## Tools

### Tips

rundr shows at most one tip a day, the first after an hour of use. "Don't show tips" on the card turns them off.

### Dictation

Hold Ctrl+Shift+M (⌘⇧M) and talk; the words go where your cursor is. It is off until you turn it on in Settings › Terminal. It needs Hex, a separate program that turns speech into text. rundr does not install or start it. The microphone is on only while it listens, and the terminal's header then says "Recording…". Escape throws the recording away.

### Rewind

For reporting a glitch in the window. It is off until you turn on Settings › Developer › "Frame rewind". Ctrl+Alt+Shift+R (⌘⌥⇧R) then freezes the last minute so you can see what moved. **Save** writes a folder; **Send** also gives its path to your agent. It holds positions and names of parts of the window, which can include names of files and spaces, but no pictures and no terminal text.

## The command palette

Ctrl+Shift+P (⌘⇧P) finds every command, space, tab, agent and setting. Before you type it shows the agents that need you and what you used last.

On a command, Ctrl+Enter (⌘Enter) records a new shortcut for it, and Ctrl+Shift+Enter takes its first one away.

## Settings

Open them with Ctrl+, (⌘,) or from the sidebar's footer. A change works at once. The search finds a setting in any section. Most are also in `settings.json`, under the name in the last column; you can edit that file while rundr runs. A value that is too large or too small is brought back into its range.

### Appearance

| Setting | Default | In `settings.json` |
|---|---|---|
| Colour theme: 47 themes, and System, Light or Dark | System | `color_theme`, `theme` |
| Code colours: Pierre's, or the theme's | Pierre's | `code_colors` |
| Accent: the theme's, or one of eight | the theme's | `accent` |
| Zoom, 50% to 300% | 100% | `zoom` |
| Reduce motion | as the system | `reduce_motion` |
| Coloured file icons | on | `coloured_file_icons` |
| Code font, for code outside terminals | OpenMono | `code_font` |
| Text rendering | chosen for you | `text_renderer` |
| Terminal font | the system's monospace | `font` |
| Terminal font size, 8 to 36 | 13 | `font_size` |

### Terminal

| Setting | Default | In `settings.json` |
|---|---|---|
| Colours: the theme's, or a scheme imported from Ghostty or iTerm2 | the theme's | `terminal_colors` |
| Padding, across and down | 12 and 8 | `terminal_padding` |
| Background opacity | 100% | `terminal_opacity` |
| Minimum contrast | off | `minimum_contrast` |
| Text smoothing: Auto, On, Off | Auto, which follows Text rendering | `terminal_smoothing` |
| Line height: Comfortable, Compact, Tight | Comfortable | `terminal_line_height` |
| Ask before pasting commands | on | `terminal_paste_warning` |
| Keep closed terminals for: Off, 10 s, 30 s, 1 min | 10 s | `terminal_keep_closed` |
| Open in, and your own command | found for you | `open_in`, `open_in_custom` |
| rundr's skills for agents | agents rundr starts | `agent_skills` |
| Dictation | off | `dictation` |
| Longest recording, 30 to 600 seconds | 120 | `dictation_max_secs` |

An imported colour scheme is copied, so it keeps working when the original moves.

### Changes and Files

| Setting | Default | In `settings.json` |
|---|---|---|
| Layout: Unified or Split | Unified | `change_layout` |
| Wrap long lines in a diff | on | `change_wrap_lines` |
| Hide whitespace changes | off | `change_hide_whitespace` |
| Hide test files | off | `change_hide_tests` |
| Show the request's discussion | on | `change_discussion` |
| Remember the working tree for Since | on | `change_snapshots` |
| Your own rules for kinds | none | `change_kinds` |
| Walkthrough layout: Read or Play | Read | `walk_layout` |
| Open the Map in Read | on | `walk_map` |
| Files: show ignored files, show dotfiles | off | `files_show_ignored`, `files_show_hidden` |
| Files: open files in a preview tab | on | `files_preview` |
| Files: wrap long lines | off | `files_wrap` |

### Requests and Walkthrough

| Setting | Default | In `settings.json` |
|---|---|---|
| Watch requests | on | `watch_requests` |
| Provider and model | Auto | `explain_cli`, `explain_model` |
| Environment for custom providers | none | `explain_env` |
| Instructions | none | `explain_instructions` |
| Rich blocks in walkthroughs: a step may end with a card or a list | off | `walk_rich_blocks` |
| Speak narration (Mac) | on | `speak_narration` |
| Narration voice (Mac) | the system's | `narration_voice` |

### Automations

"Keep automations running when rundr is closed" is `keep_automations` in `settings.json`. The others are kept with your automations.

| Setting | Default |
|---|---|
| Run automations | on |
| Catch up missed timers on start | on |
| Keep automations running when rundr is closed | on |
| Default mode | Hold for me |
| Held messages expire after: 1 or 4 hours, 1, 3 or 7 days | 1 day |
| History size: 50, 200, 500 or 1000 runs a space | 200 |
| Agent tabs per space: 1, 2, 3, 5 or 8 | 3 |
| Comment authors | no one |
| Allow shell actions in automations | off |
| Let agents activate their own automations | off |

### The other sections

- **Notifications**: see [below](#notifications). "Show tips" is there too (`tips`, on).
- **Shortcuts**: every command and its keys.
- **Machines**: the computers rundr knows, and **Add a machine**.
- **Updates**: the version, and "Check for updates automatically" (`check_updates`, on).
- **Developer**: "Frame rewind" (`dev_rewind`, off).

### Change a shortcut

1. Open Settings › Shortcuts and find the command.
2. Press its keys, then the new ones. Escape cancels, Backspace takes a key away.
3. When another command has the key, rundr names it and asks.

A command can be reset alone, or all with **Reset all**, which keeps your old file. A few commands can have no key, because one stroke must not start them: generating a walkthrough is one.

## Notifications

Settings › Notifications has one switch for all notifications and one for all sounds, and a switch and a **Test** button for each kind:

- an agent needs you, or has finished (these two have a sound);
- a request's checks failed or passed, a new comment, a review, conflicts, merged or closed;
- an automation sent or holds a message, has a notice for you, or paused.

Press a notification to go to what it is about. Your own comments and reviews are not told.

## Updates

rundr looks for a new version soon after it starts and every four hours, and downloads it in the background. Nothing is installed until you say so. Press **Update rundr** in the sidebar, read what is new, and choose **Restart and update** or **Later**. Your terminals and agents keep running.

- Every update is signed, and one without rundr's signature is refused.
- When the new version does not start, the old one comes back, and Settings › Updates says so.
- A version you built yourself does not update itself. On Linux, one that was only unpacked needs `rundr --install-linux`. On a Mac, rundr must be in Applications.
- To remove rundr on Linux, run `rundr --uninstall-linux`. Your settings stay.

## Keyboard shortcuts

These are the defaults. Ctrl+Shift+/ (⌘/) shows them in the window with your own changes.

### The window

| Action | Linux | Mac |
|---|---|---|
| Command palette | Ctrl+Shift+P | ⌘⇧P |
| Settings | Ctrl+, | ⌘, |
| Keyboard shortcuts | Ctrl+Shift+/ | ⌘/ |
| New space, new tab | Ctrl+Shift+N, Ctrl+Shift+T | ⌘N, ⌘T |
| Close tab, close pane | Ctrl+Shift+W, Ctrl+Shift+X | ⌘W, ⌘⇧W |
| Reopen what you closed | Ctrl+Alt+Z | ⌘⇧T |
| Split right, down | Ctrl+Shift+O, Ctrl+Shift+E | ⌘D, ⌘⇧D |
| Zoom pane, float pane | Ctrl+Shift+Z, Ctrl+Shift+I | ⌘⇧Enter, ⌘⇧I |
| Go to a pane | Alt+H J K L, Alt+Left and Right | ⌘⌥ and an arrow |
| Swap a pane | Alt+Shift+H J K L | ⌘⌥⇧ and an arrow |
| Tab 1 to 9 | Ctrl+1 to 9 | ⌘1 to 9 |
| Next, previous tab | Ctrl+Tab, Ctrl+Shift+Tab | the same, or ⌘⇧], ⌘⇧[ |
| Space 1 to 9 | Alt+1 to 9 | Ctrl+1 to 9 |
| Next, previous space | Ctrl+Shift+PageDown, PageUp | ⌘⌥], ⌘⌥[ |
| Move the space up, down | Ctrl+Alt+Up, Down | ⌘Ctrl+Up, Down |
| Next, previous agent | Alt+Down, Alt+Up | ⌘], ⌘[ |
| Back, forward | Ctrl+Alt+Left, Right | ⌘Ctrl+Left, Right |
| Rename tab, space | F2, Shift+F2 | the same |
| Fold the sidebar | Ctrl+Shift+B | ⌘B |
| Open changes | Ctrl+Shift+D | ⌘⇧R |
| Between terminal and side panel | Ctrl+Shift+L | ⌘⇧L |
| Maximise the side panel | Ctrl+Shift+Enter | ⌘⌥Enter |
| Automations | Ctrl+Shift+A | ⌘⇧A |
| Search in files | Ctrl+Shift+G | ⌘⇧G |
| Dictate | Ctrl+Shift+M | ⌘⇧M |
| Next, previous part of the window | Ctrl+F6, Ctrl+Shift+F6 | ⌘F6, ⌘⇧F6 |
| Zoom in, out, reset | Ctrl+=, Ctrl+-, Ctrl+0 | ⌘=, ⌘-, ⌘0 |
| Copy, paste in a terminal | Ctrl+Shift+C, Ctrl+Shift+V | ⌘C, ⌘V |
| Find in terminal | Ctrl+Shift+F | none |
| Previous, next prompt | Ctrl+Shift+Up, Down | none |
| Quit | none | ⌘Q |

### The Changes view's keys

Press these one after the other: `space c` is Space, then `c`.

| Key | In | Does |
|---|---|---|
| `1` `2` `3` | everywhere | Review, Walkthrough, Overview |
| `j` `k`, `ctrl-d` `ctrl-u` | everywhere | move; half a page |
| `g g`, `G` | Review, Read, Overview | top, bottom |
| `Enter` | everywhere | open what has the cursor |
| `] c` `[ c` | Review, Read, Overview | next, previous hunk or section |
| `]` `[` | Review | next, previous file |
| `] d` `[ d` | Review, Overview | next, previous thread |
| `] l` `[ l` | Review | next, previous step to read closely |
| `] g` `[ g` | Review | next, previous commit or source |
| `/`, `n`, `N` | Review | search, next match, previous match |
| `M` | Review | mark the file viewed, or not |
| `V` | Review | select lines |
| `c`, `C` | Review; `c` in Read too | note on the line, on the hunk |
| `e`, `d d` | Review; `d d` in Read too | edit, delete a note |
| `a` | Review, Read | ask the agent |
| `ctrl-p` or `space f` | Review | go to a file |
| `w` | Review | back to the walkthrough's step |
| `z o` `z a` | Review | open a fold, collapse a file |
| `z k` `z j` | Review | show 20 more lines above, below |
| `z R` `z M` | Review | open, close all folds |
| `z h` `z l` | Review | scroll sideways |
| `space c` | everywhere | choose what to read |
| `space r` | everywhere | the notices |
| `space n` `g` `e` | Review | notes, search the repository, summary |
| `space t` `o` | Review | the file tree, keys to the tree |
| `space w` `h` `l` `v` `d` | Review | the diff options |
| `h` `l` or arrows | Walkthrough | previous, next step |
| `p`, `r` | Walkthrough | play or pause, replay the step |
| `<` `>` | Walkthrough | slower, faster |
| `space s` `p` `u` | Walkthrough | the steps, Read or Play, mute |
| `space m` | Read | open or close the Map |
| `shift-h` `j` `k` `l`, `0` | Play | move the diagram, centre it |
| `=` `-` `\` | Play | code pane taller, shorter, automatic |
| `o` | Overview | open the request in your browser |
| `q`, `Escape` | everywhere | step back |
| `?` | everywhere | all keys |

The keys of Files are in [The Files pane](#the-files-pane).

## Where your files are

Everything is in `~/.config/rundr`, or the folder that `RUNDR_HOME` names. rundr keeps nothing of its own in your repositories.

| File or folder | What is in it |
|---|---|
| `settings.json`, `keys.json` | your settings and shortcuts |
| `ui.json`, `view.json`, `agents.json`, `space-colors.json` | how the window was left, folders, the agents' order, colours |
| `explain` | walkthroughs, notes, what you have read, and your instructions |
| `automations` | your automations and their history |
| `snapshots` | the copies for the "Since" sources, and what came of the notes you sent |
| `pasted` | pictures you pasted, at most twenty and removed after about a day |
| `terminal-colors` | imported colour schemes |
| `repositories.json` | what the Repositories page remembers |
| `rewind` | saved rewinds, the newest twenty |

## What leaves your computer

| When | What goes where |
|---|---|
| you press **Generate walkthrough** | the change goes to the model you chose: its title and description, the commit messages, the list of files and the diff, and your instructions. The text of lock files, binary files and deleted files is not sent |
| you press **Summarise merged** | the repositories' names, and the titles and authors of the merged requests, go to the same provider |
| Watch requests is on, or you open the Repositories page | `gh` and `glab` ask your forge about your branches and requests, with your own login. These are reads: rundr never comments, approves, merges or pushes |
| you press **Review** on a request | git fetches its branch |
| you send a note, a question or a message | it goes into your agent's terminal. What the agent does with it is between you and the agent |
| rundr looks for updates | the request to GitHub has rundr's version and nothing about you |
| you press **Install** or **Update** for herdr-core | it is downloaded from `releases.herdr.dev` |

Pictures and links in what a forge, a file or an agent shows are not loaded.

## When something does not work

| What you see | What to do |
|---|---|
| "The terminal service isn't installed" | press **Install**. It runs the command the card shows: herdr's own installer, which downloads herdr-core from `releases.herdr.dev` into `~/.local/bin`. If you have herdr-core in an unusual folder, name that folder in the environment variable `HERDR_CORE_DIRS` instead |
| "Couldn't reach the terminal service" | run the command the card shows, `hc server status`, to see what is wrong, then **Try again** |
| "The terminal service is too old" | press **Update**, which is `hc update`. Your terminals keep running. If a package manager installed herdr-core, the card says how to update it there |
| "rundr is too old for the terminal service" | update rundr; the card offers it when a version is ready |
| No line for a request under a space | check that the branch has an open request and an `origin` on GitHub or GitLab, that `gh` or `glab` is installed and signed in, and that Watch requests is on. Then run "Refresh requests" from the palette. After you push, it can take a minute and a half |
| The Changes view is empty | your work may not be committed: press `space c` and choose Uncommitted changes. Or choose **Compare against…** |
| A walkthrough fails | the reason stays on the page. Log in to the model's program again, or press **Choose agent…**. `rundr explain models` lists what can be used |
| An automation does not send | choose **Why isn't it sending?** on its waiting message. An agent that never reports its status gets nothing: update it, and do not run it inside tmux or screen |
| "The automation engine is not running" | press **Start the engine** |
| An agent stays in the wrong group | rundr knows only what the agent reports. Update the agent |
| No notifications | press **Test** in Settings › Notifications, and check your system's own settings. On a Mac, start rundr from Applications |
| A shortcut does nothing | a terminal may use it, or your `keys.json` has a mistake: look in Settings › Shortcuts |
| The keys or the window are a mess | Ctrl+Alt+Shift+Escape goes back to the default keys and view at once, and puts your old files aside |
| A file could not be read | rundr sets a broken window file aside with `.broken` after its name. It never writes over a `keys.json` or automations it cannot read |

Still stuck? [Report it](https://github.com/weskor/rundr/issues), with the version from Settings › Updates.
