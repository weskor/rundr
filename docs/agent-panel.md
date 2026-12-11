# The agent panel (proposal)

**Status: an idea, not built.** Nothing here exists in the code yet. This page is the whole idea, written down so it can be decided and then built in slices. Where it names an existing piece of rundr, the name
is real; where it says "proposed", it is a choice still open to change.

## The problem

An agent can show a person only terminal text. What it wants to show is often not text: a table of test results, a plan with steps ticked off, which files a change touches, a diagram, a choice between
three options. Printed in the terminal it scrolls away under the agent's own tool output, cannot be updated in place, and cannot be answered except by typing.

## The idea

A third panel in a space's side region, beside **Changes** and **Files** (`crates/features/side`, README "The side panel"): **Agent**. An agent describes what it wants shown as **JSON constrained to a
catalog of components rundr owns**; rundr checks it against the catalog and draws it with its own views. The agent never runs code in the window and never draws pixels: it picks components and fills
their props. A press, a pick or a typed answer goes back to the agent.

The model is [json-render](https://github.com/vercel-labs/json-render) (Vercel Labs, Apache-2.0): "AI generates interfaces from JSON specs constrained to a catalog of components and actions you define;
the catalog keeps generated UI predictable and type-safe, with no arbitrary code execution". Its `@json-render/tui` package draws such specs in a terminal (TypeScript, Node 24). **rundr does not take
the package** (it is Node, Zod and a second UI system beside rune); it takes the **idea and, proposed, the spec format**, so a model that already writes json-render specs writes rundr's.

Why a panel and not a TUI in a pane: a panel follows the theme, the keyboard grammar, the regions and screen reader landmarks, the contrast census and the frame budgets (`docs/design-system.md`); a TUI
in a terminal gets none of that, and it already works today without rundr doing anything.

## What rundr already has

| Need | Existing piece |
|---|---|
| A place beside the terminals that a space remembers | the side region and its panels (`crates/features/side`; open, front, width and maximised per space in `ui.json`) |
| Teaching an agent a command without pasting a file | skills (`skills/`, `crates/rundr-skills`, `docs/skills.md`; today `board`) |
| A command an agent calls that reaches a long-lived owner | `rundr board` to the engine's socket (`docs/board.md`), with request ids so a retry never repeats (`b1931d9`) |
| Model-generated JSON with a schema, checks and limits | the walkthrough (`crates/rundr-explain`, its generator in README) |
| Diagrams | Mermaid, drawn for walkthroughs |
| Sending text into an agent's pane, queued while it works | "Send to agent" (README "Reading and sending") |
| Making untrusted text safe to show | terminal titles are cleaned where they enter (`59618fa`, `17bb195`); only web and mail links go to the system's opener (`9c76dba`) |
| Rendering and measuring a view without a person | scenes and poses (`AGENTS.md`, `docs/architecture.md` "Testing") |

## How it would work

```mermaid
flowchart LR
  A[Agent in a pane] -->|"rundr show: a spec, or JSONL patches"| C[rundr CLI]
  C -->|socket, checked against the catalog| O[owner: engine or window]
  O --> P["Agent panel in the space's side region"]
  P -->|"press / pick / input"| R["answer: the CLI's stdout (--wait), or typed into the agent's pane"]
  S[skills/show/SKILL.md] -.teaches.-> A
```

### The command (proposed)

```sh
rundr show spec.json            # replace what the panel shows with this spec
rundr show -                    # the spec on stdin
rundr show --stream             # stdin is JSONL patches (json-render's SpecStream); the panel fills in as they arrive
rundr show --wait               # block until the person answers; print the answer as JSON on stdout
rundr show --clear              # take this agent's content away
rundr show --catalog            # print the catalog (components, props, events) for a prompt
```

- **Who is showing.** The command finds its own terminal (herdr-core's terminal id in its environment, as `rundr board` finds its actor) and from it the space and the agent. Content belongs to that
  terminal: a spec from a process outside any rundr terminal is refused with a message that says so.
- **Errors go back to the agent**, in words it can act on: the element, the prop, what was expected (`elements.t1.props.rows[3]: 4 cells, the table has 3 columns`). Nothing half-valid is drawn.
- **Exit codes:** 0 shown (or answered, with `--wait`); 1 refused (catalog, size, not in a terminal); 2 usage; 3 no window to show it in (the spec is kept, see "Lifecycle").
- **Request ids** as `rundr board` has them, so a retried `show --wait` never shows twice or answers twice.

### The spec (proposed: json-render's shape)

```json
{
  "root": "page",
  "elements": {
    "page":  { "type": "Stack",   "props": { "gap": "m" }, "children": ["title", "tests", "go"] },
    "title": { "type": "Heading", "props": { "text": "Test run" }, "children": [] },
    "tests": { "type": "Table",   "props": { "columns": ["Suite", "Result"], "rows": [["core", "pass"], ["app", "2 failed"]] }, "children": [] },
    "go":    { "type": "Button",  "props": { "label": "Fix the failures" }, "on": { "press": { "action": "answer", "params": { "value": "fix" } } }, "children": [] }
  }
}
```

- `root` + a flat `elements` map + `children` by key + `on` for events: json-render's format, so streaming patches address one element by key.
- **Props carry no styling.** No colour, size, font or spacing literal: spacing and tone are **words** (`gap: "s" | "m" | "l"`, `tone: "default" | "muted" | "success" | "warning" | "error"`) that map to
  `rundr-ui`'s tokens. This is the "Tokens only" rule (`AGENTS.md`) applied to the agent too.
- **Limits** (proposed, checked before drawing): 200 elements, depth 12, 64 KiB per spec, 1 000 table rows, 4 KiB of text per element, 20 patches a second. Over a limit is refused, never truncated
  silently.

### The catalog (proposed first set)

Small on purpose: each component is a rune view that meets the design system, has scenes and poses, and is inside the frame budgets. Add one only when an agent needs it, not to match json-render's 16.

| Component | Props | Events |
|---|---|---|
| `Stack` | `direction` (`vertical`/`horizontal`), `gap`, `title?` | |
| `Heading` | `text`, `level` (1-3) | |
| `Text` | `text`, `tone` | |
| `Markdown` | `text` (the subset the Overview's description already draws) | |
| `List` | `items: [{ text, status?: pending/running/done/failed/skipped, detail? }]` | `select` (the item's index) |
| `Table` | `columns`, `rows`, `align?` | `select` (the row's index) |
| `KeyValue` | `pairs: [[key, value]]` | |
| `Progress` | `value` 0-1 or `indeterminate`, `label` | |
| `Code` | `text`, `lang?`, `path?`, `line?` (a path opens in Files, read-only, as a terminal path link does) | |
| `Mermaid` | `source` (drawn as the walkthrough draws it) | |
| `Button` | `label`, `tone` (`default`/`primary`/`danger`) | `press` |
| `Pick` | `options: [{ value, label, detail? }]`, `multiple` | `change`, `submit` |
| `Input` | `label`, `placeholder?`, `multiline` | `submit` |

**Actions** are fixed by rundr; an agent cannot define one. Proposed: `answer` (send a value back), `open` (a web link, behind the same question a terminal link gets; a path, in Files), `clear`.
There is no action that runs a command, writes a file or types into another terminal.

### Answers (proposed)

Two ways, chosen by the agent:

1. **`--wait`**: the command blocks until the person answers and prints `{ "element": "go", "event": "press", "value": "fix" }`. Best for a question in the middle of the agent's work.
2. **Into the pane**: without `--wait`, an answer is typed into the agent's pane as a short line (`[rundr] go: fix`), queued while the agent works, exactly as "Send to agent" queues notes. Best for a
   panel that stays up while the agent goes on.

An answer is sent once (request id), says in the panel that it went ("Sent to Claude Code"), and the control it came from is disabled until the agent shows a new spec.

### The panel

- **Where:** a tab "Agent" in the space's side region, beside Changes and Files, with the agent's name in it ("Agent · Claude Code"). One per space, proposed (see "Open questions").
- **Opening:** the first `rundr show` in a space adds the tab. Whether it also opens the region is a setting (proposed default: it opens the region if it is closed, it **never takes the keyboard**, and it
  never comes in front of a panel the person has in front; the tab shows a dot instead).
- **Keyboard:** the side panel's rules (`side.focus`, Escape returns to the terminal and keeps the panel). Inside it, the Changes view's grammar where it applies (`j`/`k`, `Enter`, `q`), and every control
  is a Tab stop in a roving group as the window's other regions are (`b92f885`).
- **Who said it:** the strip names the agent and when it last changed the panel. If the agent's terminal ends, the content stays, marked "Claude Code has ended", with its controls disabled.
- **Width:** the side region's rules; the panel asks for 480 pt like the Overview.

### Lifecycle (proposed)

- Content belongs to the terminal that showed it and is replaced by its next `show`, cleared by `show --clear`, by closing the tab, or when the terminal is removed.
- Not saved across a window restart at first (an old panel would be misleading). Kept by the owner while no window is open, so a window that opens finds the latest one.
- Several agents in one space: the panel shows the one whose terminal was focused last, with a switch in the strip ("2 agents"). See "Open questions".

## Safety

- **Everything in a spec is untrusted.** Text is drawn as text (Markdown only in `Markdown`, the subset already drawn elsewhere); titles and labels are cleaned where they enter, as terminal titles are.
- **No code, no styling, no file access.** The catalog is data; actions are rundr's three; links go through the existing opener rules (web and mail only to the system, after a question).
- **No focus theft, no spam:** never takes the keyboard; patch rate and size limits; a setting to turn the panel off per agent kind.
- **A test that the panel reaches no write API**, as `files::tests::the_pane_reaches_no_write_api` does for Files.

## Where the code would go (proposed)

Follow `AGENTS.md`, "Which crate do I touch"; features never depend on each other.

- **Domain:** a pure crate (`rundr-show`, proposed) with the spec types, the catalog, validation, the patch applier and limits. No clock, no socket, no UI. Table tests for validation and patches.
- **Transport:** the `rundr show` CLI and its socket messages. **Open:** through the engine (always running, already has the socket and request ids; it relays to the window) or straight to the window.
- **Feature:** `crates/features/agent-panel` (proposed): the panel's views, its state machine (`docs/architecture.md`, "Explicit state machines": empty, streaming, ready, answered, ended, error), scenes
  and poses for each component.
- **Skill:** a skill named show in `skills/`, written as `board`'s is and embedded in `crates/rundr-skills` beside it, with a generated catalog section from the domain crate so the skill and the code cannot drift.
- **Docs:** this page becomes the reference once built; README gets "The agent panel" beside "The side panel".

## Open questions

1. **One panel per space or per agent?** Proposed: per space, showing the last focused agent's content, with a switch.
2. **Owner:** the engine or the window? The engine survives the window and already has request ids; the window is the only one that draws.
3. **Opening by itself:** open the region on first show, or only mark the tab? Default and setting.
4. **Persistence:** keep the last spec across a restart (in `ui.json`) or start empty?
5. **Automations:** may an automation's script show in the panel too (`ui.show` beside `ui.pick` and `ui.input`, `docs/automations.md` "Run by hand")?
6. **Spec format:** json-render's exactly (cheap, models know it) or rundr's own (freer, but every prompt must teach it)?
7. **Another machine:** a space whose terminals live on another machine: does the agent there reach this window's panel through the core?

## First slice (proposed)

Read-only, enough to learn whether agents use it well:

- the domain crate with `Stack`, `Heading`, `Text`, `List`, `Table`, `KeyValue`, validation and limits;
- `rundr show <file|->` and `--clear`, one owner (decided from open question 2), no streaming, no answers;
- the panel tab, empty and ready states, with scenes and poses;
- the skill, installed like `board`.

**Done when:** an agent in a rundr terminal, taught by the skill, runs `rundr show` with a test-result table and the Agent tab shows it beside the terminals in both themes; a spec that breaks the catalog
is refused with a message naming the element and prop; `scripts/test.sh` (the gate) passes, including the contrast census and the frame budgets.

Then, in order: answers (`Button`, `Pick`, `Input`, `--wait` and into the pane), streaming patches, `Progress`, `Code`, `Markdown`, `Mermaid`.

## Not in scope

- Taking `@json-render/*` or any Node runtime into rundr.
- Agent-defined components, styles, scripts or actions.
- A drawing surface (`Canvas`, charts) before a real need.
- Changing what Changes or Files do.
