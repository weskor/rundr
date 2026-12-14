---
name: show
description: Ask the person a choice or a confirmation, or keep a result in view beside the terminal, in rundr's Agent panel. Use when a question is worth more than a line in the terminal (which of three plans, whether to go on, a short piece of text), or when a result they will want to keep in view (a test table, a plan with its steps ticked) should stay up while you go on.
---

# Show the person something

`rundr show` puts a small form or a page of Markdown in the Agent panel, beside this terminal, and can wait for the person's answer. You describe what to show as JSON held to a catalog (below); rundr checks it and draws it in its own style. The command knows which terminal is yours from `HC_TERMINAL_ID`, which herdr-core sets in every terminal it starts.

## When, and when not

- **Use it** to ask a choice or a confirmation that is worth more than a line in the terminal: which of three plans, whether to go on, a short piece of text. And to put a result the person will want to keep in view beside the terminal (a test table, a plan with its steps ticked) while you go on.
- **Do not use it** for ordinary progress (say it in the terminal), for anything secret (the panel is on screen: never ask for a password, a token or a key, and never show one), or for a question your own program's prompt asks better (a permission to run a command or edit a file).

## The commands

```sh
rundr show spec.json            # show this spec in place of what this terminal shows; it prints `shown (#N)`: N is this showing's number
rundr show -                    # the spec on stdin
rundr show --wait spec.json     # show it and wait for the person's answer; the answer is one line of JSON on stdout
rundr show --wait --showing N   # wait for the answer to showing N, and to no other (after `shown (#N)`, or after exit 4)
rundr show --wait --timeout 60  # how long to wait, in seconds (default 90, at most 3600); goes with either form of wait
rundr show --clear              # take this terminal's content away
rundr show --catalog            # print the catalog (components, props, the answer, the limits)
```

One example, sent on stdin and waited for:

```sh
rundr show --wait - <<'EOF'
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
EOF
```

The answer is one line of JSON on stdout:

```json
{ "element": "go", "event": "press", "value": "fix", "values": { "which": "app", "note": "not the slow ones" } }
```

- `element` is the control the person used (`go`, or `stop` for the other button), `event` is `press` or `submit`.
- `value` is that control's value: a Button's is its key, or the `value` in its `on.press.params`; a Pick's is the option's `value` (a list with `multiple`); an Input's is the text.
- `values` has the value of every Pick and Input in the spec, by key; `null` where nothing was picked.

## Waiting

A wait is short on purpose: it ends by itself after 90 seconds, because your own program stops a command that runs too long. A wait is for one showing, which is numbered: `rundr show <spec>` prints `shown (#N)`, and `rundr show --wait <spec>` that runs out of time prints the number in the command to run next. Wait with `rundr show --wait --showing N`, never with a bare `rundr show --wait` (that one reads whatever the terminal shows now, which may be somebody else's question). Read the exit code:

- **0:** answered. Read the line on stdout and go on.
- **4:** the person has not answered yet. Run the command stderr names, `rundr show --wait --showing N` (it does not show again, and the answer is kept: asking twice reads the same one), with no loop of your own that spins: the wait is the pause. **The loop has an end:** ask again at most ten times (about a quarter of an hour). Then say in the terminal that the question is still in the Agent panel, and stop asking until the person says something.
- **5:** it ended without an answer: the person cleared it, something newer replaced it (another showing, whoever made it), or the terminal ended. Do not ask again. Go on without the answer, or say in the terminal that you could not get it.
- **1:** refused; stderr says why. Lines that name an element and a prop (`elements.go.props.tone: one of "default", "primary", "danger"`) are the spec's to fix: fix all of them and send it again. The others (not in a rundr terminal, too many terminals showing, the engine is stopping) are not fixed by sending again: say so in the terminal and ask there.
- **3:** the rundr engine is not running or did not answer. Say so in the terminal and ask there instead; do not send the spec again in a loop. When it did not answer, the spec may or may not be shown: showing it again is safe (it replaces what is there), once, not in a loop. A wait that ends 3 learned nothing: the person may or may not have answered, and the line names `--showing N` when there is a number to ask about.
- **2:** the command was used wrongly; `rundr show --catalog` and the list above say how.

## Rules

- **One question at a time.** A new `rundr show` replaces what this terminal showed, and its answer with it. If you have two things to ask, put both in one spec: one answer carries every Pick and Input.
- **Never a secret**, as above. What you show is drawn on a screen other people may see.
- **No styling.** There is none to give: no colour, size, font or HTML. A `gap` and a `tone` are words (`"s"`, `"m"`, `"l"`; `"default"`, `"primary"`, `"danger"`).
- **Markdown for everything that is only read:** headings, lists, task lists, tables, code, and a ```mermaid fence for a diagram. Use a Button, a Pick or an Input only to ask.
- **Say what you asked.** The panel never takes the keyboard and never opens itself, so the person may not have looked: one line in the terminal ("Waiting for your answer in the Agent panel") is right.
- **Clear what is no longer true:** `rundr show --clear` when what you showed has gone stale (the tests pass now, the plan was done).

## The catalog

What follows is what `rundr show --catalog` prints, word for word.

<!-- catalog:begin -->
A spec is JSON: `root` (the key of one element) and `elements` (every element by its key).
An element is { "type", "props", "children", "on" }; only a Stack has `children` (keys of other elements); every element is under the root, once.
No prop takes a colour, a size, a font or HTML: what you name is drawn in the window's own style.

Components:

Stack: The container: its children one under another. The root is usually one.
  gap: the space between the children: "s", "m" (the default) or "l". Example: "m"

Markdown: Text: headings, lists, task lists, tables, code and links. A ```mermaid fence is drawn as a diagram (a flowchart, a sequence diagram and the other kinds rundr draws; one that does not read stays code). Everything you only want read goes here.
  text (needed): the Markdown. Example: "## Tests\n\n| Suite | Result |\n|---|---|\n| core | pass |"

Button: A press answers with the button's value (its key, unless `on.press.params.value` gives another) and the value of every Pick and Input.
  label (needed): what the button says. Example: "Fix the failures"
  tone: "default", "primary" (the one you suggest) or "danger" (it destroys something). Example: "primary"
  event: press (answers by itself; `"on": { "press": { "action": "answer" } }` says the same)

Pick: A choice among options: one, or several with `multiple`. Its value is the option's `value` (a list of them with `multiple`).
  label: the question. Example: "Which first?"
  options (needed): 1 to 50 of { "value", "label", "detail" } (`label` and `detail` may be left out), or plain strings. Example: [{ "value": "core", "label": "core", "detail": "2 failures" }, "app"]
  multiple: true: any number may be picked. Example: false
  event: submit (answers by itself; `"on": { "submit": { "action": "answer" } }` says the same)

Input: Text the person types. Its value is the text.
  label (needed): the question. Example: "Anything to leave out?"
  placeholder: what an empty field shows. Example: "a path, a test name"
  multiline: true: several lines. Example: false
  event: submit (answers by itself; `"on": { "submit": { "action": "answer" } }` says the same)

The answer is one JSON object, once for each spec you show:
{ "element": "go", "event": "press", "value": "fix", "values": { "which": "core", "note": "" } }
`element` is the control that sent it, `value` its value, `values` the value of every Pick and Input (null where nothing was picked).
A spec with a Pick or an Input and no Button gets a Send button from the window.

Limits (over one, the spec is refused with the element and the prop named; nothing is cut short):
a spec 65536 bytes, 200 elements, 12 deep; Markdown 32768 bytes; a label 200 characters, a detail 500, a value 200;
a Pick 50 options; typed text 4096 bytes. A key is 1 to 64 of a-z, A-Z, 0-9, - and _.
A terminal may show again 100 ms after it showed last (sooner is refused: put what you have to show in one spec).
A label is one line of plain text; no text may hold control or direction-override characters.
<!-- catalog:end -->
