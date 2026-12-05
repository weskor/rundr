# Skills

A skill is a folder `skills/<name>/` at the repository's root with a `SKILL.md`: a front matter (`name`, `description`) and the instructions an agent reads. They follow the Agent Skills format
(agentskills.io/specification: `name` is 1 to 64 lowercase letters, digits and single hyphens, and is the folder's name). `crates/rundr-skills` embeds each one in the binary (`include_str!`, one table;
a test fails when a folder under `skills/` is not in it, when a front matter does not parse, or when its `name` is not the folder's), so an agent can be taught without a file to paste. Today: `board`.

## Commands

|Command|What it does|
|---|---|
|`rundr skill list [--json]`|name and description of each skill|
|`rundr skill show <name>`|the skill's text on stdout, exactly; an unknown name exits 1 and lists the names|
|`rundr skill status`|for each agent: how rundr can teach it, and for a folder: absent, current, outdated, changed by hand, not rundr's|
|`rundr skill install [--agent <key>]…`|copy every skill into the agents' own folders; with no `--agent`, every agent found on this machine|
|`rundr skill uninstall [--agent <key>]…`|remove what install wrote|

`rundr skills …` is the same; `help`, `--help` and `-h` print help (exit 0); a wrong command prints usage (exit 2). Each file written, removed or left alone is one line with the reason.

## What install writes, and what it will not touch

Skill `<name>` becomes `<agent's skills folder>/rundr-<name>/SKILL.md`, its `name` made `rundr-<name>` (so it never meets a skill of the person's own called `<name>`), and `.rundr-skill` beside it:
`sha256:` of the text rundr wrote. Files are written whole or not at all (a temporary file, then a rename), 0644, folders 0755. The record is what tells rundr's file from another's:

|At `rundr-<name>`|install|uninstall|
|---|---|---|
|nothing|writes it|says nothing is installed|
|rundr's text, same as now|leaves it|removes it|
|rundr's older text, untouched (or a record with no file: an install that stopped)|replaces it|removes it|
|a file the person changed|leaves it, says so|leaves it, says so|
|a folder or file with no record|leaves it, says so|leaves it, says so|
|a symbolic link|leaves it, says so; never followed|same|

Uninstall removes `SKILL.md`, the record, and the folder when that leaves it empty (other files in it stay). **An agent's own folder is never created**: with no `~/.claude` that agent is not there and
nothing is written for it. The agent's skills folder inside it may be a link (a dotfiles repository); only `rundr-<name>` may not.

## The agents

Keys are the program keys of `crates/rundr-core/assets/programs.json` (`crates/rundr-skills/src/agents.rs` holds the data and, beside each way, its source). Two ways: **launch**, arguments that append a
short text to the system prompt when rundr starts the agent (`launch_args(key, exe)`: it names `<exe> skill list` and `<exe> skill show board`), and **folder**, the agent's own per-user skills folder.
No entry exists without its source; an agent that cannot be verified gets nothing, and `status` says "rundr does not know how to teach <agent>".

|Agent|Launch|Folder (`present` is the folder that must exist)|Source|
|---|---|---|---|
|`claude`|`--append-system-prompt <text>`|`~/.claude/skills`|`claude --help` 2.1.336; code.claude.com/docs/en/skills|
|`pi`|`--append-system-prompt <text>`|`~/.pi/agent/skills` (`~/.pi`)|pi.dev/docs/latest/skills, /configuration|
|`codex`|none|`~/.agents/skills` (`~/.codex`)|developers.openai.com/codex/skills (`codex --help` 0.172.0 has no such flag)|
|`opencode`|none|`~/.config/opencode/skills`|opencode.ai/docs/skills|
|`gemini`|none|`~/.gemini/skills`|geminicli.com/docs/cli/skills|
|`copilot`|none|`~/.copilot/skills`|docs.github.com, Copilot CLI "add skills"|
|`amp`|none|`~/.config/agents/skills` (`~/.config/amp`, not documented)|ampcode.com/docs/customize/skills|
|`grok`|none|`~/.grok/skills`|cursor.com/docs/skills (its Grok Build section)|
|`antigravity`|none|`~/.gemini/config/skills` (`~/.gemini/config`)|antigravity.google/docs/customization-discovery|
|`kimi`|none|`~/.kimi-code/skills` (`KIMI_CODE_HOME` moves it; not followed)|kimi.com/code/docs, Agent Skills|
|`kiro`, `hermes`, `qoder`, `crush`|none|`~/.kiro/skills`, `~/.hermes/skills`, `~/.qoder/skills`, `~/.config/crush/skills`|kiro.dev/docs/skills, hermes-agent.nousresearch.com, docs.qoder.com, charm.land docs|
|`cursor`|none|none: its documentation names `~/.cursor/skills` for the editor's agent, not for `cursor-agent`|not taught|

Not followed: `XDG_CONFIG_HOME` and the other variables some agents document; the person's folder is the documented default under `$HOME`.
