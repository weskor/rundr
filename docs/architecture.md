# rundr architecture notes

## Explicit state machines

The rule is OpenCode (Rune)'s ("Explicit state machines" in its `AGENTS.md`): behaviour with modes or phases is **one `enum State`** whose variants carry only the data that is valid in
them, and **one pure `step(&mut State, Event) -> Effects`**. No mode is encoded in a bool, an `Option`, a timestamp or a counter that is read together with others. The caller (the
*driver*) runs the effects; timers, async completions and key presses arrive as events.

What that buys: an illegal combination (`checking` and `refreshing` at once, a recorder that is "recording" and "refused", a popover that is open for a space with no notices) cannot be
written down, and what happens to every pair of state and event is one line of a table that a test reads.

### Shape

```
module.rs          pub enum State, pub enum Event, pub enum Effect, pub fn step   (no Rundr, no Tx, no clock, no I/O: `now` comes in an event)
module_tests.rs    every_state_meets_every_event: the transition table; then the cases that tell a story
the owner's file   the driver: builds the Event, calls step, runs each Effect (a redraw, a timer, a command, a write), nothing else
```

- `step` is pure: the same state and event give the same state and effects. Time is an event field (`Turn { now }`, `Tick { now, .. }`); a wake-up is an effect (`WakeIn(secs)`) the driver
  turns into `Tx::wake_after`. A machine that asked for frames every tick is a machine whose `Tick` effects must be empty when nothing is due: say so in the table.
- Effects are data (`Look`, `Blur`, `Animate`, `FocusTerminal`, `Run`, `Ask`, `Edit(..)`), never closures. An effect that fails answers with an event, it does not set a flag.
- A state belongs to the thing that owns the behaviour, not to the window: one instance per target, per pane, per page. A behaviour that has independent halves is two machines
  (the Settings wash behind a revealed row and the scroll the page owes it are not one).
- Leaving is an event. A machine whose owner can go away (the Settings page closes, the view is left) hears `Leave`, so nothing stale survives to the next time.
- Do not mirror a machine's state into a second field. If the view needs a bool, read it off the state (`is_open()`, `Mac::setting_open`).

### The table test

`app/src/machine_table.rs` (test code) is the helper: a `Spec` lists the representative states and events with labels, two exhaustive `match`es (`state_variant`, `event_variant`) and
the list of variant names, and a table of `state × event → outcome` (`"ignored"` or `"<After> [Effects]"`, or `machine_table::matrix` to write one line per state). `check` fails when

- a state or event variant has no representative (adding a variant without deciding what it does fails to compile or to match),
- a pair has no row, an extra row, or a duplicate,
- an outcome differs from what `step` does. A pair that does nothing is written `ignored`, on purpose.

### The machines

| Module | Behaviour | Driver |
|---|---|---|
| `app/src/nav.rs` | back and forward history (`Nav`) | `nav.rs` |
| `app/src/drag/machine.rs` | dragging a tab or a pane | `drag/mod.rs` |
| `app/src/toolbox/tips.rs` | the tips' pacing (`Phase`) | `toolbox/tips.rs` |
| `app/src/toolbox/dictation/machine.rs` | dictation (`Phase`) | `toolbox/dictation/mod.rs` |
| `app/src/narrow/machine.rs` | the narrow window and its sidebar drawer | `narrow.rs`, `dispatch.rs` |
| `app/src/settings_page/recorder.rs` | the shortcut recorder and the line under its row | `settings_page/shortcuts.rs` |
| `app/src/settings_page/lit.rs` | the wash behind a revealed Settings row | `settings_page/reveal.rs` |
| `app/src/settings_page/scroll.rs` | the scroll the Settings page owes a row | `settings_page/reveal.rs` |
| `app/src/change/notices/popover.rs` | the Changes view's notices popover | `change/notices.rs` |
| `app/src/change/refresh/drift.rs` | a view's pinned range against the repository's: a look, a refresh | `change/refresh.rs` |
| `app/src/machine_add/target.rs` | one machine being added (one instance per target) | `machine_add.rs` |
| `app/src/files/pass.rs` | when the Files pane looks at the disk again | `files/fresh.rs` |
| `app/src/requests/phase.rs` | how a space's request polls are going: back-off, given up after 8 hard failures | `requests.rs` |
| `crates/rundr-automations/src/timer.rs` | an automation's timer: due, late, retry, expired | `engine/route.rs` |
| `crates/rundr-automations/src/run.rs` | one run of an automation: prepare, deliver or shell, commit | `engine/route.rs` |
| `crates/rundr-automations/src/deliver.rs` | a workspace's delivery, an automation's (one a minute, quiet while you type, join, wait, check the agent's report and screen, type, confirm, press Enter, start an agent) and a person's own send (`Dest::Explicit`: the same checks, then type or ask what to do: copy, type anyway, cancel) (`gate.rs`: what differs between the two, as data, and the words of each refusal; `screen.rs`: the pattern table and input lines; `report.rs`: when a status is good enough; `why.rs`: the same judgement printed, `rundr automation why`; all pure) | `engine/route.rs`, `app/src/requests/send.rs` |
| `crates/rundr-automations/src/sources/agent.rs` | an agent's events: stopped, needs input, idle for minutes | `engine/route.rs` |
| `crates/rundr-automations/src/sources/git.rs` | a checkout's git events: target moved, behind, tree dirty or clean | `engine/route.rs` |
| `app/src/autopage/mode.rs` | what the Automations page is doing: browsing, editing, asking to discard, delete, run now, show an output, forget a workspace, resume one that presses Enter | `autopage/actions.rs` |
| `app/src/autopage/mark.rs` | the mark an automation leaves on a terminal: a typed line that waits, a sent one; cleared when the person submits or clears the line | `automations.rs`, `autopage/actions.rs` |

### Guardrail

`scripts/guardrails.sh machines` keeps this list honest: each module in `scripts/guardrails/machines.txt` must export `State` (or `Phase`, `Nav`), `Event` and `step` and have its
`every_state_meets_every_event` test; a file with an `enum Event` and a `fn step` that is not listed fails. The bool fields in a phase's name that are left in `app/src` (the behaviours that
are not machines yet) are a ratchet in `scripts/guardrails/machines-flags.txt`: a new one fails, a conversion lowers the number.

### Adding a machine

1. Write down the states a person could see and what is valid in each. If two flags are never both true, they are one enum.
2. `module.rs`: `State`, `Event`, `Effect`, `step`. Every arm is explicit; the `_ =>` arm is for `ignored` pairs and the table says so.
3. `module_tests.rs`: `every_state_meets_every_event` first, then a test for each bug the old flags allowed.
4. The driver: replace each flag read with a read of the state, each flag write with an event.
5. List it in `scripts/guardrails/machines.txt` and in the table above; `scripts/guardrails.sh machines --update` lowers the flag ratchet.
