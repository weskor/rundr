# The agent panel

**Status: the first slice is built.** An agent in a rundr terminal shows a page or asks the person something with `rundr show`, the Agent panel draws it beside the terminals, and the answer comes back
through `rundr show --wait`. "Later" is decided in outline and not built. It has been run against rundr's own stand-ins for herdr-core and for an agent, and by nobody with a real agent yet: see "Not
proven". The first version of this page was a proposal; what changed from it, and why, is in the table at the end.

## The problem

An agent can show a person only terminal text, and can ask only through its own program's prompt. What it wants to show is often not text (a table of test results, a plan with its steps ticked off, a
choice between three options), and printed in the terminal it scrolls away under the agent's own tool output. What it wants to ask it can ask only where its own program draws the question.

## The idea

A third panel in a space's side region, beside **Changes** and **Files** (`crates/features/side`, `docs/guide.md` "The side panel"): **Agent**. An agent describes what it wants shown as **JSON held to a catalog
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
rundr show spec.json                 # show this spec in place of what this terminal shows; prints `shown (#N)`
rundr show -                         # the spec on stdin
rundr show --wait spec.json          # show it and wait for the person's answer: one line of JSON on stdout
rundr show --wait --showing N        # wait for the answer to showing N, and to no other
rundr show --wait --timeout 60       # how long to wait, in seconds (default 90, at most 3600)
rundr show --clear                   # take this terminal's content away
rundr show --catalog                 # print the catalog (components, props, the answer, the limits) for a prompt
```

- **Who is showing.** The command reads its terminal from `HC_TERMINAL_ID`, which herdr-core sets in every terminal it starts. Content belongs to that terminal. A caller with
  no such variable, or with an id herdr-core does not have, is refused in words that say so.
- **Errors go back to the agent** in words it can act on, each with its place: `elements.go.props.tone: one of "default", "primary", "danger"`. Everything wrong is said at once (up to 20). Nothing
  half-valid is drawn and nothing is cut short.
- **Exit codes:** 0 shown (with `--wait`: answered); 1 refused (the catalog, a limit, not a terminal herdr-core has, too many terminals showing); 2 usage; 3 the engine is not running or did not
  answer; 4 no answer yet; 5 it ended without an answer (the person cleared it, another showing replaced it, the terminal is gone).
- **A wait is short on purpose.** An agent's own program stops a command that runs too long, usually after a couple of minutes, and a person may take longer than that. So a wait ends by itself
  (exit 4) and is asked again; the line of exit 4 names the command, `rundr show --wait --showing N`, which waits again and does not show again. The answer is kept for whoever asks, and asking twice
  reads the same answer.
- **A wait is for one showing.** Each showing has a number. `--wait --showing N` ends 5 when the terminal shows another number by then, so an answer to a later question is never read as the answer
  to an earlier one. `rundr show --wait` with neither a spec nor a number reads whatever is shown now.
- **A show is done once:** it carries a request id. When the engine's reply is lost the command asks again with the same id (for 30 seconds) and nothing is shown
  twice; when that gives up it exits 3 and says the spec may or may not be shown. A lost reply inside a wait is asked again until the wait's time is up; a wait that never reached the engine ends 3.
- **Two shows one after the other are taken.** A terminal shows at most once in 100 ms; the command line waits that out and asks once more, so `rundr show a.json && rundr show --wait b.json`
  shows both in turn.
- With `--wait`, stdout holds only the answer's line; every other word is on stderr.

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
  typed text 4 KiB; a terminal shows at most once in 100 ms.

## The catalog

Small on purpose: each component is a rune view that meets the design system, has scenes and poses, and is inside the frame budgets. One is added when an agent needs it.

| Component | Props | Answers with |
|---|---|---|
| `Stack` | `gap`; its `children` one under another | |
| `Markdown` | `text`: headings, lists, task lists, tables, code, links, ```` ```mermaid ```` diagrams | |
| `Button` | `label`, `tone` | `press`: its value |
| `Pick` | `label`, `options: [{ value, label, detail }]` or plain strings, `multiple` | `submit`: the option's value, or a list of them |
| `Input` | `label`, `placeholder`, `multiline` | `submit`: the text |

The catalog is one table in the code: the check reads the names it allows from it, and `rundr show --catalog` and the skill's catalog section are written from it (a test holds the skill's section to
it), so a component cannot be checked one way and described another.

**What Markdown draws:** headings, lists, task lists (read only), tables, code blocks, inline code and links to the web. An image is never fetched or read: it is drawn as its text. Raw HTML is drawn
as text. A fenced ```` ```mermaid ```` block is drawn as a diagram, as the Overview's description and the Files preview draw one (a card with zoom, pan and a copy button; the zoom is kept for the showing
and goes with it). rundr's Mermaid has the caps it has everywhere: 20 KB a diagram, six a text; one over them, of a kind rundr does not draw or that does not read, stays a code block with a line that says
why. A `ui` outline is drawn as a code block, not as a figure (see "Still open").

## The answer

One press or one submit sends the whole form, once for each showing:

```json
{ "element": "go", "event": "press", "value": "fix", "values": { "which": "app", "note": "not the slow ones" } }
```

`element` is the control that sent it and `value` its value; `values` has every Pick's and Input's value (`null` where nothing was picked). A spec with a Pick or an Input and no Button gets a **Send**
button from the panel, which answers as the last Pick or Input that has a value. After the answer the controls are done ("Sent to Codex") until the agent shows something new.

The window makes the answer and the engine takes it. The engine checks it against the spec it answers: a value that is not the spec's, an option that was not offered, or text that could not have been
typed is refused, and so is an answer to a showing that has been replaced since. A refusal is shown in the panel in the engine's words, with the controls live again.

**The answer is read by `rundr show --wait`, and is not typed into the agent's pane.** Typing it was in the proposal; it waits for a rule (see "Later").

## The panel

- **Where:** a tab "Agent" in the space's side region, beside Changes and Files. A space has the tab while one of its terminals shows something. `agent.open` and `agent.close` are in the palette
  and the shortcut editor, and the titlebar's side panel button has a dot, and opens this panel, while the region is closed and something here was not looked at.
- **It never opens the region and never takes the keyboard.** Opening the region narrows the terminals, and an agent's program redraws when its terminal is resized. The tab and the titlebar's
  button carry a dot while there is something unread. A spec that asks, shown in the last two minutes while the panel is not in front, is said once as an agent that needs you is (the notification
  names the agent, the tab and the space, and holds nothing the agent wrote).
- **Content that goes does not move the keyboard either.** When the last content of a space goes (the agent cleared it) while the keyboard is in the panel or the region is maximised, the panel
  stays and says that nothing is shown now; the tab leaves when the person has left it. With the keyboard in the terminals, the panel behind comes forward, or the region closes if Agent was alone.
- **Who said it:** the panel's head names the agent and when it showed this. Several terminals of one space that show something are switched between in the head.
- **A Pick** is a list of rows, each one pressable thing with its mark, its label and its detail; a radio mark picks one, a check mark any number.
- **A new showing is not live at once.** One that arrives while the panel is in view (the first, one after a clear, or one that replaces another) takes no press for the first 400 ms, and the
  keyboard that was in the old showing's field is not in the new one's: a press or an Enter meant for the old question does not answer the new one. A control answers only the showing it was drawn for.
- **Ended:** when the terminal is gone from herdr-core, what it showed stays to be read, marked ended, with its controls done.
- **Clear:** the head's close button ("Clear what Codex shows") takes the content away (the agent's `--clear` does the same); a wait for it ends with exit 5.
- **Keyboard:** the side panel's rules (`side.focus`; Escape returns to the terminal and keeps the panel). Every control is a Tab stop.

## Who owns what

```mermaid
flowchart LR
  A[Agent in a pane] -->|"rundr show: a spec"| C[rundr CLI]
  C -->|"socket: checked against the catalog"| E[engine: the table of what every terminal shows]
  E -->|"a file, written when the table changes"| W[window: checks again, draws the Agent panel]
  W -->|"socket: the answer, with the window's session"| E
  E -->|"rundr show --wait: the answer"| C
  S[the show skill] -.teaches.-> A
```

- **The engine owns the content** (`rundr automation serve`, the process that already owns the automations): one table in memory, at most 64 terminals, written to a file of its own in the engine's folder
  for windows whenever it changes. It outlives the window, so an agent that shows something with no window open is seen when one opens, and it is where a wait is answered. A terminal that ends makes
  room first; with none ended, a new terminal is refused, never an old one dropped.
- **Not kept across a restart of the engine:** an old panel would be misleading. Showings are numbered from the engine's start time, so a number is never used twice.
- **A window checks every spec again** before it draws: the file is one any process of the user can write. It is read on a worker, only while it is the running engine's, and only up to the table's own
  limits (64 entries of 64 KiB); more reads as nothing shown.
- **An answer carries the window's session**, as every command only the window's page may give does: the command line cannot answer for a person. Clearing needs none: the agent clears its own.
- **The terminal is the caller's word.** Any process of the user can name any terminal herdr-core has, as it can type into any of them through herdr-core; the check is against a caller that is in
  no terminal at all.
- **The engine's log** (`hc attach rundr-automations`) has one line for a show, an answer, a clear and an end, with the terminal and the control's key and never the text.

## Safety

- **Everything in a spec is untrusted.** Text is drawn as text. A link in Markdown is a web link or nothing, and a press on one whose text is not its address is asked about as a link in terminal
  text is.
- **No code, no styling, no file access, one action.** The catalog is data.
- **No focus theft.** The panel never takes the keyboard and never opens the region, and content that goes does not move the keyboard.
- **What is shown is the agent's, and looks it:** the head names the agent, and nothing the agent wrote leaves the panel's body (not the tab, a tooltip, the notification or the log).
- **Bounded:** the limits above; 64 terminals; one show in 100 ms for a terminal; one answer for each showing.

## Where the code is

| What | Where |
|---|---|
| the spec and its check, the catalog, the answer, one terminal's content as a machine, the table, the wait as a machine, the command's grammar | `crates/rundr-show` |
| the engine's table, the file for windows | `crates/rundr-automations/src/engine/show.rs`, `crates/rundr-automations/src/showfile.rs` |
| who may show, the log, the command line's process | `crates/rundr-service/src/show.rs`, `crates/rundr-service/src/show_cli.rs` |
| the panel: its views, its phases, its scenes and poses | `crates/features/agent-panel` (the window's half: `app/src/hosts/agent_panel.rs`) |
| when the tab comes and goes | `crates/features/side/src/machine.rs` |
| the skill | `skills/show/SKILL.md` |

## Not proven

- **No real agent has used it.** Whether a model taught by the skill reaches for it, writes specs that pass, and reads the exit codes as taught is what the slice is for.
- **Not run against a real herdr-core or a real engine and window together.** The engine's half is tested against rundr's stand-in for the core; the panel against scenes; the two together in one
  test in one process, with the window's own code and no socket.
- The notification and the dot were not seen on a desktop.
- A diagram in the panel was drawn in scenes (`agent-diagram`), not pressed in a live window: its zoom buttons run the Overview's code against the showing's form.

## Later, in this order

1. **Answers typed into the agent's pane** (a panel that stays up while the agent goes on). It needs a rule first: the value is the agent's and the label is all the person sees, so a pane whose
   program is no longer a known agent (the agent ended, a shell is there) must take nothing, and the panel must show the text it will send. It goes through "Send to agent"'s one call and its
   refusals (`docs/changes-view.md` "Sending to the agent").
2. **Streaming** (`--stream`, JSONL patches by element key: the reason for the flat `elements` map).
3. **More components**, each when an agent needs it: a list with states, a table with a row to pick, key and value, progress, code with a path.
4. **A setting** to turn the panel off for an agent kind.
5. **Automations:** `ui.show` beside `ui.pick` and `ui.input` (`docs/automations.md`, "Run by hand").
6. **Another machine:** an agent whose terminal lives on another machine has no engine socket there; today it is refused.

## Still open

Whether an agent's `ui` outlines (`rune-parts`, which the Overview and the walkthrough already draw inside Markdown) are drawn in the panel's Markdown too, so that rundr has one grammar for what an
agent draws and not two. (Mermaid fences are: the panel keeps the figure state of the showing in its form.)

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
| `--wait` blocks until the person answers | A wait ends after 90 s (exit 4) and is asked again, for one showing by its number | An agent's program stops a command that runs for minutes; a wait with no number could read the answer to another question |
| Without `--wait`, the answer is typed into the pane | Not yet | A press would type the agent's own text into whatever the pane runs then |
| Opens the region on the first show | Never opens it; a dot and a notification | Opening narrows the terminals, and the agent's program redraws |
| Owner: the engine or the window | The engine | It outlives the window, already has the socket and request ids, and is where a wait can be answered |
| Kept across a restart, or not | Not kept | An old panel would be misleading |
| One answer is one control's value | One answer is the whole form | An agent that asks two things should get both |
| `on` needed on every control | `on` may be left out | Less for a model to get wrong; the shape stays json-render's |
| Exit 3: no window to show it in | Exit 3: no engine; 4: no answer yet; 5: ended without one | The command talks to the engine, which keeps the content until a window shows it |
| 20 patches a second | One show in 100 ms for a terminal | There is no streaming yet; a loop of shows must not write a file and wake every window each time |
| Links: web and mail, after a question | Web only; asked about when the text is not the address | The rule a link in terminal text has |
