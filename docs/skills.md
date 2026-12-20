# Skills

A skill is a folder `skills/<name>/` at the repository's root with a `SKILL.md`: a front matter (`name`, `description`) and the instructions an agent reads. They follow the Agent Skills format
(agentskills.io/specification: `name` is 1 to 64 lowercase letters, digits and single hyphens, and is the folder's name). `crates/rundr-skills` embeds each one in the binary (`include_str!`, one table;
a test fails when a folder under `skills/` is not in it, when a front matter does not parse, or when its `name` is not the folder's), so an agent can be taught without a file to paste. Today: `show` (ask the person a choice or keep a result in view, in the Agent panel: `docs/agent-panel.md`). The `show` skill ends in the catalog of components, which a test (`app/tests/all/skill_catalog.rs`) holds equal to `rundr show --catalog`.

## Commands

|Command|What it does|
|---|---|
|`rundr skill list [--json]`|name and description of each skill|
|`rundr skill show <name>`|the skill's text on stdout, exactly; when `rundr` on `PATH` is not this binary, the same one line after the front matter that an installed copy has (below), so an agent told to run a path can run what the skill says; an unknown name exits 1 and lists the names|
|`rundr skill status`|each skills folder: who reads it (with the source), where each skill stands in it (absent, current, outdated, written by another rundr, changed by hand, not rundr's), and for each agent whether it is here and how it is told at launch|
|`rundr skill install`|write every skill into the skills folders, once each, for the agents found on this machine|
|`rundr skill uninstall`|remove what install wrote, in every folder that holds it; while the setting is `installed` it says on stderr that the window writes them again at its next start, and how to stop that|

`rundr skills …` is the same; `help`, `--help` and `-h` print help (exit 0); a wrong command prints usage (exit 2); an unknown skill, a failed write or no home folder is 1. There is no `--agent`: one switch, one set of folders.
Each file written, removed or left alone is one line with the reason.

## Where skills are written

Most agents read `~/.agents/skills`, so rundr writes **that folder once** when at least one agent that reads it is on this machine, and an agent's own folder only for an agent that does not read it
(Claude Code `~/.claude/skills`, Hermes, Qoder, Antigravity). The table says per folder which agents read it, with the source (`crates/rundr-skills/src/agents.rs` holds it and `status` prints it):

|Folder|Written when|Read by (source)|
|---|---|---|
|`~/.agents/skills`|Codex, Pi, OpenCode, Gemini, Copilot, Amp, Grok, Kimi, Kiro or Crush is here|Codex (developers.openai.com/codex/skills), Pi (pi.dev/docs/latest/skills), OpenCode (opencode.ai/docs/skills), Gemini (geminicli.com/docs/cli/skills), Copilot (docs.github.com, Copilot CLI "add skills"), Amp (ampcode.com/docs/customize/skills), Grok (docs.grok.com, Grok Build's terminal UI), Kimi (kimi.com/code/docs), Kiro (kiro.dev/docs/skills, from 3.7.1), Crush (charm.land docs); Cursor's Agents Window (cursor.com/docs/skills), not `cursor-agent`, which is not documented|
|`~/.claude/skills`|Claude Code is here|Claude Code (code.claude.com/docs/en/skills); also OpenCode, Amp, Crush and Grok|
|`~/.hermes/skills`|Hermes is here|Hermes (hermes-agent.nousresearch.com)|
|`~/.qoder/skills`|Qoder is here|Qoder (docs.qoder.com)|
|`~/.gemini/config/skills`|Antigravity is here|Antigravity (antigravity.google/docs/customization-discovery); its CLI also reads `~/.gemini/antigravity-cli/skills` and `~/.gemini/skills`|

**Some agents read two of these folders** (OpenCode, Amp, Crush and Grok read `~/.agents/skills` and `~/.claude/skills`): with Claude Code on the same machine they see the same skill twice, with the same text.

"Is the agent here" is a marker under the home folder, never created by rundr: `~/.claude`, `~/.pi`, `~/.codex`, `~/.config/opencode`, `~/.gemini/settings.json`, `~/.copilot`, `~/.config/amp`, `~/.grok`,
`~/.gemini/config`, `~/.kimi-code`, `~/.kiro`, `~/.hermes`, `~/.qoder`, `~/.config/crush`. **The documentation names none of Amp's, Antigravity's, and Gemini's (told apart from Antigravity, which also lives under
`~/.gemini`): they are rundr's judgement**, and `status` says so. A variable that the source documents is honoured: `CODEX_HOME`, `PI_CODING_AGENT_DIR`, `KIMI_CODE_HOME` and `XDG_CONFIG_HOME` (Crush) move the
marker; **a value that is empty or not an absolute path is ignored** (the XDG rule: `XDG_CONFIG_HOME=.config` would mean a folder in whatever directory a command runs in), and so is `HOME` when it is not absolute. `CLAUDE_CONFIG_DIR` moves Claude Code's settings; that it moves its skills folder is likely and not documented, so `status` and the Settings row say "not read while CLAUDE_CONFIG_DIR is set" when it is.
Folders that earlier builds wrote for one agent (`~/.pi/agent/skills`, `~/.config/opencode/skills`, `~/.gemini/skills`, `~/.copilot/skills`, `~/.config/agents/skills`, `~/.grok/skills`, `~/.kimi-code/skills`,
`~/.kiro/skills`, `~/.config/crush/skills`) are never written now, and uninstall visits each one that holds a `rundr-*` record. **Uninstall finds what rundr wrote, not what it would write now**:
every folder of the table that holds a `rundr-*` entry is visited, whatever markers exist today, and a folder that a variable moves is visited **both where the variable says and where it is when the variable is not set** (an earlier run, started without it, may have written there; install writes only where an agent looks).

## What install writes, and what it will not touch

Skill `<name>` becomes `<folder>/rundr-<name>/SKILL.md`, its first unindented `name:` made `rundr-<name>` (so it never meets a skill of the person's own called `<name>`), and `.rundr-skill` beside it: the record.
The copy always has one line after the front matter, "`rundr` here is `<path>`", the **absolute path of the rundr that wrote it**, shell-quoted whenever it holds anything outside `[A-Za-z0-9/._+-]` and put in a code span
that survives a backtick, so an agent that reads only the folder can run the commands. Whether `rundr` is on `PATH` is not in the text: one binary writes one text however it was started (a desktop entry whose `PATH` lacks `~/.local/bin`, a shell),
and neither rewrites the other's copy. The copies stay when rundr is removed: run `rundr skill uninstall` first. Files are written whole or not at all (a temporary file whose name is only that write's, then a rename), 0644, folders 0755; rundr's own temporary leftovers are removed.

The record says which text rundr wrote, which text it was replacing, the path of the rundr that wrote it and that build as a pair (version, when its executable was made). So an interrupted replace is finished by the next run and never taken for a person's edit.
A copy is **replaced** when this build is strictly newer by that pair (the later version, then the later time), when the rundr that wrote it no longer exists at its path (a removed worktree's `target/debug/rundr`: a dead copy, whatever its build), when it is this very binary
(its own text changed), or when the record does not say (an earlier format). A copy of an **equal or newer build whose rundr still exists** is left alone and said ("written by another rundr, newer or the same build"), so two builds on one machine do not overwrite each other for ever.

|At `rundr-<name>`|install|uninstall|
|---|---|---|
|nothing, or an empty folder|writes it|says nothing is installed; removes an empty folder|
|rundr's text, same as now|leaves it|removes it|
|rundr's text, untouched, that this build may replace (an older build's, one whose rundr is gone, this binary's own; or a record with no file, or a replace that stopped)|replaces it|removes it|
|rundr's text from an equal or newer build whose rundr exists|leaves it, says so|removes it|
|a file the person changed|leaves it, says so|leaves it, says so|
|a folder or file with no record|leaves it, says so|leaves it, says so|
|a symbolic link|leaves it, says so; never followed|same|

Uninstall removes `SKILL.md`, then the record (a file that cannot be removed keeps its record), then the folder when that leaves it empty (other files in it stay). **Every `rundr-*` child that has rundr's record is seen, not only this build's skills**:
uninstall removes one that is still as rundr wrote it, whatever this build embeds; install removes one this build no longer carries (a skill renamed or dropped since) when the rundr that wrote it is this binary or is gone from its path, and leaves the one of a rundr that is still on the machine, older or newer (it would write it again at its next start); a child with no record is not rundr's and is not mentioned.
Each target is looked at again just before it is touched, and left alone when it is not what the plan saw: there is one `install` and one `uninstall`, never a plan held apart. **What remains:** a person's edit saved in the few milliseconds between that last look
and the write (two atomic file writes, a sync each) is overwritten, and the record then names the text it replaced; making the write conditional on the file's identity (`renameat2` with `RENAME_NOREPLACE` after removing the exact inode seen) is not done. **An agent's own folder is never created**: with no `~/.claude` that agent is not there
and nothing is written for it. A skills folder may be a link (a dotfiles repository); only `rundr-<name>` may not. **One process at a time per home folder**: every install or uninstall, from the command line or the window, holds an
exclusive lock file that belongs to the folder it guards, `$XDG_RUNTIME_DIR/rundr-skills-<hash of the home folder>.lock` (rundr's own folder, `skills.lock`, when there is no runtime folder), so two processes with different `RUNDR_HOME` that write one home take one lock;
a second process waits up to ten seconds, then finds the work done. Where the file system cannot lock at all (a mount without a lock manager: `ENOLCK`, `ENOSYS`, `EOPNOTSUPP`), the work goes on unlocked and says so once (stderr for the command, the log for the window).

## How an agent is told at launch

Two ways: **launch**, arguments that append a short text to the system prompt when rundr starts the agent (the text names `<exe> skill list` and `<exe> skill show show`, in code spans, and when `rundr` on `PATH` is not this binary says to run `<exe>` wherever a skill says `rundr`), and **folder**, above. No entry exists
without its source; an agent that cannot be verified gets nothing, and `status` says "rundr does not know how to teach <agent>".

|Agent|Launch|Source|
|---|---|---|
|`claude`|`--append-system-prompt <text>`|`claude --help` 2.1.336; code.claude.com/docs/en/cli-reference|
|`pi`|`--append-system-prompt <text>`|`pi --help` ("--append-system-prompt <text>  Append text or file contents to the system prompt (can be used multiple times)"); pi.dev/docs/latest/cli|
|the rest|none|`codex --help` 0.172.0 has no such flag; the others document none|

The flag is added only when the program is the table's key **exactly** (`claude`, or a path ending in it; not `claude-code`, `CLAUDE`, `node claude.js`, `env claude`), when the argv's second word is absent or an option (not a
subcommand: `claude mcp …`, `pi install …`, not a first message), and when the person's argv has none of the agent's own system-prompt options (`--append-system-prompt`, `--append-system-prompt-file`,
`--system-prompt`, `--system-prompt-file` for Claude Code; `--append-system-prompt` and `--system-prompt` for Pi: theirs wins, rundr adds nothing). Nothing on Windows until rundr supports it there. The text goes
right after the program, as one argument, so a first message stays last. **If an agent started from rundr stops at once with "unknown option", choose Off in Settings**: an agent too old to know the flag refuses to
start. Claude Code keeps the system prompt of a conversation across `--continue`, so a binary that later moved leaves the old path in resumed conversations.

## When an agent is taught: the setting

Settings › Terminal › Agents holds `agent_skills` in `settings.json`: `off` (rundr tells agents nothing), `started` (the default) or `installed`. An older rundr that rewrites `settings.json` drops the field, so a person's
`off` is `started` again after one run of it; for `installed`, rundr keeps in its own folder (`skills-installed`) that this machine was brought to it, so a start with the setting no longer `installed` uninstalls.

|Setting|An agent rundr starts|Skills folders|
|---|---|---|
|`off`|nothing is added|nothing is written; changing to it from `installed` uninstalls; what is still on disk (changed by hand, a failed removal) is listed on the row|
|`started`|`claude` and `pi` get `--append-system-prompt <text>` (two sentences naming `<exe> skill list` and `<exe> skill show show`)|nothing is written; changing to it from `installed` uninstalls|
|`installed`|exactly as `started`: told twice costs thirty-five words, told nothing is the harm|installed at the window's start when a found folder is not current or holds a skill rundr no longer carries (the start reads first), and when the setting becomes `installed`; uninstalled when it stops being so|

`rundr_skills::launch::argv` decides the final argv, once, for the window's new space and new tab and for the engine's fresh agent of an automation (`rundr_settings::teach::engine_argv`, called in the thread that starts the
agent and only when no template starts it; it reads `settings.json` each time and **adds nothing when the file cannot be read or parsed**, so a typo does not turn `off` into the default). It adds nothing when the setting is
`off`, the terminal is on another machine (`rundr` may not be there), or how to call this binary is not known yet. A split pane is never taught: it starts what the person typed.

The window follows the setting on a worker, never on the UI thread (`rundr_skills::wire`: a machine, idle or one job running, with the newest setting that came meanwhile looked at when the job is done; what each change asks
for is `wire::ask`). A start with a settings file that could not be read decides nothing; when the file becomes readable again, the setting is followed whatever it holds (also a value equal to the default). Until a job has looked, the row says "Not looked at the skills folders yet." and never "no agent was found".
**How this binary is called, and its build, are read once, when the process starts** (`rundr_skills::exe::init`, the first thing `main` does: window, engine and command line alike) and kept: a binary replaced under a running process (a package upgrade, a rebuild) does not turn the note off or write a record with a build of 0. A scene and a test never touch a disk of the person's. The row shows "Writing…" or "Removing…" while a job runs. What a job did is one
line in the log (`agent skills, install: wrote 2, removed 0, left alone 1, failed 0`); a failure is shown on the Settings row.
