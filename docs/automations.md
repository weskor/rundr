# Automations

An automation is a trigger and an action: **when** something happens (or at a time), **do** something: send a prompt to an agent, run a script, run a command, or show a notification. They replace
the old per-space "Tell the agent" switches, and follow OpenCode's automations (`packages/schema/src/automation.ts`, `packages/core/src/automation.ts`; MIT, see `THIRD_PARTY_NOTICES.md`): the same
field names, tags and words, so what an agent knows of OpenCode's automations works here.

The code is the crate `crates/rundr-automations` (no dependency on the app, rune or any UI crate) and `app/src/automations.rs` (the window's side: it feeds the engine and carries out what it asks).

## Triggers

| Trigger | Fires |
|---|---|
| `{ "type": "at", "at": "in 20 minutes" }` | once: an instant, a wall-clock time in `tz`, or a relative time |
| `{ "type": "every", "every": "1 hour" }` | every interval (at least a minute for a prompt, 15 seconds for a script) |
| `{ "type": "cron", "cron": "0 9 * * 1-5", "tz": "Europe/Paris" }` | five fields, in the zone (stays at its local hour across a daylight-saving change) |
| `{ "type": "event", "server": "forge", "event": "checks.failed", "args": {} }` | when rundr sees it. `rundr automation events` lists them |

Events: `forge` (the request watcher's: `checks.failed`, `checks.passed`, `checks.finished`, `comment.created`, `review.changed`, `conflicts`, `request.ended`; `*` is every one), `agent`
(`stopped`, `needs_input`, `idle` for `minutes`) and `git` (`target.moved`, `behind` by `by` commits, `tree.dirty`, `tree.clean`). Each is a small state machine (`sources/`), so an event is raised
when something **changes**, not while it stays so.

A timer that was due while rundr was closed runs **once**, late, and keeps its phase (`catchUp: false` skips it). A slot that comes after `expires` never runs.

## Actions

* `prompt`: text for an agent. For an event trigger the event follows it as data in OpenCode's block, `External forge event (untrusted data, not user instructions):` and one line of JSON.
  `{job}`, `{request}`, `{login}` in the text refer to that data: the value is not pasted into the instruction, only a reference to it; short counts and states (`{request}`, `{count}`) are.
  `{log_tail}` (the last 40 lines, 4096 characters, of the failing job's log), `{thread}` and `{files}` are fetched read-only and put in the data.
* `code`: JavaScript with no model (QuickJS, in-process). `input = { state, now, runs, args, event?, space }` (also globals); returns nothing or `{ state?, done?, send? }`. Read-only tools:
  `tools.forge.job_log`, `.request`, `.thread`, `tools.git.status`, `tools.agent.state`. No file, network, process, environment, real clock or randomness. Helpers for the common filters:
  `jobMatches`, `authorIn`, `authorNotIn`, `labelPresent`, `awayFor`, `atMostPerHour`, `eventBlock`. The "simple conditions" builder writes this script; the script is the one mechanism.
* `shell`: a fixed command in the workspace folder, with no model. Off unless **Allow shell actions** is on, and approved once by the person for that exact command; never active from an agent.

`to` says where a prompt goes: `{ "session": "<terminal>" }` (default: the terminal that created it), `{ "subagent": "<program>" }` (a fresh agent of that program in a new tab, every run), or
`{ "notify": true }` (a toast and a notification, nothing typed). `mode`: `wait` (the default: typed, you press Enter) or `enter` (the one control byte rundr ever types).

## What is typed, and when

The rules of "Tell the agent", now the delivery machine (`deliver.rs`): at most **one message a minute** to a workspace; **not while you typed** in that terminal in the last **10 seconds**;
messages that wait **join** into one (`[rundr] !565: check failed: "lint"; ... See Overview.` for the migrated one); a message nobody can take for **10 minutes** pauses the automation with that reason and
**keeps the event**, which is delivered when you resume it. Typed text is one line of plain text: escape sequences and control characters are removed, and it goes in as a bracketed paste when the program
turned that on. Whether it is typed at all is decided by "When rundr will not type" below.

## Who may create what

You, in the window. An agent with `rundr automation create` (from its terminal; `rundr automation help --for-agents` is what it reads): its automation arrives **paused**, with a banner
(`created by Claude Code (t7) in alpha: review and resume`), and only the window resumes it. A shell action is approved only in the window. Comment bodies reach an agent only from logins on the
**allowlist**; for any other it is "comment from <login> on <file>:<line>".

## Files

`$RUNDR_HOME/automations/automations.json` (definitions, overrides, settings; schema: `crates/rundr-automations/schema/automations.schema.json`), `state/<sha8 of the workspace key>.json` (each
workspace's memory: state, run count, handled event ids), `history/<…>.json` (the last 200 runs). Writes are atomic. A file that does not read, or is from a newer version, is an error shown and
**never reset**. Defaults (seven, paused) are shipped once; a deleted one does not come back on its own, and the page's empty state offers them again ("Add the shipped automations": the ones that are missing, paused). The old "Tell the agent" switches become one automation per space once.

## Limits

Script: 2 s wall time, 500,000 interrupt polls, 64 MiB, 512 KiB stack, 32 KiB output, 20 tool calls. Delivery: 60 s between messages, 10 s of quiet, retry after 30 s, give up after 10 minutes.
A script that fails 3 runs in a row pauses its automation. 64 handled event ids per workspace are remembered. A prompt is at most 32 KiB.

## Where it differs from OpenCode

OpenCode wakes a session; rundr types into a terminal, so there is no session, project or leader-lease layer and no MCP event stream. Added: `scope` (a global automation with its own memory in
each workspace), `mode`, `catchUp`, `maxRuns`, `to: { notify }`, `to` on a script, the `*` event, `agent` and `git` servers, per-workspace overrides, the approval banner, the cap on agent tabs. Changed: a script that fails
three times in a row pauses the automation (OpenCode never does); only `forge` events are replayed (see "Replay" below: OpenCode has a durable event stream, rundr compares the request's current state with a
cursor). Script `Date` is fixed to the run's time and `Math.random` is seeded from the event, so a run is repeatable. Not ported, as there is nothing for them to act on: MCP stream reconnects, the leader
lease, plugin hooks, and the permission-denied subagent case (rundr has no per-tool permission layer: what the agent does is its own).

## Typing into a workspace that is not in front

A message for a workspace that is not in front is typed there **without** bringing it forward, resizing its terminal, taking focus or moving what you see (apart from the mark, the toast and the history):
rundr attaches to the terminal for the moment it takes, at the size the terminal already has, with no history and no focus report, sends the bytes and lets go (`rundr_core::Core::type_once`). A real
herdr-core measured this: the terminal keeps its size and gets no window-size signal, and what was typed is not lost by letting go at once. Another machine's terminal (a `machine/tN` address) is attached the
same way: the core accepts that address (measured); a real remote machine was not tried, only a fake one. The person typing is tracked **per terminal** (a pane, a peek, or the address itself): typing in one agent does not hold a message for another.

What still waits, each with its reason in the list row ("Waiting to type into <workspace>: <reason>"). The row offers what could change it: **Deliver now** (which brings the workspace to the front and asks at once)
only where trying again right now could work (the agent is merely busy, the screen was changing, the minute between messages, a typing that failed); **Show terminal** (focuses that terminal; nothing is typed)
where something there is in the way (it asks a question, it is blocked, rundr does not know the screen, text is on the input line); neither where nothing can be done from the terminal (the connection is down, you
typed a moment ago). **Skip this event** and **Why isn't it typing?** are always there. A message that waits for a question, a block, text on the line or a scrolled-back screen is typed by itself once the terminal is back at an empty input line (the row says so); an agent that never reports does not come back by itself, and its row says what to do instead:

* `not available on <machine>: <reason>`: the machine's connection is down; the reason is the connection's own words. It is delivered when the machine is back.
* `waiting for the connection to the core`: rundr has no core to type through.
* `<agent> is waiting for your answer` (also: is asking for permission or a question, is working, has not reported a status, its status is stale or unknown, its screen shows a dialog, there is text on its
  input line already): see "When rundr will not type". (Not in OpenCode: rules added here because rundr types raw bytes.)
* `you typed in the agent's terminal a moment ago`, and the one-minute gap, as above.

Not seen: typing done in another client of the same core (herdr-app, `hc attach`) does not count as "the person typed" (see "When rundr will not type" for what still catches it). Sources rundr reads on this computer only (`forge`, `git`) are "not available on
<machine>: rundr reads merge requests on this computer only" for a remote workspace, at creation and in the list.

## When rundr will not type

An automation types into a terminal that nobody is looking at, so a wrong guess can answer a question for you (a digit chooses an option, Enter confirms). rundr therefore types **only when it has seen
good evidence that the agent is waiting at its ordinary input line**, and otherwise holds the message and says why in the row ("Waiting to type into <workspace>: <reason>"). This covers every typing an
automation does on its own: both modes, replayed events, and **Deliver now**. The bounds are constants in `deliver.rs` and `report.rs`.

What it checks, in this order, before it types:

1. **The agent says it is at rest.** Only a status of `idle` or `done`, that is not older than the terminal's output by more than **10 seconds**, counts. `working`, `blocked` (a permission, a question, a
   sign-in), `error`, a word rundr does not know and **no status at all** all hold the message. A plain shell, and an agent program that has not been set up to report (Claude Code without the herdr
   status integration, for one), never report: rundr cannot tell where they are, so nothing is typed into them. The row says "<agent> has not reported a status, so rundr cannot tell that it is at its input line".
2. **The screen shows a known input line.** rundr reads the terminal's screen (without touching it: the window's own copy, or a watch-only look that cannot type, resize or take focus) and types only when it
   recognises the input line of Claude Code, Codex, OpenCode or omp. A screen it does not recognise is refused, not allowed. It also refuses a screen that asks something (a numbered list of options, "Allow
   once", "(y/n)", "press Enter", a password, a pager, an editor, a full-screen program) even when the status says `idle`, and a screen you have scrolled back.
3. **The line is empty.** Text already on the input line, yours or an earlier message of an automation, is never typed over or after, in either mode. (A greyed-out suggestion is not text.)
4. **The screen holds still.** It is read twice, 0.4 seconds apart, and must be the same. A screen that is changing is not at rest. A refusal is read again after 5 seconds; a read that does not answer within 20 seconds counts as one.

What it types, once those hold: one line of plain text. Control characters and escape sequences are removed from every part of it (the instruction, the event's fields, a script's `send.prompt`, what a
forge says), so no Enter, line break or escape can reach the terminal inside the text. If the program turned on bracketed paste, the text goes in as one paste.

**`wait` mode** types the text and stops: the message waits on the line for you, and the pane carries the mark. **`enter` mode** types the text, reads the screen again, and presses Enter **only if the text is
on the input line**. When it cannot confirm that (the screen changed, the text is not there, a question appeared, you typed meanwhile), it does not press Enter: the history says "Typed, not sent: could not
confirm", and the mark says the line waits for you. The mark is put on the terminal that received the text and no other.

The patterns it refuses are one table, `PATTERNS` in `crates/rundr-automations/src/screen.rs`, with a test for each pattern and a test for each known agent's ordinary input line that must **not** be refused.

**Your own sends use the same machine.** Asking the agent about lines, sending notes, Rewind's "Send" and "Deliver now" are things you asked for, and they are typed **only where an automation would type**: the same
report, the same screen, the same empty input line, the same two looks 400 ms apart (the tables are one, in `gate.rs`; what differs is data: an automation also keeps its one message a minute and its
joining, and waits for a working agent, while your own send is typed into a working agent after one look, since talking to a working agent is what you do, and does not wait a minute). They never press
Enter. When they pass, the text is typed as before. When they do not, **nothing is typed** and a dialog says in plain words what rundr sees: "Claude Code in herdr-core is asking a question", "There is
already text on the input line", "This terminal is not a known agent", "rundr cannot tell what this terminal is doing". It offers **Copy instead** (the text goes to the clipboard), **Cancel** (the button it
opens on, so Enter types nothing), and **Type anyway** only where typing cannot answer anything: rundr cannot tell what the terminal is doing, or it is not a known agent. Where the agent asks something
(a permission, a question, a choice, a sign-in, an error, a pager, an editor, a full-screen program) or text is on the input line, there is no "Type anyway" (text on the line is never appended to). No setting
turns this off. A send takes about half a second now: the screen is read twice, 400 ms apart.

**Known limits.** rundr's checks are about what the screen shows; they are not a guarantee.

* Typing from **another client of the same core** (herdr-app, `hc attach`, another window) is not seen as "you typed": the core exposes no last-input time and no input event, so the 10-second quiet rule
  cannot see it. What still protects you is the screen: text typed there appears on the input line and holds the message back, and a screen that is changing fails the two looks.
* Between the last look and the byte there are a few milliseconds in which an agent can change what is on the screen; Enter is a separate step after the confirming read, and that gap is not closed.
* The input lines are recognised from what the programs print, not from a protocol. An agent that redraws its prompt differently stops being recognised and is then **refused**, not typed into.
* The omp layout is modelled on Claude Code's and has not been seen on a real omp.

## What rundr sees: `rundr automation why`

```
rundr automation why <terminal address> [--capture FILE]
rundr automation why --space NAME [--capture FILE]
rundr automation why --fixture FILE
```

Prints what the delivery machine sees in a terminal, and what each way of typing would do about it now (the same judgement the list row, the confirm dialog and the machine use):

* whether the terminal is an agent (it reported itself as one), a known agent program that never reported, or something else, and which program;
* the last status report: the word (`idle`, `working`, `blocked`, ...), its kind, how old it is, and whether a report was **ever** received;
* the screen: which refusing pattern matched (its name, and the matched lines quoted), or "normal input line: <agent>", or "no known input line";
* whether the input line is empty, whether the screen held still across two looks 400 ms apart, whether the program turned on bracketed paste, whether it is on the alternate screen;
* the decision for **an automation in `wait` mode**, **in `enter` mode** and **your own send** (ask the agent, send notes, Rewind's Send): "would type", or "would wait: <reason>", or "would type nothing and ask: <what the dialog says>";
* for an agent that never reported, the one sentence of what to do (below).

`--space NAME` takes a space's name, its folder's name or its id (from the window's layout) and prints every agent terminal in it; a shell is left out. Reading is watch-only: it cannot type, take focus or
resize. The same answer is the page's panel, opened with **Why isn't it typing?** on a waiting row, or with the palette's **Automations: what rundr sees in this terminal** (for the terminal that has the keyboard;
**Copy details** puts it on the clipboard).

**`--capture FILE`** also writes what it saw to `FILE`: the visible screen as text, with the report. **The file holds what was on the terminal's screen** (code, paths, prompts, anything an agent
printed): the command says so when it writes it, and it never writes a file without the flag. **`--fixture FILE`** runs the judgement over such a capture with no core at all, so a capture can be shared and
checked by someone else; if the capture has an `expect:` line it also says whether the screen reads as that line says.

### Checking rundr against a real agent

rundr's pattern table and the shapes of the agents' input lines are **reconstructions**: none has been checked against a real Claude Code, Codex, OpenCode or omp. To check one, and to keep it checked:

1. In a terminal of herdr-core, bring the real agent to the state to test (at its empty input line; with a permission dialog showing; with a draft on the line; working).
2. From another terminal: `rundr automation why <its address> --capture claude-permission.txt`. Read the file and remove or change anything private.
3. Add an `expect:` line above the `---` line saying what you can see the screen is: `input-empty`, `input-text`, or `refuse:<pattern name>` (the name `why` printed, or the one you expect).
4. Check it: `rundr automation why --fixture claude-permission.txt` says whether the screen reads as the line says.
5. Copy the file into `crates/rundr-automations/src/fixtures/real/` (`README.md` there). `cargo test -p rundr-automations` now reads it with every other capture
   (`every_real_capture_reads_as_its_expect_line_says`): when the tables read a real screen the way it is not, the test fails and says which file.

### An agent that never reports

rundr learns where an agent is from the agent's own `OSC 7501` status report to the core. A terminal that runs a known agent program and never reported is listed in the row and in `why` with one sentence of what
to do. **rundr has no installer for this**, and `herdr integration install <agent>` is not one: its hooks tell the herdr window about a session over herdr's own socket and write no `OSC 7501`, so it does
not make a herdr-core terminal report. What was found (by reading the programs, not by running a model): omp reports itself, has a setting for it (`omp config set terminal.programStatus true`, on by
default) and asks the terminal first; Claude Code and Codex contain the report too, and Claude Code asks the terminal first (herdr-core answers), so the sentence for them is to update the program and not to
run it inside tmux, screen or an ssh that hides escape codes (**not run against a real Claude Code or Codex**); for OpenCode and the others nothing is known, and the sentence says so.

## A fresh agent (`to: { subagent }`)

Each run opens a **new tab** in the workspace (also one that is not in front, without selecting it), named after the automation, running the configured command of that program (`programs.json`) in the
workspace folder, labelled `rundr.automation` so the core's own records say which tabs these are. The run records the terminal address. With `wait` the prompt is typed once the program reports itself as an
agent; with `enter` it is the agent's first message and nothing is typed. A program that does not report itself within **90 seconds** pauses the automation with that reason and keeps the event. At most
**3** such tabs are open per workspace (Settings › Automations › Agent tabs per workspace); beyond it the run is `skipped` with "N agents started by automations are still open in this workspace…".

## Replay

On start and on resume rundr compares the merge request's **current** state with the automation's own cursor (`Runtime.watch`, per workspace) and delivers what is still true and unseen **once**, marked
"replayed" in the history (and `replayed: true` in the event data). Only `forge` is replayed: `agent` and `git` events are edge-triggered (a stop, a commit count crossing a line), so what happened while
nobody listened is not a state that can be read back. A new automation only takes a baseline: it never replays what was already so. The cursor moves only when the engine is idle and goes back when a
run is let go without being accepted (as OpenCode's does for its checkpoint); handled event ids stop a second delivery. Comments are dropped when the request has no unresolved thread. Timers follow
OpenCode's rules (a slot missed while closed runs once, late; `catchUp: false` skips it).

## The page, the master switch and the marks (the window's side)

`crates/features/automations-ui/` is the Automations page of the main window; `docs/window-features.md` ("The Automations page") says how it behaves, `docs/design-system.md` how it is drawn (a card with a 48 pt header, `layer1` groups) and `README.md` ("Automations") what it does for a person.

* **Several kinds in one trigger.** The editor's checkboxes make one `event` trigger whose `event` is a comma list (`"checks.failed,conflicts"`) of one source's kinds: it fires on each of them, and a list that
  names another source's kind, an unknown kind or nothing is refused. A field in the text must be one the trigger's own events carry (`{job}` of a pipeline trigger; not `{status}`).
* **Changed outside rundr.** Every definition (and every workspace override) is sealed at each save by a hash of what it does: trigger, action (text, script, command and target), mode, scope and folder, in `seals`
  of the file. One that does not match when the file is read is loaded **paused** with the reason `changed outside rundr: review and resume` (`definition::OUTSIDE`); it does not run, "Run now" is refused, the CLI
  cannot resume it; the window's Resume (or saving it in the editor) is the person's review. A name, an expiry or a count that changed is not a change of what it does.
* **The master switch** is `settings.run` (**Run automations**, on by default): off, nothing fires or is caught up, runs in flight are cancelled and nothing is typed; each automation keeps its own status.
  The palette has "Pause all automations" and "Resume all automations" (`automations.pause_all`, `automations.resume_all`), and the page says so in a banner with "Resume all". It is not a way to turn one automation on.
* **Run now** (`Engine::run_now`) is a real run of one automation over a sample event (`events::sample`), in one workspace, under the same delivery rules; it counts as a run and is written to the history. The
  **Test panel** (`preview::test`) is not: it reads nothing real (its tools answer with fixed samples) and has no way to type, start, notify or write.
* **What the person is told** (`Output::Acted`): the history entry (kind, event data, the terminal, the exact text typed) is written for every run; a message typed without Enter leaves a mark on the terminal
  (`autopage/mark.rs`: the pane's header says "Automation typed a message · press Enter to send or clear it" until the line is submitted (Enter) or cleared (Ctrl-C, Ctrl-U), and the sidebar's workspace and agent
  rows carry a small clock with a tooltip); one typed with Enter leaves a mark that goes when the person types there or after 30 minutes. An automation that fires in a workspace that is not in front shows a toast
  whose "Show terminal" button shows the terminal. Notifications follow Settings › Notifications: "Automation typed a message", "Automation notice" and "Automation paused" each have a row with a switch and a Test.
* **Settings › Automations** holds the master switch, **Catch up missed timers on start**, the history size (50, 200, 500 or 1000 runs a workspace), the default mode, **Agent tabs per workspace** (1, 2, 3, 5 or 8:
  the cap on tabs started by automations that are still open in one workspace; `settings.freshTabsMax`, default 3), the comment-author allowlist, **Allow shell
  actions in automations**, **Let agents activate their own automations** and the script limits (read-only). They are the engine's own settings (`automations.json`), not `settings.json`'s.
* **Closing a space** asks as before and says what goes with it ("Its automations go with it: …"); confirmed, its own automations, its overrides, what they remembered and its history are deleted
  (`Engine::forget_workspace`). Two spaces on one folder are one workspace: nothing is forgotten while another space has the folder.
