# The agent panel

**Status: the first slice is being built.** "Built" below is in the code; "Later" is decided in outline and not built. The first version of this page was a proposal; what changed from it, and why, is
in "What changed from the proposal" at the end.

## The problem

An agent can show a person only terminal text, and can ask only through its own program's prompt. What it wants to show is often not text (a table of test results, a plan with its steps ticked off, a
choice between three options), and printed in the terminal it scrolls away under the agent's own tool output. What it wants to ask it can ask only where its own program draws the question.

## The idea

A third panel in a space's side region, beside **Changes** and **Files** (`crates/features/side`, README "The side panel"): **Agent**. An agent describes what it wants shown as **JSON held to a catalog
of components rundr owns**; rundr checks it against the catalog and draws it with its own views. The agent never runs code in the window and never draws pixels: it picks components and fills their
props. A press, a pick or typed text goes back to the agent as one answer.

The model is [json-render](https://github.com/vercel-labs/json-render) (Vercel Labs, Apache-2.0): interfaces from JSON specs held to a catalog you define. **rundr takes the idea and the spec's
shape, not the package** (it is Node, Zod and a second UI system beside rune).

Why a panel and not a TUI in a pane: a panel follows the theme, the keyboard grammar, the regions and screen reader landmarks, the contrast census and the frame budgets (`docs/design-system.md`).

## What the first slice is for

**The answer loop.** Reading is already served: an agent can write a Markdown file, and the Files pane's preview draws its tables, task lists and Mermaid and reads the file again when it changes. What
rundr could not do is let an agent ask the person something and get the answer back. So the first slice is one component for everything that is only read (`Markdown`) and three for answering
(`Button`, `Pick`, `Input`), with a command that waits for the answer. Whether agents use it well (whether they reach for `rundr show --wait` instead of their own program's question) is what the slice
is there to find out.

## The command

```sh
rundr show spec.json            # show this spec in place of what this terminal shows
rundr show -                    # the spec on stdin
rundr show --wait spec.json     # show it and wait for the person's answer; the answer is one line of JSON on stdout
rundr show --wait               # wait for the answer to what this terminal already shows (after a timeout: ask again)
rundr show --wait --timeout 60  # how long to wait, in seconds (default 90, at most 3600)
rundr show --clear              # take this terminal's content away
rundr show --catalog            # print the catalog (components, props, the answer, the limits) for a prompt
```

- **Who is showing.** The command reads its terminal from `HC_TERMINAL_ID`, which herdr-core sets in every terminal it starts, as `rundr board` does. Content belongs to that terminal. Outside a
  terminal the core knows, the spec is refused with a message that says so.
- **Errors go back to the agent** in words it can act on, each with its place: `elements.go.props.tone: one of "default", "primary", "danger"`. Everything wrong is said at once (up to 20). Nothing
  half-valid is drawn and nothing is cut short.
- **Exit codes:** 0 shown (with `--wait`: answered); 1 refused (the catalog, a limit, not in a terminal the core knows); 2 usage; 3 the engine is not running; 4 no answer yet (the timeout passed:
  `rundr show --wait` asks again without showing again); 5 it ended without an answer (the person cleared it, or something newer replaced it).
- **A wait is short on purpose.** An agent's own program stops a command that runs too long, usually after a couple of minutes, and a person may take longer than that. So a wait ends by itself
  (exit 4) and is asked again; the answer is kept for whoever asks, and asking twice reads the same answer.
- **A show is done once:** it carries a request id as `rundr board`'s commands do, so one whose answer was lost and which is sent again does not show twice.

## The spec

json-render's shape: `root`, a flat `elements` map, `children` by key, `on` for events.

```json
{
  "root": "page",
  "elements": {
    "page":  { "type": "Stack", "children": ["tests", "which", "note", "go", "stop"] },
    "tests": { "type": "Markdown", "props": { "text": "## Test run\n\n| Suite | Result |\n|---|---|\n| core | pass |\n| app | 2 failed |" } },
    "which": { "type": "Pick", "props": { "label": "Which first?", "options": [{ "value": "app", "label": "app", "detail": "2 failures" }, "core"] } },
    "note":  { "type": "Input", "props": { "label": "Anything to leave out?" } },
    "go":    { "type": "Button", "props": { "label": "Fix the failures", "tone": "primary" }, "on": { "press": { "action": "answer", "params": { "value": "fix" } } } },
    "stop":  { "type": "Button", "props": { "label": "Stop here" } }
  }
}
```

- **Props carry no styling.** No colour, size, font or spacing number: a gap and a tone are **words** (`gap: "s" | "m" | "l"`, `tone: "default" | "primary" | "danger"`) that a view turns into
  `rundr-ui`'s tokens. This is the "Tokens only" rule (`AGENTS.md`) applied to the agent too. A prop the catalog has not is refused, with the props the component has.
- **`on` may be left out.** A control answers by itself; `"on": { "press": { "action": "answer" } }` says the same. A Button's value is its key unless `on.press.params.value` gives another. There is
  one action, `answer`; an agent cannot define one.
- **Every element is under the root, once.** A child that is not there, an element in two places, a circle and an element under nothing are each refused with their place.
- **Text is plain.** A label is one line; no text may hold a control character (an escape sequence starts with one) or a direction override (which makes text read as something it is not).
- **Limits**, checked before anything is drawn: a spec 64 KiB, 200 elements, 12 deep; Markdown 32 KiB an element; a label 200 characters, an option's detail 500, a value 200; a Pick 50 options;
  typed text 4 KiB; a terminal shows again no sooner than 100 ms after its last show (`MIN_SHOW_GAP_MS`; sooner is refused: put what you have to show in one spec).

The types, the check and the limits are `crates/rundr-show` (pure: no clock, no socket, no disk, no UI).

## The catalog

Small on purpose: each component is a rune view that meets the design system, has scenes and poses, and is inside the frame budgets. One is added when an agent needs it.

| Component | Props | Answers with |
|---|---|---|
| `Stack` | `gap`; its `children` one under another | |
| `Markdown` | `text`: headings, lists, task lists, tables, code, links | |
| `Button` | `label`, `tone` | `press`: its value |
| `Pick` | `label`, `options: [{ value, label, detail }]` or plain strings, `multiple` | `submit`: the option's value, or a list of them |
| `Input` | `label`, `placeholder`, `multiline` | `submit`: the text |

The catalog is one table in the code: the check reads the names it allows from it, and `rundr show --catalog` and the skill's catalog section are written from it, so a component cannot be checked one
way and described another.

## The answer

One press or one submit sends the whole form, once for each spec shown:

```json
{ "element": "go", "event": "press", "value": "fix", "values": { "which": "app", "note": "not the slow ones" } }
```

`element` is the control that sent it and `value` its value; `values` has every Pick's and Input's value (`null` where nothing was picked). A spec with a Pick or an Input and no Button gets a **Send**
button from the panel. After the answer the controls are done ("Sent to Claude Code") until the agent shows something new.

The window makes the answer and the engine takes it. The engine checks it against the spec it answers: a value that is not the spec's, an option that was not offered, or text that could not have been
typed is refused, and so is an answer to a spec that has been replaced since (each showing has a number, and an answer names the one it answers).

**The answer is read by `rundr show --wait`, and is not typed into the agent's pane.** Typing it was in the proposal; it waits for a rule (see "Later").

## The panel

- **Where:** a tab "Agent" in the space's side region, beside Changes and Files. A space has the tab while one of its terminals shows something.
- **It never opens the region and never takes the keyboard.** Opening the region narrows the terminals, and an agent's program redraws when its terminal is resized. The tab carries a dot while it has
  something unread; with the region closed the dot is on the region's button, and a spec that asks is said once as a notification, as an agent that needs you is.
- **Who said it:** the panel's head names the agent and when it showed this. Several terminals of one space that show something are switched between in the head.
- **Ended:** when the terminal is gone from the core, what it showed stays to be read, marked ended, with its controls done.
- **Clear:** the head's close button takes the content away (the agent's `--clear` does the same); a wait for it ends with exit 5.
- **Keyboard:** the side panel's rules (`side.focus`; Escape returns to the terminal and keeps the panel). Every control is a Tab stop.

## Who owns what

```mermaid
flowchart LR
  A[Agent in a pane] -->|"rundr show: a spec"| C[rundr CLI]
  C -->|"socket: checked against the catalog"| E[engine: the table of what every terminal shows]
  E -->|"snapshot file"| W[window: checks again, draws the Agent panel]
  W -->|"socket: the answer, with the window's session"| E
  E -->|"rundr show --wait: the answer"| C
  S[the show skill] -.teaches.-> A
```

- **The engine owns the content** (`rundr automation serve`, the process that already owns the board): one table in memory, at most 64 terminals, written as a snapshot for windows whenever it changes.
  It outlives the window, so an agent that shows something with no window open is seen when one opens, and it is where a wait is answered. A terminal that ends makes room first; with none ended, a new
  terminal is refused, never an old one dropped.
- **Not kept across a restart of the engine:** an old panel would be misleading.
- **A window checks every spec again** before it draws: the snapshot is a file any process of the user can write.
- **An answer carries the window's session**, as every command only the window's page may give does: an agent that answers its own question through the socket does it on purpose, not by accident.

## Safety

- **Everything in a spec is untrusted.** Text is drawn as text; Markdown is the subset the Overview's description draws; links go through the opener's rules (web and mail only, after the question a
  terminal link gets).
- **No code, no styling, no file access, one action.** The catalog is data.
- **No focus theft.** The panel never takes the keyboard and never opens the region.
- **What is shown is the agent's, and looks it:** the head names the agent, and the panel has no component that looks like one of rundr's own dialogs.
- **Bounded:** the limits above; 64 terminals; one answer for each showing.

## Later, in this order

1. **Answers typed into the agent's pane** (a panel that stays up while the agent goes on). It needs a rule first: the value is the agent's and the label is all the person sees, so a pane whose
   program is no longer a known agent (the agent ended, a shell is there) must take nothing, and the panel must show the text it will send. It goes through "Send to agent"'s one call and its
   refusals (README "Reading and sending").
2. **Streaming** (`--stream`, JSONL patches by element key: the reason for the flat `elements` map).
3. **More components**, each when an agent needs it: a list with states, a table with a row to pick, key and value, progress, code with a path, a diagram.
4. **A setting** to turn the panel off for an agent kind.
5. **Automations:** `ui.show` beside `ui.pick` and `ui.input` (`docs/automations.md`, "Run by hand").
6. **Another machine:** an agent whose terminal lives on another machine has no engine socket there; today it is refused.

## Not in scope

- Taking `@json-render/*` or any Node runtime into rundr.
- Agent-defined components, styles, scripts or actions.
- A drawing surface (a canvas, charts) before a real need.
- Changing what Changes or Files do.

## What changed from the proposal

| The proposal | Now | Why |
|---|---|---|
| First slice read-only: `Stack`, `Heading`, `Text`, `List`, `Table`, `KeyValue` | First slice is the answer loop: `Stack`, `Markdown`, `Button`, `Pick`, `Input`, `--wait` | Markdown in the Files pane already shows tables, task lists and diagrams; asking is what rundr could not do, and it is what tells whether agents use the panel |
| Thirteen components | Five; `Heading`, `Text`, `List`, `Table`, `KeyValue` are Markdown | Each component costs scenes, poses, the census and a budget; a model writes Markdown without being taught |
| `--wait` blocks until the person answers | A wait ends after 90 s (exit 4) and is asked again | An agent's program stops a command that runs for minutes |
| Without `--wait`, the answer is typed into the pane | Not yet | A press would type the agent's own text into whatever the pane runs then |
| Opens the region on the first show | Never opens it; a dot and a notification | Opening narrows the terminals, and the agent's program redraws |
| Owner: the engine or the window | The engine | It outlives the window, already has the socket and request ids, and is where a wait can be answered |
| Kept across a restart, or not | Not kept | An old panel would be misleading |
| One answer is one control's value | One answer is the whole form | An agent that asks two things should get both |
| `on` needed on every control | `on` may be left out | Less for a model to get wrong; the shape stays json-render's |
| Exit 3: no window to show it in | Exit 3: no engine; 4: no answer yet; 5: ended without one | The command talks to the engine, which keeps the content until a window shows it |

Still open: whether an agent's `ui` outlines (`rune-parts`, which the Overview and the walkthrough already draw inside Markdown) are drawn in the panel's Markdown too, so that rundr has one grammar for
what an agent draws and not two.
